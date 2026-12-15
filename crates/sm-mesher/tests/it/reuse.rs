//! W6-2 MESHER item 1 and 2: `mesh.run` reuses the scratch mesh of `mesh.auto` when nothing that
//! feeds the plan changed in between, the size field is built once per model state, and neither
//! moves a byte of the result.

use crate::auto::{Flaky, brick_n, lists, session_with};
use crate::common::*;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::json;
use sm_layer_api::MeshLayer;
use sm_mesher::{DefaultStrategy, MesherConfig};
use sm_op_api::{DerivedCache, Hash256, Session};
use sm_scheme_api::{ConstantSize, SchemeError, SizingSpec, stubs};

/// What a flow leaves behind: the state hash, the plan of the mesh that `mesh.run` stored (as
/// JSON; it is not hashed, but `mesh.plan` shows it), and the reuse hits of the config.
struct Outcome {
    hash: Hash256,
    plan: String,
    hits: u64,
}

fn outcome(s: &Session, cfg: &MesherConfig) -> Outcome {
    let meshes = s.state().layer::<MeshLayer>().expect("mesh layer");
    let plan = meshes
        .meshes()
        .map(|(_, e)| e.plan.as_deref().map_or("none".to_owned(), |p| serde_json::to_string(p).expect("plan json")))
        .collect::<Vec<_>>()
        .join("\n");
    Outcome { hash: s.state().hash(), plan, hits: cfg.plan_reuse_hits() }
}

fn cfg(reuse: bool) -> MesherConfig {
    MesherConfig::new(stubs::registry()).with_plan_reuse(reuse)
}

fn session_of(cfg: &MesherConfig) -> Session {
    Session::new(engine_cfg(cfg.clone(), DerivedCache::default()))
}

fn sized_bricks(cfg: &MesherConfig, n: usize, size: f64) -> Session {
    let mut s = session_of(cfg);
    brick_n(&mut s, n);
    let all: Vec<String> = (1..=n).map(|i| format!("TopoVolume#{i}")).collect();
    run_json(&mut s, "mesh.size", json!({"targets": all, "size": size})).expect("size");
    s
}

fn run_all(s: &mut Session, n: usize) {
    let all: Vec<String> = (1..=n).map(|i| format!("TopoVolume#{i}")).collect();
    run_json(s, "mesh.run", json!({"targets": all})).expect("run");
}

/// The plain flow: auto with `strategy`, then run.
fn flow(reuse: bool, strategy: &str, n: usize) -> Outcome {
    let c = cfg(reuse);
    let mut s = sized_bricks(&c, n, 0.5);
    run_json(&mut s, "mesh.auto", json!({"strategy": strategy})).expect("auto");
    run_all(&mut s, n);
    outcome(&s, &c)
}

#[test]
fn reuse_gives_the_same_state_hash_and_plan_for_every_strategy() {
    for strategy in ["default", "hex_only"] {
        for n in [1, 3] {
            let (on, off) = (flow(true, strategy, n), flow(false, strategy, n));
            assert_eq!(on.hits, 1, "{strategy} x{n}: the run takes the scratch mesh of the auto");
            assert_eq!(off.hits, 0);
            assert_eq!(on.hash, off.hash, "{strategy} x{n}: state hash");
            assert_eq!(on.plan, off.plan, "{strategy} x{n}: the stored plan is the plan mesh.run makes");
        }
    }
}

#[test]
fn a_fallback_found_while_generating_is_the_same_with_and_without_reuse() {
    // `flaky` scores highest and fails to generate: the scratch plan falls back to `sweep` only
    // after a failed generation, which the explicit assignments of the run avoid from the start.
    let run_it = |reuse: bool| {
        let mut reg = stubs::registry();
        reg.register(Box::new(Flaky)).expect("flaky");
        let c = std::cell::RefCell::new(None);
        let mut s = session_with(reg, |m| {
            let m = m.with_plan_reuse(reuse).with_strategy(Arc::new(DefaultStrategy::with_lists(lists(&["map"], &["flaky", "sweep"]))));
            *c.borrow_mut() = Some(m.clone());
            m
        });
        brick_n(&mut s, 4);
        run_json(&mut s, "mesh.auto", json!({})).expect("auto");
        run_json(&mut s, "mesh.run", json!({"targets": ["TopoVolume#1", "TopoVolume#2", "TopoVolume#3", "TopoVolume#4"]})).expect("run");
        let m = c.borrow().clone().expect("cfg");
        outcome(&s, &m)
    };
    let (on, off) = (run_it(true), run_it(false));
    assert_eq!((on.hits, off.hits), (1, 0));
    assert_eq!(on.hash, off.hash);
    assert_eq!(on.plan, off.plan);
}

#[test]
fn a_changed_intent_between_the_ops_invalidates_the_reuse() {
    let go = |reuse: bool| {
        let c = cfg(reuse);
        let mut s = sized_bricks(&c, 2, 0.5);
        run_json(&mut s, "mesh.auto", json!({})).expect("auto");
        // A finer size after the auto: the kept mesh was made for the old one.
        run_json(&mut s, "mesh.size", json!({"targets": ["TopoVolume#1", "TopoVolume#2"], "size": 0.25})).expect("size");
        run_all(&mut s, 2);
        outcome(&s, &c)
    };
    let (on, off) = (go(true), go(false));
    assert_eq!(on.hits, 0, "the intent changed: no reuse");
    assert_eq!(on.hash, off.hash, "and the result is exactly what a run without reuse gives");
    assert_eq!(on.plan, off.plan);
    // The cells of the finer size differ from the coarser flow (the test would pass vacuously
    // if the size change did nothing).
    assert_ne!(on.hash, flow(true, "default", 2).hash);
}

#[test]
fn a_different_target_list_or_a_stale_slot_is_not_reused_and_the_slot_empties() {
    let c = cfg(true);
    let mut s = sized_bricks(&c, 2, 0.5);
    run_json(&mut s, "mesh.auto", json!({})).expect("auto");
    // The auto covered both volumes; a run of one of them is another run.
    run_json(&mut s, "mesh.run", json!({"targets": ["TopoVolume#1"]})).expect("run one");
    assert_eq!(c.plan_reuse_hits(), 0);
    // The slot was emptied by that run: a second run cannot take a mesh from the first auto.
    run_json(&mut s, "mesh.run", json!({"targets": ["TopoVolume#2"]})).expect("run two");
    assert_eq!(c.plan_reuse_hits(), 0);
    let off = {
        let c2 = cfg(false);
        let mut s2 = sized_bricks(&c2, 2, 0.5);
        run_json(&mut s2, "mesh.auto", json!({})).expect("auto");
        run_json(&mut s2, "mesh.run", json!({"targets": ["TopoVolume#1"]})).expect("run one");
        run_json(&mut s2, "mesh.run", json!({"targets": ["TopoVolume#2"]})).expect("run two");
        outcome(&s2, &c2)
    };
    assert_eq!(s.state().hash(), off.hash);
}

#[test]
fn another_mesh_run_between_the_ops_invalidates_the_reuse() {
    // The ids a mesh gets depend on the meshes minted before it: an auto, a run of volume 2, then a
    // run of volume 1 must not hand volume 1 the mesh made for the earlier counters.
    let go = |reuse: bool| {
        let c = cfg(reuse);
        let mut s = sized_bricks(&c, 2, 0.5);
        run_json(&mut s, "mesh.auto", json!({"targets": ["TopoVolume#1"]})).expect("auto 1");
        run_json(&mut s, "mesh.scheme", json!({"targets": ["TopoVolume#2"], "scheme": "sweep"})).expect("scheme 2");
        run_json(&mut s, "mesh.run", json!({"targets": ["TopoVolume#2"]})).expect("run 2");
        run_json(&mut s, "mesh.run", json!({"targets": ["TopoVolume#1"]})).expect("run 1");
        outcome(&s, &c)
    };
    let (on, off) = (go(true), go(false));
    assert_eq!(on.hits, 0);
    assert_eq!(on.hash, off.hash);
}

#[test]
fn face_runs_reuse_too() {
    let go = |reuse: bool| {
        let c = cfg(reuse);
        let mut s = sized_bricks(&c, 1, 0.5);
        run_json(&mut s, "mesh.auto", json!({"targets": ["TopoFace#1", "TopoFace#2"]})).expect("auto faces");
        run_json(&mut s, "mesh.run", json!({"targets": ["TopoFace#1", "TopoFace#2"]})).expect("run faces");
        outcome(&s, &c)
    };
    let (on, off) = (go(true), go(false));
    assert_eq!((on.hits, off.hits), (1, 0));
    assert_eq!(on.hash, off.hash);
    assert_eq!(on.plan, off.plan);
}

#[test]
fn explicit_assignments_keep_nothing_for_the_run() {
    // A hand-written or replayed `mesh.auto` carries its assignments and runs no strategy, so
    // there is no scratch mesh to keep.
    let c = cfg(true);
    let mut s = sized_bricks(&c, 1, 0.5);
    run_json(&mut s, "mesh.auto", json!({"assignments": [{"target": "TopoVolume#1", "scheme": "sweep"}]})).expect("auto");
    run_json(&mut s, "mesh.run", json!({"targets": ["TopoVolume#1"]})).expect("run");
    assert_eq!(c.plan_reuse_hits(), 0);
}

// ------------------------------------------------------------------ the mesh.plan query (P1)

fn plan_query(s: &Session, targets: &[&str]) -> serde_json::Value {
    let q = sm_op_api::QuietControl::new();
    s.engine().run_query(s.state(), "mesh.plan", &json!({"targets": targets}), &q.control()).expect("mesh.plan")
}

const ALL3: [&str; 3] = ["TopoVolume#1", "TopoVolume#2", "TopoVolume#3"];

#[test]
fn the_plan_query_after_auto_is_served_from_the_kept_plan_and_is_the_same_answer() {
    for strategy in ["default", "hex_only"] {
        let go = |reuse: bool| {
            let c = cfg(reuse);
            let mut s = sized_bricks(&c, 3, 0.5);
            run_json(&mut s, "mesh.auto", json!({"strategy": strategy})).expect("auto");
            let a = plan_query(&s, &ALL3);
            // A second query is a hit too: the slot is not emptied by it.
            let b = plan_query(&s, &ALL3);
            assert_eq!(a, b);
            run_all(&mut s, 3);
            (a, c.plan_query_hits(), c.plan_reuse_hits(), s.state().hash())
        };
        let (on, off) = (go(true), go(false));
        assert_eq!((on.1, off.1), (2, 0), "{strategy}: both queries served from the kept plan");
        assert_eq!(on.2, 1, "{strategy}: and the run still takes the scratch mesh");
        assert_eq!(on.0, off.0, "{strategy}: bit-identical answer");
        assert_eq!(on.3, off.3);
    }
}

#[test]
fn a_fallback_found_while_generating_gives_the_same_plan_answer() {
    let go = |reuse: bool| {
        let mut reg = stubs::registry();
        reg.register(Box::new(Flaky)).expect("flaky");
        let c = std::cell::RefCell::new(None);
        let mut s = session_with(reg, |m| {
            let m = m.with_plan_reuse(reuse).with_strategy(Arc::new(DefaultStrategy::with_lists(lists(&["map"], &["flaky", "sweep"]))));
            *c.borrow_mut() = Some(m.clone());
            m
        });
        brick_n(&mut s, 4);
        run_json(&mut s, "mesh.auto", json!({})).expect("auto");
        let a = plan_query(&s, &["TopoVolume#1", "TopoVolume#2", "TopoVolume#3", "TopoVolume#4"]);
        let hits = c.borrow().as_ref().expect("cfg").plan_query_hits();
        (a, hits)
    };
    let (on, off) = (go(true), go(false));
    assert_eq!((on.1, off.1), (1, 0));
    assert_eq!(on.0, off.0);
}

#[test]
fn face_plan_queries_are_served_too() {
    let go = |reuse: bool| {
        let c = cfg(reuse);
        let mut s = sized_bricks(&c, 1, 0.5);
        run_json(&mut s, "mesh.auto", json!({"targets": ["TopoFace#1", "TopoFace#2"]})).expect("auto faces");
        (plan_query(&s, &["TopoFace#1", "TopoFace#2"]), c.plan_query_hits())
    };
    let (on, off) = (go(true), go(false));
    assert_eq!((on.1, off.1), (1, 0));
    assert_eq!(on.0, off.0);
}

#[test]
fn what_the_plan_depends_on_invalidates_the_kept_plan_for_the_query() {
    // Each variant changes something the plan depends on after the auto; the query must plan
    // again and agree with a config without reuse.
    type Edit = fn(&mut Session);
    let edits: [(&str, Edit); 5] = [
        ("intent: a finer size", |s| {
            run_json(s, "mesh.size", json!({"targets": ["TopoVolume#1", "TopoVolume#2"], "size": 0.25})).expect("size");
        }),
        ("intent: an interval count", |s| {
            run_json(s, "mesh.intervals", json!({"targets": ["TopoEdge#1"], "count": 3})).expect("intervals");
        }),
        ("intent: a size on a face", |s| {
            run_json(s, "mesh.size", json!({"targets": ["TopoFace#1"], "size": 0.25})).expect("face size");
        }),
        ("model: a brick added", |s| {
            run(s, &CreateBrick { origin: [30.0, 0.0, 0.0], size: [1.0; 3] }).expect("brick");
        }),
        ("a mesh.run between (empties the slot)", |s| {
            run_json(s, "mesh.run", json!({"targets": ["TopoVolume#1"]})).expect("run one");
        }),
    ];
    for (what, edit) in edits {
        let go = |reuse: bool| {
            let c = cfg(reuse);
            let mut s = sized_bricks(&c, 2, 0.5);
            run_json(&mut s, "mesh.auto", json!({})).expect("auto");
            edit(&mut s);
            (plan_query(&s, &["TopoVolume#1", "TopoVolume#2"]), c.plan_query_hits())
        };
        let (on, off) = (go(true), go(false));
        assert_eq!(on.1, 0, "{what}: no hit");
        assert_eq!(on.0, off.0, "{what}: the answer is the one a fresh plan gives");
    }
    // A different target list is a different plan.
    let c = cfg(true);
    let mut s = sized_bricks(&c, 2, 0.5);
    run_json(&mut s, "mesh.auto", json!({})).expect("auto");
    let _ = plan_query(&s, &["TopoVolume#1"]);
    assert_eq!(c.plan_query_hits(), 0);
}

// ------------------------------------------------------------------ size field built once

/// A config whose size-field builder counts its calls (and the targets it sees).
fn counting(builds: &Arc<AtomicUsize>, seen: &Arc<Mutex<Vec<usize>>>) -> MesherConfig {
    let (b, sn) = (builds.clone(), seen.clone());
    cfg(true).with_geo_size_fields(Arc::new(move |_view, targets, spec| {
        b.fetch_add(1, Ordering::SeqCst);
        sn.lock().expect("log").push(targets.len());
        match spec {
            SizingSpec::Function { name, .. } if name == "const" => Ok(Some(Box::new(ConstantSize(0.5)))),
            _ => Err(SchemeError::Input("unknown sizing function".into())),
        }
    }))
}

#[test]
fn the_size_field_is_built_once_for_default_size_auto_and_run() {
    let builds = Arc::new(AtomicUsize::new(0));
    let seen = Arc::new(Mutex::new(Vec::new()));
    // Reuse off, so `mesh.run` plans itself and asks for the field again.
    let c = counting(&builds, &seen).with_plan_reuse(false);
    let mut s = session_of(&c);
    run(&mut s, &brick_op([2.0; 3])).expect("brick");
    run_json(&mut s, "mesh.default_size", json!({"function": "const"})).expect("default size");
    assert_eq!(builds.load(Ordering::SeqCst), 1, "validation builds it");
    run_json(&mut s, "mesh.auto", json!({})).expect("auto");
    run_json(&mut s, "mesh.run", json!({"targets": ["TopoVolume#1"]})).expect("run");
    assert_eq!(builds.load(Ordering::SeqCst), 1, "auto and run share the build of the model state (volume 1 is the whole model)");

    // The same flow on a cold cache builds as before (a second build per op).
    let builds2 = Arc::new(AtomicUsize::new(0));
    let c2 = counting(&builds2, &seen).with_plan_reuse(false);
    let mut s2 = Session::new(engine_cfg(c2, DerivedCache::disabled()));
    run(&mut s2, &brick_op([2.0; 3])).expect("brick");
    run_json(&mut s2, "mesh.default_size", json!({"function": "const"})).expect("default size");
    run_json(&mut s2, "mesh.auto", json!({})).expect("auto");
    run_json(&mut s2, "mesh.run", json!({"targets": ["TopoVolume#1"]})).expect("run");
    assert_eq!(builds2.load(Ordering::SeqCst), 3);
    assert_eq!(s.state().hash(), s2.state().hash(), "a hit never changes the result");
}

#[test]
fn a_changed_model_or_region_builds_a_new_field() {
    let builds = Arc::new(AtomicUsize::new(0));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let c = counting(&builds, &seen).with_plan_reuse(false);
    let mut s = session_of(&c);
    brick_n(&mut s, 2);
    run_json(&mut s, "mesh.default_size", json!({"function": "const"})).expect("default size");
    // Volume 1 alone is not the whole model: its field is its own.
    run_json(&mut s, "mesh.scheme", json!({"targets": ["TopoVolume#1"], "scheme": "sweep"})).expect("scheme");
    run_json(&mut s, "mesh.run", json!({"targets": ["TopoVolume#1"]})).expect("run one");
    assert_eq!(builds.load(Ordering::SeqCst), 2);
    // Both volumes together are the whole model: the validation build is reused.
    run_json(&mut s, "mesh.delete", json!({"targets": ["TopoVolume#1"]})).expect("delete");
    run_json(&mut s, "mesh.scheme", json!({"targets": ["TopoVolume#2"], "scheme": "sweep"})).expect("scheme 2");
    run_json(&mut s, "mesh.run", json!({"targets": ["TopoVolume#1", "TopoVolume#2"]})).expect("run both");
    assert_eq!(builds.load(Ordering::SeqCst), 2, "no third build: both volumes are the whole model");
}
