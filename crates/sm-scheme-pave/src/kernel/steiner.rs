//! Convex Steiner dissection of a triangulation: the last resort when no
//! placement of interior rows recombines into a perfect matching of convex pairs.
//!
//! Every triangle of the triangulation (the boundary nodes plus the interior points of a
//! placement) becomes one or three quads, with new points on interior edges and inside
//! the triangles only (boundary nodes are never split):
//!
//! * a set `X` of interior edges (a T-join of the triangle dual: every triangle touches an odd
//!   number of them, so one or three) gets one new point each;
//! * a triangle with three `X` edges is a hexagon (corners and edge points) and becomes three
//!   quads around a centre point, spokes to the edge points: each quad keeps one triangle
//!   corner, so its angles are the triangle's and about 90 degrees;
//! * a triangle with one `X` edge is the quad (apex, edge end, edge point, edge end); the edge
//!   point is bent out of it into the neighbour (which has three `X` edges, so the point is a
//!   spoke there and a notch is fine), making the quad strictly convex;
//! * two triangles that touch only each other through `X` merge into their union quad (no new
//!   point), which is kept only if convex.
//!
//! Parity is the whole point: a region with an even number of boundary nodes has an even
//! number of triangles, so a T-join exists (a spanning tree gives one); the others are it xor
//! cycles of the dual, searched by hill climbing or exhaustively. Several roots and bend
//! sizes are tried and the mesh with the lowest cost (shortfall of the corner sines below a
//! target) wins; ties go to the first tried.
//! See `DESIGN.md`, "Steiner dissection fallback".
#![allow(clippy::needless_range_loop)]

use super::cdt::{Cdt, NONE};
use sm_fmath::FMath;

/// Roots of the spanning tree tried at most (spread evenly over the triangles).
const ROOTS: usize = 8;
/// Bend of an edge point out of a one-edge triangle, as a fraction of the edge length.
const BENDS: [f64; 4] = [0.25, 0.16, 0.1, 0.06];
/// Corner sine the local search aims for (the penalty is the shortfall below it).
const TARGET_SINE: f64 = 0.3;
/// Corner sine below which a quad counts as failed (a flat penalty on top).
const FLOOR_SINE: f64 = 0.1;
/// Passes of the cycle search at most, per root.
const PASSES: usize = 12;

/// Up to this many independent cycles all T-joins are enumerated.
const EXHAUSTIVE: usize = 14;

/// A dissection and its worst corner sine.
pub(crate) struct Dissection {
    pub pts: Vec<[f64; 2]>,
    pub quads: Vec<[u32; 4]>,
    pub min_sine: f64,
}

/// Smallest corner sine over the quads (counter-clockwise quads: negative for a reflex or
/// inverted corner).
pub(crate) fn min_sine(pts: &[[f64; 2]], quads: &[[u32; 4]]) -> f64 {
    let mut m = f64::INFINITY;
    for q in quads {
        for k in 0..4 {
            let (a, b, c) = (pts[q[(k + 3) % 4] as usize], pts[q[k] as usize], pts[q[(k + 1) % 4] as usize]);
            let (e1, e2) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
            let l = e1[0].fm_hypot(e1[1]) * e2[0].fm_hypot(e2[1]);
            m = m.min(if l > 0.0 { (e1[0] * e2[1] - e1[1] * e2[0]) / l } else { -1.0 });
        }
    }
    m
}

/// A compact triangulation: points, counter-clockwise triangles and the neighbour across the
/// side opposite each vertex (`NONE` on the boundary).
struct Mesh {
    pts: Vec<[f64; 2]>,
    tv: Vec<[u32; 3]>,
    tn: Vec<[u32; 3]>,
}

impl Mesh {
    fn from_cdt(cdt: &Cdt) -> Mesh {
        let tris: Vec<u32> = cdt.triangles().collect();
        let mut at = vec![NONE; cdt.tv.len()];
        for (i, t) in tris.iter().enumerate() {
            at[*t as usize] = i as u32;
        }
        let tv = tris.iter().map(|t| cdt.tv[*t as usize]).collect();
        let tn = tris.iter().map(|t| cdt.tn[*t as usize].map(|u| if u == NONE { NONE } else { at[u as usize] })).collect();
        Mesh { pts: cdt.pts.clone(), tv, tn }
    }
}

struct Dual {
    /// Side of the neighbour that faces back.
    back: Vec<[u8; 3]>,
}

fn dual(m: &Mesh) -> Dual {
    let mut back = vec![[0u8; 3]; m.tv.len()];
    for i in 0..m.tv.len() {
        for s in 0..3 {
            let u = m.tn[i][s];
            if u != NONE {
                back[i][s] = (0..3).find(|k| m.tn[u as usize][*k] == i as u32).unwrap_or(0) as u8;
            }
        }
    }
    Dual { back }
}

/// A BFS spanning forest of the dual.
struct Forest {
    /// Parent triangle (`NONE` for roots) and the side of the parent that faces it.
    parent: Vec<u32>,
    pside: Vec<u8>,
    depth: Vec<u32>,
}

/// A T-join with every triangle at odd degree, on the BFS spanning forest started at the
/// triangle `start` (and then at the first unvisited ones). `None` if a component has an odd
/// number of triangles.
fn t_join(m: &Mesh, d: &Dual, start: usize) -> Option<(Vec<[bool; 3]>, Forest)> {
    let n = m.tv.len();
    let mut x = vec![[false; 3]; n];
    let mut seen = vec![false; n];
    let mut parity = vec![0u8; n];
    let mut f = Forest { parent: vec![NONE; n], pside: vec![0; n], depth: vec![0; n] };
    for r in (start..n).chain(0..start) {
        if seen[r] {
            continue;
        }
        let mut order = vec![r];
        seen[r] = true;
        let mut head = 0;
        while head < order.len() {
            let v = order[head];
            for s in 0..3 {
                let u = m.tn[v][s];
                if u != NONE && !seen[u as usize] {
                    seen[u as usize] = true;
                    order.push(u as usize);
                    f.parent[u as usize] = v as u32;
                    f.pside[u as usize] = s as u8;
                    f.depth[u as usize] = f.depth[v] + 1;
                }
            }
            head += 1;
        }
        for &v in order[1..].iter().rev() {
            if parity[v] == 0 {
                let (p, s) = (f.parent[v] as usize, f.pside[v] as usize);
                x[p][s] = true;
                x[v][d.back[p][s] as usize] = true;
                parity[v] ^= 1;
                parity[p] ^= 1;
            }
        }
        if parity[r] == 0 {
            return None;
        }
    }
    Some((x, f))
}

/// Toggle the fundamental cycle of the non-tree edge (`u`, side `s`) in `x`.
fn flip_cycle(m: &Mesh, d: &Dual, f: &Forest, x: &mut [[bool; 3]], u: usize, s: usize) {
    let toggle = |x: &mut [[bool; 3]], a: usize, sa: usize| {
        let b = m.tn[a][sa] as usize;
        x[a][sa] ^= true;
        x[b][d.back[a][sa] as usize] ^= true;
    };
    toggle(x, u, s);
    let (mut a, mut b) = (u, m.tn[u][s] as usize);
    while a != b {
        if f.depth[a] >= f.depth[b] {
            toggle(x, f.parent[a] as usize, f.pside[a] as usize);
            a = f.parent[a] as usize;
        } else {
            toggle(x, f.parent[b] as usize, f.pside[b] as usize);
            b = f.parent[b] as usize;
        }
    }
}

/// The dual edges (triangle, side) around each interior vertex: toggling them all keeps every
/// degree odd (each triangle of the star has two of them).
fn vertex_stars(m: &Mesh) -> Vec<Vec<(usize, usize)>> {
    let mut inc: Vec<Vec<usize>> = vec![Vec::new(); m.pts.len()];
    for (i, v) in m.tv.iter().enumerate() {
        for k in v {
            inc[*k as usize].push(i);
        }
    }
    let mut out = Vec::new();
    for (v, tris) in inc.iter().enumerate() {
        let mut edges = Vec::new();
        let mut interior = !tris.is_empty();
        for &t in tris {
            for s in 0..3 {
                if m.tv[t][s] as usize == v {
                    continue;
                }
                let u = m.tn[t][s];
                if u == NONE {
                    interior = false;
                } else if (u as usize) > t {
                    edges.push((t, s));
                }
            }
        }
        if interior {
            out.push(edges);
        }
    }
    out
}

/// Toggle the given dual edges in `x`.
fn toggle_all(m: &Mesh, d: &Dual, x: &mut [[bool; 3]], edges: &[(usize, usize)]) {
    for &(t, s) in edges {
        let u = m.tn[t][s] as usize;
        x[t][s] ^= true;
        x[u][d.back[t][s] as usize] ^= true;
    }
}

type Built = (Vec<[f64; 2]>, Vec<[u32; 4]>);

/// The mesh of one T-join with the given bend, or `None` if the degrees are not 1 or 3.
fn build(m: &Mesh, d: &Dual, x: &[[bool; 3]], bend: f64) -> Option<Built> {
    let n = m.tv.len();
    let deg: Vec<usize> = x.iter().map(|e| e.iter().filter(|b| **b).count()).collect();
    if deg.iter().any(|g| *g != 1 && *g != 3) {
        return None;
    }
    let mut pts = m.pts.clone();
    // Edge points of the X edges that are not a lone pair, per (triangle, side).
    let mut mid = vec![[NONE; 3]; n];
    for i in 0..n {
        let v = m.tv[i];
        for s in 0..3 {
            let j = m.tn[i][s];
            if !x[i][s] || j == NONE || (j as usize) < i || (deg[i] == 1 && deg[j as usize] == 1) {
                continue;
            }
            let (a, b) = (pts[v[(s + 1) % 3] as usize], pts[v[(s + 2) % 3] as usize]);
            // Bent out of the one-edge triangle (to its right, the edge running a -> b with the
            // triangle on the left), into the three-edge one.
            let out = [b[1] - a[1], a[0] - b[0]];
            let sign = if deg[i] == 1 {
                bend
            } else if deg[j as usize] == 1 {
                -bend
            } else {
                0.0
            };
            let id = pts.len() as u32;
            pts.push([0.5 * (a[0] + b[0]) + sign * out[0], 0.5 * (a[1] + b[1]) + sign * out[1]]);
            mid[i][s] = id;
            mid[j as usize][d.back[i][s] as usize] = id;
        }
    }
    let mut quads = Vec::with_capacity(n);
    for i in 0..n {
        let v = m.tv[i];
        if deg[i] == 1 {
            let s = (0..3).find(|s| x[i][*s])?;
            let (a, b) = (v[(s + 1) % 3], v[(s + 2) % 3]);
            let j = m.tn[i][s] as usize;
            if deg[j] == 1 {
                if j > i {
                    quads.push([v[s], a, m.tv[j][d.back[i][s] as usize], b]);
                }
            } else {
                quads.push([v[s], a, mid[i][s], b]);
            }
        } else {
            let c = pts.len() as u32;
            let p = |k: usize| pts[v[k] as usize];
            let ctr = [(p(0)[0] + p(1)[0] + p(2)[0]) / 3.0, (p(0)[1] + p(1)[1] + p(2)[1]) / 3.0];
            pts.push(ctr);
            // Hexagon v0, M2, v1, M0, v2, M1 (M_s is on the side opposite v_s).
            for k in 0..3 {
                quads.push([c, mid[i][(k + 2) % 3], v[(k + 1) % 3], mid[i][k]]);
            }
        }
    }
    Some((pts, quads))
}

/// Penalty of a mesh: how far the corner sines fall below [`TARGET_SINE`] (squared), plus a
/// flat penalty per quad under [`FLOOR_SINE`], and the worst sine.
fn cost(pts: &[[f64; 2]], quads: &[[u32; 4]]) -> (f64, f64) {
    let mut pen = 0.0;
    let mut worst = f64::INFINITY;
    for q in quads {
        let s = min_sine(pts, std::slice::from_ref(q));
        pen += (TARGET_SINE - s).max(0.0).powi(2) + if s < FLOOR_SINE { 10.0 } else { 0.0 };
        worst = worst.min(s);
    }
    (pen, worst)
}

/// A mesh with its cost.
type Scored = ((f64, f64), Built);

/// Best bend for a T-join.
fn best_bend(m: &Mesh, d: &Dual, x: &[[bool; 3]]) -> Option<Scored> {
    let mut best: Option<Scored> = None;
    for bend in BENDS {
        let Some(b) = build(m, d, x, bend) else { continue };
        let c = cost(&b.0, &b.1);
        if best.as_ref().is_none_or(|s| c.0 < s.0.0) {
            best = Some((c, b));
        }
    }
    best
}

/// The best dissection of the triangulation `cdt` over the roots tried, each improved by hill
/// climbing over the moves (stars of interior vertices, then cycles of the spanning forest;
/// exhaustively over the cycles when there are few). `budget` bounds the work in triangle
/// visits (a count, not a clock). `None` if the dual has an odd component.
pub(crate) fn dissect(cdt: &Cdt, budget: usize) -> (Option<Dissection>, usize) {
    let m = Mesh::from_cdt(cdt);
    let d = dual(&m);
    let n = m.tv.len();
    if n == 0 {
        return (None, 0);
    }
    let stars = vertex_stars(&m);
    let mut spent = 0usize;
    let mut best: Option<Scored> = None;
    let roots = n.min(ROOTS);
    for k in 0..roots {
        let Some((mut x, forest)) = t_join(&m, &d, k * n / roots) else { return (None, spent) };
        let Some(mut cur) = best_bend(&m, &d, &x) else { continue };
        spent += 4 * n;
        let mut chords: Vec<(usize, usize)> = Vec::new();
        for u in 0..n {
            for s in 0..3 {
                let v = m.tn[u][s];
                if v == NONE || (v as usize) < u {
                    continue;
                }
                let vi = v as usize;
                let tree = (forest.parent[vi] == u as u32 && forest.pside[vi] as usize == s)
                    || (forest.parent[u] == v && forest.pside[u] == d.back[u][s]);
                if !tree {
                    chords.push((u, s));
                }
            }
        }
        if chords.len() <= EXHAUSTIVE {
            for g in 1u32..(1 << chords.len()) {
                let (u, s) = chords[g.trailing_zeros() as usize];
                flip_cycle(&m, &d, &forest, &mut x, u, s);
                spent += 4 * n;
                if let Some(c) = best_bend(&m, &d, &x)
                    && c.0.0 < cur.0.0
                {
                    cur = c;
                }
            }
        } else {
            'passes: for _ in 0..PASSES {
                let mut improved = false;
                for star in &stars {
                    toggle_all(&m, &d, &mut x, star);
                    spent += 4 * n;
                    match best_bend(&m, &d, &x) {
                        Some(c) if c.0.0 < cur.0.0 - 1e-12 => {
                            cur = c;
                            improved = true;
                        }
                        _ => toggle_all(&m, &d, &mut x, star),
                    }
                    if spent > budget {
                        break 'passes;
                    }
                }
                for &(u, s) in &chords {
                    flip_cycle(&m, &d, &forest, &mut x, u, s);
                    spent += 4 * n;
                    match best_bend(&m, &d, &x) {
                        Some(c) if c.0.0 < cur.0.0 - 1e-12 => {
                            cur = c;
                            improved = true;
                        }
                        _ => flip_cycle(&m, &d, &forest, &mut x, u, s),
                    }
                    if spent > budget {
                        break 'passes;
                    }
                }
                if !improved || cur.0.0 == 0.0 {
                    break;
                }
            }
        }
        if best.as_ref().is_none_or(|b| cur.0.0 < b.0.0) {
            best = Some(cur);
        }
        if best.as_ref().is_some_and(|b| b.0.0 == 0.0) || spent > budget {
            break;
        }
    }
    (best.map(|(c, (pts, quads))| Dissection { pts, quads, min_sine: c.1 }), spent)
}
