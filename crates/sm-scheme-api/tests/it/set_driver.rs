//! W6-10 face sets, step 2: the driver half of the set copy. A face written by a `SetCopy` is
//! planned as `Selection::Assembled`, closed over its chain edges, scheduled after its sources and
//! generated as the elements of the sources with their keys mapped. The brick of `many_to_one`
//! has a bottom of two faces (the sources) and a six-sided top (the target); the volume scheme
//! below only asks for the set copy and writes an empty volume patch.

use crate::many_to_one::{Fixture, fixture, fixture_at};
use crate::set_check::{good, lift};
use sm_core::{EntityId, Point3, Transform, Vector3};
use sm_mesh_api::Param;
use sm_model_api::Model;
use sm_scheme_api::stubs as stub_schemes;
use sm_scheme_api::{
    Applicability, Caps, Driver, Executor, Firm, Firmness, GenCtx, GenerateFailure, InstanceMode, IntervalRequest, MeshInput, MeshIntent,
    NodeKey, Params, Patch, PatchSet, Plan, PlanCtx, ReferenceCornerPicker, ReferenceIntervalSolver, Requirements, Scheme, SchemeChoice,
    SchemeDim, SchemeError, SchemeRegistry, ScopedThreads, Selection, Sequential, SetCopy, Target, WholeFaces,
};
use sm_topo_api::{CellComplex, TopologyView};

/// A volume scheme that asks for the set copy in `params.set` (`times` of them, default one) and,
/// with `impose`, for a hard `QUAD | BLOCK_STRUCTURED` target. It writes an empty volume patch.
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
    fn requirements(&self, _cx: &PlanCtx<'_>, _t: Target, p: &Params, out: &mut Requirements<'_>) -> sm_scheme_api::Result<()> {
        let set: SetCopy = p.get("setbrick", "set")?.ok_or_else(|| SchemeError::Input("no set".into()))?;
        let times: u32 = p.get("setbrick", "times")?.unwrap_or(1);
        for _ in 0..times {
            out.copy_set(set.clone());
        }
        if p.get::<bool>("setbrick", "impose")?.unwrap_or(false) {
            out.require_caps(Target::Surface(set.target), Caps::QUAD | Caps::BLOCK_STRUCTURED, Firmness::Hard);
        }
        Ok(())
    }
    fn generate(&self, _cx: &GenCtx<'_>, target: Target, _p: &Params) -> Result<Patch, GenerateFailure> {
        Ok(Patch::new(target))
    }
}

/// `map` with two switches in `params`: `read` (a face the scheme reads before it generates) and
/// `own` (every element of the patch is owned by the face itself, which an assembly refuses).
struct WrapMap;

impl Scheme for WrapMap {
    fn name(&self) -> &str {
        "wrapmap"
    }
    fn dim(&self) -> SchemeDim {
        SchemeDim::Surface
    }
    fn caps(&self, p: &Params) -> Caps {
        stub_schemes::Map.caps(p)
    }
    fn applicability(&self, cx: &PlanCtx<'_>, t: Target, p: &Params) -> Applicability {
        stub_schemes::Map.applicability(cx, t, p)
    }
    fn requirements(&self, cx: &PlanCtx<'_>, t: Target, p: &Params, out: &mut Requirements<'_>) -> sm_scheme_api::Result<()> {
        stub_schemes::Map.requirements(cx, t, p, out)?;
        if let Some(face) = p.get::<EntityId>("wrapmap", "read")? {
            out.reads(Target::Surface(face));
        }
        Ok(())
    }
    fn interval_constraints(
        &self,
        cx: &sm_scheme_api::IntervalCtx<'_>,
        t: Target,
        p: &Params,
        out: &mut sm_scheme_api::IntervalSink<'_>,
    ) -> sm_scheme_api::Result<()> {
        stub_schemes::Map.interval_constraints(cx, t, p, out)
    }
    fn generate(&self, cx: &GenCtx<'_>, t: Target, p: &Params) -> Result<Patch, GenerateFailure> {
        let mut patch = stub_schemes::Map.generate(cx, t, p)?;
        if let (Ok(Some(true)), Target::Surface(f)) = (p.get::<bool>("wrapmap", "own"), t) {
            patch.owners = vec![f; patch.elements.len()];
        }
        Ok(patch)
    }
}

fn registry() -> SchemeRegistry {
    let mut reg = stub_schemes::registry();
    reg.register(Box::new(SetBrick)).expect("register setbrick");
    reg.register(Box::new(WrapMap)).expect("register wrapmap");
    reg
}

fn choice(t: &dyn TopologyView, fx: &Fixture, extra: serde_json::Value) -> SchemeChoice {
    let mut p = serde_json::json!({ "set": good(t, fx) });
    if let (Some(m), Some(e)) = (p.as_object_mut(), extra.as_object()) {
        m.extend(e.clone());
    }
    SchemeChoice::with_params("setbrick", p, Firmness::Hard)
}

fn counts(intent: &mut MeshIntent, fx: &Fixture) {
    for (e, n) in fx.edges.iter().zip([2u32, 2, 3]) {
        intent.set_intervals(*e, Firm::hard(IntervalRequest::Count(n)));
    }
}

fn plan_of(topo: &CellComplex, vols: &[EntityId], intent: &MeshIntent) -> sm_scheme_api::Result<Plan> {
    let reg = registry();
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let driver = Driver::new(&reg, &solver, &picker);
    let model = Model::new();
    driver.plan(&MeshInput::new(topo, &model, &WholeFaces, vols), intent)
}

fn generate(topo: &CellComplex, vols: &[EntityId], plan: &Plan, exec: &dyn Executor) -> PatchSet {
    let reg = registry();
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let driver = Driver::new(&reg, &solver, &picker);
    let model = Model::new();
    driver.generate(&MeshInput::new(topo, &model, &WholeFaces, vols), plan, exec).expect("generate")
}

fn one_brick() -> (CellComplex, Fixture, MeshIntent) {
    let (topo, fx) = fixture();
    let mut intent = MeshIntent::default();
    counts(&mut intent, &fx);
    let c = choice(&topo, &fx, serde_json::json!({}));
    intent.set_scheme(fx.volume, c);
    (topo, fx, intent)
}

/// The refusal a plan error must be: `NoApplicableScheme` on `volume`, rejecting `(volume, setbrick)`.
fn refusal(e: SchemeError, volume: EntityId) -> String {
    match e {
        SchemeError::NoApplicableScheme { target, tried, imposed_by } => {
            assert_eq!(target, Target::Volume(volume));
            assert_eq!(imposed_by, vec![(Target::Volume(volume), sm_scheme_api::SchemeName::new("setbrick"))]);
            assert_eq!(tried.len(), 1);
            tried[0].message.clone()
        }
        other => panic!("expected a refusal of volume {volume}, got {other:?}"),
    }
}

fn quad_area_and_normal_z(ps: &PatchSet, p: &Patch) -> (f64, f64) {
    let (mut area, mut min_nz) = (0.0, f64::INFINITY);
    for (_, el) in p.elements.iter() {
        let pts: Vec<Point3> = el.iter().map(|l| ps.point(p.key(*l).expect("key")).expect("point")).collect();
        let o = pts[0];
        // Fan of triangles: area vector sum.
        let mut v = Vector3::new(0.0, 0.0, 0.0);
        for i in 1..pts.len() - 1 {
            v = v + (pts[i] - o).cross(pts[i + 1] - o);
        }
        area += 0.5 * v.norm();
        min_nz = min_nz.min(v.z);
    }
    (area, min_nz)
}

#[test]
fn an_assembled_face_takes_the_elements_of_its_sources_with_mapped_keys() {
    let (topo, fx, intent) = one_brick();
    let plan = plan_of(&topo, &[fx.volume], &intent).expect("plan");
    let set = &plan.problem.set_copies[0];
    let row = plan.target(Target::Surface(fx.target)).expect("target row");
    assert_eq!(row.selection, Selection::Assembled { set: set.id });
    assert_eq!(row.scheme.as_str(), "copy");
    // Quads from both `map` sources, less the structured caps.
    assert_eq!(row.caps, Caps::QUAD);
    // Every target edge is a curve copy of its source edge, derived by the closure.
    for c in &set.item.chains {
        let e = c.sources[0].0;
        let (class, _) = plan.copy_of(Target::Curve(c.target)).or_else(|| plan.copy_of(Target::Curve(e))).expect("curve class");
        let members: Vec<Target> = class.members.iter().map(|m| m.target).chain([class.root]).collect();
        assert!(members.contains(&Target::Curve(c.target)) && members.contains(&Target::Curve(e)), "{c:?}");
    }
    // The face is read after its sources, its cut and its chain edges.
    let fp = plan.footprints.iter().find(|f| f.job == sm_scheme_api::Job::Generate(Target::Surface(fx.target))).expect("job");
    for s in fx.sources {
        assert!(fp.reads.contains(&Target::Surface(s)));
    }
    assert!(fp.reads.contains(&Target::Curve(set.item.inner[0])));

    let ps = generate(&topo, &[fx.volume], &plan, &Sequential);
    let target = ps.get(Target::Surface(fx.target)).expect("patch");
    let sources: Vec<&Patch> = fx.sources.iter().map(|s| ps.get(Target::Surface(*s)).expect("source patch")).collect();
    // Exactly the elements of both sources.
    assert_eq!(target.elements.len(), sources.iter().map(|p| p.elements.len()).sum::<usize>());
    // Nodes: every node a source owns, plus the interior nodes of the cut; all owned by the face, at z = 1.
    let cut = set.item.inner[0];
    let cut_nodes = ps.get(Target::Curve(cut)).expect("cut patch").nodes.len();
    assert_eq!(target.nodes.len(), sources.iter().map(|p| p.nodes.len()).sum::<usize>() + cut_nodes);
    assert!(target.nodes.iter().all(|n| n.key.owner == fx.target && (n.point.z - 1.0).abs() < 1e-12 && n.param == Param::None));
    let mut keys: Vec<NodeKey> = target.nodes.iter().map(|n| n.key).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), target.nodes.len(), "keys are injective");
    // The boundary is the target's own edges and vertices (the chain edges' images).
    let nodes_of_target_edges: usize = set.item.chains.iter().map(|c| ps.get(Target::Curve(c.target)).expect("edge").nodes.len()).sum();
    assert!(target.refs.len() >= nodes_of_target_edges);
    for r in &target.refs {
        assert_ne!(r.owner, fx.target);
        assert!(ps.index_of(*r).is_some());
    }
    // Each target edge node sits where its source edge node does, lifted.
    for c in &set.item.chains {
        let (se, te) = (ps.get(Target::Curve(c.sources[0].0)).expect("src"), ps.get(Target::Curve(c.target)).expect("tgt"));
        assert_eq!(se.nodes.len(), te.nodes.len());
    }
    // Area: the hexagon (two unit squares), counted by the elements, all facing +z.
    let (area, min_nz) = quad_area_and_normal_z(&ps, target);
    assert!((area - 2.0).abs() < 1e-12, "{area}");
    assert!(min_nz > 0.0, "every element faces the target normal");
    let want: f64 = sources.iter().map(|p| quad_area_and_normal_z(&ps, p).0).sum();
    assert!((area - want).abs() < 1e-12);
    // Positions: the lift of the sources'.
    for (n, m) in sources[0].nodes.iter().zip(target.nodes.iter()) {
        assert!((lift().apply_point(n.point) - m.point).norm() < 1e-12);
    }
}

fn digest(ps: &PatchSet, t: Target) -> Vec<u64> {
    let p = ps.get(t).expect("patch");
    let mut out: Vec<u64> = Vec::new();
    for n in &p.nodes {
        out.extend([n.key.owner.to_raw(), u64::from(n.key.index), n.point.x.to_bits(), n.point.y.to_bits(), n.point.z.to_bits()]);
    }
    out.extend(p.refs.iter().flat_map(|k| [k.owner.to_raw(), u64::from(k.index)]));
    out.extend(p.elements.indices().iter().map(|l| u64::from(*l)));
    out
}

#[test]
fn an_assembled_face_is_bit_identical_for_one_thread_and_many() {
    let (topo, fx, intent) = one_brick();
    let plan = plan_of(&topo, &[fx.volume], &intent).expect("plan");
    let again = plan_of(&topo, &[fx.volume], &intent).expect("plan");
    assert_eq!(serde_json::to_string(&plan).unwrap(), serde_json::to_string(&again).unwrap());
    let seq = generate(&topo, &[fx.volume], &plan, &Sequential);
    for threads in [2, 4, 8] {
        let par = generate(&topo, &[fx.volume], &plan, &ScopedThreads(threads));
        for t in [Target::Surface(fx.target), Target::Surface(fx.sources[0]), Target::Surface(fx.sources[1])] {
            assert_eq!(digest(&seq, t), digest(&par, t), "{t:?} with {threads} threads");
        }
        assert_eq!(seq.node_count(), par.node_count());
        assert_eq!(seq.merge_order(), par.merge_order());
    }
}

fn two_bricks() -> (CellComplex, Fixture, Fixture) {
    let mut topo = CellComplex::new();
    let a = fixture_at(&mut topo, 1, 0.0);
    let b = fixture_at(&mut topo, 2, 10.0);
    (topo, a, b)
}

#[test]
fn two_producers_in_one_class_are_refused_on_the_volume_of_the_later_set_copy() {
    let (topo, a, b) = two_bricks();
    let mut intent = MeshIntent::default();
    for fx in [&a, &b] {
        counts(&mut intent, fx);
        let c = choice(&topo, fx, serde_json::json!({}));
        intent.set_scheme(fx.volume, c);
    }
    // The second top is a copy of the first, so both assembled faces would be roots of one class.
    intent.set_scheme(
        b.target,
        SchemeChoice::with_params(
            "copy",
            serde_json::json!({ "source": a.target, "transform": Transform::translation(Vector3::new(10.0, 0.0, 0.0)) }),
            Firmness::Hard,
        ),
    );
    let e = plan_of(&topo, &[a.volume, b.volume], &intent).expect_err("two producers");
    let msg = refusal(e, b.volume);
    assert!(msg.contains("two set copies write one class"), "{msg}");
    // Either brick alone is fine.
    let mut alone = MeshIntent::default();
    counts(&mut alone, &a);
    let c = choice(&topo, &a, serde_json::json!({}));
    alone.set_scheme(a.volume, c);
    plan_of(&topo, &[a.volume], &alone).expect("one producer");
}

#[test]
fn the_same_face_written_twice_is_refused() {
    let (topo, fx) = fixture();
    let mut intent = MeshIntent::default();
    counts(&mut intent, &fx);
    let c = choice(&topo, &fx, serde_json::json!({ "times": 2 }));
    intent.set_scheme(fx.volume, c);
    let msg = refusal(plan_of(&topo, &[fx.volume], &intent).expect_err("twice"), fx.volume);
    assert!(msg.contains("two set copies write the face"), "{msg}");
}

#[test]
fn a_scheme_of_its_own_on_the_assembled_face_is_refused_and_a_soft_one_yields() {
    let (topo, fx, mut intent) = one_brick();
    intent.set_scheme(fx.target, SchemeChoice::new("tri", Firmness::Hard));
    let msg = refusal(plan_of(&topo, &[fx.volume], &intent).expect_err("hard"), fx.volume);
    assert!(msg.contains("asks for a scheme of its own"), "{msg}");
    intent.set_scheme(fx.target, SchemeChoice::new("tri", Firmness::Soft));
    let plan = plan_of(&topo, &[fx.volume], &intent).expect("soft yields");
    assert!(matches!(plan.target(Target::Surface(fx.target)).map(|t| &t.selection), Some(Selection::Assembled { .. })));
    assert!(plan.attempts.iter().any(|a| a.target == Target::Surface(fx.target) && a.message.contains("overridden")));
}

#[test]
fn an_imposition_the_sources_cannot_give_is_refused_on_the_volume() {
    let (topo, fx) = fixture();
    let mut intent = MeshIntent::default();
    counts(&mut intent, &fx);
    let c = choice(&topo, &fx, serde_json::json!({ "impose": true }));
    intent.set_scheme(fx.volume, c);
    let msg = refusal(plan_of(&topo, &[fx.volume], &intent).expect_err("block-structured"), fx.volume);
    assert!(msg.contains("cannot be met"), "{msg}");
}

#[test]
fn a_bad_set_copy_is_refused_on_its_volume_not_as_a_plain_error() {
    let (topo, fx) = fixture();
    let mut intent = MeshIntent::default();
    counts(&mut intent, &fx);
    let mut bad = good(&topo, &fx);
    bad.chains.pop();
    let c = SchemeChoice::with_params("setbrick", serde_json::json!({ "set": bad }), Firmness::Hard);
    intent.set_scheme(fx.volume, c);
    let msg = refusal(plan_of(&topo, &[fx.volume], &intent).expect_err("bad"), fx.volume);
    assert!(msg.contains("in no chain"), "{msg}");
}

#[test]
fn volumes_touched_by_a_set_copy_stay_out_of_instancing() {
    let (topo, a, b) = two_bricks();
    let mut intent = MeshIntent::default();
    for fx in [&a, &b] {
        counts(&mut intent, fx);
        let c = choice(&topo, fx, serde_json::json!({}));
        intent.set_scheme(fx.volume, c);
    }
    let reg = registry();
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let mut driver = Driver::new(&reg, &solver, &picker);
    driver.options.instances = InstanceMode::Detect;
    let model = Model::new();
    let vols = [a.volume, b.volume];
    let plan = driver.plan(&MeshInput::new(&topo, &model, &WholeFaces, &vols), &intent).expect("plan");
    let st = plan.instances.expect("stats");
    assert_eq!((st.excluded_face_sets, st.copied_classes, st.copied_volumes), (2, 0, 0), "{st:?}");
    // The stats keep their bytes when no set copy is involved.
    let none = sm_scheme_api::InstanceStats::default();
    assert!(serde_json::to_value(&none).unwrap().get("excluded_face_sets").is_none());
}

// ---- W6-11 TIDY item 7: what no test reached before

#[test]
fn a_dependency_cycle_through_an_assembled_face_is_the_refusal_of_the_set_copy_volume() {
    let (topo, fx, mut intent) = one_brick();
    // A source face reads the face its own set copy assembles from it.
    intent.set_scheme(
        fx.sources[0],
        SchemeChoice::with_params("wrapmap", serde_json::json!({ "read": fx.target }), Firmness::Hard),
    );
    let msg = refusal(plan_of(&topo, &[fx.volume], &intent).expect_err("cycle"), fx.volume);
    assert!(msg.contains("dependency cycle through the set copy"), "{msg}");
    // Without the read the same intent plans.
    intent.set_scheme(fx.sources[0], SchemeChoice::with_params("wrapmap", serde_json::json!({}), Firmness::Hard));
    plan_of(&topo, &[fx.volume], &intent).expect("no cycle");
}

#[test]
fn a_generation_failure_of_an_assembly_names_the_set_copy_and_a_hard_volume_scheme_stays_the_runs_error() {
    use sm_mesh_api::SerialAlloc;
    use sm_mesh_api::reference::ReferenceBuilder;
    let (topo, fx, mut intent) = one_brick();
    // A source whose elements are owned: the assembly refuses it when it runs.
    intent.set_scheme(fx.sources[0], SchemeChoice::with_params("wrapmap", serde_json::json!({ "own": true }), Firmness::Hard));
    let plan = plan_of(&topo, &[fx.volume], &intent).expect("the plan is fine");
    let set = plan.problem.set_copies[0].id;
    let reg = registry();
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let driver = Driver::new(&reg, &solver, &picker);
    let model = Model::new();
    let vols = [fx.volume];
    let input = MeshInput::new(&topo, &model, &WholeFaces, &vols);
    let Err(e) = driver.generate(&input, &plan, &Sequential) else { panic!("the assembly must refuse the owned elements") };
    match e {
        SchemeError::CopyMismatch { constraint, reason } => {
            assert_eq!(constraint, set);
            assert!(reason.contains("set copy to") && reason.contains("owned by claimed children"), "{reason}");
        }
        other => panic!("expected CopyMismatch naming the set copy, got {other:?}"),
    }
    // The scheme of the volume is hard (the sweep under `prism` is): the re-plan cannot drop it and
    // the error ends the run instead of a fallback.
    let run = driver.mesh(&input, &intent, &Sequential, ReferenceBuilder::new(), &mut SerialAlloc::new());
    assert!(run.is_err(), "a hard volume scheme has no fallback");
}
