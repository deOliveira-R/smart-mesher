//! A re-plan after a generation failure reuses the jobs whose plan inputs did not change, and
//! the result equals the one of a run that planned the rejection from the start.

use sm_mesh_api::reference::ReferenceBuilder;
use sm_mesh_api::{SerialAlloc, geometry_hash, topology_hash};
use sm_scheme_api::stubs::{AlwaysFail, Equal, Map, Pave, Submap, Sweep, Tri, brick_setup};
use sm_scheme_api::{
    Applicability, Caps, Driver, Firm, Firmness, GenCtx, GenerateFailure, IntervalCtx, IntervalRequest, IntervalSink, MeshInput,
    MeshIntent, Params, Patch, PlanCtx, ReferenceCornerPicker, ReferenceIntervalSolver, Requirements, Scheme, SchemeChoice, SchemeDim,
    SchemeRegistry, Sequential, Target, WholeFaces,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// `Equal` that counts its generate calls.
struct CountingEqual(Equal, Arc<AtomicUsize>);

impl Scheme for CountingEqual {
    fn name(&self) -> &str {
        self.0.name()
    }
    fn dim(&self) -> SchemeDim {
        self.0.dim()
    }
    fn caps(&self, p: &Params) -> Caps {
        self.0.caps(p)
    }
    fn applicability(&self, cx: &PlanCtx<'_>, t: Target, p: &Params) -> Applicability {
        self.0.applicability(cx, t, p)
    }
    fn requirements(&self, cx: &PlanCtx<'_>, t: Target, p: &Params, out: &mut Requirements<'_>) -> sm_scheme_api::Result<()> {
        self.0.requirements(cx, t, p, out)
    }
    fn interval_constraints(&self, cx: &IntervalCtx<'_>, t: Target, p: &Params, out: &mut IntervalSink<'_>) -> sm_scheme_api::Result<()> {
        self.0.interval_constraints(cx, t, p, out)
    }
    fn generate(&self, cx: &GenCtx<'_>, t: Target, p: &Params) -> Result<Patch, GenerateFailure> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.generate(cx, t, p)
    }
}

fn registry(calls: &Arc<AtomicUsize>) -> SchemeRegistry {
    let mut r = SchemeRegistry::new();
    r.register(Box::new(CountingEqual(Equal, calls.clone()))).expect("equal");
    r.register(Box::new(Map)).expect("map");
    r.register(Box::new(Submap)).expect("submap");
    r.register(Box::new(Pave)).expect("pave");
    r.register(Box::new(Tri)).expect("tri");
    r.register(Box::new(Sweep)).expect("sweep");
    r.register(Box::new(AlwaysFail)).expect("always_fail");
    r
}

#[test]
fn replan_reuses_unchanged_jobs_and_matches_the_planned_rejection() {
    let (topo, ids, model) = brick_setup([1.0, 1.0, 1.0]);
    let calls = Arc::new(AtomicUsize::new(0));
    let reg = registry(&calls);
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let driver = Driver::new(&reg, &solver, &picker);
    let sel = [ids.volume];
    let input = MeshInput::new(&topo, &model, &WholeFaces, &sel);
    let mut intent = MeshIntent::default();
    for e in &ids.edges {
        intent.set_intervals(*e, Firm::hard(IntervalRequest::Count(2)));
    }
    intent.set_scheme(
        ids.volume,
        SchemeChoice::with_params("sweep", serde_json::json!({ "source": [ids.faces[4]], "target": [ids.faces[5]] }), Firmness::Hard),
    );

    // The run that fails once (always_fail on the source face is tried first) and re-plans.
    let out = driver.mesh(&input, &intent, &Sequential, ReferenceBuilder::new(), &mut SerialAlloc::new()).expect("mesh");
    assert_eq!(out.plan.rejections.len(), 1, "one re-plan");
    let replanned = calls.swap(0, Ordering::SeqCst);

    // The same plan generated once from the start: the number of curve jobs.
    let plan = driver.plan_with(&input, &intent, &out.plan.rejections).expect("plan");
    let once = driver
        .mesh_from_plan(&input, &intent, plan, &Sequential, ReferenceBuilder::new(), &mut SerialAlloc::new())
        .expect("mesh_from_plan");
    let curves = calls.load(Ordering::SeqCst);
    assert!(curves > 0, "{curves}");
    assert_eq!(replanned, curves, "the curve jobs of the failed attempt are not run again");

    // Bit-identical result.
    assert_eq!(out.plan, once.plan);
    assert_eq!(topology_hash(&out.finished.mesh), topology_hash(&once.finished.mesh));
    assert_eq!(geometry_hash(&out.finished.mesh), geometry_hash(&once.finished.mesh));
}
