//! W5-MESH-PAVE at scheme level: a planar 13 x 13 plate with 3 x 3 holes, one count per edge
//! (the loops of the `step-clean-grid-spacer` face as the default sizing leaves them: 4 nodes
//! on the outer loop and 4 on every hole), meshed through `Driver::mesh` with `pave` forced
//! (hard), so a failure of `Pave::generate` is an error and not a silent fall back to `tri`.
//! Before W5 this ended in `pave (Geometry): no perfect matching: 52 triangles left unmatched`.
//!
//! The holes are diamonds here (one straight edge per side) where the refcorpus face has
//! round holes of 4 nodes: the boundary nodes are the same points.
#![allow(clippy::needless_range_loop)]

use crate::common;

use common::*;
use sm_mesh_api::{CellIx, CellShape, MeshRead, validate};
use sm_scheme_api::{Firmness, SchemeChoice, Sequential, Target, geom};
use sm_testkit::loops2d::Region2;

/// The plate and its nine diamond holes (radius 0.6, pitch 3), holes clockwise.
fn plate_region() -> Region2 {
    let outer = vec![(0.0, 0.0), (13.0, 0.0), (13.0, 13.0), (0.0, 13.0)];
    let mut holes = Vec::new();
    for i in 0..3 {
        for j in 0..3 {
            let (cx, cy) = (3.5 + 3.0 * i as f64, 3.5 + 3.0 * j as f64);
            holes.push(vec![(cx + 0.6, cy), (cx, cy - 0.6), (cx - 0.6, cy), (cx, cy + 0.6)]);
        }
    }
    Region2 { name: "grid_spacer_plate", outer, holes, area: 13.0 * 13.0 - 9.0 * 0.72, outer_types: None }
}

#[test]
fn the_grid_spacer_plate_meshes_through_pave_generate() {
    let region = plate_region();
    let fx = sm_testkit::topo::planar_face(&region, 0.0).expect("planar face");
    assert_eq!((fx.loop_count(), fx.euler), (10, -8));
    let model = sm_model_api::Model::new();
    let pairs: Vec<(sm_core::EntityId, u32)> = fx.edges.iter().flatten().map(|e| (*e, 1)).collect();
    let mut intent = hard(&pairs);
    intent.set_scheme(fx.face, SchemeChoice::new("pave", Firmness::Hard));
    let out = mesh_faces(&fx.complex, &model, &[fx.face], &intent, &Sequential).expect("pave must mesh the face");
    assert_eq!(out.plan.target(Target::Surface(fx.face)).map(|t| t.scheme.as_str()), Some("pave"));
    let m = &out.finished.mesh;
    assert!(validate(m).is_empty(), "{:?}", validate(m));
    assert!((0..m.cell_count()).all(|c| m.cell_shape(CellIx::new(c)) == CellShape::Quad));
    assert!((area(m) - region.area).abs() <= 1e-12 * region.area, "area {} vs {}", area(m), region.area);
    assert_eq!(m.vertex_count() as i64 - m.face_count() as i64 + m.cell_count() as i64, -8, "Euler: 1 - 9 holes");
    for c in 0..m.cell_count() {
        let p = corners(m, c);
        let n = (p[2] - p[0]).cross(p[3] - p[1]);
        let centre = sm_core::Point3::new(
            p.iter().map(|q| q.x).sum::<f64>() / 4.0,
            p.iter().map(|q| q.y).sum::<f64>() / 4.0,
            p.iter().map(|q| q.z).sum::<f64>() / 4.0,
        );
        assert!(n.dot(geom::face_normal(&fx.complex, fx.face, centre).expect("normal")) > 0.0, "cell {c} faces away");
    }
    // The scheme's own floor is a 3-D scaled Jacobian above 0.05 (`MIN_SJ_3D`): the minimum
    // over all cells must clear it, and every cell is strictly convex (positive at all corners).
    let (min, mean) = scaled_jacobian(m);
    println!(
        "grid-spacer plate through Pave::generate: {} quads, {} vertices, scaled Jacobian min {min:.3} mean {mean:.3}",
        m.cell_count(),
        m.vertex_count()
    );
    assert!(min > 0.05, "min scaled Jacobian {min}");
    assert!(min >= 0.1, "min scaled Jacobian {min}");
}

/// With a size field the dissection follows the placement it was found at; `Pave::generate`
/// accepts the mesh (not over 2.1 times coarser than wanted) or fails typed, never a reflex
/// quad. At least one of the sizes must mesh.
#[test]
fn the_grid_spacer_plate_with_a_size_field_meshes_or_is_a_typed_failure() {
    use sm_mesh_api::SerialAlloc;
    use sm_scheme_api::{Driver, MeshInput, ReferenceCornerPicker, ReferenceIntervalSolver, WholeFaces};
    let region = plate_region();
    let fx = sm_testkit::topo::planar_face(&region, 0.0).expect("planar face");
    let model = sm_model_api::Model::new();
    let pairs: Vec<(sm_core::EntityId, u32)> = fx.edges.iter().flatten().map(|e| (*e, 1)).collect();
    let mut intent = hard(&pairs);
    intent.set_scheme(fx.face, SchemeChoice::new("pave", Firmness::Hard));
    let reg = registry();
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let mut meshed = 0;
    for size in [1.0, 2.0] {
        let field = sm_scheme_api::ConstantSize(size);
        let mut driver = Driver::new(&reg, &solver, &picker);
        driver.size = Some(&field);
        let sel = [fx.face];
        let input = MeshInput::new(&fx.complex, &model, &WholeFaces, &sel);
        match driver.mesh(&input, &intent, &Sequential, sm_mesh_api::reference::ReferenceBuilder::surface(), &mut SerialAlloc::new()) {
            Ok(out) => {
                let m = &out.finished.mesh;
                assert!(validate(m).is_empty(), "size {size}: {:?}", validate(m));
                assert!((area(m) - region.area).abs() <= 1e-12 * region.area);
                let (min, _) = scaled_jacobian(m);
                println!("size {size}: {} quads, min scaled Jacobian {min:.3}", m.cell_count());
                assert!(min > 0.05, "size {size}: min {min}");
                meshed += 1;
            }
            Err(e) => println!("size {size}: {e}"),
        }
    }
    assert!(meshed >= 1, "no size meshed the plate");
}
