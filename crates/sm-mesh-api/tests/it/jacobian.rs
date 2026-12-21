//! `geom.jacobian`: the exact Jacobian-sign test of the linear wedge, against analytic results.

use crate::common::*;
use sm_core::{EntityKind, Point3};
use sm_mesh_api::reference::{ReferenceBuilder, ReferenceMesh};
use sm_mesh_api::*;

type P = [[f64; 3]; 6];

const UNIT: P = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [1., 0., 1.], [0., 1., 1.]];

/// One wedge cell with the given corners (template order), classified like `single_cell`.
fn wedge(p: &P) -> ReferenceMesh {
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
    let added = b.add_cell_from_vertices(CellShape::Wedge, &vs).unwrap();
    b.set_class(MeshEntityRef::Cell(added.cell), vol()).unwrap();
    for (i, sf) in added.faces.iter().enumerate() {
        b.set_class(MeshEntityRef::Face(sf.face()), on(EntityKind::TopoFace, 1 + i as u64)).unwrap();
    }
    b.finish(&mut SerialAlloc::new()).unwrap().mesh
}

fn codes(p: &P) -> Vec<ViolationCode> {
    validate_geometry(&wedge(p), &GeomTol::default()).iter().map(|v| v.code).collect()
}

fn jac_flag(p: &P) -> bool {
    codes(p).contains(&ViolationCode::GeomJacobian)
}

fn fan_flag(p: &P) -> bool {
    codes(p).iter().any(|c| matches!(c, ViolationCode::GeomVolume | ViolationCode::GeomSideTet | ViolationCode::GeomNormal))
}

/// Independent evaluation of the libMesh `Prism6` Jacobian determinant at `(xi, eta, zeta)`,
/// from the shape-function derivatives (not through the Bernstein form of the code under test).
fn det_j(p: &P, xi: f64, eta: f64, ze: f64) -> f64 {
    let l = [1.0 - xi - eta, xi, eta];
    let dl = [[-1.0, -1.0], [1.0, 0.0], [0.0, 1.0]];
    let lz = [(1.0 - ze) / 2.0, (1.0 + ze) / 2.0];
    let (mut a, mut b, mut c) = ([0.0; 3], [0.0; 3], [0.0; 3]);
    for j in 0..2 {
        for i in 0..3 {
            let q = p[3 * j + i];
            for k in 0..3 {
                a[k] += q[k] * dl[i][0] * lz[j];
                b[k] += q[k] * dl[i][1] * lz[j];
                c[k] += q[k] * l[i] * if j == 0 { -0.5 } else { 0.5 };
            }
        }
    }
    a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])
}

/// Smallest determinant over the three vertex columns (where the minimum of the element lies,
/// the weights being convex) scanned at `n + 1` points in zeta.
fn column_min(p: &P, n: usize) -> f64 {
    let mut m = f64::INFINITY;
    for (xi, eta) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)] {
        for k in 0..=n {
            m = m.min(det_j(p, xi, eta, -1.0 + 2.0 * k as f64 / n as f64));
        }
    }
    m
}

/// Smallest determinant over a 3D grid of the element (a lower bound on nothing: a witness only).
fn grid_min(p: &P) -> f64 {
    let mut m = f64::INFINITY;
    for i in 0..=8 {
        for j in 0..=(8 - i) {
            for k in 0..=40 {
                m = m.min(det_j(p, i as f64 / 8.0, j as f64 / 8.0, -1.0 + 2.0 * k as f64 / 40.0));
            }
        }
    }
    m
}

/// Seeded LCG in `[-1, 1)`.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
    }
}

fn perturbed(r: &mut Rng, amp: f64) -> P {
    let mut p = UNIT;
    for q in &mut p {
        for x in q.iter_mut() {
            *x += amp * r.next();
        }
    }
    p
}

/// Equilateral base (side 1) with the top triangle the base transformed by the plane map `m`
/// (row-major 2x2, about the base centroid), `h` higher.
fn mapped_top(m: [f64; 4], h: f64) -> P {
    let s3 = 3f64.sqrt() / 2.0;
    let base = [[0.0, 0.0], [1.0, 0.0], [0.5, s3]];
    let c = [0.5, s3 / 3.0];
    let mut p = [[0.0; 3]; 6];
    for (i, b) in base.iter().enumerate() {
        let (x, y) = (b[0] - c[0], b[1] - c[1]);
        p[i] = [b[0], b[1], 0.0];
        p[3 + i] = [c[0] + m[0] * x + m[1] * y, c[1] + m[2] * x + m[3] * y, h];
    }
    p
}

fn rot(theta_deg: f64) -> [f64; 4] {
    let t = theta_deg.to_radians();
    [t.cos(), -t.sin(), t.sin(), t.cos()]
}

#[test]
fn coverage_function_is_the_linear_wedge_and_hex() {
    for s in [CellShape::Tet, CellShape::Pyramid, CellShape::Polyhedron, CellShape::Tri, CellShape::Quad, CellShape::Polygon] {
        assert!(!jacobian_test_covers(s), "{s:?}");
    }
    assert!(jacobian_test_covers(CellShape::Wedge));
    assert!(jacobian_test_covers(CellShape::Hex)); // task HEX (F24 item 9)
    assert_eq!(ViolationCode::GeomJacobian.as_str(), "geom.jacobian");
}

#[test]
fn flat_unit_wedge_in_the_exporter_node_order_passes() {
    // Exodus WEDGE6 and Gmsh type 6 take the template order unpermuted (sm-exodus tables.rs, sm-meshio gmsh/write.rs).
    assert!(wedge_jacobian_positive(&UNIT));
    assert!(codes(&UNIT).is_empty(), "{:?}", codes(&UNIT));
    // J = (x_xi x x_eta) . x_zeta = 1 * 1 * 1/2 everywhere on the unit wedge.
    assert!((det_j(&UNIT, 0.3, 0.2, 0.1) - 0.5).abs() < 1e-15);
    // Scale, translation and a far-away origin do not matter.
    let mut p = UNIT;
    for q in &mut p {
        *q = [q[0] * 1e-3 + 1e6, q[1] * 1e-3 - 2e6, q[2] * 1e-3 + 3e6];
    }
    assert!(wedge_jacobian_positive(&p));
    // Mirrored points in the unmirrored order are inside out.
    let mut m = UNIT;
    for q in &mut m {
        q[0] = -q[0];
    }
    assert!(!wedge_jacobian_positive(&m));
    assert!(jac_flag(&m));
}

/// Top triangle rotated by `theta` about the vertical axis. Derivation: `n(t) = u(t) x v(t)` is
/// vertical, `A = C = a`, `B = a cos(theta)`, `q(t) = a h ((1-t)^2 + 2 cos(theta) t (1-t) + t^2)`,
/// whose minimum on [0, 1] is `a h (1 + cos theta) / 2` at `t = 1/2`. It is positive for every
/// angle but 180 degrees: the determinant touches zero there on the whole mid-section and never
/// changes sign, which is why the angle of "folding" is exactly 180 degrees and not a range.
#[test]
fn rotated_top_touches_zero_only_at_a_half_turn() {
    let h = 0.7;
    let a = 3f64.sqrt() / 2.0; // 2 x area of the unit equilateral triangle
    for theta in [0.0, 90.0, 179.0, 179.9, 179.999, 180.001, 180.1, 181.0, 270.0, 359.0] {
        let p = mapped_top(rot(theta), h);
        // The determinant is d_i . n(t) / 2, so its minimum is a h (1 + cos theta) / 4.
        let want = a * h * (1.0 + theta.to_radians().cos()) / 4.0;
        let got = column_min(&p, 4000);
        assert!((got - want).abs() < 1e-5 * want.max(1e-3), "theta {theta}: {got} vs {want}");
        assert!(wedge_jacobian_positive(&p), "theta {theta}");
        assert!(!jac_flag(&p), "theta {theta}");
    }
    let p = mapped_top(rot(180.0), h);
    assert!(column_min(&p, 4000).abs() < 1e-12, "{}", column_min(&p, 4000));
    assert!(!wedge_jacobian_positive(&p));
    assert!(jac_flag(&p));
    // Just below the half turn, to within the rounding guard.
    assert!(wedge_jacobian_positive(&mapped_top(rot(180.0 - 1e-4), h)));
    assert!(wedge_jacobian_positive(&mapped_top(rot(180.0 + 1e-4), h)));
}

/// A wedge that folds only away from its nodes. The top triangle is the base point-reflected and
/// scaled anisotropically, `M = diag(l1, l2)` with `l1, l2 < 0`: `A = a`, `B = a (l1 + l2) / 2`,
/// `C = a l1 l2`, so every nodal determinant (`A`, `C` times `h`) is positive, and the minimum of
/// `A + 2 B s + C s^2` over `s >= 0` is `a (1 - (l1 + l2)^2 / (4 l1 l2)) = -a (l1 - l2)^2 / (4 l1 l2)`,
/// negative unless `l1 = l2`. The six nodal determinants pass libMesh's `has_invertible_map`.
#[test]
fn fold_away_from_the_nodes_is_caught() {
    let h = 0.5;
    for (l1, l2) in [(-1.0, -3.0), (-1.0, -1.2), (-0.5, -2.0)] {
        let p = mapped_top([l1, 0.0, 0.0, l2], h);
        for (xi, eta) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)] {
            assert!(det_j(&p, xi, eta, -1.0) > 0.0 && det_j(&p, xi, eta, 1.0) > 0.0, "nodes are positive");
        }
        assert!(column_min(&p, 4000) < 0.0, "({l1}, {l2}): folds inside");
        assert!(grid_min(&p) < 0.0);
        assert!(!wedge_jacobian_positive(&p), "({l1}, {l2})");
        assert!(jac_flag(&p));
    }
    // l1 = l2: the touching case (a rotation by 180 degrees with a scale), not positive.
    assert!(!wedge_jacobian_positive(&mapped_top([-2.0, 0.0, 0.0, -2.0], h)));
    // A positive map (eigenvalues > 0) never folds: tr/2 >= sqrt(det) > 0.
    for (l1, l2) in [(1.0, 3.0), (1.0, 0.1), (2.0, 2.0)] {
        assert!(wedge_jacobian_positive(&mapped_top([l1, 0.0, 0.0, l2], h)), "({l1}, {l2})");
    }
}

#[test]
fn a_node_through_its_column_or_a_collapsed_top_fails() {
    // The top node above p1 lowered below its bottom node: q_1 has C = a h_1 < 0.
    let mut p = UNIT;
    p[4][2] = -0.1;
    assert!(!wedge_jacobian_positive(&p));
    // Height exactly zero at one node: determinant zero there.
    p[4][2] = 0.0;
    assert!(!wedge_jacobian_positive(&p));
    // Collapsed top triangle (three collinear points).
    let mut p = UNIT;
    p[5] = [0.5, 0.0, 1.0];
    assert!(!wedge_jacobian_positive(&p));
    // Non-finite coordinates fail.
    let mut p = UNIT;
    p[2][0] = f64::NAN;
    assert!(!wedge_jacobian_positive(&p));
    p[2][0] = f64::INFINITY;
    assert!(!wedge_jacobian_positive(&p));
}

/// Soundness and exactness over seeded random prisms: a grid witness of a non-positive
/// determinant is always flagged; a cell with a clearly positive column minimum is never flagged;
/// a flagged cell has a column minimum that is not clearly positive.
#[test]
fn agrees_with_dense_sampling_on_random_prisms() {
    let mut r = Rng(0x1234_5678_9abc_def0);
    let (mut flagged, mut passed) = (0, 0);
    for k in 0..6000 {
        let p = perturbed(&mut r, [0.05, 0.3, 0.6, 0.9][k % 4]);
        let ok = wedge_jacobian_positive(&p);
        let cm = column_min(&p, 2000);
        if grid_min(&p) <= 0.0 || cm <= 0.0 {
            assert!(!ok, "unsound at {p:?}");
        }
        if cm > 1e-6 {
            assert!(ok, "rejected a positive cell {p:?} (min {cm})");
        }
        if ok {
            passed += 1;
        } else {
            flagged += 1;
            assert!(cm < 1e-6, "flagged but clearly positive {p:?} (min {cm})");
        }
    }
    assert!(flagged > 500 && passed > 500, "{flagged} {passed}");
}

/// A.b item 7 of `twist-criterion.md`, both directions, as concrete cells.
#[test]
fn fan_checks_and_jacobian_do_not_imply_each_other() {
    let (fan_ok_jac_bad, jac_ok_fan_bad) = FOUND;
    assert!(!fan_flag(&fan_ok_jac_bad) && jac_flag(&fan_ok_jac_bad));
    assert!(column_min(&fan_ok_jac_bad, 4000) < 0.0, "the Jacobian really is negative");
    assert!(fan_flag(&jac_ok_fan_bad) && !jac_flag(&jac_ok_fan_bad));
    assert!(column_min(&jac_ok_fan_bad, 4000) > 0.0 && grid_min(&jac_ok_fan_bad) > 0.0);
}

/// Found by a seeded search (LCG seed 42, the unit wedge perturbed by up to 0.2, 0.4 and 0.6 per
/// coordinate; the first of each kind whose column minimum is beyond 0.02 in absolute value):
/// the fan checks pass and the Jacobian is negative somewhere, and the reverse.
const FOUND: (P, P) = (
    [
        [-0.5887897980737727, 0.03859832290569924, -0.4692303723620618],
        [0.5421358618704076, 0.09961587596678823, 0.44158828428859365],
        [0.0430854139915811, 1.4946236029670115, 0.259017546792151],
        [0.3925084196917929, 0.10018285612214335, 1.582466742597787],
        [1.183293941139459, -0.13092303311821363, 0.47179325970726993],
        [0.2792026479163839, 0.9480476831243129, 1.3264192636907561],
    ],
    [
        [0.4701006250932184, -0.13880590579459445, 0.2912486780776048],
        [1.415484295440982, 0.2527752471816471, -0.08322750184788279],
        [-0.407949138570362, 1.201557534679682, 0.43706647561695916],
        [0.09210915612927861, 0.5304937430115868, 1.1954890196362074],
        [0.6110714812037503, -0.2145533805487745, 0.7872740046645892],
        [0.49084561140385624, 1.1803958642939627, 1.486158311643594],
    ],
);

/// Review fix 2: cells where one vertical edge (the height at node 0) is far smaller than the
/// other extents, so its squared length underflows while the coefficient `(u0 x v0) . d0` does not.
/// The first is the reviewer's cell; the others come from a seeded search (Python `random`, seed
/// 11; p0 = 0, `d0 = 2^-k w` with `w` within 3e-16 of the plane of the base) keeping the first cell
/// of each scale that the guard built from squared lengths passed. Each has `(u0 x v0) . d0 < 0` in
/// exact rational arithmetic (about -1e-198 at 2^-600), so J < 0 at node 0.
const SPLIT_SCALE: [P; 6] = [
    // vertical edge 0 of size about 2^-600, A = -4.68e-198 (reviewer)
    [
        [f64::from_bits(0x0000000000000000), f64::from_bits(0x0000000000000000), f64::from_bits(0x0000000000000000)],
        [f64::from_bits(0x3feda62c93515676), f64::from_bits(0xbfc6bd49610dca68), f64::from_bits(0xbfd30d19c99ff3ae)],
        [f64::from_bits(0xbfc11424e37fb6d8), f64::from_bits(0x3ff0f13f92dde30c), f64::from_bits(0x3fcd4fcc70b0b272)],
        [f64::from_bits(0x9a70000000000000), f64::from_bits(0x9a70000000000000), f64::from_bits(0x1a3b4acd89091ef8)],
        [f64::from_bits(0x3feda62c93515676), f64::from_bits(0xbfc6bd49610dca68), f64::from_bits(0x3fe679731b300629)],
        [f64::from_bits(0xbfc11424e37fb6d8), f64::from_bits(0x3ff0f13f92dde30c), f64::from_bits(0x3ff3a9f98e16164e)],
    ],
    // vertical edge 0 of size about 2^-540, A = -2.644e-180
    [
        [f64::from_bits(0x0000000000000000), f64::from_bits(0x0000000000000000), f64::from_bits(0x0000000000000000)],
        [f64::from_bits(0x3feb5be2c7391541), f64::from_bits(0x3fc4f14c25dbf46c), f64::from_bits(0xbfba45bf100ef612)],
        [f64::from_bits(0xbfbf48d6122f7f58), f64::from_bits(0x3fe7cf2b2760d697), f64::from_bits(0xbfcf7a9fd132378f)],
        [f64::from_bits(0x9e30000000000000), f64::from_bits(0x9e30000000000000), f64::from_bits(0x1e19419280863097)],
        [f64::from_bits(0x3feb5be2c7391541), f64::from_bits(0x3fc4f14c25dbf46c), f64::from_bits(0x3fecb7481dfe213e)],
        [f64::from_bits(0xbfbf48d6122f7f58), f64::from_bits(0x3fe7cf2b2760d697), f64::from_bits(0x3fe821580bb3721c)],
    ],
    // vertical edge 0 of size about 2^-600, A = -1.512e-198
    [
        [f64::from_bits(0x0000000000000000), f64::from_bits(0x0000000000000000), f64::from_bits(0x0000000000000000)],
        [f64::from_bits(0x3fe75e67e9d3bef6), f64::from_bits(0xbfc763c6002dda06), f64::from_bits(0xbfb318973fcb0354)],
        [f64::from_bits(0xbfced6cfe71e2b38), f64::from_bits(0x3feb378fe0a9628e), f64::from_bits(0x3fcf27456678de12)],
        [f64::from_bits(0x9a70000000000000), f64::from_bits(0x9a70000000000000), f64::from_bits(0x9a4f3a899eb9e446)],
        [f64::from_bits(0x3fe75e67e9d3bef6), f64::from_bits(0xbfc763c6002dda06), f64::from_bits(0x3fed9ced18069f96)],
        [f64::from_bits(0xbfced6cfe71e2b38), f64::from_bits(0x3feb378fe0a9628e), f64::from_bits(0x3ff3e4e8accf1bc2)],
    ],
    // vertical edge 0 of size about 2^-700, A = -2.359e-229
    [
        [f64::from_bits(0x0000000000000000), f64::from_bits(0x0000000000000000), f64::from_bits(0x0000000000000000)],
        [f64::from_bits(0x3fef436a43cca46b), f64::from_bits(0x3fc33ed43c03d6f6), f64::from_bits(0xbfb1b55f8cbfbb5e)],
        [f64::from_bits(0x3fd07bd58de1259f), f64::from_bits(0x3fefff8297583297), f64::from_bits(0xbfc89584e295d8ec)],
        [f64::from_bits(0x9430000000000000), f64::from_bits(0x9430000000000000), f64::from_bits(0x140caaaf8c97dab7)],
        [f64::from_bits(0x3fef436a43cca46b), f64::from_bits(0x3fc33ed43c03d6f6), f64::from_bits(0x3fedc9540e680894)],
        [f64::from_bits(0x3fd07bd58de1259f), f64::from_bits(0x3fefff8297583297), f64::from_bits(0x3fe9da9ec75a89c5)],
    ],
    // vertical edge 0 of size about 2^-800, A = -4.305e-258
    [
        [f64::from_bits(0x0000000000000000), f64::from_bits(0x0000000000000000), f64::from_bits(0x0000000000000000)],
        [f64::from_bits(0x3ff427004ecd2089), f64::from_bits(0x3fc93d0962d42c26), f64::from_bits(0x3fc9b2a846f748ea)],
        [f64::from_bits(0x3fd271b35a6e051d), f64::from_bits(0x3ff0feb9dd18c638), f64::from_bits(0x3fd0b69f9ac428e9)],
        [f64::from_bits(0x8df0000000000000), f64::from_bits(0x8df0000000000000), f64::from_bits(0x8dd59fa78ef5f399)],
        [f64::from_bits(0x3ff427004ecd2089), f64::from_bits(0x3fc93d0962d42c26), f64::from_bits(0x3ff3365508dee91d)],
        [f64::from_bits(0x3fd271b35a6e051d), f64::from_bits(0x3ff0feb9dd18c638), f64::from_bits(0x3ff42da7e6b10a3a)],
    ],
    // vertical edge 0 of size about 2^-900, A = -3.009e-288
    [
        [f64::from_bits(0x0000000000000000), f64::from_bits(0x0000000000000000), f64::from_bits(0x0000000000000000)],
        [f64::from_bits(0x3fe860bd1873e368), f64::from_bits(0xbfd1dd49b2ac6778), f64::from_bits(0xbfcfef8052c7ffd1)],
        [f64::from_bits(0x3f9a1ce968a9b3e0), f64::from_bits(0x3fea298efe2499ef), f64::from_bits(0xbfc22d26ab918533)],
        [f64::from_bits(0x87b0000000000000), f64::from_bits(0x87b0000000000000), f64::from_bits(0x07a18c198f47e451)],
        [f64::from_bits(0x3fe860bd1873e368), f64::from_bits(0xbfd1dd49b2ac6778), f64::from_bits(0x3fe8041feb4e000c)],
        [f64::from_bits(0x3f9a1ce968a9b3e0), f64::from_bits(0x3fea298efe2499ef), f64::from_bits(0x3feb74b6551b9eb3)],
    ],
];

#[test]
fn one_tiny_height_with_negative_determinant_fails() {
    for p in &SPLIT_SCALE {
        assert!(!wedge_jacobian_positive(p), "passes: {p:?}");
        assert!(jac_flag(p));
        // The verdict is a function of the geometry only: an exact common scale cannot change it.
        for e in [-100, 100, 700] {
            let q = p.map(|c| c.map(|x| x * 2f64.powi(e)));
            assert!(!wedge_jacobian_positive(&q), "passes at 2^{e}: {p:?}");
        }
    }
}

/// Review fix: at a scale of about 1e-104 the products of three lengths are subnormal and a purely
/// relative guard rounds to zero. This cell has a true determinant that is negative at node 0
/// (exact rational arithmetic: `(u0 x v0) . d0 < 0`, about -1e-324) and must not pass.
#[test]
fn tiny_scale_cells_with_negative_determinant_fail() {
    // One tiny height against normal extents (review fix 2), then all vectors tiny.
    one_tiny_height_with_negative_determinant_fails();
    let p: P = [
        [f64::from_bits(0x0000000000000000), f64::from_bits(0x0000000000000000), f64::from_bits(0x0000000000000000)],
        [f64::from_bits(0x2a5e224c2bff1809), f64::from_bits(0x2a0b381f0c5ea2c0), f64::from_bits(0xaa4577d6b2a52483)],
        [f64::from_bits(0xaa396df275fc98a8), f64::from_bits(0x2a5b26eb4787f884), f64::from_bits(0xaa4f64231b252e3e)],
        [f64::from_bits(0xaa47c6cf8e7ff1df), f64::from_bits(0xaa4c00ac3feaed9a), f64::from_bits(0x2a4a6dfce6e52960)],
        [f64::from_bits(0x2a63698d52cbe759), f64::from_bits(0x2a51c3704f4afec1), f64::from_bits(0x2a4e01dbe199ab3d)],
        [f64::from_bits(0x2a22aa8ee0cc83fc), f64::from_bits(0x2a66084d4f380118), f64::from_bits(0x2a44158f7919a182)],
    ];
    assert!(!wedge_jacobian_positive(&p));
    assert!(jac_flag(&p));
    // Scaling by a power of two is exact, so the answer must not depend on it (both signs of the
    // sample), at tiny and at huge scales; and nothing the dense sampling finds non-positive passes.
    let mut r = Rng(0x0dd5_eed5_0ffe_e11f);
    for k in 0..400 {
        let base = perturbed(&mut r, [0.05, 0.3, 0.6, 0.9][k % 4]);
        let want = wedge_jacobian_positive(&base);
        let unsound = grid_min(&base) <= 0.0 || column_min(&base, 400) <= 0.0;
        for e in [-345, -500, 400, 900] {
            let s = 2f64.powi(e);
            let q = base.map(|c| c.map(|x| x * s));
            let got = wedge_jacobian_positive(&q);
            assert_eq!(got, want, "scale 2^{e} changes the verdict of {base:?}");
            assert!(!(unsound && got), "unsound at 2^{e}: {base:?}");
        }
    }
}
