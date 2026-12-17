//! Identical goal terms of a class are merged into (goal, multiplicity); the effort guard.
use crate::common;

use common::{edge, records};
use sm_core::EntityId;
use sm_scheme_api::{Firmness, IntervalConstraint, IntervalSolver, Rel};
use sm_sizing::iia::{CODE_EFFORT, DEFAULT_MAX_STEPS, peak_steps, reset_peak_steps};
use sm_sizing::{IiaSolver, first_violation};

fn goal(e: EntityId, g: f64) -> IntervalConstraint {
    IntervalConstraint::Goal { edge: e, goal: g }
}

/// A hub of `copies` edges chained into one class by pair equalities, each with the goal `hub_goal`,
/// and `m` single-edge classes `x_i` with goal `x_goal` and the row `sum x_i - hub = 0`.
/// Returns the edges (hub edges first) and the records.
fn hub_problem(copies: u64, m: u64, hub_goal: f64, x_goal: f64) -> (Vec<EntityId>, Vec<sm_scheme_api::Record<IntervalConstraint>>) {
    let hub: Vec<_> = (1..=copies).map(edge).collect();
    let xs: Vec<_> = (copies + 1..=copies + m).map(edge).collect();
    let mut items = Vec::new();
    for w in hub.windows(2) {
        items.push(IntervalConstraint::Linear { terms: vec![(w[0], 1), (w[1], -1)], rel: Rel::Eq, rhs: 0 });
    }
    items.extend(hub.iter().map(|&e| goal(e, hub_goal)));
    items.extend(xs.iter().map(|&e| goal(e, x_goal)));
    let mut terms: Vec<_> = xs.iter().map(|&e| (e, 1)).collect();
    terms.push((hub[0], -1));
    items.push(IntervalConstraint::Linear { terms, rel: Rel::Eq, rhs: 0 });
    let mut edges = hub;
    edges.extend(xs);
    (edges, records(items))
}

/// 1,000 identical goals on the hub pull it to 12 (the smallest value the row allows: 12 classes
/// of at least one each), and the 12 others sit at 1 although they would like 2.
#[test]
fn a_thousand_identical_goals_give_the_analytic_optimum() {
    let (edges, cons) = hub_problem(1000, 12, 6.4, 2.0);
    let out = IiaSolver::default().solve(&edges, &cons).expect("feasible");
    assert_eq!(first_violation(&edges, &cons, &out.iter().map(|x| x.1).collect::<Vec<_>>()), None);
    for (i, (_, c)) in out.iter().enumerate() {
        assert_eq!(*c, if i < 1000 { 12 } else { 1 }, "edge {i}");
    }
}

/// The objective is lexicographic (largest relative deviation first): a hub goal of 33.4 against
/// twelve classes of goal 3.0 is met by a hub of 36 with every other class at 3 (largest deviation
/// 0.078), not by a hub of 33 (it would push three classes to 2, deviation 0.33).
#[test]
fn the_largest_deviation_is_minimized_before_the_sum() {
    let (edges, cons) = hub_problem(1000, 12, 33.4, 3.0);
    let out = IiaSolver::default().solve(&edges, &cons).expect("feasible");
    assert!(out[..1000].iter().all(|x| x.1 == 36));
    assert!(out[1000..].iter().all(|x| x.1 == 3));
}

/// The same hub as 1,000 distinct-by-one-ulp goals gives the same answer as the identical ones
/// (the merge does not change a number).
#[test]
fn identical_and_nearly_identical_goals_agree() {
    let a = hub_problem(200, 12, 6.4, 2.0);
    let ra = IiaSolver::default().solve(&a.0, &a.1).expect("feasible");
    let (edges, mut items): (Vec<_>, Vec<_>) = (a.0.clone(), a.1.iter().map(|r| r.item.clone()).collect());
    for (i, it) in items.iter_mut().enumerate() {
        if let IntervalConstraint::Goal { goal: g, .. } = it
            && i % 2 == 0
        {
            *g = f64::from_bits(g.to_bits() + 1);
        }
    }
    let rb = IiaSolver::default().solve(&edges, &records(items)).expect("feasible");
    assert_eq!(ra, rb);
}

/// An infeasible problem still names the conflicting rows: the hard 5 on the hub against a row
/// that needs at least 12.
#[test]
fn infeasible_hub_names_the_row_and_the_fixed_count() {
    let (edges, mut items) = {
        let (e, r) = hub_problem(1000, 12, 6.4, 2.0);
        (e, r.into_iter().map(|x| x.item).collect::<Vec<_>>())
    };
    let fixed_id = items.len();
    items.push(IntervalConstraint::Fixed { edge: edges[0], count: 5, firmness: Firmness::Hard });
    let cons = records(items);
    let err = IiaSolver::default().solve(&edges, &cons).expect_err("5 < 12");
    let named: Vec<u32> = err.constraints.iter().map(|c| c.0).collect();
    assert!(named.contains(&(fixed_id as u32)), "{named:?} {}", err.reason);
    assert!(named.contains(&(fixed_id as u32 - 1)), "the sum row: {named:?} {}", err.reason);
}

/// The effort guard refuses with its code and names the component; the default guard has a
/// margin of at least 100 over the effort the real component needs.
#[test]
fn the_effort_guard_refuses_with_its_code_and_the_default_plans() {
    let (edges, cons) = crate::reproducer::load();
    reset_peak_steps();
    assert!(IiaSolver::default().solve(&edges, &cons).is_ok(), "default guard");
    let used = peak_steps();
    assert!(used > 1_000, "the component does exercise the row bound: {used}");
    assert!(used < IiaSolver::default().max_steps / 100, "margin over {used}");
    let Err(err) = IiaSolver::default().with_max_steps(used / 2).solve(&edges, &cons) else { panic!("half the effort must refuse") };
    assert!(err.reason.starts_with(CODE_EFFORT), "{}", err.reason);
    assert!(err.reason.contains(&format!("max_steps = {}", used / 2)) && err.reason.contains("classes"), "{}", err.reason);
    assert!(!err.constraints.is_empty() && !err.entities.is_empty());
    // The guard is exact: the measured effort itself passes.
    assert!(IiaSolver::default().with_max_steps(used).solve(&edges, &cons).is_ok());
}

/// The default guard is at least 100 times the largest search of any deck measured (3,901,223
/// steps on the full BEAVRS deck), and low enough to refuse in minutes: under 1e9 steps.
#[test]
fn the_default_effort_guard_is_a_hundred_times_the_largest_deck_and_no_more_than_a_billion() {
    assert!(DEFAULT_MAX_STEPS >= 100 * 3_901_223, "{DEFAULT_MAX_STEPS}");
    assert!(DEFAULT_MAX_STEPS < 1_000_000_000, "{DEFAULT_MAX_STEPS}");
    assert_eq!(IiaSolver::default().max_steps, DEFAULT_MAX_STEPS);
}

/// The guard counts steps, not time: the refusal is the same at one and several threads.
#[test]
fn the_effort_refusal_is_the_same_on_one_and_many_threads() {
    let (edges, cons) = crate::reproducer::load();
    let run = |n: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(n).build().expect("pool");
        pool.install(|| match IiaSolver::default().with_max_steps(1000).solve(&edges, &cons) {
            Err(e) => (e.reason, e.constraints, e.entities),
            Ok(_) => panic!("refused"),
        })
    };
    assert_eq!(run(1), run(4));
}
