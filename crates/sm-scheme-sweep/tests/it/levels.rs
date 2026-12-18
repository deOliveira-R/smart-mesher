//! W6-11 LAYERS: what the sweep tells the planner about its columns for level layers
//! (`Scheme::level_columns`), and that the option changes nothing for a piece with no imprint.
//!
//! The analytic box whose vertical edges carry different imprint heights needs a model built by CSG
//! (`brick`, `imprint`, `merge`), which this crate cannot reach without a cycle in its dev-dependencies:
//! it is `sm-mesher/tests/it/beavrs_quality.rs`.

use crate::common;

use common::{plan_only, registry};
use sm_core::EntityId;
use sm_scheme_api::{
    CapSide, Firm, Firmness, IntervalCtx, IntervalRequest, LayerMode, LevelColumns, MeshInput, MeshIntent, Plan, SchemeChoice, SchemeDim,
    Target, WholeFaces,
};
use sm_topo_api::fixtures::BrickIds;

/// A 4 x 3 x 5 brick swept along z, from the bottom (`up`) or from the top, `layers` layers.
fn brick_intent(ids: &BrickIds, up: bool, layers: u32) -> MeshIntent {
    let (s, g) = if up { (ids.faces[4], ids.faces[5]) } else { (ids.faces[5], ids.faces[4]) };
    let mut intent = MeshIntent::default();
    intent.set_scheme(ids.volume, SchemeChoice::with_params("sweep", serde_json::json!({ "source": [s], "target": [g] }), Firmness::Hard));
    for (k, n) in [(0, 4u32), (4, 3), (8, layers)] {
        intent.set_intervals(ids.edges[k], Firm::hard(IntervalRequest::Count(n)));
    }
    intent
}

/// `level_columns` of the sweep of `volume` in `plan`.
fn level_columns(plan: &Plan, topo: &sm_topo_api::CellComplex, model: &sm_model_api::Model, volume: EntityId) -> LevelColumns {
    let reg = registry();
    let sel = [volume];
    let input = MeshInput::new(topo, model, &WholeFaces, &sel);
    let roles: Vec<_> = plan.problem.roles.iter().map(|r| r.item).collect();
    let icx = IntervalCtx::new(&input, &plan.layouts, &roles, &plan.problem.targets);
    let tp = plan.target(Target::Volume(volume)).expect("the volume is planned");
    reg.get(SchemeDim::Volume, tp.scheme.as_str())
        .expect("sweep")
        .level_columns(&icx, Target::Volume(volume), &tp.params)
        .expect("columns")
        .expect("the sweep gives columns")
}

#[test]
fn a_brick_swept_up_gives_four_columns_of_ascending_heights_and_its_caps() {
    let (topo, ids, model) = sm_scheme_api::stubs::brick_setup([4.0, 3.0, 5.0]);
    let plan = plan_only(&registry(), &topo, &model, &[ids.volume], &brick_intent(&ids, true, 5)).expect("plan");
    let lc = level_columns(&plan, &topo, &model, ids.volume);
    assert_eq!(lc.columns.len(), 4);
    for c in &lc.columns {
        assert_eq!(c.steps.len(), 1);
        assert_eq!(c.heights, vec![0.0, 5.0]);
    }
    assert_eq!(lc.caps, vec![(ids.faces[4], CapSide::Lower), (ids.faces[5], CapSide::Upper)]);
}

#[test]
fn the_same_brick_swept_down_walks_its_columns_downward_with_the_same_heights_and_caps() {
    let (topo, ids, model) = sm_scheme_api::stubs::brick_setup([4.0, 3.0, 5.0]);
    let plan = plan_only(&registry(), &topo, &model, &[ids.volume], &brick_intent(&ids, false, 5)).expect("plan");
    let lc = level_columns(&plan, &topo, &model, ids.volume);
    assert_eq!(lc.columns.len(), 4);
    for c in &lc.columns {
        // The heights are z whichever way the walk goes: the walk starts on the top cap.
        assert_eq!(c.heights, vec![5.0, 0.0]);
    }
    // The faces keep their side: the lower cap is the lower one, whichever is the source.
    assert_eq!(lc.caps, vec![(ids.faces[4], CapSide::Lower), (ids.faces[5], CapSide::Upper)]);
    // Each step names whether it follows the edge's own direction; the edges of a brick run up, so a
    // downward walk goes against all of them.
    assert!(lc.columns.iter().all(|c| c.steps.iter().all(|(_, fwd)| !fwd)), "{:?}", lc.columns);
}

#[test]
fn level_mode_on_a_piece_with_no_imprint_keeps_the_bytes_of_its_plan() {
    for up in [true, false] {
        let (topo, ids, model) = sm_scheme_api::stubs::brick_setup([4.0, 3.0, 5.0]);
        let off = brick_intent(&ids, up, 5);
        let mut on = off.clone();
        on.defaults.layers = LayerMode::Level;
        let a = plan_only(&registry(), &topo, &model, &[ids.volume], &off).expect("off");
        let b = plan_only(&registry(), &topo, &model, &[ids.volume], &on).expect("on");
        assert_eq!(serde_json::to_string(&a).expect("json"), serde_json::to_string(&b).expect("json"), "swept up: {up}");
        assert!(b.levels.is_empty());
    }
}

#[test]
fn a_column_that_is_not_along_the_sweep_axis_is_refused_naming_the_volume_and_the_edge() {
    use sm_testkit::topo::twisted_prism;
    let fx = twisted_prism(2.0, 3.0, core::f64::consts::FRAC_PI_2).expect("twisted");
    let mut intent = MeshIntent::default();
    intent.set_scheme(
        fx.volume,
        SchemeChoice::with_params("sweep", serde_json::json!({ "source": [fx.source], "target": [fx.target] }), Firmness::Hard),
    );
    intent.set_scheme(fx.source, SchemeChoice::new("map", Firmness::Hard));
    for e in &fx.columns {
        intent.set_intervals(*e, Firm::hard(IntervalRequest::Count(6)));
    }
    for e in sm_topo_api::TopologyView::face_edges(&fx.topo.complex, fx.source).to_vec() {
        intent.set_intervals(e, Firm::hard(IntervalRequest::Count(4)));
    }
    // Off: the twisted sweep plans. On: its columns are slanted, so the option cannot level it.
    plan_only(&registry(), &fx.topo.complex, &sm_model_api::Model::new(), &[fx.volume], &intent).expect("off plans");
    intent.defaults.layers = LayerMode::Level;
    let err = plan_only(&registry(), &fx.topo.complex, &sm_model_api::Model::new(), &[fx.volume], &intent)
        .expect_err("on is refused")
        .to_string();
    assert!(err.contains("does not run along the sweep axis") && err.contains(&format!("Volume#{}", fx.volume.serial())), "{err}");
}
