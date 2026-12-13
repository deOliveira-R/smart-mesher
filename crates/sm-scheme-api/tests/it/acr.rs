//! ACR: failure codes on `Attempt`/`GenerateFailure`, and the cancellation slot of the driver.

use std::cell::RefCell;
use std::sync::Arc;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sm_core::EntityKind;
use sm_mesh_api::SerialAlloc;
use sm_mesh_api::reference::ReferenceBuilder;
use sm_op_api::{ApplyCtx, CancelToken, Control, DerivedCache, Engine, NoProgress, OpError, Registry, Services, TypedOp};
use sm_scheme_api::stubs::{brick_setup, registry};
use sm_scheme_api::{
    Applicability, Attempt, Caps, Driver, FailureKind, Firm, Firmness, GenCtx, GenerateFailure, IntervalRequest, MeshInput, MeshIntent,
    Params, Patch, Phase, PlanCtx, ReferenceCornerPicker, ReferenceIntervalSolver, Scheme, SchemeChoice, SchemeDim, SchemeError,
    Sequential, Target, WholeFaces,
};

/// A surface scheme with a high auto score that fails with a fallback, optionally with a code
/// and optionally cancelling a token first.
struct Failing {
    code: Option<&'static str>,
    cancel: Option<CancelToken>,
}

impl Scheme for Failing {
    fn name(&self) -> &str {
        "failing"
    }
    fn dim(&self) -> SchemeDim {
        SchemeDim::Surface
    }
    fn caps(&self, _p: &Params) -> Caps {
        Caps::QUAD
    }
    fn applicability(&self, _cx: &PlanCtx<'_>, _t: Target, _p: &Params) -> Applicability {
        Applicability::yes(200, "eager")
    }
    fn generate(&self, _cx: &GenCtx<'_>, t: Target, _p: &Params) -> Result<Patch, GenerateFailure> {
        if let Some(c) = &self.cancel {
            c.cancel();
        }
        let f = GenerateFailure::fallback(t, "failing", "refuses");
        Err(match self.code {
            Some(c) => f.with_code(c),
            None => f,
        })
    }
}

fn counts(ids: &sm_topo_api::fixtures::BrickIds) -> MeshIntent {
    let mut intent = MeshIntent::default();
    for i in [0, 4, 8] {
        intent.set_intervals(ids.edges[i], Firm::hard(IntervalRequest::Count(2)));
    }
    intent
}

fn sweep_z(ids: &sm_topo_api::fixtures::BrickIds) -> SchemeChoice {
    SchemeChoice::with_params("sweep", serde_json::json!({ "source": [ids.faces[4]], "target": [ids.faces[5]] }), Firmness::Hard)
}

#[test]
fn a_failure_code_reaches_the_attempts_the_planner_and_driver_record() {
    let (topo, ids, model) = brick_setup([1.0, 1.0, 1.0]);
    let mut reg = registry();
    reg.register(Box::new(Failing { code: Some("mesh.non_manifold_surface"), cancel: None })).expect("register");
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let driver = Driver::new(&reg, &solver, &picker);
    let sel = [ids.volume];
    let input = MeshInput::new(&topo, &model, &WholeFaces, &sel);
    let mut intent = counts(&ids);
    intent.set_scheme(ids.volume, sweep_z(&ids));
    let out = driver.mesh(&input, &intent, &Sequential, ReferenceBuilder::new(), &mut SerialAlloc::new()).expect("mesh");
    // The driver records the failure with its code.
    let a = out.plan.rejections.attempts().next().expect("one");
    assert_eq!((a.scheme.as_str(), a.kind), ("failing", FailureKind::Quality));
    assert_eq!(a.code.as_deref(), Some("mesh.non_manifold_surface"));
    // The planner re-records it as `Rejected` and keeps the code.
    let re: Vec<&Attempt> =
        out.attempts.iter().filter(|x| x.kind == FailureKind::Rejected && x.message.starts_with("rejected after")).collect();
    assert!(!re.is_empty(), "{:?}", out.attempts);
    assert!(re.iter().all(|x| x.code.as_deref() == Some("mesh.non_manifold_surface")), "{re:?}");
    // The code survives a JSON round trip of the stored rejections.
    let text = serde_json::to_string(&out.plan.rejections).expect("json");
    assert!(text.contains("\"code\":\"mesh.non_manifold_surface\""), "{text}");
    let back: sm_scheme_api::Rejections = serde_json::from_str(&text).expect("parse");
    assert_eq!(back, out.plan.rejections);
}

#[test]
fn uncoded_serialization_is_unchanged() {
    let t = Target::Surface(sm_core::EntityId::new(EntityKind::TopoFace, 3).expect("id"));
    let a = Attempt::new(t, sm_scheme_api::SchemeName::new("map"), Phase::Generate, FailureKind::Quality, "m");
    let g = GenerateFailure::new(t, "map", FailureKind::Quality, "r");
    let aj = serde_json::to_string(&a).expect("json");
    let gj = serde_json::to_string(&g).expect("json");
    assert_eq!(aj, ATTEMPT_JSON);
    assert_eq!(gj, FAILURE_JSON);
    // Old bytes still parse (no `code` key), and a coded value adds exactly one key.
    assert_eq!(serde_json::from_str::<Attempt>(&aj).expect("parse"), a);
    assert_eq!(serde_json::from_str::<GenerateFailure>(&gj).expect("parse"), g);
    let ac = serde_json::to_string(&a.clone().with_code("mesh.x")).expect("json");
    assert_eq!(ac, format!("{},\"code\":\"mesh.x\"}}", &aj[..aj.len() - 1]));
}

const ATTEMPT_JSON: &str =
    "{\"target\":{\"Surface\":\"TopoFace#3\"},\"scheme\":\"map\",\"phase\":\"Generate\",\"kind\":\"Quality\",\"message\":\"m\"}";
const FAILURE_JSON: &str = "{\"target\":{\"Surface\":\"TopoFace#3\"},\"scheme\":\"map\",\"kind\":\"Quality\",\"reason\":\"r\"}";

// ---- cancellation, driven through a real op so the test holds an `ApplyCtxScope`.

thread_local! {
    static TOKEN: RefCell<Option<CancelToken>> = const { RefCell::new(None) };
    static OUT: RefCell<Option<Result<(), String>>> = const { RefCell::new(None) };
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct RunMesh {
    /// The scheme cancels the token while generating.
    cancel_in_generate: bool,
}

impl TypedOp for RunMesh {
    const NAME: &'static str = "t.run_mesh";
    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let token = TOKEN.with(|t| t.borrow().clone());
        let (topo, ids, model) = brick_setup([1.0, 1.0, 1.0]);
        let mut reg = registry();
        let cancel = if self.cancel_in_generate { token } else { None };
        reg.register(Box::new(Failing { code: None, cancel })).expect("register");
        let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
        let driver = Driver::new(&reg, &solver, &picker).with_cancel(ctx.scope());
        let sel = [ids.volume];
        let input = MeshInput::new(&topo, &model, &WholeFaces, &sel);
        let mut intent = counts(&ids);
        intent.set_scheme(ids.volume, sweep_z(&ids));
        let r = driver.mesh(&input, &intent, &Sequential, ReferenceBuilder::new(), &mut SerialAlloc::new());
        let r = match r {
            Ok(_) => Ok(()),
            Err(SchemeError::Cancelled) => Err("cancelled".to_string()),
            Err(e) => Err(format!("other: {e}")),
        };
        OUT.with(|o| *o.borrow_mut() = Some(r));
        Ok(())
    }
}

fn run(pre_cancel: bool, cancel_in_generate: bool) -> Result<(), String> {
    let mut r = Registry::new();
    r.register::<RunMesh>().expect("register");
    let e = Engine::new(Arc::new(r), Services::new(), Arc::new(DerivedCache::default())).expect("engine");
    let token = CancelToken::new();
    if pre_cancel {
        token.cancel();
    }
    TOKEN.with(|t| *t.borrow_mut() = Some(token.clone()));
    OUT.with(|o| *o.borrow_mut() = None);
    let mut st = e.registry().new_state();
    let ctl = Control::new(&NoProgress, &token);
    let res = e.apply(&mut st, &RunMesh { cancel_in_generate }, &ctl);
    // An op that does not check the token itself still finishes; the engine may report
    // cancellation after the op, which is not what this test is about.
    let _ = res;
    OUT.with(|o| o.borrow_mut().take()).expect("the op ran")
}

#[test]
fn a_token_that_is_never_cancelled_replans_and_meshes() {
    assert_eq!(run(false, false), Ok(()));
}

#[test]
fn a_cancelled_token_returns_cancelled_before_planning() {
    assert_eq!(run(true, false), Err("cancelled".into()));
}

#[test]
fn cancelling_during_a_job_returns_cancelled_instead_of_replanning() {
    // Without the cancel the same failure is recovered by a re-plan (first test above).
    assert_eq!(run(false, true), Err("cancelled".into()));
}

#[test]
fn no_applicable_scheme_text_ignores_the_code() {
    let t = Target::Volume(sm_core::EntityId::new(EntityKind::TopoVolume, 1).expect("id"));
    let plain = Attempt::new(t, sm_scheme_api::SchemeName::new("tetmesh"), Phase::Generate, FailureKind::Rejected, "rejected: boom");
    let coded = plain.clone().with_code("mesh.boom");
    let err = |a: Attempt| SchemeError::NoApplicableScheme { target: t, tried: vec![a], imposed_by: Vec::new() };
    let want = "no applicable scheme for Volume(TopoVolume#1); tried [Attempt { target: Volume(TopoVolume#1), scheme: SchemeName(\"tetmesh\"), phase: Generate, kind: Rejected, message: \"rejected: boom\" }]";
    assert_eq!(err(plain.clone()).to_string(), want);
    assert_eq!(err(coded.clone()).to_string(), want);
    assert_eq!(format!("{coded:?}"), format!("{plain:?}"));
    assert_eq!(format!("{coded:#?}"), format!("{plain:#?}"));
    assert!(!format!("{coded:#?}").contains("code"));
}
