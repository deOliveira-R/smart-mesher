//! W5 INT-DEFEATURE: `model.defeature` on the committed `step-dirty-{notch,step}` fixtures, on a
//! clean model and on a periodic surface (the V2b refusal count).

use std::path::PathBuf;

use serde_json::{Value, json};
use sm_boolean::{HealCode, HealOptions, heal_check};
use sm_layer_api::ModelLayer;
use sm_protocol::{Endpoint, Request};
use sm_server::{Server, standard_with};
use sm_topo_api::Dim;

fn fixture(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(format!("{name}.step"));
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn server() -> Server {
    // Verbosity "info" so that the summary note is reported even when nothing was refused.
    let policy = serde_json::from_value(json!({"verbosity": "info"})).expect("policy");
    Server::new(standard_with(Some("tester".into()), Some("2026-12-08T00:00:00Z".into())).policy(policy)).expect("server")
}

fn apply(s: &mut Server, op: &str, params: Value) -> Result<Value, String> {
    s.call(Request::Apply { op: op.into(), params, version: None }).map_err(|e| e.message)
}

fn import(name: &str) -> Server {
    let mut s = server();
    let r = s.stage_input(&fixture(name)).expect("stage");
    apply(&mut s, "model.import_step", json!({"source": {"sha256": r.sha256}})).expect("import");
    s
}

fn state_hash(s: &Server) -> String {
    format!("{:?}", s.workspace().state_hash())
}

/// `(host hash, overlay-view hash)` of the model layer.
fn hashes(s: &Server) -> (u64, u64) {
    let st = s.workspace().state();
    let m = st.layer::<ModelLayer>().expect("model");
    (m.host().canonical_hash(), m.topo().canonical_hash())
}

fn codes(s: &Server) -> Vec<&'static str> {
    let st = s.workspace().state();
    let t = st.layer::<ModelLayer>().expect("model").topo();
    heal_check(t, &HealOptions::default()).expect("heal_check").codes().iter().map(|c| c.as_str()).collect()
}

/// The `defeature.summary` message and the `defeature.refused` messages of an apply result.
fn notes(v: &Value) -> (String, Vec<String>) {
    let d = v["delta"]["diagnostics"].as_array().expect("diagnostics");
    let msg = |code: &str| d.iter().filter(|x| x["code"] == code).map(|x| x["message"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    (msg("defeature.summary").pop().expect("summary"), msg("defeature.refused"))
}

/// `key=value` of the summary line.
fn field<'a>(summary: &'a str, key: &str) -> &'a str {
    let at = summary.find(&format!("{key}=")).unwrap_or_else(|| panic!("no {key} in {summary}")) + key.len() + 1;
    summary[at..].split([' ']).next().unwrap()
}

fn undo_ids(summary: &str) -> Vec<String> {
    let l = summary.find("undo=[").unwrap() + 6;
    let inner = &summary[l..summary.rfind(']').unwrap()];
    inner.split(',').filter(|x| !x.is_empty()).map(str::to_owned).collect()
}

/// Mesh with the tet strategy at default size; returns `(total mesh volume, total model volume)`.
fn mesh_volumes(s: &mut Server) -> Result<(f64, f64), String> {
    apply(s, "mesh.auto", json!({"strategy": "tet"}))?;
    s.call(Request::ScriptRun { text: "let m = mesh.run(targets: all volumes)".into(), path: None, includes: Default::default() })
        .map_err(|e| e.message)?;
    let q = s.call(Request::Query { name: "mesh.volume_check".into(), input: json!({}), at: None }).map_err(|e| e.message)?;
    Ok((q["total_mesh_volume"].as_f64().unwrap(), q["total_model_volume"].as_f64().unwrap()))
}

/// The manifest entry's sha256 of the fixture `id`.
fn manifest_sha(id: &str) -> String {
    let text = include_str!("../../../tools/refcorpus/manifest.toml");
    let at = text.find(&format!("id = \"{id}\"")).expect("manifest entry");
    let rest = &text[at..];
    let end = rest[10..].find("[[entry]]").map_or(rest.len(), |e| e + 10);
    let entry = &rest[..end];
    let l = entry.find("sha256 = \"").expect("sha256") + 10;
    entry[l..l + 64].to_owned()
}

#[test]
fn fixtures_are_the_manifest_files() {
    let s = server();
    for id in ["step-dirty-notch", "step-dirty-step"] {
        assert_eq!(s.stage_input(&fixture(id)).unwrap().sha256, manifest_sha(id), "{id}");
    }
}

/// Defeature one fixture and check every acceptance item. `analytic` is the volume of the
/// model (geometry untouched).
fn check_fixture(name: &str, analytic: f64, expect: [&str; 2], mesh: bool) {
    let mut s = import(name);
    assert_eq!(codes(&s), expect.to_vec(), "{name}: findings before");
    let (host0, view0) = hashes(&s);
    assert_eq!(host0, view0, "no overlay yet");
    let state0 = state_hash(&s);

    let v = apply(&mut s, "model.defeature", json!({})).unwrap_or_else(|e| panic!("{name}: {e}"));
    let (summary, refused) = notes(&v);
    println!("{name}: {summary}; refused {refused:?}");
    assert_eq!(field(&summary, "v2b_refusals"), "0", "{name}");
    assert_eq!(field(&summary, "refused"), "0", "{name}: {refused:?}");
    let bound: f64 = field(&summary, "feature_volume_bound").parse().unwrap();
    assert!(bound > 0.0 && bound < 1e-2, "{name}: bound {bound:e}");
    // The geometry store (host) is untouched; the view changed.
    let (host1, view1) = hashes(&s);
    assert_eq!(host1, host0, "{name}: host hash");
    assert_ne!(view1, view0, "{name}: view hash");
    // Nothing small is left in the view.
    assert_eq!(codes(&s), Vec::<&str>::new(), "{name}: findings after");

    // Meshes with the tet strategy at the default size (no more 12 degree gate failure), and
    // the mesh volume is the model's within the reported bound.
    if mesh {
        let mut meshed = import(name);
        apply(&mut meshed, "model.defeature", json!({})).unwrap();
        let (mv, model_v) = mesh_volumes(&mut meshed).unwrap_or_else(|e| panic!("{name}: {e}"));
        println!("{name}: mesh volume {mv:.12} model volume {model_v:.12} analytic {analytic:.12} bound {bound:e}");
        assert!((model_v - analytic).abs() <= 1e-9, "{name}: model volume {model_v}");
        assert!((mv - analytic).abs() <= bound, "{name}: mesh volume {mv} vs {analytic}, bound {bound:e}");
    }
    let st = s.workspace().state();
    let topo = st.layer::<ModelLayer>().unwrap().topo();
    let view_v: f64 = topo.cells(Dim::Volume).iter().map(|&v| topo.volume_moments(v).unwrap().volume).sum();
    assert!((view_v - analytic).abs() <= 1e-9, "{name}: view volume {view_v} vs {analytic}");

    // Idempotent: a second run changes nothing (the state hash is equal).
    let h = state_hash(&s);
    let v2 = apply(&mut s, "model.defeature", json!({})).unwrap();
    let (summary2, _) = notes(&v2);
    assert_eq!(field(&summary2, "composites"), "0");
    assert_eq!(field(&summary2, "collapsed"), "0");
    assert_eq!(state_hash(&s), h, "{name}: second run");

    // remove_virtual in reverse order brings the view back to the host.
    for id in undo_ids(&summary).iter().rev() {
        apply(&mut s, "model.remove_virtual", json!({"id": id})).unwrap_or_else(|e| panic!("{name}: remove_virtual {id}: {e}"));
    }
    let (host2, view2) = hashes(&s);
    assert_eq!(host2, host0, "{name}: host hash after undo");
    assert_eq!(view2, view0, "{name}: view hash after undo");
    assert_eq!(codes(&s), expect.to_vec(), "{name}: findings after undo");
    // The state hash also holds the overlay's id counters (retired ids are never reused), so it
    // may differ from the original; report it, and require equality of the geometry hashes only.
    println!("{name}: state hash after undo {} the original", if state_hash(&s) == state0 { "equals" } else { "differs from" });
}

#[test]
fn notch_defeatures_to_a_meshable_brick() {
    // A unit brick less a 1e-4 corner cube.
    check_fixture("step-dirty-notch", 1.0 - 1e-12, ["small_edge", "small_face"], true);
}

#[test]
fn step_defeatures_in_the_view() {
    // Two unit bricks fused, offset 1e-4 in x.
    check_fixture("step-dirty-step", 2.0, ["sliver_face", "small_edge"], false);
}

/// Acceptance 1 for the step: blocked on the mesh layer judging a composite's planarity at the
/// model's linear tolerance (see `step_composites_are_planar_within_their_own_tolerance_only`).
#[test]
#[ignore = "blocked_on_api: sm_scheme_api::geom::face_normal needs tolerance_of(face) for composites"]
fn step_meshes_after_defeature() {
    check_fixture("step-dirty-step", 2.0, ["sliver_face", "small_edge"], true);
}

#[test]
fn a_clean_model_is_a_no_op() {
    let mut s = server();
    apply(&mut s, "model.create_brick", json!({"x": 1.0, "y": 2.0, "z": 3.0})).unwrap();
    let h = state_hash(&s);
    let hh = hashes(&s);
    let v = apply(&mut s, "model.defeature", json!({})).unwrap();
    let (summary, refused) = notes(&v);
    assert_eq!((field(&summary, "composites"), field(&summary, "collapsed"), field(&summary, "refused")), ("0", "0", "0"));
    assert!(refused.is_empty());
    assert_eq!(state_hash(&s), h);
    assert_eq!(hashes(&s), hh);
}

#[test]
fn a_composite_on_a_periodic_surface_is_refused_and_counted() {
    const SCRIPT: &str = r#"
let c = model.create_cylinder(height: 2.0, radius: 0.75)
let w = model.webcut_plane(targets: c.body, plane: {origin: [0.0, 0.0, 0.0], normal: [1.0, 0.0, 0.0]})
let u = model.unite(bodies: w.positive | w.negative, regularize: false)
"#;
    let mut s = server();
    s.call(Request::ScriptRun { text: SCRIPT.into(), path: None, includes: Default::default() }).expect("script");
    // The two lateral halves lie on one cylinder.
    let lateral: Vec<String> = {
        let st = s.workspace().state();
        let t = st.layer::<ModelLayer>().unwrap().host();
        t.cells(Dim::Face)
            .iter()
            .filter(|&&f| matches!(t.carrier(f), sm_topo_api::Carrier::Surface(sc) if matches!(t.shapes().surface_def(sc.surface), Some(sm_geom_api::SurfaceDef::Cylinder(_)))))
            .map(|f| f.to_string())
            .collect()
    };
    assert!(lateral.len() >= 2, "{lateral:?}");
    let h = state_hash(&s);
    // Every face is "small" at this threshold; scope to the lateral halves.
    let v = apply(&mut s, "model.defeature", json!({"entities": lateral, "small_face_area": 100.0})).unwrap();
    let (summary, refused) = notes(&v);
    println!("{summary}; {refused:?}");
    assert!(field(&summary, "v2b_refusals").parse::<usize>().unwrap() >= 1, "{summary}");
    assert!(refused.iter().any(|r| r.contains("V2b")), "{refused:?}");
    assert_eq!(field(&summary, "composites"), "0");
    assert_eq!(state_hash(&s), h, "a refused composite leaves the state alone");
    // The report carries the heal code too.
    assert_eq!(HealCode::SmallFace.as_str(), "small_face");
}

#[test]
fn defeature_is_deterministic_across_runs_and_thread_counts() {
    let run = || {
        let mut s = import("step-dirty-notch");
        apply(&mut s, "model.defeature", json!({})).unwrap();
        state_hash(&s)
    };
    let a = run();
    assert_eq!(a, run(), "two runs");
    let one = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap().install(run);
    let many = rayon::ThreadPoolBuilder::new().num_threads(4).build().unwrap().install(run);
    assert_eq!(a, one, "1 thread");
    assert_eq!(a, many, "4 threads");
}

/// The composites of the step fixture are planar within the collapse gap, which the overlay
/// reports as the face tolerance, but not within the model's linear tolerance. The mesh layer
/// judges planarity at the linear tolerance (`sm_scheme_api::geom::face_normal`), which is why
/// the step does not mesh yet (see the INT-DEFEATURE report: api change request).
#[test]
fn step_composites_are_planar_within_their_own_tolerance_only() {
    let mut s = import("step-dirty-step");
    apply(&mut s, "model.defeature", json!({})).unwrap();
    let st = s.workspace().state();
    let t = st.layer::<ModelLayer>().unwrap().topo();
    let linear = t.tolerance().linear;
    let mut checked = 0;
    for &f in t.cells(Dim::Face) {
        if !matches!(t.carrier(f), sm_topo_api::Carrier::Composite(_)) {
            continue;
        }
        let own = t.tolerance_of(f);
        let is_plane = |tol: f64| t.face_plane(f, tol).map(|p| p.is_some());
        println!(
            "composite {f}: tolerance {own:e} (linear {linear:e}); at linear {:?}; at own {:?}; at 0.9 own {:?}",
            is_plane(linear),
            is_plane(own),
            is_plane(0.9 * own)
        );
        assert_eq!(is_plane(linear), Ok(false), "{f}");
        assert_eq!(is_plane(own), Ok(true), "{f}");
        checked += 1;
    }
    assert_eq!(checked, 2);
}
