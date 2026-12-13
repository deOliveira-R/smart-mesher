//! Input validation.

use crate::error::TetError;
use crate::geom::{V3, coord_ok};

fn norm0(x: f64) -> f64 {
    if x == 0.0 { 0.0 } else { x }
}

/// Finite, in exact range, and no duplicate coordinates.
pub(crate) fn check_points(points: &[V3]) -> Result<(), TetError> {
    for (i, p) in points.iter().enumerate() {
        if let Some(axis) = p.iter().position(|&x| !(x.is_finite() && coord_ok(x))) {
            return Err(TetError::CoordinateRange { point: i as u32, axis: axis as u8, value: p[axis] });
        }
    }
    let idx = lex_order(points);
    for w in idx.windows(2) {
        let (p, q) = (points[w[0] as usize], points[w[1] as usize]);
        if (0..3).all(|k| norm0(p[k]) == norm0(q[k])) {
            return Err(TetError::DuplicatePoint { a: w[0], b: w[1] });
        }
    }
    Ok(())
}

/// The model span (largest bounding-box extent) below which a coordinate under 2^-100 is not
/// rounded to zero: 2^-48, so a snap moves a point by at most 2^-52 of the span (one ulp).
const SNAP_MIN_SPAN: f64 = 1.0 / (1u64 << 48) as f64;

/// Round the input coordinates that are non-zero but smaller than 2^-100 in magnitude to zero,
/// the one case where a finite coordinate is outside the exact predicate range yet harmless:
/// the shift is below 2^-100 absolute, at most 2^-52 of the model span (rounding noise of the
/// geometry kernel, e.g. a cone apex or sphere pole built by a rotation). Returns `None` when
/// nothing needs rounding. Non-finite coordinates, those above 2^100, and tiny ones in a model
/// whose span is below 2^-48 are [`TetError::CoordinateRange`]. The tets are built and checked
/// exactly on the rounded points; the returned mesh carries the caller's unrounded points, each
/// within 2^-100 of the point the checks saw.
pub(crate) fn snap_tiny(points: &[V3]) -> Result<Option<Vec<V3>>, TetError> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut tiny = false;
    for (i, p) in points.iter().enumerate() {
        for (k, &x) in p.iter().enumerate() {
            if !x.is_finite() || (!coord_ok(x) && x.abs() > 1.0) {
                return Err(TetError::CoordinateRange { point: i as u32, axis: k as u8, value: x });
            }
            tiny |= !coord_ok(x);
            lo[k] = lo[k].min(x);
            hi[k] = hi[k].max(x);
        }
    }
    if !tiny {
        return Ok(None);
    }
    let span = (0..3).map(|k| hi[k] - lo[k]).fold(0.0f64, f64::max);
    let mut out = points.to_vec();
    for (i, p) in out.iter_mut().enumerate() {
        for (k, x) in p.iter_mut().enumerate() {
            if !coord_ok(*x) {
                if span < SNAP_MIN_SPAN {
                    return Err(TetError::CoordinateRange { point: i as u32, axis: k as u8, value: *x });
                }
                *x = 0.0;
            }
        }
    }
    Ok(Some(out))
}

/// Point indices in lexicographic coordinate order (ties by index).
pub(crate) fn lex_order(points: &[V3]) -> Vec<u32> {
    let mut idx: Vec<u32> = (0..points.len() as u32).collect();
    idx.sort_unstable_by(|&a, &b| {
        let (p, q) = (points[a as usize], points[b as usize]);
        norm0(p[0])
            .total_cmp(&norm0(q[0]))
            .then(norm0(p[1]).total_cmp(&norm0(q[1])))
            .then(norm0(p[2]).total_cmp(&norm0(q[2])))
            .then(a.cmp(&b))
    });
    idx
}

fn find(parent: &mut [u32], mut x: u32) -> u32 {
    while parent[x as usize] != x {
        parent[x as usize] = parent[parent[x as usize] as usize];
        x = parent[x as usize];
    }
    x
}

/// Check the surface: indices, degenerate triangles, closure/manifoldness with consistent
/// orientation, and shell volumes.
pub(crate) fn check_surface(points: &[V3], tris: &[[u32; 3]]) -> Result<(), TetError> {
    if tris.is_empty() {
        return Err(TetError::BadOption("the surface has no triangles".into()));
    }
    check_points(points)?;
    let n = points.len() as u32;
    for (i, t) in tris.iter().enumerate() {
        let tri = i as u32;
        if let Some(&index) = t.iter().find(|&&x| x >= n) {
            return Err(TetError::BadIndex { tri, index });
        }
        if t[0] == t[1] || t[1] == t[2] || t[0] == t[2] {
            return Err(TetError::DegenerateTri { tri });
        }
        let [a, b, c] = t.map(|x| points[x as usize]);
        let o2 = |p: [usize; 2]| sm_math::orient2d([a[p[0]], a[p[1]]], [b[p[0]], b[p[1]]], [c[p[0]], c[p[1]]]);
        if o2([0, 1]).is_zero() && o2([1, 2]).is_zero() && o2([2, 0]).is_zero() {
            return Err(TetError::DegenerateTri { tri });
        }
    }
    // Edge use table: (min, max, forward, tri).
    let mut uses: Vec<(u32, u32, bool, u32)> = Vec::with_capacity(tris.len() * 3);
    for (i, t) in tris.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            uses.push((a.min(b), a.max(b), a < b, i as u32));
        }
    }
    uses.sort_unstable();
    let mut parent: Vec<u32> = (0..tris.len() as u32).collect();
    let mut i = 0;
    while i < uses.len() {
        let mut j = i + 1;
        while j < uses.len() && uses[j].0 == uses[i].0 && uses[j].1 == uses[i].1 {
            j += 1;
        }
        let edge = [uses[i].0, uses[i].1];
        match j - i {
            1 => return Err(TetError::NotClosed { edge }),
            2 => {
                if uses[i].2 == uses[i + 1].2 {
                    return Err(TetError::NotClosed { edge });
                }
                let (ra, rb) = (find(&mut parent, uses[i].3), find(&mut parent, uses[i + 1].3));
                if ra != rb {
                    parent[ra.max(rb) as usize] = ra.min(rb);
                }
            }
            _ => return Err(TetError::NonManifold { edge }),
        }
        i = j;
    }
    // Shell volumes (divergence theorem about the centroid of the points).
    let mut c = [0.0; 3];
    for p in points {
        for k in 0..3 {
            c[k] += p[k];
        }
    }
    for x in &mut c {
        *x /= points.len().max(1) as f64;
    }
    let mut vol: std::collections::BTreeMap<u32, (f64, f64)> = std::collections::BTreeMap::new();
    for (i, t) in tris.iter().enumerate() {
        let r = find(&mut parent, i as u32);
        let q = |k: usize| crate::geom::sub(points[t[k] as usize], c);
        let v = crate::geom::dot(q(0), crate::geom::cross(q(1), q(2))) / 6.0;
        let e = vol.entry(r).or_insert((0.0, 0.0));
        e.0 += v;
        e.1 += v.abs();
    }
    let mut total = 0.0;
    let mut scale = 0.0;
    for (&root, &(v, a)) in &vol {
        if v.abs() <= 1e-13 * a {
            return Err(TetError::InvertedShell { tri: root });
        }
        total += v;
        scale += a;
    }
    if total <= 1e-13 * scale {
        let tri = vol.keys().next().copied().unwrap_or(0);
        return Err(TetError::InvertedShell { tri });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LO: f64 = 1.0 / (1u128 << 100) as f64;

    /// The bound of the snap: values at 2^-100 stay, those below go to zero (span 1), and
    /// the span threshold is 2^-48.
    #[test]
    fn snap_tiny_bound() {
        let at = |x: f64, s: f64| vec![[0.0, 0.0, 0.0], [s, 0.0, 0.0], [0.0, x, 0.0]];
        assert_eq!(snap_tiny(&at(LO, 1.0)).unwrap(), None, "2^-100 is in range");
        assert_eq!(snap_tiny(&at(-LO, 1.0)).unwrap(), None);
        let s = snap_tiny(&at(LO * 0.999, 1.0)).unwrap().expect("rounded");
        assert_eq!(s[2], [0.0, 0.0, 0.0]);
        assert_eq!(s[1], [1.0, 0.0, 0.0], "other coordinates untouched");
        let s = snap_tiny(&at(-1e-300, 1.0)).unwrap().expect("rounded");
        assert_eq!(s[2][1].to_bits(), 0.0f64.to_bits(), "negative tiny becomes +0");
        // Span threshold 2^-48: at it rounds, below it refuses and names the coordinate.
        let t = 2f64.powi(-48);
        assert!(snap_tiny(&at(1e-35, t)).unwrap().is_some());
        match snap_tiny(&at(1e-35, t * 0.99)) {
            Err(TetError::CoordinateRange { point: 2, axis: 1, value }) => assert_eq!(value, 1e-35),
            other => panic!("{other:?}"),
        }
        // Large and non-finite values refuse whatever the span.
        for bad in [2f64.powi(101), f64::NAN, f64::NEG_INFINITY] {
            let mut p = at(0.0, 1.0);
            p[1][2] = bad;
            assert!(matches!(snap_tiny(&p), Err(TetError::CoordinateRange { point: 1, axis: 2, .. })), "{bad}");
        }
    }
}
