//! W5-MESH-TRI: STEP-imported sphere, cone, frustum and torus faces (seam and pole coedges
//! without pcurves, apex or pole on the boundary or not at all).

use crate::common;

use common::*;
use core::f64::consts::PI;
use sm_cadio::{ReadOptions, RealizeOptions, read_step, realize};
use sm_core::{EntityId, Point3};
use sm_mesh_api::reference::ReferenceMesh;
use sm_mesh_api::{MeshRead, geometry_hash, topology_hash, validate};
use sm_scheme_api::{ConstantSize, Executor, FailureKind, SchemeError, ScopedThreads, Sequential, SizeField};
use sm_topo_api::{CellComplex, OpId, TopologyEdit, TopologyView};

fn load(bytes: &[u8]) -> (CellComplex, Vec<EntityId>) {
    let m = read_step(bytes, &ReadOptions::default()).expect("read_step");
    let mut c = CellComplex::new();
    c.begin_op(OpId(1)).expect("begin");
    let r = realize(&m, &mut c, &RealizeOptions::default()).expect("realize");
    c.end_op().expect("end");
    (c, r.faces)
}

fn fixture(name: &str) -> Vec<u8> {
    match name {
        "frustum" => std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../sm-cadio/tests/data/frustum_r2_r1_h3.stp")).expect("frustum"),
        n => sm_testkit::step::ALL.iter().find(|f| f.name == n).expect("fixture").bytes.to_vec(),
    }
}

fn mesh(c: &CellComplex, face: EntityId, h: f64, exec: &dyn Executor) -> Result<sm_scheme_api::Meshed<ReferenceMesh>, String> {
    mesh_faces_with(&registry(), c, &[face], &[], "trimesh", exec, Some(&ConstantSize(h) as &dyn SizeField))
}

/// Largest angular span about the z axis over all triangles.
fn max_span(m: &ReferenceMesh) -> f64 {
    let mut worst = 0.0f64;
    for t in tri_points(m) {
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            if (a.x * a.x + a.y * a.y) < 1e-24 || (b.x * b.x + b.y * b.y) < 1e-24 {
                continue;
            }
            let mut d = (a.y.atan2(a.x) - b.y.atan2(b.x)).abs();
            if d > PI {
                d = 2.0 * PI - d;
            }
            worst = worst.max(d);
        }
    }
    worst
}

/// Triangles that hold the vertex at `p`, and how many vertices sit within 1e-9 of `p`.
fn at_point(m: &ReferenceMesh, p: Point3) -> (usize, usize) {
    let near: Vec<usize> = (0..m.vertex_count()).filter(|&v| (m.point(v) - p).norm() <= 1e-9).collect();
    let tris = tri_vertices(m).iter().filter(|t| t.iter().any(|v| near.contains(v))).count();
    (near.len(), tris)
}

fn common_checks(m: &ReferenceMesh, what: &str) -> f64 {
    assert!(validate(m).is_empty(), "{what}: {:?}", validate(m));
    let ang = min_angle_deg(m);
    assert!(ang >= 12.0, "{what}: min angle {ang}");
    for t in tri_vertices(m) {
        assert!(t[0] != t[1] && t[1] != t[2] && t[0] != t[2], "{what}: repeated node");
    }
    ang
}

#[test]
fn sphere_r3_triangulates_with_single_pole_nodes() {
    let (c, faces) = load(&fixture("sphere_r3"));
    let exact = 4.0 * PI * 9.0;
    for h in [1.0, 0.5, 0.25] {
        let out = mesh(&c, faces[0], h, &Sequential).unwrap_or_else(|e| panic!("h = {h}: {e}"));
        let m = &out.finished.mesh;
        let ang = common_checks(m, "sphere");
        assert_eq!(euler(m), 2);
        assert!(edge_use(m).values().all(|&n| n == 2), "closed surface");
        // Nodes on the sphere to 1e-12; one node at each pole, six triangles around it.
        let off = (0..m.vertex_count())
            .map(|v| {
                ({
                    let p = m.point(v);
                    (p.x * p.x + p.y * p.y + p.z * p.z).sqrt()
                } - 3.0)
                    .abs()
            })
            .fold(0.0, f64::max);
        assert!(off <= 1e-12, "off surface by {off}");
        for z in [-3.0, 3.0] {
            assert_eq!(at_point(m, Point3::new(0.0, 0.0, z)), (1, 6), "pole z = {z}");
        }
        // Outward orientation.
        for t in tri_points(m) {
            let n = (t[1] - t[0]).cross(t[2] - t[0]);
            let c3 = sm_core::Vector3::new(t[0].x + t[1].x + t[2].x, t[0].y + t[1].y + t[2].y, t[0].z + t[1].z + t[2].z);
            assert!(n.dot(c3) > 0.0);
        }
        // Inscribed: area below the sphere's and above it by the circumradius bound.
        let a = mesh_area(m);
        let rmax = tri_points(m).iter().map(circumradius).fold(0.0, f64::max);
        let lo = exact * (1.0 - (rmax / 3.0).powi(2));
        println!("sphere h={h}: N={} min angle {ang:.2} area {a:.5} in [{lo:.5}, {exact:.5}]", m.cell_count());
        assert!(a <= exact * (1.0 + 1e-12) && a >= lo, "{a} not in [{lo}, {exact}]");
    }
}

fn carrier_distance(topo: &CellComplex, face: EntityId, p: Point3) -> f64 {
    match topo.carrier(face) {
        sm_topo_api::Carrier::Surface(sc) => {
            topo.shapes().surface(sc.surface).expect("surface").project(p, None).expect("project").distance
        }
        _ => panic!("no surface carrier"),
    }
}

/// Distance of a point from the cone with axis z through radius `r0` at `z = 0` and `r1` at `z = h`.
fn cone_residual(p: Point3, r0: f64, r1: f64, h: f64) -> f64 {
    let rho = p.x.hypot(p.y);
    let slope = (r1 - r0) / h;
    (rho - (r0 + slope * p.z)).abs() / (1.0 + slope * slope).sqrt()
}

fn lateral_checks(name: &str, fx: &str, face_ix: usize, (r0, r1, h): (f64, f64, f64), exact: f64, apex: Option<Point3>) {
    let (c, faces) = load(&fixture(fx));
    for hs in [1.0, 0.5, 0.25] {
        let out = mesh(&c, faces[face_ix], hs, &Sequential).unwrap_or_else(|e| panic!("{name} h = {hs}: {e}"));
        let m = &out.finished.mesh;
        let ang = common_checks(m, name);
        // Nodes the face creates lie on the carrier surface to 1e-12. Boundary nodes (base and top
        // circles, the seam generator, the apex) come from the STEP edge curves and vertices,
        // which carry 12 digits (the half-angle is off by 4e-13 rad: 2.8e-12 at the apex), so
        // they are checked to 1e-11.
        let dist = |v: usize| carrier_distance(&c, faces[face_ix], m.point(v));
        let on_boundary = |v: usize| {
            let p = m.point(v);
            p.z.abs() < 1e-9 || (p.z - h).abs() < 1e-9 || (p.y.abs() < 1e-9 && p.x > 0.0)
        };
        let inner = (0..m.vertex_count()).filter(|&v| !on_boundary(v)).map(dist).fold(0.0, f64::max);
        let bound = (0..m.vertex_count()).filter(|&v| on_boundary(v)).map(dist).fold(0.0, f64::max);
        assert!(inner <= 1e-12, "{name}: face nodes off the carrier surface by {inner}");
        assert!(bound <= 1e-11, "{name}: boundary nodes off the carrier surface by {bound}");
        let ideal = (0..m.vertex_count()).map(|v| cone_residual(m.point(v), r0, r1, h)).fold(0.0, f64::max);
        assert!(ideal <= 1e-11, "{name}: off the ideal cone by {ideal}");
        if let Some(p) = apex {
            assert_eq!(at_point(m, p), (1, 6), "{name}: apex node");
            assert_eq!(euler(m), 1, "{name}: disc");
        } else {
            assert_eq!(euler(m), 0, "{name}: annulus");
        }
        // Outward orientation (away from the axis).
        for t in tri_points(m) {
            let n = (t[1] - t[0]).cross(t[2] - t[0]);
            let c3 = sm_core::Vector3::new(t[0].x + t[1].x + t[2].x, t[0].y + t[1].y + t[2].y, 0.0);
            assert!(n.dot(c3) > 0.0, "{name}: inward triangle");
        }
        // Inscribed triangles: below the exact area, above it by cos(span / 2).
        let a = mesh_area(m);
        let lo = exact * (max_span(m) / 2.0).cos();
        println!("{name} h={hs}: N={} min angle {ang:.2} area {a:.6} in [{lo:.6}, {exact:.6}]", m.cell_count());
        assert!(a <= exact * (1.0 + 1e-12) && a >= lo, "{name}: {a} not in [{lo}, {exact}]");
    }
}

#[test]
fn cone_r2_h3_lateral_face_triangulates_with_a_single_apex_node() {
    let exact = PI * 2.0 * 13.0f64.sqrt();
    lateral_checks("cone", "cone_r2_h3", 0, (2.0, 0.0, 3.0), exact, Some(Point3::new(0.0, 0.0, 3.0)));
}

#[test]
fn frustum_lateral_face_is_not_refused_as_apex() {
    let exact = PI * (2.0 + 1.0) * (9.0f64 + 1.0).sqrt();
    lateral_checks("frustum", "frustum", 2, (2.0, 1.0, 3.0), exact, None);
}

#[test]
fn torus_at_default_size_meshes_or_names_the_face_and_a_remedy() {
    let (c, faces) = load(&fixture("torus_R5_r1"));
    // No size and no counts: every closed edge gets one interval.
    let err =
        mesh_faces_with(&registry(), &c, &[faces[0]], &[], "trimesh", &Sequential, None).map(|_| ()).expect_err("one interval per edge");
    assert!(!err.contains("boundary has zero length"), "{err}");
    assert!(err.contains("TopoFace") && err.contains("intervals") && err.contains("size"), "{err}");
    // With a size it meshes, closed (Euler 0), inscribed.
    let exact = 4.0 * PI * PI * 5.0;
    for h in [1.0, 0.5] {
        let out = mesh(&c, faces[0], h, &Sequential).expect("torus");
        let m = &out.finished.mesh;
        let ang = common_checks(m, "torus");
        assert_eq!(euler(m), 0);
        let a = mesh_area(m);
        println!("torus h={h}: N={} min angle {ang:.2} area {a:.5} vs {exact:.5}", m.cell_count());
        assert!(a <= exact && a >= 0.9 * exact);
    }
}

#[test]
fn a_sphere_with_one_seam_interval_is_unsupported_with_a_remedy() {
    // One seam interval leaves no room for the pole ring: Unsupported, naming the remedy.
    let (c, faces) = load(&fixture("sphere_r3"));
    let r = generate_only(&registry(), &c, &faces[..1], &[], serde_json::json!({}));
    match r.map(|_| ()).expect_err("one interval on the seam") {
        SchemeError::Generate(gf) => {
            assert_eq!(gf.kind, FailureKind::Unsupported, "{}", gf.reason);
            assert!(gf.reason.contains("intervals"), "{}", gf.reason);
        }
        other => panic!("{other:?}"),
    }
}

fn hashes(threads: usize) -> Vec<(u64, u64)> {
    let exec: Box<dyn Executor> = if threads == 1 { Box::new(Sequential) } else { Box::new(ScopedThreads(threads)) };
    let mut out = Vec::new();
    for (fx, ix) in [("sphere_r3", 0usize), ("cone_r2_h3", 0), ("cone_r2_h3", 1), ("frustum", 2), ("torus_R5_r1", 0)] {
        let (c, faces) = load(&fixture(fx));
        let o = mesh(&c, faces[ix], 0.5, exec.as_ref()).expect("mesh");
        out.push((topology_hash(&o.finished.mesh), geometry_hash(&o.finished.mesh)));
    }
    out
}

#[test]
fn pole_and_apex_meshes_are_deterministic_across_runs_and_threads() {
    let base = hashes(1);
    assert_eq!(base, hashes(1));
    assert_eq!(base, hashes(4));
}

#[test]
fn analytic_cone_fixture_pole_fan_does_not_fold_at_the_seam_copy() {
    // Regression: the fold gate used the chart position of the seam node's other copy (u + 2 pi),
    // which flips the face normal of the first and last fan triangle on a cone.
    use sm_topo_api::fixtures::{cone, with_op};
    for n in [8u32, 12, 24] {
        let mut c = CellComplex::new();
        let ids = with_op(&mut c, OpId(1), |t| cone(t, 2.0, 3.0)).unwrap();
        let counts = vec![(ids.edges[0], 2 * n), (ids.edges[1], n)];
        let out = mesh_faces(&c, &[ids.faces[0]], &counts, "trimesh", &Sequential).unwrap_or_else(|e| panic!("n = {n}: {e}"));
        let m = &out.finished.mesh;
        assert!(validate(m).is_empty());
        assert_eq!(at_point(m, Point3::new(0.0, 0.0, 3.0)), (1, 6), "n = {n}");
        let off = (0..m.vertex_count()).map(|v| cone_residual(m.point(v), 2.0, 0.0, 3.0)).fold(0.0, f64::max);
        assert!(off <= 1e-12, "n = {n}: {off}");
        assert!(min_angle_deg(m) >= 12.0, "n = {n}");
    }
}
