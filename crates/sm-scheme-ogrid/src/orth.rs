//! Orthogonality relaxation of the free nodes of a planar quad mesh (opt-in `orth` annulus).
//!
//! Deterministic pattern search: nodes are visited in index order, each tries eight shifts of the
//! current step and keeps the best one that lowers the local cost and keeps every adjacent quad
//! corner above a scaled-Jacobian floor; the step halves when a whole sweep improves nothing.

use crate::mesh::PlanarMesh;
use sm_fmath::FMath;

/// Angle (degrees) at which the cost of a face is 1; the cost is `(angle / REF)^POW`.
const REF: f64 = 20.0;
const POW: i32 = 8;
/// Scaled-Jacobian floor every adjacent corner must keep after a move.
const SJ_FLOOR: f64 = 0.3;
/// Allowed growth of the worst quad edge ratio.
const ER_GROWTH: f64 = 1.5;
/// Sweeps at most over the whole search. The step halves at least every 25 sweeps and 22
/// halvings reach [`STEP_END`], so a search never needs more than about 550 sweeps: the cap
/// is a guard that normal input does not reach, and reaching it is reported (`relax` returns
/// `true`).
pub(crate) const MAX_SWEEPS: usize = 1000;
const _: () = assert!(MAX_SWEEPS > 25 * 22);
/// Relative step (of the mean edge length) below which the search stops.
const STEP_END: f64 = 1e-7;

struct Face {
    a: u32,
    b: u32,
    c0: usize,
    c1: Option<usize>,
}

struct Topo {
    node_cells: Vec<Vec<usize>>,
    faces: Vec<Face>,
    cell_faces: Vec<[usize; 4]>,
}

fn build(m: &PlanarMesh) -> Topo {
    let mut node_cells = vec![Vec::new(); m.nodes.len()];
    let mut raw: Vec<(u32, u32, usize, usize)> = Vec::new();
    for (ci, q) in m.quads.iter().enumerate() {
        for i in 0..4 {
            node_cells[q[i] as usize].push(ci);
            let (a, b) = (q[i], q[(i + 1) % 4]);
            raw.push((a.min(b), a.max(b), ci, i));
        }
    }
    raw.sort_unstable();
    let mut faces: Vec<Face> = Vec::new();
    let mut cell_faces = vec![[0usize; 4]; m.quads.len()];
    let mut i = 0;
    while i < raw.len() {
        let mut j = i;
        while j < raw.len() && (raw[j].0, raw[j].1) == (raw[i].0, raw[i].1) {
            j += 1;
        }
        let fi = faces.len();
        let q = &m.quads[raw[i].2];
        let k = raw[i].3;
        // Orient along the first cell's counter-clockwise edge.
        faces.push(Face { a: q[k], b: q[(k + 1) % 4], c0: raw[i].2, c1: (j - i == 2).then(|| raw[i + 1].2) });
        for r in &raw[i..j] {
            cell_faces[r.2][r.3] = fi;
        }
        i = j;
    }
    Topo { node_cells, faces, cell_faces }
}

fn centroid(nodes: &[[f64; 2]], q: &[u32; 4]) -> [f64; 2] {
    let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
    for i in 0..4 {
        let (p, r) = (nodes[q[i] as usize], nodes[q[(i + 1) % 4] as usize]);
        let w = p[0] * r[1] - r[0] * p[1];
        a += w;
        cx += (p[0] + r[0]) * w;
        cy += (p[1] + r[1]) * w;
    }
    [cx / (3.0 * a), cy / (3.0 * a)]
}

/// Non-orthogonality (degrees) of face `f`; a one-cell face is a circle chord (`ghost`) whose
/// outer neighbour is assumed on the radial through the chord midpoint, or is skipped.
fn angle(nodes: &[[f64; 2]], m: &PlanarMesh, f: &Face, ghost: &dyn Fn(&Face) -> bool) -> f64 {
    let (pa, pb) = (nodes[f.a as usize], nodes[f.b as usize]);
    let e = [pb[0] - pa[0], pb[1] - pa[1]];
    let c0 = centroid(nodes, &m.quads[f.c0]);
    let d = match f.c1 {
        Some(c1) => {
            let c = centroid(nodes, &m.quads[c1]);
            [c[0] - c0[0], c[1] - c0[1]]
        }
        None if ghost(f) => {
            let mid = [0.5 * (pa[0] + pb[0]), 0.5 * (pa[1] + pb[1])];
            [mid[0] - c0[0], mid[1] - c0[1]]
        }
        None => return 0.0,
    };
    let (cr, dt) = (d[0] * e[0] + d[1] * e[1], d[0] * e[1] - d[1] * e[0]);
    // Angle between d and the face normal: atan2(|d . e|, |d x e|).
    cr.abs().fm_atan2(dt.abs()).to_degrees()
}

/// Longest over shortest edge of quad `q`.
fn edge_ratio(nodes: &[[f64; 2]], q: &[u32; 4]) -> f64 {
    let (mut lo, mut hi) = (f64::INFINITY, 0.0f64);
    for i in 0..4 {
        let (a, b) = (nodes[q[i] as usize], nodes[q[(i + 1) % 4] as usize]);
        let l = (a[0] - b[0]).fm_hypot(a[1] - b[1]);
        lo = lo.min(l);
        hi = hi.max(l);
    }
    hi / lo
}

fn local_cost(nodes: &[[f64; 2]], m: &PlanarMesh, t: &Topo, v: usize, er_cap: f64, ghost: &dyn Fn(&Face) -> bool) -> Option<f64> {
    let mut fs: Vec<usize> = Vec::with_capacity(16);
    for &c in &t.node_cells[v] {
        let q = &m.quads[c];
        if edge_ratio(nodes, q).is_nan() || edge_ratio(nodes, q) > er_cap {
            return None;
        }
        for i in 0..4 {
            let (p, a, b) = (nodes[q[i] as usize], nodes[q[(i + 1) % 4] as usize], nodes[q[(i + 3) % 4] as usize]);
            let (u, w) = ([a[0] - p[0], a[1] - p[1]], [b[0] - p[0], b[1] - p[1]]);
            let sj = (u[0] * w[1] - u[1] * w[0]) / (u[0].fm_hypot(u[1]) * w[0].fm_hypot(w[1]));
            if sj.is_nan() || sj < SJ_FLOOR {
                return None;
            }
        }
        fs.extend_from_slice(&t.cell_faces[c]);
    }
    fs.sort_unstable();
    fs.dedup();
    Some(fs.iter().map(|&f| (angle(nodes, m, &t.faces[f], ghost) / REF).powi(POW)).sum())
}

/// Relax nodes `free_from..` of `mesh` to lower the worst face non-orthogonality. `ghost_below`: a
/// one-cell edge whose both nodes are `< ghost_below` is a circle chord with a radial neighbour.
///
/// Returns `true` if the search stopped at the sweep cap instead of at the end step.
pub(crate) fn relax(mesh: &mut PlanarMesh, free_from: usize, ghost_below: u32) -> bool {
    relax_with(mesh, free_from, ghost_below, MAX_SWEEPS)
}

/// [`relax`] with the sweep cap given.
pub(crate) fn relax_with(mesh: &mut PlanarMesh, free_from: usize, ghost_below: u32, max_sweeps: usize) -> bool {
    let t = build(mesh);
    let ghost = |f: &Face| f.a < ghost_below && f.b < ghost_below;
    let mean_edge = {
        let (mut s, mut c) = (0.0, 0usize);
        for f in &t.faces {
            let (a, b) = (mesh.nodes[f.a as usize], mesh.nodes[f.b as usize]);
            s += (a[0] - b[0]).fm_hypot(a[1] - b[1]);
            c += 1;
        }
        s / c.max(1) as f64
    };
    let dirs: [[f64; 2]; 8] = {
        let r = std::f64::consts::FRAC_1_SQRT_2;
        [[1.0, 0.0], [r, r], [0.0, 1.0], [-r, r], [-1.0, 0.0], [-r, -r], [0.0, -1.0], [r, -r]]
    };
    // No cell may get more slender than the plain mesh's worst by more than half again: the
    // search would otherwise squeeze edges to nothing, which costs no angle.
    let er_cap = ER_GROWTH * mesh.quads.iter().map(|q| edge_ratio(&mesh.nodes, q)).fold(1.0, f64::max);
    let mut step = 0.25 * mean_edge;
    let mut sweeps = 0;
    let mut at_step = 0;
    let mut nodes = mesh.nodes.clone();
    while step > STEP_END * mean_edge && sweeps < max_sweeps {
        sweeps += 1;
        let mut moved = false;
        for v in free_from..nodes.len() {
            let Some(base) = local_cost(&nodes, mesh, &t, v, er_cap, &ghost) else { continue };
            let p0 = nodes[v];
            let (mut best, mut bp) = (base, p0);
            for d in dirs {
                nodes[v] = [p0[0] + step * d[0], p0[1] + step * d[1]];
                if let Some(c) = local_cost(&nodes, mesh, &t, v, er_cap, &ghost)
                    && c < best - 1e-14 * base.max(1e-30)
                {
                    best = c;
                    bp = nodes[v];
                }
            }
            nodes[v] = bp;
            moved |= bp != p0;
        }
        at_step += 1;
        if !moved || at_step >= 25 {
            step *= 0.5;
            at_step = 0;
        }
    }
    mesh.nodes = nodes;
    step > STEP_END * mean_edge
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernels::{AnnulusQuadParams, ogrid_annulus_orth, ogrid_annulus_quad};

    fn params() -> AnnulusQuadParams {
        AnnulusQuadParams { m: [9; 4], k: 3, ratio: 1.0, phase_deg: 45.0, radius: 0.46, side: 1.26 }
    }

    /// The cap fires: two sweeps cannot reach the end step, so `relax_with` says so (and has moved
    /// the nodes only that far). The neighbouring case: the real cap is not reached by the same
    /// mesh, and `ogrid_annulus_orth` reports a relaxation that ended normally.
    #[test]
    fn sweep_cap_is_reported_only_when_reached() {
        let p = params();
        let plain = ogrid_annulus_quad(&p).expect("plain");
        let n: usize = p.m.iter().sum();
        let mut capped = plain.clone();
        assert!(relax_with(&mut capped, 2 * n, n as u32, 2));
        let mut full = plain.clone();
        assert!(!relax(&mut full, 2 * n, n as u32));
        assert_ne!(capped.nodes, full.nodes, "the capped search stopped early");
        let orth = ogrid_annulus_orth(&p).expect("orth");
        assert!(!orth.relax_capped);
        assert_eq!(orth.nodes, full.nodes);
        assert!(!plain.relax_capped);
    }
}
