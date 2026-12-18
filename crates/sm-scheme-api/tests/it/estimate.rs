//! `Driver::estimate_cells` for swept volumes (source-face cells times axial count) and the
//! planner's concurrent size goals (same plan, same error, for every executor).

use sm_core::Point3;
use sm_mesh_api::MeshRead;
use sm_scheme_api::stubs::{brick_setup, registry};
use sm_scheme_api::{
    Driver, Firm, Firmness, IntervalRequest, MeshInput, MeshIntent, ReferenceCornerPicker, ReferenceIntervalSolver, SchemeChoice,
    ScopedThreads, Sequential, SizeField, WholeFaces,
};

fn counts(ids: &sm_topo_api::fixtures::BrickIds, n: [u32; 3]) -> MeshIntent {
    let mut intent = MeshIntent::default();
    for (k, c) in n.iter().enumerate() {
        for e in &ids.edges[4 * k..4 * k + 4] {
            intent.set_intervals(*e, Firm::hard(IntervalRequest::Count(*c)));
        }
    }
    intent
}

fn sweep_z(ids: &sm_topo_api::fixtures::BrickIds) -> SchemeChoice {
    SchemeChoice::with_params("sweep", serde_json::json!({ "source": [ids.faces[4]], "target": [ids.faces[5]] }), Firmness::Hard)
}

/// Plan a brick swept in z with the given counts and source-face scheme; return the estimate.
fn swept_estimate(size: [f64; 3], n: [u32; 3], source: Option<&str>) -> f64 {
    let (topo, ids, model) = brick_setup(size);
    let reg = registry();
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let driver = Driver::new(&reg, &solver, &picker);
    let sel = [ids.volume];
    let input = MeshInput::new(&topo, &model, &WholeFaces, &sel);
    let mut intent = counts(&ids, n);
    intent.set_scheme(ids.volume, sweep_z(&ids));
    if let Some(s) = source {
        intent.set_scheme(ids.faces[4], SchemeChoice::new(s, Firmness::Hard));
    }
    let plan = driver.plan(&input, &intent).expect("plan");
    if let Some(s) = source {
        assert_eq!(plan.target(sm_scheme_api::Target::Surface(ids.faces[4])).expect("row").scheme.as_str(), s);
    }
    Driver::estimate_cells(&plan, &topo, &sel)
}

#[test]
fn swept_mapped_source_is_exact() {
    // Source face meshed by `map`: i * j from its layout, times the axial count.
    assert_eq!(swept_estimate([1.0, 1.5, 2.0], [2, 3, 4], None), 24.0);
    assert_eq!(swept_estimate([4.0, 1.0, 9.0], [8, 1, 7], None), 56.0);
}

#[test]
fn swept_paved_source_is_bulk_plus_boundary_term() {
    // 2 x 3 face, 4 x 6 intervals: spacing 0.5 everywhere, area 6: 24 bulk quads plus half the
    // 20 boundary intervals, over 5 layers. (The mesh has 24 per layer: a large regular face
    // is over-counted by `nodes / 2`, which is what keeps thin and tiny faces from being
    // under-counted.)
    // W6-5: the term is times `QUAD_FILL` = 1.4 (the upper end of what `pave` made on the table
    // of `sm-mesher` `estimate_table`); the assertion was the bare term before.
    const QUAD_FILL: f64 = 1.4;
    let est = swept_estimate([2.0, 3.0, 1.0], [4, 6, 5], Some("pave"));
    assert!((est - QUAD_FILL * (24.0 + 10.0) * 5.0).abs() < 1e-9, "{est}");
    // Unequal spacing: 14 boundary intervals on a perimeter of 10, area 6, one layer.
    let h = 10.0 / 14.0;
    let est = swept_estimate([2.0, 3.0, 1.0], [4, 3, 1], Some("pave"));
    assert!((est - QUAD_FILL * (6.0 / (h * h) + 7.0)).abs() < 1e-9, "{est}");
}

/// W6-11: the size field lowers the interior density of a paved source face. A 2 x 3 face with
/// 4 x 6 intervals (spacing 0.5), one layer: the estimate is `QUAD_FILL * (A * mean(h^-2) + nodes / 2)`.
/// A field equal to the planned spacing changes nothing; a finer field does not raise the density
/// (the planned boundary spacing is the densest the interior is taken to be); a coarser field of 1.0
/// gives a mean between the coarse and the boundary density (the size grows from the boundary by at
/// most `0.5 d`), so the estimate falls but stays above the all-coarse bound.
#[test]
fn a_size_field_lowers_the_interior_density_of_a_paved_source() {
    const QUAD_FILL: f64 = 1.4;
    let (topo, ids, model) = brick_setup([2.0, 3.0, 1.0]);
    let reg = registry();
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let driver = Driver::new(&reg, &solver, &picker);
    let sel = [ids.volume];
    let input = MeshInput::new(&topo, &model, &WholeFaces, &sel);
    let mut intent = counts(&ids, [4, 6, 1]);
    intent.set_scheme(ids.volume, sweep_z(&ids));
    intent.set_scheme(ids.faces[4], SchemeChoice::new("pave", Firmness::Hard));
    let plan = driver.plan(&input, &intent).expect("plan");
    let sized = |h: f64| Driver::estimate_cells_sized(&plan, &topo, &sel, Some(&sm_scheme_api::ConstantSize(h)));
    let plain = Driver::estimate_cells(&plan, &topo, &sel);
    assert!((plain - QUAD_FILL * (24.0 + 10.0)).abs() < 1e-9, "{plain}");
    assert!((sized(0.5) - plain).abs() < 1e-9, "field equal to the spacing: {}", sized(0.5));
    assert!((sized(0.25) - plain).abs() < 1e-9, "fine field: {}", sized(0.25));
    let coarse = sized(1.0);
    assert!(coarse < plain && coarse > QUAD_FILL * (6.0 * 1.0 + 10.0), "coarse field: {coarse} against {plain}");
}

#[test]
fn structured_bricks_estimate_their_cell_count() {
    for n in [[2, 3, 4], [5, 1, 3], [1, 1, 1]] {
        let want = f64::from(n[0] * n[1] * n[2]);
        // Swept: the estimate is the cell count of the mesh the driver builds.
        let (topo, ids, model) = brick_setup([1.0, 1.5, 2.0]);
        let reg = registry();
        let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
        let driver = Driver::new(&reg, &solver, &picker);
        let sel = [ids.volume];
        let input = MeshInput::new(&topo, &model, &WholeFaces, &sel);
        let mut intent = counts(&ids, n);
        intent.set_scheme(ids.volume, sweep_z(&ids));
        let mut alloc = sm_mesh_api::SerialAlloc::new();
        let out = driver.mesh(&input, &intent, &Sequential, sm_mesh_api::reference::ReferenceBuilder::new(), &mut alloc).expect("mesh");
        assert_eq!(out.finished.mesh.count(sm_mesh_api::MeshEntityKind::Cell) as f64, want);
        assert_eq!(Driver::estimate_cells(&out.plan, &topo, &sel), want, "swept {n:?}");
        // Mapped (plan only: the stub does not generate): the geometric-mean cube is exact.
        let mut intent = counts(&ids, n);
        intent.set_scheme(ids.volume, SchemeChoice::new("mapvol", Firmness::Hard));
        let plan = driver.plan(&input, &intent).expect("plan");
        assert!(plan.roles_of(sm_scheme_api::Target::Surface(ids.faces[4])).next().is_none());
        let est = Driver::estimate_cells(&plan, &topo, &sel);
        assert!((est - want).abs() < 1e-9 * want, "mapped {n:?}: {est}");
    }
}

/// W6-5: a tetrahedral brick of spacing 0.5 is `12 V / h^3` tets (a regular tetrahedron gives
/// `6 sqrt(2) = 8.49`, and the tet mesher makes up to 1.2 times that) plus the boundary triangles
/// `4/sqrt(3) A / h^2` (the term that keeps a tiny mesh from being under-counted).
#[test]
fn tets_are_volume_over_h_cubed_plus_boundary_triangles() {
    let (topo, ids, model) = brick_setup([2.0, 3.0, 4.0]);
    let reg = registry();
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let driver = Driver::new(&reg, &solver, &picker);
    let sel = [ids.volume];
    let input = MeshInput::new(&topo, &model, &WholeFaces, &sel);
    let plan_for = |n: [u32; 3]| {
        let mut intent = counts(&ids, n);
        intent.set_scheme(ids.volume, SchemeChoice::new("tetvol", Firmness::Hard));
        driver.plan(&input, &intent).expect("plan")
    };
    let est = Driver::estimate_cells(&plan_for([4, 6, 8]), &topo, &sel);
    let want = 12.0 * 24.0 * 8.0 + 4.0 / 3.0_f64.sqrt() * 52.0 / 0.25;
    assert!((est - want).abs() < 1e-6 * want, "{est} against {want}");
    // The regular-tetrahedron count is below it: the estimate leans high.
    assert!(est > 6.0 * 2.0_f64.sqrt() * 24.0 * 8.0);
    // Halving the spacing multiplies the volume term by 8 and the boundary term by 4.
    let est = Driver::estimate_cells(&plan_for([8, 12, 16]), &topo, &sel);
    let want = 12.0 * 24.0 * 64.0 + 4.0 / 3.0_f64.sqrt() * 52.0 / 0.0625;
    assert!((est - want).abs() < 1e-6 * want, "{est} against {want}");
}

/// A size field that varies along x, optionally invalid beyond `bad_x`.
struct Ramp {
    bad_x: f64,
}

impl SizeField for Ramp {
    fn size(&self, p: Point3) -> f64 {
        if p.x > self.bad_x { -1.0 } else { 0.2 + 0.3 * p.x }
    }
}

fn plan_with(exec: Option<&dyn sm_scheme_api::Executor>, field: &Ramp) -> Result<sm_scheme_api::Plan, String> {
    let (topo, ids, model) = brick_setup([2.0, 2.0, 2.0]);
    let reg = registry();
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let mut driver = Driver::new(&reg, &solver, &picker);
    driver.size = Some(field);
    driver.exec = exec;
    let sel = [ids.volume];
    let input = MeshInput::new(&topo, &model, &WholeFaces, &sel);
    driver.plan(&input, &MeshIntent::default()).map_err(|e| e.to_string())
}

#[test]
fn concurrent_goals_give_the_serial_plan() {
    let f = Ramp { bad_x: f64::INFINITY };
    let serial = plan_with(None, &f).expect("serial plan");
    assert!(serial.intervals.iter().any(|p| p.1 > 1));
    for t in [1, 2, 4, 8] {
        let par = plan_with(Some(&ScopedThreads(t)), &f).expect("plan");
        assert_eq!(par, serial, "{t} threads");
    }
    assert_eq!(plan_with(Some(&Sequential), &f).expect("plan"), serial);
}

#[test]
fn concurrent_goal_error_is_the_serial_one() {
    let f = Ramp { bad_x: 1.0 };
    let serial = plan_with(None, &f).expect_err("serial refuses");
    assert!(serial.contains("size field gave"), "{serial}");
    for t in [2, 4, 8] {
        assert_eq!(plan_with(Some(&ScopedThreads(t)), &f).expect_err("refuses"), serial, "{t} threads");
    }
}
