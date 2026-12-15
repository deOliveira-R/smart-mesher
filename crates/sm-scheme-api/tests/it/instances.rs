//! W6-7 MESH item 3: the volume copy relation (C1 to C3 of instancing.md section 4) and the
//! plan-side class detector, on the stub schemes.

use sm_core::Point3;
use sm_model_api::Model;
use sm_scheme_api::stubs::registry;
use sm_topo_api::fixtures::{BrickIds, brick, with_op};
use sm_topo_api::{CellComplex, OpId};

use sm_core::{EntityId, Transform, Vector3};
use sm_mesh_api::reference::ReferenceBuilder;
use sm_mesh_api::{CellIx, MeshRead, SerialAlloc, VertexIx};
use sm_scheme_api::{
    Attempt, CopyReason, Driver, DriverOptions, FailureKind, InstanceMode, MeshInput, MeshIntent, Phase, ReferenceCornerPicker,
    ReferenceIntervalSolver, Rejections, SchemeName, Selection, Sequential, Target, WholeFaces,
};

type Key = [i64; 3];

/// `n` unit bricks in a row along x at pitch 2.0 that do not touch (touching bricks share a face
/// that one of them writes, so the ends differ from the middle: the real lattices are classed by the
/// deck tests of sm-mesher).
fn row_setup(n: usize) -> (CellComplex, Vec<BrickIds>, Model) {
    let mut c = CellComplex::new();
    let ids = with_op(&mut c, OpId(1), |t| {
        let mut v = Vec::new();
        for i in 0..n {
            v.push(brick(t, Point3::new(2.0 * i as f64, 0.0, 0.0), [1.0, 1.0, 1.0])?);
        }
        Ok(v)
    })
    .expect("row");
    (c, ids, Model::new())
}

fn key(m: &dyn MeshRead, v: VertexIx) -> Key {
    let c = m.coords();
    let i = v.get();
    [(c.x[i] * 1e9).round() as i64, (c.y[i] * 1e9).round() as i64, (c.z[i] * 1e9).round() as i64]
}

/// Cells as sorted corner positions with their class entity: numbering-free.
fn canon(m: &dyn MeshRead) -> Canon {
    let mut v: Vec<_> = (0..m.cell_count())
        .map(|c| {
            let c = CellIx::new(c);
            let mut ks: Vec<Key> = m.cell_corners(c).map(|vs| vs.iter().map(|x| key(m, *x)).collect()).unwrap_or_default();
            ks.sort_unstable();
            (m.cell_class(c).entity.to_raw(), ks)
        })
        .collect();
    v.sort();
    v
}

type Canon = Vec<(u64, Vec<Key>)>;
type Ran = (sm_scheme_api::Plan, Option<sm_scheme_api::InstanceStats>, Canon, Vec<EntityId>);

fn run(n: usize, mode: InstanceMode) -> Ran {
    let (topo, ids, model) = row_setup(n);
    let reg = registry();
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let mut driver = Driver::new(&reg, &solver, &picker);
    driver.options = DriverOptions::new().with_instances(mode);
    let sel: Vec<EntityId> = ids.iter().map(|b| b.volume).collect();
    let input = MeshInput::new(&topo, &model, &WholeFaces, &sel);
    let intent = MeshIntent::default();
    let (plan, stats) = driver.plan_with_stats(&input, &intent, &Rejections::default()).expect("plan");
    let mut alloc = SerialAlloc::new();
    let out = driver.mesh(&input, &intent, &Sequential, ReferenceBuilder::new(), &mut alloc).expect("mesh");
    let c = canon(&out.finished.mesh);
    (plan, stats, c, sel)
}

#[test]
fn a_row_of_equal_bricks_is_one_class_and_the_mesh_equals_a_fresh_one() {
    for n in [2usize, 4] {
        let (off_plan, off_stats, off_mesh, _) = run(n, InstanceMode::Off);
        assert!(off_stats.is_none());
        assert!(off_plan.copies.iter().all(|c| !matches!(c.root, Target::Volume(_))));
        let (plan, stats, mesh, sel) = run(n, InstanceMode::Detect);
        let stats = stats.expect("stats");
        assert_eq!(stats.volumes, n);
        assert_eq!(stats.copied_volumes, n - 1, "{stats:?}");
        let class = plan.copies.iter().find(|c| matches!(c.root, Target::Volume(_))).expect("volume class");
        assert_eq!(class.root, Target::Volume(sel[0]));
        assert_eq!(class.members.len(), n - 1);
        for (i, m) in class.members.iter().enumerate() {
            assert_eq!(m.target, Target::Volume(sel[i + 1]));
            // The transform is the translation of the pitch.
            let want = Transform::translation(Vector3::new(2.0 * (i + 1) as f64, 0.0, 0.0));
            assert_eq!(m.from_root, want);
            let tp = plan.target(m.target).expect("member row");
            assert!(matches!(tp.selection, Selection::Copy { .. }));
            assert_eq!(tp.scheme.as_str(), "copy");
            let c = plan.problem.copies.iter().find(|r| r.item.target == m.target).expect("constraint");
            assert!(matches!(c.item.reason, CopyReason::Instance { .. }));
        }
        assert_eq!(mesh, off_mesh, "x{n}: the member meshes equal a fresh generation");
    }
}

#[test]
fn off_changes_nothing_in_the_plan() {
    let (a, _, ma, _) = run(3, InstanceMode::Off);
    let (b, _, mb, _) = run(3, InstanceMode::Off);
    assert_eq!(serde_json::to_string(&a).expect("json"), serde_json::to_string(&b).expect("json"));
    assert!(!serde_json::to_string(&a).expect("json").contains("instances"));
    assert_eq!(ma, mb);
}

#[test]
fn a_rejected_member_is_left_out_and_impose_by_shape_is_an_error() {
    let (topo, ids, model) = row_setup(3);
    let reg = registry();
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let mut driver = Driver::new(&reg, &solver, &picker);
    driver.options = DriverOptions::new().with_instances(InstanceMode::Detect);
    let sel: Vec<EntityId> = ids.iter().map(|b| b.volume).collect();
    let input = MeshInput::new(&topo, &model, &WholeFaces, &sel);
    let intent = MeshIntent::default();
    let mut rej = Rejections::default();
    rej.insert(Attempt::new(Target::Volume(sel[1]), SchemeName::new(SchemeName::COPY), Phase::Generate, FailureKind::Rejected, "closure"));
    let (plan, stats) = driver.plan_with_stats(&input, &intent, &rej).expect("plan");
    let stats = stats.expect("stats");
    assert_eq!(stats.excluded_rejected, 1);
    let class = plan.copies.iter().find(|c| matches!(c.root, Target::Volume(_))).expect("class of the others");
    assert_eq!(class.members.iter().map(|m| m.target).collect::<Vec<_>>(), vec![Target::Volume(sel[2])]);
    driver.options = DriverOptions::new().with_instances(InstanceMode::ImposeByShape);
    assert!(driver.plan(&input, &intent).is_err());
}
