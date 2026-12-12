//! E9: no node-free band along a coarse seam edge of a periodic cylinder face.
//!
//! A fixed boundary segment much longer than the size `h` cannot be split, and every circumcenter
//! near it falls in its diametral circle, so plain Ruppert refinement leaves a band of facets
//! spanning several times the curvature tolerance along the seam (lateral facets of 26 to 34
//! degrees where the tolerance allows 12.8). The face here is the `w4_poly` fuel cylinder
//! (r = 0.4, height 4, curvature tolerance 0.0025, 14 intervals on the seam) meshed with the seam
//! at the aligned position (one circle edge, 36 intervals) and at the W4 position (the circle
//! split into 6 + 30 intervals at a seam 1 rad away).

use crate::common;

use common::*;
use core::f64::consts::TAU;
use sm_core::{EntityId, Point3, Vector3};
use sm_geom_api::{Circle, CurveDef, Cylinder, Frame, Interval, Line, Line2, PCurve, SurfaceDef, Uv};
use sm_mesh_api::MeshRead;
use sm_mesh_api::reference::ReferenceMesh;
use sm_scheme_api::{Executor, ScopedThreads, Sequential, SizeField};
use sm_topo_api::fixtures::{FixtureError, cylinder, with_op};
use sm_topo_api::{CellComplex, CoedgeKey, CoedgeSpec, CurveCarrier, OpId, Sense, Side, SurfaceCarrier, TopologyEdit};

const R: f64 = 0.4;
const H: f64 = 4.0;
const TOL: f64 = 0.0025;

/// The `curvature` chord rule of `sm-sizing`: `h = 2 sqrt(tol (2 R - tol))`.
fn chord_rule() -> f64 {
    2.0 * (TOL * (2.0 * R - TOL)).sqrt()
}

struct Uniform(f64);

impl SizeField for Uniform {
    fn size(&self, _p: Point3) -> f64 {
        self.0
    }
}

type Case = (CellComplex, EntityId, Vec<(EntityId, u32)>);

/// Aligned seam: the standard cylinder fixture (one edge per circle, seam at angle 0).
fn aligned() -> Case {
    let mut c = CellComplex::new();
    let ids = with_op(&mut c, OpId(1), |t| cylinder(t, R, H)).expect("cylinder");
    let counts = vec![(ids.edges[0], 36), (ids.edges[1], 36), (ids.edges[2], 14)];
    (c, ids.faces[2], counts)
}

/// W4 seam: the lateral face alone, seam at angle 1 rad, each circle split at angle 0 into an
/// arc of 1 rad (6 intervals) and one of 2 pi - 1 rad (30 intervals).
fn w4_seam() -> Case {
    fn build<E: TopologyEdit + ?Sized>(t: &mut E) -> Result<(EntityId, Vec<(EntityId, u32)>), FixtureError> {
        let s = 1.0f64;
        let pt = |a: f64, z: f64| Point3::new(R * a.cos(), R * a.sin(), z);
        let (x, z) = (Vector3::new(1.0, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0));
        let (vb_s, vb_0) = (t.make_vertex(pt(s, 0.0))?, t.make_vertex(pt(0.0, 0.0))?);
        let (vt_s, vt_0) = (t.make_vertex(pt(s, H))?, t.make_vertex(pt(0.0, H))?);
        let cb = t.shapes_mut()?.add_curve(CurveDef::Circle(Circle::new(Frame::from_zx(Point3::new(0.0, 0.0, 0.0), z, x)?, R)?))?;
        let ct = t.shapes_mut()?.add_curve(CurveDef::Circle(Circle::new(Frame::from_zx(Point3::new(0.0, 0.0, H), z, x)?, R)?))?;
        let cs = t.shapes_mut()?.add_curve(CurveDef::Line(Line::new(pt(s, 0.0), z)?))?;
        let carrier = |curve, lo, hi| Some(CurveCarrier { curve, range: Interval::new(lo, hi), sense: Sense::Forward });
        // Long arcs run from the seam vertex (angle s) to angle 2 pi, short ones from 0 to s.
        let b_long = t.make_edge(vb_s, vb_0, carrier(cb, s, TAU))?;
        let b_short = t.make_edge(vb_0, vb_s, carrier(cb, 0.0, s))?;
        let t_long = t.make_edge(vt_s, vt_0, carrier(ct, s, TAU))?;
        let t_short = t.make_edge(vt_0, vt_s, carrier(ct, 0.0, s))?;
        let seam = t.make_edge(vb_s, vt_s, carrier(cs, 0.0, H))?;
        let lat = t.shapes_mut()?.add_surface(SurfaceDef::Cylinder(Cylinder::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), R)?))?;
        let fwd = |edge| CoedgeSpec { edge, sense: Sense::Forward };
        let rev = |edge| CoedgeSpec { edge, sense: Sense::Reversed };
        let ring = [fwd(b_long), fwd(b_short), fwd(seam), rev(t_short), rev(t_long), rev(seam)];
        let face = t.make_face(&[&ring], Some(SurfaceCarrier { surface: lat, sense: Sense::Forward }))?;
        let line2 = |origin: (f64, f64), dir: (f64, f64), lo: f64, hi: f64| {
            PCurve::Line2(Line2 { origin: Uv::new(origin.0, origin.1), dir: Uv::new(dir.0, dir.1), range: Interval::new(lo, hi) })
        };
        let key = |edge, side| CoedgeKey { face, edge, side };
        t.set_pcurve(key(b_long, Side::Left), Some(line2((0.0, 0.0), (1.0, 0.0), s, TAU)))?;
        t.set_pcurve(key(b_short, Side::Left), Some(line2((TAU, 0.0), (1.0, 0.0), 0.0, s)))?;
        t.set_pcurve(key(seam, Side::Left), Some(line2((TAU + s, 0.0), (0.0, 1.0), 0.0, H)))?;
        t.set_pcurve(key(t_short, Side::Right), Some(line2((TAU, H), (1.0, 0.0), 0.0, s)))?;
        t.set_pcurve(key(t_long, Side::Right), Some(line2((0.0, H), (1.0, 0.0), s, TAU)))?;
        t.set_pcurve(key(seam, Side::Right), Some(line2((s, 0.0), (0.0, 1.0), 0.0, H)))?;
        Ok((face, vec![(b_long, 30), (b_short, 6), (t_long, 30), (t_short, 6), (seam, 14)]))
    }
    let mut c = CellComplex::new();
    let (face, counts) = with_op(&mut c, OpId(1), build).expect("W4 seam cylinder");
    (c, face, counts)
}

/// Mesh `face` with trimesh at the curvature size.
fn mesh(c: &CellComplex, face: EntityId, counts: &[(EntityId, u32)], exec: &dyn Executor) -> ReferenceMesh {
    let size = Uniform(chord_rule());
    let out = mesh_faces_params(&registry(), c, &[face], counts, serde_json::json!({}), exec, Some(&size)).expect("mesh");
    out.finished.mesh
}

/// Largest angular separation about the axis between two vertices of a triangle.
fn span(t: &[Point3; 3]) -> f64 {
    let th = t.map(|p| p.y.atan2(p.x));
    let mut worst = 0.0f64;
    for i in 0..3 {
        let d = (th[i] - th[(i + 1) % 3]).abs();
        worst = worst.max(d.min(TAU - d));
    }
    worst
}

/// The longest edge the refinement accepts is `2 * 0.67 * 1.06 h` (circumradius limit times its
/// reporting slack), 1.42 h; allow 1.5 h. A chord of length `c` on the circle spans
/// `2 asin(c / 2R)`.
fn span_bound(h: f64) -> f64 {
    2.0 * (0.75 * h / R).asin()
}

fn check(name: &str, case: &Case, seam_angle: f64) {
    let (c, face, counts) = case;
    let m = mesh(c, *face, counts, &Sequential);
    let h = chord_rule();
    let bound = span_bound(h);
    // The curvature rule itself: the sagitta of a chord of length h is the tolerance.
    let rule_span = 2.0 * (0.5 * h / R).asin();
    assert!((R * (1.0 - (0.5 * rule_span).cos()) - TOL).abs() < 1e-9, "chord rule");
    let (mut worst, mut worst_seam) = (0.0f64, 0.0f64);
    for t in tri_points(&m) {
        let s = span(&t);
        worst = worst.max(s);
        let on_seam = t.iter().any(|p| {
            let d = (p.y.atan2(p.x) - seam_angle).rem_euclid(TAU);
            d < 1e-9 || TAU - d < 1e-9
        });
        if on_seam {
            worst_seam = worst_seam.max(s);
        }
    }
    println!(
        "{name}: {} facets, max span {:.2} deg (seam facets {:.2}), rule {:.2}, bound {:.2}",
        m.cell_count(),
        worst.to_degrees(),
        worst_seam.to_degrees(),
        rule_span.to_degrees(),
        bound.to_degrees()
    );
    assert!(worst_seam > 0.0, "{name}: no facet touches the seam");
    assert!(worst_seam <= bound, "{name}: a facet at the seam spans {:.2} deg > {:.2}", worst_seam.to_degrees(), bound.to_degrees());
    assert!(worst <= bound, "{name}: a facet spans {:.2} deg > {:.2}", worst.to_degrees(), bound.to_degrees());
    // The mesh is still a valid, well-shaped surface.
    assert!(sm_mesh_api::validate(&m).is_empty());
    assert!(min_angle_deg(&m) >= 15.0, "{name}: min angle {}", min_angle_deg(&m));
    // Inscribed: the area is below the true 2 pi r H and above it by at most the facet-span bound.
    let (a, full) = (mesh_area(&m), TAU * R * H);
    assert!(a <= full && a >= full * (0.5 * bound).cos(), "{name}: area {a} vs {full}");
}

#[test]
fn facets_at_an_aligned_seam_respect_the_curvature_tolerance() {
    check("aligned", &aligned(), 0.0);
}

#[test]
fn facets_at_the_w4_seam_respect_the_curvature_tolerance() {
    check("w4 seam", &w4_seam(), 1.0);
}

#[test]
fn the_seam_band_mesh_is_identical_for_one_and_many_threads() {
    let bits = |m: &ReferenceMesh| -> (Vec<u64>, Vec<[usize; 3]>) {
        let xyz = (0..m.vertex_count())
            .flat_map(|v| {
                let p = m.point(v);
                [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()]
            })
            .collect();
        (xyz, tri_vertices(m))
    };
    for (c, face, counts) in [aligned(), w4_seam()] {
        let one = bits(&mesh(&c, face, &counts, &Sequential));
        for threads in [2, 4] {
            assert!(one == bits(&mesh(&c, face, &counts, &ScopedThreads(threads))), "{threads} threads differ from 1");
        }
        assert!(one == bits(&mesh(&c, face, &counts, &Sequential)), "two runs differ");
    }
}
