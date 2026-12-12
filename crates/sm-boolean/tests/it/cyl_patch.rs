//! W5 INT-CYL-PATCH: a cylinder tool whose cut curve does not wrap around its axis (a patch).

use crate::common;

use common::rig::*;
use common::volume_of;
use core::f64::consts::PI;
use proptest::prelude::*;
use sm_boolean::{CutTool, WebcutOptions, WebcutOutcome, webcut};
use sm_core::{EntityId, Point3, Vector3};
use sm_geom_api::{Cylinder, Frame, SurfaceDef};
use sm_topo_api::TopologyView;

fn frame(o: [f64; 3], z: [f64; 3]) -> Frame {
    Frame::from_z(Point3::new(o[0], o[1], o[2]), Vector3::new(z[0], z[1], z[2])).unwrap()
}

fn cyl(o: [f64; 3], z: [f64; 3], r: f64) -> SurfaceDef {
    SurfaceDef::Cylinder(Cylinder::new(frame(o, z), r).unwrap())
}

struct Cut {
    inside: f64,
    outside: f64,
    shared: usize,
    out: WebcutOutcome,
    counts: [usize; 5],
    /// Volume of every piece, in the order of `out.volumes`.
    pieces: Vec<f64>,
}

fn vol(t: &dyn TopologyView, bs: &[EntityId]) -> f64 {
    bs.iter().map(|&b| t.boundary(b).iter().map(|e| volume_of(t, e.cell)).sum::<f64>()).sum()
}

/// Cut the body by `def` and check validity.
fn cut_body(r: &Rig, body: EntityId, def: SurfaceDef) -> Result<Cut, String> {
    let (host, out) = r.lib(|t| webcut(t, &[body], &CutTool::Surface { surface: def, window: None }, &WebcutOptions::default()))?;
    let t: &dyn TopologyView = &*host;
    assert!(sm_topo_api::validate(t).is_empty(), "validate: {:?}", sm_topo_api::validate(t));
    assert!(sm_topo_api::validate_geometry(t).is_empty(), "geometry: {:?}", sm_topo_api::validate_geometry(t));
    let faces_of = |bs: &[EntityId]| -> std::collections::BTreeSet<EntityId> {
        bs.iter().flat_map(|&b| t.boundary(b).iter().flat_map(|e| t.volume_faces(e.cell).to_vec()).collect::<Vec<_>>()).collect()
    };
    let shared = faces_of(&out.negative).intersection(&faces_of(&out.positive)).count();
    let pieces = out.volumes.iter().map(|&v| volume_of(t, v)).collect();
    Ok(Cut { inside: vol(t, &out.negative), outside: vol(t, &out.positive), shared, counts: common::counts(t), pieces, out })
}

fn cut_brick(size: [f64; 3], c: [f64; 3], def: SurfaceDef) -> Result<Cut, String> {
    let mut r = Rig::cc();
    let b = r.brick(size, c);
    cut_body(&r, b.body, def)
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol * b.abs().max(1.0), "{what}: {a} vs {b}");
}

/// Acceptance 1: a quarter disc patch.
#[test]
fn quarter_disc_patch() {
    let k = cut_brick([2.0; 3], [1.0; 3], cyl([0.0; 3], [0.0, 0.0, 1.0], 1.5)).unwrap();
    close(k.inside, 2.0 * PI * 1.5 * 1.5 / 4.0, 1e-9, "inside");
    close(k.inside + k.outside, 8.0, 1e-9, "sum");
    assert_eq!(k.shared, 1);
    assert_eq!(k.out.negative.len(), 1);
    assert_eq!(k.out.positive.len(), 1);
}

/// Area of a disc (radius `r`) cut to the strip `|x| <= d`.
fn disc_in_strip(r: f64, d: f64) -> f64 {
    let seg = r * r * (d / r).acos() - d * (r * r - d * d).sqrt();
    PI * r * r - 2.0 * seg
}

/// A slab crossed by the tool on two opposite sides: two patches, and the outside splits in two
/// volumes. `frame_x` turns the tool's x reference (the seam).
fn two_walls(frame_x: Option<[f64; 3]>) -> Cut {
    let f = match frame_x {
        Some(x) => Frame::from_zx(Point3::new(0.0, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0), Vector3::new(x[0], x[1], x[2])).unwrap(),
        None => frame([0.0; 3], [0.0, 0.0, 1.0]),
    };
    cut_brick([2.0, 10.0, 2.0], [0.0, 0.0, 1.0], SurfaceDef::Cylinder(Cylinder::new(f, 1.2).unwrap())).unwrap()
}

#[test]
fn two_opposite_walls() {
    let k = two_walls(None);
    close(k.inside, 2.0 * disc_in_strip(1.2, 1.0), 1e-9, "inside");
    close(k.inside + k.outside, 40.0, 1e-9, "sum");
    assert_eq!(k.out.negative.len(), 1);
    assert_eq!(k.out.positive.len(), 2);
    assert_eq!(k.out.cut_faces.len(), 2, "one cap per patch");
    assert_eq!(k.shared, 2);
}

/// The axis tilted 30 degrees from z, cut by the wall x = 0: the section at height z is an
/// ellipse (a = r / cos, b = r) centred at x = z tan; the volume is a one-dimensional integral.
#[test]
fn tilted_thirty_degrees() {
    let th = 30f64.to_radians();
    let r = 1.0;
    let k = cut_brick([3.0, 6.0, 1.0], [1.5, 0.0, 0.5], cyl([0.0; 3], [th.sin(), 0.0, th.cos()], r)).unwrap();
    let a = r / th.cos();
    let sec = |z: f64| {
        let c = -(z * th.tan() / a).clamp(-1.0, 1.0);
        a * r * (c.acos() - c * (1.0 - c * c).sqrt())
    };
    let n = 2000;
    let h = 1.0 / n as f64;
    let mut sum = sec(0.0) + sec(1.0);
    for i in 1..n {
        sum += sec(i as f64 * h) * if i % 2 == 1 { 4.0 } else { 2.0 };
    }
    close(k.inside, sum * h / 3.0, 1e-9, "inside");
    close(k.inside + k.outside, 18.0, 1e-9, "sum");
    assert_eq!(k.shared, 1);
}

/// The seam of the tool falls inside the patch (x reference at 45 degrees).
#[test]
fn patch_across_the_seam() {
    let f = Frame::from_zx(Point3::new(0.0, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0), Vector3::new(1.0, 1.0, 0.0)).unwrap();
    let k = cut_brick([2.0; 3], [1.0; 3], SurfaceDef::Cylinder(Cylinder::new(f, 1.5).unwrap())).unwrap();
    close(k.inside, 2.0 * PI * 1.5 * 1.5 / 4.0, 1e-9, "inside");
    close(k.inside + k.outside, 8.0, 1e-9, "sum");
    assert_eq!(k.shared, 1);
}

proptest! {
    #![proptest_config(sm_testkit::strategies::config(16))]

    /// Turning the tool's x reference changes the seam, not the pieces.
    #[test]
    fn rotating_the_tool_frame_changes_nothing(a in 0.0f64..core::f64::consts::TAU) {
        let base = two_walls(None);
        let k = two_walls(Some([a.cos(), a.sin(), 0.0]));
        prop_assert_eq!(k.counts, base.counts);
        prop_assert_eq!(k.pieces.len(), base.pieces.len());
        for (p, q) in k.pieces.iter().zip(&base.pieces) {
            prop_assert!((p - q).abs() <= 1e-12 * q.abs(), "{} vs {}", p, q);
        }
    }
}

/// Cut a brick at `c` by `tools` in order (each applies to every body so far); return the
/// volumes of the pieces, sorted, after checking validity.
fn cut_sequence(size: [f64; 3], c: [f64; 3], tools: &[CutTool]) -> Result<Vec<f64>, String> {
    let mut r = Rig::cc();
    let b = r.brick(size, c);
    let (host, bodies) = r.lib(|t| {
        let mut bodies = vec![b.body];
        for tool in tools {
            // One body per call, as `sm-csgbrep`'s partition does.
            let mut next = Vec::new();
            for &b in &bodies {
                let out = webcut(t, &[b], tool, &WebcutOptions::default())?;
                next.extend(out.negative.iter().chain(&out.positive).copied());
            }
            bodies = next;
        }
        Ok(bodies)
    })?;
    let t: &dyn TopologyView = &*host;
    assert!(sm_topo_api::validate(t).is_empty(), "validate: {:?}", sm_topo_api::validate(t));
    assert!(sm_topo_api::validate_geometry(t).is_empty(), "geometry: {:?}", sm_topo_api::validate_geometry(t));
    let mut v: Vec<f64> = bodies.iter().map(|&b| vol(t, &[b])).collect();
    v.sort_by(f64::total_cmp);
    Ok(v)
}

fn plane(o: [f64; 3], n: [f64; 3]) -> CutTool {
    CutTool::Plane { origin: Point3::new(o[0], o[1], o[2]), normal: Vector3::new(n[0], n[1], n[2]) }
}

/// The csgbrep tool: the deck cylinder with its x reference turned by 1 rad (`SEAM_TURN`).
fn turned(o: [f64; 3], r: f64) -> CutTool {
    let f = Frame::from_zx(Point3::new(o[0], o[1], o[2]), Vector3::new(0.0, 0.0, 1.0), Vector3::new(1f64.cos(), 1f64.sin(), 0.0)).unwrap();
    CutTool::Surface { surface: SurfaceDef::Cylinder(Cylinder::new(f, r).unwrap()), window: None }
}

/// Reduced repro of the `vtb-startr-openmc` failure (surface 37, r = 34.321875, z in
/// [-2.54, 92.787]): the planes cut the bounds box first, so the cylinder meets quadrants and a
/// slab, where its cut curve is an arc that does not close around the axis.
#[test]
fn startr_outer_cylinder_after_plane_cuts() {
    let (r, z0, z1) = (34.321875, -2.54, 92.787);
    let h = z1 - z0;
    let size = [70.0, 70.0, h];
    let c = [0.0, 0.0, 0.5 * (z0 + z1)];
    let box_vol = 70.0 * 70.0 * h;
    // Quadrants: four quarter discs inside, four corner pieces outside.
    let v = cut_sequence(size, c, &[plane([0.0; 3], [1.0, 0.0, 0.0]), plane([0.0; 3], [0.0, 1.0, 0.0]), turned([0.0; 3], r)]).unwrap();
    assert_eq!(v.len(), 8);
    close(v.iter().sum::<f64>(), box_vol, 1e-9, "quadrants sum");
    let quarter = PI * r * r * h / 4.0;
    assert_eq!(v.iter().filter(|&&x| (x - quarter).abs() < 1e-9 * quarter).count(), 4, "pieces {v:?}");
    // Slab |x| <= 10: the disc cut to the strip, in one piece.
    let tools = [plane([-10.0, 0.0, 0.0], [1.0, 0.0, 0.0]), plane([10.0, 0.0, 0.0], [1.0, 0.0, 0.0]), turned([0.0; 3], r)];
    let v = cut_sequence(size, c, &tools).unwrap();
    close(v.iter().sum::<f64>(), box_vol, 1e-9, "slab sum");
    let mid = disc_in_strip(r, 10.0) * h;
    assert_eq!(v.iter().filter(|&&x| (x - mid).abs() < 1e-9 * mid).count(), 1, "pieces {v:?}");
}

/// Probe for INT-CODES: deck surfaces 18 and 33 of `vtb-startr-openmc` touch along a line (to
/// about 2e-15). Both cylinders wrap; the kernel splits the brick in three.
#[test]
fn startr_tangent_cylinders() {
    let (r1, r2) = (14.12875, 7.064375);
    let e = cut_sequence([60.0, 60.0, 1.0], [0.0, 0.0, 0.5], &[turned([0.0; 3], r1), turned([0.0, 21.193125, 0.0], r2)]).unwrap_err();
    // Measured (W5 a1): a typed refusal, never a wrong mesh; the code for INT-CODES is the
    // tangent-surfaces one. Expected volumes if it ever imports: pi r1^2, pi r2^2, 3600 - both.
    assert!(e.contains("tangent contact"), "{e}");
}

/// A cylinder that crosses a brick near a plane cut: the second piece meets curves that already
/// run along the shared face (the first piece was cut first). Either side of the plane, either
/// order of the pieces.
#[test]
fn second_piece_reuses_the_cut_along_the_shared_face() {
    let r = 2.5;
    for (x0, nx) in [(-1.0, 1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
        let v = cut_sequence([6.0, 6.0, 2.0], [0.0, 0.0, 1.0], &[plane([x0, 0.0, 0.0], [nx, 0.0, 0.0]), turned([0.0; 3], r)])
            .unwrap_or_else(|e| panic!("x0 {x0} n {nx}: {e}"));
        close(v.iter().sum::<f64>(), 72.0, 1e-9, "sum");
        // Inside the cylinder: the disc cut by the plane, in two pieces; outside: two pieces.
        assert_eq!(v.len(), 4, "pieces {v:?}");
        let d = x0.abs();
        let seg = r * r * (d / r).acos() - d * (r * r - d * d).sqrt(); // the smaller part of the disc
        let small = seg * 2.0;
        assert!(v.iter().any(|&x| (x - small).abs() < 1e-9 * small), "pieces {v:?} want {small}");
    }
}

/// A hole in a cap: the cylinder pierces a spherical cavity, whose wall is a closed loop on the
/// cylinder inside the wrapping cap.
#[test]
fn cavity_makes_a_hole_in_the_cap() {
    use sm_boolean::ops::Subtract;
    let mut r = Rig::cc();
    let b = r.brick([6.0; 3], [0.0; 3]);
    let s = r.sphere(1.0, [0.0; 3]);
    let d = r.run(&Subtract { targets: vec![b.body], tools: vec![s.body], keep: None, regularize: None, tol: None }).unwrap();
    let body = d.outputs["bodies"][0];
    let (rad, off) = (0.5, 0.8);
    let k = cut_body(&r, body, cyl([off, 0.0, 0.0], [0.0, 0.0, 1.0], rad)).unwrap();
    // The ball inside the tube: the lens of the section disc and the cylinder disc, integrated.
    let lens = |z: f64| {
        let s = 1.0 - z * z;
        if s <= 0.0 {
            return 0.0;
        }
        let (r1, r2, dd) = (s.sqrt(), rad, off);
        if dd >= r1 + r2 {
            0.0
        } else if dd <= (r1 - r2).abs() {
            PI * r1.min(r2).powi(2)
        } else {
            let a1 = ((dd * dd + r1 * r1 - r2 * r2) / (2.0 * dd * r1)).acos();
            let a2 = ((dd * dd + r2 * r2 - r1 * r1) / (2.0 * dd * r2)).acos();
            r1 * r1 * a1 + r2 * r2 * a2 - 0.5 * ((-dd + r1 + r2) * (dd + r1 - r2) * (dd - r1 + r2) * (dd + r1 + r2)).sqrt()
        }
    };
    // Gauss-Legendre-free: composite Simpson on [-1, 1] (the integrand has square-root ends).
    let n = 200_000;
    let h = 2.0 / n as f64;
    let mut sum = lens(-1.0) + lens(1.0);
    for i in 1..n {
        sum += lens(-1.0 + i as f64 * h) * if i % 2 == 1 { 4.0 } else { 2.0 };
    }
    let ball_in_tube = sum * h / 3.0;
    let want = PI * rad * rad * 6.0 - ball_in_tube;
    close(k.inside, want, 1e-6, "inside (the cavity quadrature is the limit)");
    close(k.inside + k.outside, 216.0 - 4.0 / 3.0 * PI, 1e-7, "sum (sphere quadrature)");
    assert_eq!(k.out.cut_faces.len(), 1, "one cap with a hole");
}

/// Two runs give bit-identical volumes and counts (CI also runs this with `RAYON_NUM_THREADS=1`).
#[test]
fn deterministic() {
    let run = || {
        let k = two_walls(Some([0.3, 0.9, 0.0]));
        let mut h = 0xcbf29ce484222325u64;
        for p in k.pieces.iter().chain([&k.inside, &k.outside]) {
            h = (h ^ p.to_bits()).wrapping_mul(0x100000001b3);
        }
        (h, k.counts)
    };
    assert_eq!(run(), run());
}
