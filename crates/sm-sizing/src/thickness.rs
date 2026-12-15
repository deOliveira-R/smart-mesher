//! The opt-in `"thickness"` size function: [`curvature`](crate::curvature) plus a cap of
//! `width / k` on every face whose narrowest width is small.
//!
//! | parameter | meaning |
//! |---|---|
//! | `k` | the face cap is `max(width / k, h_min)` (default [`DEFAULT_K`] = 0.25: four widths, see below) |
//! | the `curvature` ones | `tol`, `h_max`, optional `angle`, `h_min`, `grade`, `samples` (`grade: "off"` is refused: the cap needs a graded field) |
//!
//! **Width of a face** ([`face_width`]): the least perpendicular distance from a point of one edge
//! to another edge of the same face that does not share a vertex with it (so the two circles of
//! an annulus, or the opposite sides of a rectangle, but never two sides that meet at a corner).
//! A sample counts only if its closest point on the other edge's curve lies inside that edge's
//! parameter range (a perpendicular foot) and farther than the face's modelling tolerance (a
//! length, `tolerance_of`) from both end points; a sample whose nearest point is an end point,
//! or within that tolerance of one, is ignored. The exception is a full-period edge (a closed
//! circle or ellipse): its seam is not an end, so every foot counts. So two edges separated by a short edge (a chamfer, a fillet strip, a split arc,
//! one facet of a polygonal boundary) are not a thin face: a short edge or a sharp corner is a
//! defeaturing matter. Points are sampled on the first edge (33 per edge, end points included)
//! and measured to the exact second curve, so concentric circles and parallel lines are exact
//! (`r_out - r_in`, `min(w, L)`); for other curves the sampling can only overestimate. A face with no such pair (a disc, a triangle) has no width
//! and no cap.
//!
//! **Choosing `k` and `tol`.** The largest uniform size that meshed the gap annulus of the pin decks
//! was four widths (five failed), so the default is `k = 0.25`. The cap resolves the *end faces* of
//! a thin volume only; its side walls (the concentric gap cylinders, wide faces with no cap) are
//! sized by `tol`: with `tol` above the gap (0.0041 against a 0.0084 gap) a finer `k` (0.5, 1) was
//! refused or hit a `to_poly` assertion, with `tol` about 0.00035 (the chord rule gives about four
//! widths on the gap walls) `k = 0.5` and `k = 0.25` both meshed. Give `tol` so that
//! `2 sqrt(tol (2R - tol))` is at most four widths of the gaps you want resolved.
//!
//! **The cap is local.** Only faces with `max(width / k, h_min) < h_max` get one. On a planar
//! face the term is `cap + grade * dist(p, face)` with the trimmed face itself (even-odd test of
//! the edge polylines, 256 segments per edge), so the field is `cap` on the face (up to the
//! chord error of the polylines at the rim) and graded outside; the result is the minimum of that
//! and the `curvature` field, never above either. A non-planar thin face imposes `cap` on samples
//! of its edges (spacing at most `cap`, at most 2048 per edge) with the same grade.
//!
//! **Exact distance near the rim.** The polygon is inscribed in the true boundary, so a point on
//! the rim would measure up to one sagitta away and the field would have a 256-tooth sawtooth
//! there. Within four sagittas of the polygon (the largest sagitta over the chords of the face)
//! the in-plane distance is therefore measured to the arcs of the nearest chord and its two
//! neighbours, and a point between a chord and its arc counts as on the other side of the true
//! boundary than the polygon says. Each arc is the circle through the chord's end points and the
//! curve's point at the middle of the chord's parameter span:
//!
//! - a **circle** edge: the arc is the edge itself, so the distance is exact to rounding (a few
//!   1e-16 relative; the tests assert 1e-12 of the field);
//! - an **ellipse** or **spline** (or any smooth curve): a second-order fit. The error of the arc
//!   against the curve is the error of a circle interpolating three points, at most
//!   `chord^3 * max|dk/ds| / 20` plus fourth-order terms (`chord` the chord length, `dk/ds` the
//!   derivative of the curvature along the arc length). For an ellipse of semi-axes 1 and 0.6 the
//!   bound is 4.4e-6 and the measured error 1.6e-7 (the chord sagitta is 1.5e-4); the tests assert
//!   the bound for an ellipse and for a closed cubic B-spline (the field carries it times `grade`);
//! - a **line**, or a chord whose three points are collinear to rounding: a straight chord, which
//!   is exact;
//! - a chord on which the curve inflects or is not a minor arc (the fitted centre is not on the
//!   other side of the chord from the middle point), or where the fit is not finite: **the chord
//!   itself**, as before this change (error up to the sagitta of that chord, no worse than the
//!   polygon);
//! - beyond four sagittas from the polygon the chords are used, so the chord sawtooth remains
//!   there (it is not corrected where the field is not needed to resolve the rim).
//!
//! Everything is a pure, order-independent function of the inputs.

use serde_json::Value;
use sm_core::{EntityId, Point3, Vector3};
use sm_fmath::FMath;
use sm_geom_api::{Interval, ParametricCurve};
use sm_scheme_api::SizeField;
use sm_scheme_api::geom::edge_curve;
use sm_topo_api::{CellFlags, Dim, TopologyView};

use crate::curvature::{DEFAULT_GRADE, curvature_field, gather};
use crate::field::{num, pos};
use crate::grade::Graded;
use crate::index::{Aabb, Bounds, Bvh, Item, Order};

/// The `k` of a spec that gives none: a cap of four widths. Measured on the 0.0084 and 0.02 wide
/// fuel-clad gaps of the OpenMC pins (W5-SIZE-THIN step 1): a uniform size up to 4 widths passes the
/// tri gate and the tet -> poly chain, 5 widths and more fail (see the module docs on `tol`).
pub const DEFAULT_K: f64 = 0.25;

/// Sample intervals per edge for the width.
const WIDTH_SAMPLES: usize = 32;
/// Segments per edge in the planar in-face test.
const POLY_SEGMENTS: usize = 256;
/// Most samples per edge of a non-planar thin face. An edge that wants more is sampled at this
/// many points (coarser than the cap it carries): [`ThicknessReport::capped_edges`] counts them.
pub const MAX_EDGE_SAMPLES: usize = 2048;

/// What building a `thickness` field did, beyond the field itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ThicknessReport {
    /// Faces thinner than `h_max` allows for (their width over `k` is below `h_max`).
    pub thin_faces: usize,
    /// Of those, the planar ones (handled exactly, no edge sampling).
    pub planar_faces: usize,
    /// Edges of the non-planar thin faces that were sampled.
    pub sampled_edges: usize,
    /// Edges that wanted more than [`MAX_EDGE_SAMPLES`] samples and got that many: along them
    /// the field is built from points further apart than the size cap there, so it may be too
    /// coarse between the samples. Zero when the field is as the spec says.
    pub capped_edges: usize,
}

struct EdgeInfo<'a> {
    curve: &'a dyn ParametricCurve,
    lo: f64,
    hi: f64,
    verts: Vec<EntityId>,
}

fn edge_infos(view: &dyn TopologyView, f: EntityId) -> Vec<EdgeInfo<'_>> {
    let mut es: Vec<EntityId> = view.face_edges(f).to_vec();
    es.sort_unstable();
    es.dedup();
    let mut out = Vec::new();
    for e in es {
        if !view.is_alive(e) || view.flags(e).contains(CellFlags::DEGENERATE) {
            continue;
        }
        let Ok((curve, cc)) = edge_curve(view, e) else { continue };
        let (lo, hi) = (cc.range.lo, cc.range.hi);
        if !(lo.is_finite() && hi.is_finite() && hi > lo) {
            continue;
        }
        let mut verts: Vec<EntityId> = view.boundary(e).iter().map(|i| i.cell).filter(|&c| view.dim_of(c) == Some(Dim::Vertex)).collect();
        verts.sort_unstable();
        verts.dedup();
        out.push(EdgeInfo { curve, lo, hi, verts });
    }
    out
}

/// Distance from `p` to the curve restricted to `[lo, hi]` when the closest point of the full
/// curve lies inside the range and farther than `tol` (a length) from both end points, else
/// infinity: a point whose nearest point on the other edge is (within the modelling tolerance)
/// an end point only measures a corner or a short separating edge, not a width. On a full-period
/// edge (a closed circle or ellipse) the seam is not an end: every foot counts.
fn foot_dist(c: &dyn ParametricCurve, lo: f64, hi: f64, p: Point3, tol: f64) -> f64 {
    let Ok(pr) = c.project(p, None) else { return f64::INFINITY };
    let period = c.domain().period;
    if period.is_some_and(|q| ((hi - lo) - q).abs() <= 1e-9 * q) {
        return pr.distance;
    }
    let inside = |t: f64| t > lo && t < hi && (c.eval(t) - c.eval(lo)).norm() > tol && (c.eval(t) - c.eval(hi)).norm() > tol;
    if inside(pr.t) || period.is_some_and(|q| inside(pr.t + q) || inside(pr.t - q)) { pr.distance } else { f64::INFINITY }
}

/// The narrowest width of face `f` (see the [module docs](self)), or `None` if no two of its
/// edges are vertex-disjoint (a disc, a triangle) or none has a curve.
pub fn face_width(view: &dyn TopologyView, f: EntityId) -> Option<f64> {
    let es = edge_infos(view, f);
    let tol = view.tolerance_of(f);
    let mut w = f64::INFINITY;
    for (i, a) in es.iter().enumerate() {
        for (j, b) in es.iter().enumerate() {
            if i == j || a.verts.iter().any(|v| b.verts.contains(v)) {
                continue;
            }
            for s in 0..=WIDTH_SAMPLES {
                let t = a.lo + (a.hi - a.lo) * (s as f64) / (WIDTH_SAMPLES as f64);
                w = w.min(foot_dist(b.curve, b.lo, b.hi, a.curve.eval(t), tol));
            }
        }
    }
    w.is_finite().then_some(w)
}

/// The circle through the ends and the middle point of one chord of an edge polyline, in plane
/// coordinates: the curve itself where the edge is a circle, a second-order fit elsewhere.
/// `r == 0` marks a straight chord (no arc).
#[derive(Clone, Copy)]
struct Arc {
    c: [f64; 2],
    r: f64,
    /// The point of the curve in the middle of the chord's parameter span.
    m: [f64; 2],
}

impl Arc {
    const STRAIGHT: Self = Self { c: [0.0; 2], r: 0.0, m: [0.0; 2] };

    /// Fit through `p0`, `m`, `p1`; straight when the three points are collinear to rounding or the
    /// arc is not the minor one (its centre must lie on the other side of the chord from `m`).
    fn fit(p0: [f64; 2], m: [f64; 2], p1: [f64; 2]) -> Self {
        let (ax, ay, cx, cy) = (p0[0] - m[0], p0[1] - m[1], p1[0] - m[0], p1[1] - m[1]);
        let d = 2.0 * (cx * ay - ax * cy);
        let chord2 = (p1[0] - p0[0]).powi(2) + (p1[1] - p0[1]).powi(2);
        // `!(a > b)` on purpose: also straight when a value is NaN.
        let fits = d.abs() > 1e-12 * chord2;
        if !fits {
            return Self::STRAIGHT;
        }
        let (a2, c2) = (ax * ax + ay * ay, cx * cx + cy * cy);
        let (ux, uy) = ((-a2 * cy + c2 * ay) / d, (a2 * cx - c2 * ax) / d);
        let c = [m[0] + ux, m[1] + uy];
        let r = ux.fm_hypot(uy);
        let side = |q: [f64; 2]| (p1[0] - p0[0]) * (q[1] - p0[1]) - (p1[1] - p0[1]) * (q[0] - p0[0]);
        if r.is_finite() && side(c) * side(m) < 0.0 { Self { c, r, m } } else { Self::STRAIGHT }
    }
}

/// Squared distance from `(x, y)` to the segment `s` (`[x0, y0, x1, y1]`).
fn chord_d2(s: &[f64; 4], x: f64, y: f64) -> f64 {
    let (dx, dy) = (s[2] - s[0], s[3] - s[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((x - s[0]) * dx + (y - s[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (s[0] + t * dx - x).powi(2) + (s[1] + t * dy - y).powi(2)
}

/// A planar thin face: the trimmed region in its plane.
struct PlanarThin {
    o: Point3,
    n: Vector3,
    a: Vector3,
    b: Vector3,
    /// Edge polyline segments in plane coordinates `[x0, y0, x1, y1]`.
    segs: Vec<[f64; 4]>,
    /// Box of `segs`: `[x_lo, y_lo, x_hi, y_hi]`.
    bx: [f64; 4],
    lo: [f64; 3],
    hi: [f64; 3],
    cap: f64,
    grade: f64,
    /// Distance beyond which the term cannot matter (infinite when `grade == 0`).
    reach: f64,
    /// Box of the plane rectangle `bx` (every point the distance is measured to lies in it).
    enc: Aabb,
    /// One fitted arc per segment of `segs`.
    arcs: Vec<Arc>,
    /// Previous and next segment of the same edge (itself at an open end; wraps on a closed edge).
    nbr: Vec<[u32; 2]>,
    /// Chord distances below this use the arcs: four times the largest sagitta (0: all chords straight).
    band: f64,
    /// Box `[x_lo, y_lo, x_hi, y_hi]` of each run of [`BLOCK`] segments of `segs`.
    blocks: Vec<[f64; 4]>,
}

/// Segments per block box of [`PlanarThin`].
const BLOCK: usize = 16;

impl PlanarThin {
    /// Distance from `(x, y)` to the arc of segment `i` and whether the point lies between the
    /// chord and the arc (the sliver that the polygon test gets wrong). A point outside the angular
    /// span of the arc measures to the nearer end point.
    fn arc_term(&self, i: usize, x: f64, y: f64) -> (f64, bool) {
        let s = &self.segs[i];
        let ar = &self.arcs[i];
        if ar.r == 0.0 {
            let (dx, dy) = (s[2] - s[0], s[3] - s[1]);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 0.0 { (((x - s[0]) * dx + (y - s[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
            return ((s[0] + t * dx - x).fm_hypot(s[1] + t * dy - y), false);
        }
        let cr = |ux: f64, uy: f64, vx: f64, vy: f64| ux * vy - uy * vx;
        let (u, a, b) = ([x - ar.c[0], y - ar.c[1]], [s[0] - ar.c[0], s[1] - ar.c[1]], [s[2] - ar.c[0], s[3] - ar.c[1]]);
        let o = cr(a[0], a[1], b[0], b[1]).signum();
        let in_span = cr(a[0], a[1], u[0], u[1]) * o >= 0.0 && cr(u[0], u[1], b[0], b[1]) * o >= 0.0;
        if !in_span {
            return ((x - s[0]).fm_hypot(y - s[1]).min((x - s[2]).fm_hypot(y - s[3])), false);
        }
        let ru = u[0].fm_hypot(u[1]);
        let side = |q: [f64; 2]| (s[2] - s[0]) * (q[1] - s[1]) - (s[3] - s[1]) * (q[0] - s[0]);
        ((ru - ar.r).abs(), ru <= ar.r && side([x, y]) * side(ar.m) > 0.0)
    }

    /// The in-plane facts at `(x, y)` that the term needs, from the segments: the crossing count of
    /// the even-odd test, the least squared chord distance and the first segment that attains it.
    /// Blocks of [`BLOCK`] segments whose box cannot cross the scan line, or cannot hold a nearer
    /// segment, are skipped, the block of the nearest box first; the result is bit for bit that of
    /// [`Self::scan_linear`] (ties go to the lowest segment index; a block is skipped only when its
    /// box is farther than the best distance by far more than the rounding of the distance formula).
    fn scan_blocks(&self, x: f64, y: f64) -> (u32, f64, usize) {
        let gap = |b: &[f64; 4]| {
            let (ex, ey) = ((b[0] - x).max(x - b[2]).max(0.0), (b[1] - y).max(y - b[3]).max(0.0));
            ex * ex + ey * ey
        };
        // Rounding of the distance formula is a few ulps of the coordinates: a margin of 1e-12 of them.
        let scale = self.bx.iter().fold(x.abs().max(y.abs()), |m, v| m.max(v.abs()));
        let slack = 1e-12 * scale;
        let mut crossings = 0_u32;
        for (bi, b) in self.blocks.iter().enumerate() {
            if y < b[1] || y >= b[3] {
                continue; // no segment of the block has one end above `y` and the other not
            }
            for s in &self.segs[bi * BLOCK..self.segs.len().min((bi + 1) * BLOCK)] {
                if (s[1] > y) != (s[3] > y) && s[0] + (y - s[1]) * (s[2] - s[0]) / (s[3] - s[1]) > x {
                    crossings += 1;
                }
            }
        }
        let first = self.blocks.iter().enumerate().fold((0, f64::INFINITY), |m, (i, b)| if gap(b) < m.1 { (i, gap(b)) } else { m }).0;
        let (mut d2, mut kmin, mut limit) = (f64::INFINITY, 0, f64::INFINITY);
        let order = std::iter::once(first).chain((0..self.blocks.len()).filter(|&i| i != first));
        for bi in order {
            if gap(&self.blocks[bi]) > limit {
                continue;
            }
            for (k, s) in self.segs.iter().enumerate().skip(bi * BLOCK).take(BLOCK) {
                let dk = chord_d2(s, x, y);
                if dk < d2 || (dk == d2 && k < kmin) {
                    (d2, kmin) = (dk, k);
                    limit = (d2.sqrt() * (1.0 + 1e-9) + slack).powi(2);
                }
            }
        }
        (crossings, d2, kmin)
    }

    /// The definition of [`Self::scan_blocks`]: every segment in order.
    #[cfg(test)]
    fn scan_linear(&self, x: f64, y: f64) -> (u32, f64, usize) {
        let mut crossings = 0_u32;
        let mut d2 = f64::INFINITY;
        let mut kmin = 0;
        for (k, s) in self.segs.iter().enumerate() {
            if (s[1] > y) != (s[3] > y) && s[0] + (y - s[1]) * (s[2] - s[0]) / (s[3] - s[1]) > x {
                crossings += 1;
            }
            let dk = chord_d2(s, x, y);
            if dk < d2 {
                d2 = dk;
                kmin = k;
            }
        }
        (crossings, d2, kmin)
    }

    /// The term at `p`, or `None` when it is out of reach or cannot lower `best`.
    fn at(&self, p: Point3, best: f64) -> Option<f64> {
        self.at_with(p, best, Self::scan_blocks)
    }

    fn at_with(&self, p: Point3, best: f64, scan: fn(&Self, f64, f64) -> (u32, f64, usize)) -> Option<f64> {
        if p.x < self.lo[0] || p.x > self.hi[0] || p.y < self.lo[1] || p.y > self.hi[1] || p.z < self.lo[2] || p.z > self.hi[2] {
            return None;
        }
        let q = p - self.o;
        let (dn, x, y) = (q.dot(self.n), q.dot(self.a), q.dot(self.b));
        // Lower bound of the distance (to the box of the polyline): skip the exact test if it cannot win.
        let (ex, ey) = ((self.bx[0] - x).max(x - self.bx[2]).max(0.0), (self.bx[1] - y).max(y - self.bx[3]).max(0.0));
        if self.cap + self.grade * dn.abs().fm_hypot(ex.fm_hypot(ey)) >= best {
            return None;
        }
        let (crossings, d2, kmin) = scan(self, x, y);
        let mut din = if crossings % 2 == 1 { 0.0 } else { d2.sqrt() };
        if d2 < self.band * self.band {
            // Near the boundary: the true curve instead of its chords, over the nearest chord and its neighbours.
            let ks = [kmin, self.nbr[kmin][0] as usize, self.nbr[kmin][1] as usize];
            let (mut best, mut lens) = (f64::INFINITY, false);
            for (j, &i) in ks.iter().enumerate() {
                if ks[..j].contains(&i) {
                    continue;
                }
                let (d, l) = self.arc_term(i, x, y);
                best = best.min(d);
                lens ^= l;
            }
            din = if (crossings % 2 == 1) != lens { 0.0 } else { best };
        }
        let d = dn.abs().fm_hypot(din);
        (d <= self.reach).then_some(self.cap + self.grade * d)
    }
}

/// The capped field: `min(curvature, thin faces)`.
struct Both {
    curv: Box<dyn SizeField>,
    planar: Vec<PlanarThin>,
    other: Graded,
    grade: f64,
    /// Tree over `planar` in index order (none for few faces or when disabled).
    index: Option<Bvh>,
}

/// Fewer planar thin faces than this are looped over.
const INDEX_MIN: usize = 8;

impl Both {
    fn new(curv: Box<dyn SizeField>, planar: Vec<PlanarThin>, other: Graded, grade: f64, indexed: bool) -> Self {
        let index = (indexed && planar.len() >= INDEX_MIN && grade.is_finite() && grade >= 0.0 && planar.iter().all(|f| f.cap.is_finite()))
            .then(|| {
                let items = planar
                    .iter()
                    .enumerate()
                    .map(|(i, f)| Item {
                        idx: i as u32,
                        b: Bounds { stab: Aabb::stab(f.lo, f.hi), enc: f.enc, base: f.cap, reach: f.reach },
                    })
                    .collect();
                // Index order: `PlanarThin::at` depends on the running minimum (its early exit), so the
                // faces must be visited in the order of the linear loop with the same running value.
                Bvh::build(items, Order::Index)
            });
        Self { curv, planar, other, grade, index }
    }

    /// The loop over every planar face: the definition the index must reproduce.
    fn linear(&self, p: Point3, mut h: f64) -> f64 {
        for f in &self.planar {
            if let Some(x) = f.at(p, h) {
                h = h.min(x);
            }
        }
        h
    }
}

impl SizeField for Both {
    fn size(&self, p: Point3) -> f64 {
        let h = self.curv.size(p).min(self.other.size(p));
        match &self.index {
            // A skipped face has a value above the running minimum `h` (or answers `None`), so
            // `h` is the same at every face as in the linear loop: depth first in index order.
            Some(ix) if p.x.is_finite() && p.y.is_finite() && p.z.is_finite() && !h.is_nan() => {
                let mut h = h;
                ix.visit([p.x, p.y, p.z], self.grade, &mut h, |i, h| {
                    if let Some(x) = self.planar[i].at(p, *h) {
                        *h = h.min(x);
                    }
                });
                h
            }
            _ => self.linear(p, h),
        }
    }
}

fn polyline(c: &dyn ParametricCurve, lo: f64, hi: f64, n: usize) -> Vec<Point3> {
    (0..=n).map(|i| c.eval(lo + (hi - lo) * (i as f64) / (n as f64))).collect()
}

fn unit(v: Vector3) -> Option<Vector3> {
    let l = v.norm();
    (l > 0.0 && l.is_finite()).then(|| v * (1.0 / l))
}

fn planar_thin(view: &dyn TopologyView, f: EntityId, es: &[EdgeInfo<'_>], cap: f64, grade: f64, h_max: f64) -> Option<PlanarThin> {
    let (n, _) = view.face_plane(f, view.tolerance_of(f)).ok()??;
    let n = unit(n)?;
    let lines: Vec<Vec<Point3>> = es.iter().map(|e| polyline(e.curve, e.lo, e.hi, POLY_SEGMENTS)).collect();
    let o = *lines.first()?.first()?;
    let axis = if n.x.abs() <= n.y.abs() && n.x.abs() <= n.z.abs() {
        Vector3::new(1.0, 0.0, 0.0)
    } else if n.y.abs() <= n.z.abs() {
        Vector3::new(0.0, 1.0, 0.0)
    } else {
        Vector3::new(0.0, 0.0, 1.0)
    };
    let a = unit(n.cross(axis))?;
    let b = n.cross(a);
    let mut segs = Vec::new();
    let (mut arcs, mut nbr) = (Vec::new(), Vec::new());
    let mut sag = 0.0_f64;
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for (e, l) in es.iter().zip(&lines) {
        let base = segs.len();
        let n = l.len() - 1;
        let closed = (l[0] - l[n]).norm() < 1e-9;
        for (i, w) in l.windows(2).enumerate() {
            let (p, q) = (w[0] - o, w[1] - o);
            let seg = [p.dot(a), p.dot(b), q.dot(a), q.dot(b)];
            let t = e.lo + (e.hi - e.lo) * (i as f64 + 0.5) / (n as f64);
            let mid = e.curve.eval(t) - o;
            let m = [mid.dot(a), mid.dot(b)];
            let arc = Arc::fit([seg[0], seg[1]], m, [seg[2], seg[3]]);
            if arc.r > 0.0 {
                sag = sag.max((m[0] - 0.5 * (seg[0] + seg[2])).fm_hypot(m[1] - 0.5 * (seg[1] + seg[3])));
            }
            segs.push(seg);
            arcs.push(arc);
            let (pv, nx) = (
                if i > 0 {
                    i - 1
                } else if closed {
                    n - 1
                } else {
                    i
                },
                if i + 1 < n {
                    i + 1
                } else if closed {
                    0
                } else {
                    i
                },
            );
            nbr.push([(base + pv) as u32, (base + nx) as u32]);
        }
        for p in l {
            for (k, x) in [p.x, p.y, p.z].into_iter().enumerate() {
                lo[k] = lo[k].min(x);
                hi[k] = hi[k].max(x);
            }
        }
    }
    let mut bx = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for g in &segs {
        bx = [bx[0].min(g[0]).min(g[2]), bx[1].min(g[1]).min(g[3]), bx[2].max(g[0]).max(g[2]), bx[3].max(g[1]).max(g[3])];
    }
    // The arcs bulge up to `sag` outside the polygon's box.
    bx = [bx[0] - sag, bx[1] - sag, bx[2] + sag, bx[3] + sag];
    let reach = if grade > 0.0 { ((h_max - cap) / grade).max(0.0) } else { f64::INFINITY };
    let pad = if reach.is_finite() { reach + view.tolerance_of(f) + sag } else { f64::INFINITY };
    for k in 0..3 {
        lo[k] -= pad;
        hi[k] += pad;
    }
    // The rectangle `bx` in the plane: the feet of the distance (inside the polygon or on its
    // edges) all lie in it.
    let corner = |x: f64, y: f64| {
        let q = o + a * x + b * y;
        [q.x, q.y, q.z]
    };
    let enc = Aabb::of_points([corner(bx[0], bx[1]), corner(bx[2], bx[1]), corner(bx[0], bx[3]), corner(bx[2], bx[3])]);
    let blocks = segs
        .chunks(BLOCK)
        .map(|c| {
            c.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, g| {
                [b[0].min(g[0]).min(g[2]), b[1].min(g[1]).min(g[3]), b[2].max(g[0]).max(g[2]), b[3].max(g[1]).max(g[3])]
            })
        })
        .collect();
    Some(PlanarThin { o, n, a, b, segs, bx, lo, hi, cap, grade, reach, enc, arcs, nbr, band: 4.0 * sag, blocks })
}

/// Build the `"thickness"` field (see the [module docs](self)). Errors name the bad key.
pub(crate) fn thickness_field(
    view: &dyn TopologyView,
    targets: &[EntityId],
    p: &Value,
    indexed: bool,
) -> Result<Box<dyn SizeField>, String> {
    thickness_field_impl(view, targets, p, indexed).map(|(f, _)| f)
}

/// The `thickness` field and what building it did (see [`ThicknessReport`]): the same
/// field bit for bit; the report is how a caller learns that the sampling cap was reached.
pub fn thickness_field_report(
    view: &dyn TopologyView,
    targets: &[EntityId],
    p: &Value,
) -> Result<(Box<dyn SizeField>, ThicknessReport), String> {
    thickness_field_impl(view, targets, p, true)
}

fn thickness_field_impl(
    view: &dyn TopologyView,
    targets: &[EntityId],
    p: &Value,
    indexed: bool,
) -> Result<(Box<dyn SizeField>, ThicknessReport), String> {
    let mut report = ThicknessReport::default();
    let k = if p.get("k").is_some() { pos(p, "k")? } else { DEFAULT_K };
    let grade = match p.get("grade") {
        None => DEFAULT_GRADE,
        Some(Value::String(s)) if s == "off" => return Err("`grade` must be a number: the thickness cap needs a graded field".into()),
        Some(_) => {
            let g = num(p, "grade")?;
            if g < 0.0 {
                return Err(format!("`grade` must not be negative, got {g}"));
            }
            g
        }
    };
    let h_max = pos(p, "h_max")?;
    let tol = pos(p, "tol")?;
    let h_min = if p.get("h_min").is_some() { pos(p, "h_min")? } else { tol.min(h_max) * 1e-3 };
    let curv = curvature_field(view, targets, p, indexed)?;
    let (_, faces) = gather(view, targets);
    let mut planar = Vec::new();
    let mut samples: Vec<(Point3, f64)> = Vec::new();
    for f in faces {
        let Some(w) = face_width(view, f) else { continue };
        let cap = (w / k).max(h_min);
        if cap >= h_max {
            continue;
        }
        report.thin_faces += 1;
        let es = edge_infos(view, f);
        if let Some(pt) = planar_thin(view, f, &es, cap, grade, h_max) {
            planar.push(pt);
            report.planar_faces += 1;
            continue;
        }
        for e in &es {
            let len = e.curve.length(Interval::new(e.lo, e.hi), view.tolerance_of(f)).unwrap_or(0.0);
            let wanted = (len / cap).ceil() as usize;
            report.sampled_edges += 1;
            report.capped_edges += usize::from(wanted > MAX_EDGE_SAMPLES);
            let n = wanted.clamp(16, MAX_EDGE_SAMPLES);
            samples.extend(polyline(e.curve, e.lo, e.hi, n).into_iter().map(|q| (q, cap)));
        }
    }
    Ok((Box::new(Both::new(curv, planar, Graded::new(&samples, grade, h_max), grade, indexed)), report))
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;
    use std::sync::LazyLock;

    use proptest::prelude::*;
    use sm_core::EntityId;
    use sm_geom_api::{Circle, CurveDef, Frame, Interval, Line, Plane, SurfaceDef};
    use sm_testkit::strategies::config;
    use sm_topo_api::fixtures::{FixtureError, with_op};
    use sm_topo_api::{CellComplex, CoedgeSpec, CurveCarrier, OpId, Sense, SurfaceCarrier, TopologyEdit};

    use super::*;

    /// A sheet in z = 0: a circle of radius 1 with a hole of radius 0.9 centred at `(dx, 0)`, or a
    /// square (`r_in == 0`) of side 2 (straight edges: 256 collinear segments each, many ties).
    fn sheet(r_in: f64, dx: f64) -> PlanarThin {
        let mut topo = CellComplex::new();
        let f = with_op(&mut topo, OpId(1), |t| -> Result<EntityId, FixtureError> {
            let frame = Frame::from_zx(Point3::new(0.0, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0), Vector3::new(1.0, 0.0, 0.0))?;
            let s = t.shapes_mut()?.add_surface(SurfaceDef::Plane(Plane { frame }))?;
            let carrier = Some(SurfaceCarrier { surface: s, sense: Sense::Forward });
            if r_in == 0.0 {
                let at = |i: usize| {
                    [Point3::new(-1.0, -1.0, 0.0), Point3::new(1.0, -1.0, 0.0), Point3::new(1.0, 1.0, 0.0), Point3::new(-1.0, 1.0, 0.0)]
                        [i % 4]
                };
                let vs: Vec<EntityId> = (0..4).map(|i| t.make_vertex(at(i))).collect::<Result<_, _>>()?;
                let mut cs = Vec::new();
                for i in 0..4 {
                    let d = at(i + 1) - at(i);
                    let curve = t.shapes_mut()?.add_curve(CurveDef::Line(Line::new(at(i), d)?))?;
                    let range = Interval::new(0.0, d.norm());
                    let e = t.make_edge(vs[i], vs[(i + 1) % 4], Some(CurveCarrier { curve, range, sense: Sense::Forward }))?;
                    cs.push(CoedgeSpec { edge: e, sense: Sense::Forward });
                }
                return Ok(t.make_face(&[&cs], carrier)?);
            }
            let mut ring = |r: f64, cx: f64| -> Result<EntityId, FixtureError> {
                let fr = Frame::from_zx(Point3::new(cx, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0), Vector3::new(1.0, 0.0, 0.0))?;
                let v = t.make_vertex(Point3::new(cx + r, 0.0, 0.0))?;
                let curve = t.shapes_mut()?.add_curve(CurveDef::Circle(Circle::new(fr, r)?))?;
                Ok(t.make_edge(v, v, Some(CurveCarrier { curve, range: Interval::new(0.0, TAU), sense: Sense::Forward }))?)
            };
            let (eo, ei) = (ring(1.0, 0.0)?, ring(r_in, dx)?);
            Ok(t.make_face(
                &[&[CoedgeSpec { edge: eo, sense: Sense::Forward }], &[CoedgeSpec { edge: ei, sense: Sense::Reversed }]],
                carrier,
            )?)
        })
        .expect("sheet");
        let es = edge_infos(&topo, f);
        planar_thin(&topo, f, &es, 0.05, 0.5, 0.5).expect("planar thin face")
    }

    static SHEETS: LazyLock<[PlanarThin; 3]> = LazyLock::new(|| [sheet(0.9, 0.0), sheet(0.9, 0.05), sheet(0.0, 0.0)]);

    proptest! {
        #![proptest_config(config(1500))]

        /// The block scan equals the linear scan bit for bit: crossings, least squared distance,
        /// first nearest segment, and the term itself (with and without a running minimum).
        #[test]
        fn the_block_scan_is_the_linear_scan(
            face in 0_usize..3, kind in 0_u8..5, i in 0_usize..100_000,
            u in -1.0_f64..1.0, v in -1.0_f64..1.0, z in -0.3_f64..0.3, best in prop_oneof![Just(f64::INFINITY), 0.1_f64..0.6],
        ) {
            let th = &SHEETS[face];
            let n = th.segs.len();
            let s = th.segs[i % n];
            let (x, y) = match kind {
                0 => (th.bx[0] + (th.bx[2] - th.bx[0]) * 0.6 * (u + 1.0) - 0.1, th.bx[1] + (th.bx[3] - th.bx[1]) * 0.6 * (v + 1.0) - 0.1),
                1 => (s[0], s[1]),
                2 => (s[0] + 1e-9 * u, s[1] + 1e-9 * v),
                3 => (0.5 * (s[0] + s[2]) + 1e-4 * u, 0.5 * (s[1] + s[3]) + 1e-4 * v),
                _ => ((u * 8.0).round() / 4.0, (v * 8.0).round() / 4.0),
            };
            let (a, b) = (th.scan_blocks(x, y), th.scan_linear(x, y));
            prop_assert_eq!((a.0, a.1.to_bits(), a.2), (b.0, b.1.to_bits(), b.2), "scan at ({}, {})", x, y);
            let p = th.o + th.a * x + th.b * y + th.n * z;
            let (ta, tb) = (th.at_with(p, best, PlanarThin::scan_blocks), th.at_with(p, best, PlanarThin::scan_linear));
            prop_assert_eq!(ta.map(f64::to_bits), tb.map(f64::to_bits));
        }
    }

    #[test]
    fn the_fit_is_the_circle_of_three_points_and_falls_back_to_the_chord_otherwise() {
        // Minor arc of the unit circle through (cos 80, sin 80), (0, 1), (cos 100, sin 100).
        let (a, b) = (80.0_f64.to_radians(), 100.0_f64.to_radians());
        let arc = Arc::fit([a.cos(), a.sin()], [0.0, 1.0], [b.cos(), b.sin()]);
        assert!((arc.r - 1.0).abs() < 1e-12 && arc.c[0].abs() < 1e-12 && arc.c[1].abs() < 1e-12, "{:?} {}", arc.c, arc.r);
        // Collinear points (a line): the chord is exact, so no arc.
        assert_eq!(Arc::fit([0.0, 0.0], [0.5, 0.5], [1.0, 1.0]).r, 0.0);
        // A middle point so far out that the circle's centre lies on its side of the chord (not a
        // minor arc: the curve is not a small bend of the chord): the chord, never a wild arc.
        assert_eq!(Arc::fit([-1.0, 0.0], [0.0, 5.0], [1.0, 0.0]).r, 0.0);
        // Non-finite input: the chord.
        assert_eq!(Arc::fit([0.0, 0.0], [f64::NAN, 0.5], [1.0, 0.0]).r, 0.0);
    }
}
