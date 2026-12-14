//! `geom::edge_size_goal`: the interval goal `integral ds / h` to an absolute error bound in
//! intervals, by local refinement. Analytic integrals, kinks (also on a panel boundary), jumps,
//! the cap, and determinism.

use sm_core::Point3;
use sm_scheme_api::geom::{self, GOAL_TOLERANCE};
use sm_scheme_api::stubs::brick_setup;
use sm_scheme_api::{SchemeError, SizeField};
use std::sync::atomic::{AtomicU64, Ordering};

/// A field from a closure, counting its evaluations.
struct Counted<F: Fn(Point3) -> f64 + Send + Sync>(F, AtomicU64);
impl<F: Fn(Point3) -> f64 + Send + Sync> Counted<F> {
    fn new(f: F) -> Self {
        Self(f, AtomicU64::new(0))
    }
    fn count(&self) -> u64 {
        self.1.load(Ordering::Relaxed)
    }
}
impl<F: Fn(Point3) -> f64 + Send + Sync> SizeField for Counted<F> {
    fn size(&self, p: Point3) -> f64 {
        self.1.fetch_add(1, Ordering::Relaxed);
        (self.0)(p)
    }
}

/// `integral_0^1 dx / (a + b |x - c|)` by hand: two logarithms, one per side of the kink.
fn kink_exact(a: f64, b: f64, c: f64) -> f64 {
    (((a + b * c) / a).ln() + ((a + b * (1.0 - c)) / a).ln()) / b
}

/// The x-edge of a unit brick under `h(x)`: the goal with its report, and the evaluation count.
fn x_edge(h: impl Fn(f64) -> f64 + Send + Sync, tol: f64) -> (geom::SizeGoal, u64) {
    let (topo, ids, _) = brick_setup([1.0, 1.0, 1.0]);
    let f = Counted::new(move |p: Point3| h(p.x));
    let r = geom::edge_size_goal_within(&topo, ids.edges[0], &f, tol).unwrap();
    (r, f.count())
}

#[test]
fn constant_field_is_exact_and_cheap() {
    let (topo, ids, _) = brick_setup([2.5, 1.0, 1.0]);
    let f = Counted::new(|_| 0.125);
    let g = geom::edge_size_goal(&topo, ids.edges[0], &f).unwrap();
    assert!((g - 20.0).abs() < 1e-12, "{g}");
    // 4 initial panels with their 5 end values: 4 * 5 + 5 evaluations; each is then assessed once:
    // its midpoint and halves (1 + 10), the two quarter midpoints and the quarters (2 + 20).
    assert_eq!(f.count(), 157);
}

#[test]
fn ln_101_within_the_contract() {
    let want = 101f64.ln();
    for tol in [1e-2, GOAL_TOLERANCE, 1e-6, 1e-9] {
        let (r, _) = x_edge(|x| 0.01 + x, tol);
        assert!((r.goal - want).abs() <= tol, "tol {tol}: {} vs {want}", r.goal);
        assert!(r.is_converged() && !r.capped);
        // Here (steep but smooth) the report is above the true error; the property test below is the guarantee.
        assert!((r.goal - want).abs() <= r.error + 1e-14, "tol {tol}: true {} reported {}", (r.goal - want).abs(), r.error);
    }
}

#[test]
fn kink_inside_a_panel_matches_the_hand_integral() {
    // h = a + b |x - c|, a kink at c = 0.3 (inside the first panel) of ds/h.
    let (a, b, c) = (0.05, 1.0, 0.3);
    let want = kink_exact(a, b, c);
    for tol in [1e-3, 1e-6, 1e-9] {
        let (r, n) = x_edge(|x| a + b * (x - c).abs(), tol);
        assert!((r.goal - want).abs() <= tol, "tol {tol}: {} vs {want}", r.goal);
        assert!(r.is_converged() && !r.capped, "tol {tol}");
        // Local refinement: far fewer evaluations than the 5 * 2^14 of the global doubling.
        assert!(n < 5000, "tol {tol}: {n} evaluations");
    }
}

#[test]
fn kink_on_a_panel_boundary() {
    // c = 0.5 is a boundary of the initial panels; c = 0.25 is one too, c = 0.125 is a boundary
    // one level down.
    for c in [0.5, 0.25, 0.125, 0.75] {
        let (a, b) = (0.05, 1.0);
        let want = kink_exact(a, b, c);
        let (r, n) = x_edge(|x| a + b * (x - c).abs(), 1e-6);
        assert!((r.goal - want).abs() <= 1e-6, "c {c}: {} vs {want}", r.goal);
        assert!(r.is_converged() && !r.capped, "c {c}");
        assert!(n < 1000, "c {c}: {n} evaluations");
    }
}

#[test]
fn minimum_of_two_terms_is_integrated_across_its_kink() {
    // h = min(0.02 + 0.5 x, 0.2): a kink at x = 0.36, and constant beyond it.
    // integral = 2 ln((0.02 + 0.5 * 0.36) / 0.02) + (1 - 0.36) / 0.2
    let want = 2.0 * (0.2f64 / 0.02).ln() + 0.64 / 0.2;
    let (r, _) = x_edge(|x| (0.02 + 0.5 * x).min(0.2), 1e-6);
    assert!((r.goal - want).abs() <= 1e-6, "{} vs {want}", r.goal);
}

#[test]
fn a_jump_costs_depth_not_the_bound() {
    // h = 0.1 for x < 0.3, 0.2 after: 3 + 3.5 intervals exactly. The error of a panel holding
    // the jump falls only as its width, so the cost is the depth, and the bound still holds.
    let (r, n) = x_edge(|x| if x < 0.3 { 0.1 } else { 0.2 }, 1e-3);
    assert!((r.goal - 6.5).abs() <= 1e-3, "{}", r.goal);
    // The error left at the jump is about its panel's width, so the panels there are split down
    // to the bar, and the report says the bound is met without reaching the cap.
    assert!(r.is_converged() && !r.capped, "{r:?}");
    assert!(n < 2000, "{n}");
}

#[test]
fn the_cap_is_reported_never_silent() {
    // A field that oscillates faster than any depth can resolve.
    let wild = |x: f64| 0.05 * (1.5 + (1.0e9 * x).sin());
    let (topo, ids, _) = brick_setup([1.0, 1.0, 1.0]);
    let f = Counted::new(move |p: Point3| wild(p.x));
    let r = geom::edge_size_goal_within(&topo, ids.edges[0], &f, 1e-9).unwrap();
    assert!(r.capped && !r.is_converged() && r.error > r.tolerance, "{r:?}");
    assert!(r.evaluations < (1 << 20) + 5000, "evaluation cap respected: {}", r.evaluations);
    // The planner-facing function turns it into a typed error naming the edge.
    let f = Counted::new(move |p: Point3| wild(p.x));
    match geom::edge_size_goal(&topo, ids.edges[0], &f) {
        Err(SchemeError::Input(m)) => assert!(m.contains("not resolved") && m.contains("capped: true"), "{m}"),
        other => panic!("expected a typed error, got {other:?}"),
    }
}

#[test]
fn bad_inputs_are_typed_errors() {
    let (topo, ids, _) = brick_setup([1.0, 1.0, 1.0]);
    let zero = Counted::new(|_| 0.0);
    assert!(geom::edge_size_goal(&topo, ids.edges[0], &zero).is_err());
    let nan = Counted::new(|_| f64::NAN);
    assert!(geom::edge_size_goal(&topo, ids.edges[0], &nan).is_err());
    let ok = Counted::new(|_| 1.0);
    for tol in [0.0, -1.0, f64::NAN] {
        assert!(geom::edge_size_goal_within(&topo, ids.edges[0], &ok, tol).is_err());
    }
}

#[test]
fn goals_are_bit_identical_across_runs_and_threads() {
    let h = |x: f64| (0.02 + 0.5 * x).min(0.2) * (1.0 + 0.1 * (40.0 * x).sin().abs());
    let (topo, ids, _) = brick_setup([1.0, 1.0, 1.0]);
    let edges: Vec<_> = ids.edges.to_vec();
    let run = |e: sm_core::EntityId| {
        let f = Counted::new(move |p: Point3| h(p.x) + 0.01 * p.y);
        let r = geom::edge_size_goal_within(&topo, e, &f, 1e-6).unwrap();
        (r.goal.to_bits(), r.error.to_bits(), r.evaluations)
    };
    let once: Vec<_> = edges.iter().map(|&e| run(e)).collect();
    let twice: Vec<_> = edges.iter().map(|&e| run(e)).collect();
    assert_eq!(once, twice);
    let threaded: Vec<_> = std::thread::scope(|s| {
        let hs: Vec<_> = edges.iter().map(|&e| s.spawn(move || run(e))).collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert_eq!(once, threaded);
}

const N_KINKS: usize = 10000;
const N_CONES: usize = 3000;

/// Seeded generator (LCG): the cases are the same on every run.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[test]
fn random_kinks_meet_the_bound_at_every_tolerance() {
    // h = a + b |x - c| on the unit edge: the closed form is the reference. With one comparison
    // of a panel against its halves, 3.6% of these cases at 1e-4 reported convergence with an
    // error up to 91 times the bound (the comparison agreed by coincidence at the kink).
    let (topo, ids, _) = brick_setup([1.0, 1.0, 1.0]);
    let mut all_bad = 0;
    for (tol, seed) in [(1e-2, 1u64), (GOAL_TOLERANCE, 12345), (1e-6, 7)] {
        let mut rng = Lcg(seed);
        let (mut worst, mut bad) = (0.0f64, 0);
        for _ in 0..N_KINKS {
            let c = rng.next();
            let a = 10f64.powf(-4.0 * rng.next() - 0.5);
            let b = 10f64.powf(2.0 * rng.next() - 1.0);
            let want = kink_exact(a, b, c);
            let f = Counted::new(move |p: Point3| a + b * (p.x - c).abs());
            let r = geom::edge_size_goal_within(&topo, ids.edges[0], &f, tol).unwrap();
            let e = (r.goal - want).abs();
            worst = worst.max(e / tol);
            if e > tol || !r.is_converged() {
                bad += 1;
                eprintln!("BAD tol {tol} c {c} a {a} b {b}: err {e} reported {} capped {}", r.error, r.capped);
            }
        }
        eprintln!("tol {tol}: worst error {worst:.3} of the bound");
        all_bad += bad;
    }
    assert_eq!(all_bad, 0, "cases outside the bound");
}

#[test]
fn random_capped_kinks_meet_the_bound_at_every_tolerance() {
    // h = min(H, a + b |x - c|) on an edge of length L in [1, 100]: a kink at c, and two more where
    // the cap H meets the cone (at distance r from c). The closed form is the reference.
    let mut rng = Lcg(99);
    let mut all_bad = 0;
    for tol in [1e-2, GOAL_TOLERANCE, 1e-6] {
        let (mut worst, mut bad) = (0.0f64, 0);
        for _ in 0..N_CONES {
            let l = 10f64.powf(2.0 * rng.next());
            let c = l * rng.next();
            let a = 10f64.powf(-4.0 * rng.next() - 0.5);
            let b = 10f64.powf(2.0 * rng.next() - 1.0);
            // The cone is at least L/100 wide on each side. Narrower ones are missed by the sampling
            // (half-width L/200: 19% of placements, see docs/design/w6/goal-integration.md, 7).
            let r = l * (0.01 + 0.49 * rng.next());
            let big_h = a + b * r;
            let (lo, hi) = ((c - r).max(0.0), (c + r).min(l));
            let want = (((a + b * (c - lo)) / a).ln() + ((a + b * (hi - c)) / a).ln()) / b + (l - (hi - lo)) / big_h;
            let (topo, ids, _) = brick_setup([l, 1.0, 1.0]);
            let f = Counted::new(move |p: Point3| (a + b * (p.x - c).abs()).min(big_h));
            let g = geom::edge_size_goal_within(&topo, ids.edges[0], &f, tol).unwrap();
            let e = (g.goal - want).abs();
            worst = worst.max(e / tol);
            if e > tol || !g.is_converged() {
                bad += 1;
                eprintln!("BAD tol {tol} L {l} c {c} a {a} b {b} H {big_h}: err {e} reported {} {g:?}", g.error);
            }
        }
        eprintln!("capped cones, tol {tol}: worst error {worst:.3} of the bound");
        all_bad += bad;
    }
    assert_eq!(all_bad, 0, "cases outside the bound");
}

#[test]
fn short_feature_on_a_long_edge_meets_the_bound() {
    // Edge of length 100, h = min(1, a + |x - c|): a feature 2 wide on an edge 100 long.
    let l = 100.0;
    let (topo, ids, _) = brick_setup([l, 1.0, 1.0]);
    for &c in &[41.23f64, 12.5, 50.0, 3.7, 87.1] {
        for &a in &[0.01f64, 0.1] {
            let r = 1.0 - a;
            let (lo, hi) = ((c - r).max(0.0), (c + r).min(l));
            let want = ((a + (c - lo)) / a).ln() + ((a + (hi - c)) / a).ln() + (l - (hi - lo));
            for tol in [1e-2, GOAL_TOLERANCE, 1e-6] {
                let f = Counted::new(move |p: Point3| (a + (p.x - c).abs()).min(1.0));
                let g = geom::edge_size_goal_within(&topo, ids.edges[0], &f, tol).unwrap();
                assert!((g.goal - want).abs() <= tol && g.is_converged(), "c {c} a {a} tol {tol}: {} vs {want}, {g:?}", g.goal);
            }
        }
    }
}

#[test]
fn random_jumps_meet_the_bound_or_report_the_cap() {
    // h = h1 for x < s, h2 after (a step at a region boundary), on an edge of length L in [1, 100]
    // with a size ratio up to 1e4; half the steps sit 10^-j of the edge from a seed panel end.
    // Closed form: s / h1 + (L - s) / h2. A panel holding the jump keeps an error of about its
    // width times the jump D = |1/h1 - 1/h2|, so the depth cap (2^-32 of the edge) is reached when
    // L D / tol is of order 2^32 or more: then the report must say capped (a typed error from
    // `edge_size_goal`), never converged with a wrong value. Measured with these seeds: every
    // converged case within 0.84 of the bound (kinks and cones: 0.45); the capped cases all have
    // L D / tol above 4e10, and none occurs at 1e-2 or 1e-3.
    const N_JUMPS: usize = 3000;
    let mut rng = Lcg(2024);
    let (mut silent, mut capped_early) = (0, 0);
    for tol in [1e-2, 1e-3, GOAL_TOLERANCE, 1e-6] {
        let (mut worst, mut capped) = (0.0f64, 0);
        for i in 0..N_JUMPS {
            let l = 10f64.powf(2.0 * rng.next());
            let s = if i % 2 == 0 {
                l * rng.next()
            } else {
                let k = (rng.next() * 3.0).floor() + 1.0;
                let j = (rng.next() * 12.0).floor() + 1.0;
                let sign = if rng.next() < 0.5 { -1.0 } else { 1.0 };
                l * (k / 4.0 + sign * 10f64.powf(-j))
            };
            let h1 = 10f64.powf(-2.0 * rng.next());
            let h2 = h1 * 10f64.powf(8.0 * rng.next() - 4.0);
            let want = s / h1 + (l - s) / h2;
            let reach = l * (1.0 / h1 - 1.0 / h2).abs() / tol;
            let (topo, ids, _) = brick_setup([l, 1.0, 1.0]);
            let f = Counted::new(move |p: Point3| if p.x < s { h1 } else { h2 });
            let g = geom::edge_size_goal_within(&topo, ids.edges[0], &f, tol).unwrap();
            let e = (g.goal - want).abs();
            // The contract's rounding floor (1e-12 of the goal) applies to large goals.
            let allowed = tol.max(1e-12 * want);
            if g.is_converged() {
                worst = worst.max(e / allowed);
                if e > allowed {
                    silent += 1;
                    eprintln!("SILENT tol {tol} L {l} s {s} h1 {h1} h2 {h2}: err {e} {g:?}");
                }
            } else {
                capped += 1;
                if !g.capped || reach < 1e10 {
                    capped_early += 1;
                    eprintln!("CAPPED EARLY tol {tol} L {l} s {s} h1 {h1} h2 {h2} reach {reach:e}: {g:?}");
                }
            }
        }
        eprintln!("jumps, tol {tol}: worst converged error {worst:.3} of the bound, {capped} capped");
    }
    assert_eq!(silent, 0, "converged reports outside the bound");
    assert_eq!(capped_early, 0, "caps where L D / tol is below 1e10");
}
