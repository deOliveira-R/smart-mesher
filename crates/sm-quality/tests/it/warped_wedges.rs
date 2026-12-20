//! W6-13 AUDIT (4): what `sm-quality` says on a sound wedge block with warped side quads (ruling F24, consumer `sm-quality` of
//! `twist-criterion.md` A.d): convexity at `RT_PLANARITY_TOL`, the OpenFOAM pyramid-rule volumes against the validator's
//! volume, the face flatness against the ratified Transport limits, and the cell validity (Jacobian signs).
//!
//! The block: four wedges around a slanted core, four warped interior faces (twist 0.99 and 9.6 degrees for `delta` 0.02 and
//! 0.2); analytic volumes; the deviation of the four corners of a warped face from its mean plane is
//! `delta / (2 |d1 x d2|)` (`d1`, `d2` the diagonals): the corners lie at plus and minus half the distance between the two diagonals.
#![allow(missing_docs, clippy::needless_range_loop)]

use sm_mesh_api::reference::ReferenceMesh;
use sm_mesh_api::{CellIx, CellShape, FaceIx, MeshRead, SerialAlloc, cell_volume};
use sm_quality::{
    CellStatus, FvMetric, Grade, Options, Profile, RT_PLANARITY_TOL, cell_convexity, convexity_report, fv_compute, fv_geometry, rules,
    validity,
};
use sm_testkit::meshes::{CellSpec, build_mesh};

type V3 = [f64; 3];

// ---- the constructed block (W6-13 AUDIT): copied into each crate's tests, a testkit candidate ----

/// Corner ring of the square column `[-1,1]^2 x [0,1]`, counter-clockwise from above.
pub const RING: [[f64; 2]; 4] = [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]];

/// Points of the slanted-core block: 0 = bottom core node (0,0,0), 1 = top core node `(delta,0,1)`,
/// 2..6 the bottom corners, 6..10 the top corners (same x, y as the bottom ones).
pub fn slanted_points(delta: f64) -> Vec<[f64; 3]> {
    let mut p = vec![[0.0, 0.0, 0.0], [delta, 0.0, 1.0]];
    p.extend(RING.iter().map(|c| [c[0], c[1], 0.0]));
    p.extend(RING.iter().map(|c| [c[0], c[1], 1.0]));
    p
}

/// Four wedges around the slanted core; cell `k` spans the corners `k` and `k+1` (k = 0: +y,
/// 1: -x, 2: -y, 3: +x). The outer boundary is the planar box `[-1,1]^2 x [0,1]`. The four
/// interior faces `(core0, bottom_k, top_k, core1)` are warped for `delta != 0`.
pub fn slanted_cells() -> Vec<CellSpec> {
    (0..4).map(|k| CellSpec::Template(CellShape::Wedge, vec![0, 2 + k, 2 + (k + 1) % 4, 1, 6 + k, 6 + (k + 1) % 4])).collect()
}

/// Analytic cell volumes: the cross-section is linear in z, so `V = (A_bottom + A_top)/2`:
/// `+y` and `-y` keep 1, `-x` gains `delta/2`, `+x` loses it. The total is the box volume 4.
pub fn slanted_volumes(delta: f64) -> [f64; 4] {
    [1.0, 1.0 + delta / 2.0, 1.0, 1.0 - delta / 2.0]
}

pub fn slanted_block(delta: f64) -> ReferenceMesh {
    build_mesh(&slanted_points(delta), &slanted_cells(), &mut SerialAlloc::new()).expect("slanted block")
}

const DELTAS: [f64; 2] = [0.02, 0.2];

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn norm(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// Analytic deviation of the corners of the warped face at the ring corner with x-sign `sx` (+1 or -1) from its mean plane:
/// `|det| = delta` and `|d1 x d2|^2 = 4 + (delta - 2 sx)^2 + delta^2` for the diagonals `d1`, `d2`; absolute.
fn dev_analytic(delta: f64, sx: f64) -> f64 {
    delta / (2.0 * (4.0 + (delta - 2.0 * sx).powi(2) + delta * delta).sqrt())
}

fn warped(m: &dyn MeshRead) -> Vec<FaceIx> {
    (0..m.face_count()).map(FaceIx::new).filter(|&f| m.face_right(f).is_some()).collect()
}

/// A quad's flatness written from the definition (OpenFOAM `faceFlatness`): `|Sf| / sum |fan triangle area vectors|` about the
/// centre `fc` (area-weighted centre of the fan about the vertex mean); independent of the crate.
fn flatness_of(l: &[V3]) -> f64 {
    let n = l.len();
    let est = l.iter().fold([0.0; 3], |a, p| [a[0] + p[0] / n as f64, a[1] + p[1] / n as f64, a[2] + p[2] / n as f64]);
    let mut a_est = [0.0; 3];
    for i in 0..n {
        let t = cross(sub(l[i], est), sub(l[(i + 1) % n], est));
        for k in 0..3 {
            a_est[k] += 0.5 * t[k];
        }
    }
    let nh = a_est.map(|x| x / norm(a_est));
    let (mut sw, mut swc) = (0.0, [0.0; 3]);
    for i in 0..n {
        let (a, b) = (l[i], l[(i + 1) % n]);
        let t = cross(sub(a, est), sub(b, est));
        let w = 0.5 * (t[0] * nh[0] + t[1] * nh[1] + t[2] * nh[2]); // area projected on the face normal, as OpenFOAM weights it
        sw += w;
        for k in 0..3 {
            swc[k] += w * (a[k] + b[k] + est[k]) / 3.0;
        }
    }
    let fc = [swc[0] / sw, swc[1] / sw, swc[2] / sw];
    let (mut sf, mut sum) = ([0.0; 3], 0.0);
    for i in 0..n {
        let t = cross(sub(l[i], fc), sub(l[(i + 1) % n], fc));
        for k in 0..3 {
            sf[k] += 0.5 * t[k];
        }
        sum += 0.5 * norm(t);
    }
    norm(sf) / sum
}

fn loop_of(m: &dyn MeshRead, f: FaceIx) -> Vec<V3> {
    let co = m.coords();
    m.face_vertices(f).iter().map(|v| [co.x[v.get()], co.y[v.get()], co.z[v.get()]]).collect()
}

fn mesh(delta: f64) -> ReferenceMesh {
    slanted_block(delta)
}

/// Convexity in the `sm-rt` sense: the warped faces make every cell non-convex at `RT_PLANARITY_TOL` (so none takes the fast
/// path), the excess is at least the analytic deviation, and a tolerance above the relative deviation makes them convex.
#[test]
fn warped_faces_make_the_cells_non_convex_at_the_tracker_tolerance() {
    for delta in DELTAS {
        let m = mesh(delta);
        for c in 0..4 {
            let x = cell_convexity(&m, CellIx::new(c), RT_PLANARITY_TOL);
            assert!(!x.planar && !x.convex && !x.eligible, "{delta} cell {c}: {x:?}");
            // cell k spans ring corners k and k+1: x-signs of the two warped faces, the larger deviation is the excess
            let sx = |k: usize| RING[k % 4][0];
            let want = dev_analytic(delta, sx(c)).max(dev_analytic(delta, sx(c + 1)));
            assert!((x.excess - want).abs() < 1e-12 * want, "{delta} cell {c}: excess {} vs analytic deviation {want}", x.excess);
            let loose = cell_convexity(&m, CellIx::new(c), 1.0);
            assert!(loose.planar && loose.convex && loose.eligible, "{delta} cell {c}: {loose:?}");
        }
        let r = convexity_report(&m, RT_PLANARITY_TOL);
        assert_eq!((r.cells, r.convex, r.eligible), (4, 0, 0), "{delta}");
        assert!(r.max_convexity > 0.0);
        eprintln!("delta {delta}: convexity report {r:?}; analytic corner deviation {:.3e}", dev_analytic(delta, 1.0));
        // The planar block: all four convex.
        let p = convexity_report(&mesh(0.0), RT_PLANARITY_TOL);
        assert_eq!((p.cells, p.convex, p.eligible), (4, 4, 4));
    }
}

/// The pyramid-rule volume of `fv_geometry` (OpenFOAM) equals the validator's fan volume and the analytic volume on warped
/// faces (the volume enclosed by the vertex-mean fan, the `fc` fan and the bilinear patch is the same: `twist-criterion.md` A.b item 3).
#[test]
fn the_pyramid_rule_volume_equals_the_fan_volume_and_the_analytic_volume() {
    for delta in DELTAS {
        let m = mesh(delta);
        let g = fv_geometry(&m).unwrap();
        for (c, want) in slanted_volumes(delta).iter().enumerate() {
            let fan = cell_volume(&m, CellIx::new(c));
            assert!((fan - want).abs() < 1e-14, "{delta} cell {c}: fan {fan} vs {want}");
            assert!((g.cell_volume[c] - want).abs() < 1e-14, "{delta} cell {c}: pyramid rule {} vs analytic {want}", g.cell_volume[c]);
            assert!((g.cell_volume[c] - fan).abs() < 1e-14);
        }
    }
}

/// The flatness of each warped face equals the definition, and the Transport profile (ratified limits warn 0.9999, fail 0.999)
/// grades it as those limits say: the twist of 0.99 degrees is Ok or Warn by its flatness, the twist of 9.6 degrees fails.
#[test]
fn face_flatness_and_the_transport_grade_follow_the_ratified_limits() {
    let rule =
        rules(Profile::Transport).iter().find(|r| matches!(r.measure, sm_quality::Measure::Fv(FvMetric::FaceFlatness))).copied().unwrap();
    assert_eq!((rule.warn, rule.fail), (Some(0.9999), 0.999), "the ratified limits");
    for delta in DELTAS {
        let m = mesh(delta);
        let g = fv_geometry(&m).unwrap();
        let cols = fv_compute(&m, &g, &[FvMetric::FaceFlatness]).unwrap();
        let flat = &cols[0].values;
        let mut worst = 1.0f64;
        for f in warped(&m) {
            let want = flatness_of(&loop_of(&m, f));
            let got = flat[f.get()];
            assert!((got - want).abs() < 1e-14, "{delta} face {}: crate {got} vs definition {want}", f.get());
            worst = worst.min(got);
            let expect = if want < 0.999 {
                Grade::Fail
            } else if want < 0.9999 {
                Grade::Warn
            } else {
                Grade::Ok
            };
            assert_eq!(rule.grade(got, false), expect, "{delta} face {}: flatness {got}", f.get());
        }
        // The planar faces are flat to rounding.
        for f in 0..m.face_count() {
            if !warped(&m).contains(&FaceIx::new(f)) {
                assert!((flat[f] - 1.0).abs() < 1e-14 || m.face_vertices(FaceIx::new(f)).len() == 3 && (flat[f] - 1.0).abs() < 1e-14);
            }
        }
        eprintln!("delta {delta}: smallest flatness {worst:.6}, grade {:?}", rule.grade(worst, false));
    }
}

/// The cell validity of `sm-quality` (Jacobian at every corner, volume sign) calls the warped block valid: its Jacobian test is
/// the V2 of ruling F24, already present here.
#[test]
fn the_quality_validity_calls_the_warped_block_valid() {
    for delta in DELTAS {
        let m = mesh(delta);
        let v = validity(&m, &Options::default()).unwrap();
        assert_eq!((v.n_valid, v.n_degenerate, v.n_inverted), (4, 0, 0), "{delta}");
        assert!(v.status.iter().all(|s| *s == CellStatus::Valid));
    }
}
