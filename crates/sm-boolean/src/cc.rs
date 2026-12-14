//! Curve-curve intersection (private to the crate; `sm-geom` has curve-surface only).
//!
//! Line/line is closed form. Every other pair is solved on the curves' evaluators: the first
//! curve is sampled, the distance to the second (a closest-point projection restricted to its
//! range) is minimized around each local minimum by golden-section search, and minima within
//! the tolerance are reported as hits; runs of samples all within the tolerance are reported as
//! overlaps. This covers the line/circle, circle/circle and NURBS cases to the accuracy of the
//! evaluators (about 1e-12 for the analytic kinds). Promotion into `sm-geom` is a W3b item.

use sm_core::{Point3, Vector3};
use sm_fmath::FMath;
use sm_geom_api::{CurveDef, Frame, Interval, ParametricCurve};

use crate::geo;

/// One curve-curve contact.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CcHit {
    /// Parameter on the first curve.
    pub t1: f64,
    /// Parameter on the second curve.
    pub t2: f64,
    /// The contact point (on the first curve).
    pub p: Point3,
}

/// Result of [`curve_curve`].
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CcResult {
    /// Isolated contacts.
    pub points: Vec<CcHit>,
    /// Parameter intervals of the first curve along which the curves coincide.
    pub overlaps: Vec<Interval>,
}

/// Distance from `p` to the part of `c` over `range`, with the parameter of the closest point.
pub(crate) fn dist_to_range(c: &dyn ParametricCurve, range: Interval, p: Point3) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64)> = None;
    let mut consider = |t: f64| {
        let d = geo::dist(c.eval(t), p);
        if best.is_none_or(|b| d < b.0) {
            best = Some((d, t));
        }
    };
    consider(range.lo);
    consider(range.hi);
    if let Ok(pr) = c.project(p, None) {
        let period = c.domain().period;
        let mut ts = vec![pr.t];
        if let Some(per) = period {
            ts.push(pr.t + per);
            ts.push(pr.t - per);
        }
        for t in ts {
            if t >= range.lo - 1e-12 * range.len().abs().max(1.0) && t <= range.hi + 1e-12 * range.len().abs().max(1.0) {
                consider(t.clamp(range.lo, range.hi));
            }
        }
    }
    best
}

/// A conservative axis box of one curve segment, for rejecting pairs before [`curve_curve`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CurveBox {
    lo: [f64; 3],
    hi: [f64; 3],
}

impl CurveBox {
    fn point(p: Point3) -> Self {
        Self { lo: [p.x, p.y, p.z], hi: [p.x, p.y, p.z] }
    }

    fn grow(&mut self, p: Point3) {
        for (k, v) in [p.x, p.y, p.z].into_iter().enumerate() {
            self.lo[k] = self.lo[k].min(v);
            self.hi[k] = self.hi[k].max(v);
        }
    }

    /// Largest absolute coordinate.
    fn scale(&self) -> f64 {
        (0..3).fold(0.0f64, |m, k| m.max(self.lo[k].abs()).max(self.hi[k].abs()))
    }
}

/// Angular slack when deciding whether an extreme of an arc lies in its range (radians). Far
/// above the rounding of the evaluators (1e-16), so an extreme within rounding of a range end is
/// always counted.
const ARC_SLACK: f64 = 1e-6;

/// Relative padding of the boxes. A computed point of a curve differs from its exact position by a
/// few units of 1e-16 times the largest coordinate involved; 1e-9 is seven orders above that.
const BOX_REL_PAD: f64 = 1e-9;

fn arc_has_angle(range: Interval, angle: f64) -> bool {
    let len = range.hi - range.lo;
    if len >= std::f64::consts::TAU - 2.0 * ARC_SLACK {
        return true;
    }
    (angle - range.lo + ARC_SLACK).rem_euclid(std::f64::consts::TAU) <= len + 2.0 * ARC_SLACK
}

fn ellipse_box(c: &dyn ParametricCurve, f: &Frame, a: f64, b: f64, r: Interval) -> CurveBox {
    let mut bx = CurveBox::point(c.eval(r.lo));
    bx.grow(c.eval(r.hi));
    let (x, y) = ([f.x.x, f.x.y, f.x.z], [f.y.x, f.y.y, f.y.z]);
    let o = [f.origin.x, f.origin.y, f.origin.z];
    for k in 0..3 {
        // Along axis k the point is o + (a x cos t + b y sin t): amplitude `amp`, maximum at
        // t = atan2(b y, a x), minimum half a turn later.
        let (p, q) = (a * x[k], b * y[k]);
        let amp = p.fm_hypot(q);
        let t_max = q.fm_atan2(p);
        if arc_has_angle(r, t_max) {
            bx.hi[k] = bx.hi[k].max(o[k] + amp);
        }
        if arc_has_angle(r, t_max + std::f64::consts::PI) {
            bx.lo[k] = bx.lo[k].min(o[k] - amp);
        }
    }
    bx
}

/// A box holding every point the evaluator can return for `d` over `r`, or `None` when none is
/// known (unbounded range, a NURBS with a non-positive weight or a non-finite coordinate).
///
/// Lines: the two end points (the evaluator is affine in the parameter). Circles and ellipses:
/// the end points and, per axis, the analytic extreme of the arc when its parameter lies in the
/// range (with [`ARC_SLACK`]). NURBS: the control-point box (convex hull property, positive
/// weights). The box is not padded; [`boxes_may_touch`] pads by the tolerance plus a rounding margin.
pub(crate) fn curve_box(d: &CurveDef, r: Interval) -> Option<CurveBox> {
    if !r.is_bounded() || r.hi < r.lo {
        return None;
    }
    let c = d.as_curve();
    let bx = match d {
        CurveDef::Line(_) => {
            let mut b = CurveBox::point(c.eval(r.lo));
            b.grow(c.eval(r.hi));
            b
        }
        CurveDef::Circle(ci) => ellipse_box(c, &ci.frame, ci.radius, ci.radius, r),
        CurveDef::Ellipse(e) => ellipse_box(c, &e.frame, e.a, e.b, r),
        CurveDef::Nurbs(n) => {
            if n.weights.as_ref().is_some_and(|w| w.iter().any(|w| w.is_nan() || *w <= 0.0)) {
                return None;
            }
            let mut it = n.control.iter();
            let mut b = CurveBox::point(*it.next()?);
            for p in it {
                b.grow(*p);
            }
            b
        }
        #[allow(unreachable_patterns)]
        _ => return None,
    };
    let finite = bx.lo.iter().chain(bx.hi.iter()).all(|v| v.is_finite());
    finite.then_some(bx)
}

/// False only when no point of the first curve can be within `tol` of a point of the second, so
/// [`curve_curve`] would find nothing. The boxes grow by `tol` plus a margin of 1e-9 of the
/// largest coordinate (and of 1), far above the rounding of the evaluators.
pub(crate) fn boxes_may_touch(a: &CurveBox, b: &CurveBox, tol: f64) -> bool {
    let pad = tol + BOX_REL_PAD * (1.0 + a.scale().max(b.scale()));
    (0..3).all(|k| a.lo[k] <= b.hi[k] + pad && b.lo[k] <= a.hi[k] + pad)
}

/// Both curves are lines: [`curve_curve`] takes its closed form (cheap), so no box test pays.
pub(crate) fn both_lines(d1: &CurveDef, d2: &CurveDef) -> bool {
    matches!((d1, d2), (CurveDef::Line(_), CurveDef::Line(_)))
}

fn line_parts(d: &CurveDef) -> Option<(Point3, Vector3)> {
    match d {
        CurveDef::Line(l) => Some((l.origin, l.dir)),
        _ => None,
    }
}

/// Intersect two curve segments within the distance `tol`.
pub(crate) fn curve_curve(d1: &CurveDef, r1: Interval, d2: &CurveDef, r2: Interval, tol: f64) -> CcResult {
    if let (Some((p1, a)), Some((p2, b))) = (line_parts(d1), line_parts(d2)) {
        return line_line(p1, a, r1, p2, b, r2, tol);
    }
    numeric(d1.as_curve(), r1, d2.as_curve(), r2, tol)
}

fn line_line(p1: Point3, a: Vector3, r1: Interval, p2: Point3, b: Vector3, r2: Interval, tol: f64) -> CcResult {
    let mut out = CcResult::default();
    let w = p1 - p2;
    let (aa, bb, ab) = (a.dot(a), b.dot(b), a.dot(b));
    let den = aa * bb - ab * ab;
    let eps1 = 1e-12 * r1.len().abs().max(1.0);
    let eps2 = 1e-12 * r2.len().abs().max(1.0);
    if den.abs() <= 1e-14 * aa * bb {
        // Parallel: collinear if the distance between the lines is within tol.
        let t_of = |p: Point3| (p - p1).dot(a) / aa;
        let off = {
            let q = p2 - p1;
            let along = q.dot(a) / aa;
            let perp = q - a * along;
            perp.norm()
        };
        if off > tol {
            return out;
        }
        // Overlap of r1 with the image of r2 on the first line's parameter.
        let (u0, u1) = (t_of(p2 + b * r2.lo), t_of(p2 + b * r2.hi));
        let (lo, hi) = (u0.min(u1).max(r1.lo), u0.max(u1).min(r1.hi));
        if hi - lo > tol / aa.sqrt() {
            out.overlaps.push(Interval::new(lo, hi));
        } else if hi - lo >= -tol / aa.sqrt() {
            let t = 0.5 * (lo + hi);
            let p = p1 + a * t;
            let s = (p - p2).dot(b) / bb;
            out.points.push(CcHit { t1: t, t2: s, p });
        }
        return out;
    }
    let (d, e) = (a.dot(w), b.dot(w));
    let t = (ab * e - bb * d) / den;
    let s = (aa * e - ab * d) / den;
    if t < r1.lo - eps1 || t > r1.hi + eps1 || s < r2.lo - eps2 || s > r2.hi + eps2 {
        return out;
    }
    let (q1, q2) = (p1 + a * t, p2 + b * s);
    if geo::dist(q1, q2) <= tol {
        out.points.push(CcHit { t1: t.clamp(r1.lo, r1.hi), t2: s.clamp(r2.lo, r2.hi), p: q1 });
    }
    out
}

fn numeric(c1: &dyn ParametricCurve, r1: Interval, c2: &dyn ParametricCurve, r2: Interval, tol: f64) -> CcResult {
    let mut out = CcResult::default();
    if !(r1.is_bounded() && r1.hi > r1.lo) {
        return out;
    }
    const N: usize = 160;
    let ts: Vec<f64> = (0..=N).map(|i| r1.lo + (r1.hi - r1.lo) * (i as f64 / N as f64)).collect();
    let dist = |t: f64| dist_to_range(c2, r2, c1.eval(t)).map(|d| d.0).unwrap_or(f64::INFINITY);
    let ds: Vec<f64> = ts.iter().map(|&t| dist(t)).collect();
    // Overlap runs: consecutive samples all within tol (and at least three of them).
    let mut i = 0;
    let mut in_overlap = vec![false; ts.len()];
    while i < ts.len() {
        if ds[i] <= tol {
            let mut j = i;
            while j + 1 < ts.len() && ds[j + 1] <= tol {
                j += 1;
            }
            if j - i >= 2 {
                for flag in in_overlap.iter_mut().take(j + 1).skip(i) {
                    *flag = true;
                }
                // Refine the run ends by bisection towards the neighbouring failing samples.
                let refine = |inside: f64, outside: f64| -> f64 {
                    let (mut a, mut b) = (inside, outside);
                    for _ in 0..60 {
                        let m = 0.5 * (a + b);
                        if dist(m) <= tol { a = m } else { b = m }
                    }
                    a
                };
                let lo = if i > 0 { refine(ts[i], ts[i - 1]) } else { ts[i] };
                let hi = if j + 1 < ts.len() { refine(ts[j], ts[j + 1]) } else { ts[j] };
                out.overlaps.push(Interval::new(lo, hi));
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }
    // Isolated minima.
    for i in 0..ts.len() {
        if in_overlap[i] {
            continue;
        }
        let left = if i > 0 { ds[i - 1] } else { f64::INFINITY };
        let right = if i + 1 < ts.len() { ds[i + 1] } else { f64::INFINITY };
        if !(ds[i] <= left && ds[i] <= right) {
            continue;
        }
        // Golden-section search on [ts[i-1], ts[i+1]].
        let (mut a, mut b) = (ts[i.saturating_sub(1)], ts[(i + 1).min(ts.len() - 1)]);
        let g = 0.618_033_988_749_894_9;
        let (mut x1, mut x2) = (b - g * (b - a), a + g * (b - a));
        let (mut f1, mut f2) = (dist(x1), dist(x2));
        for _ in 0..80 {
            if f1 < f2 {
                b = x2;
                x2 = x1;
                f2 = f1;
                x1 = b - g * (b - a);
                f1 = dist(x1);
            } else {
                a = x1;
                x1 = x2;
                f1 = f2;
                x2 = a + g * (b - a);
                f2 = dist(x2);
            }
        }
        let t = 0.5 * (a + b);
        let mut best_t = t;
        let mut best_d = dist(t);
        for cand in [ts[i], r1.lo, r1.hi] {
            if (cand - t).abs() < (b - a).abs().max(1e-9) * 4.0 + (r1.hi - r1.lo) / N as f64 && dist(cand) < best_d {
                best_t = cand;
                best_d = dist(cand);
            }
        }
        if best_d <= tol {
            let p = c1.eval(best_t);
            if let Some((_, s)) = dist_to_range(c2, r2, p)
                && out.points.iter().all(|h| (h.t1 - best_t).abs() > 1e-9 * r1.len().abs().max(1.0))
            {
                out.points.push(CcHit { t1: best_t, t2: s, p });
            }
        }
    }
    out.points.sort_by(|a, b| a.t1.total_cmp(&b.t1));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_geom_api::{Circle, Frame, Line};

    fn line(o: [f64; 3], d: [f64; 3]) -> CurveDef {
        CurveDef::Line(Line::new(Point3::new(o[0], o[1], o[2]), Vector3::new(d[0], d[1], d[2])).unwrap())
    }

    #[test]
    fn crossing_lines() {
        let r = curve_curve(
            &line([0.0; 3], [1.0, 0.0, 0.0]),
            Interval::new(0.0, 2.0),
            &line([1.0, -1.0, 0.0], [0.0, 1.0, 0.0]),
            Interval::new(0.0, 2.0),
            1e-9,
        );
        assert_eq!(r.points.len(), 1);
        assert!((r.points[0].t1 - 1.0).abs() < 1e-12 && (r.points[0].t2 - 1.0).abs() < 1e-12);
    }

    #[test]
    fn skew_and_out_of_range_lines_miss() {
        let skew = curve_curve(
            &line([0.0; 3], [1.0, 0.0, 0.0]),
            Interval::new(0.0, 2.0),
            &line([1.0, -1.0, 0.5], [0.0, 1.0, 0.0]),
            Interval::new(0.0, 2.0),
            1e-9,
        );
        assert!(skew.points.is_empty());
        let far = curve_curve(
            &line([0.0; 3], [1.0, 0.0, 0.0]),
            Interval::new(0.0, 0.5),
            &line([1.0, -1.0, 0.0], [0.0, 1.0, 0.0]),
            Interval::new(0.0, 2.0),
            1e-9,
        );
        assert!(far.points.is_empty());
    }

    #[test]
    fn collinear_lines_overlap() {
        let r = curve_curve(
            &line([0.0; 3], [1.0, 0.0, 0.0]),
            Interval::new(0.0, 2.0),
            &line([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            Interval::new(0.0, 3.0),
            1e-9,
        );
        assert_eq!(r.overlaps.len(), 1);
        assert!((r.overlaps[0].lo - 1.0).abs() < 1e-12 && (r.overlaps[0].hi - 2.0).abs() < 1e-12);
    }

    #[test]
    fn line_through_circle() {
        let c = CurveDef::Circle(Circle::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), 1.0).unwrap());
        let r = curve_curve(
            &line([-2.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            Interval::new(0.0, 4.0),
            &c,
            Interval::new(0.0, std::f64::consts::TAU),
            1e-9,
        );
        assert_eq!(r.points.len(), 2, "{r:?}");
        let ts: Vec<f64> = r.points.iter().map(|h| h.t1).collect();
        assert!((ts[0] - 1.0).abs() < 1e-9 && (ts[1] - 3.0).abs() < 1e-9, "{ts:?}");
    }

    #[test]
    fn tangent_line_touches_the_circle_once() {
        let c = CurveDef::Circle(Circle::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), 1.0).unwrap());
        let r = curve_curve(
            &line([-2.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
            Interval::new(0.0, 4.0),
            &c,
            Interval::new(0.0, std::f64::consts::TAU),
            1e-6,
        );
        assert_eq!(r.points.len(), 1, "{r:?}");
        assert!((r.points[0].t1 - 2.0).abs() < 1e-5);
    }

    #[test]
    fn circles_meet_in_two_points() {
        let a = CurveDef::Circle(Circle::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), 1.0).unwrap());
        let b = CurveDef::Circle(Circle::new(Frame::at(Point3::new(1.0, 0.0, 0.0)), 1.0).unwrap());
        let r = curve_curve(&a, Interval::new(0.0, std::f64::consts::TAU), &b, Interval::new(0.0, std::f64::consts::TAU), 1e-9);
        assert_eq!(r.points.len(), 2, "{r:?}");
        for h in &r.points {
            assert!((h.p.x - 0.5).abs() < 1e-9 && (h.p.y.abs() - 0.75f64.sqrt()).abs() < 1e-9);
        }
    }

    #[test]
    fn equal_circles_overlap() {
        let a = CurveDef::Circle(Circle::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), 1.0).unwrap());
        let r = curve_curve(&a, Interval::new(0.0, 1.0), &a, Interval::new(0.5, 2.0), 1e-9);
        assert_eq!(r.overlaps.len(), 1, "{r:?}");
        assert!((r.overlaps[0].lo - 0.5).abs() < 1e-6 && (r.overlaps[0].hi - 1.0).abs() < 1e-6);
    }

    // ---- the box reject (S11) ----

    use proptest::prelude::*;
    use proptest::test_runner::TestRunner;
    use sm_geom_api::{Ellipse, NurbsCurve};
    use std::f64::consts::TAU;

    fn frame(o: [f64; 3], z: [f64; 3]) -> Frame {
        let z = Vector3::new(z[0], z[1], z[2]);
        let z = if z.norm() < 1e-3 { Vector3::new(0.0, 0.0, 1.0) } else { z };
        Frame::from_z(Point3::new(o[0], o[1], o[2]), z).unwrap()
    }

    /// A curve and a range from the numbers of one test case. `kind` picks line, circle, ellipse
    /// or a rational quadratic NURBS arc.
    fn make(kind: u8, o: [f64; 3], z: [f64; 3], size: f64, lo: f64, len: f64) -> (CurveDef, Interval) {
        match kind % 4 {
            0 => (line(o, z), Interval::new(lo, lo + len)),
            1 => (CurveDef::Circle(Circle::new(frame(o, z), size).unwrap()), Interval::new(lo, lo + len)),
            2 => (CurveDef::Ellipse(Ellipse::new(frame(o, z), size, 0.4 * size).unwrap()), Interval::new(lo, lo + len)),
            _ => {
                let p = |k: f64| Point3::new(o[0] + k * z[0], o[1] + k * z[1], o[2] + k * z[2] * 0.5 + size * (k - 1.0));
                let n = NurbsCurve::new(2, vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], vec![p(0.0), p(1.0), p(2.0)], Some(vec![1.0, 0.7, 1.0]))
                    .unwrap();
                let a = (lo.abs() % 1.0).min(0.9);
                (CurveDef::Nurbs(n), Interval::new(a, (a + len / 8.0).min(1.0)))
            }
        }
    }

    fn curve_strategy() -> impl Strategy<Value = (u8, [f64; 3], [f64; 3], f64, f64, f64)> {
        // Mostly one plane (the coplanar case the reject serves), some tilted ones.
        let z = prop_oneof![3 => Just([0.0, 0.0, 1.0]), 1 => [-1.0f64..1.0, -1.0f64..1.0, -1.0f64..1.0]];
        (0u8..4, [-1.0f64..1.0, -1.0f64..1.0, 0.0f64..1e-12], z, 0.5f64..2.0, -7.0f64..7.0, 1.0f64..8.0)
    }

    /// The reject never drops a pair the full test would have intersected, including contacts
    /// within the tolerance and arcs whose extremes sit at the range ends.
    #[test]
    fn box_reject_never_drops_a_contact() {
        let mut runner = TestRunner::new(sm_testkit::strategies::config(900));
        let touching = std::cell::Cell::new(0usize);
        let rejected = std::cell::Cell::new(0usize);
        runner
            .run(&(curve_strategy(), curve_strategy(), prop_oneof![Just(1e-9), Just(1e-6), Just(1e-3)]), |(a, b, tol)| {
                let (d1, r1) = make(a.0, a.1, a.2, a.3, a.4, a.5);
                let (d2, r2) = make(b.0, b.1, b.2, b.3, b.4, b.5);
                let full = curve_curve(&d1, r1, &d2, r2, tol);
                let hit = !full.points.is_empty() || !full.overlaps.is_empty();
                let (b1, b2) = (curve_box(&d1, r1), curve_box(&d2, r2));
                let keep = match (&b1, &b2) {
                    (Some(x), Some(y)) => both_lines(&d1, &d2) || boxes_may_touch(x, y, tol),
                    _ => true,
                };
                touching.set(touching.get() + usize::from(hit));
                rejected.set(rejected.get() + usize::from(!keep));
                prop_assert!(keep || !hit, "dropped a contact: {d1:?} {r1:?} / {d2:?} {r2:?} tol {tol}: {full:?}");
                Ok(())
            })
            .unwrap();
        assert!(touching.get() > 40, "too few contacts to mean anything: {}", touching.get());
        assert!(rejected.get() > 100, "the box rejected too little: {}", rejected.get());
    }

    #[test]
    fn arc_box_holds_the_extremes_in_range_only() {
        let c = CurveDef::Circle(Circle::new(Frame::at(Point3::new(1.0, 2.0, 0.0)), 1.0).unwrap());
        // Quarter arc 0..pi/2: x from 1 to 2, y from 2 to 3 (extremes are the end points and the arc interior holds none else).
        let b = curve_box(&c, Interval::new(0.0, TAU / 4.0)).unwrap();
        let far = curve_box(&line([-5.0, -5.0, 0.0], [1.0, 0.0, 0.0]), Interval::new(0.0, 1.0)).unwrap();
        assert!(!boxes_may_touch(&b, &far, 1e-6));
        // The same arc seen from its missing half: x = 0 side is not inside the box.
        let left = curve_box(&line([-0.5, 2.0, 0.0], [0.0, 1.0, 0.0]), Interval::new(0.0, 1.0)).unwrap();
        assert!(!boxes_may_touch(&b, &left, 1e-6));
        // A range crossing the maximum of x (t = 0) and wrapping the period still holds it.
        let w = curve_box(&c, Interval::new(-0.5, 0.5)).unwrap();
        let probe = curve_box(&line([2.0, 2.0, 0.0], [0.0, 1.0, 0.0]), Interval::new(0.0, 0.1)).unwrap();
        assert!(boxes_may_touch(&w, &probe, 0.0));
    }

    #[test]
    fn unbounded_or_bad_weights_get_no_box() {
        let l = line([0.0; 3], [1.0, 0.0, 0.0]);
        assert!(curve_box(&l, Interval::new(0.0, f64::INFINITY)).is_none());
        assert!(curve_box(&l, Interval::new(0.0, 1.0)).is_some());
    }
}
