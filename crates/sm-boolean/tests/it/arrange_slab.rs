//! INT-ARRANGE-LOOPS: a slab over a ring of seven hexagonal prisms (the kernel side of the hex
//! slab import). The slab's contact face is imprinted with the seven hexagons in one pass.

use crate::common;

use common::*;
use sm_boolean::{BoolOptions, BoolRule, CutTool, ImprintOptions, WebcutOptions, boolean, imprint_bodies, webcut};
use sm_core::{EntityId, Point3, Vector3};
use sm_topo_api::{CellComplex, TopologyView, TopologyViewExt};

const PITCH: f64 = 2.0;

/// A hexagonal prism (flat-to-flat `PITCH`, flats facing the six lattice directions) between `z0` and `z1`.
fn hex_prism(t: &mut CellComplex, op: &mut u64, c: [f64; 2], z0: f64, z1: f64) -> EntityId {
    let big = PITCH * 4.0;
    let mut body = brick(t, *op, [c[0] - big, c[1] - big, z0], [2.0 * big, 2.0 * big, z1 - z0]).body;
    *op += 1;
    for k in 0..6 {
        let a = f64::from(k) * core::f64::consts::FRAC_PI_3;
        let n = Vector3::new(a.cos(), a.sin(), 0.0);
        let o = Point3::new(c[0] + 0.5 * PITCH * n.x, c[1] + 0.5 * PITCH * n.y, 0.0);
        let r =
            in_op(t, *op, |t| webcut(t, &[body], &CutTool::Plane { origin: o, normal: n }, &WebcutOptions::default())).expect("hex cut");
        *op += 1;
        body = r.negative[0];
    }
    body
}

/// The middle hexagon and its six neighbours.
fn ring_centres() -> Vec<[f64; 2]> {
    let mut v = vec![[0.0, 0.0]];
    for k in 0..6 {
        let a = f64::from(k) * core::f64::consts::FRAC_PI_3;
        v.push([PITCH * a.cos(), PITCH * a.sin()]);
    }
    v
}

/// A slab `[-half, half]^2` of height 1 over (`above`) or under the hexagon ring (whose prisms
/// span z in [0, 1] or [1, 2]); the contact plane is z = 1 either way.
fn check(half: f64, above: bool, unite_ring: bool) -> u64 {
    let mut t = CellComplex::new();
    let mut op = 1;
    let (z0, zs0) = if above { (0.0, 1.0) } else { (1.0, 0.0) };
    let slab = brick(&mut t, op, [-half, -half, zs0], [2.0 * half, 2.0 * half, 1.0]).body;
    op += 1;
    let mut bodies = vec![slab];
    for c in ring_centres() {
        bodies.push(hex_prism(&mut t, &mut op, c, z0, z0 + 1.0));
    }
    if unite_ring {
        // The importer's shape: the slab against one body made of the seven prisms.
        let r =
            in_op(&mut t, op, |t| boolean(t, BoolRule::Unite, &bodies[1..2], &bodies[2..], &BoolOptions::default())).expect("unite ring");
        op += 1;
        bodies = vec![slab, r.bodies[0]];
    }
    let o = in_op(&mut t, op, |t| imprint_bodies(t, &bodies, &ImprintOptions { merge: true, tol: None })).expect("one-pass imprint");
    assert!(!o.faces.is_empty());
    assert_valid(&t);
    let hex_area = 1.5 * 3f64.sqrt() * PITCH * PITCH / 3.0;
    let slab_vol = t.boundary(slab)[0].cell;
    let (mut hexes, mut remainder, mut sum) = (0, 0.0, 0.0);
    for &f in t.volume_faces(slab_vol) {
        if !t.face_outline(f).iter().all(|p| (p.z - 1.0).abs() < 1e-12) {
            continue;
        }
        let area = t.face_moments(f).expect("moments").area;
        sum += area;
        if t.is_interface_face(f) {
            assert!((area - hex_area).abs() < 1e-12 * hex_area, "{area}");
            hexes += 1;
        } else {
            remainder += area;
        }
    }
    assert_eq!(hexes, 7);
    // Every face bounds one volume or two different ones, and the interface faces exactly two.
    for &f in t.cells(sm_topo_api::Dim::Face) {
        let mut vols: Vec<EntityId> = t.coboundary(f).iter().map(|u| u.cell).collect();
        vols.dedup();
        assert!((1..=2).contains(&vols.len()), "face {f:?} bounds {} volumes", vols.len());
        assert_eq!(t.is_interface_face(f), vols.len() == 2, "face {f:?}");
    }
    let full = 4.0 * half * half;
    assert!((sum - full).abs() < 1e-12 * full, "{sum} vs {full}");
    assert!((remainder - (full - 7.0 * hex_area)).abs() < 1e-9, "{remainder}");
    t.canonical_hash()
}

#[test]
fn a_slab_above_a_hexagon_ring_imprints_in_one_pass() {
    check(6.0, true, false);
}

#[test]
fn a_slab_below_a_hexagon_ring_imprints_in_one_pass() {
    check(6.0, false, false);
}

#[test]
fn a_slab_whose_edges_lie_on_the_ring_hull_imprints() {
    // x = +-3 is the flat of the outer hexagons: the slab edge coincides with a hexagon edge.
    check(3.0, true, false);
    check(3.0, false, false);
}

#[test]
fn a_slab_against_the_united_ring_imprints() {
    check(6.0, true, true);
    check(6.0, false, true);
    check(3.0, true, true);
}

#[test]
fn the_slab_imprint_is_deterministic_across_runs_and_thread_counts() {
    let run = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| (check(6.0, true, false), check(3.0, false, true)))
    };
    let base = run(1);
    for threads in [1, 4] {
        for _ in 0..2 {
            assert_eq!(run(threads), base, "{threads} threads");
        }
    }
}
