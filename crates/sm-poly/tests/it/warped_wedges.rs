//! W6-13 AUDIT (3): `sm-poly` on a sound wedge block with warped side quads (ruling F24, consumer `sm-poly` of
//! `twist-criterion.md` A.d): the dual (`dualize`), the planarity measure, the statistics, and the sweep order.
//! The block is four wedges around a slanted core: four warped interior faces (twist 0.99 and 9.6 degrees for `delta`
//! 0.02 and 0.2), planar outer boundary, analytic volumes. A second mesh puts four tetrahedra over its top triangles.
#![allow(missing_docs, clippy::needless_range_loop)]

use crate::common;

use common::*;
use sm_mesh_api::reference::ReferenceMesh;
use sm_mesh_api::{CellShape, FaceIx, GeomTol, MeshEntity, MeshRead, SerialAlloc, ViolationCode, cell_volume, validate, validate_geometry};
use sm_poly::{
    PolyOptions, convexity_by_wall_class, encroached_wall_triangles, face_nonplanarity, poly_stats, reflex_wall_edges, sweep_order,
};
use sm_testkit::meshes::{CellSpec, build_mesh, build_mesh_volumes};

type V3 = [f64; 3];

// ---- the constructed block (W6-13 AUDIT): copied into each crate's tests, a testkit candidate ----

/// Corner ring of the square column `[-1,1]^2 x [0,1]`, counter-clockwise from above.
const RING: [[f64; 2]; 4] = [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]];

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

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Planarity metric of the warped face at the ring corner with x-sign `sx` (`GeomTol::planarity`: the largest vertex distance
/// from the mean plane over `sqrt(|A|)`): the corner deviation is `delta / (2 N)` and `|A| = N / 2` with
/// `N = |d1 x d2| = sqrt(4 + (delta - 2 sx)^2 + delta^2)` (`sm-quality` test `warped_wedges` derives the same).
fn nonplanarity_analytic(delta: f64, sx: f64) -> f64 {
    let n = (4.0 + (delta - 2.0 * sx).powi(2) + delta * delta).sqrt();
    delta / (2.0 * n) / (n / 2.0).sqrt()
}

fn interior_faces(m: &dyn MeshRead) -> Vec<FaceIx> {
    (0..m.face_count()).map(FaceIx::new).filter(|&f| m.face_right(f).is_some()).collect()
}

fn planar_findings(m: &dyn MeshRead) -> (Vec<FaceIx>, Vec<ViolationCode>) {
    let v = validate_geometry(m, &GeomTol::default());
    let faces = v
        .iter()
        .filter(|x| x.code == ViolationCode::GeomPlanar)
        .filter_map(|x| match x.entity {
            Some(MeshEntity::Face(f)) => Some(f),
            _ => None,
        })
        .collect();
    (faces, v.iter().filter(|x| x.code != ViolationCode::GeomPlanar).map(|x| x.code).collect())
}

fn det(a: V3, b: V3, c: V3) -> f64 {
    dot(a, cross(b, c))
}

/// The block with a cap of four tetrahedra over its four top triangles (apex (0, 0, 2)); volumes: wedges in volume 1, tets in 2.
pub(crate) fn block_with_cap(delta: f64) -> (ReferenceMesh, f64) {
    block_with_cap_at(delta, 1.0, false, &mut SerialAlloc::new())
}

/// [`block_with_cap`] with the top core node at height `z` (below 0 it folds the wedges through their base). With `separate` every wedge is its own volume (1 to 4) and the tets are volume 5.
pub(crate) fn block_with_cap_at(delta: f64, z: f64, separate: bool, alloc: &mut SerialAlloc) -> (ReferenceMesh, f64) {
    let mut p = slanted_points(delta);
    p[1][2] = z;
    p.push([0.0, 0.0, 2.0]); // 10
    let mut cells: Vec<(CellSpec, u64)> =
        slanted_cells().into_iter().enumerate().map(|(k, c)| (c, if separate { k as u64 + 1 } else { 1 })).collect();
    let mut cap = 0.0;
    for k in 0..4 {
        let mut ix = [1usize, 6 + k, 6 + (k + 1) % 4, 10];
        let d = det(sub(p[ix[1]], p[ix[0]]), sub(p[ix[2]], p[ix[0]]), sub(p[ix[3]], p[ix[0]]));
        if d < 0.0 {
            ix.swap(2, 3);
        }
        cap += d.abs() / 6.0;
        cells.push((CellSpec::Template(CellShape::Tet, ix.to_vec()), if separate { 5 } else { 2 }));
    }
    (build_mesh_volumes(&p, &cells, alloc).expect("block with cap"), 4.0 + cap)
}

/// The planarity measure of `sm-poly` on the warped faces is the analytic one; the statistics see a non-convex wedge mesh.
#[test]
fn the_planarity_measure_and_the_statistics_on_the_warped_block() {
    for delta in DELTAS {
        let m = slanted_block(delta);
        let mut worst = 0.0f64;
        for f in interior_faces(&m) {
            let co = m.coords();
            let sx = m.face_vertices(f).iter().map(|v| co.x[v.get()]).fold(0.0, |a: f64, x| if x.abs() > a.abs() { x } else { a }).signum();
            let want = nonplanarity_analytic(delta, sx);
            let got = face_nonplanarity(&m, f);
            assert!((got - want).abs() < 1e-14, "{delta} face {}: {got} vs {want}", f.get());
            worst = worst.max(got);
        }
        let s = poly_stats(&m);
        assert!((s.max_nonplanarity - worst).abs() < 1e-15, "{delta}: {} vs {worst}", s.max_nonplanarity);
        assert_eq!(s.cells, 4);
        assert!((s.volume_sum - 4.0).abs() < 1e-14);
        eprintln!("delta {delta}: max nonplanarity {worst:.4e}, stats {s:?}");
    }
}

/// `dualize` refuses a mesh without tetrahedra (a wedge-only mesh has nothing to dualize), warped or not: the warp changes
/// neither the refusal nor its text.
#[test]
fn dualize_refuses_a_wedge_only_mesh_whether_warped_or_not() {
    let msg = |delta: f64| match dual_ref(&slanted_block(delta), &PolyOptions::new(), &PairResolver) {
        Err(e) => e.to_string(),
        Ok(_) => panic!("{delta}: a wedge-only mesh was dualized"),
    };
    let planar = msg(0.0);
    assert!(planar.contains("no tetrahedron"), "{planar}");
    for delta in DELTAS {
        assert_eq!(msg(delta), planar, "{delta}");
    }
}

/// With a tetrahedral cap on top the dual is rebuilt for the tets, and the wedges are kept; the transition faces are triangles
/// (planar), so no new non-planar face appears: total volume conserved, four planarity findings, none other.
#[test]
fn dualize_with_a_tetrahedral_cap_over_the_warped_wedges() {
    for delta in DELTAS {
        let (m, total) = block_with_cap(delta);
        assert!(validate(&m).is_empty());
        let (out, rep) = dual_ref(&m, &PolyOptions::new(), &PairResolver).unwrap_or_else(|e| panic!("{delta}: {e}"));
        assert!(validate(&out).is_empty(), "{:?}", validate(&out));
        let sum: f64 = volumes(&out).iter().sum();
        assert!(rel(sum, total) < 1e-12, "{delta}: {sum} vs {total}");
        assert_eq!(rep.kept_cells, 4, "{delta}");
        // The wedges (volume 1) keep their analytic volumes.
        let mut wedges: Vec<f64> = (0..out.cell_count())
            .filter(|&c| out.cell_class(sm_mesh_api::CellIx::new(c)).entity.serial() == 1)
            .map(|c| cell_volume(&out, sm_mesh_api::CellIx::new(c)))
            .collect();
        wedges.sort_by(f64::total_cmp);
        let mut want = slanted_volumes(delta).to_vec();
        want.sort_by(f64::total_cmp);
        assert_eq!(wedges.len(), 4, "{delta}");
        for (a, b) in wedges.iter().zip(&want) {
            assert!((a - b).abs() < 1e-14, "{delta}: {a} vs {b}");
        }
        let (planar, other) = planar_findings(&out);
        assert!(other.is_empty(), "{delta}: {other:?}");
        assert_eq!(planar.len(), 4, "{delta}: only the four warped wedge faces are non-planar");
        let _ = rep;
    }
}

fn unit(a: V3) -> V3 {
    let n = dot(a, a).sqrt();
    [a[0] / n, a[1] / n, a[2] / n]
}

/// The sweep graph written from the definition: an interior face with unit normal `n` (the fan area vector, left to right)
/// depends right on left if `w . n > tol` and left on right if `w . n < -tol`; levels are longest paths, `None` on a cycle.
fn sweep_levels(m: &dyn MeshRead, w: V3, tol: f64) -> Option<Vec<u32>> {
    let co = m.coords();
    let nc = m.cell_count();
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for f in interior_faces(m) {
        let l: Vec<V3> = m.face_vertices(f).iter().map(|v| [co.x[v.get()], co.y[v.get()], co.z[v.get()]]).collect();
        let n = l.len() as f64;
        let ap = l.iter().fold([0.0; 3], |a, p| [a[0] + p[0] / n, a[1] + p[1] / n, a[2] + p[2] / n]);
        let mut a = [0.0; 3];
        for i in 0..l.len() {
            let t = cross(sub(l[i], ap), sub(l[(i + 1) % l.len()], ap));
            for k in 0..3 {
                a[k] += 0.5 * t[k];
            }
        }
        let d = dot(unit(w), unit(a));
        let (u, v) = (m.face_left(f).get(), m.face_right(f).unwrap().get());
        if d > tol {
            edges.push((u, v));
        } else if d < -tol {
            edges.push((v, u));
        }
    }
    let mut level = vec![0u32; nc];
    for _ in 0..=nc {
        let mut changed = false;
        for &(u, v) in &edges {
            if level[v] < level[u] + 1 {
                level[v] = level[u] + 1;
                changed = true;
            }
        }
        if !changed {
            return Some(level);
        }
    }
    None
}

/// The sweep order of `sm-poly` uses one normal per face (the fan area vector); on the warped block it must equal the order
/// derived from the definition, direction by direction. Along `(1,1,0)` the planar block has the four core faces at grazing
/// (`|w . n| = 0`), the warped block does not: the warp creates dependencies of size `delta` where the planar mesh had none.
#[test]
fn the_sweep_order_follows_the_fan_normals_and_the_warp_turns_a_graze_into_a_dependency() {
    let dirs: [V3; 5] = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 1.0, 0.0], [0.3, -0.5, 0.8], [-1.0, 0.2, 0.1]];
    for delta in DELTAS {
        let m = slanted_block(delta);
        let tol = 1e-12;
        let got = sweep_order(&m, &dirs, tol).unwrap();
        for (k, w) in dirs.iter().enumerate() {
            let want = sweep_levels(&m, *w, tol);
            match want {
                Some(lv) => {
                    assert_eq!(got[k].cycles, 0, "{delta} dir {k}: cycles");
                    assert_eq!(got[k].level, lv, "{delta} dir {k}");
                }
                None => assert!(got[k].cycles > 0, "{delta} dir {k}: the definition has a cycle"),
            }
            eprintln!("delta {delta} dir {w:?}: levels {:?} cycles {}", got[k].level, got[k].cycles);
        }
    }
    // Along (1,1,0) the planar block has the two core faces in the plane x = y at grazing (no dependency): two dependencies, levels
    // 0 and 1. The warp tilts those faces' normals by about delta/2: all four faces carry a dependency, a path through the four cells.
    let planar = sweep_order(&slanted_block(0.0), &[[1.0, 1.0, 0.0]], 1e-12).unwrap();
    assert_eq!((planar[0].max_level, planar[0].cycles), (1, 0), "{:?}", planar[0].level);
    for delta in DELTAS {
        let warped = sweep_order(&slanted_block(delta), &[[1.0, 1.0, 0.0]], 1e-12).unwrap();
        assert_eq!((warped[0].max_level, warped[0].cycles), (3, 0), "{delta}: {:?}", warped[0].level);
    }
}

/// W6-13 AUDIT (consumer `wall.rs`): the wall measures are for tetrahedral meshes. On the warped wedge block (wedge walls) they
/// run without a failure, find no encroached triangle (a wedge quad is not a triangle) and no reflex wall edge at 30 degrees
/// (the box is convex, the warp is far below 30 degrees), and `convexity_by_wall_class` returns `None`: the block is not a
/// circumcentric dual (no generator columns). `prep.rs` and `polydata.rs` are reached only by `dualize`; the wedges pass
/// through them as kept cells in `dualize_with_a_tetrahedral_cap_over_the_warped_wedges` (volume conserved, no new finding).
#[test]
fn the_wall_measures_on_the_warped_wedge_block_are_harmless() {
    for delta in [0.0, 0.02, 0.2] {
        let m = slanted_block(delta);
        assert!(encroached_wall_triangles(&m).is_empty(), "{delta}");
        assert!(reflex_wall_edges(&m, 30.0).is_empty(), "{delta}");
        assert!(convexity_by_wall_class(&m, &m, 30.0, sm_quality::RT_PLANARITY_TOL).is_none(), "{delta}");
    }
}
