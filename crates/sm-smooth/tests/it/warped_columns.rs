//! W6-13 AUDIT (3): `sm-smooth` on a sound mesh whose side quads are warped (ruling F24, consumer `sm-smooth` of
//! `twist-criterion.md` A.d: `prep.rs` protects the faces that start planar within `PLANAR_TOL` and leaves every other
//! polygon face free).
//!
//! The mesh is a hexahedral lattice 4 x 4 x 4 whose interior columns are shifted in x and y by an amount that varies with the
//! height and with the column: the quads between columns twist (bilinear, not planar), the boundary stays planar, no cell folds.
//! A wedge lattice with a topology was not available in the test kit; the smoother's planarity logic reads face loops
//! (`planar_dev` in `prep.rs`), the same code for a hex quad and a wedge quad, and the shape of the cell only enters through the
//! quality evaluation that both shapes have.

use crate::common;

use common::*;
use sm_mesh_api::reference::ReferenceMesh;
use sm_mesh_api::{FaceIx, GeomTol, MeshEntity, MeshRead, ViolationCode, validate_geometry};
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

/// Smoothing the warped mesh succeeds under every method and schedule, never breaks a fan check (no `GeomVolume`, `GeomSideTet`,
/// `GeomNormal`: the mesh stays sound), keeps every face that was planar planar, and reports how the worst warp
/// moves (the faces that started warped are free: the protection is only for faces that started planar, so no bound is asserted).
#[test]
fn smoothing_a_mesh_with_warped_quads_keeps_it_sound_and_protects_only_the_planar_faces() {
    let f = twisted_columns();
    let (warped0, other0) = findings(&f.mesh);
    assert!(other0.is_empty(), "the fixture must be sound: {other0:?}");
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
