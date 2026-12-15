//! W6-2 MESHER item 4: a cell budget a script can set (`mesh.budget`), a hard ceiling the server
//! configuration sets, coded refusals, and a budget refusal that says how to raise it.

use crate::common::*;

use serde_json::json;
use sm_mesher::MesherConfig;
use sm_op_api::{DerivedCache, Session};
use sm_scheme_api::stubs;

fn session_with_cfg(cfg: MesherConfig) -> Session {
    let mut s = Session::new(engine_cfg(cfg, DerivedCache::default()));
    run(&mut s, &brick_op([2.0; 3])).expect("brick");
    run_json(&mut s, "mesh.size", json!({"targets": ["TopoVolume#1"], "size": 0.5})).expect("size");
    run_json(&mut s, "mesh.scheme", json!({"targets": ["TopoVolume#1"], "scheme": "sweep"})).expect("scheme");
    s
}

/// A 2 x 2 x 2 brick at size 0.5 plans 4 x 4 x 4 = 64 cells.
fn small_budget() -> MesherConfig {
    MesherConfig::new(stubs::registry()).with_max_cells(10)
}

#[test]
fn over_budget_is_a_coded_refusal_that_names_the_op_and_the_ceiling() {
    let mut s = session_with_cfg(small_budget());
    let h = s.state().hash();
    let e = mesh_run(&mut s).expect_err("64 cells against a budget of 10");
    assert_eq!(e.code(), "invalid-params", "{e}");
    let text = e.to_string();
    assert!(text.contains("mesh.over_budget"), "{text}");
    assert!(text.contains("above the budget of 10"), "{text}");
    // It says the figure is an estimate (no promise about its direction) and names the op that raises the budget.
    assert!(text.contains("estimate"), "says it is an estimate: {text}");
    assert!(text.contains("mesh.budget"), "names mesh.budget: {text}");
    assert!(!text.contains("will have fewer") && !text.contains("upper-leaning"), "no promise about the direction: {text}");
    assert!(text.contains("mesh.budget(max_cells: N)") && text.contains("100000000"), "names how to raise it: {text}");
    assert_eq!(s.state().hash(), h, "a refused run changes nothing");
    // `mesh.auto` refuses the same way.
    let mut a = session_with_cfg(small_budget());
    run_json(&mut a, "mesh.scheme", json!({"targets": ["TopoVolume#1"], "scheme": "sweep"})).expect("scheme");
    let e = run_json(&mut a, "mesh.auto", json!({"strategy": "default"}));
    // The volume already has a scheme, so auto has nothing to assign but still plans and meshes.
    assert!(e.is_err(), "auto plans the volume too");
    assert!(e.expect_err("err").to_string().contains("mesh.over_budget"));
}

#[test]
fn a_script_raises_the_budget_up_to_the_ceiling_and_the_session_replays() {
    let go = || {
        let mut s = session_with_cfg(small_budget());
        assert!(mesh_run(&mut s).is_err());
        run_json(&mut s, "mesh.budget", json!({"max_cells": 100})).expect("raise");
        mesh_run(&mut s).expect("64 cells fit in 100");
        s.state().hash()
    };
    assert_eq!(go(), go(), "deterministic");

    // The budget is session state: it moves the hash, and clearing it brings the hash back.
    let mut a = session_with_cfg(small_budget());
    let base = a.state().hash();
    run_json(&mut a, "mesh.budget", json!({"max_cells": 100})).expect("raise");
    assert_ne!(a.state().hash(), base);
    run_json(&mut a, "mesh.budget", json!({})).expect("reset");
    assert_eq!(a.state().hash(), base, "no budget set: the layer digest is the old one");
    assert!(mesh_run(&mut a).is_err(), "back to the default budget of 10");
}

#[test]
fn the_ceiling_is_the_servers_and_a_script_cannot_pass_it() {
    let cfg = small_budget().with_max_cells_ceiling(50);
    let mut s = session_with_cfg(cfg);
    let h = s.state().hash();
    let e = run_json(&mut s, "mesh.budget", json!({"max_cells": 51})).expect_err("above the ceiling");
    let text = e.to_string();
    assert!(text.contains("mesh.budget_above_ceiling") && text.contains("ceiling of 50"), "{text}");
    assert_eq!(s.state().hash(), h);
    assert!(run_json(&mut s, "mesh.budget", json!({"max_cells": 0})).is_err());
    // At the ceiling the budget is accepted, and the refusal that follows says it cannot be raised.
    run_json(&mut s, "mesh.budget", json!({"max_cells": 50})).expect("at the ceiling");
    let e = mesh_run(&mut s).expect_err("64 cells against 50");
    let text = e.to_string();
    assert!(text.contains("mesh.over_budget") && text.contains("at the server's ceiling of 50"), "{text}");
    assert!(!text.contains("mesh.budget(max_cells"), "no advice that cannot work: {text}");
}

#[test]
fn a_budget_set_after_mesh_auto_is_not_hidden_by_the_reuse() {
    // The auto ran under the default budget (and kept its mesh); a smaller budget set afterwards
    // must still refuse the run: the budget is part of the key.
    let cfg = MesherConfig::new(stubs::registry());
    let mut s = session_with_cfg(cfg.clone());
    run_json(&mut s, "mesh.auto", json!({})).expect("auto");
    run_json(&mut s, "mesh.budget", json!({"max_cells": 10})).expect("lower");
    let e = mesh_run(&mut s).expect_err("64 cells against 10");
    assert!(e.to_string().contains("mesh.over_budget"), "{e}");
    assert_eq!(cfg.plan_reuse_hits(), 0);
}

#[test]
fn mesh_plan_reports_the_budget_in_force() {
    let mut s = session_with_cfg(small_budget());
    let plan = |s: &Session| {
        let q = sm_op_api::QuietControl::new();
        s.engine().run_query(s.state(), "mesh.plan", &json!({"targets": ["TopoVolume#1"]}), &q.control()).expect("mesh.plan")
    };
    assert!(plan(&s).to_string().contains("above the budget of 10"));
    run_json(&mut s, "mesh.budget", json!({"max_cells": 1000})).expect("raise");
    assert!(!plan(&s).to_string().contains("above the budget"));
}
