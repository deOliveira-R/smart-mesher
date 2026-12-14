//! The interval problem of a pin lattice: one coupled component of `3 n^2 + 2 n` classes, above
//! the `max_component_classes = 512` gate from n = 13 on (W6-2 IIA). Plans exist, are equal for 1
//! thread and N, never worse than the reference solver's, and a cap that stops the search is
//! named in a coded refusal.
use crate::common::{pin_lattice, pin_lattice_classes};

use rayon::ThreadPoolBuilder;
use sm_core::EntityId;
use sm_scheme_api::{IntervalConstraint, IntervalSolver, Record, ReferenceIntervalSolver};
use sm_sizing::iia::{CODE_COMPONENT_SIZE, CODE_NODE_BUDGET};
use sm_sizing::{IiaSolver, deviation_key, first_violation};

type Problem = (Vec<EntityId>, Vec<Record<IntervalConstraint>>);

fn counts(out: &[(EntityId, u32)]) -> Vec<u32> {
    out.iter().map(|x| x.1).collect()
}

/// The goals of an edge (every `Goal` row; the lattice has no other goal source).
fn goals_of(cs: &[Record<IntervalConstraint>], e: EntityId) -> Vec<f64> {
    cs.iter()
        .filter_map(|r| match &r.item {
            IntervalConstraint::Goal { edge, goal } if *edge == e => Some(*goal),
            _ => None,
        })
        .collect()
}

/// `(maximum, sum)` of the quantized relative deviations of an answer, over every goal term of
/// every edge (all edges are their own class here, so this is the solver's objective).
fn objective(p: &Problem, out: &[(EntityId, u32)]) -> (u128, u128) {
    let (mut mx, mut sm) = (0u128, 0u128);
    for (e, n) in out {
        for g in goals_of(&p.1, *e) {
            let k = deviation_key(*n, g);
            mx = mx.max(k);
            sm += k;
        }
    }
    (mx, sm)
}

fn solve_on(threads: usize, solver: IiaSolver, p: &Problem) -> Result<Vec<(EntityId, u32)>, sm_scheme_api::Infeasible> {
    ThreadPoolBuilder::new().num_threads(threads).build().expect("pool").install(|| solver.solve(&p.0, &p.1))
}

fn check_plan(p: &Problem, out: &[(EntityId, u32)]) {
    assert_eq!(out.len(), p.0.len());
    assert_eq!(first_violation(&p.0, &p.1, &counts(out)), None);
}

/// A plan exists at `n` and is equal for 1 and 4 threads (and on a second run when `twice`).
fn plan_is_stable(n: usize, twice: bool) {
    let p = pin_lattice(n, true);
    let one = solve_on(1, IiaSolver::default(), &p).expect("plan on 1 thread");
    check_plan(&p, &one);
    let many = solve_on(4, IiaSolver::default(), &p).expect("plan on 4 threads");
    assert_eq!(one, many, "n = {n}: 1 thread against 4");
    if twice {
        let again = solve_on(4, IiaSolver::default(), &p).expect("second run");
        assert_eq!(many, again, "n = {n}: two runs");
    }
}

#[test]
fn n11_plans_and_is_equal_for_one_thread_and_many() {
    assert!(pin_lattice_classes(11) <= IiaSolver::default().max_component_classes);
    plan_is_stable(11, true);
}

#[test]
fn n13_is_above_the_gate_and_plans_equal_for_one_thread_and_many() {
    // 533 classes: this component used to go to the reference solver, which finds nothing.
    assert!(pin_lattice_classes(13) > IiaSolver::default().max_component_classes);
    let p = pin_lattice(13, true);
    assert!(ReferenceIntervalSolver::default().solve(&p.0, &p.1).is_err(), "the reference solver refuses this lattice");
    plan_is_stable(13, false);
}

#[test]
fn the_search_path_is_never_worse_than_the_reference_and_the_reference_answer_is_kept_above_the_gate() {
    let (mut reference_ok, mut reference_err) = (0, 0);
    for n in 1..=6 {
        let p = pin_lattice(n, n % 2 == 1);
        let reference = ReferenceIntervalSolver::default().solve(&p.0, &p.1);
        // Everything above the gate, reference first: today's behaviour.
        let kept = IiaSolver::with_limits(0, 400_000).solve(&p.0, &p.1);
        // Everything above the gate, searched directly.
        let direct = IiaSolver::with_limits(0, 400_000).with_reference_first(false).solve(&p.0, &p.1).expect("search path");
        check_plan(&p, &direct);
        match reference {
            Ok(r) => {
                reference_ok += 1;
                assert_eq!(kept.expect("kept"), r, "n = {n}: the reference answer is kept");
                assert!(objective(&p, &direct) <= objective(&p, &r), "n = {n}: the search path is not worse than the reference");
            }
            Err(_) => {
                reference_err += 1;
                // The reference finds nothing: the search takes over and gives the same plan
                // as when it is asked first.
                assert_eq!(kept.expect("search after the reference"), direct, "n = {n}");
            }
        }
    }
    assert!(reference_ok > 0 && reference_err > 0, "the comparison must run in both arms");
}

#[test]
fn a_component_above_the_search_ceiling_is_refused_with_its_code_and_one_class_below_it_plans() {
    let p = pin_lattice(13, true);
    let classes = pin_lattice_classes(13);
    let err = IiaSolver::default().with_max_search_classes(classes - 1).solve(&p.0, &p.1).expect_err("above the ceiling");
    assert!(err.reason.starts_with(CODE_COMPONENT_SIZE), "{}", err.reason);
    assert!(
        err.reason.contains(&format!("{classes} classes")) && err.reason.contains(&format!("max_search_classes = {}", classes - 1)),
        "{}",
        err.reason
    );
    assert!(!err.constraints.is_empty(), "the refusal names the rows of the component");
    let ok = IiaSolver::default().with_max_search_classes(classes).solve(&p.0, &p.1).expect("at the ceiling");
    check_plan(&p, &ok);
}

#[test]
fn a_node_budget_that_runs_out_is_refused_with_its_code_and_the_default_budget_plans() {
    let p = pin_lattice(13, true);
    // 533 classes (above the gate, searched after the reference fails) and 261 classes (below).
    for (n, solver) in [(13, IiaSolver::with_limits(512, 3)), (9, IiaSolver::with_limits(512, 3))] {
        let p = pin_lattice(n, true);
        let err = solver.solve(&p.0, &p.1).expect_err("three nodes cannot find a feasible assignment");
        assert!(err.reason.starts_with(CODE_NODE_BUDGET), "{}", err.reason);
        assert!(
            err.reason.contains("max_nodes = 3") && err.reason.contains(&format!("{} classes", pin_lattice_classes(n))),
            "{}",
            err.reason
        );
    }
    check_plan(&p, &IiaSolver::default().solve(&p.0, &p.1).expect("default budget"));
}
