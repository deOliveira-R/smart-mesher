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
    let offsets: [[f64; 3]; 4] = [[0.5, 0.25, 0.0], [1.26, 0.0, 0.0], [0.37, -1.13, 2.0], [1000.1, -999.7, 0.3]];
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
