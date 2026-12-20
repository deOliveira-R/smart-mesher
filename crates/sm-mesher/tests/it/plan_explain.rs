//! `explain_plan` with the size field agrees with `mesh.plan` (W6-12 LEFT 2): the estimate of
//! `mesh.plan` was `explain_plan`'s without the field, overwritten by the caller.

use std::path::{Path, PathBuf};

use serde_json::json;
use sm_core::EntityId;
use sm_layer_api::{MeshLayer, ModelLayer};
use sm_mesher::{IntentLayer, MesherConfig, PlanReport, explain_plan};
use sm_op_api::QuietControl;

use crate::prism::{imported, script};

fn pin() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sm-csgio/tests/fixtures/openmc/ref_pin_h2")
}

/// The thin-gap thickness field of the `size_thin` deck, on the prism route (swept triangle caps).
const SIZING: &str = "mesh.default_size(function: \"thickness\", params: {tol: 0.0040960, h_max: 0.3348, k: 0.25})\n";

#[test]
fn explain_plan_with_the_field_is_the_estimate_of_mesh_plan() {
    let mut s = imported(&pin());
    script(&mut s, &format!("{SIZING}mesh.auto(strategy: \"prism\")\nlet m = mesh.run(targets: all volumes)\n"));
    let state = s.workspace().state();
    let cfg = s.workspace().session().engine().services().get::<MesherConfig>().expect("mesher config");
    let model = state.layer::<ModelLayer>().expect("model");
    let intent = state.layer::<IntentLayer>().expect("intent");
    let (_, entity) = state.layer::<MeshLayer>().expect("meshes").meshes().next().expect("one mesh");
    let plan = entity.plan.as_deref().expect("stored plan");
    let spec = intent.intent().defaults.sizing.as_ref().expect("default sizing");
    let volumes: Vec<EntityId> = entity.selection.clone();
    let field = cfg.build_size_field(model.topo(), &volumes, spec).expect("field").expect("some");

    let q = QuietControl::new();
    let targets: Vec<String> = volumes.iter().map(ToString::to_string).collect();
    let asked =
        s.workspace().session().engine().run_query(state, "mesh.plan", &json!({"targets": targets}), &q.control()).expect("mesh.plan");
    let asked: PlanReport = serde_json::from_value(asked).expect("report");
    let sized = explain_plan(plan, model.topo(), None, Some(&*field));
    let bare = explain_plan(plan, model.topo(), None, None);
    println!(
        "mesh.plan {:?}, explain_plan sized {:?}, without the field {:?}",
        asked.estimated_cells, sized.estimated_cells, bare.estimated_cells
    );
    assert!(asked.estimated_cells.is_some());
    assert_eq!(sized.estimated_cells, asked.estimated_cells, "every caller gets the sized estimate");
    assert_ne!(bare.estimated_cells, asked.estimated_cells, "the field changes the estimate on this deck, so the test can fail");
}
