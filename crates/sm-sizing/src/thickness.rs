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
}

impl PlanarThin {
    /// The term at `p`, or `None` when it is out of reach or cannot lower `best`.
    fn at(&self, p: Point3, best: f64) -> Option<f64> {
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
        let mut crossings = 0_u32;
        let mut d2 = f64::INFINITY;
        for s in &self.segs {
            if (s[1] > y) != (s[3] > y) && s[0] + (y - s[1]) * (s[2] - s[0]) / (s[3] - s[1]) > x {
                crossings += 1;
            }
            let (dx, dy) = (s[2] - s[0], s[3] - s[1]);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 0.0 { (((x - s[0]) * dx + (y - s[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
            d2 = d2.min((s[0] + t * dx - x).powi(2) + (s[1] + t * dy - y).powi(2));
        }
        let din = if crossings % 2 == 1 { 0.0 } else { d2.sqrt() };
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
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for l in &lines {
        for w in l.windows(2) {
            let (p, q) = (w[0] - o, w[1] - o);
            segs.push([p.dot(a), p.dot(b), q.dot(a), q.dot(b)]);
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
    let reach = if grade > 0.0 { ((h_max - cap) / grade).max(0.0) } else { f64::INFINITY };
    let pad = if reach.is_finite() { reach + view.tolerance_of(f) } else { f64::INFINITY };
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
    Some(PlanarThin { o, n, a, b, segs, bx, lo, hi, cap, grade, reach, enc })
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
