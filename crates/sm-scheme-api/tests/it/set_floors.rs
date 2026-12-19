//! W6-11 TIDY item 4: the floor retry of the set chains. A floor (`Range { min, max: None }` on a
//! chain source with a size goal) is a preference. The solve is retried only on a proven
//! infeasibility whose conflict names a floor, dropping only the floors it names; a refusal that
//! carries a code (effort, node budget) is not retried.

use crate::many_to_one::{Fixture, fixture};
use crate::set_check::good;
use sm_core::EntityId;
use sm_model_api::Model;
use sm_scheme_api::stubs as stub_schemes;
use sm_scheme_api::*;
use sm_topo_api::{CellComplex, CoedgeKind, TopologyViewExt};
use std::sync::Mutex;

/// The reference solver, except that its first call refuses naming the first floor present
/// (`reason`); it records how many floors each call saw.
struct Refuser {
    reason: &'static str,
    seen: Mutex<Vec<usize>>,
}

fn is_floor(r: &Record<IntervalConstraint>) -> bool {
    matches!(r.item, IntervalConstraint::Range { max: None, .. })
}

impl IntervalSolver for Refuser {
    fn solve(&self, edges: &[EntityId], rows: &[Record<IntervalConstraint>]) -> Result<Vec<(EntityId, u32)>, Infeasible> {
        let floors: Vec<ConstraintId> = rows.iter().filter(|r| is_floor(r)).map(|r| r.id).collect();
        let first_call = {
            let mut seen = self.seen.lock().unwrap();
            seen.push(floors.len());
            seen.len() == 1
        };
        match floors.first() {
            Some(first) if first_call => Err(Infeasible::new(self.reason, vec![*first], Vec::new())),
            _ => ReferenceIntervalSolver::default().solve(edges, rows),
        }
    }
}

struct SetBrick;

impl Scheme for SetBrick {
    fn name(&self) -> &str {
        "setbrick"
    }
    fn dim(&self) -> SchemeDim {
        SchemeDim::Volume
    }
    fn caps(&self, _p: &Params) -> Caps {
        Caps::HEX | Caps::WEDGE
    }
    fn applicability(&self, _cx: &PlanCtx<'_>, _t: Target, _p: &Params) -> Applicability {
        Applicability::yes(70, "test")
    }
    fn requirements(&self, _cx: &PlanCtx<'_>, _t: Target, p: &Params, out: &mut Requirements<'_>) -> Result<()> {
        out.copy_set(p.get::<SetCopy>("setbrick", "set")?.ok_or_else(|| SchemeError::Input("no set".into()))?);
        Ok(())
    }
    fn generate(&self, _cx: &GenCtx<'_>, target: Target, _p: &Params) -> std::result::Result<Patch, GenerateFailure> {
        Ok(Patch::new(target))
    }
}

/// Every source edge asks for about four intervals by size (a goal, so a floor on each).
fn setup() -> (CellComplex, Fixture, MeshIntent) {
    let (topo, fx) = fixture();
    let mut intent = MeshIntent::default();
    for s in fx.sources {
        for c in topo.coedges(s).filter(|c| c.kind == CoedgeKind::Edge) {
            let e = c.key.edge;
            let (a, b) = topo.edge_ends(e).unwrap();
            let len = (sm_scheme_api::geom::vertex_point(&topo, a).unwrap() - sm_scheme_api::geom::vertex_point(&topo, b).unwrap()).norm();
            intent.set_intervals(e, Firm::auto(IntervalRequest::Size(len / 3.6)));
        }
    }
    let p = serde_json::json!({ "set": good(&topo, &fx) });
    intent.set_scheme(fx.volume, SchemeChoice::with_params("setbrick", p, Firmness::Hard));
    (topo, fx, intent)
}

fn plan_with(solver: &dyn IntervalSolver) -> Result<Plan> {
    let (topo, fx, intent) = setup();
    let mut reg = stub_schemes::registry();
    reg.register(Box::new(SetBrick)).expect("register");
    let picker = ReferenceCornerPicker;
    let driver = Driver::new(&reg, solver, &picker);
    let model = Model::new();
    driver.plan(&MeshInput::new(&topo, &model, &WholeFaces, &[fx.volume]), &intent)
}

#[test]
fn only_the_floor_the_conflict_names_is_dropped_and_logged() {
    let solver = Refuser { reason: "no integer solution", seen: Mutex::new(Vec::new()) };
    let plan = plan_with(&solver).expect("the retry succeeds");
    let seen = solver.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 2, "one refusal, one retry: {seen:?}");
    assert!(seen[0] >= 2, "the fixture has several floors: {seen:?}");
    assert_eq!(seen[1], seen[0] - 1, "exactly the named floor is dropped: {seen:?}");
    let kept = plan.problem.intervals.iter().filter(|r| is_floor(r)).count();
    assert_eq!(kept, seen[0] - 1, "the other floors stay in the plan");
    let logged = plan.attempts.iter().filter(|a| a.scheme.as_str() == "set-chain-floor").count();
    assert_eq!(logged, 1, "the dropped floor is logged: {:?}", plan.attempts);
}

#[test]
fn an_effort_refusal_is_not_retried() {
    let solver = Refuser { reason: "mesh.iia_effort: the search passed the guard", seen: Mutex::new(Vec::new()) };
    let plan = plan_with(&solver);
    assert_eq!(solver.seen.lock().unwrap().len(), 1, "no second solve after an effort refusal");
    match plan {
        Err(e) => assert!(format!("{e:?}").contains("mesh.iia_effort"), "{e:?}"),
        Ok(_) => panic!("an effort refusal must surface"),
    }
}

#[test]
fn a_conflict_that_names_no_floor_is_not_retried() {
    struct Plain(Mutex<usize>);
    impl IntervalSolver for Plain {
        fn solve(&self, _e: &[EntityId], _r: &[Record<IntervalConstraint>]) -> Result<Vec<(EntityId, u32)>, Infeasible> {
            *self.0.lock().unwrap() += 1;
            Err(Infeasible::new("a hard row", vec![ConstraintId(u32::MAX)], Vec::new()))
        }
    }
    let solver = Plain(Mutex::new(0));
    assert!(plan_with(&solver).is_err());
    assert_eq!(*solver.0.lock().unwrap(), 1);
}
