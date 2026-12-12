//! W5-TR-SWEEP: sweep levels, cycles and quadrature tables against analytic results and an
//! independent brute-force transitive closure.
#![allow(missing_docs)]

use crate::common;

use common::*;
use proptest::prelude::*;
use sm_mesh::{Mesh, MeshBuilder};
use sm_mesh_api::reference::{ReferenceMesh, hex_block};
use sm_mesh_api::{CellIx, MeshEntityKind, MeshRead, SerialAlloc, TagValues};
use sm_meshio::{SmshFile, SmshWriter};
use sm_poly::{
    DirectionSweep, DualPoints, GRAZE_TOL_DEFAULT as TOL, PolyOptions, SweepError, TopologyResolver, dependencies, level_symmetric,
    sweep_order, sweep_tagged_mesh,
};
use sm_testkit::{lattice, meshes};

/// Cell `(i, j, k)` of a unit-spaced hex block, from the cell's vertex mean.
fn cell_ijk(m: &dyn MeshRead, c: usize, h: [f64; 3]) -> [usize; 3] {
    let co = m.coords();
    let mut vs: Vec<usize> =
        m.cell_faces(CellIx::new(c)).iter().flat_map(|sf| m.face_vertices(sf.face()).iter().map(|v| v.get())).collect();
    vs.sort_unstable();
    vs.dedup();
    let k = 1.0 / vs.len() as f64;
    let mean = |a: &[f64]| vs.iter().map(|&v| a[v]).sum::<f64>() * k;
    let p = [mean(co.x), mean(co.y), mean(co.z)];
    [0, 1, 2].map(|a| (p[a] / h[a]).floor() as usize)
}

fn block(n: [u32; 3], h: [f64; 3]) -> ReferenceMesh {
    hex_block(n, h, &mut SerialAlloc::new()).unwrap()
}

/// Mutual reachability by transitive closure of the dependency edges (cells <= 200).
fn brute_force_partition(n: usize, edges: &[[u32; 2]]) -> Vec<Vec<bool>> {
    let mut r = vec![vec![false; n]; n];
    for (i, row) in r.iter_mut().enumerate() {
        row[i] = true;
    }
    for e in edges {
        r[e[0] as usize][e[1] as usize] = true;
    }
    for k in 0..n {
        for i in 0..n {
            if r[i][k] {
                let rk = r[k].clone();
                for (x, &y) in r[i].iter_mut().zip(&rk) {
                    *x |= y;
                }
            }
        }
    }
    r
}

/// The four graph checks of the task: (1) level order across dependencies, (2) level
/// consistency per component and a witness of the level, (3) reversal for `-w`, (4) the
/// component partition equals brute force (cells <= 200).
fn graph_checks(m: &dyn MeshRead, w: [f64; 3]) -> DirectionSweep {
    let n = m.cell_count();
    let s = sweep_order(m, &[w], TOL).unwrap().remove(0);
    let edges = dependencies(m, w, TOL).unwrap();
    for e in &edges {
        let (a, b) = (e[0] as usize, e[1] as usize);
        assert!(s.level[b] > s.level[a] || s.sccid[a] == s.sccid[b], "edge {e:?}: levels {} {}", s.level[a], s.level[b]);
        if s.sccid[a] == s.sccid[b] {
            assert_eq!(s.level[a], s.level[b]);
        }
    }
    for c in 0..n {
        assert_eq!(s.level[c], s.level[s.sccid[c] as usize], "cell {c} level differs from its component's first cell");
        assert_eq!(s.scc[c], s.scc[s.sccid[c] as usize]);
        assert!(s.sccid[c] as usize <= c);
    }
    for c in 0..n {
        if s.level[c] > 0 && s.sccid[c] as usize == c {
            let witness = edges.iter().any(|e| {
                s.sccid[e[1] as usize] == c as u32 && s.sccid[e[0] as usize] != c as u32 && s.level[e[0] as usize] + 1 == s.level[c]
            });
            assert!(witness, "component {c} at level {} has no upwind member one level lower", s.level[c]);
        }
    }
    let neg = [-w[0], -w[1], -w[2]];
    let mut rev: Vec<[u32; 2]> = edges.iter().map(|e| [e[1], e[0]]).collect();
    rev.sort_unstable();
    assert_eq!(dependencies(m, neg, TOL).unwrap(), rev, "dependencies of -w are the reverse of w");
    if n <= 200 {
        let r = brute_force_partition(n, &edges);
        let mut size = vec![0u32; n];
        for i in 0..n {
            for (j, rj) in r.iter().enumerate() {
                let mutual = r[i][j] && rj[i];
                assert_eq!(mutual, s.sccid[i] == s.sccid[j], "cells {i}, {j}");
                size[i] += u32::from(mutual);
            }
        }
        assert_eq!(size, s.scc);
    }
    s
}

#[test]
fn diagonal_direction_levels_are_i_plus_j_plus_k() {
    let (nx, ny, nz) = (3usize, 4usize, 5usize);
    let m = block([3, 4, 5], [1.0; 3]);
    let s = &sweep_order(&m, &[[1.0, 1.0, 1.0]], TOL).unwrap()[0];
    for c in 0..m.cell_count() {
        let [i, j, k] = cell_ijk(&m, c, [1.0; 3]);
        assert_eq!(s.level[c] as usize, i + j + k, "cell {c}");
    }
    assert_eq!(s.max_level as usize, nx + ny + nz - 3);
    assert!(s.scc.iter().all(|&x| x == 1) && s.cycles == 0 && s.cyclic_cells == 0 && s.max_scc == 1);
    assert!(s.sccid.iter().enumerate().all(|(c, &x)| x as usize == c));
    let len = 3f64.sqrt();
    assert!(s.direction.iter().all(|x| (x - 1.0 / len).abs() < 1e-15));
}

#[test]
fn axis_direction_grazes_the_lateral_faces() {
    let (nx, ny, nz) = (4u32, 3u32, 2u32);
    let m = block([nx, ny, nz], [1.0, 2.0, 0.5]);
    let s = &sweep_order(&m, &[[1.0, 0.0, 0.0]], TOL).unwrap()[0];
    for c in 0..m.cell_count() {
        assert_eq!(s.level[c] as usize, cell_ijk(&m, c, [1.0, 2.0, 0.5])[0]);
    }
    assert_eq!(s.max_level, nx - 1);
    // only the x-normal interior faces carry a dependency
    assert_eq!(dependencies(&m, [1.0, 0.0, 0.0], TOL).unwrap().len(), ((nx - 1) * ny * nz) as usize);
    // z sweep: level = z layer, maximum nz - 1
    let z = &sweep_order(&m, &[[0.0, 0.0, 1.0]], TOL).unwrap()[0];
    for c in 0..m.cell_count() {
        assert_eq!(z.level[c] as usize, cell_ijk(&m, c, [1.0, 2.0, 0.5])[2]);
    }
    assert_eq!(z.max_level, nz - 1);
    assert!(z.scc.iter().all(|&x| x == 1));
}

#[test]
fn s4_directions_on_the_hex_block() {
    let (n, h) = ([3u32, 4, 2], [1.0, 1.0, 1.0]);
    let m = block(n, h);
    let q = level_symmetric(4).unwrap();
    let dirs: Vec<[f64; 3]> = q.iter().map(|p| p.direction).collect();
    let all = sweep_order(&m, &dirs, TOL).unwrap();
    let want_max = (n[0] + n[1] + n[2] - 3) as usize;
    for (w, s) in dirs.iter().zip(&all) {
        assert!(w.iter().all(|x| *x != 0.0));
        let mut maxl = 0;
        for c in 0..m.cell_count() {
            let ijk = cell_ijk(&m, c, h);
            let l: usize = (0..3).map(|a| if w[a] > 0.0 { ijk[a] } else { n[a] as usize - 1 - ijk[a] }).sum();
            assert_eq!(s.level[c] as usize, l, "w {w:?} cell {c}");
            maxl = maxl.max(l);
        }
        assert_eq!(maxl, want_max);
        assert_eq!(s.max_level as usize, want_max);
        assert!(s.scc.iter().all(|&x| x == 1));
    }
    // level_{-w} = max_level - level_w, and the partition equals brute force
    for (a, sa) in dirs.iter().zip(&all) {
        let j = dirs.iter().position(|b| (0..3).all(|k| b[k] == -a[k])).expect("-w is in the table");
        for c in 0..m.cell_count() {
            assert_eq!(all[j].level[c], sa.max_level - sa.level[c]);
        }
    }
    for w in dirs.iter().take(8) {
        graph_checks(&m, *w);
    }
}

#[test]
fn quadrature_tables() {
    for order in [2u32, 4, 6, 8] {
        let q = level_symmetric(order).unwrap();
        let per_octant = (order * (order + 2) / 8) as usize;
        assert_eq!(q.len(), 8 * per_octant, "S{order}");
        for (o, chunk) in q.chunks(per_octant).enumerate() {
            let sum: f64 = chunk.iter().map(|p| p.weight).sum();
            assert!((sum - 1.0).abs() < 1e-12, "S{order} octant {o}: weights {sum}");
            let mut m2 = [0.0; 3];
            let mut m4 = [0.0; 3];
            for p in chunk {
                let d = p.direction;
                let n2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                assert!((n2 - 1.0).abs() < 1e-12, "S{order}: |w|^2 = {n2}");
                for a in 0..3 {
                    // octant sign pattern: bit a of o set means a negative component
                    assert_eq!(d[a] < 0.0, (o >> a) & 1 == 1);
                    m2[a] += p.weight * d[a] * d[a];
                    m4[a] += p.weight * d[a].powi(4);
                }
            }
            // second moment 1/3 is exact by construction; fourth 1/5 holds to the published precision
            for a in 0..3 {
                assert!((m2[a] - 1.0 / 3.0).abs() < 1e-12, "S{order} second moment {m2:?}");
                if order >= 4 {
                    assert!((m4[a] - 0.2).abs() < 3e-6, "S{order} fourth moment {m4:?}");
                }
            }
        }
        // the mirrored table: every -w is present
        for p in &q {
            assert!(q.iter().any(|r| (0..3).all(|k| r.direction[k] == -p.direction[k])));
        }
    }
    let s4 = level_symmetric(4).unwrap();
    assert!((s4[0].direction[0] - 0.3500212).abs() < 5e-8, "S4 mu_1 {}", s4[0].direction[0]);
    assert!((s4[0].direction[2] - 0.8688903).abs() < 5e-8, "S4 mu_2 {}", s4[0].direction[2]);
    let s6 = level_symmetric(6).unwrap();
    assert!((s6[0].direction[0] - 0.2666355).abs() < 1e-12);
    // published weights to the published digits
    assert!((s6[0].weight - 0.1761263).abs() < 1e-6 && s6[1].weight > 0.157 && s6[1].weight < 0.1573);
    assert!(matches!(level_symmetric(3), Err(SweepError::BadOrder(3))));
    assert!(matches!(level_symmetric(10), Err(SweepError::BadOrder(10))));
}

#[test]
fn bad_arguments_are_typed_errors() {
    let m = block([2, 2, 2], [1.0; 3]);
    assert!(matches!(sweep_order(&m, &[], TOL), Err(SweepError::NoDirections)));
    assert!(matches!(sweep_order(&m, &[[0.0; 3]], TOL), Err(SweepError::BadDirection { index: 0 })));
    assert!(matches!(sweep_order(&m, &[[1.0, 0.0, 0.0], [f64::NAN, 0.0, 1.0]], TOL), Err(SweepError::BadDirection { index: 1 })));
    assert!(matches!(sweep_order(&m, &[[1.0, 0.0, 0.0]], -1.0), Err(SweepError::BadTolerance(_))));
    assert!(matches!(sweep_order(&m, &[[1.0, 0.0, 0.0]], f64::NAN), Err(SweepError::BadTolerance(_))));
}

fn barycentric_dual(n: u32, seed: u64, amp: f64) -> Result<Mesh, sm_poly::PolyError> {
    let lf = lattice::tet_kuhn([n as usize; 3], [n as f64; 3]).unwrap().perturbed(seed, amp).unwrap();
    dual_prod(&lf.mesh, &PolyOptions::new(), &TopologyResolver(&lf.topo)).map(|x| x.0)
}

proptest! {
    #![proptest_config(sm_testkit::strategies::config(24))]

    #[test]
    fn prop_barycentric_duals_satisfy_the_graph_checks(
        n in 2u32..=4,
        seed in 0u64..1000,
        amp in 0.0f64..0.3,
        w in prop::array::uniform3(-1.0f64..1.0),
    ) {
        prop_assume!(w.iter().any(|x| x.abs() > 0.05));
        let m = barycentric_dual(n, seed, amp);
        prop_assume!(m.is_ok());
        let m = m.unwrap();
        prop_assert!(m.cell_count() <= 200);
        graph_checks(&m, w);
    }
}

#[test]
fn circumcentric_kuhn_block_graph_checks() {
    let lf = lattice::tet_kuhn([3, 3, 3], [3.0; 3]).unwrap();
    let opts = PolyOptions::new().with_all_polyhedra(true).with_dual(DualPoints::Circumcentric);
    let (m, _) = dual_prod(&lf.mesh, &opts, &TopologyResolver(&lf.topo)).unwrap();
    assert_eq!(m.cell_count(), 64);
    for w in [[1.0, 0.3, -0.2], [0.0, 0.0, 1.0], [-1.0, -1.0, 1.0], [0.2, 0.9, 0.4]] {
        graph_checks(&m, w);
    }
}

/// The cyclic fixture of acceptance 4: the barycentric dual of a 2x2x2 Kuhn tet mesh with its
/// nodes jittered by 0.1 h (seed 1; 27 cells), and a direction whose dependency graph has one
/// strongly connected component of 2 cells. Found by a seeded search over directions; the test
/// re-derives the cycle with the brute-force closure. Planar convex cells cannot cycle in 2D (so
/// an extruded pinwheel of prisms has none); the cells here are the polyhedral duals the
/// transport code meets, not a hand-built pinwheel.
fn cyclic_fixture() -> (Mesh, [f64; 3]) {
    (barycentric_dual(2, 1, 0.1).unwrap(), [-0.517, 0.39, -0.734])
}

#[test]
fn cyclic_fixture_reports_a_component() {
    let (m, w) = cyclic_fixture();
    let s = graph_checks(&m, w);
    assert!(s.cycles >= 1 && s.max_scc >= 2 && s.cyclic_cells >= 2, "{:?}", (s.cycles, s.max_scc));
    assert_eq!((s.cycles, s.max_scc, s.cyclic_cells), (1, 2, 2));
    // cells outside every component have scc = 1
    assert_eq!(s.scc.iter().filter(|&&x| x == 1).count(), m.cell_count() - s.cyclic_cells);
    // components of equal size are told apart by sccid
    for c in 0..m.cell_count() {
        if s.scc[c] > 1 {
            assert!(s.sccid[c] as usize <= c && s.scc[s.sccid[c] as usize] == s.scc[c]);
        }
    }
}

fn tag_i64(m: &dyn MeshRead, name: &str) -> Vec<i64> {
    match &m.tag(MeshEntityKind::Cell, name).unwrap_or_else(|| panic!("tag {name}")).values {
        TagValues::I64(v) => v.clone(),
        other => panic!("{name}: {other:?}"),
    }
}

#[test]
fn tags_round_trip_through_smsh_with_the_format_unchanged() {
    let src = block([3, 2, 2], [1.0; 3]);
    let dirs = [[1.0, 1.0, 1.0], [-1.0, 0.5, 0.25], [0.0, 0.0, -1.0]];
    let mut alloc = SerialAlloc::new();
    let (fin, sweeps) = sweep_tagged_mesh(&src, &dirs, TOL, MeshBuilder::new(), &mut alloc).unwrap();
    let out = fin.mesh;
    assert_eq!(out.cell_count(), src.cell_count());
    assert_eq!(out.face_count(), src.face_count());
    for (k, s) in sweeps.iter().enumerate() {
        for (name, col) in [("level", &s.level), ("scc", &s.scc), ("sccid", &s.sccid)] {
            let t = tag_i64(&out, &format!("sweep.{name}.{k}"));
            assert_eq!(t, col.iter().map(|&x| i64::from(x)).collect::<Vec<_>>());
        }
    }
    let bytes = SmshWriter::new(&out).to_bytes().unwrap();
    let file = SmshFile::parse(&bytes).unwrap();
    let d = file.decode().unwrap();
    for t in out.tags() {
        let back = d.tags.iter().find(|x| x.name == t.name).unwrap_or_else(|| panic!("{} missing in file", t.name));
        assert_eq!(back.values, t.values, "{}", t.name);
    }
    // the same mesh without tags is written by the same format version
    let plain = SmshWriter::new(&src).to_bytes().unwrap();
    assert_eq!(SmshFile::parse(&plain).unwrap().header().version, file.header().version);
    // the copy is geometry- and connectivity-faithful, so re-running on it replaces the tags
    let (again, _) = sweep_tagged_mesh(&out, &dirs[..1], TOL, MeshBuilder::new(), &mut SerialAlloc::new()).unwrap();
    assert_eq!(again.mesh.tags().iter().filter(|t| t.name.starts_with("sweep.")).count(), 3);
    for c in 0..out.cell_count() {
        let (a, b) = (cell_volume_of(&src, c), cell_volume_of(&out, c));
        assert!(rel(a, b) < 1e-14);
    }
}

fn cell_volume_of(m: &dyn MeshRead, c: usize) -> f64 {
    sm_mesh_api::cell_volume(m, CellIx::new(c))
}

#[test]
fn copy_keeps_sets_tags_and_classification() {
    let f = meshes::tet_block([3, 3, 3], [1.0; 3]).unwrap();
    let opts = PolyOptions::new().with_all_polyhedra(true).with_edges(Some(true)).with_dual(DualPoints::Circumcentric);
    let (src, _) = dual_prod(&f.mesh, &opts, &sm_poly::VertexClassResolver).unwrap();
    assert!(src.edges().is_some() && src.tags().len() == 3, "generator tags and an edge table to carry");
    let (fin, _) = sweep_tagged_mesh(&src, &[[1.0, 2.0, 3.0]], TOL, MeshBuilder::new(), &mut SerialAlloc::new()).unwrap();
    let out = fin.mesh;
    assert_eq!(out.cell_count(), src.cell_count());
    assert_eq!(out.sets().len(), src.sets().len());
    assert_eq!(out.edges().map(|e| e.vertices.len()), src.edges().map(|e| e.vertices.len()));
    for c in 0..src.cell_count() {
        assert_eq!(out.cell_class(CellIx::new(c)), src.cell_class(CellIx::new(c)));
    }
    for f in 0..src.face_count() {
        let fi = sm_mesh_api::FaceIx::new(f);
        assert_eq!(out.face_class(fi), src.face_class(fi));
        assert_eq!(out.face_vertices(fi), src.face_vertices(fi));
    }
    for t in src.tags() {
        assert_eq!(out.tag(t.target, &t.name).map(|x| &x.values), Some(&t.values));
    }
}

#[test]
fn tags_are_deterministic_across_threads_and_runs() {
    let m = barycentric_dual(4, 7, 0.25).unwrap();
    let dirs: Vec<[f64; 3]> = level_symmetric(4).unwrap().iter().map(|p| p.direction).collect();
    let h = sm_testkit::determinism::check(2, 4, |threads| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| {
            let (fin, _) = sweep_tagged_mesh(&m, &dirs, TOL, MeshBuilder::new(), &mut SerialAlloc::new()).unwrap();
            let mut all: Vec<i64> = Vec::new();
            for t in fin.mesh.tags().iter().filter(|t| t.name.starts_with("sweep.")) {
                if let TagValues::I64(v) = &t.values {
                    all.extend(v);
                }
            }
            all.iter().fold(0xcbf29ce484222325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100000001b3))
        })
    })
    .unwrap();
    assert_ne!(h, 0);
}

#[test]
fn copy_keeps_sets_and_labels() {
    use sm_mesh_api::SetMembers;
    use sm_testkit::meshes::SetSpec;
    let cells = SetMembers::Cells(vec![CellIx::new(0), CellIx::new(3), CellIx::new(5)]);
    let f = meshes::with_sets(meshes::hex_block_2x2x2().unwrap(), &[SetSpec::new("region_a", cells.clone()).labeled(7)]).unwrap();
    let (fin, _) = sweep_tagged_mesh(&f.mesh, &[[0.0, 1.0, 0.0]], TOL, MeshBuilder::new(), &mut SerialAlloc::new()).unwrap();
    let s = fin.mesh.set_by_name("region_a").expect("set carried");
    assert_eq!((s.label, &s.members), (Some(7), &cells));
}

/// Same-order copy of `src` with cell `inactive` marked inactive and/or boundary face
/// `nonconf` marked non-conformal.
fn marked_copy(src: &dyn MeshRead, inactive: Option<usize>, nonconf: Option<usize>) -> Mesh {
    use sm_mesh_api::{FaceIx, FaceKind, MeshBuild, MeshEntityRef, VertexIx};
    let mut b = MeshBuilder::new();
    for v in 0..src.vertex_count() {
        let nv = b.add_vertex(src.point(v)).unwrap();
        b.set_class(MeshEntityRef::Vertex(nv), src.vertex_class(VertexIx::new(v))).unwrap();
    }
    for f in 0..src.face_count() {
        let fi = b.add_face(src.face_vertices(FaceIx::new(f))).unwrap();
        b.set_class(MeshEntityRef::Face(fi), src.face_class(FaceIx::new(f))).unwrap();
        if nonconf == Some(f) {
            b.set_face_kind(fi, FaceKind::NonConformal).unwrap();
        }
    }
    for c in 0..src.cell_count() {
        let ci = CellIx::new(c);
        let n = b.add_cell(src.cell_faces(ci), src.cell_corners(ci)).unwrap();
        b.set_class(MeshEntityRef::Cell(n), src.cell_class(ci)).unwrap();
        if inactive == Some(c) {
            b.set_cell_active(n, false).unwrap();
        }
    }
    b.finish(&mut SerialAlloc::new()).unwrap().mesh
}

#[test]
fn nonconformal_face_and_inactive_cell_are_typed_refusals() {
    let src = block([2, 2, 2], [1.0; 3]);
    let w = [[1.0, 0.0, 0.0]];
    // Baseline: the unmarked copy sweeps.
    assert!(sweep_order(&marked_copy(&src, None, None), &w, TOL).is_ok());
    let nf = (0..src.face_count()).find(|&f| src.face_right(sm_mesh_api::FaceIx::new(f)).is_none()).unwrap();
    let m = marked_copy(&src, None, Some(nf));
    assert_eq!(sweep_order(&m, &w, TOL), Err(SweepError::NonConformal(nf as u32)));
    assert!(matches!(dependencies(&m, w[0], TOL), Err(SweepError::NonConformal(_))));
    let m = marked_copy(&src, Some(3), None);
    assert_eq!(sweep_order(&m, &w, TOL), Err(SweepError::Inactive(3)));
    assert!(matches!(dependencies(&m, w[0], TOL), Err(SweepError::Inactive(3))));
    let err = sweep_tagged_mesh(&m, &w, TOL, MeshBuilder::new(), &mut SerialAlloc::new()).err();
    assert_eq!(err, Some(SweepError::Inactive(3)));
}
