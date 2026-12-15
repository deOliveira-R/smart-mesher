//! Translation invariance: a face and its translate give the same mesh up to translation
//! (W6-5 TRI, variant A' of `docs/design/w6/instancing.md`).
//!
//! The guarantee tested: with a constant size field, equal edge counts and a translation `t`,
//! the triangulation of the translated face has the same connectivity (same vertex numbering,
//! same triangles) and node positions equal to the original's plus `t` to a tolerance of a few
//! units in the last place of the *absolute* coordinates (the translate's own input is rounded
//! at that level; bit-equality of the relative coordinates is not claimed).

use crate::common;

use common::*;
use proptest::prelude::*;
use sm_mesh_api::MeshRead;
use sm_mesh_api::reference::ReferenceMesh;
use sm_scheme_api::Sequential;
use sm_testkit::loops2d::{self, Region2};
use sm_testkit::strategies::config;
use sm_testkit::topo::planar_face;

fn shifted(r: &Region2, t: [f64; 2]) -> Region2 {
    let mv = |l: &[(f64, f64)]| -> Vec<(f64, f64)> { l.iter().map(|p| (p.0 + t[0], p.1 + t[1])).collect() };
    Region2 {
        name: r.name,
        outer: mv(&r.outer),
        holes: r.holes.iter().map(|h| mv(h)).collect(),
        area: r.area,
        outer_types: r.outer_types.clone(),
    }
}

fn mesh_of(r: &Region2, z: f64, h: f64, scheme: &str) -> ReferenceMesh {
    let fx = planar_face(r, z).expect("face");
    let counts = counts_for(&fx, h);
    mesh_faces(&fx.complex, &[fx.face], &counts, scheme, &Sequential).expect("mesh").finished.mesh
}

/// Same connectivity, and positions equal after removing `t`, within `tol_ulps` ulps of the
/// largest absolute coordinate. Returns the largest deviation.
fn same_up_to_translation(a: &ReferenceMesh, b: &ReferenceMesh, t: [f64; 3], tol_ulps: f64) -> Result<f64, String> {
    if a.vertex_count() != b.vertex_count() {
        return Err(format!("vertex count {} vs {}", a.vertex_count(), b.vertex_count()));
    }
    let (ta, tb) = (tri_vertices(a), tri_vertices(b));
    if ta != tb {
        return Err(format!("connectivity differs ({} vs {} triangles)", ta.len(), tb.len()));
    }
    let mut worst = 0.0f64;
    let mut big = 0.0f64;
    for i in 0..a.vertex_count() {
        let (p, q) = (a.point(i), b.point(i));
        let d = [q.x - p.x - t[0], q.y - p.y - t[1], q.z - p.z - t[2]];
        worst = worst.max(d[0].abs()).max(d[1].abs()).max(d[2].abs());
        big = big.max(q.x.abs()).max(q.y.abs()).max(q.z.abs());
    }
    let tol = tol_ulps * big.max(1.0) * f64::EPSILON;
    if worst > tol { Err(format!("position deviation {worst:e} > {tol:e}")) } else { Ok(worst) }
}

fn regions() -> Vec<(Region2, f64)> {
    vec![
        (loops2d::square(), 0.1),
        (loops2d::annulus(1.0, 3.0, 48), 0.13),
        (loops2d::annulus(0.4, 0.63, 24), 0.05),
        (loops2d::l_shape(), 0.1),
        (loops2d::rectangle_with_holes(), 0.5),
        (loops2d::circle(1.0, 64), 0.1),
    ]
}

#[test]
fn translates_give_the_same_mesh_trimesh() {
    let offsets: [[f64; 3]; 8] = [
        [0.5, 0.25, 0.0],
        [1.26, 0.0, 0.0],
        [0.37, -1.13, 0.0],
        [-1.26, -1.26, 3.0],
        [0.0, 0.0, -10.0],
        [1000.1, -999.7, 0.3],
        [100000.3, 12345.7, 0.1],
        [1.0 / 3.0, 7.0 / 9.0, 0.7],
    ];
    let mut bad = Vec::new();
    for (r, h) in regions() {
        let base = mesh_of(&r, 0.0, h, "trimesh");
        for t in offsets {
            let m = mesh_of(&shifted(&r, [t[0], t[1]]), t[2], h, "trimesh");
            if let Err(e) = same_up_to_translation(&base, &m, t, 8.0) {
                bad.push(format!("{} t={t:?}: {e}", r.name));
            }
        }
    }
    assert!(bad.is_empty(), "{} failures:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn translates_give_the_same_mesh_triadvance() {
    let offsets: [[f64; 3]; 5] = [[0.5, 0.25, 0.0], [1.26, 0.0, 0.0], [0.37, -1.13, 2.0], [1000.1, -999.7, 0.3], [100000.3, 12345.7, 0.1]];
    let mut bad = Vec::new();
    for (r, h) in regions() {
        let base = mesh_of(&r, 0.0, h, "triadvance");
        for t in offsets {
            let m = mesh_of(&shifted(&r, [t[0], t[1]]), t[2], h, "triadvance");
            if let Err(e) = same_up_to_translation(&base, &m, t, 8.0) {
                bad.push(format!("{} t={t:?}: {e}", r.name));
            }
        }
    }
    assert!(bad.is_empty(), "{} failures:\n{}", bad.len(), bad.join("\n"));
}

proptest! {
    #![proptest_config(config(24))]
    #[test]
    fn random_translates_give_the_same_mesh(
        which in 0usize..6,
        tx in -50.0f64..50.0,
        ty in -50.0f64..50.0,
        tz in -50.0f64..50.0,
    ) {
        let (r, h) = regions().swap_remove(which);
        let base = mesh_of(&r, 0.0, h, "trimesh");
        let m = mesh_of(&shifted(&r, [tx, ty]), tz, h, "trimesh");
        if let Err(e) = same_up_to_translation(&base, &m, [tx, ty, tz], 8.0) {
            prop_assert!(false, "{} t=({tx},{ty},{tz}): {e}", r.name);
        }
    }
}

// ------------------------------------------------------------------ a curved face

use core::f64::consts::TAU;
use sm_core::{Point3, Vector3};
use sm_geom_api::{Circle, CurveDef, Cylinder, Frame, Interval, Line, Line2, PCurve, SurfaceDef, Uv};
use sm_topo_api::fixtures::{FixtureError, with_op};
use sm_topo_api::{CellComplex, CoedgeKey, CoedgeSpec, CurveCarrier, OpId, Sense, Side, SurfaceCarrier, TopologyEdit};

/// The lateral face of a cylinder of radius `r` and height `h` about the z axis through `c`
/// (the fixture of `sm_topo_api::fixtures::cylinder` without caps, moved by `c`). Returns the
/// complex, the face and its three edges (bottom circle, top circle, seam).
fn cylinder_face(c: [f64; 3], r: f64, h: f64) -> Result<(CellComplex, sm_core::EntityId, [sm_core::EntityId; 3]), FixtureError> {
    let mut t = CellComplex::new();
    let (face, edges) = with_op(&mut t, OpId(1), |t| {
        let at = |z: f64| Point3::new(c[0], c[1], c[2] + z);
        let (x, zax) = (Vector3::new(1.0, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0));
        let vb = t.make_vertex(Point3::new(c[0] + r, c[1], c[2]))?;
        let vt = t.make_vertex(Point3::new(c[0] + r, c[1], c[2] + h))?;
        let cb = t.shapes_mut()?.add_curve(CurveDef::Circle(Circle::new(Frame::from_zx(at(0.0), zax, x)?, r)?))?;
        let ct = t.shapes_mut()?.add_curve(CurveDef::Circle(Circle::new(Frame::from_zx(at(h), zax, x)?, r)?))?;
        let cs = t.shapes_mut()?.add_curve(CurveDef::Line(Line::new(Point3::new(c[0] + r, c[1], c[2]), zax)?))?;
        let full = Interval::new(0.0, TAU);
        let e_bot = t.make_edge(vb, vb, Some(CurveCarrier { curve: cb, range: full, sense: Sense::Forward }))?;
        let e_top = t.make_edge(vt, vt, Some(CurveCarrier { curve: ct, range: full, sense: Sense::Forward }))?;
        let e_seam = t.make_edge(vb, vt, Some(CurveCarrier { curve: cs, range: Interval::new(0.0, h), sense: Sense::Forward }))?;
        let s_lat = t.shapes_mut()?.add_surface(SurfaceDef::Cylinder(Cylinder::new(Frame::at(at(0.0)), r)?))?;
        let lateral = [
            CoedgeSpec { edge: e_bot, sense: Sense::Forward },
            CoedgeSpec { edge: e_seam, sense: Sense::Forward },
            CoedgeSpec { edge: e_top, sense: Sense::Reversed },
            CoedgeSpec { edge: e_seam, sense: Sense::Reversed },
        ];
        let f = t.make_face(&[&lateral], Some(SurfaceCarrier { surface: s_lat, sense: Sense::Forward }))?;
        let line2 = |o: (f64, f64), d: (f64, f64), range: Interval| {
            PCurve::Line2(Line2 { origin: Uv::new(o.0, o.1), dir: Uv::new(d.0, d.1), range })
        };
        let key = |edge, side| CoedgeKey { face: f, edge, side };
        t.set_pcurve(key(e_bot, Side::Left), Some(line2((0.0, 0.0), (1.0, 0.0), full)))?;
        t.set_pcurve(key(e_seam, Side::Left), Some(line2((TAU, 0.0), (0.0, 1.0), Interval::new(0.0, h))))?;
        t.set_pcurve(key(e_top, Side::Right), Some(line2((0.0, h), (1.0, 0.0), full)))?;
        t.set_pcurve(key(e_seam, Side::Right), Some(line2((0.0, 0.0), (0.0, 1.0), Interval::new(0.0, h))))?;
        Ok((f, [e_bot, e_top, e_seam]))
    })?;
    Ok((t, face, edges))
}

fn cylinder_mesh(c: [f64; 3], scheme: &str) -> ReferenceMesh {
    let (t, face, e) = cylinder_face(c, 0.41, 1.3).expect("cylinder face");
    let counts = vec![(e[0], 24u32), (e[1], 24), (e[2], 6)];
    mesh_faces(&t, &[face], &counts, scheme, &Sequential).expect("mesh").finished.mesh
}

/// A cylinder face is not planar: its relative lift is `S(uv) - S(uv0)` with the rounding of
/// the absolute evaluation, and the chart is snapped as for planes. The guarantee tested is the
/// same (equal connectivity, positions within a few ulps of the absolute coordinates).
#[test]
fn translated_cylinder_faces_give_the_same_mesh() {
    let mut bad = Vec::new();
    for scheme in ["trimesh", "triadvance"] {
        let base = cylinder_mesh([0.0; 3], scheme);
        for t in [[1.26, 0.0, 0.0], [0.37, -1.13, 2.0], [-1.26, 1.26, -10.0], [1000.1, -999.7, 0.3], [100000.3, 12345.7, 0.1]] {
            let m = cylinder_mesh(t, scheme);
            if let Err(e) = same_up_to_translation(&base, &m, t, 16.0) {
                bad.push(format!("{scheme} t={t:?}: {e}"));
            }
        }
    }
    assert!(bad.is_empty(), "{} failures:\n{}", bad.len(), bad.join("\n"));
}

proptest! {
    #![proptest_config(config(16))]
    #[test]
    fn random_translates_of_a_cylinder_face_give_the_same_mesh(tx in -20.0f64..20.0, ty in -20.0f64..20.0, tz in -20.0f64..20.0) {
        let base = cylinder_mesh([0.0; 3], "trimesh");
        let m = cylinder_mesh([tx, ty, tz], "trimesh");
        if let Err(e) = same_up_to_translation(&base, &m, [tx, ty, tz], 16.0) {
            prop_assert!(false, "t=({tx},{ty},{tz}): {e}");
        }
    }
}
