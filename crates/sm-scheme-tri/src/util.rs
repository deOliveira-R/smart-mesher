//! Small shared helpers.

/// Smallest power of two `>= x` (`x > 0`, finite, normal), computed exactly from the bits.
pub(crate) fn pow2_ceil(x: f64) -> f64 {
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i64;
    if exp == 0 {
        return f64::MIN_POSITIVE;
    }
    let mant = bits & ((1u64 << 52) - 1);
    let e = if mant == 0 { exp } else { exp + 1 };
    f64::from_bits((e as u64) << 52)
}

/// True for a strictly positive number (false for NaN): the readable form of `!(x > 0.0)`'s
/// complement.
#[inline]
pub(crate) fn is_pos(x: f64) -> bool {
    x > 0.0
}

/// Chart span below which a coordinate under 2^-100 is not rounded to zero (2^-48: a rounding
/// moves a point by at most 2^-52 of the span, one ulp).
const SNAP_MIN_SPAN: f64 = 1.0 / (1u64 << 48) as f64;

/// Round the chart coordinates that are non-zero but below 2^-100 in magnitude (outside the
/// exact predicate range; rounding noise at a pole or axis) to zero. `Ok(None)` when nothing
/// needs rounding; [`TriError::OutOfRange`] for a non-finite or larger-than-2^100 coordinate,
/// or for a tiny one in a chart whose span is below 2^-48 (a real feature, not noise).
pub(crate) fn snap_tiny(points: &[[f64; 2]]) -> Result<Option<Vec<[f64; 2]>>, crate::error::TriError> {
    use sm_math::predicates::in_exact_range;
    let (mut lo, mut hi, mut tiny) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2], false);
    for (i, p) in points.iter().enumerate() {
        for (k, &x) in p.iter().enumerate() {
            if !x.is_finite() || (!in_exact_range(x) && x.abs() > 1.0) {
                return Err(crate::error::TriError::OutOfRange { point: i as u32 });
            }
            tiny |= !in_exact_range(x);
            lo[k] = lo[k].min(x);
            hi[k] = hi[k].max(x);
        }
    }
    if !tiny {
        return Ok(None);
    }
    let span = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    let mut out = points.to_vec();
    for (i, p) in out.iter_mut().enumerate() {
        for x in p.iter_mut() {
            if !in_exact_range(*x) {
                if span < SNAP_MIN_SPAN {
                    return Err(crate::error::TriError::OutOfRange { point: i as u32 });
                }
                *x = 0.0;
            }
        }
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::snap_tiny;
    use crate::error::TriError;

    /// The bound: 2^-100 stays, below it rounds to +0, the span threshold is 2^-48, large and
    /// non-finite values refuse naming the point.
    #[test]
    fn snap_tiny_bound() {
        let lo = 1.0 / (1u128 << 100) as f64;
        let at = |x: f64, s: f64| vec![[0.0, 0.0], [s, 0.0], [0.0, x]];
        assert_eq!(snap_tiny(&at(lo, 1.0)).unwrap(), None);
        let r = snap_tiny(&at(-lo * 0.5, 1.0)).unwrap().expect("rounded");
        assert_eq!(r[2][1].to_bits(), 0.0f64.to_bits());
        let t = 2f64.powi(-48);
        assert!(snap_tiny(&at(1e-35, t)).unwrap().is_some());
        assert!(matches!(snap_tiny(&at(1e-35, t * 0.99)), Err(TriError::OutOfRange { point: 2 })));
        for bad in [2f64.powi(101), f64::NAN] {
            assert!(matches!(snap_tiny(&at(bad, 1.0)), Err(TriError::OutOfRange { point: 2 })), "{bad}");
        }
    }
}
