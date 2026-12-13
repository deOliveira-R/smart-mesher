//! W6-0b part 2 (MESHER): the conform loop keeps its re-mesh error and shows its point cap, a
//! cancelled token ends `mesh.run` as `cancelled`, and `mesh.info` volumes skip nothing active.

use crate::common;

use common::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};
use sm_mesher::MesherConfig;
use sm_op_api::{CancelToken, Control, DerivedCache, NoProgress, Session};
use sm_scheme_api::{
    Applicability, Caps, ConstantSize, FailureKind, GenCtx, GenerateFailure, IntervalCtx, IntervalSink, Params, Patch, PlanCtx,
    Requirements, Scheme, SchemeDim, SchemeError, SchemeRegistry, SizingSpec, Target, sizing::builtin_field, stubs,
};

// ------------------------------------------------------------------ conform

fn real_tet_registry() -> SchemeRegistry {
    let mut r = SchemeRegistry::new();
    sm_scheme_curve::register(&mut r).expect("curve");
    sm_scheme_tri::register(&mut r).expect("tri");
    sm_scheme_tet::register(&mut r).expect("tet");
    r
}

/// The real schemes, with the tet scheme failing from its second call on (`fail_after` calls
/// succeed): the first mesh of a run is made, every re-mesh fails.
fn failing_remesh_registry(fail_after: usize) -> SchemeRegistry {
    let mut r = SchemeRegistry::new();
    sm_scheme_curve::register(&mut r).expect("curve");
    sm_scheme_tri::register(&mut r).expect("tri");
    let calls = AtomicUsize::new(0);
    let before: Before = Box::new(move |t| {
        (calls.fetch_add(1, Ordering::SeqCst) >= fail_after)
            .then(|| GenerateFailure::new(t, "tetmesh", FailureKind::Internal, "injected tet failure"))
    });
    r.register(Box::new(Hooked { inner: sm_scheme_tet::TetVolume, before })).expect("tet");
    r
}

/// A mesher whose `point` size function is a constant `h` (the refinement field of the loop).
fn cfg(h: f64) -> MesherConfig {
    with_point(MesherConfig::new(real_tet_registry()), h)
}

fn with_point(cfg: MesherConfig, h: f64) -> MesherConfig {
    cfg.with_size_fields(Arc::new(move |spec: &SizingSpec| match spec {
        SizingSpec::Function { name, .. } if name == "point" => Ok(Some(Box::new(ConstantSize(h)) as Box<dyn sm_scheme_api::SizeField>)),
        other => Ok(builtin_field(other)),
    }))
}

fn tet_session(cfg: MesherConfig, brick: [f64; 3], size: f64) -> Session {
    let mut s = Session::new(engine_cfg(cfg, DerivedCache::default()));
    run(&mut s, &brick_op(brick)).expect("brick");
    run_json(&mut s, "mesh.size", json!({"targets": ["TopoVolume#1"], "size": size})).expect("size");
    run_json(&mut s, "mesh.scheme", json!({"targets": ["TopoVolume#1"], "scheme": "tetmesh", "params": {"delaunay": "restore"}}))
        .expect("scheme");
    s
}

/// `(report of mesh.run.conform, codes of the diagnostics)`.
fn conform(s: &mut Session) -> (Value, Vec<String>) {
    let (_, d) = run_json(s, "mesh.run", json!({"targets": ["TopoVolume#1"], "conform": {}})).expect("run");
    let rep = d.diagnostics.iter().find(|x| x.code == "mesh.run.conform").expect("conform report");
    let rep: Value = serde_json::from_str(&rep.message).expect("json report");
    (rep, d.diagnostics.iter().map(|x| x.code.clone()).collect())
}

/// The brick of the probe: two interior-node encroachers at size 0.5, then rounds that cannot
/// clear the wall ones.
fn encroached() -> Session {
    tet_session(cfg(0.25), [3.0, 1.0, 1.0], 0.5)
}

fn encroached_with(cfg: MesherConfig) -> Session {
    tet_session(cfg, [3.0, 1.0, 1.0], 0.5)
}

/// Fires: the re-mesh of round 1 fails; the report carries its code and message, a diagnostic
/// names it, and the first mesh stands. Neighbour: the same run without the failure re-meshes
/// and reports no error and no such diagnostic.
#[test]
fn a_failed_remesh_is_named_in_the_report_and_a_diagnostic() {
    let mut s = encroached_with(with_point(MesherConfig::new(failing_remesh_registry(1)), 0.25));
    let (rep, codes) = conform(&mut s);
    assert_eq!(rep["stop"], "remesh_failed", "{rep}");
    assert_eq!(rep["kept_round"], 0);
    assert_eq!(rep["rounds"].as_array().expect("rounds").len(), 1);
    // The accumulated points are those of the failed round.
    assert_eq!(rep["refinement_points"], 2);
    assert_eq!(rep["remesh_error"]["code"], "failed");
    let msg = rep["remesh_error"]["message"].as_str().expect("message");
    assert!(msg.contains("injected tet failure"), "{msg}");
    assert!(codes.contains(&"mesh.run.conform_remesh_failed".to_owned()), "{codes:?}");

    let mut ok = encroached();
    let (rep, codes) = conform(&mut ok);
    assert_ne!(rep["stop"], "remesh_failed");
    assert!(rep["remesh_error"].is_null());
    assert!(!codes.contains(&"mesh.run.conform_remesh_failed".to_owned()), "{codes:?}");
}

/// Fires: with a cap of 100 points the third round would pass it; the report says so and its
/// point total stays at the last accepted one. Neighbour: the default cap is not reached.
#[test]
fn reaching_the_refinement_point_cap_is_visible_in_the_report() {
    let mut s = encroached_with(cfg(0.25).with_max_refine_points(100));
    let (rep, _) = conform(&mut s);
    assert_eq!(rep["stop"], "refinement_point_cap", "{rep}");
    assert_eq!(rep["point_cap"], 100);
    assert_eq!(rep["point_cap_reached"], true);
    assert_eq!(rep["refinement_points"], 93);
    assert_eq!(rep["rounds"].as_array().expect("rounds").len(), 3);

    let (rep, _) = conform(&mut encroached());
    assert_eq!(rep["point_cap"], 20000);
    assert_eq!(rep["point_cap_reached"], false);
    assert_eq!(rep["stop"], "max_rounds");
}

// ------------------------------------------------------------------ cancellation

type Before = Box<dyn Fn(Target) -> Option<GenerateFailure> + Send + Sync>;

/// A scheme that runs `before` ahead of `generate` (it may cancel a token, as a request arriving
/// mid-run, or fail the call) and otherwise delegates.
struct Hooked<S: Scheme> {
    inner: S,
    before: Before,
}

impl<S: Scheme> Scheme for Hooked<S> {
    fn name(&self) -> &str {
        self.inner.name()
    }
    fn dim(&self) -> SchemeDim {
        self.inner.dim()
    }
    fn caps(&self, p: &Params) -> Caps {
        self.inner.caps(p)
    }
    fn applicability(&self, cx: &PlanCtx<'_>, t: Target, p: &Params) -> Applicability {
        self.inner.applicability(cx, t, p)
    }
    fn requirements(&self, cx: &PlanCtx<'_>, t: Target, p: &Params, out: &mut Requirements<'_>) -> Result<(), SchemeError> {
        self.inner.requirements(cx, t, p, out)
    }
    fn interval_constraints(&self, cx: &IntervalCtx<'_>, t: Target, p: &Params, out: &mut IntervalSink<'_>) -> Result<(), SchemeError> {
        self.inner.interval_constraints(cx, t, p, out)
    }
    fn generate(&self, cx: &GenCtx<'_>, t: Target, p: &Params) -> Result<Patch, GenerateFailure> {
        match (self.before)(t) {
            Some(f) => Err(f),
            None => self.inner.generate(cx, t, p),
        }
    }
}

/// The stub registry with the curve scheme replaced by one that cancels (or not) when it runs.
fn cancelling_session(token: &CancelToken, armed: bool) -> (Session, Arc<AtomicUsize>) {
    let sweeps = Arc::new(AtomicUsize::new(0));
    let mut r = SchemeRegistry::new();
    let mut add = |s: Box<dyn Scheme>| r.register(s).expect("register");
    let token = token.clone();
    let before: Before = Box::new(move |_| {
        if armed {
            token.cancel();
        }
        None
    });
    add(Box::new(Hooked { inner: stubs::Equal, before }));
    add(Box::new(stubs::Map));
    add(Box::new(stubs::Submap));
    add(Box::new(stubs::Pave));
    add(Box::new(stubs::Tri));
    let counter = sweeps.clone();
    let before: Before = Box::new(move |_| {
        counter.fetch_add(1, Ordering::SeqCst);
        None
    });
    add(Box::new(Hooked { inner: stubs::Sweep, before }));
    add(Box::new(stubs::MapVol));
    let mut s = Session::new(engine_cfg(MesherConfig::new(r), DerivedCache::default()));
    run(&mut s, &brick_op([4.0, 3.0, 2.0])).expect("brick");
    run_json(&mut s, "mesh.size", json!({"targets": ["TopoVolume#1"], "size": 1.0})).expect("size");
    run_json(
        &mut s,
        "mesh.scheme",
        json!({"targets": ["TopoVolume#1"], "scheme": "sweep", "params": {"source": ["TopoFace#5"], "target": ["TopoFace#6"]}}),
    )
    .expect("scheme");
    (s, sweeps)
}

fn run_with(s: &mut Session, token: &CancelToken) -> Result<(), sm_op_api::TimelineError> {
    run_op(s, token, "mesh.run", json!({"targets": ["TopoVolume#1"]}))
}

fn run_op(s: &mut Session, token: &CancelToken, name: &str, params: Value) -> Result<(), sm_op_api::TimelineError> {
    let rec = sm_op_api::OpRecord::new(name, 1, params).expect("record");
    let op = s.engine().registry().decode(&rec).expect("decode");
    s.apply(op.as_ref(), meta(), &Control::new(&NoProgress, token)).map(|_| ())
}

/// Fires: the token is cancelled while the scheme driver runs (the op's own checks are behind
/// it), and `mesh.run` ends as cancelled, not as a failed run. Neighbour: the same engine, token
/// never cancelled, meshes.
#[test]
fn a_cancel_during_the_scheme_driver_ends_mesh_run_as_cancelled() {
    let token = CancelToken::new();
    let (mut s, sweeps) = cancelling_session(&token, true);
    let before = s.state().hash();
    let e = run_with(&mut s, &token).expect_err("cancelled");
    assert_eq!(e.code(), "cancelled", "{e}");
    // The driver stopped at its next wave: the volume scheme never ran. (The op's own check
    // after meshing would also end the run as cancelled, but only after all the work.)
    assert_eq!(sweeps.load(Ordering::SeqCst), 0, "the driver went on after the cancel");
    assert_eq!(s.state().hash(), before, "a cancelled run leaves the state alone");

    let token = CancelToken::new();
    let (mut ok, sweeps) = cancelling_session(&token, false);
    run_with(&mut ok, &token).expect("an uncancelled run meshes");
    assert_eq!(sweeps.load(Ordering::SeqCst), 1);
}

/// A token cancelled before the run ends it as cancelled too.
#[test]
fn a_pre_cancelled_token_ends_mesh_run_as_cancelled() {
    let token = CancelToken::new();
    let (mut s, _) = cancelling_session(&token, false);
    token.cancel();
    let e = run_with(&mut s, &token).expect_err("cancelled");
    assert_eq!(e.code(), "cancelled", "{e}");
}

// ------------------------------------------------------------------ mesh.info

/// `mesh.info.volume` is the figure `mesh.volume_check` (sm-diag) reports, bit for bit, and the
/// analytic brick volume to round-off.
#[test]
fn mesh_info_volume_is_the_volume_check_figure() {
    use sm_protocol::{Endpoint, Request};
    use sm_server::{Server, standard_with};
    let mut s = Server::new(standard_with(Some("tester".into()), Some("2026-12-12T00:00:00Z".into()))).expect("server");
    let text =
        "let b = model.create_brick(x: 2.0, y: 3.0, z: 4.0)\nmesh.size(targets: all volumes, size: 0.5)\nmesh.run(targets: all volumes)\n";
    s.call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() }).expect("script");
    let q = |s: &mut Server, name: &str| {
        s.call(Request::Query { name: name.into(), input: json!({"mesh": "Mesh#1"}), at: None }).unwrap_or_else(|e| panic!("{name}: {e}"))
    };
    let info = q(&mut s, "mesh.info");
    let check = q(&mut s, "mesh.volume_check");
    let v = info["volume"].as_f64().expect("volume");
    assert_eq!(Some(v), check["total_mesh_volume"].as_f64());
    assert!((v - 24.0).abs() < 1e-12 * 24.0, "{v}");
    let by: f64 = info["volume_by_owner"].as_object().expect("owners").values().map(|x| x.as_f64().expect("f64")).sum();
    assert!((by - v).abs() < 1e-12 * v);
}

/// `mesh.auto` meshes into a scratch mesh to find fallbacks: a cancel during that run ends it as
/// cancelled too. Neighbour: never cancelled, it assigns.
#[test]
fn a_cancel_during_the_auto_scratch_mesh_ends_mesh_auto_as_cancelled() {
    let token = CancelToken::new();
    let (mut s, sweeps) = cancelling_session(&token, true);
    let e = run_op(&mut s, &token, "mesh.auto", json!({})).expect_err("cancelled");
    assert_eq!(e.code(), "cancelled", "{e}");
    assert_eq!(sweeps.load(Ordering::SeqCst), 0, "the scratch run went on after the cancel");

    let token = CancelToken::new();
    let (mut ok, _) = cancelling_session(&token, false);
    run_op(&mut ok, &token, "mesh.auto", json!({})).expect("an uncancelled mesh.auto assigns");
}

/// On a tet cylinder (sums that are not exact) the total and the per-owner figures equal
/// `mesh.volume_check`'s bit for bit.
#[test]
fn mesh_info_volumes_equal_volume_check_bitwise_on_a_tet_cylinder() {
    use sm_protocol::{Endpoint, Request};
    use sm_server::{Server, standard_with};
    let mut s = Server::new(standard_with(Some("tester".into()), Some("2026-12-12T00:00:00Z".into()))).expect("server");
    let text = "let c = model.create_cylinder(height: 2.0, radius: 1.0)\n\
                mesh.default_size(function: \"curvature\", params: {tol: 0.02, h_max: 0.6})\n\
                mesh.scheme(targets: all volumes, scheme: \"tetmesh\", params: {delaunay: \"restore\"})\n\
                mesh.run(targets: all volumes)\n";
    s.call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() }).expect("script");
    let q = |s: &mut Server, name: &str| {
        s.call(Request::Query { name: name.into(), input: json!({"mesh": "Mesh#1"}), at: None }).unwrap_or_else(|e| panic!("{name}: {e}"))
    };
    let info = q(&mut s, "mesh.info");
    let check = q(&mut s, "mesh.volume_check");
    assert_eq!(info["volume"].as_f64(), check["total_mesh_volume"].as_f64());
    let regions = check["regions"].as_array().expect("regions");
    assert!(!regions.is_empty());
    let by = info["volume_by_owner"].as_object().expect("owners");
    assert_eq!(by.len(), regions.len());
    for r in regions {
        let key = r["region"].as_str().expect("region");
        assert_eq!(by[key].as_f64(), r["mesh_volume"].as_f64(), "{key}");
    }
    // The analytic cylinder volume bounds it from above (the chord error only removes volume).
    let v = info["volume"].as_f64().expect("volume");
    let exact = std::f64::consts::PI * 2.0;
    assert!(v < exact && v > 0.9 * exact, "{v}");
}
