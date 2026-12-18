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
    // The reply says in words that nothing was kept, and does not list the undone statements as events.
    assert_eq!(e.data["rolled_back_note"], sm_server::ROLLED_BACK_NOTE);
    assert_eq!(e.data["events"], json!([]), "undone events are not shown as having happened");
    assert_eq!(e.data["undone_events"].as_array().map(Vec::len), Some(1), "{}", e.data);
    assert_eq!(e.data["state"], json!(before.1), "the state is the one the mesh has now");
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

fn run_script(c: &mut Client, s: &mut Server, text: &str) -> (Result<Value, sm_protocol::RpcError>, Option<WriterReply>) {
    c.send(s, Request::ScriptRun { text: text.into(), path: None, includes: Default::default() })
}

/// Rows 25 and 27 of two-writers.md section 3: a literal id in the range where the two meshes
/// number differently conflicts, in every spelling; the same entity named by the value an
/// earlier statement bound is applied (it follows the mesh it runs on). The unit test
/// `literal_ids_reach_the_gate_and_bound_ones_do_not` (sm-server `writer.rs`) pins which ids the
/// host hands to the check.
fn literal_rows(row: u32) {
    let mut s = server();
    let (mut user, mut agent) = (Client::plain(), Client::named("agent"));
    user.make(&mut s, "model.create_brick", brick(), "volume");
    // Row 25: the agent's brick (V2) is taken back by the user (S next 3, N next 2).
    // Row 27: the user adds a brick (S next 2, N next 3).
    let make = "model.create_brick(x: 1.0, y: 1.0, z: 1.0)";
    let (spellings, bound): (Vec<&str>, String) = if row == 25 {
        agent.make(&mut s, "model.create_brick", brick(), "volume");
        user.send(&mut s, Request::Undo).0.expect("the user takes the brick back");
        (vec!["Volume#2", "\"Volume#2\"", "Volume#(1 + 1)"], format!("let b = {make}\nmesh.size(targets: b.volume, size: 0.5)\n"))
    } else {
        agent.status(&mut s);
        user.make(&mut s, "model.create_brick", brick(), "volume");
        (
            vec!["Volume#3", "\"Volume#3\"", "Volume#(1 + 2)"],
            format!("let a = {make}\nlet b = {make}\nlet c = {make}\nmesh.size(targets: b.volume, size: 0.5)\n"),
        )
    };
    for sp in spellings {
        let mut t = server();
        let (mut u, mut ag) = (Client::plain(), Client::named("agent"));
        u.make(&mut t, "model.create_brick", brick(), "volume");
        if row == 25 {
            ag.make(&mut t, "model.create_brick", brick(), "volume");
            u.send(&mut t, Request::Undo).0.expect("undo");
        } else {
            ag.status(&mut t);
            u.make(&mut t, "model.create_brick", brick(), "volume");
        }
        let text = if row == 25 {
            format!("let b = {make}\nmesh.size(targets: {sp}, size: 0.5)\n")
        } else {
            format!("let a = {make}\nlet b = {make}\nlet c = {make}\nmesh.size(targets: {sp}, size: 0.5)\n")
        };
        let (r, w) = run_script(&mut ag, &mut t, &text);
        r.unwrap_or_else(|e| panic!("{sp}: {e} {}", e.data));
        let c = w.and_then(|w| w.conflict).unwrap_or_else(|| panic!("{sp}: a literal id in the ambiguous range conflicts"));
        assert_eq!(c.branch.as_deref(), Some("main.agent.1"), "{sp}: {c:?}");
    }
    // With the OPS declarations in place the bound spelling is applied at N (design rows 25 and
    // 27). In row 25 the script's new brick is V2 at N, the number of the brick taken back: it is
    // the turn's own new entity, not the one that changed in between.
    let (r, w) = run_script(&mut agent, &mut s, &bound);
    r.unwrap_or_else(|e| panic!("bound: {e} {}", e.data));
    let c = w.and_then(|w| w.conflict);
    assert!(c.is_none(), "row {row}: the bound spelling is applied: {c:?}");
}

#[test]
fn row_25_a_literal_id_after_a_take_back_conflicts_and_a_bound_one_does_not() {
    literal_rows(25);
}

#[test]
fn row_27_a_literal_id_after_a_new_brick_conflicts_and_a_bound_one_does_not() {
    literal_rows(27);
}

/// Row 25, literal first: the script's first statement names an id that is not live here
/// (S next 3, N next 2). It conflicts at statement 0 and lands on the side branch; it never
/// fails with `entity-not-found`.
#[test]
fn row_25_a_literal_id_that_is_not_live_conflicts_at_statement_0() {
    for sp in ["Volume#2", "\"Volume#2\""] {
        let mut s = server();
        let (mut user, mut agent) = (Client::plain(), Client::named("agent"));
        user.make(&mut s, "model.create_brick", brick(), "volume");
        agent.make(&mut s, "model.create_brick", brick(), "volume");
        user.send(&mut s, Request::Undo).0.expect("the user takes the brick back");
        let (r, w) = run_script(&mut agent, &mut s, &format!("mesh.size(targets: {sp}, size: 0.5)\n"));
        r.unwrap_or_else(|e| panic!("{sp}: {e} {}", e.data));
        let c = w.and_then(|w| w.conflict).unwrap_or_else(|| panic!("{sp}: an ambiguous literal conflicts"));
        assert_eq!(c.branch.as_deref(), Some("main.agent.1"), "{sp}: {c:?}");
    }
}

/// Row 25 with a literal range (combine seam of TALK and OPS): `Volume#1..2` after the user took
/// back the agent's V2 (S next 3, N next 2). Its top member is not live here and is in the
/// ambiguous range, so the statement conflicts; it is never applied on V1 alone. The same range
/// on a mesh that did not move is applied on what is live, as before.
#[test]
fn row_25_a_literal_range_whose_top_member_is_not_live_conflicts() {
    for sp in ["Volume#1..2", "Volume#1..3 by 2"] {
        let mut s = server();
        let (mut user, mut agent) = (Client::plain(), Client::named("agent"));
        user.make(&mut s, "model.create_brick", brick(), "volume");
        agent.make(&mut s, "model.create_brick", brick(), "volume");
        user.send(&mut s, Request::Undo).0.expect("the user takes the brick back");
        let (r, w) = run_script(&mut agent, &mut s, &format!("mesh.size(targets: {sp}, size: 0.5)\n"));
        r.unwrap_or_else(|e| panic!("{sp}: {e} {}", e.data));
        let w = w.unwrap_or_else(|| panic!("{sp}: a reply"));
        assert!(w.moved.is_some(), "{sp}: the user's undo moved the agent's mesh: {w:?}");
        let c = w.conflict.unwrap_or_else(|| panic!("{sp}: a range whose top member is ambiguous conflicts"));
        assert_eq!(c.branch.as_deref(), Some("main.agent.1"), "{sp}: {c:?}");
    }
    // A lone writer, or a writer whose mesh did not move: the range takes what is live.
    let mut s = server();
    let (mut user, mut agent) = (Client::plain(), Client::named("agent"));
    user.make(&mut s, "model.create_brick", brick(), "volume");
    agent.status(&mut s);
    let (r, w) = run_script(&mut agent, &mut s, "mesh.size(targets: Volume#1..5, size: 0.5)\n");
    r.unwrap_or_else(|e| panic!("{e} {}", e.data));
    let w = w.expect("a reply");
    assert!(w.moved.is_none() && w.conflict.is_none(), "nothing moved: no conflict, no moved: {w:?}");
}

/// A literal range with a member the other writer deleted (combine): the counters are equal, so no
/// id is ambiguous, but the deleted member is `gone` between S and N. The statement conflicts and
/// runs on S, where the range names all three volumes; it is never applied on the live ones alone.
/// A single literal id that was deleted conflicts the same way (it used to fail with
/// `entity-not-found`).
#[test]
fn a_literal_range_with_a_member_deleted_in_between_conflicts() {
    for (gone, text) in [
        (2, "mesh.size(targets: Volume#1..3, size: 0.5)\n"),
        (3, "mesh.size(targets: Volume#1..3, size: 0.5)\n"),
        (1, "mesh.size(targets: Volume#1..3 by 2, size: 0.5)\n"),
        (2, "mesh.size(targets: Volume#2, size: 0.5)\n"),
    ] {
        let mut s = server();
        let (mut user, mut agent) = (Client::plain(), Client::named("agent"));
        let bodies: Vec<String> = (0..3).map(|_| user.make(&mut s, "model.create_brick", brick(), "body").0).collect();
        agent.status(&mut s);
        user.apply(&mut s, "model.delete", json!({"bodies": [bodies[gone - 1]]})).0.expect("the user deletes a brick");
        let (r, w) = run_script(&mut agent, &mut s, text);
        r.unwrap_or_else(|e| panic!("{text} (V{gone} deleted): {e} {}", e.data));
        let c = w.and_then(|w| w.conflict).unwrap_or_else(|| panic!("{text} (V{gone} deleted): a deleted member conflicts"));
        assert_eq!(c.branch.as_deref(), Some("main.agent.1"), "{text}: {c:?}");
    }
}

/// The valid-neighbour case of the deleted-member rule: a member deleted BEFORE the writer looked
/// is not "in between", so while the other writer acts elsewhere the range is still applied.
#[test]
fn a_range_with_a_member_deleted_before_the_writer_looked_is_applied() {
    let mut s = server();
    let (mut user, mut agent) = (Client::plain(), Client::named("agent"));
    let bodies: Vec<String> = (0..3).map(|_| user.make(&mut s, "model.create_brick", brick(), "body").0).collect();
    user.apply(&mut s, "model.delete", json!({"bodies": [bodies[1]]})).0.expect("the user deletes a brick");
    agent.status(&mut s);
    user.make(&mut s, "model.create_brick", brick(), "body");
    let (r, w) = run_script(&mut agent, &mut s, "mesh.size(targets: Volume#1..3, size: 0.5)\n");
    r.unwrap_or_else(|e| panic!("{e} {}", e.data));
    let w = w.expect("reply");
    assert!(w.conflict.is_none(), "a member gone before the writer looked is no conflict: {:?}", w.conflict);
}

/// The other side of the bound-id rule of rows 25 and 27 (combine): a later statement of a script
/// that uses an entity changed in between still conflicts. Only the turn's own new entities are
/// passed over.
#[test]
fn a_later_statement_that_uses_what_changed_still_conflicts() {
    let mut s = server();
    let (mut user, mut agent) = (Client::plain(), Client::named("agent"));
    let (v1, _) = user.make(&mut s, "model.create_brick", brick(), "volume");
    agent.status(&mut s);
    user.apply(&mut s, "mesh.size", json!({"targets": [v1], "size": 0.5})).0.expect("the user sizes V1");
    let text = "let b = model.create_brick(x: 1.0, y: 1.0, z: 1.0)\nmesh.size(targets: b.volume, size: 0.3)\nmesh.size(targets: Volume#1, size: 0.3)\n";
    let (r, w) = run_script(&mut agent, &mut s, text);
    r.unwrap_or_else(|e| panic!("{e} {}", e.data));
    let c = w.and_then(|w| w.conflict).expect("the third statement sizes V1, which the user sized in between");
    assert_eq!(c.branch.as_deref(), Some("main.agent.1"), "{c:?}");
    assert!(c.uses.iter().any(|u| u.to_string() == v1), "the conflict names V1: {c:?}");
}

/// A script that conflicts, is rolled back, and fails again on the mesh its writer saw does not
/// list the discarded statements as events.
#[test]
fn a_conflicting_script_that_then_fails_shows_no_events_and_the_current_state() {
    let mut s = server();
    let (mut user, mut agent) = (Client::plain(), Client::named("agent"));
    user.make(&mut s, "model.create_brick", brick(), "volume");
    agent.status(&mut s);
    user.make(&mut s, "model.create_brick", brick(), "volume");
    let before = (s.workspace().timeline().len(), s.workspace().state_hash());
    let text = "let b = model.create_brick(x: 1.0, y: 1.0, z: 1.0)\nmodel.nothing_like_this()\n";
    let (r, _) = run_script(&mut agent, &mut s, text);
    let e = r.expect_err("the script fails");
    assert_eq!(e.kind, "script-error");
    assert_eq!((s.workspace().timeline().len(), s.workspace().state_hash()), before, "nothing was kept");
    assert_eq!(e.data["rolled_back"], true, "{}", e.data);
    assert_eq!(e.data["events"], json!([]), "{}", e.data);
    assert_eq!(e.data["undone_events"].as_array().map(Vec::len), Some(1), "{}", e.data);
    assert_eq!(e.data["state"], json!(before.1), "{}", e.data);
}

/// Ruling F16 item 3: a typed `smesh undo` takes back the tip of the shared branch, also when
/// another writer made it, says whose step it was (`undid`), and the redo it names puts it back.
#[test]
fn a_typed_undo_takes_back_another_writers_step_says_so_and_redo_puts_it_back() {
    for plain in [true, false] {
        let mut s = server();
        let (mut user, mut agent) = (Client::plain(), Client::named("agent"));
        let (v1, _) = user.make(&mut s, "model.create_brick", brick(), "volume");
        agent.status(&mut s);
        let mut cli =
            if plain { Client::plain() } else { Client { ctx: Some(WriterContext::new(DEFAULT_WRITER)), name: "cli".into(), n: 0 } };
        let before = user.status(&mut s)["position"].clone();
        agent.apply(&mut s, "mesh.size", json!({"targets": [v1], "size": 0.5})).0.expect("the agent sizes the brick");
        let after_agent = user.status(&mut s)["position"].clone();
        assert_ne!(before, after_agent);
        // The typed command line without `--seen` carries no position.
        let unseen = |c: &mut Client| c.ctx.iter_mut().for_each(|x| x.seen = None);
        unseen(&mut cli);
        let (r, _) = cli.send(&mut s, Request::Undo);
        let r = r.expect("the typed undo");
        assert_eq!(r["position"], before, "it took back the agent's step (plain={plain})");
        let u = &r["undid"];
        assert_eq!((u["writer"].as_str(), u["op"].as_str()), (Some("agent"), Some("mesh.size")), "{r}");
        assert_eq!(u["targets"], json!([v1]), "{r}");
        // The redo the note names puts it back.
        unseen(&mut cli);
        let (r, _) = cli.send(&mut s, Request::Redo);
        assert_eq!(r.expect("redo")["position"], after_agent, "redo puts the agent's step back (plain={plain})");
        // A step of one's own gives no note, and neither does the step after it.
        user.make(&mut s, "model.create_brick", brick(), "volume");
        unseen(&mut cli);
        let (r, _) = cli.send(&mut s, Request::Undo);
        let r = r.expect("undo of one's own step");
        assert!(r.get("undid").is_none(), "no note for one's own step: {r}");
    }
}

/// A lone writer's undo reply has no `undid` field.
#[test]
fn a_lone_writers_undo_reply_is_unchanged() {
    let mut s = server();
    let mut user = Client::plain();
    user.make(&mut s, "model.create_brick", brick(), "volume");
    let (r, _) = user.send(&mut s, Request::Undo);
    assert!(r.expect("undo").get("undid").is_none());
}
