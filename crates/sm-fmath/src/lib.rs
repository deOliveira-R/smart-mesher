//! Portable transcendental functions (ruling C12): `libm` pinned `=0.2.16`, the same bits on
//! every platform, unlike `f64::sin` & co (Apple libm vs glibc differ by 1 ulp).
//!
//! Use the `fm_*` methods of [`FMath`] wherever a value can reach a hash or a decision. The
//! names differ from the inherent `f64` methods on purpose (inherent methods win method
//! resolution, so a same-named trait method would silently never be called).

/// `f64` extension: `fm_x` is the portable `x`.
pub trait FMath: Sized {
    /// Portable `sin`.
    fn fm_sin(self) -> f64;
    /// Portable `cos`.
    fn fm_cos(self) -> f64;
    /// Portable `(sin, cos)`.
    fn fm_sin_cos(self) -> (f64, f64);
    /// Portable `tan`.
    fn fm_tan(self) -> f64;
    /// Portable `atan`.
    fn fm_atan(self) -> f64;
    /// Portable `atan2(self, x)`.
    fn fm_atan2(self, x: f64) -> f64;
    /// Portable `asin`.
    fn fm_asin(self) -> f64;
    /// Portable `acos`.
    fn fm_acos(self) -> f64;
    /// Portable `hypot`.
    fn fm_hypot(self, y: f64) -> f64;
    /// Portable `exp`.
    fn fm_exp(self) -> f64;
    /// Portable `exp_m1`.
    fn fm_exp_m1(self) -> f64;
    /// Portable natural log.
    fn fm_ln(self) -> f64;
    /// Portable `ln_1p`.
    fn fm_ln_1p(self) -> f64;
    /// Portable `log2`.
    fn fm_log2(self) -> f64;
    /// Portable `log10`.
    fn fm_log10(self) -> f64;
    /// Portable `powf`.
    fn fm_powf(self, y: f64) -> f64;
    /// Portable `cbrt`.
    fn fm_cbrt(self) -> f64;
    /// Portable `sinh`.
    fn fm_sinh(self) -> f64;
    /// Portable `cosh`.
    fn fm_cosh(self) -> f64;
}

impl FMath for f64 {
    fn fm_sin(self) -> f64 {
        libm::sin(self)
    }
    fn fm_cos(self) -> f64 {
        libm::cos(self)
    }
    fn fm_sin_cos(self) -> (f64, f64) {
        libm::sincos(self)
    }
    fn fm_tan(self) -> f64 {
        libm::tan(self)
    }
    fn fm_atan(self) -> f64 {
        libm::atan(self)
    }
    fn fm_atan2(self, x: f64) -> f64 {
        libm::atan2(self, x)
    }
    fn fm_asin(self) -> f64 {
        libm::asin(self)
    }
    fn fm_acos(self) -> f64 {
        libm::acos(self)
    }
    fn fm_hypot(self, y: f64) -> f64 {
        libm::hypot(self, y)
    }
    fn fm_exp(self) -> f64 {
        libm::exp(self)
    }
    fn fm_exp_m1(self) -> f64 {
        libm::expm1(self)
    }
    fn fm_ln(self) -> f64 {
        libm::log(self)
    }
    fn fm_ln_1p(self) -> f64 {
        libm::log1p(self)
    }
    fn fm_log2(self) -> f64 {
        libm::log2(self)
    }
    fn fm_log10(self) -> f64 {
        libm::log10(self)
    }
    fn fm_powf(self, y: f64) -> f64 {
        libm::pow(self, y)
    }
    fn fm_cbrt(self) -> f64 {
        libm::cbrt(self)
    }
    fn fm_sinh(self) -> f64 {
        libm::sinh(self)
    }
    fn fm_cosh(self) -> f64 {
        libm::cosh(self)
    }
}
