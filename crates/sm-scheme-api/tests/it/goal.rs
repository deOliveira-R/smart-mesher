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
    // 4 initial panels, then each compared with its halves: 4 * 5 + 8 * 5 evaluations, no more.
    assert_eq!(f.count(), 60);
}

#[test]
fn ln_101_within_the_contract() {
    let want = 101f64.ln();
    for tol in [1e-2, GOAL_TOLERANCE, 1e-6, 1e-9] {
        let (r, _) = x_edge(|x| 0.01 + x, tol);
        assert!((r.goal - want).abs() <= tol, "tol {tol}: {} vs {want}", r.goal);
        assert!(r.is_converged() && !r.capped);
        // The report's error is an upper estimate of the true one.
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
        assert!(n < 2000, "tol {tol}: {n} evaluations");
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
    // The cap is reached at the jump, and the error left there (about its width) is far below
    // the bound: the report says both.
    assert!(r.is_converged() && r.capped, "{r:?}");
    assert!(n < 1000, "{n}");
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
