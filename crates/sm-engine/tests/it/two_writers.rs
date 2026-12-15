//! Two writers on one live mesh (docs/design/w6/two-writers.md, the ENGINE part): the four
//! hazards, the check "does it matter", side branches, undo and redo per writer, all-or-nothing
//! marks, crash safety of the new paths, and a property test with two writers.

use crate::common;

use std::collections::BTreeMap;
use common::*;
use serde_json::{Value, json};
use sm_core::EntityId;
use sm_engine::{EngineError, ProjectConfig, Workspace, WriterError};
use sm_op_api::{Hash256, Head, QuietControl, Rev};
use sm_protocol::{WriterContext, WriterReply};

// ------------------------------------------------------------------ harness

/// What a client keeps between calls (two-writers design 1.2): the reply's head, seen and redo
/// go back with the next request.
struct Agent {
    ctx: WriterContext,
}

impl Agent {
    fn new(name: &str) -> Self {
        Self { ctx: WriterContext::new(name) }
    }

    fn take(&mut self, reply: Option<WriterReply>) -> WriterReply {
        let r = reply.expect("a reply");
        self.ctx.head = Some(r.head.clone());
        self.ctx.seen = Some(r.seen.clone());
        self.ctx.redo = r.redo.clone();
        r
    }

    fn apply(&mut self, ws: &mut Workspace, op: &str, params: Value) -> (Result<sm_engine::ApplyReport, EngineError>, WriterReply) {
        let (r, reply) = ws.apply_json_as(&self.ctx, op, params, &opts(), &QuietControl::new().control());
        (r, self.take(reply))
    }

    fn create(&mut self, ws: &mut Workspace, name: &str) -> (EntityId, WriterReply) {
        let (r, rep) = self.apply(ws, "counter.create", json!({"name": name, "initial": 0}));
        (r.expect("create").delta.outputs["counter"][0], rep)
    }

    fn add(&mut self, ws: &mut Workspace, id: EntityId, delta: i64) -> (Result<sm_engine::ApplyReport, EngineError>, WriterReply) {
        self.apply(ws, "counter.add", json!({"id": id, "delta": delta}))
    }

    fn undo(&mut self, ws: &mut Workspace) -> (Result<(), EngineError>, WriterReply) {
        let (r, rep) = ws.undo_as(&self.ctx);
        (r, self.take(rep))
    }

    fn redo(&mut self, ws: &mut Workspace) -> (Result<(), EngineError>, WriterReply) {
        let (r, rep) = ws.redo_as(&self.ctx);
        (r, self.take(rep))
    }

    fn checkout(&mut self, ws: &mut Workspace, rev: Rev) -> (Result<(), EngineError>, WriterReply) {
        let (r, rep) = ws.checkout_as(&self.ctx, rev);
        (r, self.take(rep))
    }

    fn fork(&mut self, ws: &mut Workspace, name: &str) -> (Result<(), EngineError>, WriterReply) {
        let (r, rep) = ws.fork_as(&self.ctx, name, None);
        (r, self.take(rep))
    }

    /// Reads the position without moving: what a status call does.
    fn look(&mut self, ws: &mut Workspace) -> WriterReply {
        let (r, rep) = ws.read_as(&self.ctx, |w| Ok(w.status()));
        r.expect("status");
        self.take(rep)
    }
}

fn project(dir: &TempDir, name: &str) -> (Workspace, std::path::PathBuf) {
    let p = dir.project(name);
    let (b, _) = builder();
    (b.create(&p, ProjectConfig::new(name)).unwrap(), p)
}

fn row(ws: &mut Workspace, rev: &Rev, id: EntityId) -> Option<Counter> {
    let s = ws.state_at(rev).unwrap();
    s.layer::<CounterLayer>().unwrap().counters.get(id).cloned()
}

fn main_rev() -> Rev {
    Rev::Ref("main".into())
}

fn tip(ws: &Workspace, name: &str) -> Hash256 {
    ws.timeline().refs()[name]
}

/// Everything about the shared HEAD that another writer's request must not move.
fn shared(ws: &Workspace) -> (Head, Option<Hash256>, Hash256, BTreeMap<String, Hash256>) {
    (ws.session().head().clone(), ws.session().position(), ws.state_hash(), ws.timeline().refs().clone())
}

fn gain_params(name: &str, gain: f64) -> Value {
    json!({"name": name, "initial": 0, "gain": gain})
}

// ------------------------------------------------------------------ the four hazards

#[test]
fn hazard_a_a_reused_id_is_a_conflict_and_the_result_lands_on_a_side_branch() {
    let dir = TempDir::new("tw-a");
    let (mut ws, p) = project(&dir, "a");
    let seed = create(&mut ws, "seed", 0);
    let mut a = Agent::new("agent");
    a.look(&mut ws);
    // A creates a brick: id 2. B (the user at the CLI) undoes it and creates a sphere: id 2 again.
    let (brick, _) = a.create(&mut ws, "brick");
    ws.undo().unwrap();
    let sphere = create(&mut ws, "sphere", 5);
    assert_eq!(brick, sphere, "ids are a function of the prior state only");
    assert_ne!(brick, seed);
    let before = shared(&ws);
    // A sizes "its" brick.
    let (r, rep) = a.add(&mut ws, brick, 7);
    let hit = r.expect("the command ran, on the side branch");
    let c = rep.conflict.clone().expect("a conflict is reported");
    assert_eq!(c.branch.as_deref(), Some("main.agent.1"));
    assert_eq!(c.shared, "main");
    assert_eq!(rep.head, Rev::Ref("main.agent.1".into()));
    assert!(c.uses.contains(&brick));
    let moved = rep.moved.clone().expect("moved is listed");
    assert!(moved.listed && moved.reborn.iter().any(|r| r.first <= brick.serial() && brick.serial() < r.end), "{moved:?}");
    // The shared branch, the shared HEAD and its state are bit-identical.
    assert_eq!(shared(&ws), {
        let mut b = before.clone();
        b.3.insert("main.agent.1".into(), tip(&ws, "main.agent.1"));
        b
    });
    // main still holds B's sphere, untouched; the side branch holds A's brick with A's size.
    assert_eq!(row(&mut ws, &main_rev(), brick).unwrap().name, "sphere");
    assert_eq!(row(&mut ws, &main_rev(), brick).unwrap().value, 5);
    let side = Rev::Ref("main.agent.1".into());
    let r = row(&mut ws, &side, brick).unwrap();
    assert_eq!((r.name.as_str(), r.value), ("brick", 7));
    // The side branch replays from cold to the state it recorded.
    let t = tip(&ws, "main.agent.1");
    assert_eq!(ws.state_from_root(t).unwrap().hash(), hit.state);
    // And it is on disk.
    ws.close().unwrap();
    let (b, _) = builder();
    let ws = b.open(&p).unwrap();
    assert_eq!(ws.timeline().refs()["main.agent.1"], t);
}

#[test]
fn a_reborn_entity_with_equal_content_is_still_a_conflict() {
    // B recreates "the same" counter by other means: the same row, another entity. Differing
    // rows alone would not catch it (design 2.4): only the entity table can.
    let dir = TempDir::new("tw-a2");
    let (mut ws, _) = project(&dir, "a2");
    let _ = create(&mut ws, "seed", 0);
    let mut a = Agent::new("agent");
    a.look(&mut ws);
    let (brick, _) = a.apply(&mut ws, "counter.create", json!({"name": "x", "initial": 0})).0.map(|r| (r.delta.outputs["counter"][0], ())).unwrap();
    let rep = a.look(&mut ws);
    ws.undo().unwrap();
    ws.apply_json("counter.create", gain_params("x", 1.0), &opts()).unwrap();
    let again = ws.state().layer::<CounterLayer>().unwrap().counters.get(brick).cloned().unwrap();
    assert_eq!((again.name.as_str(), again.value, again.gain), ("x", 0, 1.0), "same row content");
    let _ = rep;
    let (_, rep) = a.add(&mut ws, brick, 1);
    let c = rep.conflict.expect("conflict through `reborn`, not through rows");
    assert!(c.branch.is_some());
    let m = rep.moved.unwrap();
    assert!(!m.reborn.is_empty());
    assert!(m.changed.is_empty(), "the rows are equal: {:?}", m.changed);
}

#[test]
fn hazard_b_one_writers_fork_and_checkout_do_not_move_the_other() {
    let dir = TempDir::new("tw-b");
    let (mut ws, _) = project(&dir, "b");
    let id = create(&mut ws, "c", 0);
    let mut a = Agent::new("agent");
    let mut b = Agent::new("bob");
    a.look(&mut ws);
    b.look(&mut ws);
    // B forks: only B moves.
    let (r, rep) = b.fork(&mut ws, "alt");
    r.unwrap();
    assert_eq!(rep.head, Rev::Ref("alt".into()));
    assert_eq!(ws.session().head(), &Head::Ref("main".into()), "the shared HEAD stays");
    let (r, rep) = a.add(&mut ws, id, 1);
    r.unwrap();
    assert_eq!(rep.head, main_rev());
    assert!(rep.conflict.is_none() && rep.moved.is_none());
    assert_eq!(row(&mut ws, &main_rev(), id).unwrap().value, 1);
    assert_eq!(row(&mut ws, &Rev::Ref("alt".into()), id).unwrap().value, 0);
    // B's next op lands on its fork.
    let (r, _) = b.add(&mut ws, id, 10);
    r.unwrap();
    assert_eq!(row(&mut ws, &Rev::Ref("alt".into()), id).unwrap().value, 10);
    assert_eq!(row(&mut ws, &main_rev(), id).unwrap().value, 1);
    // B checks out main: A is not moved; the user (default writer) is not either.
    let (r, rep) = b.checkout(&mut ws, main_rev());
    r.unwrap();
    assert_eq!(rep.head, main_rev());
    // The user's own fork (the plain call) moves the shared HEAD, not A's next op.
    ws.fork("user-alt", None).unwrap();
    let (r, rep) = a.add(&mut ws, id, 100);
    r.unwrap();
    assert_eq!(rep.head, main_rev(), "A still stands on main");
    assert_eq!(row(&mut ws, &main_rev(), id).unwrap().value, 101);
    assert_eq!(ws.session().head(), &Head::Ref("user-alt".into()));
    assert_eq!(ws.state().layer::<CounterLayer>().unwrap().counters.get(id).unwrap().value, 1, "user-alt is where it was");
}

#[test]
fn hazard_c_undo_and_redo_follow_the_writer() {
    let dir = TempDir::new("tw-c");
    let (mut ws, _) = project(&dir, "c");
    let id = create(&mut ws, "c", 0);
    let mut a = Agent::new("agent");
    a.look(&mut ws);
    // Row 19: A's step T, then the user builds on top of it.
    let (r, _) = a.add(&mut ws, id, 1);
    let t = r.unwrap().node;
    let top = ws.apply_json("counter.add", json!({"id": id, "delta": 10}), &opts()).unwrap().node;
    let before = shared(&ws);
    let (r, rep) = a.undo(&mut ws);
    match r.unwrap_err() {
        EngineError::Writer(WriterError::UndoBuiltOn { step, above }) => {
            assert_eq!(step.node, t);
            assert_eq!(above.iter().map(|s| s.node).collect::<Vec<_>>(), vec![top]);
            assert_eq!(above[0].writer, None, "the user's step is unlabelled");
        }
        e => panic!("{e}"),
    }
    assert_eq!(shared(&ws), before, "nothing changed");
    assert!(rep.moved.is_some(), "the reply told A the user's step");
    // The user's undo takes back its own tip; now A's T is the tip and A's undo works. The
    // user's undo went to the shared redo stack, A's goes to A's.
    ws.undo().unwrap();
    assert_eq!(ws.session().redo_stack(), &[top]);
    let (r, rep) = a.undo(&mut ws);
    r.unwrap();
    assert_eq!(rep.redo, vec![t]);
    assert_eq!(ws.session().redo_stack(), &[top], "A's undo left the user's redo stack alone");
    // A's redo works while nobody built on top...
    let (r, _) = a.redo(&mut ws);
    r.unwrap();
    assert_eq!(tip(&ws, "main"), t);
    // ...and a new op by another writer does not clear A's stack, but blocks the redo (row 21).
    let (r, _) = a.undo(&mut ws);
    r.unwrap();
    let mut b = Agent::new("bob");
    b.look(&mut ws);
    let (r, _) = b.add(&mut ws, id, 5);
    let bs = r.unwrap().node;
    let (r, rep) = a.redo(&mut ws);
    match r.unwrap_err() {
        EngineError::Writer(WriterError::RedoBuiltOn { step, above }) => {
            assert_eq!(step.node, t);
            assert_eq!(above[0].node, bs);
            assert_eq!(above[0].writer.as_deref(), Some("bob"));
        }
        e => panic!("{e}"),
    }
    assert_eq!(rep.redo, vec![t], "A's stack is kept");
    // When B takes its step back, A's redo works again.
    let (r, _) = b.undo(&mut ws);
    r.unwrap();
    let (r, _) = a.redo(&mut ws);
    r.unwrap();
    assert_eq!(tip(&ws, "main"), t);
}

#[test]
fn a_step_the_user_took_back_is_refused_with_taken_back_and_the_walk_does_not_slip() {
    // Row 23: A made T1 then T2; the user typed `smesh undo`, taking back T2.
    let dir = TempDir::new("tw-c2");
    let (mut ws, _) = project(&dir, "c2");
    let id = create(&mut ws, "c", 0);
    let mut a = Agent::new("agent");
    a.look(&mut ws);
    let (r, _) = a.add(&mut ws, id, 1);
    let t1 = r.unwrap().node;
    let (r, _) = a.add(&mut ws, id, 2);
    let t2 = r.unwrap().node;
    ws.undo().unwrap();
    assert_eq!(tip(&ws, "main"), t1);
    let (r, rep) = a.undo(&mut ws);
    match r.unwrap_err() {
        EngineError::Writer(WriterError::TakenBack { step, .. }) => assert_eq!(step.node, t2),
        e => panic!("{e}"),
    }
    assert_eq!(tip(&ws, "main"), t1, "T1 was not undone: A did not ask for it");
    // The reply told A where things stand: its next undo is about T1.
    assert_eq!(rep.seen, Rev::Node(t1));
    let (r, _) = a.undo(&mut ws);
    r.unwrap();
    assert_ne!(tip(&ws, "main"), t1);
    // A writer with no step of its own on the line has nothing to undo.
    let mut b = Agent::new("bob");
    b.look(&mut ws);
    let (r, _) = b.undo(&mut ws);
    assert!(matches!(r.unwrap_err(), EngineError::Writer(WriterError::NothingOfYours)));
}

#[test]
fn the_users_stale_redo_stack_is_kept_when_a_writer_moves_the_branch() {
    let dir = TempDir::new("tw-c3");
    let (mut ws, _) = project(&dir, "c3");
    let id = create(&mut ws, "c", 0);
    add(&mut ws, id, 1);
    let mut a = Agent::new("agent");
    // The user undoes; the agent (which looked afterwards) appends: the shared redo stack is
    // not cleared.
    ws.undo().unwrap();
    a.look(&mut ws);
    let stack = ws.session().redo_stack().to_vec();
    assert_eq!(stack.len(), 1);
    let (r, _) = a.add(&mut ws, id, 3);
    r.unwrap();
    assert_eq!(ws.session().redo_stack(), stack.as_slice());
    // The user's redo is refused, the stack kept, and the message names the step on top.
    let e = ws.redo().unwrap_err();
    assert_eq!(e.code(), "nothing-to-redo");
    assert!(e.to_string().contains("counter.add"), "{e}");
    assert_eq!(ws.session().redo_stack(), stack.as_slice());
    // After the agent undoes its step, the user's redo works.
    let (r, _) = a.undo(&mut ws);
    r.unwrap();
    ws.redo().unwrap();
    assert_eq!(ws.state().layer::<CounterLayer>().unwrap().counters.get(id).unwrap().value, 1);
}

#[test]
fn hazard_d_a_script_that_fails_part_way_is_all_or_nothing() {
    let dir = TempDir::new("tw-d");
    let (mut ws, p) = project(&dir, "d");
    let id = create(&mut ws, "c", 0);
    ws.fork("other", None).unwrap();
    ws.checkout(main_rev()).unwrap();
    let files = tree_hash(&p);
    let cache = tree(&p, false);
    let before = (shared(&ws), ws.session().reflog().len(), ws.timeline().len(), ws.session().redo_stack().to_vec());
    let m = ws.mark();
    assert!(ws.held());
    ws.apply(&Add { id, delta: 1 }, &opts()).unwrap();
    ws.fork("scratch", None).unwrap();
    ws.apply(&Add { id, delta: 2 }, &opts()).unwrap();
    ws.undo().unwrap();
    ws.checkout(Rev::Ref("other".into())).unwrap();
    // The third statement fails.
    let e = ws.apply(&Fail {}, &opts()).unwrap_err();
    assert_eq!(e.code(), "failed");
    // Nothing reached the disk meanwhile (autosave is held back), and a save is deferred.
    assert_eq!(tree(&p, false), cache);
    ws.save().unwrap();
    assert_eq!(tree(&p, false), cache);
    let gone = ws.rollback(m).unwrap();
    assert!(!ws.held());
    assert_eq!(gone.len(), 2, "the two nodes the script recorded");
    assert_eq!((shared(&ws), ws.session().reflog().len(), ws.timeline().len(), ws.session().redo_stack().to_vec()), before);
    assert_eq!(tree_hash(&p), files);
    assert!(!ws.status().dirty);
    // The workspace is fully usable, and what is kept is saved.
    ws.apply(&Add { id, delta: 4 }, &opts()).unwrap();
    assert_eq!(total(&ws), 4);
    ws.close().unwrap();
    let (b, _) = builder();
    assert_eq!(total(&b.open(&p).unwrap()), 4);
}

#[test]
fn a_kept_mark_saves_once_and_a_node_that_existed_is_never_removed() {
    let dir = TempDir::new("tw-d2");
    let (mut ws, p) = project(&dir, "d2");
    let id = create(&mut ws, "c", 0);
    let first = add(&mut ws, id, 1);
    ws.undo().unwrap();
    let m = ws.mark();
    // The same op on the same parent is the node that already exists.
    let again = add(&mut ws, id, 1);
    assert_eq!(again, first);
    ws.apply(&Add { id, delta: 2 }, &opts()).unwrap();
    let gone = ws.rollback(m).unwrap();
    assert_eq!(gone.len(), 1);
    assert!(ws.timeline().get(first).is_some());
    assert_eq!(total(&ws), 0);
    // A kept mark saves what happened.
    let m = ws.mark();
    ws.apply(&Add { id, delta: 8 }, &opts()).unwrap();
    assert!(ws.status().dirty);
    ws.release(m);
    ws.save().unwrap();
    assert!(!ws.status().dirty);
    ws.close().unwrap();
    let (b, _) = builder();
    assert_eq!(total(&b.open(&p).unwrap()), 8);
}

// ------------------------------------------------------------------ the check

#[test]
fn an_independent_change_lands_and_the_reply_lists_what_changed_in_between() {
    let dir = TempDir::new("tw-chk");
    let (mut ws, _) = project(&dir, "chk");
    let v1 = create(&mut ws, "one", 0);
    let v2 = create(&mut ws, "two", 0);
    let mut a = Agent::new("agent");
    let mut b = Agent::new("bob");
    a.look(&mut ws);
    b.look(&mut ws);
    let (r, _) = b.add(&mut ws, v2, 1);
    let bnode = r.unwrap().node;
    // A's command, with `seen` from before B's step, uses only V1.
    let (r, rep) = a.add(&mut ws, v1, 1);
    let node = r.unwrap().node;
    assert!(rep.conflict.is_none());
    assert_eq!(rep.head, main_rev());
    assert_eq!(ws.timeline().get(node).unwrap().body.parent, Some(bnode), "applied at the new tip");
    let m = rep.moved.expect("the in-between changes are reported");
    assert!(m.listed);
    assert_eq!(m.steps.len(), 1);
    assert_eq!(m.steps[0].node, bnode);
    assert_eq!((m.steps[0].op.as_str(), m.steps[0].writer.as_deref()), ("counter.add", Some("bob")));
    assert_eq!(m.changed["counter"].iter().map(|r| (r.first, r.end)).collect::<Vec<_>>(), vec![(v2.serial(), v2.serial() + 1)]);
    assert_eq!(rep.seen, Rev::Node(node), "seen advanced past what the reply told");
    assert_eq!(total(&ws), 2);
}

#[test]
fn a_command_that_uses_what_changed_conflicts_and_one_that_uses_everything_conflicts_on_any_change() {
    let dir = TempDir::new("tw-chk2");
    let (mut ws, _) = project(&dir, "chk2");
    let v1 = create(&mut ws, "one", 0);
    let v2 = create(&mut ws, "two", 0);
    let mut a = Agent::new("agent");
    let mut b = Agent::new("bob");
    a.look(&mut ws);
    b.look(&mut ws);
    b.add(&mut ws, v1, 1).0.unwrap();
    let main_before = tip(&ws, "main");
    // The same entity: a conflict.
    let (r, rep) = a.add(&mut ws, v1, 5);
    r.unwrap();
    assert_eq!(rep.conflict.as_ref().and_then(|c| c.branch.clone()).as_deref(), Some("main.agent.1"));
    assert_eq!(tip(&ws, "main"), main_before);
    assert_eq!(row(&mut ws, &main_rev(), v1).unwrap().value, 1);
    assert_eq!(row(&mut ws, &Rev::Ref("main.agent.1".into()), v1).unwrap().value, 5);
    // A stands on its side branch, and keeps working there with no further conflicts.
    let (r, rep) = a.add(&mut ws, v2, 3);
    r.unwrap();
    assert!(rep.conflict.is_none() && rep.moved.is_none());
    assert_eq!(rep.head, Rev::Ref("main.agent.1".into()));
    // Another writer makes a change; an op that declares nothing (AddAll: Everything) conflicts.
    let mut c = Agent::new("cat");
    c.look(&mut ws);
    b.add(&mut ws, v2, 1).0.unwrap();
    let main_before = tip(&ws, "main");
    let (r, rep) = c.apply(&mut ws, "counter.add_all", json!({"delta": 1}));
    r.unwrap();
    assert_eq!(rep.conflict.as_ref().and_then(|c| c.branch.clone()).as_deref(), Some("main.cat.1"));
    assert!(rep.conflict.unwrap().everything);
    assert_eq!(tip(&ws, "main"), main_before);
    // With nothing moved since, the same command lands on main.
    let mut d = Agent::new("dan");
    d.look(&mut ws);
    let (r, rep) = d.apply(&mut ws, "counter.add_all", json!({"delta": 1}));
    r.unwrap();
    assert!(rep.conflict.is_none());
    assert_ne!(tip(&ws, "main"), main_before);
}
