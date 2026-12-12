//! W5-MESH-PAVE: boundaries whose triangle dual has no perfect matching of convex pairs
//! (`NoPerfectMatching` before W5) now give an all-quad mesh of strictly convex quads, or the
//! typed refusal `NoConvexQuads`. Repros are kernel inputs (boundary loops, identity metric);
//! the scheme-level run of the grid-spacer face is in `scheme_grid_spacer.rs`:
//!
//! 1. the failing face of `step-clean-grid-spacer` (a 13 x 13 plate with 3 x 3 round holes of
//!    radius 0.6, pitch 3, built by FreeCAD in the refcorpus): its loops as the default sizing
//!    leaves them (4 nodes per circle, 4 on the outer loop), dumped from the scheme once;
//! 2. gap annuli like the one of the committed `pin` fixture (radii 0.4 and 0.418) with
//!    unequal node counts, and a hand-built plate with 3 x 3 holes.
//!
//! Checks are exact where they can be: positive quad area by `orient2d`, the quad areas against
//! the shoelace area of the loops, and the Euler characteristic.

use sm_math::{Sign, orient2d};
use sm_scheme_pave::{PaveError, PaveOptions, QuadMesh2, pave_region};
use sm_testkit::determinism::check_f64_bits;
use std::collections::BTreeMap;

const ID: fn([f64; 2]) -> [f64; 3] = |_| [1.0, 0.0, 1.0];

fn circle(c: [f64; 2], r: f64, n: usize, ccw: bool) -> Vec<[f64; 2]> {
    (0..n)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / n as f64 * if ccw { 1.0 } else { -1.0 };
            [c[0] + r * a.cos(), c[1] + r * a.sin()]
        })
        .collect()
}

/// Loops of the failing face of `step-clean-grid-spacer`, as `pave` receives them.
fn grid_spacer() -> Vec<Vec<[f64; 2]>> {
    let mut loops = vec![vec![[0.0, 13.0], [0.0, 0.0], [13.0, 0.0], [13.0, 13.0]]];
    for (cx, cy) in [(3.5, 3.5), (6.5, 3.5), (9.5, 3.5), (3.5, 6.5), (3.5, 9.5), (6.5, 6.5), (9.5, 6.5), (6.5, 9.5), (9.5, 9.5)] {
        // 0.6 radius, 4 nodes starting at angle 0 (the dumped loops start at (cx + 0.6, cy)).
        loops.push(vec![[cx + 0.6, cy], [cx, cy - 0.6], [cx - 0.6, cy], [cx, cy + 0.6]]);
    }
    loops
}

/// A plate with 3 x 3 holes, `n_out` nodes per side and `n_hole` per circle.
fn plate(n_out: usize, n_hole: usize) -> Vec<Vec<[f64; 2]>> {
    let side = 13.0;
    let mut outer = Vec::new();
    for (a, d) in [([0.0, 0.0], [1.0, 0.0]), ([side, 0.0], [0.0, 1.0]), ([side, side], [-1.0, 0.0]), ([0.0, side], [0.0, -1.0])] {
        for k in 0..n_out {
            let t = side * k as f64 / n_out as f64;
            outer.push([a[0] + t * d[0], a[1] + t * d[1]]);
        }
    }
    let mut loops = vec![outer];
    for i in 0..3 {
        for j in 0..3 {
            loops.push(circle([3.5 + 3.0 * i as f64, 3.5 + 3.0 * j as f64], 0.6, n_hole, false));
        }
    }
    loops
}

fn annulus(n_out: usize, n_in: usize) -> Vec<Vec<[f64; 2]>> {
    vec![circle([0.0; 2], 0.418, n_out, true), circle([0.0; 2], 0.4, n_in, false)]
}

fn shoelace(l: &[[f64; 2]]) -> f64 {
    0.5 * (0..l.len()).map(|k| l[k][0] * l[(k + 1) % l.len()][1] - l[(k + 1) % l.len()][0] * l[k][1]).sum::<f64>()
}

/// Exact: the quad is simple with positive area when some diagonal splits it into two
/// counter-clockwise triangles.
fn positive_area(p: [[f64; 2]; 4]) -> bool {
    let tri = |a: usize, b: usize, c: usize| orient2d(p[a], p[b], p[c]) == Sign::Positive;
    (tri(0, 1, 2) && tri(0, 2, 3)) || (tri(1, 2, 3) && tri(1, 3, 0))
}

/// What the quality measures of the crate say about a mesh: (quads with a corner that is not
/// strictly convex, smallest corner sine, smallest interior angle in degrees).
fn quality(m: &QuadMesh2) -> (usize, f64, f64) {
    let (mut reflex, mut min_sine, mut min_angle) = (0, f64::INFINITY, f64::INFINITY);
    for q in &m.quads {
        let p: Vec<[f64; 2]> = q.iter().map(|i| m.points[*i as usize]).collect();
        let mut bad = false;
        for k in 0..4 {
            let (a, b, c) = (p[(k + 3) % 4], p[k], p[(k + 1) % 4]);
            let (e1, e2) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
            let cross = e1[0] * e2[1] - e1[1] * e2[0];
            let s = cross / (e1[0].hypot(e1[1]) * e2[0].hypot(e2[1]));
            bad |= s <= 0.0;
            min_sine = min_sine.min(s);
            min_angle = min_angle.min(180.0 - cross.atan2(e1[0] * e2[0] + e1[1] * e2[1]).to_degrees());
        }
        reflex += usize::from(bad);
    }
    (reflex, min_sine, min_angle)
}

/// Smallest corner sine every quad must reach: the scheme's own 3-D floor (`MIN_SJ_3D`).
const FLOOR: f64 = 0.05;

/// The acceptance of the task for one input: `Ok` with the mesh after every check, or the typed
/// refusal `NoConvexQuads` (never `NoPerfectMatching`, never a mesh with a reflex quad).
fn check(name: &str, loops: &[Vec<[f64; 2]>]) -> Result<QuadMesh2, PaveError> {
    let nb: usize = loops.iter().map(Vec::len).sum();
    assert_eq!(nb % 2, 0, "{name}: the repro must have an even total");
    let m = match pave_region(loops, &ID, None, &PaveOptions::default()) {
        Ok(m) => m,
        Err(e @ PaveError::NoConvexQuads { .. }) => {
            println!("{name}: nodes {nb}, typed refusal: {e}");
            return Err(e);
        }
        Err(e) => panic!("{name}: {e}"),
    };
    // Boundary nodes are the input, bit for bit.
    let input: Vec<[f64; 2]> = loops.iter().flatten().copied().collect();
    assert_eq!(&m.points[..nb], &input[..], "{name}: boundary nodes");
    // Every quad has positive area (exact).
    for q in &m.quads {
        let p: [[f64; 2]; 4] = std::array::from_fn(|k| m.points[q[k] as usize]);
        assert!(positive_area(p), "{name}: quad {q:?} has no positive area");
    }
    // Quad areas sum to the face area: outer loop minus holes (shoelace, holes wind clockwise).
    let face: f64 = loops.iter().map(|l| shoelace(l)).sum();
    let sum: f64 = m.quads.iter().map(|q| shoelace(&q.map(|i| m.points[i as usize]))).sum();
    assert!((sum - face).abs() <= 1e-12 * face.abs(), "{name}: quad area {sum} against face area {face}");
    // Manifold with the right boundary: each input segment in one quad, other edges in two.
    let mut edges: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for q in &m.quads {
        for k in 0..4 {
            let (a, b) = (q[k], q[(k + 1) % 4]);
            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let mut at = 0;
    let mut boundary = std::collections::BTreeSet::new();
    for l in loops {
        for k in 0..l.len() {
            let (a, b) = ((at + k) as u32, (at + (k + 1) % l.len()) as u32);
            boundary.insert((a.min(b), a.max(b)));
        }
        at += l.len();
    }
    for (e, n) in &edges {
        assert_eq!(*n, if boundary.contains(e) { 1 } else { 2 }, "{name}: edge {e:?}");
    }
    assert!(boundary.iter().all(|e| edges.contains_key(e)), "{name}: a boundary segment is not in a quad");
    // V - E + F = 1 - holes.
    let (v, e, f) = (m.points.len() as i64, edges.len() as i64, m.quads.len() as i64);
    assert_eq!(v - e + f, 1 - (loops.len() as i64 - 1), "{name}: Euler characteristic");
    // Every point is used.
    let used: std::collections::BTreeSet<u32> = m.quads.iter().flatten().copied().collect();
    assert_eq!(used.len(), m.points.len(), "{name}: unused points");
    let (reflex, min_sine, min_angle) = quality(&m);
    assert_eq!(reflex, 0, "{name}: reflex or straight quads");
    assert!(min_sine >= FLOOR, "{name}: min corner sine {min_sine}");
    println!(
        "{name}: nodes {nb}, quads {}, points {}, reflex quads {reflex}, min corner sine {min_sine:.3}, min angle {min_angle:.1} deg, area {sum:.9} (face {face:.9})",
        m.quads.len(),
        m.points.len()
    );
    Ok(m)
}

#[test]
fn the_grid_spacer_face_is_all_convex_quads() {
    let m = check("grid-spacer", &grid_spacer()).expect("the grid-spacer face must mesh");
    // 40 boundary nodes and a 10-loop face: at least 20 quads (no interior points).
    assert!(m.quads.len() >= 20);
}

/// The plates that mesh (with the numbers the run printed); every one is strictly convex.
#[test]
fn hand_built_plates_with_3x3_holes_are_convex_all_quad() {
    for (n_out, n_hole) in [(1, 4), (2, 4), (2, 6), (3, 6), (4, 8), (5, 10)] {
        check(&format!("plate {n_out}/{n_hole}"), &plate(n_out, n_hole)).unwrap_or_else(|e| panic!("plate {n_out}/{n_hole}: {e}"));
    }
}

/// Dissection quality pinned at what the search reached before the early stops were tried
/// (quad count, floor of the smallest corner sine, a hair under the measured value). A change
/// that lowers either, or adds quads, fails here instead of quietly degrading the mesh.
#[test]
fn dissection_quality_is_pinned() {
    // (n_out, n_hole, quads, min sine floor); measured sines: .163 .154 .147 .145 .359 .133 and .369.
    let pins = [
        (1, 4, 118, 0.16),
        (2, 4, 321, 0.15),
        (2, 6, 341, 0.145),
        (3, 6, 222, 0.14),
        (4, 8, 386, 0.35),
        (5, 10, 994, 0.13),
        (8, 12, 1161, 0.36),
    ];
    for (n_out, n_hole, quads, floor) in pins {
        let m = check(&format!("pinned plate {n_out}/{n_hole}"), &plate(n_out, n_hole)).expect("meshes");
        let (_, min_sine, _) = quality(&m);
        assert!(m.quads.len() <= quads, "plate {n_out}/{n_hole}: {} quads, pinned {quads}", m.quads.len());
        assert!(min_sine >= floor, "plate {n_out}/{n_hole}: min sine {min_sine}, pinned {floor}");
    }
}

/// A gap annulus 0.018 wide with unequal node counts has no strictly convex all-quad mesh that
/// the dissection finds (its triangles are slivers): an honest typed refusal, not a mesh with
/// reflex quads and not `NoPerfectMatching`.
#[test]
fn gap_annuli_with_unequal_counts_are_a_typed_refusal() {
    for (no, ni) in [(11, 7), (12, 8), (13, 11), (14, 10), (15, 9), (16, 12)] {
        match check(&format!("annulus {no}/{ni}"), &annulus(no, ni)) {
            Err(PaveError::NoConvexQuads { best_sine_milli }) => assert!(best_sine_milli < 100, "{best_sine_milli}"),
            other => panic!("annulus {no}/{ni}: expected the typed refusal, got {:?}", other.map(|m| m.quads.len())),
        }
    }
}

#[test]
fn an_odd_total_is_the_typed_parity_error() {
    let loops = annulus(13, 12);
    assert_eq!(pave_region(&loops, &ID, None, &PaveOptions::default()).unwrap_err(), PaveError::OddBoundary { total: 25 });
}

#[test]
fn the_fallback_is_bit_identical_across_runs_and_threads() {
    let cases = [grid_spacer(), annulus(13, 11), plate(2, 6)];
    check_f64_bits(2, 2, |_| {
        let mut v = Vec::new();
        for loops in &cases {
            match pave_region(loops, &ID, None, &PaveOptions::default()) {
                Ok(m) => {
                    v.extend(m.points.iter().flatten().copied());
                    v.extend(m.quads.iter().flatten().map(|q| f64::from(*q)));
                    v.push(f64::from(m.rounds));
                }
                Err(e) => v.extend(e.to_string().bytes().map(f64::from)),
            }
        }
        v
    })
    .expect("deterministic");
}
