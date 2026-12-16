//! The writer additions (two-writers design 7.2): round trips, and that an envelope without
//! `writer` serializes and dispatches exactly as before.
#![allow(missing_docs)]

use serde_json::{Value, json};
use sm_core::EntityKind;
use sm_op_api::{Hash256, Rev};
use sm_protocol::*;

fn h(n: u8) -> Hash256 {
    Hash256([n; 32])
}

/// Counts which entry point a request took.
#[derive(Default)]
struct Spy {
    calls: usize,
    call_as: usize,
}

impl Endpoint for Spy {
    fn call(&mut self, _: Request) -> Result<Value, RpcError> {
        self.calls += 1;
        Ok(json!({"ok": true}))
    }
    fn call_as(&mut self, req: Request, w: Option<&WriterContext>) -> (Result<Value, RpcError>, Option<WriterReply>) {
        let Some(w) = w else { return (self.call(req), None) };
        self.call_as += 1;
        (Ok(json!({"ok": true})), Some(WriterReply::new(w.name.clone(), Rev::Ref("main".into()), Rev::Node(h(9)), vec![])))
    }
}

/// An endpoint that never learnt writers.
struct Old;
impl Endpoint for Old {
    fn call(&mut self, _: Request) -> Result<Value, RpcError> {
        Ok(json!({"ok": true}))
    }
}

const PLAIN: &str = r#"{"jsonrpc":"2.0","id":7,"method":"timeline.status"}"#;

#[test]
fn an_envelope_without_writer_is_byte_for_byte_what_it_was() {
    let env = Envelope::parse(PLAIN).unwrap();
    assert!(env.writer.is_none());
    assert_eq!(serde_json::to_value(&env).unwrap(), json!({"jsonrpc": "2.0", "id": 7, "method": "timeline.status"}));
    let mut spy = Spy::default();
    let r = spy.handle(env);
    assert_eq!((spy.calls, spy.call_as), (1, 0));
    assert_eq!(serde_json::to_value(&r).unwrap(), json!({"jsonrpc": "2.0", "id": 7, "result": {"ok": true}}));
    // a request with params and every response constructor keep their shape
    let err = Response::err(json!(1), RpcError::application("x", "y"));
    assert!(serde_json::to_value(&err).unwrap().get("writer").is_none());
}

#[test]
fn a_writer_envelope_routes_to_call_as_and_the_reply_carries_the_context() {
    let text = format!(
        r#"{{"jsonrpc":"2.0","id":8,"method":"timeline.status","writer":{{"name":"agent","head":{{"ref":"main"}},"seen":{{"node":"{}"}},"redo":["{}"]}}}}"#,
        h(1),
        h(2)
    );
    let env = Envelope::parse(&text).unwrap();
    let w = env.writer.clone().unwrap();
    assert_eq!(w.name, "agent");
    assert_eq!(w.head, Some(Rev::Ref("main".into())));
    assert_eq!(w.seen, Some(Rev::Node(h(1))));
    assert_eq!(w.redo, vec![h(2)]);
    // and back
    let back: Envelope = serde_json::from_value(serde_json::to_value(&env).unwrap()).unwrap();
    assert_eq!(back, env);
    let mut spy = Spy::default();
    let r = spy.handle_text(&text);
    assert_eq!((spy.calls, spy.call_as), (0, 1));
    assert_eq!(r.writer.as_ref().unwrap().seen, Rev::Node(h(9)));
    let v = serde_json::to_value(&r).unwrap();
    assert_eq!(v["writer"]["name"], "agent");
    assert!(v["writer"].get("moved").is_none() && v["writer"].get("conflict").is_none());
}

#[test]
fn an_endpoint_without_writer_support_refuses_a_writer_and_serves_everyone_else() {
    let mut old = Old;
    let env = Envelope::parse(PLAIN).unwrap().with_writer(WriterContext::new("agent"));
    let r = old.handle(env);
    assert_eq!(r.error.as_ref().unwrap().kind, kinds::WRITER_UNSUPPORTED);
    assert!(r.result.is_none() && r.writer.is_none());
    assert!(old.handle_text(PLAIN).result.is_some());
}

#[test]
fn the_writer_field_rejects_unknown_keys() {
    let t = r#"{"jsonrpc":"2.0","id":1,"method":"catalog","writer":{"name":"a","bogus":1}}"#;
    assert_eq!(Envelope::parse(t).unwrap_err().code, INVALID_PARAMS);
}

#[test]
fn moved_and_conflict_round_trip() {
    let m = Moved::example();
    let v = serde_json::to_value(&m).unwrap();
    assert_eq!(v["born"], json!([{"kind": "TopoVolume", "first": 3, "end": 5}]));
    let back: Moved = serde_json::from_value(v).unwrap();
    assert_eq!(back, m);
    let c = Conflict::example();
    let v = serde_json::to_value(&c).unwrap();
    assert!(v.get("statement").is_none() && v.get("everything").is_none());
    assert_eq!(serde_json::from_value::<Conflict>(v).unwrap(), c);
    let mut reply = WriterReply::new("a", Rev::Ref("main.a.1".into()), Rev::Empty, vec![h(3)]);
    reply.moved = Some(m);
    reply.conflict = Some(c);
    let back: WriterReply = serde_json::from_value(serde_json::to_value(&reply).unwrap()).unwrap();
    assert_eq!(back, reply);
}

#[test]
fn the_error_kinds_are_the_ruled_strings() {
    for (k, s) in [
        (kinds::UNDO_BUILT_ON, "undo-built-on"),
        (kinds::REDO_BUILT_ON, "redo-built-on"),
        (kinds::TAKEN_BACK, "taken-back"),
        (kinds::NOTHING_OF_YOURS, "nothing-of-yours"),
        (kinds::HEAD_LOST, "head-lost"),
        (kinds::SEEN_UNKNOWN, "seen-unknown"),
        (kinds::WRITER_UNSUPPORTED, "writer-unsupported"),
        (kinds::BAD_WRITER, "bad-writer"),
        (kinds::BRANCH_IN_USE, "branch-in-use"),
    ] {
        assert_eq!(k, s);
    }
}

trait Example {
    fn example() -> Self;
}

impl Example for Moved {
    fn example() -> Self {
        let step = |n: u8, op: &str, w: Option<&str>| MovedStep { node: h(n), op: op.into(), writer: w.map(Into::into) };
        let mut m = Moved::new(Rev::Node(h(1)), Rev::Node(h(2)), true);
        m.steps = vec![step(2, "mesh.size", Some("user"))];
        m.taken_back = vec![step(3, "mesh.run", None)];
        m.changed.insert("intent".into(), vec![IdRange { kind: EntityKind::TopoVolume, first: 1, end: 2 }]);
        m.settings = vec!["intent".into()];
        m.born = vec![IdRange { kind: EntityKind::TopoVolume, first: 3, end: 5 }];
        m.unknown = vec!["fem".into()];
        m
    }
}

impl Example for Conflict {
    fn example() -> Self {
        Conflict::new(vec![], "main".into(), Rev::Node(h(1)))
    }
}
