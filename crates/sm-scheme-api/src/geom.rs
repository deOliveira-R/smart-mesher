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
pub const GOAL_TOLERANCE: f64 = 1e-4;

/// Deepest bisection of a panel (a panel of `2^-32` of a piece of the edge range).
const MAX_DEPTH: usize = 32;
/// Most size-field evaluations one edge may use before refinement stops.
const MAX_EVALS: u32 = 1 << 20;
/// Panels each smooth piece of the curve starts with.
const INITIAL_PANELS: usize = 4;

/// Result of integrating a size field along one edge: the goal and what is known about its error.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct SizeGoal {
    /// `integral ds / h` along the edge: the number of elements of size `h` that fit.
    pub goal: f64,
    /// Estimated absolute error of `goal`, in intervals: the sum over accepted panels of the
    /// difference between a panel and its two halves. An estimate, not a proof: the halves are
    /// the value taken and are usually far more accurate than that difference, but a feature of
    /// the size field narrower than the initial sampling can be missed (as it always could).
    pub error: f64,
    /// The absolute tolerance used: the one asked for, raised to `1e-12` of the goal if larger
    /// (below that, rounding hides the error).
    pub tolerance: f64,
    /// Size-field evaluations used.
    pub evaluations: u32,
    /// `true` if refinement stopped at the depth or evaluation cap on a panel that still
    /// exceeded its share of the tolerance. The bound can hold all the same (the panel holding a
    /// jump of the size field keeps an error of about its own width, which is tiny at the cap):
    /// the verdict is [`SizeGoal::is_converged`], this says why work was cut short.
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
/// Contract: the result is within [`GOAL_TOLERANCE`] intervals (absolute) of the integral, as
/// estimated by local refinement (see [`edge_size_goal_within`]). If refinement cannot reach
/// that (depth or evaluation cap) this is a typed error naming the edge and the error reached,
/// never a silent estimate. Deterministic. A non-positive or non-finite size is an input error.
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
/// Composite 5-point Gauss-Legendre over the curve parameter with local refinement: every panel
/// is compared with the sum of its two halves, and bisected only if they differ by more than its
/// share `tol * width / range` of the tolerance; the halves of an accepted panel are summed. The
/// curve's [`breakpoints`](sm_geom_api::ParametricCurve::breakpoints) are panel boundaries.
/// Size fields are minima of terms, so the integrand has kinks; the cost follows the kinks, not
/// the whole edge. Panels are visited left to right and summed in that order, with a fixed-size
/// stack, so the result does not depend on threads. `tol` is raised to `1e-12` of the goal when
/// that is larger.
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
    let panel = |a: f64, b: f64| -> Result<f64> {
        let (mid, half) = (0.5 * (a + b), 0.5 * (b - a));
        let mut sum = 0.0;
        for (x, wt) in X.iter().zip(W) {
            let j = c.jet(mid + half * x);
            let h = f.size(j.p);
            if !(h.is_finite() && h > 0.0) {
                return Err(SchemeError::Input(format!("edge {e}: size field gave {h}")));
            }
            sum += wt * j.d1.norm() / h;
        }
        evals.set(evals.get() + 5);
        Ok(sum * half)
    };
    // Each smooth piece of the curve starts as a few panels, so a feature narrower than the
    // whole piece is still likely to be seen.
    let mut cuts = vec![lo];
    cuts.extend(c.breakpoints().into_iter().filter(|&u| u > lo && u < hi));
    cuts.push(hi);
    cuts.dedup();
    let mut seeds: Vec<(f64, f64, f64)> = Vec::with_capacity(INITIAL_PANELS * (cuts.len() - 1));
    let mut rough = 0.0;
    for w in cuts.windows(2) {
        let at = |k: usize| if k == INITIAL_PANELS { w[1] } else { w[0] + (w[1] - w[0]) * (k as f64 / INITIAL_PANELS as f64) };
        for k in 0..INITIAL_PANELS {
            let (a, b) = (at(k), at(k + 1));
            let s = panel(a, b)?;
            rough += s.abs();
            seeds.push((a, b, s));
        }
    }
    let tol = tol.max(1e-12 * rough);
    let share = tol / (hi - lo);
    let (mut total, mut err, mut capped) = (0.0, 0.0, false);
    let mut stack = [(0.0f64, 0.0f64, 0.0f64, 0usize); MAX_DEPTH + 2];
    for &(a0, b0, s0) in &seeds {
        stack[0] = (a0, b0, s0, 0);
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let (a, b, s, depth) = stack[top];
            let m = 0.5 * (a + b);
            let (sl, sr) = (panel(a, m)?, panel(m, b)?);
            let diff = (sl + sr - s).abs();
            let can_split = depth < MAX_DEPTH && evals.get() < MAX_EVALS && m > a && m < b;
            if diff <= share * (b - a) || !can_split {
                capped |= diff > share * (b - a);
                total += sl + sr;
                err += diff;
            } else {
                // Right child first, so the left one is taken next: left-to-right order.
                stack[top] = (m, b, sr, depth + 1);
                stack[top + 1] = (a, m, sl, depth + 1);
                top += 2;
            }
        }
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
