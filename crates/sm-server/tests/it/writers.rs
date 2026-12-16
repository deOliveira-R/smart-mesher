//! The server side of two writers on one live mesh (docs/design/w6/two-writers.md, F14 item 3,
//! F15): the four hazards through the protocol, with one server and clients that keep their own
//! context as the warm session does.

use serde_json::{Value, json};
use sm_protocol::{Endpoint, Envelope, Request, Response, WriterContext, WriterReply};
use sm_server::{DEFAULT_WRITER, Server, standard_with};

fn server() -> Server {
    Server::new(standard_with(Some("tester".into()), Some("2026-12-15T00:00:00Z".into()))).expect("server")
}

/// A client with the context of its last reply.
struct Client {
    ctx: Option<WriterContext>,
    name: String,
    n: u64,
}

impl Client {
    fn named(name: &str) -> Self {
        Self { ctx: Some(WriterContext::new(name)), name: name.into(), n: 0 }
    }

    /// The typed command line: no writer field.
    fn plain() -> Self {
        Self { ctx: None, name: "plain".into(), n: 0 }
    }

    fn send(&mut self, s: &mut Server, req: Request) -> (Result<Value, sm_protocol::RpcError>, Option<WriterReply>) {
        self.n += 1;
        let mut env = Envelope::new(json!(self.n), req);
        if let Some(c) = &self.ctx {
            env = env.with_writer(c.clone());
        }
        let Response { result, error, writer, .. } = s.handle(env);
        if let (Some(c), Some(w)) = (self.ctx.as_mut(), writer.as_ref()) {
            c.head = Some(w.head.clone());
            c.seen = Some(w.seen.clone());
            c.redo.clone_from(&w.redo);
        }
        (error.map_or_else(|| Ok(result.unwrap_or(Value::Null)), Err), writer)
    }

    fn apply(&mut self, s: &mut Server, op: &str, params: Value) -> (Result<Value, sm_protocol::RpcError>, Option<WriterReply>) {
        let req = Request::Apply { op: op.into(), params, version: None };
        self.send(s, req)
    }

    /// The first id of the output role `role` of an op that was applied.
    fn make(&mut self, s: &mut Server, op: &str, params: Value, role: &str) -> (String, Option<WriterReply>) {
        let (r, w) = self.apply(s, op, params);
        let r = r.unwrap_or_else(|e| panic!("{} {op}: {e} {}", self.name, e.data));
        (r["delta"]["outputs"][role][0].as_str().unwrap_or_else(|| panic!("{role} in {r}")).to_owned(), w)
    }

    fn status(&mut self, s: &mut Server) -> Value {
        self.send(s, Request::Status).0.expect("status")
    }
}

fn brick() -> Value {
    json!({"x": 1.0, "y": 1.0, "z": 1.0})
}

fn branches(st: &Value) -> Vec<String> {
    st["branches"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default()
}

/// (a) An id is reused after an undo: the other writer's size lands on its own mesh as it was, never on the sphere.
#[test]
fn a_reused_id_is_a_conflict_and_the_command_lands_on_a_side_branch() {
    let mut s = server();
    let (mut user, mut agent) = (Client::plain(), Client::named("agent"));
    user.make(&mut s, "model.create_brick", brick(), "volume");
    // The agent's brick is volume 2 (it looks, so its `seen` is the tip).
    let (v2, _) = agent.make(&mut s, "model.create_brick", brick(), "volume");
    // The user undoes it and makes a sphere: the same id again.
    user.send(&mut s, Request::Undo).0.expect("undo");
    let (again, _) = user.make(&mut s, "model.create_sphere", json!({"radius": 1.0}), "volume");
    assert_eq!(again, v2, "the id is reused");
    let main_tip = user.status(&mut s)["position"].clone();
    // The agent sizes volume 2 as it remembers it.
    let (r, w) = agent.apply(&mut s, "mesh.size", json!({"targets": [v2], "size": 0.5}));
    r.expect("the command ran, on its side branch");
    let c = w.expect("reply").conflict.expect("conflict");
    assert_eq!(c.branch.as_deref(), Some("main.agent.1"));
    assert_eq!(c.shared, "main");
    // The shared mesh is untouched and the user still stands on main.
    let st = user.status(&mut s);
    assert_eq!(st["position"], main_tip);
    assert_eq!(st["head"]["ref"], "main");
    assert!(branches(&st).contains(&"main.agent.1".to_owned()), "{st}");
}

/// (b) One writer's fork does not move the other writer.
#[test]
fn a_fork_moves_only_the_writer_that_made_it() {
    let mut s = server();
    let (mut user, mut a, mut b) = (Client::plain(), Client::named("a"), Client::named("b"));
    user.make(&mut s, "model.create_brick", brick(), "volume");
    a.status(&mut s);
    b.send(&mut s, Request::Branch { name: "alt".into(), at: None }).0.expect("fork");
    assert_eq!(b.status(&mut s)["head"]["ref"], "alt");
    let (r, w) = a.apply(&mut s, "model.create_brick", brick());
    r.expect("a applies");
    assert!(w.as_ref().is_some_and(|w| w.moved.is_none() && w.conflict.is_none()), "{w:?}");
    // It landed on main; the user stands on main and sees it.
    let st = user.status(&mut s);
    assert_eq!(st["head"]["ref"], "main");
    assert_eq!(st["nodes"], 2, "{st}");
    assert_eq!(st["branches"]["alt"].as_str().map(str::len), Some(64));
    assert_ne!(st["branches"]["alt"], st["branches"]["main"], "alt did not move: {st}");
    assert_eq!(b.status(&mut s)["head"]["ref"], "alt");
}

/// (c) Undo is the writer's own, and a new op of someone else does not clear its redo stack.
#[test]
fn undo_takes_back_only_the_writers_own_step_and_the_redo_stack_is_its_own() {
    let mut s = server();
    let (mut user, mut agent) = (Client::plain(), Client::named("agent"));
    user.make(&mut s, "model.create_brick", brick(), "volume");
    agent.make(&mut s, "model.create_brick", brick(), "volume");
    agent.send(&mut s, Request::Undo).0.expect("the agent undoes its own step");
    assert_eq!(agent.ctx.as_ref().map(|c| c.redo.len()), Some(1));
    // The user adds a node: the agent's redo stack survives.
    user.make(&mut s, "model.create_brick", brick(), "volume");
    assert_eq!(agent.ctx.as_ref().map(|c| c.redo.len()), Some(1));
    // Redo is refused (someone built on top) and keeps the stack.
    let (r, _) = agent.send(&mut s, Request::Redo);
    let e = r.expect_err("redo is refused");
    assert_eq!(e.kind, "redo-built-on", "{e}");
    assert_eq!(agent.ctx.as_ref().map(|c| c.redo.len()), Some(1));
    // A step that someone built on cannot be undone from under them.
    let (_, _) = agent.make(&mut s, "model.create_brick", brick(), "volume");
    user.make(&mut s, "model.create_brick", brick(), "volume");
    let (r, w) = agent.send(&mut s, Request::Undo);
    assert_eq!(r.expect_err("refused").kind, "undo-built-on");
    assert!(w.is_some());
}

/// (d) A script on a shared mesh is all or nothing.
#[test]
fn a_script_that_fails_part_way_on_a_shared_mesh_leaves_nothing() {
    let mut s = server();
    let (mut user, mut agent) = (Client::plain(), Client::named("agent"));
    user.make(&mut s, "model.create_brick", brick(), "volume");
    // The agent and the default writer have both spoken: the mesh is shared.
    agent.status(&mut s);
    let mut cli = Client { ctx: Some(WriterContext::new(DEFAULT_WRITER)), name: "cli".into(), n: 0 };
    cli.status(&mut s);
    let before = (s.workspace().timeline().len(), s.workspace().state_hash());
    let text = "let b = model.create_brick(x: 1.0, y: 1.0, z: 1.0)\nmodel.nothing_like_this()\n";
    let (r, _) = cli.send(&mut s, Request::ScriptRun { text: text.into(), path: None, includes: Default::default() });
    let e = r.expect_err("the script fails");
    assert_eq!(e.kind, "script-error");
    assert_eq!(e.data["rolled_back"], true, "{}", e.data);
    assert_eq!((s.workspace().timeline().len(), s.workspace().state_hash()), before);
    // The same script from a lone writer keeps its first statement (today's behaviour).
    let mut lone = server();
    let mut only = Client::named("only");
    let (r, _) = only.send(&mut lone, Request::ScriptRun { text: text.into(), path: None, includes: Default::default() });
    assert!(r.is_err());
    assert_eq!(lone.workspace().timeline().len(), 1, "a lone writer's first statement stays");
}

/// A script that uses what changed runs again on the mesh its writer saw and lands on a side branch.
#[test]
fn a_script_that_conflicts_lands_whole_on_a_side_branch() {
    let mut s = server();
    let (mut user, mut agent) = (Client::plain(), Client::named("agent"));
    user.make(&mut s, "model.create_brick", brick(), "volume");
    agent.status(&mut s);
    // The mesh moves: a default size, which a whole-model command uses.
    user.apply(&mut s, "model.create_brick", brick()).0.expect("moves the mesh");
    let tip = user.status(&mut s)["position"].clone();
    let text = "mesh.auto(strategy: \"default\")\n";
    let (r, w) = agent.send(&mut s, Request::ScriptRun { text: text.into(), path: None, includes: Default::default() });
    r.unwrap_or_else(|e| panic!("{e} {}", e.data));
    let c = w.and_then(|w| w.conflict).expect("conflict");
    assert_eq!(c.branch.as_deref(), Some("main.agent.1"), "{c:?}");
    assert_eq!(user.status(&mut s)["position"], tip, "main is untouched");
}

/// The ref-editing statements in a named writer's script on a shared mesh (W6-8 combine seam):
/// they act for that writer, never move the shared HEAD, are refused on the shared branch, and a
/// script that fails after them leaves the ref table as it was.
#[test]
fn ref_edit_statements_in_a_writers_script_act_for_that_writer_only() {
    let mut s = server();
    let (mut user, mut agent) = (Client::plain(), Client::named("agent"));
    user.make(&mut s, "model.create_brick", brick(), "volume");
    agent.status(&mut s);
    let mut cli = Client { ctx: Some(WriterContext::new(DEFAULT_WRITER)), name: "cli".into(), n: 0 };
    cli.status(&mut s);
    let run = |c: &mut Client, s: &mut Server, text: &str| {
        c.send(s, Request::ScriptRun { text: text.into(), path: None, includes: Default::default() })
    };
    let shared = |s: &mut Server, u: &mut Client| {
        let st = u.status(s);
        (st["head"].clone(), st["position"].clone())
    };
    let here = shared(&mut s, &mut user);
    // A branch made without switching, a fork, and an op on the fork: only the agent moves.
    let text = "timeline.branch(\"keep\", switch: false)\ntimeline.branch(\"side\")\nmodel.create_brick(x: 1.0, y: 1.0, z: 1.0)\n";
    run(&mut agent, &mut s, text).0.unwrap_or_else(|e| panic!("{e} {}", e.data));
    assert_eq!(shared(&mut s, &mut user), here, "the shared HEAD did not move");
    assert_eq!(agent.status(&mut s)["head"]["ref"], "side");
    let st = user.status(&mut s);
    assert!(branches(&st).contains(&"keep".to_owned()) && branches(&st).contains(&"side".to_owned()), "{st}");
    // The shared branch cannot be reset, deleted or renamed from under the user.
    let main = st["branches"]["main"].as_str().expect("main").to_owned();
    let side = st["branches"]["side"].as_str().expect("side").to_owned();
    for text in [
        format!("timeline.reset(\"main\", to: \"{side}\")\n"),
        "timeline.delete_branch(\"main\")\n".to_owned(),
        "timeline.rename_branch(\"main\", to: \"trunk\")\n".to_owned(),
    ] {
        let (r, _) = run(&mut agent, &mut s, &text);
        let e = r.expect_err("refused");
        assert!(e.message.contains("[branch-in-use]") && e.message.contains("shared HEAD"), "{text}: {e}");
        let st = user.status(&mut s);
        assert_eq!(st["branches"]["main"], main.as_str(), "{text}: {st}");
        assert_eq!(shared(&mut s, &mut user), here, "{text}");
    }
    // A script that fails after ref edits leaves the ref table as it was.
    let refs = user.status(&mut s)["branches"].clone();
    let text = "timeline.branch(\"k2\", switch: false)\ntimeline.rename_branch(\"keep\", to: \"keep2\")\ntimeline.delete_branch(\"k2\")\n\
                timeline.reset(\"side\", to: \"{main}\")\nmodel.nothing_like_this()\n"
        .replace("{main}", &main);
    let (r, _) = run(&mut agent, &mut s, &text);
    let e = r.expect_err("the script fails");
    assert_eq!(e.data["rolled_back"], true, "{}", e.data);
    assert_eq!(user.status(&mut s)["branches"], refs, "the ref table is as it was");
    assert_eq!(agent.status(&mut s)["head"]["ref"], "side");
    // The agent may rename its own branch: its HEAD follows, the user's does not move.
    run(&mut agent, &mut s, "timeline.rename_branch(\"side\", to: \"side2\")\n").0.unwrap_or_else(|e| panic!("{e} {}", e.data));
    assert_eq!(agent.status(&mut s)["head"]["ref"], "side2");
    assert_eq!(shared(&mut s, &mut user), here);
}
