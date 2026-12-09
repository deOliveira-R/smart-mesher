//! Arc-length parametrization of an edge: locally adaptive Gauss-Legendre plus a monotone
//! inverse (safeguarded Newton inside one panel).

use crate::error::{Result, SpacingError};
use rayon::prelude::*;
use sm_geom_api::ParametricCurve;
use sm_scheme_api::geom::edge_param;
use sm_topo_api::{CurveCarrier, Sense};

const GL_X: [f64; 5] = [0.0, -0.538_469_310_105_683_1, 0.538_469_310_105_683_1, -0.906_179_845_938_664, 0.906_179_845_938_664];
const GL_W: [f64; 5] =
    [0.568_888_888_888_888_9, 0.478_628_670_499_366_5, 0.478_628_670_499_366_5, 0.236_926_885_056_189_1, 0.236_926_885_056_189_1];

/// Initial uniform panels before local refinement.
const MIN_PANELS: usize = 64;
/// 5-point Gauss-Lobatto rule on [-1, 1]: includes both endpoints (exact to degree 7).
const GLL_X: [f64; 5] = [-1.0, -0.654_653_670_707_977_1, 0.0, 0.654_653_670_707_977_1, 1.0];
const GLL_W: [f64; 5] = [0.1, 0.544_444_444_444_444_4, 0.711_111_111_111_111_1, 0.544_444_444_444_444_4, 0.1];
/// A panel is also refined while its Gauss-Legendre and Gauss-Lobatto estimates differ by more
/// than this times the initial length estimate.
const LOBATTO_TOL: f64 = 1e-13;
/// Inward shift of the Lobatto endpoint nodes, in ulps of the curve parameter.
const ENDPOINT_NUDGE_ULPS: f64 = 8.0;
/// Relative slack of the chord bound `|C(b) - C(a)| <= arc length`.
const CHORD_TOL: f64 = 1e-12;
/// Most panels the refinement may produce, beyond four per seed panel, before the map is
/// refused.
const MAX_PANELS: usize = 1 << 16;
/// Most seed panels (breakpoints times periods plus the uniform grid) before the curve is refused.
const MAX_SEEDS: usize = 1 << 20;
/// Weight of the evaluator-noise floor (see `noise_rel`) in the panel tests.
const NOISE_C: f64 = 16.0;
/// A panel is accepted when its whole and split estimates differ by at most this times the
/// initial length estimate.
const PANEL_TOL: f64 = 1e-14;
/// A panel `[a, b]` with `b - a` at most this times `max(|a|, |b|, 1)` is accepted as it is: a
/// kink cannot be resolved further in double precision.
const MIN_REL_WIDTH: f64 = 4.0 * f64::EPSILON;
/// Node count from which the inverse is evaluated in parallel.
const PAR_NODES: usize = 1 << 11;
/// Relative speed spread below which the parametrization counts as arc-length proportional.
const UNIFORM_SPREAD: f64 = 1e-13;

/// Arc length as a function of the edge fraction `tau` in `[0, 1]` (from the edge's start).
///
/// Panels are refined locally where the speed is not smooth (repeated knots, kinks). A panel is
/// accepted only if (1) its 5-point Gauss-Legendre estimate matches the sum over its halves,
/// (2) it matches an endpoint-including Gauss-Lobatto estimate, and (3) the chord does not
/// exceed the arc length. (2) and (3) see the outer ~5% of a panel that the Gauss-Legendre
/// nodes miss. The initial panels are seeded at the curve's
/// [`breakpoints`](ParametricCurve::breakpoints) (interior knots, polyline vertices) inside the
/// edge's range, so every smooth piece is integrated on its own, however short. Limitation: a
/// curve that is not C-infinity somewhere it does not report as a breakpoint is only found by
/// the adaptive refinement.
pub(crate) struct ArcMap<'a> {
    curve: &'a dyn ParametricCurve,
    cc: CurveCarrier,
    span: f64,
    /// Panel breakpoints in the edge fraction (`0 ..= 1`).
    tb: Vec<f64>,
    /// Arc length at each breakpoint.
    cum: Vec<f64>,
    total: f64,
    uniform: bool,
}

/// True when `[a, b]` is too narrow to split or to keep as a separate seed panel.
fn is_tiny(a: f64, b: f64) -> bool {
    let m = 0.5 * (a + b);
    b - a <= MIN_REL_WIDTH * a.abs().max(b.abs()).max(1.0) || !(m > a && m < b)
}

/// One panel `[a, b]` (edge fractions), its 5-point integral, the parameter width of the
/// smooth piece (between breakpoints) that contains it, and whether its endpoint tests fail
/// (computed once, when the panel is created).
#[derive(Clone, Copy)]
struct Panel {
    a: f64,
    b: f64,
    i: f64,
    w: f64,
    bad: bool,
}

/// Relative noise of the speed evaluation inside a smooth piece of parameter width `w` on the
/// parameter range `[lo, hi]`. Spline basis evaluation divides parameter differences, which carry
/// an absolute error of `eps * max(|lo|, |hi|)`, so the result is that over `w`, relative.
fn noise_rel(lo: f64, hi: f64, w: f64) -> f64 {
    (f64::EPSILON * lo.abs().max(hi.abs()) / w).min(1.0)
}

impl<'a> ArcMap<'a> {
    pub(crate) fn new(curve: &'a dyn ParametricCurve, cc: CurveCarrier) -> Result<Self> {
        let span = (cc.range.hi - cc.range.lo).abs();
        if !(cc.range.lo.is_finite() && cc.range.hi.is_finite() && span > 0.0) {
            return Err(SpacingError::Geometry("unbounded or empty curve range".into()));
        }
        let mut map = ArcMap { curve, cc, span, tb: Vec::new(), cum: Vec::new(), total: 0.0, uniform: false };
        let (mut smin, mut smax) = (f64::INFINITY, 0.0f64);
        // `scale` is the initial length estimate, known only after the seed panels are integrated.
        let mut eval = |map: &ArcMap<'_>, a: f64, b: f64, w: f64, scale: f64| -> Panel {
            let (i, lo, hi) = map.gl(a, b);
            smin = smin.min(lo);
            smax = smax.max(hi);
            let mut p = Panel { a, b, i, w, bad: false };
            if scale > 0.0 {
                p.bad = map.endpoint_bad(&p, scale);
            }
            p
        };
        let (cuts, widths) = map.cuts()?;
        let limit = MAX_PANELS + 4 * widths.len();
        let mut init: Vec<Panel> = cuts.windows(2).zip(&widths).map(|(c, w)| eval(&map, c[0], c[1], *w, 0.0)).collect();
        let l0: f64 = init.iter().map(|p| p.i).sum();
        if !(l0.is_finite() && l0 > 0.0) {
            return Err(SpacingError::Geometry("curve has zero or non-finite speed".into()));
        }
        let tol = PANEL_TOL * l0;
        let scale = l0;
        for p in &mut init {
            p.bad = map.endpoint_bad(p, scale);
        }
        // Depth-first refinement in a fixed order, so the result is deterministic.
        let mut out: Vec<Panel> = Vec::with_capacity(4 * MIN_PANELS);
        let mut stack: Vec<Panel> = init.into_iter().rev().collect();
        while let Some(p) = stack.pop() {
            let m = 0.5 * (p.a + p.b);
            let (l, r) = (eval(&map, p.a, m, p.w, scale), eval(&map, m, p.b, p.w, scale));
            let diff = (p.i - (l.i + r.i)).abs();
            if !diff.is_finite() {
                return Err(SpacingError::Geometry("curve has non-finite speed".into()));
            }
            let tiny = is_tiny(p.a, p.b);
            let bad = !tiny && (p.bad || l.bad || r.bad);
            let floor = NOISE_C * noise_rel(map.cc.range.lo, map.cc.range.hi, p.w) * p.i;
            if (diff <= tol + floor && !bad) || tiny {
                out.push(l);
                out.push(r);
            } else {
                stack.push(r);
                stack.push(l);
            }
            if out.len() + stack.len() > limit {
                return Err(SpacingError::Geometry(
                    "arc length did not converge: speed is not integrable to double precision on this curve".into(),
                ));
            }
        }
        if !(smin.is_finite() && smin > 0.0 && smax.is_finite()) {
            return Err(SpacingError::Geometry("curve has zero or non-finite speed".into()));
        }
        let mut tb = Vec::with_capacity(out.len() + 1);
        let mut cum = Vec::with_capacity(out.len() + 1);
        let mut acc = 0.0;
        tb.push(0.0);
        cum.push(0.0);
        for p in &out {
            acc += p.i;
            tb.push(p.b);
            cum.push(acc);
        }
        if !(acc.is_finite() && acc > 0.0) {
            return Err(SpacingError::Geometry("curve has zero or non-finite speed".into()));
        }
        map.total = acc;
        map.tb = tb;
        map.cum = cum;
        map.uniform = smax - smin <= UNIFORM_SPREAD * smax;
        Ok(map)
    }

    /// Initial panel edges in the edge fraction: the uniform grid merged with the curve's
    /// breakpoints (and, for a periodic curve, its seam), ascending, with no two closer than the
    /// relative width floor. Also returns the parameter width of the smooth piece (between
    /// breakpoints) containing each initial panel.
    fn cuts(&self) -> Result<(Vec<f64>, Vec<f64>)> {
        let (lo, hi) = (self.cc.range.lo, self.cc.range.hi);
        let dom = self.curve.domain();
        let period = dom.period.filter(|p| *p > 0.0 && p.is_finite());
        let mut bps = self.curve.breakpoints();
        if period.is_some() {
            // The seam is a (possible) crease of the periodic spline.
            bps.push(dom.range.lo);
        }
        let mut bpt: Vec<f64> = Vec::new();
        for bp in bps {
            // An edge may span a seam of a periodic curve: repeat each breakpoint per period.
            let (k0, k1) = match period {
                Some(p) => (((lo - bp) / p).floor(), ((hi - bp) / p).ceil()),
                None => (0.0, 0.0),
            };
            let count = k1 - k0 + 1.0;
            if !(count.is_finite() && bpt.len() as f64 + count <= MAX_SEEDS as f64) {
                return Err(SpacingError::Geometry(
                    "too many curve breakpoints in the edge range (edge spans too many periods or the curve has too many knots)".into(),
                ));
            }
            for k in (k0 as i64)..=(k1 as i64) {
                let t = bp + period.map_or(0.0, |p| k as f64 * p);
                let fwd = self.cc.sense == Sense::Forward;
                let f = (t - lo) / (hi - lo);
                let mut tau = if fwd { f } else { 1.0 - f };
                // Refine so the cut maps back onto the breakpoint itself, not an ulp beside it.
                for _ in 0..4 {
                    let miss = (t - edge_param(&self.cc, tau)) / (hi - lo);
                    if miss == 0.0 {
                        break;
                    }
                    tau += if fwd { miss } else { -miss };
                }
                if tau > 0.0 && tau < 1.0 {
                    bpt.push(tau);
                }
            }
        }
        bpt.sort_by(f64::total_cmp);
        bpt.dedup();
        // Tagged cut candidates: (tau, is_breakpoint). Breakpoints are always kept (a sliver past a
        // knot must get its own panel, or it is integrated at the neighbouring piece's speed);
        // grid points are dropped when too close to a neighbour.
        let mut taus: Vec<(f64, bool)> = bpt.iter().map(|t| (*t, true)).collect();
        taus.extend((1..MIN_PANELS).map(|j| (j as f64 / MIN_PANELS as f64, false)));
        taus.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        let representable = |a: f64, b: f64| {
            let m = 0.5 * (a + b);
            m > a && m < b
        };
        let mut cuts = vec![0.0];
        let mut last_is_bp = true;
        for (t, is_bp) in taus {
            let last = *cuts.last().unwrap_or(&0.0);
            if t <= last {
                continue;
            }
            if is_bp {
                // A grid cut crowding a breakpoint yields to it.
                if !last_is_bp && cuts.len() > 1 && is_tiny(last, t) {
                    cuts.pop();
                }
                let last = *cuts.last().unwrap_or(&0.0);
                if representable(last, t) && representable(t, 1.0) {
                    cuts.push(t);
                    last_is_bp = true;
                }
            } else if !is_tiny(last, t) && !is_tiny(t, 1.0) {
                cuts.push(t);
                last_is_bp = false;
            }
        }
        cuts.push(1.0);
        // Smooth-piece edges: 0, the breakpoints, 1.
        let mut edges = Vec::with_capacity(bpt.len() + 2);
        edges.push(0.0);
        edges.extend(bpt);
        edges.push(1.0);
        let widths = cuts
            .windows(2)
            .map(|c| {
                let m = 0.5 * (c[0] + c[1]);
                let j = edges.partition_point(|e| *e <= m).clamp(1, edges.len() - 1);
                ((edges[j] - edges[j - 1]) * self.span).max(f64::MIN_POSITIVE)
            })
            .collect();
        Ok((cuts, widths))
    }

    /// Total arc length.
    pub(crate) fn length(&self) -> f64 {
        self.total
    }

    /// `|d(point)/d(tau)|` at edge fraction `tau`.
    pub(crate) fn speed(&self, tau: f64) -> f64 {
        self.curve.d1(edge_param(&self.cc, tau)).norm() * self.span
    }

    /// The curve and carrier (curvature sampling).
    pub(crate) fn curve(&self) -> (&dyn ParametricCurve, CurveCarrier) {
        (self.curve, self.cc)
    }

    /// 5-point rule on `[a, b]`: `(integral, min speed, max speed)`.
    fn gl(&self, a: f64, b: f64) -> (f64, f64, f64) {
        let (h, mid) = (0.5 * (b - a), 0.5 * (a + b));
        let (mut s, mut lo, mut hi) = (0.0, f64::INFINITY, 0.0f64);
        for (x, w) in GL_X.iter().zip(GL_W) {
            let v = self.speed(mid + h * x);
            s += w * v;
            lo = lo.min(v);
            hi = hi.max(v);
        }
        (s * h, lo, hi)
    }

    /// Endpoint-sensitive refinement tests for a panel: Lobatto vs Legendre estimate, and the
    /// chord lower bound on the arc length.
    fn endpoint_bad(&self, p: &Panel, scale: f64) -> bool {
        let (h, mid) = (0.5 * (p.b - p.a), 0.5 * (p.a + p.b));
        let mut s = 0.0;
        // Endpoint nodes are nudged inward: a speed jump exactly at a panel end (a seeded
        // breakpoint) is harmless and must not read as unresolved.
        let (lo, hi) = (self.cc.range.lo, self.cc.range.hi);
        let nudge = (ENDPOINT_NUDGE_ULPS * f64::EPSILON * lo.abs().max(hi.abs()) / (hi - lo)).min(0.25 * h);
        for (x, w) in GLL_X.iter().zip(GLL_W) {
            let inward = if x.abs() == 1.0 { nudge * x.signum() } else { 0.0 };
            s += w * self.speed(mid + h * x - inward);
        }
        if (s * h - p.i).abs() > LOBATTO_TOL * scale + NOISE_C * noise_rel(lo, hi, p.w) * p.i {
            return true;
        }
        let (ca, cb) = (self.curve.eval(edge_param(&self.cc, p.a)), self.curve.eval(edge_param(&self.cc, p.b)));
        let chord = (cb - ca).norm();
        // Rounding of the endpoint parameters shifts the chord by (parameter ulp) x (speed).
        let quantum = f64::EPSILON * lo.abs().max(hi.abs()) / (hi - lo);
        let slack = CHORD_TOL * p.i
            + 1e-15 * scale
            + 64.0 * f64::EPSILON * (ca.x.abs().max(ca.y.abs()).max(ca.z.abs()) + cb.x.abs().max(cb.y.abs()).max(cb.z.abs()))
            + 8.0 * quantum * p.i / (p.b - p.a)
            + NOISE_C * noise_rel(lo, hi, p.w) * (ca.x.abs().max(ca.y.abs()).max(ca.z.abs()) + cb.x.abs().max(cb.y.abs()).max(cb.z.abs()));
        chord.is_nan() || chord > p.i + slack
    }

    /// Edge fraction at arc length `s` from the start.
    fn tau_at(&self, s: f64) -> f64 {
        let p = self.cum.len() - 1;
        let j = self.cum.partition_point(|c| *c <= s).saturating_sub(1).min(p - 1);
        let (lo, hi) = (self.tb[j], self.tb[j + 1]);
        let target = s - self.cum[j];
        let cell = self.cum[j + 1] - self.cum[j];
        if target <= 0.0 {
            return lo;
        }
        if target >= cell {
            return hi;
        }
        let (mut bl, mut bh) = (lo, hi);
        let mut x = lo + (hi - lo) * target / cell;
        for _ in 0..64 {
            let f = self.gl(lo, x).0 - target;
            if f == 0.0 {
                return x;
            }
            if f > 0.0 {
                bh = x;
            } else {
                bl = x;
            }
            let mut nx = x - f / self.speed(x);
            if !(nx >= bl && nx <= bh) {
                nx = 0.5 * (bl + bh);
            }
            let done = (nx - x).abs() <= 4.0 * f64::EPSILON * nx.abs();
            x = nx;
            if done {
                break;
            }
        }
        x
    }

    /// Edge fractions for increasing arc-length fractions `a_k` of the total length.
    pub(crate) fn taus(&self, arc: &[f64]) -> Vec<f64> {
        if self.uniform {
            return arc.to_vec();
        }
        let f = |a: &f64| self.tau_at(a * self.total);
        if arc.len() >= PAR_NODES { arc.par_iter().map(f).collect() } else { arc.iter().map(f).collect() }
    }
}
