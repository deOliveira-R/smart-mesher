//! `geom.jacobian` for the linear hex: the sound Bernstein test, against analytic results.

use crate::common::*;
use sm_core::{EntityKind, Point3};
use sm_mesh_api::reference::{ReferenceBuilder, ReferenceMesh};
use sm_mesh_api::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

/// Counts the allocations of the current thread only (the other tests run in parallel).
struct Counting;
thread_local! { static ALLOCS: Cell<u64> = const { Cell::new(0) }; }
// SAFETY: forwards to the system allocator unchanged; the counter is a const-initialised
// thread-local `Cell` with no destructor, so counting never allocates.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.with(|c| c.set(c.get() + 1));
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static A: Counting = Counting;

type H = [[f64; 3]; 8];

const UNIT: H = [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.], [0., 0., 1.], [1., 0., 1.], [1., 1., 1.], [0., 1., 1.]];

fn hex(p: &H) -> ReferenceMesh {
    let mut b = ReferenceBuilder::new();
    let vs: Vec<VertexIx> = p
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let v = b.add_vertex(Point3::new(q[0], q[1], q[2])).unwrap();
            b.set_class(MeshEntityRef::Vertex(v), on(EntityKind::TopoVertex, 1 + i as u64)).unwrap();
            v
        })
        .collect();
    let added = b.add_cell_from_vertices(CellShape::Hex, &vs).unwrap();
    b.set_class(MeshEntityRef::Cell(added.cell), vol()).unwrap();
    for (i, sf) in added.faces.iter().enumerate() {
        b.set_class(MeshEntityRef::Face(sf.face()), on(EntityKind::TopoFace, 1 + i as u64)).unwrap();
    }
    b.finish(&mut SerialAlloc::new()).unwrap().mesh
}

fn findings(p: &H) -> Vec<Violation> {
    validate_geometry(&hex(p), &GeomTol::default())
}
fn jac_flag(p: &H) -> bool {
    findings(p).iter().any(|v| v.code == ViolationCode::GeomJacobian)
}
fn fan_flag(p: &H) -> bool {
    findings(p).iter().any(|v| matches!(v.code, ViolationCode::GeomVolume | ViolationCode::GeomSideTet | ViolationCode::GeomNormal))
}

/// Independent Jacobian determinant at `(s, t, u)` in `[0, 1]^3` by the derivatives of the
/// trilinear shape functions (not through the Bernstein form of the code under test).
fn det_h(p: &H, s: f64, t: f64, u: f64) -> f64 {
    const RING: [(usize, usize); 4] = [(0, 0), (1, 0), (1, 1), (0, 1)];
    let bf = |a: usize, x: f64| if a == 0 { 1.0 - x } else { x };
    let df = |a: usize| if a == 0 { -1.0 } else { 1.0 };
    let (mut xs, mut xt, mut xu) = ([0.0; 3], [0.0; 3], [0.0; 3]);
    for k in 0..2 {
        for (r, &(i, j)) in RING.iter().enumerate() {
            let q = p[4 * k + r];
            for c in 0..3 {
                xs[c] += q[c] * df(i) * bf(j, t) * bf(k, u);
                xt[c] += q[c] * bf(i, s) * df(j) * bf(k, u);
                xu[c] += q[c] * bf(i, s) * bf(j, t) * df(k);
            }
        }
    }
    xs[0] * (xt[1] * xu[2] - xt[2] * xu[1]) - xs[1] * (xt[0] * xu[2] - xt[2] * xu[0]) + xs[2] * (xt[0] * xu[1] - xt[1] * xu[0])
}

fn grid_min(p: &H, n: usize) -> f64 {
    let mut m = f64::INFINITY;
    for i in 0..=n {
        for j in 0..=n {
            for k in 0..=n {
                m = m.min(det_h(p, i as f64 / n as f64, j as f64 / n as f64, k as f64 / n as f64));
            }
        }
    }
    m
}

/// Unit square base, top rotated by `theta` degrees about the vertical axis through the centre,
/// height `h`.
fn rotated_top(theta: f64, h: f64) -> H {
    let (c, s) = (theta.to_radians().cos(), theta.to_radians().sin());
    let mut p = UNIT;
    for i in 0..4 {
        let (x, y) = (p[i][0] - 0.5, p[i][1] - 0.5);
        p[4 + i] = [0.5 + c * x - s * y, 0.5 + s * x + c * y, h];
    }
    p
}

/// The top square mapped by `diag(l1, l2)` about the centre, lifted by `h`. Then
/// `J = h (1 - u + u l1)(1 - u + u l2)` for every `(s, t)`.
fn mapped_top(l1: f64, l2: f64, h: f64) -> H {
    let mut p = UNIT;
    for i in 0..4 {
        p[4 + i] = [0.5 + l1 * (p[i][0] - 0.5), 0.5 + l2 * (p[i][1] - 0.5), h];
    }
    p
}

#[test]
fn flat_unit_hex_in_the_exporter_node_order_passes() {
    assert_eq!(hex_jacobian_status(&UNIT), JacobianStatus::Positive);
    assert!(findings(&UNIT).is_empty(), "{:?}", findings(&UNIT));
    // far from the origin, small, and large
    for (o, sc) in [(1.0e6, 1.0), (0.0, 1.0e-3), (-3.0e3, 1.0e4), (0.0, 1.0e-150), (0.0, 1.0e150)] {
        let mut p = UNIT;
        for q in &mut p {
            *q = q.map(|x| o + sc * x);
        }
        assert!(hex_jacobian_positive(&p), "offset {o} scale {sc}");
    }
    // mirrored: J = -1 everywhere
    let mut m = UNIT;
    for q in &mut m {
        q[0] = 1.0 - q[0];
    }
    assert_eq!(hex_jacobian_status(&m), JacobianStatus::Negative);
    assert!(jac_flag(&m));
}

/// The top face rotated by `theta` about the axis: `J = h det((1-u) I + u R)
/// = h (1 - 2 u (1 - u)(1 - cos theta))`, minimum `h (1 + cos theta) / 2` at `u = 1/2`.
/// It reaches zero only at 180 degrees, and there it touches, never crosses: just below and just
/// above pass, exactly 180 does not.
#[test]
fn rotated_top_folds_exactly_at_a_half_turn() {
    for th in [0.0, 30.0, 90.0, 179.0, 179.9, 179.99, 180.01, 180.1, 181.0, 270.0, 359.0] {
        let p = rotated_top(th, 1.5);
        let want = 1.5 * (1.0 + th.to_radians().cos()) / 2.0;
        assert!((det_h(&p, 0.3, 0.6, 0.5) - want).abs() < 1e-12, "theta {th}");
        assert_eq!(hex_jacobian_status(&p), JacobianStatus::Positive, "theta {th}, min J {want:e}");
    }
    let p = rotated_top(180.0, 1.5);
    assert_ne!(hex_jacobian_status(&p), JacobianStatus::Positive);
    assert!(jac_flag(&p));
}

/// `mapped_top(l1, l2)` with `l1, l2 < 0`: all eight nodal determinants are positive
/// (`J = h` at the base, `h l1 l2` at the top), yet `J = h (1 - u + u l1)(1 - u + u l2)` is
/// negative for `u` between `1/(1 - l1)` and `1/(1 - l2)`; for `diag(-1, -3)` the minimum is
/// `-h/8` at `u = 3/8`. Sampling the nodes misses it; it lives inside, and reaches the faces and
/// edges (the whole slab).
#[test]
fn negative_inside_with_eight_positive_nodes() {
    let p = mapped_top(-1.0, -3.0, 2.0);
    for (i, j, k) in (0..8).map(|n| (n & 1, (n >> 1) & 1, (n >> 2) & 1)) {
        assert!(det_h(&p, i as f64, j as f64, k as f64) > 0.0);
    }
    assert!((det_h(&p, 0.2, 0.7, 0.375) - (-0.25)).abs() < 1e-12); // h * (1/4)(-1/2) * ... = -h/8 = -0.25
    assert!((det_h(&p, 0.0, 0.0, 0.375) - (-0.25)).abs() < 1e-12); // on an edge
    assert!((det_h(&p, 0.0, 0.5, 0.375) - (-0.25)).abs() < 1e-12); // on a face
    assert_eq!(hex_jacobian_status(&p), JacobianStatus::Negative);
    assert!(jac_flag(&p));
    // The same cell with the top a point reflection of equal scales touches zero (never positive).
    assert!(!hex_jacobian_positive(&mapped_top(-1.0, -1.0, 2.0)));
    // Positive eigenvalues never fold.
    assert!(hex_jacobian_positive(&mapped_top(1.0, 3.0, 2.0)));
    assert!(hex_jacobian_positive(&mapped_top(0.01, 5.0, 2.0)));
    // The analytic bound: l = -1 and -(1+e) have min -h e^2 / (4 (1+e)) ... negative for any e > 0.
    assert!(!hex_jacobian_positive(&mapped_top(-1.0, -1.01, 2.0)));
}

/// Fan checks pass and the Jacobian fails, and the reverse: two cells found by a seeded search
/// (LCG seed 7, the unit hex perturbed by up to 0.2, 0.35 and 0.5 per coordinate; the first of
/// each kind with a 12^3 grid minimum below -0.05, resp. above 0.02).
const FAN_OK_JAC_BAD: H = [
    [0.25051120773249247, -0.35082610944385095, -0.08408159568214024],
    [0.5679803334565732, 0.16268134737229856, -0.2759681809489335],
    [0.9412876789992938, 0.5655184741713734, -0.4424592553501624],
    [0.09305031633667549, 1.123206937161905, 0.2598523998401643],
    [0.41570027139372734, 0.018767225308042645, 1.0952182054218071],
    [0.9384576623262852, -0.0712510518073326, 0.8707389280285297],
    [0.9031179940534418, 0.5113647818691764, 0.5864621961510653],
    [0.0021121067317765307, 0.7369484499120816, 0.8070217548355606],
];
const JAC_OK_FAN_BAD: H = [
    [0.45419669385750794, -0.12881186816185985, -0.02986332579328843],
    [1.484477420944401, -0.22283336074352478, 0.3284527481599794],
    [1.401619112658071, 1.0412787371516132, 0.25712511055033427],
    [-0.3259089986864596, 1.2611661095840532, 0.1920973622593789],
    [0.43656596030048933, 0.04949092987823667, 1.265930979472103],
    [0.6036993131441609, -0.43082335502748714, 0.7994360325833036],
    [1.2572631580976439, 1.0448947541337117, 1.483541022643891],
    [0.4617246603952464, 1.1736608906064196, 0.9864475488329032],
];

#[test]
fn fan_checks_and_jacobian_do_not_imply_each_other() {
    let p = FAN_OK_JAC_BAD;
    assert!(jac_flag(&p) && !fan_flag(&p), "{:?}", findings(&p));
    assert!(grid_min(&p, 12) < -0.05);
    let p = JAC_OK_FAN_BAD;
    assert!(!jac_flag(&p) && fan_flag(&p), "{:?}", findings(&p));
    assert!(grid_min(&p, 40) > 0.0);
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
    }
}

fn perturbed(r: &mut Rng, amp: f64) -> H {
    let mut p = UNIT;
    for q in &mut p {
        for x in q.iter_mut() {
            *x += amp * r.next();
        }
    }
    p
}

/// Soundness against sampling: a cell reported positive has no sample at or below zero; a cell
/// with a sample at or below zero is never reported positive; both outcomes occur.
#[test]
fn the_test_agrees_with_dense_sampling() {
    let mut r = Rng(12345);
    let (mut pos, mut neg, mut und) = (0, 0, 0);
    for n in 0..4000 {
        let p = perturbed(&mut r, [0.15, 0.3, 0.45, 0.6][n % 4]);
        let g = grid_min(&p, 10);
        match hex_jacobian_status(&p) {
            JacobianStatus::Positive => {
                assert!(g > 0.0, "{p:?}");
                pos += 1;
            }
            JacobianStatus::Negative => neg += 1,
            JacobianStatus::Undecided => und += 1,
        }
        if g <= 0.0 {
            assert!(!hex_jacobian_positive(&p), "{p:?}");
        }
    }
    assert!(pos > 500 && neg > 500 && und < 5, "{pos} {neg} {und}");
}

#[test]
fn undecided_is_reported_as_such_and_degenerate_input_never_passes() {
    // A hex collapsed to zero volume has J = 0 everywhere: stuck at once, a finding that says so.
    let mut flat = UNIT;
    for q in &mut flat {
        q[2] = 0.0;
    }
    assert_eq!(hex_jacobian_status(&flat), JacobianStatus::Undecided);
    let f = findings(&flat);
    assert!(f.iter().any(|v| v.code == ViolationCode::GeomJacobian && v.detail.contains("undecided")), "{f:?}");
    let mut bad = UNIT;
    bad[3][0] = f64::NAN;
    assert_ne!(hex_jacobian_status(&bad), JacobianStatus::Positive);
    bad[3][0] = f64::INFINITY;
    assert_ne!(hex_jacobian_status(&bad), JacobianStatus::Positive);
    assert!(!hex_jacobian_positive(&[[0.0; 3]; 8]));
    // A negative finding says "not positive".
    let mut m = UNIT;
    m.swap(0, 4);
    m.swap(1, 5);
    m.swap(2, 6);
    m.swap(3, 7);
    assert!(findings(&m).iter().any(|v| v.code == ViolationCode::GeomJacobian && v.detail.contains("not positive")));
}

/// Same answers twice, and from several threads; no heap allocation inside the test.
#[test]
fn deterministic_and_allocation_free() {
    let run = || {
        let mut r = Rng(99);
        (0..500).map(|n| hex_jacobian_status(&perturbed(&mut r, [0.2, 0.5][n % 2]))).collect::<Vec<_>>()
    };
    let a = run();
    assert_eq!(a, run());
    let hs: Vec<_> = (0..4).map(|_| std::thread::spawn(run)).collect();
    for h in hs {
        assert_eq!(h.join().unwrap(), a);
    }
    let cells: Vec<H> = {
        let mut r = Rng(5);
        (0..300).map(|n| perturbed(&mut r, [0.2, 0.5, 0.0][n % 3])).collect()
    };
    let mut hard = cells.clone();
    hard.push(mapped_top(-1.0, -3.0, 2.0));
    hard.push(rotated_top(179.99, 1.0));
    hard.push(rotated_top(180.0, 1.0));
    let before = ALLOCS.with(Cell::get);
    let mut k = 0;
    for p in &hard {
        k += usize::from(hex_jacobian_positive(p));
    }
    assert_eq!(ALLOCS.with(Cell::get), before, "the test allocated");
    assert!(k > 50);
}
