//! W6-11 TIDY item 5: a morphed copy may not declare a `max_shift` above the shift it measures
//! (the declaration loosens `verify_copy` along the path of the class).

use sm_core::{EntityId, Point3, Transform, Vector3};
use sm_scheme_api::geom::vertex_point;
use sm_scheme_api::stubs::{brick_setup, registry};
use sm_scheme_api::{
    Applicability, Caps, CopyConstraint, CopyFit, CopyReason, Driver, Firmness, GenCtx, GenerateFailure, MeshInput, MeshIntent, Params,
    Patch, PlanCtx, ReferenceCornerPicker, ReferenceIntervalSolver, Requirements, Scheme, SchemeChoice, SchemeDim, SchemeError, Target,
    WholeFaces,
};
use sm_topo_api::TopologyViewExt;

/// The x-parallel edge at y = 1 is declared a morphed copy of the one at y = 0, lifted by `LIFT`
/// along z (so every matched vertex moves exactly `LIFT`), declaring `params.declared`.
const LIFT: f64 = 0.01;

struct Morphing;

impl Scheme for Morphing {
    fn name(&self) -> &str {
        "morphing"
    }
    fn dim(&self) -> SchemeDim {
        SchemeDim::Surface
    }
    fn caps(&self, _p: &Params) -> Caps {
        Caps::QUAD | Caps::STRUCTURED
    }
    fn applicability(&self, _cx: &PlanCtx<'_>, _t: Target, _p: &Params) -> Applicability {
        Applicability::yes(500, "test")
    }
    fn requirements(&self, cx: &PlanCtx<'_>, target: Target, p: &Params, out: &mut Requirements<'_>) -> sm_scheme_api::Result<()> {
        let Target::Surface(f) = target else { return Ok(()) };
        let t = cx.input.topo;
        let declared: f64 = p.get("morphing", "declared")?.unwrap_or(LIFT);
        let xs: Vec<EntityId> = t
            .face_edges(f)
            .iter()
            .copied()
            .filter(|e| {
                let (a, b) = t.edge_ends(*e).expect("ends");
                (vertex_point(t, b).expect("b") - vertex_point(t, a).expect("a")).x.abs() > 0.5
            })
            .collect();
        let [e1, e2] = xs.as_slice() else { return Ok(()) };
        let ends = |e: EntityId| {
            let (a, b) = t.edge_ends(e).expect("ends");
            let (pa, pb) = (vertex_point(t, a).expect("a"), vertex_point(t, b).expect("b"));
            if pa.x < pb.x { (a, b, pa) } else { (b, a, pb) }
        };
        let ((a1, b1, p1), (a2, b2, p2)) = (ends(*e1), ends(*e2));
        let shift = (p2 - p1) + Vector3::new(0.0, 0.0, LIFT);
        out.copy(
            CopyConstraint::new(Target::Curve(*e1), Target::Curve(*e2), Transform::translation(shift), CopyReason::User)
                .with_vertex_map(vec![(a1, a2), (b1, b2)])
                .with_fit(CopyFit::morph(declared)),
        );
        out.vertex_rule(f, sm_scheme_api::VertexRule::Map);
        Ok(())
    }
    fn generate(&self, _cx: &GenCtx<'_>, t: Target, _p: &Params) -> Result<Patch, GenerateFailure> {
        Err(GenerateFailure::fatal(t, "morphing", "plan only"))
    }
}

fn plan_declaring(declared: f64) -> sm_scheme_api::Result<sm_scheme_api::Plan> {
    let (topo, ids, model) = brick_setup([1.0, 1.0, 1.0]);
    let mut reg = registry();
    reg.register(Box::new(Morphing)).expect("register");
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let driver = Driver::new(&reg, &solver, &picker);
    let sel = [ids.volume];
    let input = MeshInput::new(&topo, &model, &WholeFaces, &sel);
    let mut intent = MeshIntent::default();
    let face = ids.faces[4];
    intent.set_scheme(ids.volume, SchemeChoice::new("mapvol", Firmness::Hard));
    intent.set_scheme(face, SchemeChoice::with_params("morphing", serde_json::json!({ "declared": declared }), Firmness::Hard));
    for f in ids.faces.iter().filter(|f| **f != face) {
        intent.set_scheme(*f, SchemeChoice::new("map", Firmness::Hard));
    }
    driver.plan(&input, &intent)
}

#[test]
fn a_declaration_equal_to_the_measured_shift_passes() {
    plan_declaring(LIFT).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn a_producer_declaring_ten_times_the_real_shift_is_refused() {
    match plan_declaring(10.0 * LIFT) {
        Err(SchemeError::Correspondence { reason, .. }) => assert!(reason.contains("declares a max_shift"), "{reason}"),
        other => panic!("expected a refusal, got {:?}", other.map(|_| ())),
    }
}

#[test]
fn a_declaration_below_the_measured_shift_is_refused() {
    match plan_declaring(LIFT / 10.0) {
        Err(SchemeError::Correspondence { reason, .. }) => assert!(reason.contains("more than its max_shift"), "{reason}"),
        other => panic!("expected a refusal, got {:?}", other.map(|_| ())),
    }
}
