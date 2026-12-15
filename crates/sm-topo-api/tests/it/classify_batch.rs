//! `classify_points_on_face` gives, point for point, the answers of `classify_point_on_face`.
use sm_core::{EntityId, EntityKind, Point3};
use sm_geom_api::Uv;
use sm_topo_api::fixtures::{brick, cylinder, with_op};
use sm_topo_api::geometry::{classify_point_on_face, classify_points_on_face};
use sm_topo_api::{CellComplex, OpId, PointClass};

/// Every face of a brick (planar, four straight edges) and of a cylinder (a periodic lateral face
/// and two disc caps with circular edges).
fn faces() -> (CellComplex, Vec<EntityId>) {
    let mut topo = CellComplex::new();
    let b = with_op(&mut topo, OpId(1), |t| brick(t, Point3::new(1.0, -2.0, 0.5), [2.0, 3.0, 4.0])).expect("brick");
    let c = with_op(&mut topo, OpId(2), |t| cylinder(t, 1.5, 2.0)).expect("cylinder");
    let fs = b.faces.iter().chain(c.faces.iter()).copied().collect();
    (topo, fs)
}

#[test]
fn the_batch_equals_the_single_point_function_on_a_grid_of_every_face() {
    let (topo, fs) = faces();
    let mut seen = [0_usize; 3];
    for &f in &fs {
        // A grid that reaches the boundary exactly (corners, edge midpoints) and the periodic images.
        let uvs: Vec<Uv> = (-16..=16).flat_map(|i| (-16..=16).map(move |j| Uv::new(f64::from(i) * 0.5, f64::from(j) * 0.5))).collect();
        let batch = classify_points_on_face(&topo, f, &uvs).expect("batch");
        assert_eq!(batch.len(), uvs.len());
        for (uv, got) in uvs.iter().zip(&batch) {
            assert_eq!(*got, classify_point_on_face(&topo, f, *uv).expect("single"), "face {f:?} at {uv:?}");
            seen[match got {
                PointClass::In => 0,
                PointClass::On => 1,
                PointClass::Out => 2,
            }] += 1;
        }
    }
    assert!(seen.iter().all(|&n| n > 0), "the grid must hit In, On and Out: {seen:?}");
}

#[test]
fn an_empty_batch_is_empty_and_a_dead_face_is_an_error_for_both() {
    let (topo, fs) = faces();
    assert_eq!(classify_points_on_face(&topo, fs[0], &[]).expect("empty"), Vec::new());
    let ghost = EntityId::new(EntityKind::TopoFace, 999_999).expect("id");
    assert!(classify_points_on_face(&topo, ghost, &[Uv::new(0.0, 0.0)]).is_err());
    assert!(classify_point_on_face(&topo, ghost, Uv::new(0.0, 0.0)).is_err());
}

/// SplitMix64: a fixed-seed generator (no dependencies, same points on every run).
fn splitmix(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1_u64 << 53) as f64
}

#[test]
fn the_batch_equals_the_single_point_function_at_random_points() {
    let (topo, fs) = faces();
    let mut state = 0x5eed_u64;
    for (case, &f) in fs.iter().cycle().take(90).enumerate() {
        let n = case % 24;
        let uvs: Vec<Uv> = (0..n).map(|_| Uv::new(16.0 * splitmix(&mut state) - 8.0, 16.0 * splitmix(&mut state) - 8.0)).collect();
        let batch = classify_points_on_face(&topo, f, &uvs).expect("batch");
        let single: Vec<PointClass> = uvs.iter().map(|&uv| classify_point_on_face(&topo, f, uv).expect("single")).collect();
        assert_eq!(batch, single, "face {f:?}, case {case}");
    }
}
