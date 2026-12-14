//! Geometry helpers schemes share: vertex points, edge evaluation in the edge's own direction,
//! face normals and corner angles. All read-only over `&dyn TopologyView`.

use crate::error::{Result, SchemeError};
use core::f64::consts::PI;
use sm_core::{EntityId, Point3, Vector3};
use sm_fmath::FMath;
use sm_geom_api::{ParametricCurve, Uv};
use sm_mesh_api::Param;
use sm_topo_api::{Carrier, CoedgeKey, CoedgeKind, CornerKey, CurveCarrier, Sense, Side, TopologyView, TopologyViewExt};

/// Position of a topology vertex (its point carrier).
pub fn vertex_point(t: &dyn TopologyView, v: EntityId) -> Result<Point3> {
    match t.carrier(v) {
        Carrier::Point(p) => Ok(*p),
        _ => Err(SchemeError::Input(format!("vertex {v} has no point carrier"))),
    }
}

/// The curve and carrier of an edge.
pub fn edge_curve(t: &dyn TopologyView, e: EntityId) -> Result<(&dyn ParametricCurve, CurveCarrier)> {
    match t.carrier(e) {
        Carrier::Curve(cc) => {
            let c = t.shapes().curve(cc.curve).ok_or_else(|| SchemeError::Input(format!("edge {e}: curve {} not in store", cc.curve)))?;
            Ok((c, *cc))
        }
        _ => Err(SchemeError::Input(format!("edge {e} has no curve carrier"))),
    }
}

/// Curve parameter at fraction `s` in `[0, 1]` of the carrier range, measured from the
/// edge's start vertex (honours the carrier sense).
pub fn edge_param(cc: &CurveCarrier, s: f64) -> f64 {
    let (lo, hi) = (cc.range.lo, cc.range.hi);
    match cc.sense {
        Sense::Forward => lo + s * (hi - lo),
        Sense::Reversed => hi - s * (hi - lo),
    }
}

/// Point at fraction `s` of the edge (from its start vertex, uniform in curve parameter).
pub fn edge_point(t: &dyn TopologyView, e: EntityId, s: f64) -> Result<Point3> {
    let (c, cc) = edge_curve(t, e)?;
    Ok(c.eval(edge_param(&cc, s)))
}

/// Unit tangent at fraction `s`, pointing along the edge direction.
pub fn edge_tangent(t: &dyn TopologyView, e: EntityId, s: f64) -> Result<Vector3> {
    let (c, cc) = edge_curve(t, e)?;
    let d = c.tangent(edge_param(&cc, s))?;
    Ok(if cc.sense == Sense::Reversed { -d } else { d })
}

/// Arc length of an edge.
pub fn edge_length(t: &dyn TopologyView, e: EntityId) -> Result<f64> {
    let (c, cc) = edge_curve(t, e)?;
    Ok(c.length(cc.range, t.tolerance_of(e))?)
}

/// Default accuracy of [`edge_size_goal`]: an absolute error of at most this many intervals.
///
/// Why absolute, and why this size. Both interval solvers read a goal `g` only through the
/// relative deviation `|n - g| / g` of integer counts `n` (the exact solver minimizes the largest
/// deviation, then their sum, then the lexicographically smallest vector; the reference solver
/// rounds `g` and repairs by the same deviation). Moving a count by one interval changes that
/// deviation by `1 / g`; an error `d` in the goal changes it by at most `d (1 + dev) / g`. So the
/// plan can differ from the one of the exact goals only where two candidate plans are within
/// about `d` intervals of a tie (the goal within `d` of a half integer, or two deviations that
/// close). That measure is independent of the size of `g`, so the bound is absolute and needs no
/// relative part (a floor of `1e-12` of the goal applies, below which rounding hides the error).
/// No fixed bound makes the plan identical for every input: an edge whose exact goal sits within
/// `d` of a tie can flip. `1e-4` makes the flipping band narrow (a fraction `2e-4` of goals) while
/// the cost stays flat from `1e-3` to `1e-5` (see `docs/design/w6/goal-integration.md`).
/// The error is estimated, with the limits stated on [`edge_size_goal_within`].
pub const GOAL_TOLERANCE: f64 = 1e-4;

/// Deepest bisection of a panel (a panel of `2^-32` of a piece of the edge range).
const MAX_DEPTH: usize = 32;
/// Most size-field evaluations one edge may use before refinement stops.
const MAX_EVALS: u32 = 1 << 20;
/// Panels each smooth piece of the curve starts with.
const INITIAL_PANELS: usize = 4;

/// A panel `[a, b]` of the integration: its estimate `s` and the integrand at its two ends.
#[derive(Clone, Copy, Default)]
struct Node {
    a: f64,
    b: f64,
    fa: f64,
    fb: f64,
    /// How far the interpolant of the panel misses the integrand at `a` and at `b`.
    ma: f64,
    mb: f64,
    s: f64,
    depth: usize,
    /// Its two halves, when the parent has computed them.
    h: Option<Halves>,
}

/// The midpoint value, the estimates and the node values of the two halves of a panel.
#[derive(Clone, Copy, Default)]
struct Halves {
    fm: f64,
    s: [f64; 2],
    y: [[f64; 5]; 2],
}

impl Halves {
    fn with(mut self, l: (f64, [f64; 5]), r: (f64, [f64; 5])) -> Self {
        (self.s, self.y) = ([l.0, r.0], [l.1, r.1]);
        self
    }
}

/// A panel after assessment: the error estimate of its halves, whether it can be split, and the
/// halves as panels of their own.
#[derive(Clone, Copy)]
struct Leaf {
    err: f64,
    splittable: bool,
    /// The finest estimate of the panel: the sum of its four quarters.
    value: f64,
    kids: [Node; 2],
}

/// Factor on the disagreement of the checks (measured: with it the true error stays under half
/// the tolerance on every seeded random kink tried).
const SAFETY: f64 = 2.0;

/// How far the interpolant through the five Gauss nodes of a panel (values `y`) misses the
/// integrand at the panel's two ends (values `fa`, `fb`): the miss at each end.
fn edge_mismatch(y: &[f64; 5], fa: f64, fb: f64) -> (f64, f64) {
    const X: [f64; 5] = [0.0, -0.538_469_310_105_683_1, 0.538_469_310_105_683_1, -0.906_179_845_938_664, 0.906_179_845_938_664];
    let extrapolate = |t: f64| {
        let mut v = 0.0;
        for (i, yi) in y.iter().enumerate() {
            let mut l = 1.0;
            for (j, xj) in X.iter().enumerate() {
                if j != i {
                    l *= (t - xj) / (X[i] - xj);
                }
            }
            v += l * yi;
        }
        v
    };
    ((extrapolate(-1.0) - fa).abs(), (extrapolate(1.0) - fb).abs())
}

/// The part of an edge mismatch `child` that does not shrink with the panel width, given the
/// mismatch `parent` of the panel with twice the width at the same end. A smooth integrand
/// extrapolates with an error of order `w^5` (the child's is under 1/16 of the parent's); a kink
/// or jump within the first node gap of the end leaves it unchanged.
fn persistent(child: f64, parent: f64) -> f64 {
    if child >= 0.25 * parent { child } else { 0.0 }
}

/// Result of integrating a size field along one edge: the goal and what is known about its error.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct SizeGoal {
    /// `integral ds / h` along the edge: the number of elements of size `h` that fit.
    pub goal: f64,
    /// Estimated absolute error of `goal`, in intervals: the sum over the final panels of twice
    /// the disagreement of estimates of the panel (against its halves; the halves against their
    /// halves) plus a bound on a kink or jump hidden at a panel end. An estimate, not a proof:
    /// sampling cannot see a feature narrower than its nodes. On kinks the sampling resolves it
    /// is an upper estimate in practice: on 1e5 seeded random kinks per tolerance (1e-2, 1e-4,
    /// 1e-6) the true error never exceeded 0.45 of the tolerance asked.
    pub error: f64,
    /// The absolute tolerance used: the one asked for, raised to `1e-12` of the goal if larger
    /// (below that, rounding hides the error).
    pub tolerance: f64,
    /// Size-field evaluations used.
    pub evaluations: u32,
    /// `true` if refinement stopped at the depth or evaluation cap while the estimated error
    /// still exceeded the tolerance (so [`SizeGoal::is_converged`] is `false`).
    pub capped: bool,
}

impl SizeGoal {
    /// Whether the estimated error is within the tolerance asked for.
    pub fn is_converged(&self) -> bool {
        self.error <= self.tolerance
    }
}

/// Interval goal of an edge under a size field: `integral ds / h(x)` along the edge (the number
/// of elements of size `h` that fit).
///
/// Contract: the result is within [`GOAL_TOLERANCE`] intervals (absolute) of the integral for
/// every size field whose features the sampling resolves (see [`edge_size_goal_within`] for what
/// that means and what is guaranteed). If the estimated error cannot be brought under the
/// tolerance (depth or evaluation cap) this is a typed error naming the edge and the error
/// reached, never a silent estimate. Deterministic. A non-positive or non-finite size is an input error.
pub fn edge_size_goal(t: &dyn TopologyView, e: EntityId, f: &dyn crate::sizing::SizeField) -> Result<f64> {
    let g = edge_size_goal_within(t, e, f, GOAL_TOLERANCE)?;
    if g.is_converged() {
        Ok(g.goal)
    } else {
        Err(SchemeError::Input(format!(
            "edge {e}: size goal {} not resolved to {} intervals (estimated error {}, {} evaluations, capped: {})",
            g.goal, g.tolerance, g.error, g.evaluations, g.capped
        )))
    }
}

/// [`edge_size_goal`] with an explicit absolute tolerance `tol` (intervals) and a report.
///
/// Composite 5-point Gauss-Legendre over the curve parameter with local refinement, in sweeps:
/// each panel is assessed (its halves and quarters, three independent checks, see the code), the
/// assessed errors are summed, and while the sum exceeds `tol` every panel whose error exceeds
/// `tol / (number of panels)` is bisected (one must be). The curve's
/// [`breakpoints`](sm_geom_api::ParametricCurve::breakpoints) are panel boundaries. Size fields
/// are minima of terms, so the integrand has kinks; the cost follows the kinks, not the whole
/// edge. Panels are visited left to right and summed in that order, so the result does not
/// depend on threads. `tol` is raised to `1e-12` of the goal when that is larger.
///
/// What is guaranteed and what is not. A kink the sampling resolves cannot slip through: the
/// classic "panel against its halves" alone agrees by coincidence at one position of a kink
/// while both are wrong (3.6% of random kinks at 1e-4, up to 91 times the bound), so the halves
/// are also checked against their own halves, and a kink hidden within the first node gap of a
/// panel end is bounded by the mismatch there; this is tested against closed forms on seeded
/// random kinks at 1e-2, 1e-4 and 1e-6 (true error at most 0.45 of `tol`). Jumps of `h` (a step at
/// a region boundary) have a thinner margin: on seeded random steps the true error of a converged
/// report reached 0.84 of `tol` (review probe: 0.92). A jump `D = |1/h1 - 1/h2|` on an edge of
/// length `L` reaches the depth cap when `L D / tol` is of order `2^32` or more (measured: above
/// 4e10); that is reported as capped, never as converged. What is not guaranteed: a feature narrower than the
/// sampling (4 initial panels of 5 nodes per smooth piece of the curve) can be missed with no
/// sign in the report. Measured (`docs/design/w6/goal-integration.md`, 7): a cone-shaped
/// feature of half-width 1/100 of a piece or more is never missed; at 1/200 about 19% of
/// placements are. Reaching the depth or evaluation cap is reported by [`SizeGoal::capped`].
pub fn edge_size_goal_within(t: &dyn TopologyView, e: EntityId, f: &dyn crate::sizing::SizeField, tol: f64) -> Result<SizeGoal> {
    const X: [f64; 5] = [0.0, -0.538_469_310_105_683_1, 0.538_469_310_105_683_1, -0.906_179_845_938_664, 0.906_179_845_938_664];
    const W: [f64; 5] =
        [0.568_888_888_888_888_9, 0.478_628_670_499_366_5, 0.478_628_670_499_366_5, 0.236_926_885_056_189_1, 0.236_926_885_056_189_1];
    if !(tol.is_finite() && tol > 0.0) {
        return Err(SchemeError::Input(format!("edge {e}: goal tolerance {tol} must be positive")));
    }
    let (c, cc) = edge_curve(t, e)?;
    let (lo, hi) = (cc.range.lo, cc.range.hi);
    if !(lo.is_finite() && hi.is_finite() && hi > lo) {
        return Err(SchemeError::Input(format!("edge {e}: unbounded or empty curve range")));
    }
    let evals = core::cell::Cell::new(0u32);
    // The integrand `|c'(u)| / h` at curve parameter `u`.
    let at = |u: f64| -> Result<f64> {
        let j = c.jet(u);
        let h = f.size(j.p);
        if !(h.is_finite() && h > 0.0) {
            return Err(SchemeError::Input(format!("edge {e}: size field gave {h}")));
        }
        evals.set(evals.get() + 1);
        Ok(j.d1.norm() / h)
    };
    // 5-point Gauss on `[a, b]`: the integral and the integrand at the nodes.
    let panel = |a: f64, b: f64| -> Result<(f64, [f64; 5])> {
        let (mid, half) = (0.5 * (a + b), 0.5 * (b - a));
        let (mut sum, mut y) = (0.0, [0.0; 5]);
        for (k, (x, wt)) in X.iter().zip(W).enumerate() {
            y[k] = at(mid + half * x)?;
            sum += wt * y[k];
        }
        Ok((sum * half, y))
    };
    // Each smooth piece of the curve starts as a few panels, so a feature narrower than the
    // whole piece is still likely to be seen.
    let mut cuts = vec![lo];
    cuts.extend(c.breakpoints().into_iter().filter(|&u| u > lo && u < hi));
    cuts.push(hi);
    cuts.dedup();
    let mut seeds: Vec<Node> = Vec::with_capacity(INITIAL_PANELS * (cuts.len() - 1));
    let mut rough = 0.0;
    for w in cuts.windows(2) {
        let pt = |k: usize| if k == INITIAL_PANELS { w[1] } else { w[0] + (w[1] - w[0]) * (k as f64 / INITIAL_PANELS as f64) };
        let mut fa = at(w[0])?;
        for k in 0..INITIAL_PANELS {
            let (a, b) = (pt(k), pt(k + 1));
            let fb = at(b)?;
            let (s, y) = panel(a, b)?;
            rough += s.abs();
            let (ma, mb) = edge_mismatch(&y, fa, fb);
            seeds.push(Node { a, b, fa, fb, ma, mb, s, depth: 0, h: None });
            fa = fb;
        }
    }
    let tol = tol.max(1e-12 * rough);
    // Look at a panel: its two halves (the value taken), three checks of that value, and the
    // halves as nodes for a further split.
    let assess = |n: Node| -> Result<Leaf> {
        let (w, m) = (n.b - n.a, 0.5 * (n.a + n.b));
        // The halves are the parent's quarters when it has been assessed, else computed here.
        let h = match n.h {
            Some(h) => h,
            None => Halves { fm: at(m)?, s: [0.0; 2], y: [[0.0; 5]; 2] }.with(panel(n.a, m)?, panel(m, n.b)?),
        };
        let (fm, [sl, sr], [yl, yr]) = (h.fm, h.s, h.y);
        // Checks of the halves (the value that would be taken); each can be fooled alone, the
        // set is the contract (the test `random_*` fails without any one of 2 and 3).
        //  1. The panel against its halves (the classic one). At a kink the quadrature error
        //     of a panel falls as its width squared, so this agrees by coincidence for one
        //     position of the kink.
        //  2. Each half against its own halves (the quarters), which have the kink at another
        //     relative position, so the coincidence is not repeated.
        //  3. A kink or jump within the first node gap of a panel end (0.047 of its width) is
        //     invisible to both: the error, about jump * distance^2 / 2, does not change as the
        //     panel is halved. It shows as a mismatch at the end between the interpolant through
        //     the nodes and the integrand there (the jump times the distance) that does not
        //     shrink with the width, so the hidden error is at most that mismatch * 0.047 w / 2.
        let d1 = (sl + sr - n.s).abs();
        let (q1, q3) = (0.5 * (n.a + m), 0.5 * (m + n.b));
        let (fq1, fq3) = (at(q1)?, at(q3)?);
        let ((sll, yll), (slr, ylr)) = (panel(n.a, q1)?, panel(q1, m)?);
        let ((srl, yrl), (srr, yrr)) = (panel(m, q3)?, panel(q3, n.b)?);
        let d2 = (sl - sll - slr).abs() + (sr - srl - srr).abs();
        let ((mal, mbl), (mar, mbr)) = (edge_mismatch(&yl, n.fa, fm), edge_mismatch(&yr, fm, n.fb));
        let hidden = 0.025 * (0.5 * w) * (persistent(mal, n.ma) + persistent(mbr, n.mb));
        let splittable = n.depth < MAX_DEPTH && q1 > n.a && q1 < m && m < q3 && q3 < n.b;
        let d = n.depth + 1;
        Ok(Leaf {
            err: SAFETY * (d1 + d2) + hidden,
            value: (sll + slr) + (srl + srr),
            splittable,
            kids: [
                Node {
                    a: n.a,
                    b: m,
                    fa: n.fa,
                    fb: fm,
                    ma: mal,
                    mb: mbl,
                    s: sl,
                    depth: d,
                    h: Some(Halves { fm: fq1, s: [sll, slr], y: [yll, ylr] }),
                },
                Node {
                    a: m,
                    b: n.b,
                    fa: fm,
                    fb: n.fb,
                    ma: mar,
                    mb: mbr,
                    s: sr,
                    depth: d,
                    h: Some(Halves { fm: fq3, s: [srl, srr], y: [yrl, yrr] }),
                },
            ],
        })
    };
    // Sweeps over the panels in left to right order. The tolerance is not shared out in advance:
    // the panels' errors are summed, and while the sum exceeds `tol`, every panel above
    // `tol / (number of panels)` is split (one must be). A kink then costs the depth it needs
    // for its own error, not the depth a share proportional to its width would need.
    let mut leaves: Vec<Leaf> = Vec::with_capacity(4 * seeds.len());
    for &n in &seeds {
        leaves.push(assess(n)?);
    }
    let mut next: Vec<Leaf> = Vec::with_capacity(4 * seeds.len());
    let (mut err, capped);
    loop {
        err = 0.0;
        for l in &leaves {
            err += l.err;
        }
        if err <= tol {
            capped = false;
            break;
        }
        let bar = tol / leaves.len() as f64;
        let mut split = false;
        next.clear();
        for l in &leaves {
            if l.err > bar && l.splittable && evals.get() < MAX_EVALS {
                split = true;
                next.push(assess(l.kids[0])?);
                next.push(assess(l.kids[1])?);
            } else {
                next.push(*l);
            }
        }
        // Done when no panel above the bar can be split any more (the caps).
        if !split {
            capped = true;
            break;
        }
        core::mem::swap(&mut leaves, &mut next);
    }
    let mut total = 0.0;
    for l in &leaves {
        // Summed left to right.
        total += l.value;
    }
    Ok(SizeGoal { goal: total, error: err, tolerance: tol, evaluations: evals.get(), capped })
}

/// `(start, end)` vertices of a coedge in loop direction.
pub fn coedge_ends(t: &dyn TopologyView, k: CoedgeKey) -> Option<(EntityId, EntityId)> {
    let (a, b) = t.edge_ends(k.edge)?;
    Some(if k.side == Side::Right { (b, a) } else { (a, b) })
}

/// Travel direction of a coedge at fraction `s` of the loop direction.
fn coedge_dir(t: &dyn TopologyView, k: CoedgeKey, s: f64) -> Result<Vector3> {
    if k.side == Side::Right { Ok(-edge_tangent(t, k.edge, 1.0 - s)?) } else { edge_tangent(t, k.edge, s) }
}

/// Unit normal of a face at (near) `p`, oriented left to right (the topology orientation
/// rule). Uses the surface carrier (a composite's shared surface, see
/// [`TopologyView::composite_surface`]) when present, else the Newell normal of the outline.
/// A composite without a shared surface keeps the Newell normal only when it is planar (all
/// members on one plane); any other is a typed error, never a guess. Planarity is judged at the
/// face's own tolerance (`tolerance_of(f)`, never tighter than the model linear tolerance),
/// because imported or defeatured composites carry a looser tolerance than the model default.
pub fn face_normal(t: &dyn TopologyView, f: EntityId, p: Point3) -> Result<Vector3> {
    if let Some(sc) = t.composite_surface(f)
        && let Some(s) = t.shapes().surface(sc.surface)
    {
        let uv: Uv = s.project(p, None)?.uv;
        let n = s.normal(uv)?;
        return Ok(if sc.sense == Sense::Reversed { -n } else { n });
    }
    let pts = t.face_outline(f);
    let mut n = Vector3::default();
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        n = n + Vector3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y));
    }
    let l = n.norm();
    if l <= 0.0 {
        return Err(SchemeError::Input(format!("face {f}: no normal")));
    }
    let n = n * (1.0 / l);
    // A composite without one shared non-periodic surface is still one plane when its members
    // are (STEP imports put coplanar members on different plane handles); the Newell normal is
    // then exact. Planarity is judged on the member geometry (`face_plane` integrates the
    // members), never on the outline: a curved composite can have coplanar corners.
    // The tolerance is the face's own (imported STEP faces carry a looser one than the model
    // default), never tighter than the model linear tolerance.
    let plane_tol = t.tolerance_of(f).max(t.tolerance().linear);
    if matches!(t.carrier(f), Carrier::Composite(_)) && !matches!(t.face_plane(f, plane_tol), Ok(Some(_))) {
        // The periodic wording only when every member shares one periodic surface handle.
        let periodic = t.composite_shared_surface(f).and_then(|sc| t.shapes().surface(sc.surface)).is_some_and(|s| {
            let d = s.domain();
            d.u.is_periodic() || d.v.is_periodic()
        });
        return Err(SchemeError::Input(if periodic {
            format!(
                "face {f}: composite is not planar and has no single non-periodic surface \
                 (composites on one periodic surface are not supported yet)"
            )
        } else {
            format!("face {f}: composite is not planar and has no shared surface")
        }));
    }
    Ok(n)
}

/// One corner of a face loop with its measured interior angle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    /// The corner key (face + incoming coedge).
    pub key: CornerKey,
    /// The vertex.
    pub vertex: EntityId,
    /// Loop index.
    pub ring: u16,
    /// Interior angle in radians, in `(0, 2 pi)`.
    pub angle: f64,
}

/// The corners of every loop of `f`, in ring then loop order. Pole coedges are skipped.
pub fn corners(t: &dyn TopologyView, f: EntityId) -> Result<Vec<Corner>> {
    let mut out = Vec::new();
    for lp in t.loops(f) {
        let keys: Vec<CoedgeKey> = lp.keys().filter(|k| !t.flags(k.edge).contains(sm_topo_api::CellFlags::DEGENERATE)).collect();
        for i in 0..keys.len() {
            let (inc, out_k) = (keys[i], keys[(i + 1) % keys.len()]);
            let (_, v) = coedge_ends(t, inc).ok_or_else(|| SchemeError::Input(format!("edge {} has no ends", inc.edge)))?;
            let p = vertex_point(t, v)?;
            let n = face_normal(t, f, p)?;
            let (a, b) = (coedge_dir(t, inc, 1.0)?, coedge_dir(t, out_k, 0.0)?);
            let turn = n.dot(a.cross(b)).fm_atan2(a.dot(b));
            out.push(Corner { key: CornerKey { face: f, incoming: inc }, vertex: v, ring: lp.ring, angle: PI - turn });
        }
    }
    Ok(out)
}

/// True if the coedge is a real (non-pole) edge use.
pub fn is_real(kind: CoedgeKind) -> bool {
    kind == CoedgeKind::Edge
}

/// The coedges of every loop of `f` (ring order, outer loop first), without pole coedges.
pub fn face_loops(t: &dyn TopologyView, f: EntityId) -> Vec<Vec<CoedgeKey>> {
    t.loops(f).map(|lp| lp.keys().filter(|k| !t.flags(k.edge).contains(sm_topo_api::CellFlags::DEGENERATE)).collect()).collect()
}

/// The interior angle (radians, in `(0, 2 pi)`) at one face corner.
pub fn corner_angle(t: &dyn TopologyView, key: CornerKey) -> Result<f64> {
    corners(t, key.face)?
        .into_iter()
        .find(|c| c.key == key)
        .map(|c| c.angle)
        .ok_or_else(|| SchemeError::Input(format!("{key:?} is not a corner of its face")))
}

/// Project `p` onto the carrier of face `f`. Returns the projected point and its surface
/// parameter; a face without a surface carrier returns `p` and [`Param::None`].
pub fn snap_to_face(t: &dyn TopologyView, f: EntityId, p: Point3) -> Result<(Point3, Param)> {
    if let Some(sc) = t.composite_surface(f)
        && let Some(s) = t.shapes().surface(sc.surface)
    {
        let pr = s.project(p, None)?;
        return Ok((pr.point, Param::Surface([pr.uv.u, pr.uv.v])));
    }
    Ok((p, Param::None))
}

/// The face uses of a volume piece: `(face, side)` per boundary incidence, in the topology's
/// canonical order.
pub fn volume_face_uses(t: &dyn TopologyView, v: EntityId) -> Vec<(EntityId, Side)> {
    t.boundary(v).iter().map(|i| (i.cell, i.side)).collect()
}
