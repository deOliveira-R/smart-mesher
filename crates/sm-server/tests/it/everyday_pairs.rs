//! The 16 everyday editing pairs of docs/design/w6/two-writers.md section 3 (rows 1 to 16),
//! through the server with the real ops on a merged 3x3 lattice of bricks (`TopoVolume#1..9`, V5
//! in the centre; V1 and V9 are opposite corners and share nothing).
//!
//! B acts first, as the typed command line (a plain client, no writer field) or as a named writer;
//! A is an agent whose `seen` was taken before B's step. The table gives the designed outcome
//! (`applied` or `conflict`); with the hooks of OPS2 every row gives its designed outcome except
//! where a row's own doc comment says otherwise.

use serde_json::{Value, json};
use sm_protocol::{Endpoint, Envelope, Request, Response, WriterContext, WriterReply};
use sm_server::{Server, standard_with};

fn server() -> Server {
    Server::new(standard_with(Some("tester".into()), Some("2026-12-16T00:00:00Z".into()))).expect("server")
}

/// A client with the context of its last reply (as the warm CLI session and an agent keep it).
struct Client {
    ctx: Option<WriterContext>,
    n: u64,
}

type Reply = (Result<Value, sm_protocol::RpcError>, Option<WriterReply>);

impl Client {
    fn named(name: &str) -> Self {
        Self { ctx: Some(WriterContext::new(name)), n: 0 }
    }

    /// The typed command line: no writer field.
    fn plain() -> Self {
        Self { ctx: None, n: 0 }
    }

    fn send(&mut self, s: &mut Server, req: Request) -> Reply {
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

    fn apply(&mut self, s: &mut Server, op: &str, params: Value) -> Reply {
        self.send(s, Request::Apply { op: op.into(), params, version: None })
    }

    fn script(&mut self, s: &mut Server, text: &str) -> Reply {
        self.send(s, Request::ScriptRun { text: text.into(), path: None, includes: Default::default() })
    }

    fn status(&mut self, s: &mut Server) -> Value {
        self.send(s, Request::Status).0.expect("status")
    }
}

/// Nine bricks, merged, each sized: `TopoVolume#1..9` row by row.
fn lattice_script(merge: bool) -> String {
    let mut text = String::new();
    for j in 0..3 {
        for i in 0..3 {
            text.push_str(&format!("model.create_brick(x: 1.0, y: 1.0, z: 1.0, center: [{i}.5, {j}.5, 0.5])\n"));
        }
    }
    if merge {
        text.push_str("model.imprint(bodies: all bodies)\nmodel.merge()\n");
    }
    text.push_str("mesh.size(targets: all volumes, size: 0.5)\n");
    text
}

fn vol(n: u64) -> String {
    format!("TopoVolume#{n}")
}

fn body(n: u64) -> String {
    format!("TopoBody#{n}")
}

/// What the check decided for A's command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Out {
    Applied,
    Conflict,
}

/// A server with the lattice built by the typed command line, and the agent A that has seen it.
struct Lab {
    s: Server,
    user: Client,
    a: Client,
}

fn lab(merge: bool) -> Lab {
    let mut s = server();
    let mut user = Client::plain();
    user.script(&mut s, &lattice_script(merge)).0.unwrap_or_else(|e| panic!("lattice: {e} {}", e.data));
    let mut a = Client::named("agent");
    a.status(&mut s);
    Lab { s, user, a }
}

impl Lab {
    /// B, the typed command line, acts.
    fn b(&mut self, op: &str, params: Value) {
        self.user.apply(&mut self.s, op, params).0.unwrap_or_else(|e| panic!("B {op}: {e} {}", e.data));
    }

    /// A's command; what the check decided. A conflicting command runs on `main.agent.1` and
    /// leaves the shared branch where it was.
    fn a(&mut self, op: &str, params: Value) -> Out {
        let tip = self.user.status(&mut self.s)["position"].clone();
        let (r, w) = self.a.apply(&mut self.s, op, params);
        r.unwrap_or_else(|e| panic!("A {op}: {e} {}", e.data));
        let w = w.expect("a named writer gets a reply");
        match w.conflict {
            None => {
                assert_ne!(self.user.status(&mut self.s)["position"], tip, "applied on the shared branch");
                Out::Applied
            }
            Some(c) => {
                assert_eq!(c.branch.as_deref(), Some("main.agent.1"), "{c:?}");
                assert_eq!(c.shared, "main");
                assert_eq!(self.user.status(&mut self.s)["position"], tip, "the shared branch is untouched");
                Out::Conflict
            }
        }
    }
}

/// Row 1: B sized V1, A sizes V9 (they share nothing).
#[test]
fn row_01_a_size_on_one_corner_and_a_size_on_the_other_land() {
    let mut l = lab(true);
    l.b("mesh.size", json!({"targets": [vol(1)], "size": 0.4}));
    assert_eq!(l.a("mesh.size", json!({"targets": [vol(9)], "size": 0.3})), Out::Applied);
}

/// Row 2: both size V1: A would silently overwrite B's size.
#[test]
fn row_02_two_sizes_on_one_volume_conflict() {
    let mut l = lab(true);
    l.b("mesh.size", json!({"targets": [vol(1)], "size": 0.4}));
    assert_eq!(l.a("mesh.size", json!({"targets": [vol(1)], "size": 0.3})), Out::Conflict);
}

/// Row 3: B sized V1, A runs V9 (V1 is not in the star of V9).
#[test]
fn row_03_a_size_far_from_a_run_lands() {
    let mut l = lab(true);
    l.b("mesh.size", json!({"targets": [vol(1)], "size": 0.4}));
    assert_eq!(l.a("mesh.run", json!({"targets": [vol(9)]})), Out::Applied);
}

/// Row 4: B sized V5, A runs V9 (V5 shares an edge with V9: its size can reach it).
#[test]
fn row_04_a_size_on_a_neighbour_conflicts_with_a_run() {
    let mut l = lab(true);
    l.b("mesh.size", json!({"targets": [vol(5)], "size": 0.4}));
    assert_eq!(l.a("mesh.run", json!({"targets": [vol(9)]})), Out::Conflict);
}

/// Row 5: B ran V1, A sizes V9.
#[test]
fn row_05_a_mesh_elsewhere_does_not_stop_a_size() {
    let mut l = lab(true);
    l.b("mesh.run", json!({"targets": [vol(1)]}));
    assert_eq!(l.a("mesh.size", json!({"targets": [vol(9)], "size": 0.3})), Out::Applied);
}

/// Row 6: B ran V1, A runs V2: the guard refuses a volume whose face neighbour is meshed.
#[test]
fn row_06_a_run_next_to_a_meshed_face_neighbour_conflicts() {
    let mut l = lab(true);
    l.b("mesh.run", json!({"targets": [vol(1)]}));
    assert_eq!(l.a("mesh.run", json!({"targets": [vol(2)]})), Out::Conflict);
}

/// Row 7: B ran V1, A runs V9 (closure(V1) and closure(V9) are disjoint).
#[test]
fn row_07_two_runs_that_share_nothing_land() {
    let mut l = lab(true);
    l.b("mesh.run", json!({"targets": [vol(1)]}));
    assert_eq!(l.a("mesh.run", json!({"targets": [vol(9)]})), Out::Applied);
}

/// Row 8: B made a new body, A runs `mesh.auto` on everything: at N it would mesh the new body too.
#[test]
fn row_08_a_whole_model_command_conflicts_with_a_new_body() {
    let mut l = lab(true);
    l.b("model.create_brick", json!({"x": 1.0, "y": 1.0, "z": 1.0, "center": [8.5, 0.5, 0.5]}));
    assert_eq!(l.a("mesh.auto", json!({})), Out::Conflict);
}

/// Row 9: A's `mesh.auto` ran, B (a named writer that had not seen it) makes a body.
///
/// Designed **applied**: `model.create_*` use nothing that exists.
#[test]
fn row_09_a_new_body_after_the_other_writers_auto_meshing() {
    let mut s = server();
    let mut user = Client::plain();
    user.script(&mut s, &lattice_script(true)).0.expect("lattice");
    let (mut a, mut b) = (Client::named("agent"), Client::named("b"));
    a.status(&mut s);
    b.status(&mut s);
    let (r, w) = a.apply(&mut s, "mesh.auto", json!({}));
    r.expect("auto");
    assert!(w.is_some_and(|w| w.conflict.is_none()), "A's own command applies: it had seen the tip");
    let (r, w) = b.apply(&mut s, "model.create_brick", json!({"x": 1.0, "y": 1.0, "z": 1.0, "center": [8.5, 0.5, 0.5]}));
    r.expect("B's command ran, on the shared branch or beside it");
    let w = w.expect("reply");
    let out = if w.conflict.is_some() { Out::Conflict } else { Out::Applied };
    // The report names what A did either way: the steps and the changed rows.
    let moved = w.moved.as_ref().expect("B is told what moved");
    assert!(moved.steps.iter().any(|st| st.op == "mesh.auto"), "{moved:?}");
    assert_eq!(out, Out::Applied);
}

/// Row 10: B cuts V5 with a plane that misses V1's edge, A sizes V1.
///
/// **Deviation from the design (conflict, not applied).** The plane misses the edge V1 shares with
/// V5, but the cut replaces the face `V2 | V5`, which is attached to that edge: the edge's
/// coboundary changed. `mesh.size` reads the intent rows of every cell whose reach meets the edges
/// of V1 (`resolve_latest_wins` ties a new request against theirs, `uses.rs::size_uses`), and V5 is
/// one of them and is gone at N (its size row was carried to the pieces). The result at N could
/// differ from the result at S, and the check cannot tell: it conflicts. The design table named
/// only `intent {V1}`; OPS1's review widened the declaration to what the op reads.
#[test]
fn row_10_a_cut_elsewhere_and_a_size() {
    let mut l = lab(true);
    l.b("model.webcut_plane", json!({"targets": [body(5)], "plane": {"origin": [1.5, 0.0, 0.0], "normal": [1.0, 0.0, 0.0]}}));
    assert_eq!(l.a("mesh.size", json!({"targets": [vol(1)], "size": 0.3})), Out::Conflict, "deviation: designed Out::Applied");
}

/// Row 11: B cuts V1, A sizes V1.
#[test]
fn row_11_a_cut_of_the_sized_volume_conflicts() {
    let mut l = lab(true);
    l.b("model.webcut_plane", json!({"targets": [body(1)], "plane": {"origin": [0.5, 0.0, 0.0], "normal": [1.0, 0.0, 0.0]}}));
    assert_eq!(l.a("mesh.size", json!({"targets": [vol(1)], "size": 0.3})), Out::Conflict);
}

/// Row 12: B sized V1 and took it back, A (who had seen the size) sizes V9.
#[test]
fn row_12_a_size_taken_back_does_not_stop_a_size_elsewhere() {
    let mut l = lab(true);
    l.b("mesh.size", json!({"targets": [vol(1)], "size": 0.4}));
    l.a.status(&mut l.s); // A sees B's size
    l.user.send(&mut l.s, Request::Undo).0.expect("B's undo");
    let (r, w) = l.a.apply(&mut l.s, "mesh.size", json!({"targets": [vol(9)], "size": 0.3}));
    r.expect("A's size");
    let w = w.expect("reply");
    assert!(w.conflict.is_none(), "applied: {:?}", w.conflict);
    let moved = w.moved.expect("A is told what was taken back");
    assert!(moved.taken_back.iter().any(|st| st.op == "mesh.size"), "{moved:?}");
}

/// Row 13: B set the default size, A sizes V9 (a size reads no global row).
#[test]
fn row_13_a_default_size_and_a_size_on_a_volume_land() {
    let mut l = lab(true);
    l.b("mesh.default_size", json!({"size": 2.0}));
    assert_eq!(l.a("mesh.size", json!({"targets": [vol(9)], "size": 0.3})), Out::Applied);
}

/// Row 14: B set the default size, A runs V9 (a run reads the global rows).
#[test]
fn row_14_a_default_size_conflicts_with_a_run() {
    let mut l = lab(true);
    l.b("mesh.default_size", json!({"size": 2.0}));
    assert_eq!(l.a("mesh.run", json!({"targets": [vol(9)]})), Out::Conflict);
}

/// Row 15: B set the cell budget, A runs V9 (the check cannot tell how near the estimate is).
#[test]
fn row_15_a_budget_conflicts_with_a_run() {
    let mut l = lab(true);
    l.b("mesh.budget", json!({"max_cells": 50_000_000u64}));
    assert_eq!(l.a("mesh.run", json!({"targets": [vol(9)]})), Out::Conflict);
}

/// Row 16: B merges everything (the lattice was built unmerged), A sizes V1.
///
/// **Deviation from the design (conflict, not applied).** The merge replaces the faces of V1 with
/// the faces it shares with its neighbours (and the volumes around them gain a face user), so the
/// cells `mesh.size V1` reads through its reach (the faces and edges of V1 and the cells attached
/// to them, see row 10) changed. The design table said "V1 is alive and its intent row is
/// unchanged", which is true and is not all `mesh.size` reads.
#[test]
fn row_16_a_merge_and_a_size() {
    let mut l = lab(false);
    l.b("model.merge", json!({}));
    assert_eq!(l.a("mesh.size", json!({"targets": [vol(1)], "size": 0.3})), Out::Conflict, "deviation: designed Out::Applied");
}

/// Row 18: A made a brick (V1), B undid it and made a sphere, which got the same id: A sizes V1.
/// The id was allocated on both sides after the common ancestor (`reborn`), so the command
/// conflicts although no model row of V1 is read by `mesh.size`.
#[test]
fn row_18_a_reused_id_conflicts() {
    let mut l = Lab { s: server(), user: Client::plain(), a: Client::named("agent") };
    l.a.status(&mut l.s);
    assert_eq!(l.a("model.create_brick", json!({"x": 1.0, "y": 1.0, "z": 1.0})), Out::Applied);
    l.user.send(&mut l.s, Request::Undo).0.expect("B's undo");
    l.b("model.create_sphere", json!({"radius": 1.0}));
    assert_eq!(l.a("mesh.size", json!({"targets": [vol(1)], "size": 0.3})), Out::Conflict);
}

/// Row 24: B deletes V8 (it shares a face with V9), A runs V9. At S the guard looks at V8, at N
/// there is nothing there: the coboundary of the shared face changed, which `mesh.run` declares.
#[test]
fn row_24_a_deleted_face_neighbour_conflicts_with_a_run() {
    let mut l = lab(true);
    l.b("model.delete", json!({"bodies": [body(8)]}));
    assert_eq!(l.a("mesh.run", json!({"targets": [vol(9)]})), Out::Conflict);
}
