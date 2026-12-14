//! Tiny 2D polygon helpers (areas, convexity, convex clipping) used for overlap areas.

/// A 2D point.
pub(crate) type P2 = [f64; 2];

/// Signed area (counter-clockwise positive).
pub(crate) fn signed_area(poly: &[P2]) -> f64 {
    let n = poly.len();
    let mut a = 0.0;
    for i in 0..n {
        let (p, q) = (poly[i], poly[(i + 1) % n]);
        a += p[0] * q[1] - q[0] * p[1];
    }
    0.5 * a
}

/// True if the polygon is convex within `eps` (collinear points allowed), either winding.
pub(crate) fn is_convex(poly: &[P2], eps: f64) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut sign = 0.0f64;
    for i in 0..n {
        let (a, b, c) = (poly[i], poly[(i + 1) % n], poly[(i + 2) % n]);
        let cross = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
        if cross.abs() <= eps {
            continue;
        }
        if sign == 0.0 {
            sign = cross.signum();
        } else if cross.signum() != sign {
            return false;
        }
    }
    true
}

/// Sutherland-Hodgman: `subject` clipped to the convex polygon `clip` (both counter-clockwise).
pub(crate) fn clip_convex(subject: &[P2], clip: &[P2]) -> Vec<P2> {
    // Two buffers swapped per clip edge, sized for the worst growth (one vertex per clip edge
    // can be added twice at most: capacity of subject + clip is enough in practice and grows if not).
    let mut out: Vec<P2> = Vec::with_capacity(subject.len() + clip.len() + 2);
    out.extend_from_slice(subject);
    let mut input: Vec<P2> = Vec::with_capacity(out.capacity());
    let n = clip.len();
    for i in 0..n {
        if out.is_empty() {
            break;
        }
        let (a, b) = (clip[i], clip[(i + 1) % n]);
        let inside = |p: P2| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) >= 0.0;
        let inter = |p: P2, q: P2| -> P2 {
            let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
            let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
            let den = dx * ey - dy * ex;
            if den == 0.0 {
                return p;
            }
            let t = ((a[0] - p[0]) * ey - (a[1] - p[1]) * ex) / den;
            [p[0] + t * dx, p[1] + t * dy]
        };
        std::mem::swap(&mut input, &mut out);
        out.clear();
        for j in 0..input.len() {
            let (cur, prev) = (input[j], input[(j + input.len() - 1) % input.len()]);
            match (inside(cur), inside(prev)) {
                (true, true) => out.push(cur),
                (true, false) => {
                    out.push(inter(prev, cur));
                    out.push(cur);
                }
                (false, true) => out.push(inter(prev, cur)),
                (false, false) => {}
            }
        }
    }
    out
}

/// The polygon counter-clockwise; a copy only when the winding must be flipped.
fn orient(p: &[P2]) -> std::borrow::Cow<'_, [P2]> {
    if signed_area(p) < 0.0 {
        let mut v = p.to_vec();
        v.reverse();
        std::borrow::Cow::Owned(v)
    } else {
        std::borrow::Cow::Borrowed(p)
    }
}

/// Area of the intersection of two simple polygons when at least one is convex, else `None`.
pub(crate) fn intersection_area(a: &[P2], b: &[P2], eps: f64) -> Option<f64> {
    let (a, b) = (orient(a), orient(b));
    let (subject, clip) = if is_convex(&b, eps) {
        (&a, &b)
    } else if is_convex(&a, eps) {
        (&b, &a)
    } else {
        return None;
    };
    let c = clip_convex(subject, clip);
    Some(if c.len() < 3 { 0.0 } else { signed_area(&c).abs() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use proptest::test_runner::TestRunner;

    /// The allocating form the buffers replaced, kept as the reference for bit-identity.
    fn clip_reference(subject: &[P2], clip: &[P2]) -> Vec<P2> {
        let mut out: Vec<P2> = subject.to_vec();
        let n = clip.len();
        for i in 0..n {
            if out.is_empty() {
                break;
            }
            let (a, b) = (clip[i], clip[(i + 1) % n]);
            let inside = |p: P2| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) >= 0.0;
            let inter = |p: P2, q: P2| -> P2 {
                let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
                let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
                let den = dx * ey - dy * ex;
                if den == 0.0 {
                    return p;
                }
                let t = ((a[0] - p[0]) * ey - (a[1] - p[1]) * ex) / den;
                [p[0] + t * dx, p[1] + t * dy]
            };
            let input = std::mem::take(&mut out);
            for j in 0..input.len() {
                let (cur, prev) = (input[j], input[(j + input.len() - 1) % input.len()]);
                match (inside(cur), inside(prev)) {
                    (true, true) => out.push(cur),
                    (true, false) => {
                        out.push(inter(prev, cur));
                        out.push(cur);
                    }
                    (false, true) => out.push(inter(prev, cur)),
                    (false, false) => {}
                }
            }
        }
        out
    }

    fn regular(n: usize, r: f64, c: P2, phase: f64) -> Vec<P2> {
        use sm_fmath::FMath;
        (0..n)
            .map(|k| {
                let t = phase + std::f64::consts::TAU * k as f64 / n as f64;
                [c[0] + r * t.fm_cos(), c[1] + r * t.fm_sin()]
            })
            .collect()
    }

    #[test]
    fn squares_overlap_by_the_analytic_area() {
        let sq = |x: f64, y: f64| vec![[x, y], [x + 1.0, y], [x + 1.0, y + 1.0], [x, y + 1.0]];
        let a = intersection_area(&sq(0.0, 0.0), &sq(0.5, 0.5), 1e-12).unwrap();
        assert!((a - 0.25).abs() < 1e-15, "{a}");
        // Clockwise input gives the same area.
        let mut cw = sq(0.5, 0.5);
        cw.reverse();
        let b = intersection_area(&sq(0.0, 0.0), &cw, 1e-12).unwrap();
        assert_eq!(a.to_bits(), b.to_bits());
        assert_eq!(intersection_area(&sq(0.0, 0.0), &sq(3.0, 0.0), 1e-12).unwrap(), 0.0);
    }

    #[test]
    fn buffered_clip_is_bit_identical_to_the_allocating_one() {
        let mut runner = TestRunner::new(sm_testkit::strategies::config(300));
        let poly = (3usize..9, 0.2f64..2.0, -1.0f64..1.0, -1.0f64..1.0, 0.0f64..6.3);
        runner
            .run(&(poly.clone(), poly), |(p, q)| {
                let a = regular(p.0, p.1, [p.2, p.3], p.4);
                let b = regular(q.0, q.1, [q.2, q.3], q.4);
                let (x, y) = (clip_convex(&a, &b), clip_reference(&a, &b));
                prop_assert_eq!(x.len(), y.len());
                for (u, v) in x.iter().zip(&y) {
                    prop_assert_eq!(u[0].to_bits(), v[0].to_bits());
                    prop_assert_eq!(u[1].to_bits(), v[1].to_bits());
                }
                Ok(())
            })
            .unwrap();
    }
}
