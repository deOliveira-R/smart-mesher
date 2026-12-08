//! Pinned bits, analytic values and determinism of `sm_fmath`.

use sm_fmath::FMath;
use std::f64::consts::{FRAC_PI_3, PI, TAU};

const ARGS: [f64; 8] =
    [1.0, FRAC_PI_3, 2.0 * FRAC_PI_3, 5.0 * PI / 6.0, 0.001, TAU - 1e-3, 26.0 * PI / 180.0, 34.0 * PI / 180.0];
const SIN: [u64; 8] = [
    0x3feaed548f090cee,
    0x3febb67ae8584cab,
    0x3febb67ae8584caa,
    0x3fdfffffffffffff,
    0x3f50624da5218a62,
    0xbf50624da52194d0,
    0x3fdc0e45dabe05c8,
    0x3fe1e4e88411fd13,
];
const COS: [u64; 8] = [
    0x3fe14a280fb5068c,
    0x3fdffffffffffffe,
    0xbfe0000000000002,
    0xbfebb67ae8584cab,
    0x3feffffef390876c,
    0x3feffffef390876c,
    0x3fecc2ebbb5638ca,
    0x3fea8779cda8eea4,
];

/// Same bits as `sm_geom_api::fmath` pins: a libm bump or a switch back to `std` fails here.
#[test]
fn pinned_bits() {
    for (i, &x) in ARGS.iter().enumerate() {
        let (s, c) = x.fm_sin_cos();
        assert_eq!(s.to_bits(), SIN[i], "sin arg {i}");
        assert_eq!(c.to_bits(), COS[i], "cos arg {i}");
        assert_eq!(x.fm_sin().to_bits(), s.to_bits());
        assert_eq!(x.fm_cos().to_bits(), c.to_bits());
    }
}

/// Every function against its analytic value (within a few ulp).
#[test]
fn analytic_values() {
    let u = f64::EPSILON;
    assert!((1.0f64.fm_tan() - 1.557_407_724_654_902_3).abs() < 4.0 * u);
    assert!((1.0f64.fm_atan() - PI / 4.0).abs() < u);
    assert!((1.0f64.fm_asin() - PI / 2.0).abs() < u);
    assert!((0.5f64.fm_acos() - PI / 3.0).abs() < 2.0 * u);
    assert!((1.0f64.fm_atan2(-1.0) - 3.0 * PI / 4.0).abs() < 2.0 * u);
    assert_eq!(3.0f64.fm_hypot(4.0), 5.0);
    assert!((1.0f64.fm_exp() - std::f64::consts::E).abs() < 4.0 * u);
    assert!((1e-10f64.fm_exp_m1() - 1.00000000005e-10).abs() < 1e-24);
    assert!((std::f64::consts::E.fm_ln() - 1.0).abs() < u);
    assert!((1e-10f64.fm_ln_1p() - 9.9999999995e-11).abs() < 1e-24);
    assert_eq!(8.0f64.fm_log2(), 3.0);
    assert_eq!(1000.0f64.fm_log10(), 3.0);
    assert_eq!(2.0f64.fm_powf(10.0), 1024.0);
    assert_eq!(27.0f64.fm_cbrt(), 3.0);
    assert!((1.0f64.fm_sinh() - 1.175_201_193_643_801_4).abs() < 4.0 * u);
    assert!((1.0f64.fm_cosh() - 1.543_080_634_815_243_7).abs() < 4.0 * u);
}

fn digest() -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for k in 0..2000 {
        let x = f64::from(k) * 0.00731 - 5.0;
        let (s, c) = x.fm_sin_cos();
        for v in [s, c, x.fm_tan(), x.fm_atan(), x.fm_atan2(c), x.fm_hypot(s), x.fm_exp(), x.fm_cbrt(), x.abs().fm_ln()] {
            h = (h ^ v.to_bits()).wrapping_mul(0x100000001b3);
        }
    }
    h
}

/// Two runs, and runs on other threads, give the same digest (pure functions, no state).
#[test]
fn determinism() {
    let a = digest();
    assert_eq!(a, digest());
    let hs: Vec<u64> = (0..4).map(|_| std::thread::spawn(digest)).map(|t| t.join().unwrap()).collect();
    assert!(hs.iter().all(|&h| h == a));
}
