//! Two writers on one live mesh (docs/design/w6/two-writers.md, the ENGINE part): the four
//! hazards, the check "does it matter", side branches, undo and redo per writer, all-or-nothing
//! marks, crash safety of the new paths, and a property test with two writers.

use crate::common;

use std::fs;

use common::*;
use serde_json::{Value, json};
use sm_core::EntityId;
use sm_engine::{Admit, EngineError, History, ProjectConfig, Workspace, WriterError, set_project_history};
use sm_op_api::{Hash256, Head, OpRecord, QuietControl, Rev};
use sm_protocol::{WriterContext, WriterReply};
use std::collections::BTreeMap;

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

fn project_snap(dir: &TempDir, name: &str, every: usize) -> (Workspace, std::path::PathBuf) {
    let p = dir.project(name);
    let (b, _) = builder();
    (b.snapshot_every(Some(every)).create(&p, ProjectConfig::new(name)).unwrap(), p)
}

fn snapshot_files(p: &std::path::Path) -> BTreeMap<String, Vec<u8>> {
    tree(p, false).into_iter().filter(|(k, _)| k.contains(".cache/snapshots")).collect()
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
    let (brick, _) =
        a.apply(&mut ws, "counter.create", json!({"name": "x", "initial": 0})).0.map(|r| (r.delta.outputs["counter"][0], ())).unwrap();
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

// ------------------------------------------------------------------ side branches, head-lost, adopt

#[test]
fn adopting_a_side_branch_moves_the_writer_and_the_old_head_is_lost_not_acted_for() {
    // Row 26.
    let dir = TempDir::new("tw-adopt");
    let (mut ws, _) = project(&dir, "adopt");
    let id = create(&mut ws, "c", 0);
    let v3 = create(&mut ws, "d", 0);
    let mut a = Agent::new("agent");
    a.look(&mut ws);
    ws.apply(&Add { id, delta: 1 }, &opts()).unwrap();
    let (r, rep) = a.add(&mut ws, id, 2); // conflicts with the user's step: lands on main.agent.1
    r.unwrap();
    assert_eq!(rep.head, Rev::Ref("main.agent.1".into()));
    let side = tip(&ws, "main.agent.1");
    let old_main = tip(&ws, "main");
    // The user adopts the side branch into main: not a fast-forward, so main's work is kept.
    let mut user = Agent::new("user");
    user.look(&mut ws);
    let (r, _) = ws.adopt_as(&user.ctx, "main.agent.1", "main");
    r.unwrap();
    assert_eq!(tip(&ws, "main"), side);
    assert_eq!(tip(&ws, "main.kept.1"), old_main, "nothing anyone did leaves the refs");
    assert!(!ws.timeline().refs().contains_key("main.agent.1"));
    assert_eq!(ws.session().head(), &Head::Ref("main".into()));
    assert_eq!(ws.session().position(), Some(side), "the shared HEAD follows the reset of the branch it stands on");
    assert_eq!(ws.state_hash(), ws.state_from_root(side).unwrap().hash());
    // A's next command: head-lost, nothing runs, A is moved to main (its tip is A's own node).
    let nodes = ws.timeline().len();
    let (r, rep) = a.add(&mut ws, v3, 1);
    match r.unwrap_err() {
        EngineError::Writer(WriterError::HeadLost { was, now, .. }) => {
            assert_eq!(was, "main.agent.1");
            assert_eq!(*now, main_rev());
        }
        e => panic!("{e}"),
    }
    assert_eq!(ws.timeline().len(), nodes, "nothing ran");
    assert_eq!(rep.head, main_rev());
    assert!(rep.moved.is_none(), "main's tip is A's own node: nothing moved");
    // The retry is clean.
    let (r, rep) = a.add(&mut ws, v3, 1);
    r.unwrap();
    assert!(rep.conflict.is_none() && rep.moved.is_none());
    // A fast-forward adopt keeps nothing aside.
    ws.fork("feature", None).unwrap();
    add(&mut ws, id, 9);
    ws.checkout(main_rev()).unwrap();
    let (r, _) = ws.adopt_as(&user.ctx, "feature", "main.kept.1");
    r.unwrap();
    assert!(!ws.timeline().refs().contains_key("main.kept.2"));
}

#[test]
fn delete_and_rename_respect_the_shared_head_and_the_writers_own_branch() {
    let dir = TempDir::new("tw-del");
    let (mut ws, _) = project(&dir, "del");
    let id = create(&mut ws, "c", 0);
    let mut a = Agent::new("agent");
    a.look(&mut ws);
    a.fork(&mut ws, "mine").0.unwrap();
    // A may not delete the branch the shared HEAD stands on, nor its own.
    let (r, _) = ws.delete_branch_as(&a.ctx, "main");
    assert!(matches!(r.unwrap_err(), EngineError::Writer(WriterError::BranchInUse(n)) if n == "main"));
    let (r, _) = ws.delete_branch_as(&a.ctx, "mine");
    assert_eq!(r.unwrap_err().code(), "head-on-branch");
    // The user deletes A's branch under it: A's next request is head-lost and loses nothing.
    ws.create_branch("spare", None).unwrap();
    ws.delete_branch("mine").unwrap();
    let (r, rep) = a.add(&mut ws, id, 1);
    assert_eq!(r.unwrap_err().code(), "head-lost");
    assert_eq!(rep.head, main_rev(), "a deleted `mine` has no shared part: the shared HEAD");
    let (r, _) = a.add(&mut ws, id, 1);
    r.unwrap();
    assert_eq!(total(&ws), 1);
}

#[test]
fn a_seen_the_server_does_not_know_is_refused_and_the_reply_resets_it_to_the_tip() {
    let dir = TempDir::new("tw-unk");
    let (mut ws, _) = project(&dir, "unk");
    let id = create(&mut ws, "c", 0);
    let mut a = Agent::new("agent");
    a.look(&mut ws);
    a.ctx.seen = Some(Rev::Node(Hash256([7; 32])));
    let nodes = ws.timeline().len();
    let (r, rep) = a.add(&mut ws, id, 1);
    assert_eq!(r.unwrap_err().code(), "seen-unknown");
    assert_eq!(ws.timeline().len(), nodes);
    assert_eq!(rep.seen, Rev::Node(tip(&ws, "main")), "the one case where seen advances without a list");
    let (r, _) = a.add(&mut ws, id, 1);
    r.unwrap();
    // A bad name, a `seen` that is a branch, and a head that is not there are bad requests.
    for ctx in [WriterContext::new("a.b"), WriterContext::new(""), {
        let mut c = WriterContext::new("x");
        c.seen = Some(Rev::Ref("main".into()));
        c
    }] {
        let (r, rep) = ws.apply_json_as(&ctx, "counter.add", json!({"id": id, "delta": 1}), &opts(), &QuietControl::new().control());
        assert_eq!(r.unwrap_err().code(), "bad-writer");
        assert!(rep.is_none());
    }
}

#[test]
fn a_command_that_fails_on_the_mesh_the_writer_saw_leaves_nothing_and_tells_what_changed() {
    // Attack 8: B creates V2; A, with `seen` from before, sizes V2 (it does not exist in A's view).
    let dir = TempDir::new("tw-fail");
    let (mut ws, _) = project(&dir, "fail");
    let _ = create(&mut ws, "c", 0);
    let mut a = Agent::new("agent");
    a.look(&mut ws);
    let v2 = create(&mut ws, "new", 0);
    let before = (ws.timeline().len(), ws.timeline().refs().clone(), ws.session().reflog().len(), shared(&ws));
    let (r, rep) = a.add(&mut ws, v2, 1);
    assert!(r.is_err());
    let c = rep.conflict.clone().expect("the conflict is named");
    assert_eq!(c.branch, None, "nothing is kept");
    assert!(c.uses.contains(&v2));
    assert_eq!(rep.head, main_rev(), "A stays where it was");
    assert!(rep.moved.as_ref().is_some_and(|m| m.listed && !m.born.is_empty()));
    assert_eq!(rep.seen, Rev::Node(tip(&ws, "main")), "A was told: a retry is checked against the tip");
    assert_eq!((ws.timeline().len(), ws.timeline().refs().clone(), ws.session().reflog().len(), shared(&ws)), before);
    // Told, A retries and it lands.
    let (r, rep) = a.add(&mut ws, v2, 1);
    r.unwrap();
    assert!(rep.conflict.is_none());
}

#[test]
fn a_literal_id_at_or_above_the_smaller_counter_is_ambiguous_after_a_renumbering() {
    // Rows 25 and 27: the counters of S and N differ.
    let dir = TempDir::new("tw-lit");
    let (mut ws, _) = project(&dir, "lit");
    let v1 = create(&mut ws, "c", 0);
    let mut a = Agent::new("agent");
    a.look(&mut ws);
    let (v2, _) = a.create(&mut ws, "mine");
    let mut b = Agent::new("bob");
    b.look(&mut ws);
    // B takes back A's brick (it undoes the tip: unlabelled steps are the user's, so use ws).
    ws.undo().unwrap();
    let ctl = QuietControl::new();
    let mut turn = ws.enter_writer(&a.ctx, &ctl.control()).unwrap();
    assert!(turn.needs_check());
    // next(S) = 3, next(N) = 2: V2 and above are ambiguous, V1 is not.
    assert!(ws.literal_id_ambiguous(&mut turn, v2).unwrap());
    assert!(!ws.literal_id_ambiguous(&mut turn, v1).unwrap());
    let _ = ws.leave_writer(turn);
    ws.flush().unwrap();
    let mut d = Agent::new("dan");
    d.look(&mut ws);
    create(&mut ws, "z", 0);
    let mut turn = ws.enter_writer(&d.ctx, &ctl.control()).unwrap();
    assert!(turn.needs_check());
    let next = ws.state().next_serial(sm_core::EntityKind::TopoBody);
    let lit = EntityId::new(sm_core::EntityKind::TopoBody, next - 1).unwrap();
    assert!(ws.literal_id_ambiguous(&mut turn, lit).unwrap(), "{lit}");
    let _ = ws.leave_writer(turn);
}

#[test]
fn statements_are_admitted_one_by_one_and_a_conflict_rolls_the_whole_script_back_then_reruns_it_on_s() {
    // The loop the script host runs (design 6.2), on the engine primitives.
    let dir = TempDir::new("tw-script");
    let (mut ws, p) = project(&dir, "script");
    let v1 = create(&mut ws, "one", 0);
    let v2 = create(&mut ws, "two", 0);
    let mut a = Agent::new("agent");
    a.look(&mut ws);
    ws.apply(&Add { id: v2, delta: 1 }, &opts()).unwrap(); // the user's step on V2
    let script = [("counter.add", json!({"id": v1, "delta": 1})), ("counter.add", json!({"id": v2, "delta": 5}))];
    let files = tree(&p, false);
    let main_before = tip(&ws, "main");
    let ctl = QuietControl::new();
    let mut turn = ws.enter_writer(&a.ctx, &ctl.control()).unwrap();
    let mark = ws.mark();
    let mut conflict = None;
    for (k, (op, params)) in script.iter().enumerate() {
        let rec = OpRecord::new(*op, 1, params.clone()).unwrap();
        match ws.admit(&mut turn, &rec).unwrap() {
            Admit::Clean => {
                ws.apply_json_with(op, params.clone(), &opts(), &ctl.control()).unwrap();
            }
            Admit::Conflict(m) => {
                conflict = Some((k, m));
                break;
            }
            _ => unreachable!(),
        }
    }
    let (k, m) = conflict.expect("statement 1 uses V2, which the user changed");
    assert_eq!(k, 1);
    assert_eq!(tree(&p, false), files, "nothing saved meanwhile");
    ws.rollback(mark).unwrap();
    assert_eq!(tip(&ws, "main"), main_before);
    // The whole script again on S, kept on a side branch if it succeeds.
    ws.divert(&mut turn, m, |ws| {
        for (op, params) in &script {
            ws.apply_json_with(op, params.clone(), &opts(), &ctl.control())?;
        }
        Ok(())
    })
    .unwrap();
    turn.set_statement("script.smesh:2:1");
    let rep = ws.leave_writer(turn);
    ws.flush().unwrap();
    let c = rep.conflict.unwrap();
    assert_eq!((c.branch.as_deref(), c.statement.as_deref()), (Some("main.agent.1"), Some("script.smesh:2:1")));
    assert_eq!(tip(&ws, "main"), main_before, "main is untouched");
    let side = Rev::Ref("main.agent.1".into());
    assert_eq!((row(&mut ws, &side, v1).unwrap().value, row(&mut ws, &side, v2).unwrap().value), (1, 5));
    assert_eq!((row(&mut ws, &main_rev(), v1).unwrap().value, row(&mut ws, &main_rev(), v2).unwrap().value), (0, 1));
}

#[test]
fn nothing_is_saved_while_a_turn_is_open_and_the_shared_head_files_stay_the_default_writers() {
    let dir = TempDir::new("tw-hold");
    let (mut ws, p) = project(&dir, "hold");
    let id = create(&mut ws, "c", 0);
    add(&mut ws, id, 1);
    ws.undo().unwrap();
    let mut a = Agent::new("agent");
    a.look(&mut ws);
    a.fork(&mut ws, "mine").0.unwrap();
    let head_file = fs::read(p.join(".cache/HEAD")).unwrap();
    let redo_file = fs::read(p.join(".cache/redo.json")).unwrap();
    let before = tree(&p, false);
    let ctl = QuietControl::new();
    let turn_ctx = a.ctx.clone();
    let mut turn = ws.enter_writer(&turn_ctx, &ctl.control()).unwrap();
    ws.apply_json_with("counter.add", json!({"id": id, "delta": 3}), &opts(), &ctl.control()).unwrap();
    assert_eq!(tree(&p, false), before, "autosave is held back inside the turn");
    assert!(ws.held());
    let _ = ws.admit(&mut turn, &OpRecord::new("counter.add", 1, json!({"id": id, "delta": 3})).unwrap());
    let rep = ws.leave_writer(turn);
    assert!(!ws.held());
    ws.flush().unwrap();
    // The new node and A's branch are on disk; `.cache/HEAD` and the redo stack are still the user's.
    assert_ne!(tree(&p, false), before);
    assert_eq!(fs::read(p.join(".cache/HEAD")).unwrap(), head_file);
    assert_eq!(fs::read(p.join(".cache/redo.json")).unwrap(), redo_file);
    assert_eq!(rep.head, Rev::Ref("mine".into()));
    assert_eq!(ws.session().head(), &Head::Ref("main".into()));
    assert!(!ws.status().dirty);
}

// ------------------------------------------------------------------ a single writer

#[test]
fn a_lone_named_writer_gets_the_same_nodes_refs_files_and_replies_as_before() {
    let dir = TempDir::new("tw-lone");
    // `snapshot_every` is set: the writer's skipped snapshots are taken after its save, so the
    // `.cache/snapshots` of both projects are the same files.
    let (mut plain, pp) = project_snap(&dir, "plain", 2);
    let (mut lone, lp) = project_snap(&dir, "lone", 2);
    let mut a = Agent::new("agent");
    a.look(&mut lone);
    let no_news = |rep: &WriterReply| assert!(rep.moved.is_none() && rep.conflict.is_none(), "{rep:?}");
    let id = create(&mut plain, "c", 0);
    let (id2, rep) = a.create(&mut lone, "c");
    no_news(&rep);
    assert_eq!(id, id2);
    for step in 0..12 {
        match step % 6 {
            0 | 1 | 4 => {
                let p = plain.apply(&Add { id, delta: step }, &opts()).unwrap();
                let (l, rep) = a.add(&mut lone, id, step);
                no_news(&rep);
                let l = l.unwrap();
                assert_eq!((p.node, p.state), (l.node, l.state));
            }
            2 => {
                plain.undo().unwrap();
                let (r, rep) = a.undo(&mut lone);
                r.unwrap();
                no_news(&rep);
            }
            3 => {
                plain.redo().unwrap();
                let (r, rep) = a.redo(&mut lone);
                r.unwrap();
                no_news(&rep);
            }
            _ => {
                let p = plain.apply(&ScaleGain { id, factor: 2.0 }, &opts()).unwrap();
                let (l, rep) = a.apply(&mut lone, "counter.scale_gain", json!({"id": id, "factor": 2.0}));
                no_news(&rep);
                assert_eq!(p.node, l.unwrap().node);
            }
        }
        assert_eq!(plain.timeline().refs(), lone.timeline().refs());
        assert_eq!(plain.state_hash(), lone.state_hash());
        assert_eq!(tree(&pp, true).keys().collect::<Vec<_>>(), tree(&lp, true).keys().collect::<Vec<_>>());
        assert_eq!(snapshot_files(&pp), snapshot_files(&lp), "step {step}");
    }
    assert!(!snapshot_files(&lp).is_empty(), "the run took persisted snapshots");
    // Same committed files, byte for byte; the same shared HEAD.
    let strip = |m: BTreeMap<String, Vec<u8>>| -> BTreeMap<String, Vec<u8>> {
        m.into_iter().filter(|(k, _)| !k.contains("project.toml")).collect()
    };
    assert_eq!(strip(tree(&pp, true)), strip(tree(&lp, true)));
    assert_eq!(fs::read(pp.join(".cache/HEAD")).unwrap(), fs::read(lp.join(".cache/HEAD")).unwrap());
    // A lone writer's own undo does not touch the shared redo stack file, while the plain
    // workspace's does: that is the one `.cache` difference (and the `writer` label in the log).
    let log = fs::read_to_string(lp.join(".cache/reflog.jsonl")).unwrap();
    assert!(log.contains("\"writer\":\"agent\""));
    assert!(!fs::read_to_string(pp.join(".cache/reflog.jsonl")).unwrap().contains("writer"));
}

#[test]
fn a_snapshot_skipped_inside_a_mark_is_taken_after_the_save_and_one_of_a_rolled_back_node_never() {
    let dir = TempDir::new("tw-snapmark");
    let (mut ws, p) = project_snap(&dir, "snapmark", 2);
    let id = create(&mut ws, "c", 0);
    // Rolled back: the node at depth 2 is gone, no snapshot is taken, none is owed.
    let m = ws.mark();
    ws.apply(&Add { id, delta: 1 }, &opts()).unwrap();
    ws.rollback(m).unwrap();
    ws.flush().unwrap();
    assert!(snapshot_files(&p).is_empty());
    // Kept: nothing is written inside the mark; the snapshot comes with the flush.
    let m = ws.mark();
    let n = ws.apply(&Add { id, delta: 2 }, &opts()).unwrap().node;
    assert!(snapshot_files(&p).is_empty());
    ws.release(m);
    ws.flush().unwrap();
    let files = snapshot_files(&p);
    assert_eq!(files.len(), 1, "{:?}", files.keys());
    assert!(files.keys().next().unwrap().contains(&n.to_string()), "keyed by the node");
}

#[test]
fn a_rolled_back_mark_puts_the_kept_stale_redo_stack_back() {
    let dir = TempDir::new("tw-stale3");
    let (mut ws, p) = project(&dir, "stale3");
    let id = create(&mut ws, "c", 0);
    add(&mut ws, id, 1);
    ws.undo().unwrap();
    let mut a = Agent::new("agent");
    a.look(&mut ws);
    a.add(&mut ws, id, 5).0.unwrap();
    ws.close().unwrap();
    let (b, _) = builder();
    let mut ws = b.open(&p).unwrap();
    let kept = fs::read(p.join(".cache/redo.json")).unwrap();
    assert!(String::from_utf8_lossy(&kept).contains('"') || kept.len() > 2, "a stack is kept");
    // A script by the user: an op clears the kept stack, then it fails and is rolled back.
    let m = ws.mark();
    ws.apply(&Add { id, delta: 2 }, &opts()).unwrap();
    ws.rollback(m).unwrap();
    ws.save().unwrap();
    assert_eq!(fs::read(p.join(".cache/redo.json")).unwrap(), kept, "the kept stack is still on disk");
    // A kept mark does clear it (the user did act).
    let m = ws.mark();
    ws.apply(&Add { id, delta: 2 }, &opts()).unwrap();
    ws.release(m);
    ws.save().unwrap();
    assert_ne!(fs::read(p.join(".cache/redo.json")).unwrap_or_default(), kept);
}

// ------------------------------------------------------------------ the default writer with --seen

#[test]
fn the_default_writer_with_seen_conflicts_to_a_side_branch_and_the_shared_head_moves_to_it() {
    let dir = TempDir::new("tw-def");
    let (mut ws, p) = project(&dir, "def");
    let v1 = create(&mut ws, "one", 0);
    let v2 = create(&mut ws, "two", 0);
    let seen = Rev::Node(ws.session().position().unwrap());
    let mut bob = Agent::new("bob");
    bob.look(&mut ws);
    let nb = bob.add(&mut ws, v1, 1).0.unwrap().node;
    let ctl = QuietControl::new();
    // An independent change lands in place, unlabelled, and the reply lists what bob did.
    let (r, rep) = ws.apply_json_seen(Some(&seen), "counter.add", json!({"id": v2, "delta": 2}), &opts(), &ctl.control());
    let n2 = r.unwrap().node;
    let rep = rep.unwrap();
    assert!(rep.conflict.is_none());
    assert_eq!(ws.timeline().get(n2).unwrap().body.parent, Some(nb));
    assert_eq!(rep.head, main_rev());
    let m = rep.moved.expect("bob's step is listed");
    assert_eq!(m.steps.len(), 1);
    assert_eq!(m.steps[0].writer.as_deref(), Some("bob"));
    assert_eq!(ws.step_owner(n2), None);
    // A command on what bob changed conflicts: a side branch the shared HEAD moves to.
    let seen = Rev::Node(n2);
    bob.look(&mut ws);
    let nb2 = bob.add(&mut ws, v1, 10).0.unwrap().node;
    let main_tip = tip(&ws, "main");
    assert_eq!(main_tip, nb2);
    let (r, rep) = ws.apply_json_seen(Some(&seen), "counter.add", json!({"id": v1, "delta": 5}), &opts(), &ctl.control());
    let hit = r.unwrap();
    let rep = rep.unwrap();
    let c = rep.conflict.expect("a conflict");
    assert_eq!(c.branch.as_deref(), Some("main.user.1"));
    assert_eq!(ws.session().head(), &Head::Ref("main.user.1".into()));
    assert_eq!(rep.head, Rev::Ref("main.user.1".into()));
    assert_eq!(tip(&ws, "main"), main_tip, "the shared branch is untouched");
    assert_eq!(row(&mut ws, &main_rev(), v1).unwrap().value, 11);
    assert_eq!(row(&mut ws, &Rev::Ref("main.user.1".into()), v1).unwrap().value, 6, "v1 is 1 at the mesh the user saw, plus 5");
    assert_eq!(ws.step_owner(hit.node), None, "unlabelled");
    assert!(!ws.status().dirty);
    // On disk: HEAD is the side branch; a cold open agrees.
    ws.close().unwrap();
    assert!(!fs::read_to_string(p.join(".cache/reflog.jsonl")).unwrap().contains("\"writer\":\"user\""));
    let (b, _) = builder();
    let cold = b.open(&p).unwrap();
    assert_eq!(cold.session().head(), &Head::Ref("main.user.1".into()));
    assert_eq!(cold.timeline().refs()["main.user.1"], hit.node);
}

#[test]
fn the_default_writer_without_seen_is_the_plain_call() {
    let dir = TempDir::new("tw-def0");
    let (mut plain, pp) = project(&dir, "plain");
    let (mut seen, sp) = project(&dir, "seen");
    let id = create(&mut plain, "c", 0);
    assert_eq!(create(&mut seen, "c", 0), id);
    let ctl = QuietControl::new();
    for d in 1..4 {
        let a = plain.apply(&Add { id, delta: d }, &opts()).unwrap();
        let (r, rep) = seen.apply_json_seen(None, "counter.add", json!({"id": id, "delta": d}), &opts(), &ctl.control());
        assert_eq!((a.node, a.state), {
            let r = r.unwrap();
            (r.node, r.state)
        });
        let rep = rep.unwrap();
        assert!(rep.moved.is_none() && rep.conflict.is_none());
    }
    plain.undo().unwrap();
    let (r, rep) = seen.undo_seen(None);
    r.unwrap();
    assert!(rep.unwrap().moved.is_none());
    assert_eq!(plain.timeline().refs(), seen.timeline().refs());
    let strip = |m: BTreeMap<String, Vec<u8>>| -> BTreeMap<String, Vec<u8>> {
        m.into_iter().filter(|(k, _)| !k.contains("project.toml")).collect()
    };
    assert_eq!(strip(tree(&pp, false)), strip(tree(&sp, false)));
}

#[test]
fn the_default_writers_undo_with_seen_owns_the_unlabelled_steps() {
    let dir = TempDir::new("tw-def2");
    let (mut ws, _) = project(&dir, "def2");
    let id = create(&mut ws, "c", 0);
    let mine = add(&mut ws, id, 1);
    let seen = Rev::Node(mine);
    let mut bob = Agent::new("bob");
    bob.look(&mut ws);
    // Bob builds on top of the user's step: undo with seen is refused, nothing changes.
    let bn = bob.add(&mut ws, id, 2).0.unwrap().node;
    let before = shared(&ws);
    let (r, rep) = ws.undo_seen(Some(&seen));
    assert_eq!(r.unwrap_err().code(), "undo-built-on");
    assert_eq!(shared(&ws), before);
    assert!(rep.is_some());
    // Bob takes his step back; now the user's undo (seen at the tip) takes the user's own step,
    // and redo brings it back.
    bob.undo(&mut ws).0.unwrap();
    let tipn = Rev::Node(ws.session().position().unwrap());
    assert_eq!(ws.session().position(), Some(mine));
    let (r, _) = ws.undo_seen(Some(&tipn));
    r.unwrap();
    assert_eq!(total(&ws), 0);
    let (r, rep) = ws.redo_seen(Some(&Rev::Node(ws.session().position().unwrap())));
    r.unwrap();
    assert_eq!(total(&ws), 1);
    assert_eq!(rep.unwrap().head, main_rev());
    let _ = bn;
    // A seen the timeline does not know is refused and the reply carries the tip.
    let (r, rep) = ws.undo_seen(Some(&Rev::Node(Hash256::of(b"nope"))));
    assert_eq!(r.unwrap_err().code(), "seen-unknown");
    assert_eq!(rep.unwrap().seen, Rev::Node(mine));
}

// ------------------------------------------------------------------ project history lock order

#[test]
fn the_offline_history_switch_takes_the_lock_before_it_reads_the_config() {
    let dir = TempDir::new("tw-hist");
    let (ws, p) = project(&dir, "hist");
    // A path that is no project: refused before any lock file exists.
    let nope = dir.project("nope");
    fs::create_dir_all(&nope).unwrap();
    assert_eq!(set_project_history(&nope, History::Process).unwrap_err().code(), "not-a-project");
    assert!(!nope.join(".cache").exists());
    // A running engine holds the lock: a real change is refused and nothing is touched.
    let toml = fs::read(p.join("project.toml")).unwrap();
    assert_eq!(set_project_history(&p, History::Process).unwrap_err().code(), "locked");
    assert_eq!(fs::read(p.join("project.toml")).unwrap(), toml);
    // No change asked: answered from the file, as before, even while locked.
    assert_eq!(set_project_history(&p, History::Path).unwrap(), History::Path);
    ws.close().unwrap();
    assert_eq!(set_project_history(&p, History::Process).unwrap(), History::Path);
    // The value that is read is the one under the lock: a second call sees the first's result.
    assert_eq!(set_project_history(&p, History::Path).unwrap(), History::Process);
    assert_eq!(sm_engine::project_history(&p).unwrap(), History::Path);
}

// ------------------------------------------------------------------ the kept stale redo stack

#[test]
fn a_stale_redo_stack_survives_a_restart_and_works_again_when_it_fits() {
    let dir = TempDir::new("tw-stale");
    let (mut ws, p) = project(&dir, "stale");
    let id = create(&mut ws, "c", 0);
    add(&mut ws, id, 1);
    ws.undo().unwrap();
    let redo_file = fs::read(p.join(".cache/redo.json")).unwrap();
    let mut a = Agent::new("agent");
    a.look(&mut ws);
    a.add(&mut ws, id, 5).0.unwrap();
    ws.close().unwrap();
    // Restart (the idle server): the user's stack does not fit the tip any more.
    let (b, _) = builder();
    let mut ws = b.open(&p).unwrap();
    assert!(ws.session().redo_stack().is_empty());
    assert_eq!(fs::read(p.join(".cache/redo.json")).unwrap(), redo_file, "the stale stack is written back unchanged");
    let e = ws.redo().unwrap_err();
    assert_eq!(e.code(), "nothing-to-redo");
    assert!(e.to_string().contains("counter.add"), "{e}");
    // The agent's step is taken back (by the user's own undo here): the kept stack fits again.
    ws.undo().unwrap();
    assert!(ws.session().redo_stack().is_empty() || ws.session().redo_stack().len() == 1);
    ws.redo().unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn a_new_op_by_the_user_clears_the_kept_stale_stack() {
    let dir = TempDir::new("tw-stale2");
    let (mut ws, p) = project(&dir, "stale2");
    let id = create(&mut ws, "c", 0);
    add(&mut ws, id, 1);
    ws.undo().unwrap();
    let mut a = Agent::new("agent");
    a.look(&mut ws);
    a.add(&mut ws, id, 5).0.unwrap();
    ws.close().unwrap();
    let (b, _) = builder();
    let mut ws = b.open(&p).unwrap();
    add(&mut ws, id, 2);
    let redo = fs::read_to_string(p.join(".cache/redo.json")).unwrap_or_default();
    assert!(redo.trim().is_empty() || redo.trim() == "[]", "{redo}");
    assert_eq!(ws.redo().unwrap_err().code(), "nothing-to-redo");
}

// ------------------------------------------------------------------ the property: two writers

/// One random step: who acts (0, 1: named writers; 2: the user on the shared HEAD), what, and
/// a pick.
type Step = (u8, u8, u16);

#[derive(Default, Debug, Clone, PartialEq, Eq)]
struct Stats {
    commands: u32,
    clean_on_moved_tip: u32,
    diverted: u32,
    reborn_diverted: u32,
    gone_diverted: u32,
    refused: u32,
    undone: u32,
    redone: u32,
    checked: u32,
}

fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &dest);
        } else {
            fs::copy(e.path(), dest).unwrap();
        }
    }
}

/// The node on the path from `at` to the root whose delta created `id` (it is live there and
/// not in the parent). Computed from states only: independent of `changes_since`.
fn creator(ws: &mut Workspace, at: Option<Hash256>, id: EntityId) -> Option<Hash256> {
    let mut cur = at;
    let live = |ws: &mut Workspace, n: Option<Hash256>| {
        let rev = n.map_or(Rev::Empty, Rev::Node);
        ws.state_at(&rev).unwrap().layer::<CounterLayer>().unwrap().counters.get(id).is_some()
    };
    if !live(ws, cur) {
        return None;
    }
    while let Some(h) = cur {
        let parent = ws.timeline().get(h).unwrap().body.parent;
        if !live(ws, parent) {
            return Some(h);
        }
        cur = parent;
    }
    None
}

/// The id a pick names: `999` is the newest id (the one made last), any other is an index.
fn choose(ids: &[EntityId], pick: u16) -> EntityId {
    if pick == 999 { *ids.last().unwrap() } else { ids[pick as usize % ids.len()] }
}

fn seen_node(a: &Agent) -> Option<Option<Hash256>> {
    match &a.ctx.seen {
        Some(Rev::Node(h)) => Some(Some(*h)),
        Some(Rev::Empty) => Some(None),
        _ => None,
    }
}

fn counters_at(ws: &mut Workspace, at: Option<Hash256>) -> Vec<(EntityId, (String, i64, u64))> {
    let rev = at.map_or(Rev::Empty, Rev::Node);
    let s = ws.state_at(&rev).unwrap();
    s.layer::<CounterLayer>().unwrap().counters.iter().map(|(i, c)| (i, (c.name.clone(), c.value, c.gain.to_bits()))).collect()
}

/// Run the steps; after every step check disk = memory = cold replay, and that no command acted
/// on an entity other than the one its writer saw. Returns the trace of state hashes.
fn two_writers_run(steps: &[Step]) -> (Vec<Hash256>, Stats) {
    let dir = TempDir::new("tw-prop");
    let (mut ws, p) = project(&dir, "prop");
    let mut agents = [Agent::new("alpha"), Agent::new("beta")];
    create(&mut ws, "seed", 0);
    for a in &mut agents {
        a.look(&mut ws);
    }
    let (mut trace, mut st) = (Vec::new(), Stats::default());
    for (n, &(who, kind, pick)) in steps.iter().enumerate() {
        let refs_before = ws.timeline().refs().clone();
        let shared_before = ws.state_hash();
        let mut err = false;
        if who == 2 {
            // The user, on the shared HEAD.
            let at = ws.session().position();
            let ids: Vec<_> = counters_at(&mut ws, at).into_iter().map(|(i, _)| i).collect();
            let r = match kind % 10 {
                0 => ws.apply_json("counter.create", json!({"name": format!("u{n}"), "initial": 0}), &opts()).map(|_| ()),
                1..=3 if !ids.is_empty() => ws.apply(&Add { id: choose(&ids, pick), delta: 1 }, &opts()).map(|_| ()),
                8 if !ids.is_empty() => ws.apply(&Delete { id: choose(&ids, pick) }, &opts()).map(|_| ()),
                4 => ws.undo(),
                5 => ws.redo(),
                6 => ws.fork(&format!("u{n}"), None),
                7 => {
                    let names: Vec<_> = ws.timeline().refs().keys().cloned().collect();
                    ws.checkout(Rev::Ref(names[pick as usize % names.len()].clone()))
                }
                _ => Ok(()),
            };
            err = r.is_err();
        } else {
            let a = &mut agents[who as usize];
            let base = seen_node(a);
            let name = a.ctx.name.clone();
            let names: Vec<_> = ws.timeline().refs().keys().cloned().collect();
            let ids: Vec<_> = match base {
                Some(b) => counters_at(&mut ws, b).into_iter().map(|(i, _)| i).collect(),
                None => vec![],
            };
            let tip_before = ws.session().position();
            // Where the writer's head stands now (N): `None` for a detached head.
            let writer_tip = match &a.ctx.head {
                Some(Rev::Ref(r)) => ws.timeline().refs().get(r).copied().map(Some),
                _ => None,
            };
            match kind % 10 {
                k @ (1..=3 | 8) if !ids.is_empty() => {
                    let x = choose(&ids, pick);
                    let base = base.unwrap();
                    // Identity at the writer's base, and content there.
                    let want = creator(&mut ws, base, x);
                    let row_at_base = counters_at(&mut ws, base).into_iter().find(|(i, _)| *i == x).map(|(_, c)| c);
                    let on_moved_tip = Some(base) != Some(tip_before) && a.ctx.head.is_some();
                    // The oracle's class of this command, from states alone (not `changes_since`):
                    // N is where the writer's head stands. `reborn`: x is live at N but made by
                    // another step than at S (the id was reused). `gone`: x is not live at N.
                    let (reborn, gone) = match writer_tip {
                        Some(n_tip) if n_tip != base => {
                            let at_n = creator(&mut ws, n_tip, x);
                            (at_n.is_some() && at_n != want, at_n.is_none())
                        }
                        _ => (false, false),
                    };
                    let (r, rep) =
                        if k == 8 { a.apply(&mut ws, "counter.delete", json!({"id": x})) } else { a.add(&mut ws, x, i64::from(k)) };
                    st.commands += 1;
                    match r {
                        Ok(rep_ok) => {
                            // Where the command ran: the parent of the node it made.
                            let parent = ws.timeline().get(rep_ok.node).unwrap().body.parent;
                            let got = creator(&mut ws, parent, x);
                            assert_eq!(got, want, "step {n}: {name} acted on a different entity than the one it saw ({x})");
                            let row_there = counters_at(&mut ws, parent).into_iter().find(|(i, _)| *i == x).map(|(_, c)| c);
                            assert_eq!(row_there, row_at_base, "step {n}: content differs where the command ran");
                            st.checked += 1;
                            if reborn || gone {
                                assert!(rep.conflict.is_some(), "step {n}: {name}'s command on a reused or gone id ran in place");
                            }
                            if rep.conflict.is_some() {
                                st.diverted += 1;
                                st.reborn_diverted += u32::from(reborn);
                                st.gone_diverted += u32::from(gone);
                            } else if on_moved_tip && rep.moved.is_some() {
                                st.clean_on_moved_tip += 1;
                            }
                        }
                        Err(_) => {
                            err = true;
                            st.refused += 1;
                        }
                    }
                }
                0 => {
                    let (r, _) = a.apply(&mut ws, "counter.create", json!({"name": format!("{name}{n}"), "initial": 0}));
                    err = r.is_err();
                }
                4 => {
                    let (r, _) = a.undo(&mut ws);
                    err = r.is_err();
                    st.undone += u32::from(!err);
                }
                5 => {
                    let (r, _) = a.redo(&mut ws);
                    err = r.is_err();
                    st.redone += u32::from(!err);
                }
                6 => {
                    let (r, _) = a.fork(&mut ws, &format!("{name}-f{n}"));
                    err = r.is_err();
                }
                7 => {
                    let (r, _) = a.checkout(&mut ws, Rev::Ref(names[pick as usize % names.len()].clone()));
                    err = r.is_err();
                }
                _ => {
                    a.look(&mut ws);
                }
            }
        }
        // A refused request moved nothing (the shared HEAD's refs and state are as they were).
        if err && who == 2 {
            assert_eq!(ws.timeline().refs(), &refs_before, "step {n}");
            assert_eq!(ws.state_hash(), shared_before, "step {n}");
        }
        // disk = memory = cold replay.
        assert!(!ws.status().dirty, "step {n}: saved");
        let cold_dir = dir.project(&format!("cold{n}"));
        copy_tree(&p, &cold_dir);
        let (b, _) = builder();
        let mut cold = b.open(&cold_dir).unwrap_or_else(|e| panic!("step {n}: cold open: {e}"));
        assert_eq!(cold.timeline().refs(), ws.timeline().refs(), "step {n}: refs");
        assert_eq!(cold.session().head(), ws.session().head(), "step {n}: HEAD");
        assert_eq!(cold.state_hash(), ws.state_hash(), "step {n}: state");
        for (name, tip) in ws.timeline().refs().clone() {
            let replayed = ws.state_from_root(tip).unwrap().hash();
            assert_eq!(cold.state_at(&Rev::Ref(name.clone())).unwrap().hash(), replayed, "step {n}: {name}");
            assert_eq!(ws.state_at(&Rev::Ref(name)).unwrap().hash(), replayed, "step {n}");
        }
        drop(cold);
        fs::remove_dir_all(&cold_dir).unwrap();
        trace.push(ws.state_hash());
        let mut refs: Vec<_> = ws.timeline().refs().iter().map(|(k, v)| format!("{k}={v}")).collect();
        refs.sort();
        trace.push(Hash256::of(refs.join(",").as_bytes()));
    }
    (trace, st)
}

fn lcg(seed: u64, n: usize) -> Vec<Step> {
    let mut x = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    let mut out: Vec<Step> = Vec::new();
    while out.len() < n {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let r = x >> 33;
        // `w` makes a change, `o` (another named writer) holds the id it changes.
        let w = (r % 3) as u8;
        let o = if w == 0 { 1 } else { 0 };
        if r.is_multiple_of(7) {
            if (r >> 20).is_multiple_of(2) {
                // id reuse: w creates, o looks, w undoes and creates again (the same id, another
                // entity), o changes the id it saw.
                out.extend([(w, 0, 0), (o, 9, 0), (w, 4, 0), (w, 0, 0), (o, 1, 999)]);
            } else {
                // retirement: w creates, o looks, w deletes it, o changes it.
                out.extend([(w, 0, 0), (o, 9, 0), (w, 8, 999), (o, 2, 999)]);
            }
            continue;
        }
        let s = (w, ((r >> 4) % 10) as u8, ((r >> 8) % 1000) as u16);
        out.push(s);
        // An undo is often followed by the same writer's redo.
        if s.1 == 4 && r.is_multiple_of(2) {
            out.push((s.0, 5, 0));
        }
    }
    out.truncate(n);
    out
}

proptest::proptest! {
    #![proptest_config(sm_testkit::strategies::config(
        std::env::var("PROPTEST_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(12),
    ))]

    #[test]
    fn two_writers_random_steps_keep_disk_memory_and_cold_replay_equal_and_identities(
        steps in proptest::collection::vec((0u8..3, 0u8..10, 0u16..1000), 1..24),
    ) {
        let (trace, _) = two_writers_run(&steps);
        proptest::prop_assert!(!trace.is_empty());
    }
}

#[test]
fn the_random_two_writer_runs_are_not_vacuous_and_equal_for_one_and_many_threads() {
    let run = |threads: usize| {
        rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap().install(|| {
            let mut all = Vec::new();
            let mut st = Stats::default();
            for seed in 0..16 {
                let (t, s) = two_writers_run(&lcg(seed, 40));
                all.push(t);
                st.commands += s.commands;
                st.clean_on_moved_tip += s.clean_on_moved_tip;
                st.diverted += s.diverted;
                st.reborn_diverted += s.reborn_diverted;
                st.gone_diverted += s.gone_diverted;
                st.refused += s.refused;
                st.undone += s.undone;
                st.redone += s.redone;
                st.checked += s.checked;
            }
            (all, st)
        })
    };
    let (one, s1) = run(1);
    let (many, sn) = run(4);
    assert_eq!(one, many, "bit-identical for 1 and N threads");
    assert_eq!(s1, sn);
    eprintln!("{s1:?}");
    assert!(s1.checked > 20, "{s1:?}");
    assert!(s1.clean_on_moved_tip > 0, "a clean command on a moved tip: {s1:?}");
    assert!(s1.diverted > 0, "a diverted command: {s1:?}");
    assert!(s1.undone > 0 && s1.redone > 0, "{s1:?}");
    assert!(s1.reborn_diverted > 0, "a command whose id was reused is diverted: {s1:?}");
    assert!(s1.gone_diverted > 0, "a command whose id was retired is diverted: {s1:?}");
}

#[test]
fn default_writer_failed_divert_keeps_the_stale_redo_stack() {
    let dir = TempDir::new("def-stale");
    let p = dir.project("p");
    let (b, _) = builder();
    let mut ws = b.create(&p, sm_engine::ProjectConfig::new("p")).unwrap();
    let id = create(&mut ws, "c", 0);
    add(&mut ws, id, 1);
    ws.undo().unwrap();
    let seen = Rev::Node(ws.session().position().unwrap());
    let ctx = WriterContext::new("agent");
    let (r, _) = ws.apply_json_as(&ctx, "counter.add", json!({"id": id, "delta": 5}), &opts(), &sm_op_api::QuietControl::new().control());
    r.unwrap();
    ws.close().unwrap();
    let (b, _) = builder();
    let mut ws = b.open(&p).unwrap();
    let kept = fs::read(p.join(".cache/redo.json")).unwrap();
    // The user, with --seen, runs a two-statement script that conflicts and then fails on S.
    let mut turn = ws.enter_default(Some(&seen)).unwrap();
    let rec = OpRecord::new("counter.add", 1, json!({"id": id, "delta": 2})).unwrap();
    let Admit::Conflict(m) = ws.admit(&mut turn, &rec).unwrap() else { panic!("conflict expected") };
    let r: Result<(), EngineError> = ws.divert(&mut turn, m, |ws| {
        ws.apply(&Add { id, delta: 2 }, &opts())?;
        Err(EngineError::BadRequest("statement 2 failed".into()))
    });
    assert!(r.is_err());
    let _ = ws.leave_default(turn);
    ws.flush().unwrap();
    ws.save().unwrap();
    assert_eq!(fs::read(p.join(".cache/redo.json")).unwrap_or_default(), kept, "kept stale redo stack lost by a rolled-back divert");
}

// ------------------------------------------------------------------ the seam with the journal (W6-8 combine)

/// A project where writers made side branches (a conflict), forked, undid their own steps and
/// were refused a ref edit of the shared branch exports a complete journal that replays to the
/// same refs, under both history settings and after a reopen.
#[test]
fn a_project_with_writers_side_branches_exports_a_complete_journal_that_replays() {
    use sm_engine::{ProcessSource, ScriptCheck, ScriptOptions, ScriptView};
    for history in [History::Path, History::Process] {
        let dir = TempDir::new("tw-journal");
        let p = dir.project("j");
        let (b, _) = builder();
        let mut cfg = ProjectConfig::new("j");
        cfg.history = history;
        let mut ws = b.create(&p, cfg).unwrap();
        let seed = create(&mut ws, "seed", 0);
        let (mut a, mut bob) = (Agent::new("agent"), Agent::new("bob"));
        a.look(&mut ws);
        bob.look(&mut ws);
        // Hazard (a): the agent's command conflicts and lands on main.agent.1.
        let (brick, _) = a.create(&mut ws, "brick");
        ws.undo().unwrap();
        let _ = create(&mut ws, "sphere", 5);
        let (r, rep) = a.add(&mut ws, brick, 7);
        r.unwrap();
        assert_eq!(rep.conflict.and_then(|c| c.branch).as_deref(), Some("main.agent.1"));
        a.add(&mut ws, brick, 1).0.unwrap();
        // Bob forks, works and undoes his own step; the user works on main; the agent undoes.
        bob.fork(&mut ws, "alt").0.unwrap();
        bob.add(&mut ws, seed, 3).0.unwrap();
        bob.add(&mut ws, seed, 4).0.unwrap();
        bob.undo(&mut ws).0.unwrap();
        add(&mut ws, seed, 2);
        a.undo(&mut ws).0.unwrap();
        // A named writer may not delete the branch the shared HEAD stands on.
        let (r, _) = ws.delete_branch_as(&bob.ctx, "main");
        assert!(r.is_err(), "deleting the shared branch is refused");
        let before = shared(&ws);
        let opts = ScriptOptions { view: ScriptView::Journal, verify: true, check: ScriptCheck::Every, ..ScriptOptions::default() };
        let j = ws.export_script(&opts).unwrap();
        assert!(j.complete, "{history:?}\n{}", j.text);
        assert!(!j.text.contains("NOT REPRODUCED") && j.notes.is_empty(), "{history:?}\n{}", j.text);
        assert_eq!(j.verified, Some(true), "{history:?}\n{}", j.text);
        assert_eq!(j.refs, ws.status().branches, "{history:?}\n{}", j.text);
        assert!(j.refs.contains_key("main.agent.1") && j.refs.contains_key("alt"), "{:?}", j.refs);
        assert_eq!(shared(&ws), before, "exporting moves nothing");
        if history == History::Path {
            // The checkout's own log: each writer's steps from its own HEAD, then back to the shared one.
            assert!(j.text.contains("timeline.checkout(\"main.agent.1\")\ntimeline.undo()"), "{}", j.text);
            assert!(j.text.ends_with("timeline.checkout(\"main\")\n"), "{}", j.text);
        }
        if history == History::Process {
            assert_eq!(j.source, Some(ProcessSource::Durable));
            ws.close().unwrap();
            let (b, _) = builder();
            let ws = b.open(&p).unwrap();
            let again = ws.export_script(&opts).unwrap();
            assert!(again.complete && again.verified == Some(true), "{}", again.text);
            assert_eq!(again.text, j.text, "a reopen exports the same journal");
        }
    }
}

/// The other paths into a two-writer journal: the default writer's own conflict (`--seen`, an
/// unlabelled divert that moves the shared HEAD), an adopt, an export asked inside a named
/// writer's turn, and a reopen; each under both history settings.
#[test]
fn journals_with_a_default_divert_an_adopt_and_a_writers_export_are_complete() {
    use sm_engine::{ScriptCheck, ScriptOptions, ScriptView};
    let sopts = ScriptOptions { view: ScriptView::Journal, verify: true, check: ScriptCheck::Every, ..ScriptOptions::default() };
    let complete = |ws: &Workspace, what: &str| {
        let j = ws.export_script(&sopts).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert!(j.complete && j.notes.is_empty(), "{what}\n{}", j.text);
        assert_eq!(j.verified, Some(true), "{what}\n{}", j.text);
        assert_eq!(j.refs, ws.status().branches, "{what}");
        j.text
    };
    for history in [History::Path, History::Process] {
        let dir = TempDir::new("tw-journal2");
        let p = dir.project("j");
        let (b, _) = builder();
        let mut cfg = ProjectConfig::new("j");
        cfg.history = history;
        let mut ws = b.create(&p, cfg).unwrap();
        let seed = create(&mut ws, "seed", 0);
        let mut a = Agent::new("agent");
        a.look(&mut ws);
        // The default writer's conflict: it saw the mesh before the agent's step on `seed`.
        let seen = Rev::Node(ws.status().position.unwrap());
        a.add(&mut ws, seed, 1).0.unwrap();
        let ctl = QuietControl::new();
        let (r, rep) = ws.apply_json_seen(Some(&seen), "counter.add", json!({"id": seed, "delta": 5}), &opts(), &ctl.control());
        r.unwrap();
        let side = rep.and_then(|r| r.conflict).and_then(|c| c.branch).expect("a side branch for the user");
        add(&mut ws, seed, 2);
        complete(&ws, &format!("{history:?} default divert to {side}"));
        // The user adopts its side branch into main, then works on.
        ws.adopt(&side, "main").unwrap();
        add(&mut ws, seed, 3);
        complete(&ws, &format!("{history:?} after adopt"));
        // Hazard (a) for the agent, then its export from inside its own turn.
        let (brick, _) = a.create(&mut ws, "brick");
        ws.undo().unwrap();
        let _ = create(&mut ws, "sphere", 5);
        let (r, rep) = a.add(&mut ws, brick, 7);
        r.unwrap();
        assert!(rep.conflict.is_some_and(|c| c.branch.is_some()));
        let (j, _) = ws.read_as(&a.ctx.clone(), |w| w.export_script(&sopts));
        let j = j.unwrap_or_else(|e| panic!("{history:?} agent's export: {e}"));
        assert!(j.complete && j.verified == Some(true), "{history:?} agent's export\n{}", j.text);
        let shared_text = complete(&ws, &format!("{history:?} after the agent's conflict"));
        // A reopen exports the same text.
        ws.close().unwrap();
        let (b, _) = builder();
        let ws = b.open(&p).unwrap();
        assert_eq!(complete(&ws, &format!("{history:?} reopened")), shared_text, "{history:?}: a reopen exports the same journal");
    }
}
