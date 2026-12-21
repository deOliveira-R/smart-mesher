//! W6-13 AUDIT (2), Exodus: harness file, copied to `crates/sm-exodus/tests/it/w613exodus.rs` by whoever runs it (the crate is
//! not owned by this task; no file of it is edited). Exodus writes the node list of each wedge (`WEDGE6`) and is indifferent to the
//! warp of the side quads: what a mapped-element reader (libMesh, MOOSE) computes from the node list is the analytic volume with a
//! positive Jacobian. The block is the slanted-core block of the other crates' `warped_wedges` tests.
#![allow(missing_docs, clippy::needless_range_loop)]

use sm_exodus::read::read_exodus;
use sm_exodus::{ExodusOptions, write_exodus};
use sm_mesh_api::reference::ReferenceMesh;
use sm_mesh_api::{CellShape, SerialAlloc};
use sm_testkit::meshes::{CellSpec, build_mesh};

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

/// Volume of the trilinear prism with nodes `x` (template order: bottom triangle, then top) and the smallest
/// Jacobian determinant over the quadrature points and the six nodes.
fn mapped_volume(x: &[V3; 6]) -> (f64, f64) {
    let shape = |s: f64, t: f64, z: f64| -> [f64; 6] {
        let l = 1.0 - s - t;
        [l * (1.0 - z), s * (1.0 - z), t * (1.0 - z), l * z, s * z, t * z]
    };
    // dN/ds, dN/dt, dN/dz
    let grad = |s: f64, t: f64, z: f64| -> ([f64; 6], [f64; 6], [f64; 6]) {
        let l = 1.0 - s - t;
        (
            [-(1.0 - z), 1.0 - z, 0.0, -z, z, 0.0],
            [-(1.0 - z), 0.0, 1.0 - z, -z, 0.0, z],
            [-l, -s, -t, l, s, t],
        )
    };
    let _ = shape;
    let det = |s: f64, t: f64, z: f64| -> f64 {
        let (gs, gt, gz) = grad(s, t, z);
        let mut j = [[0.0; 3]; 3];
        for n in 0..6 {
            for k in 0..3 {
                j[0][k] += gs[n] * x[n][k];
                j[1][k] += gt[n] * x[n][k];
                j[2][k] += gz[n] * x[n][k];
            }
        }
        j[0][0] * (j[1][1] * j[2][2] - j[1][2] * j[2][1]) - j[0][1] * (j[1][0] * j[2][2] - j[1][2] * j[2][0])
            + j[0][2] * (j[1][0] * j[2][1] - j[1][1] * j[2][0])
    };
    let tri = [(1.0 / 6.0, 1.0 / 6.0), (2.0 / 3.0, 1.0 / 6.0), (1.0 / 6.0, 2.0 / 3.0)];
    let g = 0.5 / 3.0f64.sqrt();
    let (mut v, mut dmin) = (0.0, f64::INFINITY);
    for (s, t) in tri {
        for z in [0.5 - g, 0.5 + g] {
            let d = det(s, t, z);
            v += d / 6.0 * 0.5; // triangle weight 1/6 (area 1/2 over 3 points), Gauss weight 1/2
            dmin = dmin.min(d);
        }
    }
    for (s, t, z) in [(0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0), (1.0, 0.0, 1.0), (0.0, 1.0, 1.0)] {
        dmin = dmin.min(det(s, t, z));
    }
    (v, dmin)
}


#[test]
fn exodus_writes_the_warped_wedges_as_node_lists_and_a_mapped_reader_gets_the_analytic_volumes() {
    for delta in [0.02, 0.2] {
        let m = slanted_block(delta);
        let mut out = Vec::new();
        write_exodus(&m, &ExodusOptions::default(), &mut out).unwrap();
        let d = read_exodus(&out).unwrap();
        assert_eq!((d.num_nodes, d.num_elem), (10, 4));
        let wedges: Vec<_> = d.blocks.iter().filter(|b| b.elem_type == "WEDGE6").collect();
        assert_eq!(wedges.iter().map(|b| b.num_elem).sum::<usize>(), 4, "{:?}", d.blocks.iter().map(|b| &b.elem_type).collect::<Vec<_>>());
        let want = slanted_volumes(delta);
        let pts = slanted_points(delta);
        let key = |p: V3| [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()];
        let mut seen = [false; 4];
        for b in wedges {
            for c in b.connectivity.chunks(6) {
                let x: [V3; 6] = [0, 1, 2, 3, 4, 5].map(|k| {
                    let n = c[k] as usize - 1;
                    [d.coords[0][n], d.coords[1][n], d.coords[2][n]]
                });
                // the same six points as one of the four cells
                let mut got: Vec<_> = x.iter().map(|&p| key(p)).collect();
                got.sort_unstable();
                let k = (0..4)
                    .find(|&k| {
                        let ids = &slanted_cells_ix()[k];
                        let mut w: Vec<_> = ids.iter().map(|&i| key(pts[i])).collect();
                        w.sort_unstable();
                        w == got
                    })
                    .expect("a written cell is one of the four");
                assert!(!seen[k]);
                seen[k] = true;
                let (v, dmin) = mapped_volume(&x);
                assert!((v - want[k]).abs() < 1e-14, "{delta} cell {k}: {v} vs {}", want[k]);
                assert!(dmin > 0.0, "{delta} cell {k}: smallest Jacobian {dmin}");
            }
        }
        assert!(seen.iter().all(|&s| s));
        // The points are written exactly.
        for (i, p) in pts.iter().enumerate() {
            let q = [d.coords[0][i], d.coords[1][i], d.coords[2][i]];
            assert_eq!(key(*p), key(q), "node {i}");
        }
    }
}

fn slanted_cells_ix() -> Vec<Vec<usize>> {
    (0..4).map(|k| vec![0, 2 + k, 2 + (k + 1) % 4, 1, 6 + k, 6 + (k + 1) % 4]).collect()
}
