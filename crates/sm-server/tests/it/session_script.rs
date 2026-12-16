//! F14 item 4: `session.script` is answered by the server itself (no wrapper in a client).

use sm_protocol::{Endpoint, RecordCheck, Request, ScriptView, SessionScriptResult};
use sm_server::{Server, standard_with};

fn server() -> Server {
    let mut s = Server::new(standard_with(Some("tester".into()), Some("2026-12-15T00:00:00Z".into()))).expect("server");
    s.call(Request::ScriptRun {
        text: "let b = model.create_brick(x: 2.0, y: 2.0, z: 2.0)\nmesh.size(targets: b.volume, size: 1.0)\n".into(),
        path: None,
        includes: Default::default(),
    })
    .expect("fixture");
    s
}

fn script(s: &mut Server, view: ScriptView, branch: Option<&str>) -> Result<SessionScriptResult, sm_protocol::RpcError> {
    let v = s.call(Request::Script { view, branch: branch.map(Into::into), check: RecordCheck::Tips, verify: false })?;
    Ok(serde_json::from_value(v).expect("SessionScriptResult"))
}

#[test]
fn the_server_answers_both_views_and_the_script_reproduces_the_state() {
    let mut s = server();
    let want = s.workspace().state_hash();
    for view in [ScriptView::Path, ScriptView::Journal] {
        let r = script(&mut s, view, None).expect("script");
        assert_eq!(r.view, view.name());
        assert!(r.text.contains("model.create_brick"), "{}", r.text);
        let mut fresh = Server::new(standard_with(Some("tester".into()), Some("2026-12-15T00:00:00Z".into()))).expect("fresh");
        fresh.call(Request::ScriptRun { text: r.text, path: None, includes: Default::default() }).expect("replay");
        assert_eq!(fresh.workspace().state_hash(), want, "{view:?}");
    }
}

#[test]
fn an_unknown_branch_is_a_typed_error_and_the_call_changes_nothing() {
    let mut s = server();
    let before = (s.workspace().state_hash(), s.workspace().timeline().len());
    let e = script(&mut s, ScriptView::Path, Some("nope")).expect_err("unknown branch");
    assert!(!e.kind.is_empty());
    assert_eq!((s.workspace().state_hash(), s.workspace().timeline().len()), before);
}
