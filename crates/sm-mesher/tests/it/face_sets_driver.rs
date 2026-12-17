//! W6-10 SET-DRIVER, the end test of step 2 of `docs/design/w6/face-sets.md` (section 7): a unit
//! disc split into a disc and a ring, meshed by `trimesh`, is assembled onto the whole disc one
//! unit above. The face takes exactly the elements of both, with mapped keys, covers the area of
//! its boundary polygon (pi within the polygon deficit), passes `check_patch` (the driver runs it
//! on every patch) and is bit-identical for one thread and many. The set copy comes from a test
//! volume scheme: nothing in the sweep emits one yet (step 3).

use core::f64::consts::TAU;
use sm_core::{EntityId, Point3, Transform, Vector3};
use sm_geom_api::{Circle, CurveDef, Cylinder, Frame, Interval, Line, Line2, PCurve, Plane, SurfaceDef, Uv};
use sm_model_api::Model;
use sm_scheme_api::{
    Applicability, Caps, CopyReason, Driver, EdgeChain, Executor, Firmness, GenCtx, GenerateFailure, MeshInput, MeshIntent, Params, Patch,
    PatchSet, Plan, PlanCtx, ReferenceCornerPicker, ReferenceIntervalSolver, Requirements, Scheme, SchemeChoice, SchemeDim, SchemeError,
    SchemeRegistry, ScopedThreads, Selection, Sequential, SetCopy, SizingSpec, Target, WholeFaces,
};
use sm_topo_api::fixtures::with_op;
use sm_topo_api::{
    CellComplex, CoedgeKey, CoedgeSpec, CurveCarrier, FaceUseSpec, OpId, Sense, ShellKind, ShellSpec, Side, SurfaceCarrier, TopologyEdit,
};

struct Disc {
    volume: EntityId,
    /// Bottom: the inner disc and the ring (the sources), top: the whole disc (the target).
    inner: EntityId,
    ring: EntityId,
    whole: EntityId,
    e_inner: EntityId,
    e_outer_bottom: EntityId,
    e_outer_top: EntityId,
    v_inner: EntityId,
    v_bottom: EntityId,
    v_top: EntityId,
}

/// A cylinder of radius 1 and height 1 whose bottom is a disc of radius 0.5 and a ring out to 1
/// (they share the circle of radius 0.5) and whose top is one disc.
fn disc_and_ring() -> (CellComplex, Disc) {
    let mut t = CellComplex::new();
    let d = with_op(&mut t, OpId(1), |t| {
        let x = Vector3::new(1.0, 0.0, 0.0);
        let z = Vector3::new(0.0, 0.0, 1.0);
        let v_bottom = t.make_vertex(Point3::new(1.0, 0.0, 0.0))?;
        let v_top = t.make_vertex(Point3::new(1.0, 0.0, 1.0))?;
        let v_inner = t.make_vertex(Point3::new(0.5, 0.0, 0.0))?;
        let (f0, f1) = (Frame::from_zx(Point3::new(0.0, 0.0, 0.0), z, x)?, Frame::from_zx(Point3::new(0.0, 0.0, 1.0), z, x)?);
        let mut curve = |def: CurveDef| Ok::<_, sm_topo_api::fixtures::FixtureError>(t.shapes_mut()?.add_curve(def)?);
        let (c_o0, c_o1) = (curve(CurveDef::Circle(Circle::new(f0, 1.0)?))?, curve(CurveDef::Circle(Circle::new(f1, 1.0)?))?);
        let c_i = curve(CurveDef::Circle(Circle::new(f0, 0.5)?))?;
        let c_s = curve(CurveDef::Line(Line::new(Point3::new(1.0, 0.0, 0.0), z)?))?;
        let full = Interval::new(0.0, TAU);
        let carrier = |curve, range| Some(CurveCarrier { curve, range, sense: Sense::Forward });
        let e_outer_bottom = t.make_edge(v_bottom, v_bottom, carrier(c_o0, full))?;
        let e_outer_top = t.make_edge(v_top, v_top, carrier(c_o1, full))?;
        let e_inner = t.make_edge(v_inner, v_inner, carrier(c_i, full))?;
        let e_seam = t.make_edge(v_bottom, v_top, carrier(c_s, Interval::new(0.0, 1.0)))?;
        let down = Frame::from_zx(Point3::new(0.0, 0.0, 0.0), Vector3::new(0.0, 0.0, -1.0), x)?;
        let mut surface = |def: SurfaceDef| Ok::<_, sm_topo_api::fixtures::FixtureError>(t.shapes_mut()?.add_surface(def)?);
        let s_down = surface(SurfaceDef::Plane(Plane { frame: down }))?;
        let s_up = surface(SurfaceDef::Plane(Plane { frame: f1 }))?;
        let s_lat = surface(SurfaceDef::Cylinder(Cylinder::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), 1.0)?))?;
        let sc = |surface| Some(SurfaceCarrier { surface, sense: Sense::Forward });
        let cs = |edge, sense| CoedgeSpec { edge, sense };
        let inner = t.make_face(&[&[cs(e_inner, Sense::Reversed)]], sc(s_down))?;
        let ring = t.make_face(&[&[cs(e_outer_bottom, Sense::Reversed)], &[cs(e_inner, Sense::Forward)]], sc(s_down))?;
        let whole = t.make_face(&[&[cs(e_outer_top, Sense::Forward)]], sc(s_up))?;
        let lateral = [
            cs(e_outer_bottom, Sense::Forward),
            cs(e_seam, Sense::Forward),
            cs(e_outer_top, Sense::Reversed),
            cs(e_seam, Sense::Reversed),
        ];
        let lat = t.make_face(&[&lateral], sc(s_lat))?;
        let line2 = |origin: (f64, f64), dir: (f64, f64), range: Interval| {
            PCurve::Line2(Line2 { origin: Uv::new(origin.0, origin.1), dir: Uv::new(dir.0, dir.1), range })
        };
        let key = |edge, side| CoedgeKey { face: lat, edge, side };
        t.set_pcurve(key(e_outer_bottom, Side::Left), Some(line2((0.0, 0.0), (1.0, 0.0), full)))?;
        t.set_pcurve(key(e_seam, Side::Left), Some(line2((TAU, 0.0), (0.0, 1.0), Interval::new(0.0, 1.0))))?;
        t.set_pcurve(key(e_outer_top, Side::Right), Some(line2((0.0, 1.0), (1.0, 0.0), full)))?;
        t.set_pcurve(key(e_seam, Side::Right), Some(line2((0.0, 0.0), (0.0, 1.0), Interval::new(0.0, 1.0))))?;
        let uses = [inner, ring, whole, lat].map(|face| FaceUseSpec { face, side: Side::Left });
        let volume = t.make_volume(&[ShellSpec { kind: ShellKind::Outer, uses: &uses }])?;
        t.make_body(&[volume])?;
        Ok(Disc { volume, inner, ring, whole, e_inner, e_outer_bottom, e_outer_top, v_inner, v_bottom, v_top })
    })
    .expect("disc and ring");
    (t, d)
}

fn set_copy(d: &Disc) -> SetCopy {
    SetCopy::new(vec![d.inner, d.ring], d.whole, Transform::translation(Vector3::new(0.0, 0.0, 1.0)), CopyReason::User)
        .with_vertex_map(vec![(d.v_bottom, d.v_top)])
        .with_chains(vec![EdgeChain::new(d.e_outer_top, vec![(d.e_outer_bottom, true)])])
        .with_inner(vec![d.e_inner, d.v_inner])
}

/// A volume scheme that asks for the set copy in `params.set` and writes an empty volume patch.
struct SetDisc;

impl Scheme for SetDisc {
    fn name(&self) -> &str {
        "setdisc"
    }
    fn dim(&self) -> SchemeDim {
        SchemeDim::Volume
    }
    fn caps(&self, _p: &Params) -> Caps {
        Caps::WEDGE
    }
    fn applicability(&self, _cx: &PlanCtx<'_>, _t: Target, _p: &Params) -> Applicability {
        Applicability::yes(70, "test")
    }
    fn requirements(&self, _cx: &PlanCtx<'_>, _t: Target, p: &Params, out: &mut Requirements<'_>) -> sm_scheme_api::Result<()> {
        let set: SetCopy = p.get("setdisc", "set")?.ok_or_else(|| SchemeError::Input("no set".into()))?;
        out.copy_set(set);
        Ok(())
    }
    fn generate(&self, _cx: &GenCtx<'_>, target: Target, _p: &Params) -> Result<Patch, GenerateFailure> {
        Ok(Patch::new(target))
    }
}

fn registry() -> SchemeRegistry {
    let mut r = SchemeRegistry::new();
    sm_scheme_curve::register(&mut r).expect("curve");
    sm_scheme_tri::register(&mut r).expect("tri");
    r.register(Box::new(SetDisc)).expect("setdisc");
    r
}

fn intent(d: &Disc, set: &SetCopy) -> MeshIntent {
    let mut i = MeshIntent::default();
    i.defaults.sizing = Some(SizingSpec::Constant { size: 0.2 });
    i.set_scheme(d.volume, SchemeChoice::with_params("setdisc", serde_json::json!({ "set": set }), Firmness::Hard));
    for f in [d.inner, d.ring] {
        i.set_scheme(f, SchemeChoice::new("trimesh", Firmness::Hard));
    }
    i
}

fn run(t: &CellComplex, d: &Disc, set: &SetCopy, exec: &dyn Executor) -> sm_scheme_api::Result<(Plan, PatchSet)> {
    let reg = registry();
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let driver = Driver::new(&reg, &solver, &picker);
    let model = Model::new();
    let vols = [d.volume];
    let input = MeshInput::new(t, &model, &WholeFaces, &vols);
    let plan = driver.plan(&input, &intent(d, set))?;
    let ps = driver.generate(&input, &plan, exec)?;
    Ok((plan, ps))
}

/// Area and the least normal z of the triangles of `p`.
fn area_and_min_nz(ps: &PatchSet, p: &Patch) -> (f64, f64) {
    let (mut area, mut nz) = (0.0, f64::INFINITY);
    for (_, el) in p.elements.iter() {
        assert_eq!(el.len(), 3, "trimesh gives triangles");
        let q: Vec<Point3> = el.iter().map(|l| ps.point(p.key(*l).expect("key")).expect("point")).collect();
        let v = (q[1] - q[0]).cross(q[2] - q[0]);
        area += 0.5 * v.norm();
        nz = nz.min(v.z);
    }
    (area, nz)
}

fn digest(ps: &PatchSet) -> Vec<u64> {
    let mut out = Vec::new();
    for p in ps.patches() {
        out.push(p.nodes.len() as u64);
        for n in &p.nodes {
            out.extend([n.key.owner.to_raw(), u64::from(n.key.index), n.point.x.to_bits(), n.point.y.to_bits(), n.point.z.to_bits()]);
        }
        out.extend(p.refs.iter().flat_map(|k| [k.owner.to_raw(), u64::from(k.index)]));
        out.extend(p.elements.indices().iter().map(|l| u64::from(*l)));
    }
    out
}

#[test]
fn a_disc_split_into_disc_and_ring_is_assembled_onto_the_whole_disc() {
    let (t, d) = disc_and_ring();
    let set = set_copy(&d);
    let (plan, ps) = run(&t, &d, &set, &Sequential).expect("plan and generate (check_patch runs on every patch)");

    // Planned as assembled; the outer circle on top is a curve copy of the one below.
    let row = plan.target(Target::Surface(d.whole)).expect("row");
    assert!(matches!(row.selection, Selection::Assembled { .. }));
    assert_eq!(row.caps, Caps::TRI);
    assert_eq!(plan.intervals(d.e_outer_top), plan.intervals(d.e_outer_bottom));

    let (a, b, f) = (
        ps.get(Target::Surface(d.inner)).expect("disc"),
        ps.get(Target::Surface(d.ring)).expect("ring"),
        ps.get(Target::Surface(d.whole)).expect("whole"),
    );
    // Exactly the elements of both.
    assert_eq!(f.elements.len(), a.elements.len() + b.elements.len());
    // Mapped keys: the face owns every node the sources own, the nodes of the inner circle and its seam vertex.
    let n_in = plan.intervals(d.e_inner).expect("count");
    assert_eq!(f.nodes.len(), a.nodes.len() + b.nodes.len() + (n_in as usize - 1) + 1);
    assert!(f.nodes.iter().all(|n| n.key.owner == d.whole && (n.point.z - 1.0).abs() < 1e-12));
    let mut keys: Vec<_> = f.nodes.iter().map(|n| n.key).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), f.nodes.len());
    // The boundary is the top circle: its nodes and the top seam vertex, nothing of the inner circle or the bottom.
    let n_out = plan.intervals(d.e_outer_top).expect("count");
    assert_eq!(f.refs.len(), n_out as usize);
    assert!(f.refs.iter().all(|r| r.owner == d.e_outer_top || r.owner == d.v_top));
    assert!(f.refs.iter().any(|r| r.owner == d.v_top));
    // Area: the polygon of the top circle's nodes, pi less the deficit of the inscribed polygon.
    let (area, nz) = area_and_min_nz(&ps, f);
    let n = f64::from(n_out);
    let polygon = 0.5 * n * (TAU / n).sin();
    assert!((area - polygon).abs() < 1e-12, "{area} against {polygon}");
    let deficit = core::f64::consts::PI - area;
    assert!(deficit > 0.0 && deficit < 1.01 * core::f64::consts::PI * (TAU / n).powi(2) / 6.0, "deficit {deficit} with {n} nodes");
    assert!(nz > 0.0, "every triangle faces the target normal, +z");
    let (sa, sb) = (area_and_min_nz(&ps, a).0, area_and_min_nz(&ps, b).0);
    assert!((area - (sa + sb)).abs() < 1e-12, "the sources have the same area");
    // The images of the source nodes sit one unit up.
    for (s, m) in a.nodes.iter().zip(f.nodes.iter()) {
        assert!((Transform::translation(Vector3::new(0.0, 0.0, 1.0)).apply_point(s.point) - m.point).norm() < 1e-12);
    }
}

#[test]
fn the_assembled_disc_is_bit_identical_for_one_thread_and_many() {
    let (t, d) = disc_and_ring();
    let set = set_copy(&d);
    let (p1, s1) = run(&t, &d, &set, &Sequential).expect("one thread");
    let base = digest(&s1);
    let plan_json = serde_json::to_string(&p1).expect("json");
    for threads in [2, 4, 8] {
        let (p, s) = run(&t, &d, &set, &ScopedThreads(threads)).expect("threads");
        assert_eq!(digest(&s), base, "{threads} threads");
        assert_eq!(serde_json::to_string(&p).expect("json"), plan_json);
    }
    let (_, again) = run(&t, &d, &set, &Sequential).expect("again");
    assert_eq!(digest(&again), base);
}

#[test]
fn a_closed_chain_edge_that_runs_against_its_flag_is_refused() {
    let (t, d) = disc_and_ring();
    let mut set = set_copy(&d);
    set.chains[0].sources[0].1 = false;
    match run(&t, &d, &set, &Sequential) {
        Err(SchemeError::NoApplicableScheme { target, tried, .. }) => {
            assert_eq!(target, Target::Volume(d.volume));
            assert!(tried[0].message.contains("runs along the target edge"), "{}", tried[0].message);
        }
        other => panic!("expected the refusal of the volume, got {:?}", other.map(|_| ())),
    }
}
