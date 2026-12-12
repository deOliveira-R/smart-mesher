//! Faces the reference fixtures do not cover: a planar face with a hole, a cone with an apex
//! (pole row, unequal ring counts), a frustum (merge triangulation of unequal rings) and a torus
//! (two periodic directions, interior rows).

use crate::common;

use core::f64::consts::{PI, TAU};

use common::*;
use sm_core::{EntityId, Point3, Vector3};
use sm_geom_api::{Circle, Cone, CurveDef, Frame, Interval, Line, Line2, PCurve, Plane, Sphere, SurfaceDef, Torus, Uv};
use sm_tess::{TessOptions, tessellate};
use sm_topo_api::fixtures::FixtureError;
use sm_topo_api::{CellComplex, CellFlags, CoedgeKey, CoedgeSpec, CurveCarrier, Sense, Side, SurfaceCarrier, TopologyEdit};

fn add_curve(t: &mut CellComplex, d: CurveDef) -> Result<EntityId, FixtureError> {
    Ok(t.shapes_mut()?.add_curve(d)?)
}

fn add_surface(t: &mut CellComplex, d: SurfaceDef) -> Result<EntityId, FixtureError> {
    Ok(t.shapes_mut()?.add_surface(d)?)
}

fn line2(origin: (f64, f64), dir: (f64, f64), range: Interval) -> PCurve {
    PCurve::Line2(Line2 { origin: Uv::new(origin.0, origin.1), dir: Uv::new(dir.0, dir.1), range })
}

fn opts(chord: f64) -> TessOptions {
    TessOptions { chord_tol: chord, angle_tol: 0.5, max_edge: f64::INFINITY }
}

fn fwd(edge: EntityId) -> CoedgeSpec {
    CoedgeSpec { edge, sense: Sense::Forward }
}

fn rev(edge: EntityId) -> CoedgeSpec {
    CoedgeSpec { edge, sense: Sense::Reversed }
}

/// A 10 x 10 plate in z = 0 with a circular hole of radius 2 at (5, 5).
fn plate_with_hole() -> (CellComplex, EntityId, EntityId) {
    build(|t| {
        let corners = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        let vs: Vec<EntityId> = corners.iter().map(|c| t.make_vertex(Point3::new(c.0, c.1, 0.0))).collect::<Result<_, _>>()?;
        let mut loop_outer = Vec::new();
        for i in 0..4 {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            let d = Vector3::new(b.0 - a.0, b.1 - a.1, 0.0);
            let c = add_curve(t, CurveDef::Line(Line::new(Point3::new(a.0, a.1, 0.0), d)?))?;
            let e = t.make_edge(
                vs[i],
                vs[(i + 1) % 4],
                Some(CurveCarrier { curve: c, range: Interval::new(0.0, 10.0), sense: Sense::Forward }),
            )?;
            loop_outer.push(fwd(e));
        }
        let vh = t.make_vertex(Point3::new(7.0, 5.0, 0.0))?;
        let hole = add_curve(t, CurveDef::Circle(Circle::new(Frame::at(Point3::new(5.0, 5.0, 0.0)), 2.0)?))?;
        let eh = t.make_edge(vh, vh, Some(CurveCarrier { curve: hole, range: Interval::new(0.0, TAU), sense: Sense::Forward }))?;
        let plane = add_surface(t, SurfaceDef::Plane(Plane { frame: Frame::at(Point3::new(0.0, 0.0, 0.0)) }))?;
        let f = t.make_face(&[&loop_outer, &[rev(eh)]], Some(SurfaceCarrier { surface: plane, sense: Sense::Forward }))?;
        Ok((f, eh))
    })
    .pipe(|(c, (f, eh))| (c, f, eh))
}

trait Pipe: Sized {
    fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R {
        f(self)
    }
}
impl<T> Pipe for T {}

#[test]
fn planar_face_with_hole() {
    let (c, f, eh) = plate_with_hole();
    let t = tessellate(&c, &[f], &opts(1e-3)).unwrap();
    let n = t.edge_polyline(eh).unwrap().len() - 1;
    let hole_area = 0.5 * n as f64 * 4.0 * (TAU / n as f64).sin();
    assert!((face_area(&t, f) - (100.0 - hole_area)).abs() < 1e-4, "{}", face_area(&t, f));
    check_face_structure(&c, &t, f);
    check_normal_signs(&c, &t, f);
    // Every boundary point is used; no interior points are added.
    assert_eq!(t.vertex_count(), 4 + 1 + (n - 1));
}

/// Cone with its apex at the origin, half angle `a`, base circle at `v = vb`; `top` makes a frustum
/// cut at `v = vt` instead of the apex. Returns the lateral face and the edges `[base, top, seam]`.
fn cone_sheet(a: f64, vb: f64, vt: Option<f64>) -> (CellComplex, EntityId, [Option<EntityId>; 3]) {
    cone_sheet_with(a, vb, vt, false)
}

/// As [`cone_sheet`]; with `reversed_seam` the seam's curve runs from the top to the base and the
/// edge carries it with `Sense::Reversed` (edge-forward = decreasing curve parameter).
fn cone_sheet_with(a: f64, vb: f64, vt: Option<f64>, reversed_seam: bool) -> (CellComplex, EntityId, [Option<EntityId>; 3]) {
    build(|t| {
        let (s, co) = a.sin_cos();
        let at = |v: f64| Point3::new(v * s, 0.0, v * co);
        let vtop = vt.unwrap_or(0.0);
        let v_base = t.make_vertex(at(vb))?;
        let v_top = t.make_vertex(at(vtop))?;
        let z = Vector3::new(0.0, 0.0, 1.0);
        let x = Vector3::new(1.0, 0.0, 0.0);
        let base_c = add_curve(t, CurveDef::Circle(Circle::new(Frame::from_zx(Point3::new(0.0, 0.0, vb * co), z, x)?, vb * s)?))?;
        let e_base =
            t.make_edge(v_base, v_base, Some(CurveCarrier { curve: base_c, range: Interval::new(0.0, TAU), sense: Sense::Forward }))?;
        let slant = vb - vtop;
        // Line parameter is arc length only for unit directions; Line::new normalises the direction.
        let (seam_c, seam_sense) = if reversed_seam {
            (add_curve(t, CurveDef::Line(Line::new(at(vtop), at(vb) - at(vtop))?))?, Sense::Reversed)
        } else {
            (add_curve(t, CurveDef::Line(Line::new(at(vb), at(vtop) - at(vb))?))?, Sense::Forward)
        };
        let e_seam =
            t.make_edge(v_base, v_top, Some(CurveCarrier { curve: seam_c, range: Interval::new(0.0, slant), sense: seam_sense }))?;
        let (e_top, top_is_pole) = match vt {
            None => {
                let e = t.make_edge(v_top, v_top, None)?;
                t.set_flags(e, CellFlags::DEGENERATE)?;
                (e, true)
            }
            Some(v) => {
                let c = add_curve(t, CurveDef::Circle(Circle::new(Frame::from_zx(Point3::new(0.0, 0.0, v * co), z, x)?, v * s)?))?;
                (t.make_edge(v_top, v_top, Some(CurveCarrier { curve: c, range: Interval::new(0.0, TAU), sense: Sense::Forward }))?, false)
            }
        };
        let surf = add_surface(t, SurfaceDef::Cone(Cone::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), 0.0, a)?))?;
        let lp = [fwd(e_base), fwd(e_seam), rev(e_top), rev(e_seam)];
        // The loop is clockwise in (u, v): the face normal is the reverse of the cone's.
        let f = t.make_face(&[&lp], Some(SurfaceCarrier { surface: surf, sense: Sense::Reversed }))?;
        let full = Interval::new(0.0, TAU);
        let key = |edge, side| CoedgeKey { face: f, edge, side };
        t.set_pcurve(key(e_base, Side::Left), Some(line2((0.0, vb), (1.0, 0.0), full)))?;
        // The pcurve parameter is the 3-D curve parameter: v = vb - t forward, v = vtop + t reversed.
        let (sv, sd) = if reversed_seam { (vtop, (0.0, 1.0)) } else { (vb, (0.0, -1.0)) };
        t.set_pcurve(key(e_seam, Side::Left), Some(line2((TAU, sv), sd, Interval::new(0.0, slant))))?;
        t.set_pcurve(key(e_top, Side::Right), Some(line2((0.0, vtop), (1.0, 0.0), full)))?;
        t.set_pcurve(key(e_seam, Side::Right), Some(line2((0.0, sv), sd, Interval::new(0.0, slant))))?;
        Ok((f, [Some(e_base), (!top_is_pole).then_some(e_top), Some(e_seam)]))
    })
    .pipe(|(c, (f, e))| (c, f, e))
}

#[test]
fn cone_with_apex_collapses_the_pole_row() {
    let (a, vb) = (0.5, 4.0);
    let (c, f, [base, _, _]) = cone_sheet(a, vb, None);
    let t = tessellate(&c, &[f], &opts(1e-3)).unwrap();
    let n = t.edge_polyline(base.unwrap()).unwrap().len() - 1;
    // n triangles (apex, p_i, p_i+1) and nothing else: the pole row is a single vertex.
    assert_eq!(t.triangle_count(), n);
    assert_eq!(t.vertex_count(), 2 + (n - 1));
    let r = vb * a.sin();
    let slant = vb;
    let exact = PI * r * slant;
    let theta = TAU / n as f64;
    let area = face_area(&t, f);
    assert!(area <= exact * (1.0 + 1e-5) && area >= exact * theta.sin() / theta * 0.999, "{area} vs {exact}");
    check_face_structure(&c, &t, f);
    check_normal_signs(&c, &t, f);
}

#[test]
fn frustum_rings_get_one_common_point_count() {
    let (a, vb, vt) = (0.4, 6.0, 1.5);
    let (c, f, [base, top, _]) = cone_sheet(a, vb, Some(vt));
    let o = opts(2e-3);
    let t = tessellate(&c, &[f], &o).unwrap();
    let nb = t.edge_polyline(base.unwrap()).unwrap().len() - 1;
    let nt = t.edge_polyline(top.unwrap()).unwrap().len() - 1;
    // The small ring is sampled like the large one, so every strip quad is planar (two generators).
    assert_eq!(nb, nt);
    assert_eq!(t.triangle_count(), 2 * nb);
    let (rb, rt) = (vb * a.sin(), vt * a.sin());
    let exact = PI * (rb + rt) * (vb - vt);
    let theta = TAU / nb as f64;
    let area = face_area(&t, f);
    assert!(area <= exact * (1.0 + 1e-5) && area >= exact * (theta / 2.0).cos(), "{area} vs {exact}");
    check_face_structure(&c, &t, f);
    check_normal_signs(&c, &t, f);
}

/// Sphere band `|v| <= b` (crossing the equator): a ring at each end, one meridian seam.
fn sphere_band(r: f64, b: f64) -> (CellComplex, EntityId) {
    build(|t| {
        let (sb, cb) = b.sin_cos();
        let v_lo = t.make_vertex(Point3::new(r * cb, 0.0, -r * sb))?;
        let v_hi = t.make_vertex(Point3::new(r * cb, 0.0, r * sb))?;
        let z = Vector3::new(0.0, 0.0, 1.0);
        let x = Vector3::new(1.0, 0.0, 0.0);
        let ring = |t: &mut CellComplex, zz: f64| {
            add_curve(t, CurveDef::Circle(Circle::new(Frame::from_zx(Point3::new(0.0, 0.0, zz), z, x)?, r * cb)?))
        };
        let (c_lo, c_hi) = (ring(t, -r * sb)?, ring(t, r * sb)?);
        let full = Interval::new(0.0, TAU);
        let e_lo = t.make_edge(v_lo, v_lo, Some(CurveCarrier { curve: c_lo, range: full, sense: Sense::Forward }))?;
        let e_hi = t.make_edge(v_hi, v_hi, Some(CurveCarrier { curve: c_hi, range: full, sense: Sense::Forward }))?;
        let mer =
            add_curve(t, CurveDef::Circle(Circle::new(Frame::from_zx(Point3::new(0.0, 0.0, 0.0), Vector3::new(0.0, -1.0, 0.0), x)?, r)?))?;
        let e_seam = t.make_edge(v_lo, v_hi, Some(CurveCarrier { curve: mer, range: Interval::new(-b, b), sense: Sense::Forward }))?;
        let surf = add_surface(t, SurfaceDef::Sphere(Sphere::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), r)?))?;
        let f = t.make_face(
            &[&[fwd(e_lo), fwd(e_seam), rev(e_hi), rev(e_seam)]],
            Some(SurfaceCarrier { surface: surf, sense: Sense::Forward }),
        )?;
        let key = |edge, side| CoedgeKey { face: f, edge, side };
        t.set_pcurve(key(e_lo, Side::Left), Some(line2((0.0, -b), (1.0, 0.0), full)))?;
        t.set_pcurve(key(e_seam, Side::Left), Some(line2((TAU, 0.0), (0.0, 1.0), Interval::new(-b, b))))?;
        t.set_pcurve(key(e_hi, Side::Right), Some(line2((0.0, b), (1.0, 0.0), full)))?;
        t.set_pcurve(key(e_seam, Side::Right), Some(line2((0.0, 0.0), (0.0, 1.0), Interval::new(-b, b))))?;
        Ok(f)
    })
}

#[test]
fn sphere_band_across_the_equator_is_within_chord_tol() {
    // Both end rings sit below the equator's radius: the blend of their counts undersamples the
    // bulge, so interior rows need their own count (per-row circle rule).
    for (r, b) in [(1.0, 0.4), (3.0, 0.8), (1.0, 1.2)] {
        for chord in [1e-2, 1e-3] {
            let (c, f) = sphere_band(r, b);
            let o = TessOptions { chord_tol: chord, angle_tol: 3.0, max_edge: f64::INFINITY };
            let t = tessellate(&c, &[f], &o).unwrap();
            let dev = max_deviation(&t, f, |p| (norm(p) - r).abs());
            eprintln!("sphere band r={r} b={b} chord={chord}: max deviation {:.3}x chord_tol", dev / chord);
            assert!(dev <= chord + f32_slack(r), "r={r} b={b} chord={chord}: deviation {dev} is {:.3}x chord_tol", dev / chord);
            check_face_structure(&c, &t, f);
            check_normal_signs(&c, &t, f);
        }
    }
}

/// Torus face covering the whole surface, seamed at `v0` = 0 (outer equator) or `pi` (inner equator).
fn torus_face(rr: f64, r: f64, inner_seam: bool) -> (CellComplex, (EntityId, EntityId, EntityId)) {
    build(|t| {
        let sgn = if inner_seam { -1.0 } else { 1.0 };
        let v0 = if inner_seam { PI } else { 0.0 };
        let v = t.make_vertex(Point3::new(rr + sgn * r, 0.0, 0.0))?;
        let z = Vector3::new(0.0, 0.0, 1.0);
        let x = Vector3::new(1.0, 0.0, 0.0);
        let cu = add_curve(t, CurveDef::Circle(Circle::new(Frame::from_zx(Point3::new(0.0, 0.0, 0.0), z, x)?, rr + sgn * r)?))?;
        // The tube circle starts at the seam; its parameter is v - v0.
        let cv = add_curve(
            t,
            CurveDef::Circle(Circle::new(Frame::from_zx(Point3::new(rr, 0.0, 0.0), Vector3::new(0.0, -1.0, 0.0), x * sgn)?, r)?),
        )?;
        let full = Interval::new(0.0, TAU);
        let eu = t.make_edge(v, v, Some(CurveCarrier { curve: cu, range: full, sense: Sense::Forward }))?;
        let ev = t.make_edge(v, v, Some(CurveCarrier { curve: cv, range: full, sense: Sense::Forward }))?;
        let surf = add_surface(t, SurfaceDef::Torus(Torus::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), rr, r)?))?;
        let f = t.make_face(&[&[fwd(eu), fwd(ev), rev(eu), rev(ev)]], Some(SurfaceCarrier { surface: surf, sense: Sense::Forward }))?;
        let key = |edge, side| CoedgeKey { face: f, edge, side };
        t.set_pcurve(key(eu, Side::Left), Some(line2((0.0, v0), (1.0, 0.0), full)))?;
        t.set_pcurve(key(ev, Side::Left), Some(line2((TAU, v0), (0.0, 1.0), full)))?;
        t.set_pcurve(key(eu, Side::Right), Some(line2((0.0, v0 + TAU), (1.0, 0.0), full)))?;
        t.set_pcurve(key(ev, Side::Right), Some(line2((0.0, v0), (0.0, 1.0), full)))?;
        Ok((f, eu, ev))
    })
}

fn torus_dist(rr: f64, r: f64) -> impl Fn([f64; 3]) -> f64 {
    move |p| (((p[0] * p[0] + p[1] * p[1]).sqrt() - rr).hypot(p[2]) - r).abs()
}

#[test]
fn torus_face_with_two_seams_gets_interior_rows() {
    let (rr, r) = (3.0, 1.0);
    let (c, (f, eu, ev)) = torus_face(rr, r, false);
    let t = tessellate(&c, &[f], &opts(5e-3)).unwrap();
    let exact = 4.0 * PI * PI * rr * r;
    let area = face_area(&t, f);
    let (nu, nv) = (t.edge_polyline(eu).unwrap().len() - 1, t.edge_polyline(ev).unwrap().len() - 1);
    // Interior rows exist (rows off the seam circle have more points than the seam circle).
    assert!(t.triangle_count() >= 2 * nu * nv);
    let theta = (TAU / nu as f64).max(TAU / nv as f64);
    assert!((area - exact).abs() / exact < theta * theta, "area {area} vs {exact}");
    check_face_structure(&c, &t, f);
    check_normal_signs(&c, &t, f);
}

#[test]
fn torus_sag_is_within_chord_tol_for_both_seams() {
    let (rr, r) = (3.0, 1.0);
    for inner in [false, true] {
        for chord in [1e-2, 1e-3] {
            let (c, (f, _, _)) = torus_face(rr, r, inner);
            let o = TessOptions { chord_tol: chord, angle_tol: 3.0, max_edge: f64::INFINITY };
            let t = tessellate(&c, &[f], &o).unwrap();
            let dev = max_deviation(&t, f, torus_dist(rr, r));
            eprintln!("torus inner_seam={inner} chord={chord}: max deviation {:.3}x chord_tol", dev / chord);
            assert!(dev <= chord + f32_slack(rr + r), "inner_seam={inner} chord={chord}: deviation {dev} is {:.3}x chord_tol", dev / chord);
            check_face_structure(&c, &t, f);
            check_normal_signs(&c, &t, f);
        }
    }
}

#[test]
fn cone_and_frustum_sag_is_within_chord_tol() {
    // (half angle, base slant, top slant): benign cases, strongly unequal rings (ratio 20, 10, 2),
    // nearly cylindrical frusta, and an apex cone. Rings of unequal radius must be sampled with a
    // common count, else a triangle edge joining the rings is not a generator and cuts the cone.
    let cases: [(f64, f64, Option<f64>); 9] = [
        (0.5, 4.0, None),
        (0.5, 6.0, Some(1.5)),
        (0.5, 10.0, Some(0.5)),
        (0.2, 10.0, Some(0.5)),
        (0.05, 10.0, Some(1.0)),
        (0.5, 10.0, Some(2.0)),
        (0.05, 10.0, Some(5.0)),
        (0.05, 10.0, Some(0.5)),
        (1.2, 10.0, Some(0.2)),
    ];
    for (a, vb, vt) in cases {
        let dist = move |p: [f64; 3]| ((p[0] * p[0] + p[1] * p[1]).sqrt() * a.cos() - p[2] * a.sin()).abs();
        for chord in [1e-2, 1e-3, 1e-4] {
            let (c, f, _) = cone_sheet(a, vb, vt);
            let o = TessOptions { chord_tol: chord, angle_tol: 3.0, max_edge: f64::INFINITY };
            let t = tessellate(&c, &[f], &o).unwrap();
            let dev = max_deviation(&t, f, dist);
            eprintln!("cone a={a} vb={vb} vt={vt:?} chord={chord}: max deviation {:.3}x chord_tol", dev / chord);
            assert!(
                dev <= chord + f32_slack(vb),
                "cone a={a} vb={vb} vt={vt:?} chord={chord}: deviation {dev} is {:.3}x chord_tol",
                dev / chord
            );
            check_face_structure(&c, &t, f);
            check_normal_signs(&c, &t, f);
        }
    }
}

#[test]
fn frustum_rings_share_one_point_count_and_max_edge_cones_stay_in_tolerance() {
    let (a, vb, vt) = (0.3, 10.0, 0.5);
    let (c, f, [base, top, _]) = cone_sheet(a, vb, Some(vt));
    let t = tessellate(&c, &[f], &TessOptions::with_chord(1e-3)).unwrap();
    assert_eq!(t.edge_polyline(base.unwrap()).unwrap().len(), t.edge_polyline(top.unwrap()).unwrap().len());
    // With max_edge the seam is split and interior rows exist; the bound still holds.
    let dist = move |p: [f64; 3]| ((p[0] * p[0] + p[1] * p[1]).sqrt() * a.cos() - p[2] * a.sin()).abs();
    for max_edge in [1.0, 0.7] {
        let o = TessOptions { chord_tol: 1e-3, angle_tol: 3.0, max_edge };
        let (c, f, _) = cone_sheet(a, vb, Some(vt));
        let t = tessellate(&c, &[f], &o).unwrap();
        let dev = max_deviation(&t, f, dist);
        assert!(dev <= 1e-3 + f32_slack(vb), "max_edge={max_edge}: {:.3}x chord_tol", dev / 1e-3);
    }
}

#[test]
fn reversed_curve_carrier_still_gets_a_grid() {
    // The seam's curve runs top to base and is carried Reversed; max_edge splits the seam so that
    // interior rows exist only if the grid path accepted the face (pcurve parameter == curve parameter).
    let (a, vb, vt) = (0.4, 6.0, 1.5);
    let o = TessOptions { chord_tol: 2e-3, angle_tol: 0.5, max_edge: 1.0 };
    let counts = |reversed: bool| {
        let (c, f, _) = cone_sheet_with(a, vb, Some(vt), reversed);
        let t = tessellate(&c, &[f], &o).unwrap();
        check_face_structure(&c, &t, f);
        check_normal_signs(&c, &t, f);
        let edge_verts: std::collections::BTreeSet<u32> = t.edge_indices.iter().copied().collect();
        let (rb, rt) = (vb * a.sin(), vt * a.sin());
        let exact = PI * (rb + rt) * (vb - vt);
        let area = face_area(&t, f);
        assert!(area <= exact * (1.0 + 1e-5) && area >= 0.99 * exact, "{area} vs {exact}");
        let face = t.faces.iter().find(|r| r.face == f).unwrap();
        assert!(!face.boundary_only);
        (t.vertex_count() - edge_verts.len(), t.triangle_count())
    };
    let (fwd_interior, fwd_tris) = counts(false);
    let (rev_interior, rev_tris) = counts(true);
    assert!(fwd_interior > 0, "the forward fixture gets interior rows");
    assert_eq!((rev_interior, rev_tris), (fwd_interior, fwd_tris));
}

#[test]
fn curved_face_with_a_hole_is_flagged_boundary_only() {
    let (rr, r) = (3.0, 1.0);
    let (c, (f, hole_loop)) = build(|t| {
        let v = t.make_vertex(Point3::new(rr + r, 0.0, 0.0))?;
        let z = Vector3::new(0.0, 0.0, 1.0);
        let x = Vector3::new(1.0, 0.0, 0.0);
        let cu = add_curve(t, CurveDef::Circle(Circle::new(Frame::from_zx(Point3::new(0.0, 0.0, 0.0), z, x)?, rr + r)?))?;
        let cv =
            add_curve(t, CurveDef::Circle(Circle::new(Frame::from_zx(Point3::new(rr, 0.0, 0.0), Vector3::new(0.0, -1.0, 0.0), x)?, r)?))?;
        let full = Interval::new(0.0, TAU);
        let eu = t.make_edge(v, v, Some(CurveCarrier { curve: cu, range: full, sense: Sense::Forward }))?;
        let ev = t.make_edge(v, v, Some(CurveCarrier { curve: cv, range: full, sense: Sense::Forward }))?;
        // A small square hole in (u, v) = [1, 1.5] x [1, 1.5]; its edges are chords (straight 3-D lines).
        let surf = add_surface(t, SurfaceDef::Torus(Torus::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), rr, r)?))?;
        let at = |u: f64, w: f64| Point3::new((rr + r * w.cos()) * u.cos(), (rr + r * w.cos()) * u.sin(), r * w.sin());
        let uv = [(1.0, 1.0), (1.5, 1.0), (1.5, 1.5), (1.0, 1.5)];
        let hv: Vec<EntityId> = uv.iter().map(|&(u, w)| t.make_vertex(at(u, w))).collect::<Result<_, _>>()?;
        let mut he = Vec::new();
        let mut hole_pc = Vec::new();
        for k in 0..4 {
            let (a, b) = (uv[k], uv[(k + 1) % 4]);
            let (pa, pb) = (at(a.0, a.1), at(b.0, b.1));
            let len = (pb - pa).norm();
            let c = add_curve(t, CurveDef::Line(Line::new(pa, pb - pa)?))?;
            he.push(t.make_edge(
                hv[k],
                hv[(k + 1) % 4],
                Some(CurveCarrier { curve: c, range: Interval::new(0.0, len), sense: Sense::Forward }),
            )?);
            hole_pc.push(line2(a, ((b.0 - a.0) / len, (b.1 - a.1) / len), Interval::new(0.0, len)));
        }
        let outer = [fwd(eu), fwd(ev), rev(eu), rev(ev)];
        let hole = [rev(he[3]), rev(he[2]), rev(he[1]), rev(he[0])];
        let f = t.make_face(&[&outer, &hole], Some(SurfaceCarrier { surface: surf, sense: Sense::Forward }))?;
        let key = |edge, side| CoedgeKey { face: f, edge, side };
        t.set_pcurve(key(eu, Side::Left), Some(line2((0.0, 0.0), (1.0, 0.0), full)))?;
        t.set_pcurve(key(ev, Side::Left), Some(line2((TAU, 0.0), (0.0, 1.0), full)))?;
        t.set_pcurve(key(eu, Side::Right), Some(line2((0.0, TAU), (1.0, 0.0), full)))?;
        t.set_pcurve(key(ev, Side::Right), Some(line2((0.0, 0.0), (0.0, 1.0), full)))?;
        for k in 0..4 {
            t.set_pcurve(key(he[k], Side::Right), Some(hole_pc[k].clone()))?;
        }
        Ok((f, he))
    });
    let _ = hole_loop;
    let t = tessellate(&c, &[f], &opts(5e-3)).unwrap();
    let r = t.faces.iter().find(|r| r.face == f).unwrap();
    assert!(r.boundary_only, "a curved face with two loops is resolved at the boundary only");
    assert!(t.triangle_count() > 0);
    // A grid face and a planar face are not flagged.
    let (c2, f2, _) = cone_sheet(0.5, 4.0, None);
    let t2 = tessellate(&c2, &[f2], &opts(5e-3)).unwrap();
    assert!(!t2.faces[0].boundary_only);
    let (c3, f3, _) = plate_with_hole();
    assert!(!tessellate(&c3, &[f3], &opts(5e-3)).unwrap().faces[0].boundary_only);
}

/// Two cone faces of one cone (half angle `a`) stacked along the axis: ring radii `r0 > r1 > r2`
/// (large to small), the middle ring shared. Each face has its own seam.
fn stacked_frusta(a: f64, r: [f64; 3]) -> (CellComplex, [EntityId; 2], [EntityId; 3]) {
    build(|t| {
        let (s, co) = a.sin_cos();
        let v = |k: usize| r[k] / s;
        let at = |v: f64| Point3::new(v * s, 0.0, v * co);
        let z = Vector3::new(0.0, 0.0, 1.0);
        let x = Vector3::new(1.0, 0.0, 0.0);
        let full = Interval::new(0.0, TAU);
        let surf = add_surface(t, SurfaceDef::Cone(Cone::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), 0.0, a)?))?;
        let mut vx = Vec::new();
        let mut ring = Vec::new();
        for k in 0..3 {
            vx.push(t.make_vertex(at(v(k)))?);
            let c = add_curve(t, CurveDef::Circle(Circle::new(Frame::from_zx(Point3::new(0.0, 0.0, v(k) * co), z, x)?, r[k])?))?;
            ring.push(t.make_edge(vx[k], vx[k], Some(CurveCarrier { curve: c, range: full, sense: Sense::Forward }))?);
        }
        let mut faces = Vec::new();
        for (lo, hi) in [(0, 1), (1, 2)] {
            let slant = v(lo) - v(hi);
            let sc = add_curve(t, CurveDef::Line(Line::new(at(v(lo)), at(v(hi)) - at(v(lo)))?))?;
            let seam =
                t.make_edge(vx[lo], vx[hi], Some(CurveCarrier { curve: sc, range: Interval::new(0.0, slant), sense: Sense::Forward }))?;
            let lp = [fwd(ring[lo]), fwd(seam), rev(ring[hi]), rev(seam)];
            let f = t.make_face(&[&lp], Some(SurfaceCarrier { surface: surf, sense: Sense::Reversed }))?;
            let key = |edge, side| CoedgeKey { face: f, edge, side };
            t.set_pcurve(key(ring[lo], Side::Left), Some(line2((0.0, v(lo)), (1.0, 0.0), full)))?;
            t.set_pcurve(key(seam, Side::Left), Some(line2((TAU, v(lo)), (0.0, -1.0), Interval::new(0.0, slant))))?;
            t.set_pcurve(key(ring[hi], Side::Right), Some(line2((0.0, v(hi)), (1.0, 0.0), full)))?;
            t.set_pcurve(key(seam, Side::Right), Some(line2((0.0, v(lo)), (0.0, -1.0), Interval::new(0.0, slant))))?;
            faces.push(f);
        }
        Ok(([faces[0], faces[1]], [ring[0], ring[1], ring[2]]))
    })
    .pipe(|(c, (f, e))| (c, f, e))
}

#[test]
fn stacked_frusta_with_a_shared_ring_stay_within_chord_tol() {
    // edge_rule takes the maximum radius over the faces next to an edge: the shared ring (radius
    // 1) gets the count for radius 5, the far ring of the inner frustum (radius 0.5) only the
    // count for radius 1. The inner face therefore has unequal rings and goes through the zipper;
    // its sag must still be within chord_tol (each ring is at least as fine as its own face needs).
    let a = 0.4;
    for chord in [1e-2, 1e-3] {
        let (c, faces, rings) = stacked_frusta(a, [5.0, 1.0, 0.5]);
        let o = TessOptions { chord_tol: chord, angle_tol: 3.0, max_edge: f64::INFINITY };
        let t = tessellate(&c, &faces, &o).unwrap();
        let n: Vec<usize> = rings.iter().map(|&e| t.edge_polyline(e).unwrap().len() - 1).collect();
        assert!(n[0] == n[1] && n[2] < n[1], "ring counts {n:?}");
        // Circle rule at radius 5 for the outer face, at radius 1 for the far inner ring.
        let need = |r: f64| (TAU / (2.0 * (1.0 - chord / r).acos())).ceil() as usize;
        assert!(n[0] >= need(5.0) && n[2] >= need(1.0), "{n:?}");
        let dist = move |p: [f64; 3]| ((p[0] * p[0] + p[1] * p[1]).sqrt() * a.cos() - p[2] * a.sin()).abs();
        for &f in &faces {
            check_face_structure(&c, &t, f);
            check_normal_signs(&c, &t, f);
            let dev = max_deviation(&t, f, dist);
            assert!(dev <= chord + f32_slack(5.0), "chord {chord}: {:.3}x chord_tol", dev / chord);
        }
    }
}
