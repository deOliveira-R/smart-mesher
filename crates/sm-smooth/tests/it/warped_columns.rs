//! W6-13 AUDIT (3): `sm-smooth` on a mesh whose side quads are warped (ruling F24, consumer `sm-smooth` of
//! `twist-criterion.md` A.d: `prep.rs` protects the faces that start planar within `PLANAR_TOL` and leaves every other
//! polygon face free).
//!
//! Two meshes on the same lattice 4 x 4 x 4 whose interior columns are shifted in x and y by an amount that varies with the
//! height and with the column, so the quads between columns twist (bilinear, not planar), the boundary stays planar and no
//! cell folds:
//! - the HEX lattice itself. This test was written while hex quads stayed under the planarity rule (ruling F24 item 9);
//!   since the W6-13 combine merged the hex Jacobian test, `sound` reads hex quads as information too. The test asserts no
//!   criterion verdict: it only shows that the smoother never adds a fan or volume finding and protects the faces that were
//!   planar;
//! - the WEDGE lattice (`wedge_twisted_columns`): every hex split into two prisms. This is the mesh the criterion `sound`
//!   accepts (planarity is information on wedge quads). Wedges take their own shape-specific metric and guard path
//!   (`kernel.rs` `eval(.., shape, ..)`, `cell_ok` on the scaled Jacobian and the volume), which the hex test never reaches.

use crate::common;

use common::*;
use sm_core::{EntityId, EntityKind};
use sm_mesh_api::reference::ReferenceBuilder;
use sm_mesh_api::reference::ReferenceMesh;
use sm_mesh_api::{
    CellIx, CellShape, Classification, FaceIx, GeomTol, MeshBuild, MeshEntity, MeshEntityKind, MeshEntityRef, MeshRead, SerialAlloc,
    VertexIx, ViolationCode, cell_volume, validate_geometry,
};
use sm_smooth::{Method, Schedule};
use sm_testkit::lattice;

/// Largest vertex distance from the vertex-mean plane over `sqrt(area)`: the validator's measure, from its definition.
fn nonplanarity(m: &dyn MeshRead, f: FaceIx) -> f64 {
    let l: Vec<[f64; 3]> = m
        .face_vertices(f)
        .iter()
        .map(|v| {
            let p = m.point(v.get());
            [p.x, p.y, p.z]
        })
        .collect();
    let n = l.len();
    if n < 4 {
        return 0.0;
    }
    let ap = l.iter().fold([0.0; 3], |a, p| [a[0] + p[0] / n as f64, a[1] + p[1] / n as f64, a[2] + p[2] / n as f64]);
    let mut a = [0.0; 3];
    for i in 0..n {
        let (u, w) = (l[i], l[(i + 1) % n]);
        let (u, w) = ([u[0] - ap[0], u[1] - ap[1], u[2] - ap[2]], [w[0] - ap[0], w[1] - ap[1], w[2] - ap[2]]);
        a[0] += 0.5 * (u[1] * w[2] - u[2] * w[1]);
        a[1] += 0.5 * (u[2] * w[0] - u[0] * w[2]);
        a[2] += 0.5 * (u[0] * w[1] - u[1] * w[0]);
    }
    let len = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    let dev = l.iter().map(|p| (((p[0] - ap[0]) * a[0] + (p[1] - ap[1]) * a[1] + (p[2] - ap[2]) * a[2]) / len).abs()).fold(0.0, f64::max);
    dev / len.sqrt()
}

/// Interior columns shifted by a column- and height-dependent amount (boundary nodes and the top and bottom layers stay).
fn twisted_columns() -> lattice::LatticeFixture {
    let mut f = lattice::hex([4, 4, 4], [4.0, 4.0, 4.0]).expect("hex");
    let mut pts = pts_of(&f.mesh);
    for p in pts.iter_mut() {
        let (i, j, k) = (p[0].round() as i64, p[1].round() as i64, p[2].round() as i64);
        if (1..=3).contains(&i) && (1..=3).contains(&j) && (1..=3).contains(&k) {
            let s = (std::f64::consts::PI * k as f64 / 4.0).sin();
            p[0] += 0.07 * s * ((0.9 * i as f64 + 1.3 * j as f64).sin());
            p[1] += 0.07 * s * ((1.7 * i as f64 - 0.6 * j as f64).cos());
        }
    }
    set_points(&mut f.mesh, &pts);
    f
}

fn findings(m: &ReferenceMesh) -> (Vec<FaceIx>, Vec<ViolationCode>) {
    let v = validate_geometry(m, &GeomTol::default());
    let planar = v
        .iter()
        .filter(|x| x.code == ViolationCode::GeomPlanar)
        .filter_map(|x| match x.entity {
            Some(MeshEntity::Face(f)) => Some(f),
            _ => None,
        })
        .collect();
    (planar, v.iter().filter(|x| x.code != ViolationCode::GeomPlanar).map(|x| x.code).collect())
}

fn worst(m: &dyn MeshRead) -> f64 {
    (0..m.face_count()).map(|f| nonplanarity(m, FaceIx::new(f))).fold(0.0, f64::max)
}

/// HEX lattice (not sound under F24 item 9: its quads stay under the planarity rule). Smoothing succeeds under every method and
/// schedule, adds no fan or volume finding (no `GeomVolume`, `GeomSideTet`, `GeomNormal`; only the `geom.planar` findings the
/// fixture started with remain possible), keeps every face that was planar planar, and reports how the worst warp moves (the
/// faces that started warped are free: the protection is only for faces that started planar, so no bound is asserted).
#[test]
fn smoothing_a_hex_lattice_with_warped_quads_adds_no_fan_finding_and_protects_only_the_planar_faces() {
    let f = twisted_columns();
    let (warped0, other0) = findings(&f.mesh);
    assert!(other0.is_empty(), "the fixture must have no finding but geom.planar: {other0:?}");
    assert!(warped0.len() >= 20, "the fixture must have warped quads: {}", warped0.len());
    let start = worst(&f.mesh);
    let planar_before: Vec<FaceIx> = (0..f.mesh.face_count()).map(FaceIx::new).filter(|&q| nonplanarity(&f.mesh, q) <= 5e-7).collect();
    assert!(!planar_before.is_empty());
    eprintln!("start: {} warped faces of {}, worst nonplanarity {start:.3e}", warped0.len(), f.mesh.face_count());
    for fix_boundary in [false, true] {
        for method in [Method::Laplacian { relax: 1.0 }, Method::CentroidArea { relax: 1.0 }] {
            for schedule in [Schedule::Colored, Schedule::Jacobi] {
                let o = run(&f, &req(method, schedule, 5, fix_boundary));
                let moved = o
                    .points
                    .iter()
                    .zip(pts_of(&f.mesh))
                    .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.to_bits() != y.to_bits()))
                    .count();
                if matches!(method, Method::Laplacian { .. }) {
                    assert!(moved > 0, "{method:?} {schedule:?}: nothing moved, the test would be vacuous");
                }
                let m = applied(&f, &o);
                let (warped, other) = findings(&m);
                assert!(other.is_empty(), "{method:?} {schedule:?} fix_boundary={fix_boundary}: {other:?}");
                for &q in &planar_before {
                    assert!(
                        nonplanarity(&m, q) <= 1e-6,
                        "{method:?} {schedule:?}: face {} was planar and is now {:.3e}",
                        q.get(),
                        nonplanarity(&m, q)
                    );
                }
                let end = worst(&m);
                eprintln!(
                    "{method:?} {schedule:?} fix_boundary={fix_boundary}: warped faces {} -> {}, worst {start:.3e} -> {end:.3e}",
                    warped0.len(),
                    warped.len()
                );
            }
        }
    }
}

/// The twisted lattice with every hex split into two prisms along the vertical plane through the diagonal `(i,j)-(i+1,j+1)`.
/// Vertex positions and classifications are those of the hex fixture (interior nodes free in the volume, face and edge nodes
/// on their entities); boundary faces are classified on the box side they lie on, like `build_box_lattice`.
fn wedge_twisted_columns() -> lattice::LatticeFixture {
    let mut f = twisted_columns();
    let n = 4usize;
    let m = n + 1;
    let at = |i: usize, j: usize, k: usize| VertexIx::new((k * m + j) * m + i);
    let mut b = ReferenceBuilder::new();
    for (v, p) in pts_of(&f.mesh).iter().enumerate() {
        let id = b.add_vertex(sm_core::Point3::new(p[0], p[1], p[2])).expect("vertex");
        b.set_class(MeshEntityRef::Vertex(id), f.mesh.classification(MeshEntityKind::Vertex, v as u32)).expect("class");
    }
    let vol = Classification::on(EntityId::new(EntityKind::TopoVolume, 1).expect("volume id"));
    for k in 0..n {
        for j in 0..n {
            for i in 0..n {
                // bottom triangles counter-clockwise seen from +z
                for tri in [[(i, j), (i + 1, j), (i + 1, j + 1)], [(i, j), (i + 1, j + 1), (i, j + 1)]] {
                    let vs: Vec<VertexIx> =
                        tri.iter().map(|&(a, c)| at(a, c, k)).chain(tri.iter().map(|&(a, c)| at(a, c, k + 1))).collect();
                    let added = b.add_cell_from_vertices(CellShape::Wedge, &vs).expect("wedge");
                    b.set_class(MeshEntityRef::Cell(added.cell), vol).expect("cell class");
                }
            }
        }
    }
    let pos = |v: VertexIx| [v.get() % m, (v.get() / m) % m, v.get() / (m * m)];
    for fi in 0..b.face_count() {
        let fx = FaceIx::new(fi);
        if b.face_degree(fx) != 1 {
            continue;
        }
        let ps: Vec<[usize; 3]> = b.face_loop(fx).iter().map(|v| pos(*v)).collect();
        let (a, s) = (0..3)
            .find_map(|a| [0, n].into_iter().find(|&q| ps.iter().all(|p| p[a] == q)).map(|q| (a, usize::from(q == n))))
            .expect("a boundary face lies on a box side");
        let e = EntityId::new(EntityKind::TopoFace, 1 + (2 * a + s) as u64).expect("face id");
        b.set_class(MeshEntityRef::Face(fx), Classification::on(e)).expect("face class");
    }
    f.mesh = b.finish(&mut SerialAlloc::new()).expect("wedge mesh").mesh;
    f
}

/// Volume of every cell, and a check that no cell is inverted.
fn volumes(m: &dyn MeshRead) -> Vec<f64> {
    (0..m.cell_count()).map(|c| cell_volume(m, CellIx::new(c))).collect()
}

/// WEDGE lattice, the mesh `sound` accepts. The fixture is wedge-only, has warped quads (the vertical faces between columns)
/// and only `geom.planar` findings. Smoothing under every method and schedule, with and without `fix_boundary`, keeps every
/// wedge at a positive volume, adds no fan or volume finding, keeps every face that was planar planar, moves nodes (so the
/// wedge metric and guard path is exercised, not refused), and never turns a volume negative (`cell_ok`).
#[test]
fn smoothing_a_wedge_lattice_with_warped_quads_keeps_every_wedge_valid_and_protects_the_planar_faces() {
    let f = wedge_twisted_columns();
    assert!((0..f.mesh.cell_count()).all(|c| f.mesh.cell_shape(CellIx::new(c)) == CellShape::Wedge), "wedge-only fixture");
    assert_eq!(f.mesh.cell_count(), 4 * 4 * 4 * 2);
    let (warped0, other0) = findings(&f.mesh);
    assert!(other0.is_empty(), "the fixture must have no finding but geom.planar: {other0:?}");
    assert!(warped0.len() >= 20, "the fixture must have warped quads: {}", warped0.len());
    let v0 = volumes(&f.mesh);
    assert!(v0.iter().all(|&v| v > 0.0), "fixture wedges must be positive");
    let total0: f64 = v0.iter().sum();
    assert!((total0 - 64.0).abs() < 1e-9, "the twist keeps the total volume of the box: {total0}");
    let start = worst(&f.mesh);
    let planar_before: Vec<FaceIx> = (0..f.mesh.face_count()).map(FaceIx::new).filter(|&q| nonplanarity(&f.mesh, q) <= 5e-7).collect();
    assert!(!planar_before.is_empty());
    eprintln!("wedge start: {} warped faces of {}, worst nonplanarity {start:.3e}", warped0.len(), f.mesh.face_count());
    for fix_boundary in [false, true] {
        for method in [Method::Laplacian { relax: 1.0 }, Method::CentroidArea { relax: 1.0 }] {
            for schedule in [Schedule::Colored, Schedule::Jacobi] {
                let o = run(&f, &req(method, schedule, 5, fix_boundary));
                let moved = o
                    .points
                    .iter()
                    .zip(pts_of(&f.mesh))
                    .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.to_bits() != y.to_bits()))
                    .count();
                if matches!(method, Method::Laplacian { .. }) {
                    assert!(moved > 0, "{method:?} {schedule:?}: nothing moved on the wedge lattice, the test would be vacuous");
                }
                let m = applied(&f, &o);
                let (warped, other) = findings(&m);
                assert!(other.is_empty(), "{method:?} {schedule:?} fix_boundary={fix_boundary}: {other:?}");
                let v1 = volumes(&m);
                assert!(v1.iter().all(|&v| v > 0.0), "{method:?} {schedule:?}: a wedge was inverted");
                // F24 sound: fan checks (above) plus the Jacobian-sign test (V2).
                let vq = sm_quality::validity(&m, &sm_quality::Options::default()).unwrap();
                assert_eq!(
                    (vq.n_valid, vq.n_degenerate, vq.n_inverted),
                    (128, 0, 0),
                    "{method:?} {schedule:?} fix_boundary={fix_boundary}: Jacobian-sign test"
                );
                for &q in &planar_before {
                    assert!(
                        nonplanarity(&m, q) <= 1e-6,
                        "{method:?} {schedule:?}: face {} was planar and is now {:.3e}",
                        q.get(),
                        nonplanarity(&m, q)
                    );
                }
                eprintln!(
                    "wedge {method:?} {schedule:?} fix_boundary={fix_boundary}: moved {moved}, warped faces {} -> {}, worst {start:.3e} -> {:.3e}, min volume {:.4} -> {:.4}",
                    warped0.len(),
                    warped.len(),
                    worst(&m),
                    v0.iter().cloned().fold(f64::INFINITY, f64::min),
                    v1.iter().cloned().fold(f64::INFINITY, f64::min)
                );
            }
        }
    }
}
