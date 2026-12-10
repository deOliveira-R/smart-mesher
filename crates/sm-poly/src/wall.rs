//! Wall-related measures of a tet mesh: encroached wall triangles (Gabriel test), reflex wall
//! edges, circumcentres outside their region, and the convexity of a circumcentric dual grouped by
//! wall class.
//!
//! A *wall* face is a boundary face or a face between two cells of different regions (cell
//! classification entity). Every measure here is read-only and independent of the thread count:
//! results are produced per fixed chunk and joined in index order.

use crate::geom::{cross, dot, sub};
use crate::measure::{P, circumcentre_side, tet_corners};
use crate::stats::{CHUNK, GENERATOR_TAGS};
use rayon::prelude::*;
use sm_core::EntityId;
use sm_fmath::FMath;
use sm_math::{Point3, Sign, predicates};
use sm_mesh_api::{CellIx, FaceIx, MeshEntityKind, MeshRead, TagValues, VertexIx};
use std::collections::BTreeMap;

/// Default interior-angle threshold of a reflex wall edge, in degrees.
pub const REFLEX_DEG_DEFAULT: f64 = 185.0;

/// Relative width of the near-tie band of the Gabriel test (against the squared radius).
const TIE_REL: f64 = 1e-12;

fn pt(m: &dyn MeshRead, v: VertexIx) -> P {
    let co = m.coords();
    [co.x[v.get()], co.y[v.get()], co.z[v.get()]]
}

fn region(m: &dyn MeshRead, c: CellIx) -> EntityId {
    m.classification(MeshEntityKind::Cell, c.get() as u32).entity
}

/// Test-only per-thread call counters of the wall measures.
#[cfg(test)]
pub(crate) mod probe {
    use std::cell::Cell;
    pub(crate) const IS_WALL: usize = 0;
    pub(crate) const ENCROACHMENT: usize = 1;
    pub(crate) const REFLEX: usize = 2;
    pub(crate) const CC_OUTSIDE: usize = 3;
    thread_local! { static CALLS: [Cell<usize>; 4] = const { [const { Cell::new(0) }; 4] }; }
    pub(crate) fn bump(i: usize) {
        CALLS.with(|c| c[i].set(c[i].get() + 1));
    }
    /// Calls made on this thread: `[is_wall, encroachment, reflex_wall_edges, circumcentre_outside_region]`.
    pub(crate) fn snapshot() -> [usize; 4] {
        CALLS.with(|c| std::array::from_fn(|i| c[i].get()))
    }
}

/// Face `f` is a boundary face or separates two regions.
pub(crate) fn is_wall(m: &dyn MeshRead, f: FaceIx) -> bool {
    #[cfg(test)]
    probe::bump(probe::IS_WALL);
    match m.face_right(f) {
        None => true,
        Some(r) => region(m, m.face_left(f)) != region(m, r),
    }
}

/// Circumcentre and squared circumradius of triangle `abc`; `None` if it is degenerate.
fn tri_circle(a: P, b: P, c: P) -> Option<(P, f64)> {
    let (u, v) = (sub(b, a), sub(c, a));
    let n = cross(u, v);
    let nn = dot(n, n);
    if !(nn > 0.0 && nn.is_finite()) {
        return None;
    }
    let w = cross([dot(u, u) * v[0] - dot(v, v) * u[0], dot(u, u) * v[1] - dot(v, v) * u[1], dot(u, u) * v[2] - dot(v, v) * u[2]], n);
    let o = [w[0] / (2.0 * nn), w[1] / (2.0 * nn), w[2] / (2.0 * nn)];
    Some(([a[0] + o[0], a[1] + o[1], a[2] + o[2]], dot(o, o)))
}

/// Uniform bucket grid over the vertices (CSR, vertices ascending inside a bucket).
struct Grid {
    lo: P,
    ext: P,
    n: [usize; 3],
    start: Vec<u32>,
    items: Vec<u32>,
}

impl Grid {
    fn new(m: &dyn MeshRead) -> Self {
        let co = m.coords();
        let nv = co.x.len();
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for v in 0..nv {
            for (k, x) in [co.x[v], co.y[v], co.z[v]].into_iter().enumerate() {
                lo[k] = lo[k].min(x);
                hi[k] = hi[k].max(x);
            }
        }
        if nv == 0 {
            (lo, hi) = ([0.0; 3], [1.0; 3]);
        }
        let maxe = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max).max(1e-300);
        let ext = [0, 1, 2].map(|k| (hi[k] - lo[k]).max(1e-3 * maxe));
        let s = (ext[0] * ext[1] * ext[2] / (nv as f64 / 2.0).max(1.0)).fm_cbrt();
        let n = [0, 1, 2].map(|k| ((ext[k] / s).ceil() as usize).clamp(1, 256));
        let mut g = Grid { lo, ext, n, start: Vec::new(), items: Vec::new() };
        let mut keyed: Vec<(u32, u32)> = (0..nv).map(|v| (g.bucket([co.x[v], co.y[v], co.z[v]]) as u32, v as u32)).collect();
        keyed.par_sort_unstable();
        g.start = vec![0; n[0] * n[1] * n[2] + 1];
        for (b, _) in &keyed {
            g.start[*b as usize + 1] += 1;
        }
        for i in 0..g.start.len() - 1 {
            g.start[i + 1] += g.start[i];
        }
        g.items = keyed.into_iter().map(|(_, v)| v).collect();
        g
    }

    fn axis(&self, k: usize, x: f64) -> usize {
        let t = ((x - self.lo[k]) / self.ext[k] * self.n[k] as f64).floor();
        if t.is_nan() { 0 } else { (t.max(0.0) as usize).min(self.n[k] - 1) }
    }

    fn bucket(&self, p: P) -> usize {
        (self.axis(2, p[2]) * self.n[1] + self.axis(1, p[1])) * self.n[0] + self.axis(0, p[0])
    }

    /// Vertices in the buckets touching the box `centre +- r`, in bucket order.
    fn for_box(&self, c: P, r: f64, mut f: impl FnMut(u32)) {
        let rng = |k: usize| (self.axis(k, c[k] - r), self.axis(k, c[k] + r));
        let (x, y, z) = (rng(0), rng(1), rng(2));
        for iz in z.0..=z.1 {
            for iy in y.0..=y.1 {
                for ix in x.0..=x.1 {
                    let b = (iz * self.n[1] + iy) * self.n[0] + ix;
                    for &v in &self.items[self.start[b] as usize..self.start[b + 1] as usize] {
                        f(v);
                    }
                }
            }
        }
    }
}

/// Result of the Gabriel test over all wall triangles.
pub(crate) struct Encroachment {
    pub pairs: Vec<(FaceIx, VertexIx)>,
    pub wall_triangles: usize,
    /// Wall triangles with no clear encroacher but a node within the near-tie band of the ball.
    pub near_ties: usize,
}

/// Per chunk: encroached pairs, wall triangles, near ties.
type ChunkResult = (Vec<(FaceIx, VertexIx)>, usize, usize);

pub(crate) fn encroachment(m: &dyn MeshRead) -> Encroachment {
    #[cfg(test)]
    probe::bump(probe::ENCROACHMENT);
    let nf = m.count(MeshEntityKind::Face);
    let grid = Grid::new(m);
    // per chunk: (pairs, wall triangles, near ties)
    let parts: Vec<ChunkResult> = (0..nf.div_ceil(CHUNK))
        .into_par_iter()
        .map(|k| {
            let (mut pairs, mut walls, mut ties) = (Vec::new(), 0, 0);
            for f in k * CHUNK..((k + 1) * CHUNK).min(nf) {
                let f = FaceIx::new(f);
                let fv = m.face_vertices(f);
                if fv.len() != 3 || !is_wall(m, f) {
                    continue;
                }
                walls += 1;
                let Some((c0, r2)) = tri_circle(pt(m, fv[0]), pt(m, fv[1]), pt(m, fv[2])) else { continue };
                let (mut best, mut tie): (Option<(f64, u32)>, bool) = (None, false);
                let tol = TIE_REL * r2;
                grid.for_box(c0, r2.sqrt() * (1.0 + 1e-9), |v| {
                    let vi = VertexIx::new(v as usize);
                    if fv.contains(&vi) {
                        return;
                    }
                    let d2 = dot(sub(pt(m, vi), c0), sub(pt(m, vi), c0));
                    if d2 < r2 - tol {
                        if best.is_none_or(|b| (d2, v) < b) {
                            best = Some((d2, v));
                        }
                    } else if d2 <= r2 + tol {
                        tie = true;
                    }
                });
                match best {
                    Some((_, v)) => pairs.push((f, VertexIx::new(v as usize))),
                    None => ties += usize::from(tie),
                }
            }
            (pairs, walls, ties)
        })
        .collect();
    let mut out = Encroachment { pairs: Vec::new(), wall_triangles: 0, near_ties: 0 };
    for (p, w, t) in parts {
        out.pairs.extend(p);
        out.wall_triangles += w;
        out.near_ties += t;
    }
    out
}

/// The wall triangles of `m` that are encroached, each with its encroaching node.
///
/// A wall triangle (a boundary face or a face between two regions) is encroached when some mesh
/// node, not a corner of it, lies strictly inside its diametral ball (the smallest ball through
/// its corners, the Gabriel test). The test runs on the assembled mesh, so it also sees nodes on
/// the other side of an interface. Of several encroaching nodes the one nearest to the ball
/// centre is reported (lowest index on a tie). The result is sorted by face index.
///
/// The test is a filtered float test: nodes within a relative `1e-12` of the sphere (cospherical
/// lattices) are treated as not encroaching; [`DualEligibility::encroached_near_ties`]
/// counts the triangles that have such a node and no clear one.
///
/// [`DualEligibility::encroached_near_ties`]: crate::DualEligibility::encroached_near_ties
pub fn encroached_wall_triangles(m: &dyn MeshRead) -> Vec<(FaceIx, VertexIx)> {
    encroachment(m).pairs
}

/// A reflex wall edge: a mesh edge where one region's interior angle exceeds the threshold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReflexEdge {
    /// The edge, lower vertex index first.
    pub edge: [VertexIx; 2],
    /// The region whose wedge at the edge is reflex.
    pub region: EntityId,
    /// Interior angle of that wedge in degrees (sum of the dihedral angles of its tets).
    pub angle_deg: f64,
}

fn dihedral(a: P, b: P, c: P, d: P) -> f64 {
    let e = sub(b, a);
    let ee = dot(e, e);
    let perp = |p: P| {
        let q = sub(p, a);
        let t = dot(q, e) / ee;
        [q[0] - t * e[0], q[1] - t * e[1], q[2] - t * e[2]]
    };
    let (u, w) = (perp(c), perp(d));
    let s = dot(cross(u, w), e) / ee.sqrt();
    s.abs().fm_atan2(dot(u, w)).to_degrees()
}

/// Reflex wall edges of an all-tet mesh: pairs (edge, region) where the region's wedge at the
/// edge is bounded by walls on both sides (not a closed fan around an interior edge) and its
/// interior angle exceeds `threshold_deg`. Each connected wedge of one region counts once.
/// Sorted by edge, then region. Non-tet cells are ignored.
pub fn reflex_wall_edges(m: &dyn MeshRead, threshold_deg: f64) -> Vec<ReflexEdge> {
    #[cfg(test)]
    probe::bump(probe::REFLEX);
    let nc = m.count(MeshEntityKind::Cell);
    let mut keyed: Vec<(u32, u32, u32)> = Vec::with_capacity(nc * 6);
    for c in 0..nc {
        if let Some(t) = tet_corners(m, CellIx::new(c)) {
            for i in 0..4 {
                for j in i + 1..4 {
                    let (a, b) = (t[i].get() as u32, t[j].get() as u32);
                    keyed.push((a.min(b), a.max(b), c as u32));
                }
            }
        }
    }
    keyed.par_sort_unstable();
    let mut starts: Vec<usize> =
        (0..keyed.len()).filter(|&i| i == 0 || (keyed[i].0, keyed[i].1) != (keyed[i - 1].0, keyed[i - 1].1)).collect();
    starts.push(keyed.len());
    let groups: Vec<Vec<ReflexEdge>> =
        (0..starts.len() - 1).into_par_iter().map(|g| reflex_of_edge(m, &keyed[starts[g]..starts[g + 1]], threshold_deg)).collect();
    groups.into_iter().flatten().collect()
}

/// Wedges of one edge, given its tets (`(a, b, cell)` rows).
fn reflex_of_edge(m: &dyn MeshRead, rows: &[(u32, u32, u32)], threshold_deg: f64) -> Vec<ReflexEdge> {
    let (a, b) = (VertexIx::new(rows[0].0 as usize), VertexIx::new(rows[0].1 as usize));
    // other two corners of each tet
    let tets: Vec<(CellIx, [VertexIx; 2])> = rows
        .iter()
        .filter_map(|r| {
            let c = CellIx::new(r.2 as usize);
            let t = tet_corners(m, c)?;
            let o: Vec<VertexIx> = t.iter().copied().filter(|v| *v != a && *v != b).collect();
            Some((c, [o[0], o[1]]))
        })
        .collect();
    let regions: Vec<EntityId> = tets.iter().map(|t| region(m, t.0)).collect();
    // union-find over tets sharing a face through the edge, within one region
    let mut parent: Vec<usize> = (0..tets.len()).collect();
    fn find(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let mut links = vec![0usize; tets.len()];
    for i in 0..tets.len() {
        for j in i + 1..tets.len() {
            if tets[i].1.iter().any(|v| tets[j].1.contains(v)) && regions[i] == regions[j] {
                let (ri, rj) = (find(&mut parent, i), find(&mut parent, j));
                parent[ri.max(rj)] = ri.min(rj);
                links[i] += 1;
                links[j] += 1;
            }
        }
    }
    let (pa, pb) = (pt(m, a), pt(m, b));
    let mut out = Vec::new();
    let mut seen: Vec<usize> = Vec::new();
    for (i, reg) in regions.iter().enumerate() {
        let root = find(&mut parent, i);
        if seen.contains(&root) {
            continue;
        }
        seen.push(root);
        let members: Vec<usize> = (0..tets.len()).filter(|&j| find(&mut parent, j) == root).collect();
        // A closed fan has every tet linked to two neighbours; an open one has two tets with one.
        if members.iter().all(|&j| links[j] == 2) {
            continue;
        }
        let angle: f64 = members.iter().map(|&j| dihedral(pa, pb, pt(m, tets[j].1[0]), pt(m, tets[j].1[1]))).sum();
        if angle > threshold_deg {
            out.push(ReflexEdge { edge: [a, b], region: *reg, angle_deg: angle });
        }
    }
    out.sort_by_key(|r| r.region);
    out
}

/// The circumcentre of tet `c` is outside the region of `c`, judged by walking from the tet
/// centroid towards the circumcentre through tets of the same region.
///
/// Exits through a wall face of `c` itself use the exact predicate of
/// [`dual_eligibility`](crate::dual_eligibility); further steps test the rounded circumcentre with
/// the exact `orient3d` predicate. A walk that does not end in a step bound counts as outside.
pub(crate) fn circumcentre_outside_region(m: &dyn MeshRead, c: CellIx) -> bool {
    #[cfg(test)]
    probe::bump(probe::CC_OUTSIDE);
    let Some(t) = tet_corners(m, c) else { return false };
    let p = t.map(|v| pt(m, v));
    let Some(q) = tet_circumcentre(p) else { return false };
    let g = [0, 1, 2].map(|k| 0.25 * (p[0][k] + p[1][k] + p[2][k] + p[3][k]));
    let reg = region(m, c);
    let (mut cur, mut from) = (c, None::<FaceIx>);
    let mut first = true;
    let bound = m.count(MeshEntityKind::Cell) + 8;
    for _ in 0..bound {
        let Some(tc) = tet_corners(m, cur) else { return true };
        let mut exit: Option<(f64, FaceIx, Option<CellIx>)> = None;
        for sf in m.cell_faces(cur) {
            let f = sf.face();
            if Some(f) == from {
                continue;
            }
            let fv = m.face_vertices(f);
            let Some(d) = tc.iter().copied().find(|v| !fv.contains(v)) else { continue };
            let (a, b, cc) = (pt(m, fv[0]), pt(m, fv[1]), pt(m, fv[2]));
            let out = if first {
                circumcentre_side(a, b, cc, pt(m, d)) == Sign::Negative
            } else {
                let p3 = |x: P| Point3::new(x[0], x[1], x[2]);
                let (so, sd) =
                    (predicates::orient3d(p3(a), p3(b), p3(cc), p3(q)), predicates::orient3d(p3(a), p3(b), p3(cc), p3(pt(m, d))));
                so != Sign::Zero && so != sd
            };
            if !out {
                continue;
            }
            // parameter along g -> q where the segment meets the face plane
            let n = cross(sub(b, a), sub(cc, a));
            let (dg, dq) = (dot(n, sub(g, a)), dot(n, sub(q, a)));
            let s = if dg == dq { 0.0 } else { dg / (dg - dq) };
            if exit.is_none_or(|e| s < e.0) {
                exit = Some((s, f, m.across(*sf)));
            }
        }
        let Some((_, f, next)) = exit else { return false };
        match next {
            Some(n) if region(m, n) == reg => {
                cur = n;
                from = Some(f);
                first = false;
            }
            _ => return true,
        }
    }
    true
}

fn tet_circumcentre(p: [P; 4]) -> Option<P> {
    let (b, c, d) = (sub(p[1], p[0]), sub(p[2], p[0]), sub(p[3], p[0]));
    let det = dot(b, cross(c, d));
    if !(det.abs() > 0.0 && det.is_finite()) {
        return None;
    }
    let (cd, db, bc) = (cross(c, d), cross(d, b), cross(b, c));
    let k = 1.0 / (2.0 * det);
    let o = [0, 1, 2].map(|i| (dot(b, b) * cd[i] + dot(c, c) * db[i] + dot(d, d) * bc[i]) * k);
    Some([p[0][0] + o[0], p[0][1] + o[1], p[0][2] + o[2]])
}

/// Convexity facts of one group of dual cells.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ConvexityGroup {
    /// Cells in the group.
    pub cells: usize,
    /// Cells that are convex in the `sm-rt` sense.
    pub convex: usize,
    /// Largest `cell_convexity` metric of the group (0 if empty).
    pub max_convexity: f64,
}

/// Convexity of a circumcentric dual by the class of its generator, see
/// [`convexity_by_wall_class`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WallClassConvexity {
    /// Cells whose generator is a corner of a wall face of the source mesh.
    pub wall_node: ConvexityGroup,
    /// All other cells (`wall_node` and `interior` partition the cells).
    pub interior: ConvexityGroup,
    /// The subset of `wall_node` whose generator is an end of a reflex wall edge.
    pub reflex_edge: ConvexityGroup,
}

/// Convexity of the cells of a circumcentric dual `poly` of `source`, grouped by what the cell's
/// generator touches: a wall node, a reflex wall edge ([`reflex_wall_edges`] at `reflex_deg`), or
/// neither. Convexity is `sm_quality::cell_convexity` with planarity tolerance `planarity_tol`.
///
/// Returns `None` if `poly` has no [`GENERATOR_TAGS`] columns or a generator is not bitwise a node
/// of `source` (a dual of another mesh, or a dual with split cells that lost its generators).
pub fn convexity_by_wall_class(
    source: &dyn MeshRead,
    poly: &dyn MeshRead,
    reflex_deg: f64,
    planarity_tol: f64,
) -> Option<WallClassConvexity> {
    let nc = poly.count(MeshEntityKind::Cell);
    let col = |k: usize| match &poly.tag(MeshEntityKind::Cell, GENERATOR_TAGS[k])?.values {
        TagValues::F64(v) if v.len() == nc => Some(v),
        _ => None,
    };
    let (gx, gy, gz) = (col(0)?, col(1)?, col(2)?);
    let co = source.coords();
    let by_pos: BTreeMap<[u64; 3], usize> =
        (0..co.x.len()).map(|v| ([co.x[v].to_bits(), co.y[v].to_bits(), co.z[v].to_bits()], v)).collect();
    let mut wall = vec![false; co.x.len()];
    for f in 0..source.count(MeshEntityKind::Face) {
        let f = FaceIx::new(f);
        if is_wall(source, f) {
            for v in source.face_vertices(f) {
                wall[v.get()] = true;
            }
        }
    }
    let mut reflex = vec![false; co.x.len()];
    for r in reflex_wall_edges(source, reflex_deg) {
        reflex[r.edge[0].get()] = true;
        reflex[r.edge[1].get()] = true;
    }
    let mut cls = Vec::with_capacity(nc);
    for c in 0..nc {
        cls.push(*by_pos.get(&[gx[c].to_bits(), gy[c].to_bits(), gz[c].to_bits()])?);
    }
    let rows: Vec<(f64, bool)> = (0..nc)
        .into_par_iter()
        .map(|c| {
            let x = sm_quality::cell_convexity(poly, CellIx::new(c), planarity_tol);
            (if x.convexity.is_finite() { x.convexity } else { 0.0 }, x.convex)
        })
        .collect();
    let mut out = WallClassConvexity::default();
    for (c, (cv, convex)) in rows.into_iter().enumerate() {
        let v = cls[c];
        let add = |g: &mut ConvexityGroup| {
            g.cells += 1;
            g.convex += usize::from(convex);
            g.max_convexity = g.max_convexity.max(cv);
        };
        add(if wall[v] { &mut out.wall_node } else { &mut out.interior });
        if reflex[v] {
            add(&mut out.reflex_edge);
        }
    }
    Some(out)
}
