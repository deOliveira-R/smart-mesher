//! Tolerance sewing of sheets (`repair: "tolerant"`).
//!
//! Sheets that reach the repair are candidates one by one; a face that was displaced a little
//! from the sheet it should close stays a sheet of its own. Here free straight edges of
//! different sheets are paired when their end points match within `sew_tol` (mutually unique
//! partner, opposite use). Each pair becomes one edge, matched vertices move to their midpoint,
//! and the sheets of a connected group merge into one. Lines through moved vertices and planes of
//! faces with a moved vertex are refit; a group whose moves exceed `sew_tol`, that touches a
//! curved edge or a non-planar face with a moved vertex, or whose refit planes would deviate
//! from their vertices by more than `weld_tol`, is left as it was (the cap path decides then).

use std::collections::BTreeMap;

use sm_core::Point3;
use sm_geom_api::{CurveDef, Frame, Interval, Line, Plane, SurfaceDef};
use sm_topo_api::Sense;

use crate::model::{Coedge, CurveRec, Edge, Face, Note, NoteCode, Shell, Solid, SolidKind, SurfaceRec, Vertex};

/// Default `sew_tol` as a fraction of the bounding diagonal.
const DEFAULT_FRACTION: f64 = 1e-4;

/// A free edge of a sheet: traversal end points `a -> b` as the sheet's face uses it.
struct Free {
    solid: usize,
    edge: usize,
    /// Vertex indices of the traversal start and end.
    va: usize,
    vb: usize,
    a: Point3,
    b: Point3,
}

struct Pair {
    e: usize,
    f: usize,
    dist: f64,
}

fn uf_find(p: &mut [usize], mut x: usize) -> usize {
    while p[x] != x {
        p[x] = p[p[x]];
        x = p[x];
    }
    x
}

fn uf_union(p: &mut [usize], a: usize, b: usize) {
    let (ra, rb) = (uf_find(p, a), uf_find(p, b));
    if ra != rb {
        p[ra.max(rb)] = ra.min(rb);
    }
}

fn cell_of(p: Point3, cell: f64) -> (i64, i64, i64) {
    ((p.x / cell).floor() as i64, (p.y / cell).floor() as i64, (p.z / cell).floor() as i64)
}

/// Sew the sheets of `solids` that pair up; merged solids replace the first of their group and
/// the others are removed. One `step.sewn` note per edge pair.
pub(crate) fn sew_sheets(solids: &mut Vec<Solid>, sew_tol: Option<f64>, weld_tol: f64, notes: &mut Vec<Note>) {
    let cand: Vec<usize> = (0..solids.len()).filter(|&i| solids[i].kind == SolidKind::Sheet && solids[i].shells.len() == 1).collect();
    if cand.len() < 2 {
        return;
    }
    let tol = sew_tol.unwrap_or_else(|| {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for &i in &cand {
            for v in &solids[i].vertices {
                for (k, x) in [v.point.x, v.point.y, v.point.z].into_iter().enumerate() {
                    lo[k] = lo[k].min(x);
                    hi[k] = hi[k].max(x);
                }
            }
        }
        let d = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2)).sqrt();
        (DEFAULT_FRACTION * d).max(weld_tol)
    });
    if !(tol.is_finite() && tol > 0.0) {
        return;
    }
    // Free straight edges, used once net, in solid then edge order.
    let mut free: Vec<Free> = Vec::new();
    for &si in &cand {
        let s = &solids[si];
        let mut net: BTreeMap<usize, i64> = BTreeMap::new();
        for &fi in &s.shells[0].faces {
            for lp in &s.faces[fi].loops {
                for c in lp {
                    *net.entry(c.edge).or_default() += if c.sense == Sense::Forward { 1 } else { -1 };
                }
            }
        }
        for (ei, n) in net {
            let e = &s.edges[ei];
            if n.abs() != 1 || e.start == e.end || !matches!(s.curves[e.curve].def, CurveDef::Line(_)) {
                continue;
            }
            let (va, vb) = if n > 0 { (e.start, e.end) } else { (e.end, e.start) };
            let (a, b) = (s.vertices[va].point, s.vertices[vb].point);
            if (b - a).norm() > 2.0 * tol {
                free.push(Free { solid: si, edge: ei, va, vb, a, b });
            }
        }
    }
    // Partners: the other edge ends where this starts and starts where this ends.
    let mut grid: BTreeMap<(i64, i64, i64), Vec<usize>> = BTreeMap::new();
    for (k, f) in free.iter().enumerate() {
        grid.entry(cell_of(f.b, tol)).or_default().push(k);
    }
    let partners: Vec<Vec<usize>> = free
        .iter()
        .map(|e| {
            let (cx, cy, cz) = cell_of(e.a, tol);
            let mut out = Vec::new();
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let Some(v) = grid.get(&(cx + dx, cy + dy, cz + dz)) else { continue };
                        for &j in v {
                            let f = &free[j];
                            if f.solid != e.solid && (f.b - e.a).norm() <= tol && (f.a - e.b).norm() <= tol {
                                out.push(j);
                            }
                        }
                    }
                }
            }
            out.sort_unstable();
            out
        })
        .collect();
    let pairs: Vec<Pair> = (0..free.len())
        .filter_map(|k| {
            let [j] = partners[k][..] else { return None };
            (j > k && partners[j][..] == [k]).then(|| Pair {
                e: k,
                f: j,
                dist: (free[j].b - free[k].a).norm().max((free[j].a - free[k].b).norm()),
            })
        })
        .collect();
    if pairs.is_empty() {
        return;
    }
    // Groups of sheets joined by pairs.
    let mut sp: Vec<usize> = (0..solids.len()).collect();
    for p in &pairs {
        uf_union(&mut sp, free[p.e].solid, free[p.f].solid);
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &i in &cand {
        let r = uf_find(&mut sp, i);
        groups.entry(r).or_default().push(i);
    }
    let mut remove: Vec<usize> = Vec::new();
    let mut merged_at: BTreeMap<usize, Solid> = BTreeMap::new();
    let mut sewn_notes: Vec<Note> = Vec::new();
    for members in groups.values().filter(|m| m.len() > 1) {
        let gp: Vec<&Pair> = pairs.iter().filter(|p| members.contains(&free[p.e].solid)).collect();
        if let Some((solid, max_move)) = merge_group(solids, members, &free, &gp, tol, weld_tol) {
            for p in &gp {
                let (e, f) = (&free[p.e], &free[p.f]);
                let (ide, idf) = (solids[e.solid].edges[e.edge].id, solids[f.solid].edges[f.edge].id);
                sewn_notes.push(Note::warn(
                    NoteCode::Sewn,
                    format!(
                        "sewed edge #{ide} to edge #{idf} (distance {:.6e}; vertices moved by at most {max_move:.6e}, sew_tol {tol:.6e})",
                        p.dist
                    ),
                    vec![ide, idf],
                ));
            }
            remove.extend(members.iter().skip(1));
            merged_at.insert(members[0], solid);
        }
    }
    for (i, s) in merged_at {
        solids[i] = s;
    }
    remove.sort_unstable();
    for i in remove.into_iter().rev() {
        solids.remove(i);
    }
    notes.extend(sewn_notes);
}

/// Merge the sheets `members` along `pairs`; `None` when the group cannot be sewn within the
/// rules of the module doc. Also returns the largest vertex move.
fn merge_group(solids: &[Solid], members: &[usize], free: &[Free], pairs: &[&Pair], tol: f64, weld_tol: f64) -> Option<(Solid, f64)> {
    // Global vertex numbering over the members.
    let mut base: BTreeMap<usize, usize> = BTreeMap::new();
    let mut owner: Vec<usize> = Vec::new();
    for &m in members {
        base.insert(m, owner.len());
        owner.extend(std::iter::repeat_n(m, solids[m].vertices.len()));
    }
    let total = owner.len();
    let gv = |solid: usize, v: usize| base[&solid] + v;
    let vertex = |g: usize| &solids[owner[g]].vertices[g - base[&owner[g]]];
    let mut vp: Vec<usize> = (0..total).collect();
    for p in pairs {
        let (e, f) = (&free[p.e], &free[p.f]);
        uf_union(&mut vp, gv(e.solid, e.va), gv(f.solid, f.vb));
        uf_union(&mut vp, gv(e.solid, e.vb), gv(f.solid, f.va));
    }
    // Clusters: mean position; no two vertices of one sheet in a cluster.
    let mut clusters: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for g in 0..total {
        let r = uf_find(&mut vp, g);
        clusters.entry(r).or_default().push(g);
    }
    let mut new_pos: Vec<Point3> = (0..total).map(|g| vertex(g).point).collect();
    let mut moved = vec![false; total];
    let mut max_move = 0.0f64;
    for c in clusters.values().filter(|c| c.len() > 1) {
        let k = c.len() as f64;
        let mean = Point3::new(
            c.iter().map(|&g| vertex(g).point.x).sum::<f64>() / k,
            c.iter().map(|&g| vertex(g).point.y).sum::<f64>() / k,
            c.iter().map(|&g| vertex(g).point.z).sum::<f64>() / k,
        );
        let mut owners: Vec<usize> = c.iter().map(|&g| owner[g]).collect();
        owners.sort_unstable();
        if owners.windows(2).any(|w| w[0] == w[1]) {
            return None;
        }
        for &g in c {
            let d = (vertex(g).point - mean).norm();
            if d > tol {
                return None;
            }
            max_move = max_move.max(d);
            new_pos[g] = mean;
            moved[g] = d > 0.0;
        }
    }
    // Merged vertices: one per cluster, ordered by the lowest global index.
    let mut vert_of = vec![usize::MAX; total];
    let mut vertices: Vec<Vertex> = Vec::new();
    for (&root, c) in &clusters {
        let id = c.iter().map(|&g| vertex(g).id).min().unwrap_or(0);
        for &g in c {
            vert_of[g] = vertices.len();
        }
        vertices.push(Vertex { id, point: new_pos[root] });
    }
    // Edges: the second edge of a pair folds into the first.
    let mut fold: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();
    for p in pairs {
        fold.insert((free[p.f].solid, free[p.f].edge), (free[p.e].solid, free[p.e].edge));
    }
    let mut edge_of: BTreeMap<(usize, usize), (usize, Sense)> = BTreeMap::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut curves: Vec<CurveRec> = Vec::new();
    let mut curve_of: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for &m in members {
        let s = &solids[m];
        for (ei, e) in s.edges.iter().enumerate() {
            if fold.contains_key(&(m, ei)) {
                continue;
            }
            let (gs, ge) = (gv(m, e.start), gv(m, e.end));
            let ci = *curve_of.entry((m, e.curve)).or_insert_with(|| {
                curves.push(s.curves[e.curve].clone());
                curves.len() - 1
            });
            let mut ne = Edge { start: vert_of[gs], end: vert_of[ge], curve: ci, ..e.clone() };
            if moved[gs] || moved[ge] {
                // Only a straight edge can follow its moved end points.
                if !matches!(s.curves[e.curve].def, CurveDef::Line(_)) || e.start == e.end {
                    return None;
                }
                let (p, q) = (new_pos[gs], new_pos[ge]);
                let line = Line::new(p, q - p).ok()?;
                curves.push(CurveRec { id: s.curves[e.curve].id, def: CurveDef::Line(line) });
                ne.curve = curves.len() - 1;
                ne.range = Interval::new(0.0, (q - p).norm());
                ne.sense = Sense::Forward;
            }
            edge_of.insert((m, ei), (edges.len(), Sense::Forward));
            edges.push(ne);
        }
    }
    for (&(fm, fe), &(em, ee)) in &fold {
        let (ni, _) = edge_of[&(em, ee)];
        let (se, sf) = (&solids[em].edges[ee], &solids[fm].edges[fe]);
        // Same stored direction when the start vertices fell into one cluster.
        let same = vert_of[gv(em, se.start)] == vert_of[gv(fm, sf.start)];
        edge_of.insert((fm, fe), (ni, if same { Sense::Forward } else { Sense::Reversed }));
        edges[ni].merged.push(sf.id);
        edges[ni].merged.extend(sf.merged.iter().copied());
        edges[ni].merged.sort_unstable();
        edges[ni].merged.dedup();
    }
    // Faces, with their surfaces (refit when a vertex moved off the plane).
    let mut surfaces: Vec<SurfaceRec> = Vec::new();
    let mut surf_of: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut faces: Vec<Face> = Vec::new();
    // Per face: owner sheet and merged vertex positions (for the coincidence check).
    let mut shapes: Vec<(usize, Vec<Point3>)> = Vec::new();
    for &m in members {
        let s = &solids[m];
        for &fi in &s.shells[0].faces {
            let f = &s.faces[fi];
            let loops: Vec<Vec<Coedge>> = f
                .loops
                .iter()
                .map(|lp| {
                    lp.iter()
                        .map(|c| {
                            let (ni, rel) = edge_of[&(m, c.edge)];
                            Coedge { edge: ni, sense: if rel == Sense::Forward { c.sense } else { c.sense.flip() } }
                        })
                        .collect()
                })
                .collect();
            let start_of = |c: &Coedge| {
                let e = &s.edges[c.edge];
                gv(m, if c.sense == Sense::Forward { e.start } else { e.end })
            };
            let gverts: Vec<usize> = f.loops.iter().flatten().map(start_of).collect();
            let rec = &s.surfaces[f.surface];
            let mut keep = |surfaces: &mut Vec<SurfaceRec>| {
                *surf_of.entry((m, f.surface)).or_insert_with(|| {
                    surfaces.push(rec.clone());
                    surfaces.len() - 1
                })
            };
            let si = if !gverts.iter().any(|&g| moved[g]) {
                keep(&mut surfaces)
            } else {
                let SurfaceDef::Plane(pl) = &rec.def else { return None };
                let pts: Vec<Point3> = gverts.iter().map(|&g| new_pos[g]).collect();
                let extent = pts.iter().map(|p| (*p - pts[0]).norm()).fold(0.0f64, f64::max);
                let dev = |pl: &Plane| pts.iter().map(|p| (*p - pl.frame.origin).dot(pl.frame.z).abs()).fold(0.0f64, f64::max);
                if dev(pl) <= 1e-12 * extent.max(1.0) {
                    // The vertices moved within the plane.
                    keep(&mut surfaces)
                } else {
                    let outer: Vec<Point3> = f.loops[0].iter().map(|c| new_pos[start_of(c)]).collect();
                    let mut n = [0.0f64; 3];
                    for i in 0..outer.len() {
                        let (p, q) = (outer[i], outer[(i + 1) % outer.len()]);
                        n[0] += (p.y - q.y) * (p.z + q.z);
                        n[1] += (p.z - q.z) * (p.x + q.x);
                        n[2] += (p.x - q.x) * (p.y + q.y);
                    }
                    let mut nv = sm_core::Vector3::new(n[0], n[1], n[2]);
                    if nv.dot(pl.frame.z) < 0.0 {
                        nv = nv * -1.0;
                    }
                    let k = outer.len() as f64;
                    let c = Point3::new(
                        outer.iter().map(|p| p.x).sum::<f64>() / k,
                        outer.iter().map(|p| p.y).sum::<f64>() / k,
                        outer.iter().map(|p| p.z).sum::<f64>() / k,
                    );
                    let np = Plane { frame: Frame::from_zx(c, nv, pl.frame.x).ok()? };
                    if dev(&np) > weld_tol.max(1e-9 * extent) {
                        return None;
                    }
                    surfaces.push(SurfaceRec { id: rec.id, def: SurfaceDef::Plane(np) });
                    surfaces.len() - 1
                }
            };
            shapes.push((m, gverts.iter().map(|&g| new_pos[g]).collect()));
            faces.push(Face { id: f.id, surface: si, sense: f.sense, loops, shell: 0 });
        }
    }
    if has_coincident_faces(&shapes, tol) {
        return None;
    }
    faces.sort_by_key(|f| f.id);
    let first = &solids[members[0]];
    let id = members.iter().map(|&m| solids[m].id).min()?;
    let shell = Shell { id: first.shells[0].id, kind: first.shells[0].kind, faces: (0..faces.len()).collect() };
    let mut out = Solid {
        id,
        instance: first.instance,
        name: first.name.clone(),
        kind: SolidKind::Sheet,
        units: first.units.clone(),
        vertices,
        curves,
        surfaces,
        edges,
        faces,
        shells: vec![shell],
    };
    compact_curves(&mut out);
    Some((out, max_move))
}

/// Faces of different sheets whose vertices coincide within `tol` as sets: two bodies that only
/// touch (or back-to-back walls), which sewing would fuse into internal faces.
fn has_coincident_faces(shapes: &[(usize, Vec<Point3>)], tol: f64) -> bool {
    let near = |a: &[Point3], b: &[Point3]| a.iter().all(|p| b.iter().any(|q| (*p - *q).norm() <= tol));
    let mut order: Vec<usize> = (0..shapes.len()).collect();
    let key = |i: usize| shapes[i].1.iter().map(|p| p.x).sum::<f64>() / shapes[i].1.len().max(1) as f64;
    order.sort_by(|&a, &b| key(a).total_cmp(&key(b)));
    for (k, &i) in order.iter().enumerate() {
        for &j in &order[k + 1..] {
            if key(j) - key(i) > tol {
                break;
            }
            if shapes[i].0 != shapes[j].0 && near(&shapes[i].1, &shapes[j].1) && near(&shapes[j].1, &shapes[i].1) {
                return true;
            }
        }
    }
    false
}

/// Drop the curves no edge refers to (replaced lines, folded edges).
fn compact_curves(s: &mut Solid) {
    let mut map = vec![usize::MAX; s.curves.len()];
    let mut kept: Vec<CurveRec> = Vec::new();
    for e in &mut s.edges {
        if map[e.curve] == usize::MAX {
            map[e.curve] = kept.len();
            kept.push(s.curves[e.curve].clone());
        }
        e.curve = map[e.curve];
    }
    s.curves = kept;
}
