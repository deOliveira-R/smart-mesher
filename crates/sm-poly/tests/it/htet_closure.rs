//! W5-TR-HTET: `dualize` of a partial `mesh.htet` closure: one block cut into tets whose shared quad
//! with a kept block is split along a diagonal, the kept block a polyhedron with two triangles there.
//! Tests have no RNG; nothing here writes to the temp dir.
#![allow(missing_docs)]

use crate::common;

use common::*;
use sm_mesh_api::reference::ReferenceMesh;
use sm_mesh_api::{CellIx, CellShape, FaceIx, GeomTol, MeshEntityKind, MeshRead, SerialAlloc, validate, validate_geometry};
use sm_poly::PolyOptions;
use sm_testkit::meshes::{CellSpec, build_mesh_volumes};

type P = [f64; 3];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(u: P, v: P) -> P {
    [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
}
fn dot(u: P, v: P) -> f64 {
    u[0] * v[0] + u[1] * v[1] + u[2] * v[2]
}

/// A `2 x n x n` grid of hexes scaled by `s`; the `x <= 1` layer is cut into six tets per hex (Kuhn
/// split; `shift` rotates the template labels, which changes the diagonal on the cut plane) and the
/// `x >= 1` layer is kept: the cells on the plane are polyhedra holding the two triangles of the
/// tets' diagonal, the others stay hexes. `kept_vol` is the model volume of the kept layer.
fn closure_mesh(shift: usize, kept_vol: u64, n: usize, s: P) -> (ReferenceMesh, f64) {
    let pid = |i: usize, j: usize, k: usize| (i * (n + 1) + j) * (n + 1) + k;
    let pts: Vec<P> = (0..3 * (n + 1) * (n + 1))
        .map(|q| {
            let (i, j, k) = (q / ((n + 1) * (n + 1)), (q / (n + 1)) % (n + 1), q % (n + 1));
            [i as f64 * s[0], j as f64 / n as f64 * s[1], k as f64 / n as f64 * s[2]]
        })
        .collect();
    // template corner `c` of cell (i, j, k) after the label rotation
    let corner = |i: usize, j: usize, k: usize, c: usize| {
        let (c4, z) = (c % 4, c / 4);
        let r = (c4 + shift) % 4;
        let (dx, dy) = [(0, 0), (1, 0), (1, 1), (0, 1)][r];
        pid(i + dx, j + dy, k + z)
    };
    let mut cells: Vec<(CellSpec, u64)> = Vec::new();
    let mut plane_tris: std::collections::BTreeMap<(usize, usize), Vec<[usize; 3]>> = Default::default();
    for j in 0..n {
        for k in 0..n {
            let h: [usize; 8] = std::array::from_fn(|c| corner(0, j, k, c));
            let on_plane = |v: usize| pts[v][0] == s[0];
            for perm in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
                let mut b = [0usize; 3];
                let idx = |b: [usize; 3]| {
                    h[match (b[0], b[1]) {
                        (0, 0) => 0,
                        (1, 0) => 1,
                        (1, 1) => 2,
                        _ => 3,
                    } + 4 * b[2]]
                };
                let mut path = vec![idx(b)];
                for a in perm {
                    b[a] = 1;
                    path.push(idx(b));
                }
                let mut t = [path[0], path[1], path[2], path[3]];
                if dot(sub(pts[t[1]], pts[t[0]]), cross(sub(pts[t[2]], pts[t[0]]), sub(pts[t[3]], pts[t[0]]))) < 0.0 {
                    t.swap(2, 3);
                }
                for f in [[0, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]] {
                    let mut tri = f.map(|i| t[i]);
                    if tri.iter().all(|&v| on_plane(v)) {
                        tri.sort_unstable();
                        plane_tris.entry((j, k)).or_default().push(tri);
                    }
                }
                cells.push((CellSpec::Template(CellShape::Tet, t.to_vec()), 1));
            }
        }
    }
    for j in 0..n {
        for k in 0..n {
            let h: [usize; 8] = std::array::from_fn(|c| corner(1, j, k, c));
            let mut loops: Vec<Vec<usize>> = plane_tris[&(j, k)]
                .iter()
                .map(|t| {
                    let mut l = t.to_vec();
                    if cross(sub(pts[l[1]], pts[l[0]]), sub(pts[l[2]], pts[l[0]]))[0] > 0.0 {
                        l.swap(1, 2);
                    }
                    l
                })
                .collect();
            assert_eq!(loops.len(), 2, "the shared quad is cut into two triangles");
            // faces of the hex other than the one on x = 1, found by geometry
            let quad = |a: usize, b: usize, c: usize, d: usize| vec![h[a], h[b], h[c], h[d]];
            let mut qs: Vec<Vec<usize>> =
                vec![quad(0, 3, 2, 1), quad(4, 5, 6, 7), quad(0, 1, 5, 4), quad(1, 2, 6, 5), quad(2, 3, 7, 6), quad(3, 0, 4, 7)];
            // drop the quad on the plane x = 1, orient the rest outward from the centroid
            let cen = h.iter().fold([0.0; 3], |a, &v| [a[0] + pts[v][0] / 8.0, a[1] + pts[v][1] / 8.0, a[2] + pts[v][2] / 8.0]);
            qs.retain(|q| !q.iter().all(|&v| pts[v][0] == s[0]));
            for q in &mut qs {
                let n3 = cross(sub(pts[q[1]], pts[q[0]]), sub(pts[q[2]], pts[q[0]]));
                if dot(n3, sub(pts[q[0]], cen)) < 0.0 {
                    q.reverse();
                }
            }
            loops.extend(qs);
            cells.push((CellSpec::Poly(loops), kept_vol));
        }
    }
    let vol = 2.0 * s[0] * s[1] * s[2];
    (build_mesh_volumes(&pts, &cells, &mut SerialAlloc::new()).expect("closure mesh"), vol)
}

#[test]
fn closure_results_dualize_and_validate() {
    for (shift, kept_vol, n, s) in [
        (0, 1, 1, [1.0, 1.0, 1.0]),
        (1, 2, 1, [1.0, 1.0, 1.0]),
        (2, 1, 2, [1.0, 1.0, 1.0]),
        (3, 2, 2, [1.0, 1.0, 1.0]),
        (0, 2, 3, [1.0, 1.0, 0.5]),
        (1, 1, 2, [1.0, 1.0, 0.5]),
        (2, 2, 1, [1.0, 1.0, 0.5]),
    ] {
        let (src, vol) = closure_mesh(shift, kept_vol, n, s);
        assert!(validate(&src).is_empty(), "source: {:?}", validate(&src));
        for edges in [None, Some(true)] {
            let opts = PolyOptions::new().with_edges(edges);
            let tag = format!("shift {shift} vol {kept_vol} n {n} {s:?} {edges:?}");
            let (out, rep) = dual_ref(&src, &opts, &PairResolver).unwrap_or_else(|e| panic!("{tag}: {e}"));
            assert!(validate(&out).is_empty(), "{tag}: {:?}", validate(&out));
            assert!(validate_geometry(&out, &GeomTol::default()).is_empty(), "{tag}: {:?}", validate_geometry(&out, &GeomTol::default()));
            let v = volumes(&out);
            let tot: f64 = v.iter().sum();
            assert!((tot - vol).abs() < 1e-12 * vol, "{tag}: {tot} vs {vol}");
            // per region: the cut block keeps volume 1, the kept block (serial `kept_vol`) the other half
            let mut reg = std::collections::BTreeMap::<u64, f64>::new();
            for (c, x) in v.iter().enumerate() {
                *reg.entry(out.cell_class(CellIx::new(c)).entity.serial()).or_default() += x;
            }
            if kept_vol == 2 {
                assert!((reg[&1] - vol / 2.0).abs() < 1e-12 && (reg[&2] - vol / 2.0).abs() < 1e-12, "{tag}: {reg:?}");
            } else {
                assert!((reg[&1] - vol).abs() < 1e-12, "{tag}: {reg:?}");
            }
            assert_eq!(rep.kept_cells, n * n, "{tag}");
            // cells: one dual cell per tet-region vertex, plus the kept cells
            let tet_vertices = 2 * (n + 1) * (n + 1); // layers x = 0 and x = 1 (the cut plane)
            assert_eq!(rep.cells, tet_vertices + n * n, "{tag}");
            // every interior face is referenced exactly once by each of its two cells, boundary once
            let mut refs = vec![0u32; out.count(MeshEntityKind::Face)];
            for c in 0..out.count(MeshEntityKind::Cell) {
                for sf in out.cell_faces(CellIx::new(c)) {
                    refs[sf.face().get()] += 1;
                }
            }
            for (f, n) in refs.iter().enumerate() {
                let want = if out.face_right(FaceIx::new(f)).is_some() { 2 } else { 1 };
                assert_eq!(*n, want, "{tag}: face {f}");
            }
        }
    }
}

#[test]
fn closure_dual_is_deterministic() {
    // `kept_vol = 1`: the kept block and the cut block share one model volume, the lowering path
    // of `mesh.htet`. Pinned hashes (topology, geometry) per (shift, n).
    let h = |m: &ReferenceMesh| (sm_mesh_api::topology_hash(m), sm_mesh_api::geometry_hash(m));
    for (shift, n, pin) in [(1, 2, PIN_N2), (1, 3, PIN_N3)] {
        let (src, _) = closure_mesh(shift, 1, n, [1.0; 3]);
        let a = dual_ref(&src, &PolyOptions::new(), &PairResolver).expect("dual").0;
        let b = dual_ref(&src, &PolyOptions::new(), &PairResolver).expect("dual").0;
        assert_eq!(h(&a), h(&b));
        assert_eq!(h(&a), pin, "n = {n}");
    }
}

const PIN_N2: (u64, u64) = (1_465_621_501_784_963_113, 17_894_963_485_497_756_435);
const PIN_N3: (u64, u64) = (11_952_301_471_750_809_513, 18_302_140_886_129_990_985);
