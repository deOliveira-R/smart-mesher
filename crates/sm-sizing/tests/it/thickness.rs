//! The opt-in `thickness` size field against closed forms (annulus, rectangle, brick).
use std::f64::consts::TAU;

use serde_json::json;
use sm_core::{EntityId, Point3, Vector3};
use sm_geom_api::{Circle, CurveDef, Frame, Interval, Line, Plane, SurfaceDef};
use sm_scheme_api::{Params, SchemeError, SizeField, SizingSpec};
use sm_sizing::{face_width, size_field_geo};
use sm_topo_api::fixtures::{FixtureError, brick, cylinder, with_op};
use sm_topo_api::{CellComplex, CoedgeSpec, CurveCarrier, OpId, Sense, SurfaceCarrier, TopologyEdit};

const R_IN: f64 = 0.4;
const R_OUT: f64 = 0.418;

fn func(name: &str, params: serde_json::Value) -> SizingSpec {
    SizingSpec::Function { name: name.into(), params: Params(params) }
}

fn geo(topo: &CellComplex, targets: &[EntityId], spec: &SizingSpec) -> Box<dyn SizeField> {
    size_field_geo(topo, targets, spec).expect("field").expect("some")
}

/// A planar annulus sheet in z = 0 between `r_in` and `r_out` (one face, two circle edges).
fn annulus(r_in: f64, r_out: f64) -> (CellComplex, EntityId) {
    annulus_ecc(r_in, r_out, 0.0)
}

/// Like [`annulus`] with the inner circle's centre moved to `(dx, 0, 0)`.
fn annulus_ecc(r_in: f64, r_out: f64, dx: f64) -> (CellComplex, EntityId) {
    let mut topo = CellComplex::new();
    let f = with_op(&mut topo, OpId(1), |t| -> Result<EntityId, FixtureError> {
        let frame = Frame::from_zx(Point3::new(0.0, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0), Vector3::new(1.0, 0.0, 0.0))?;
        let mut ring = |r: f64, cx: f64| -> Result<EntityId, FixtureError> {
            let fr = Frame::from_zx(Point3::new(cx, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0), Vector3::new(1.0, 0.0, 0.0))?;
            let v = t.make_vertex(Point3::new(cx + r, 0.0, 0.0))?;
            let curve = t.shapes_mut()?.add_curve(CurveDef::Circle(Circle::new(fr, r)?))?;
            Ok(t.make_edge(v, v, Some(CurveCarrier { curve, range: Interval::new(0.0, TAU), sense: Sense::Forward }))?)
        };
        let (eo, ei) = (ring(r_out, 0.0)?, ring(r_in, dx)?);
        let s = t.shapes_mut()?.add_surface(SurfaceDef::Plane(Plane { frame }))?;
        Ok(t.make_face(
            &[&[CoedgeSpec { edge: eo, sense: Sense::Forward }], &[CoedgeSpec { edge: ei, sense: Sense::Reversed }]],
            Some(SurfaceCarrier { surface: s, sense: Sense::Forward }),
        )?)
    })
    .expect("annulus");
    (topo, f)
}

fn at_r(r: f64, a: f64, z: f64) -> Point3 {
    Point3::new(r * a.cos(), r * a.sin(), z)
}

#[test]
fn annulus_width_is_the_radial_gap_to_1e_12() {
    let (topo, f) = annulus(R_IN, R_OUT);
    let w = face_width(&topo, f).expect("width");
    assert!((w - (R_OUT - R_IN)).abs() < 1e-12, "{w}");
    for (a, b) in [(1.0, 1.5), (0.02, 3.0)] {
        let (t, f) = annulus(a, b);
        assert!((face_width(&t, f).expect("width") - (b - a)).abs() < 1e-12);
    }
}

#[test]
fn rectangle_width_is_the_short_side() {
    let (w, l, h) = (0.2, 3.0, 5.0);
    let mut topo = CellComplex::new();
    let b = with_op(&mut topo, OpId(1), |t| brick(t, Point3::new(1.0, -2.0, 0.5), [w, l, h])).expect("brick");
    // Faces -x, +x (l x h), -y, +y (w x h), -z, +z (w x l).
    let want = [l.min(h), l.min(h), w.min(h), w.min(h), w.min(l), w.min(l)];
    for (f, want) in b.faces.iter().zip(want) {
        let got = face_width(&topo, *f).expect("width");
        assert!((got - want).abs() < 1e-12, "{got} vs {want}");
    }
}

#[test]
fn field_on_the_annulus_is_the_cap_and_grades_away() {
    let (topo, f) = annulus(R_IN, R_OUT);
    let w = R_OUT - R_IN;
    let (tol, h_max, g) = (0.01, 0.5, 0.5);
    for k in [0.5, 1.0, 2.0, 4.0] {
        let cap = w / k;
        let spec = func("thickness", json!({ "tol": tol, "h_max": h_max, "k": k, "grade": g }));
        let fld = geo(&topo, &[f], &spec);
        let curv = geo(&topo, &[f], &func("curvature", json!({ "tol": tol, "h_max": h_max, "grade": g })));
        for i in 0..40 {
            let a = 0.37 * f64::from(i);
            for r in [R_IN + 1e-3, 0.409, R_OUT - 1e-3] {
                let p = at_r(r, a, 0.0);
                let h = fld.size(p);
                assert!(h <= cap + 1e-12 && h >= cap - 1e-12, "k={k} r={r}: {h} vs cap {cap}");
                assert!(h <= curv.size(p) + 1e-15);
            }
            // On the rims themselves: the distance is measured to the arcs (exact for a circle), not
            // to the inscribed 256-segment polygon (whose sagitta r (1 - cos(pi / 256)) is 3.2e-5).
            for r in [R_IN, R_OUT] {
                let h = fld.size(at_r(r, a, 0.0));
                assert!((h - cap).abs() < 1e-12, "k={k} r={r}: {h} vs cap {cap}");
            }
            // Above the face: cap + g d.
            for d in [0.01, 0.1] {
                let h = fld.size(at_r(0.409, a, d));
                assert!((h - (cap + g * d).min(h_max)).abs() < 1e-12, "k={k} d={d}: {h}");
            }
            // In the hole (the fuel disc side): graded from the inner rim, not capped.
            let h = fld.size(at_r(0.2, a, 0.0));
            assert!((h - (cap + g * (R_IN - 0.2)).min(h_max)).abs() < 1e-4, "k={k}: {h}");
            // Far away: the curvature field (h_max).
            assert_eq!(fld.size(at_r(5.0, a, 0.0)), h_max);
        }
    }
}

#[test]
fn thin_brick_faces_are_capped_and_wide_ones_are_not() {
    let mut topo = CellComplex::new();
    let b = with_op(&mut topo, OpId(1), |t| brick(t, Point3::new(0.0, 0.0, 0.0), [0.2, 3.0, 5.0])).expect("brick");
    let (h_max, k) = (1.0, 2.0);
    let spec = func("thickness", json!({ "tol": 0.01, "h_max": h_max, "k": k }));
    let fld = geo(&topo, &[], &spec);
    // On the -z face (0.2 x 3): width 0.2, cap 0.1.
    for p in [Point3::new(0.1, 1.5, 0.0), Point3::new(0.05, 0.3, 0.0), Point3::new(0.19, 2.9, 0.0)] {
        assert!(fld.size(p) <= 0.2 / k + 1e-12, "{}", fld.size(p));
    }
    // The +x face (3 x 5): cap 1.5 >= h_max, so it adds nothing; targeting it alone gives the
    // curvature field.
    let curv = geo(&topo, &[], &func("curvature", json!({ "tol": 0.01, "h_max": h_max })));
    let only = geo(&topo, &[b.faces[1]], &spec);
    for p in [Point3::new(0.2, 1.5, 2.5), Point3::new(0.2, 0.1, 0.1), Point3::new(0.3, 1.5, 2.5)] {
        assert_eq!(only.size(p), curv.size(p));
    }
}

#[test]
fn wide_faces_give_the_curvature_field_everywhere() {
    let mut topo = CellComplex::new();
    with_op(&mut topo, OpId(1), |t| brick(t, Point3::new(0.0, 0.0, 0.0), [3.0, 3.0, 3.0])).expect("brick");
    let (h_max, k) = (1.0, 1.0);
    let t = geo(&topo, &[], &func("thickness", json!({ "tol": 0.01, "h_max": h_max, "k": k })));
    let c = geo(&topo, &[], &func("curvature", json!({ "tol": 0.01, "h_max": h_max })));
    for p in [Point3::new(0.0, 0.0, 0.0), Point3::new(1.5, 1.5, 3.0), Point3::new(2.0, 0.5, 1.0), Point3::new(-1.0, 4.0, 2.0)] {
        assert_eq!(t.size(p), c.size(p));
    }
}

#[test]
fn grade_wrapper_accepts_thickness_and_off_is_refused() {
    let (topo, f) = annulus(R_IN, R_OUT);
    let inner = json!({ "tol": 0.01, "h_max": 0.5, "k": 1.0 });
    let wrapped = geo(&topo, &[f], &func("grade", json!({ "grade": 0.25, "of": { "name": "thickness", "params": inner } })));
    let direct = geo(&topo, &[f], &func("thickness", json!({ "tol": 0.01, "h_max": 0.5, "k": 1.0, "grade": 0.25 })));
    for p in [at_r(0.409, 0.3, 0.0), at_r(0.409, 1.0, 0.05), at_r(0.1, 2.0, 0.0)] {
        assert_eq!(wrapped.size(p), direct.size(p));
    }
    let off = size_field_geo(&topo, &[f], &func("thickness", json!({ "tol": 0.01, "h_max": 0.5, "grade": "off" })));
    assert!(matches!(off, Err(SchemeError::BadParams { .. })));
    let bad_k = size_field_geo(&topo, &[f], &func("thickness", json!({ "tol": 0.01, "h_max": 0.5, "k": -1.0 })));
    assert!(matches!(bad_k, Err(SchemeError::BadParams { .. })));
}

#[test]
fn thickness_is_deterministic() {
    let (topo, f) = annulus(R_IN, R_OUT);
    let spec = func("thickness", json!({ "tol": 0.01, "h_max": 0.5, "k": 2.0 }));
    let pts: Vec<Point3> = (0..200).map(|i| at_r(0.3 + 0.001 * f64::from(i), 0.1 * f64::from(i), 0.002 * f64::from(i % 7))).collect();
    let hash = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("pool");
        pool.install(|| {
            let fld = geo(&topo, &[f], &spec);
            pts.iter().fold(0_u64, |h, p| h.rotate_left(7) ^ fld.size(*p).to_bits())
        })
    };
    assert_eq!(hash(1), hash(4));
    assert_eq!(hash(1), hash(1));
}

/// A thin non-planar face (the lateral face of a flat cylinder, width = its height): the cap is
/// imposed on the sampled edge points and grades away from them (the documented non-planar rule).
#[test]
fn thin_cylinder_wall_is_capped_on_its_circles() {
    let (r, h, k, g) = (1.0, 0.05, 1.0, 0.5);
    let mut topo = CellComplex::new();
    let ids = with_op(&mut topo, OpId(1), |t| cylinder(t, r, h)).expect("cylinder");
    let lateral = ids.faces[2];
    let w = face_width(&topo, lateral).expect("width");
    assert!((w - h).abs() < 1e-12, "{w}");
    // The two disc faces have one edge each: no width.
    assert!(face_width(&topo, ids.faces[0]).is_none() && face_width(&topo, ids.faces[1]).is_none());
    let (tol, h_max) = (0.01, 0.5);
    let spec = func("thickness", json!({ "tol": tol, "h_max": h_max, "k": k, "grade": g }));
    let fld = geo(&topo, &[lateral], &spec);
    let curv = geo(&topo, &[lateral], &func("curvature", json!({ "tol": tol, "h_max": h_max, "grade": g })));
    let cap = h / k;
    // ceil(2 pi r / cap) = 126 samples per circle, uniform in the angle.
    let n = (TAU * r / cap).ceil() as usize;
    let step = TAU / n as f64;
    for i in 0..n {
        for z in [0.0, h] {
            let a = step * i as f64;
            let at = fld.size(at_r(r, a, z));
            assert!(at <= cap + 1e-12, "i={i} z={z}: {at}");
            // Half-way between two samples: at most cap + g * (half the chord).
            let mid = fld.size(at_r(r, a + 0.5 * step, z));
            assert!(mid <= cap + g * r * 0.5 * step + 1e-9, "i={i} z={z}: {mid}");
            assert!(mid <= curv.size(at_r(r, a + 0.5 * step, z)) + 1e-15);
        }
    }
    // Half way up the wall: graded from the circles, h / 2 away.
    let mid = fld.size(at_r(r, 0.3, 0.5 * h));
    assert!((mid - (cap + g * 0.5 * h)).abs() < 1e-3, "{mid}");
}

/// A planar polygon sheet in z = 0 with straight edges through `pts` (counter-clockwise).
fn polygon(pts: &[(f64, f64)]) -> (CellComplex, EntityId) {
    let mut topo = CellComplex::new();
    let f = with_op(&mut topo, OpId(1), |t| -> Result<EntityId, FixtureError> {
        let at = |i: usize| Point3::new(pts[i % pts.len()].0, pts[i % pts.len()].1, 0.0);
        let vs: Vec<EntityId> = (0..pts.len()).map(|i| t.make_vertex(at(i))).collect::<Result<_, _>>()?;
        let mut cs = Vec::new();
        for i in 0..pts.len() {
            let d = at(i + 1) - at(i);
            let curve = t.shapes_mut()?.add_curve(CurveDef::Line(Line::new(at(i), d)?))?;
            let range = Interval::new(0.0, d.norm());
            let e = t.make_edge(vs[i], vs[(i + 1) % pts.len()], Some(CurveCarrier { curve, range, sense: Sense::Forward }))?;
            cs.push(CoedgeSpec { edge: e, sense: Sense::Forward });
        }
        let s = t.shapes_mut()?.add_surface(SurfaceDef::Plane(Plane { frame: Frame::from_z(at(0), Vector3::new(0.0, 0.0, 1.0))? }))?;
        Ok(t.make_face(&[&cs], Some(SurfaceCarrier { surface: s, sense: Sense::Forward }))?)
    })
    .expect("polygon");
    (topo, f)
}

#[test]
fn chamfered_square_keeps_its_width_and_the_curvature_field() {
    for eps in [1e-1, 1e-2, 1e-3] {
        // 3 x 3 with a 45-degree chamfer of leg eps at the (0, 0) corner.
        let pts = [(eps, 0.0), (3.0, 0.0), (3.0, 3.0), (0.0, 3.0), (0.0, eps)];
        let (topo, f) = polygon(&pts);
        let w = face_width(&topo, f).expect("width");
        // Opposite sides are 3 apart (3 - eps at worst from the shortened ones): never O(eps).
        assert!(w > 3.0 - eps - 1e-9 && w <= 3.0 + 1e-9, "eps={eps}: {w}");
        let t = geo(&topo, &[f], &func("thickness", json!({ "tol": 0.01, "h_max": 0.5, "k": 0.25 })));
        let c = geo(&topo, &[f], &func("curvature", json!({ "tol": 0.01, "h_max": 0.5 })));
        for q in [Point3::new(1.5, 1.5, 0.0), Point3::new(0.5, 2.0, 0.0), Point3::new(eps, eps, 0.0)] {
            assert_eq!(t.size(q), c.size(q), "eps={eps} at {q:?}");
        }
    }
}

#[test]
fn regular_polygons_are_as_wide_as_their_apothems() {
    // Circumradius 1, n even: opposite sides are 2 cos(pi / n) apart; no other pair undercuts it.
    for n in [8_usize, 32] {
        let pts: Vec<(f64, f64)> = (0..n).map(|i| ((TAU * i as f64 / n as f64).cos(), (TAU * i as f64 / n as f64).sin())).collect();
        let (topo, f) = polygon(&pts);
        let w = face_width(&topo, f).expect("width");
        let want = 2.0 * (std::f64::consts::PI / n as f64).cos();
        assert!((w - want).abs() < 1e-9, "n={n}: {w} vs {want}");
        let t = geo(&topo, &[f], &func("thickness", json!({ "tol": 0.01, "h_max": 0.5, "k": 0.25 })));
        let c = geo(&topo, &[f], &func("curvature", json!({ "tol": 0.01, "h_max": 0.5 })));
        let o = Point3::new(0.0, 0.0, 0.0);
        assert_eq!(t.size(o), c.size(o));
    }
}

fn assert_wide_and_curvature(pts: &[(f64, f64)], probe: Point3, name: &str) {
    let (topo, f) = polygon(pts);
    let w = face_width(&topo, f).expect("width");
    assert!(w >= 1.0 - 1e-4 - 1e-9, "{name}: {w}");
    let t = geo(&topo, &[f], &func("thickness", json!({ "tol": 0.01, "h_max": 0.5, "k": 0.25 })));
    let c = geo(&topo, &[f], &func("curvature", json!({ "tol": 0.01, "h_max": 0.5 })));
    assert_eq!(t.size(probe), c.size(probe), "{name}");
}

#[test]
fn corner_notch_does_not_make_a_wide_square_thin() {
    // 1 x 1 square with a 1e-4 square notch at the (0, 0) corner: the notch edges end exactly
    // on the opposite sides' end points, which must not count as feet.
    let e = 1e-4;
    let pts = [(e, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, e), (e, e)];
    assert_wide_and_curvature(&pts, Point3::new(0.5, 0.5, 0.0), "notch");
}

#[test]
fn l_shaped_step_side_keeps_its_width() {
    // L-shape whose short step edge (length 1e-4) sits at a reflex corner.
    let pts = [(0.0, 0.0), (1.0, 0.0), (1.0, 2.0), (1e-4, 2.0), (1e-4, 1.0), (0.0, 1.0)];
    assert_wide_and_curvature(&pts, Point3::new(0.6, 0.5, 0.0), "L");
}

#[test]
fn genuine_sliver_keeps_its_width() {
    let (topo, f) = polygon(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1e-4), (0.0, 1e-4)]);
    let w = face_width(&topo, f).expect("width");
    assert!((w - 1e-4).abs() < 1e-12, "{w}");
}

#[test]
fn misaligned_notch_by_1e_8_does_not_make_a_wide_square_thin() {
    // As the notch above, but the bottom side starts 1e-8 off the notch wall: the foot of the
    // notch's top on it is inside (or outside) the parameter range by 1e-8, below the tolerance.
    let (e, m) = (1e-4, 1e-8);
    for s in [-m, m] {
        let pts = [(e + s, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, e), (e, e)];
        let (topo, f) = polygon(&pts);
        let w = face_width(&topo, f).expect("width");
        assert!(w > 0.99, "shift {s}: {w}");
    }
}

#[test]
fn eccentric_annulus_width_is_exact_at_the_seam() {
    // The narrowest gap is on the x axis, where the circles have their seams: R - r - d exactly.
    let (r_in, r_out, d) = (0.4, 0.5, 0.06);
    for dx in [d, -d] {
        let (topo, f) = annulus_ecc(r_in, r_out, dx);
        let w = face_width(&topo, f).expect("width");
        assert!((w - (r_out - r_in - d)).abs() < 1e-9, "dx={dx}: {w}");
    }
}

/// A thin cylindrical shell (lateral face only): the circles want more samples than the cap
/// gives when the shell is thin enough, and the report says so; a thicker one does not hit it.
#[test]
fn edge_sample_cap_is_reported_only_when_reached() {
    use sm_sizing::{MAX_EDGE_SAMPLES, thickness_field_report};
    let k = 0.25;
    let report = |h: f64| {
        let mut topo = CellComplex::new();
        let ids = with_op(&mut topo, OpId(1), |t| cylinder(t, 1.0, h)).expect("cylinder");
        let lateral = ids.faces[2];
        let p = json!({ "tol": 0.01, "h_max": 0.5, "k": k });
        let (field, rep) = thickness_field_report(&topo, &[lateral], &p).expect("report");
        let direct = geo(&topo, &[lateral], &func("thickness", p));
        let probe = Point3::new(1.0, 0.0, 0.5 * h);
        assert_eq!(field.size(probe), direct.size(probe), "the report does not change the field");
        rep
    };
    // Circle length 2 pi over cap h / k: 2 pi k / h samples wanted per circle.
    let thin = report(4e-4);
    assert!((TAU * k / 4e-4).ceil() as usize > MAX_EDGE_SAMPLES);
    assert_eq!(thin.thin_faces, 1);
    assert_eq!(thin.planar_faces, 0);
    assert_eq!(thin.capped_edges, 2, "{thin:?}");
    let thick = report(1e-2);
    assert!((TAU * k / 1e-2).ceil() as usize <= MAX_EDGE_SAMPLES);
    assert_eq!(thick.thin_faces, 1);
    assert_eq!(thick.capped_edges, 0, "{thick:?}");
}

// ---------------------------------------------------------------------------------------------
// Exact curve distance near the rim (S1): the field against the analytic distance to the curve.

/// A planar sheet in z = 0 bounded by `outer` (counter-clockwise) and the hole `inner`.
fn ring_face(outer: CurveDef, inner: CurveDef) -> (CellComplex, EntityId) {
    let mut topo = CellComplex::new();
    let f = with_op(&mut topo, OpId(1), |t| -> Result<EntityId, FixtureError> {
        let frame = flat_frame();
        let mut ring = |def: CurveDef| -> Result<EntityId, FixtureError> {
            let (range, p0) = {
                let c = def.as_curve();
                let d = c.domain();
                (Interval::new(d.range.lo, d.range.hi), c.eval(d.range.lo))
            };
            let v = t.make_vertex(p0)?;
            let curve = t.shapes_mut()?.add_curve(def)?;
            Ok(t.make_edge(v, v, Some(CurveCarrier { curve, range, sense: Sense::Forward }))?)
        };
        let (eo, ei) = (ring(outer)?, ring(inner)?);
        let s = t.shapes_mut()?.add_surface(SurfaceDef::Plane(Plane { frame }))?;
        Ok(t.make_face(
            &[&[CoedgeSpec { edge: eo, sense: Sense::Forward }], &[CoedgeSpec { edge: ei, sense: Sense::Reversed }]],
            Some(SurfaceCarrier { surface: s, sense: Sense::Forward }),
        )?)
    })
    .expect("ring face");
    (topo, f)
}

fn flat_frame() -> Frame {
    Frame::from_zx(Point3::new(0.0, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0), Vector3::new(1.0, 0.0, 0.0)).expect("frame")
}

/// A closed uniform cubic B-spline through a deformed ring: pole radius `1 + 0.12 cos(2 theta)`,
/// 16 poles; convex (no inflection) with a curvature that varies along it.
fn spline_ring() -> CurveDef {
    use sm_geom_api::NurbsCurve;
    let (m, p) = (16_usize, 3_usize);
    let pole = |i: usize| {
        let th = TAU * (i % m) as f64 / m as f64;
        let r = 1.0 + 0.12 * (2.0 * th).cos();
        Point3::new(r * th.cos(), r * th.sin(), 0.0)
    };
    let control: Vec<Point3> = (0..m + p).map(pole).collect();
    let knots: Vec<f64> = (0..m + 2 * p + 1).map(|i| i as f64).collect();
    CurveDef::Nurbs(NurbsCurve::new_periodic(p, knots, control, None).expect("spline"))
}

/// The exact distance from `q` to the curve over `[lo, hi]`: dense sampling, then golden section.
fn dist_to_curve(c: &dyn sm_geom_api::ParametricCurve, lo: f64, hi: f64, q: Point3) -> f64 {
    let n = 4_000;
    let d = |t: f64| (c.eval(t) - q).norm();
    let (mut bi, mut bd) = (0, f64::INFINITY);
    for i in 0..n {
        let v = d(lo + (hi - lo) * f64::from(i) / f64::from(n));
        if v < bd {
            (bi, bd) = (i, v);
        }
    }
    let step = (hi - lo) / f64::from(n);
    let (mut a, mut b) = (lo + step * (f64::from(bi) - 1.0), lo + step * (f64::from(bi) + 1.0));
    let g = 0.5 * (5.0_f64.sqrt() - 1.0);
    for _ in 0..80 {
        let (c1, c2) = (b - g * (b - a), a + g * (b - a));
        if d(c1) < d(c2) {
            b = c2;
        } else {
            a = c1;
        }
    }
    d(0.5 * (a + b))
}

/// `max |d kappa / d s|` of a planar curve over its range (central differences of the curvature).
fn max_dkappa(c: &dyn sm_geom_api::ParametricCurve, lo: f64, hi: f64) -> f64 {
    let kappa = |t: f64| {
        let j = c.jet(t);
        j.d1.cross(j.d2).norm() / j.d1.norm().powi(3)
    };
    let n = 4000;
    let h = (hi - lo) / f64::from(n) * 0.5;
    (0..n)
        .map(|i| {
            let t = lo + (hi - lo) * (f64::from(i) + 0.5) / f64::from(n);
            (kappa(t + h) - kappa(t - h)).abs() / (2.0 * h) / c.jet(t).d1.norm()
        })
        .fold(0.0, f64::max)
}

/// Probe the thickness field of the sheet between `outer` (ccw) and the hole `inner` at normal
/// offsets `off` from both rims (`n` positions each, off the chord grid). Returns the largest
/// `|h - (cap + grade * d)|`, where `d` is the exact distance to the face (zero on it: a point in the
/// sliver between a chord and its arc must read as on the face), and the longest chord of the rims.
fn rim_error(outer: &CurveDef, inner: &CurveDef, off: &[f64], n: usize) -> (f64, f64) {
    let (topo, f) = ring_face(outer.clone(), inner.clone());
    let (g, k) = (0.5, 1.0);
    let cap = face_width(&topo, f).expect("width") / k;
    let fld = geo(&topo, &[f], &func("thickness", json!({ "tol": 1.0, "h_max": 0.5, "k": k, "grade": g })));
    let (mut worst, mut longest) = (0.0_f64, 0.0_f64);
    for (def, outer_rim) in [(outer, true), (inner, false)] {
        let c = def.as_curve();
        let (lo, hi) = (c.domain().range.lo, c.domain().range.hi);
        let mut prev = c.eval(lo);
        for i in 1..=256 {
            let q = c.eval(lo + (hi - lo) * f64::from(i) / 256.0);
            longest = longest.max((q - prev).norm());
            prev = q;
        }
        for i in 0..n {
            // Phases off the chord grid, so every position along a chord is probed.
            let t = lo + (hi - lo) * (i as f64 + 0.337) / n as f64;
            let j = c.jet(t);
            let tan = j.d1 * (1.0 / j.d1.norm());
            // The outward normal of a counter-clockwise curve.
            let nrm = Vector3::new(tan.y, -tan.x, 0.0);
            for &o in off {
                let p = j.p + nrm * o;
                // The face is inside the outer curve and outside the hole.
                let in_face = if outer_rim { o < 0.0 } else { o > 0.0 };
                let want = if in_face { cap } else { cap + g * dist_to_curve(c, lo, hi, p) };
                worst = worst.max((fld.size(p) - want).abs());
            }
        }
    }
    (worst, longest)
}

/// Offsets from the rim, all inside the exact zone (four sagittas of the polygon) of the curves below.
const OFFS: [f64; 8] = [-1.0e-4, -5e-5, -1e-5, -1e-7, 1e-7, 1e-5, 5e-5, 1.0e-4];

#[test]
fn circle_rims_equal_the_analytic_field_to_rounding() {
    let f = flat_frame();
    let circ = |r: f64| CurveDef::Circle(Circle::new(f, r).expect("circle"));
    // Sagitta of the 256-chord polygon: r (1 - cos(pi / 256)) = 3.2e-5 at r = 0.418; the exact zone is 4 of them.
    let (e, _) = rim_error(&circ(R_OUT), &circ(R_IN), &[-6e-5, -3e-5, -1e-5, -1e-7, 1e-7, 1e-5, 3e-5, 6e-5], 400);
    assert!(e < 1e-12, "circle: field error {e}");
}

#[test]
fn ellipse_rims_follow_the_second_order_fit_within_its_stated_bound() {
    let f = flat_frame();
    let ell = |a: f64, b: f64| CurveDef::Ellipse(sm_geom_api::Ellipse::new(f, a, b).expect("ellipse"));
    let (outer, inner) = (ell(1.0, 0.6), ell(0.95, 0.55));
    let (e, len) = rim_error(&outer, &inner, &OFFS, 240);
    let dk = [&outer, &inner].iter().map(|d| max_dkappa(d.as_curve(), 0.0, TAU)).fold(0.0, f64::max);
    // Distance error <= chord^3 |dk/ds| / 20 (plus 4th order); the field carries it times the grade 0.5.
    let bound = 0.5 * len.powi(3) * dk / 20.0;
    println!("ellipse: field error {e}, bound {bound}");
    assert!(e <= bound + 1e-9, "ellipse: field error {e} above the stated bound {bound} (chord {len}, dk/ds {dk})");
    // The chord polygon's own error is its sagitta (1.5e-4 times the grade here): the fit is far below it.
    assert!(e < 1e-5, "ellipse: field error {e}");
}

#[test]
fn spline_rim_follows_the_second_order_fit_within_its_stated_bound() {
    let f = flat_frame();
    let outer = spline_ring();
    let inner = CurveDef::Circle(Circle::new(f, 0.8).expect("circle"));
    let c = outer.as_curve();
    let (lo, hi) = (c.domain().range.lo, c.domain().range.hi);
    let (e, len) = rim_error(&outer, &inner, &OFFS, 240);
    let dk = max_dkappa(c, lo, hi);
    let bound = 0.5 * len.powi(3) * dk / 20.0;
    println!("spline: field error {e}, bound {bound}");
    assert!(e <= bound + 1e-9, "spline: field error {e} above the stated bound {bound} (chord {len}, dk/ds {dk})");
    assert!(e < 1e-5, "spline: field error {e}");
}
