//! W6-2 MESHER item 3: the `prism` strategy (wedge route of `mesh.auto`), through `standard_with`.
//!
//! The scouts of `docs/design/w6/exit-assembly.md` forced the route with `trimesh` on the bottom
//! caps and `sweep` on the volumes. The strategy must give the same mesh, with a clean validator
//! and no failure in the `openfoam` quality profile, leave the other strategies alone, and fall
//! back per volume, with a diagnostic, where a volume cannot be swept.
//!
//! Decks: the committed `ref_pin_h2` (always) and the refcorpus `openmc-mini-3x3`
//! (`SM_REFCORPUS_DIR`, default `~/.cache/smart-mesh/refcorpus`; skipped with a logged line when
//! absent).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use sm_protocol::{Endpoint, Request};
use sm_server::{Server, standard_with};

fn server() -> Server {
    Server::new(standard_with(Some("tester".into()), Some("2026-12-14T00:00:00Z".into()))).expect("server")
}

fn b64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            out.push(if i <= c.len() { T[((n >> (18 - 6 * i)) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

pub(crate) fn imported(dir: &Path) -> Server {
    let geometry = std::fs::read(dir.join("geometry.xml")).expect("geometry.xml");
    let materials = std::fs::read(dir.join("materials.xml")).expect("materials.xml");
    let mut s = server();
    s.call(Request::Apply {
        op: "model.import_openmc".into(),
        params: json!({"geometry": {"inline": b64(&geometry)}, "materials": {"inline": b64(&materials)}}),
        version: None,
    })
    .unwrap_or_else(|e| panic!("import: {e} {}", e.data));
    s
}

fn pin_deck() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sm-csgio/tests/fixtures/openmc/ref_pin_h2")
}

pub(crate) fn mini_deck() -> Option<PathBuf> {
    let root = std::env::var_os("SM_REFCORPUS_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".cache/smart-mesh/refcorpus")))?;
    let d = root.join("openmc-mini-3x3");
    d.join("geometry.xml").exists().then_some(d)
}

pub(crate) fn script(s: &mut Server, text: &str) -> Value {
    s.call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() })
        .unwrap_or_else(|e| panic!("script: {e} {}", e.data["rendered"].as_str().unwrap_or("")))
}

/// The scout's sizing: thickness field, 10 intervals on the vertical edges.
pub(crate) const SIZING: &str = "mesh.default_size(function: \"thickness\", params: {k: 0.25, tol: 0.00035, h_max: 0.65})\n\
    let vert = all edges - all edges\n\
    for e in all edges {\n  let me = model.measure(entity: e)\n  if (me.bbox.hi[2] - me.bbox.lo[2]) > 1.0 {\n    set vert = vert | e\n  }\n}\n\
    mesh.intervals(targets: vert, count: 10)\n";

/// The scout's hand-forced route: `trimesh` on the bottom caps, `sweep` on every volume.
pub(crate) const FORCED: &str = "let caps = all faces - all faces\n\
    for f in all faces {\n  let fm = model.measure(entity: f)\n  if (fm.bbox.hi[2] - fm.bbox.lo[2]) < 0.000000001 and fm.bbox.lo[2] < 0.0 {\n    set caps = caps | f\n  }\n}\n\
    mesh.scheme(targets: caps, scheme: \"trimesh\")\n\
    mesh.scheme(targets: all volumes, scheme: \"sweep\")\n\
    let au = mesh.auto(strategy: \"default\")\n";

const PRISM: &str = "let au = mesh.auto(strategy: \"prism\")\n";

pub(crate) const POST: &str = "let m = mesh.run(targets: all volumes)\nlet mi = mesh.info(mesh: m.mesh[0])\n\
    print \"cells\", mi.cells\nprint \"shapes\", mi.cell_shapes\nprint \"hashes\", mi.topology_hash, mi.geometry_hash\n\
    let val = mesh.validate(mesh: m.mesh[0])\nprint \"valid\", val.total\n\
    let q = mesh.quality(mesh: m.mesh[0], profile: \"openfoam\")\n\
    for mt in q.metrics {\n  print \"metric\", mt.metric, \"fail\", mt.n_fail\n}\n";

struct Wedges {
    cells: String,
    shapes: String,
    hashes: String,
    valid: String,
    fails: Vec<String>,
    state: String,
    diagnostics: Vec<String>,
}

/// The diagnostics of the ops `op` in a `script.run` result.
fn diagnostics(run: &Value, op: &str) -> Vec<Value> {
    run["events"]
        .as_array()
        .map(|e| {
            e.iter().filter(|e| e["op"] == op).flat_map(|e| e["delta"]["diagnostics"].as_array().cloned().unwrap_or_default()).collect()
        })
        .unwrap_or_default()
}

fn line(out: &str, key: &str) -> String {
    out.lines().find_map(|l| l.strip_prefix(key)).map(|r| r.trim().to_owned()).unwrap_or_default()
}

fn run_route(mut s: Server, route: &str) -> Wedges {
    let v = script(&mut s, &format!("{SIZING}{route}{POST}"));
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let fails = out.lines().filter_map(|l| l.strip_prefix("metric ")).map(str::to_owned).collect();
    let diagnostics = diagnostics(&v, "mesh.auto").iter().filter_map(|x| x["code"].as_str().map(str::to_owned)).collect();
    Wedges {
        cells: line(&out, "cells"),
        shapes: line(&out, "shapes"),
        hashes: line(&out, "hashes"),
        valid: line(&out, "valid"),
        fails,
        state: format!("{:?}", s.workspace().state().hash()),
        diagnostics,
    }
}

fn check_wedge_route(deck: &Path, expect_cells: Option<&str>) {
    let forced = run_route(imported(deck), FORCED);
    let prism = run_route(imported(deck), PRISM);
    assert!(prism.shapes.contains("Wedge") && !prism.shapes.contains("Hex") && !prism.shapes.contains("Tet"), "{}", prism.shapes);
    assert_eq!(prism.shapes, forced.shapes);
    assert_eq!(prism.cells, forced.cells);
    assert_eq!(prism.hashes, forced.hashes, "the strategy gives the scouts' forced mesh (topology and geometry hash)");
    assert_eq!(prism.valid, "0", "validator clean");
    assert!(!prism.fails.is_empty() && prism.fails.iter().all(|f| f.ends_with("fail 0")), "{:?}", prism.fails);
    if let Some(n) = expect_cells {
        assert_eq!(prism.cells, n);
    }
    // The state differs by the recorded `{source, target}` of each sweep, which the hand-forced
    // lines leave to the scheme: the mesh does not.
    assert_ne!(prism.state, forced.state);
    assert!(prism.diagnostics.iter().all(|c| c != "mesh.auto_prism_fallback"), "{:?}", prism.diagnostics);
}

#[test]
fn the_pin_deck_gets_the_forced_wedge_mesh_from_the_strategy() {
    check_wedge_route(&pin_deck(), None);
}

#[test]
fn the_mini_3x3_deck_gets_the_109480_wedges_of_the_forced_route() {
    let Some(d) = mini_deck() else {
        println!("SKIP mini 3x3: openmc-mini-3x3 not found (set SM_REFCORPUS_DIR)");
        return;
    };
    // 109,240 before W6-5: the translation-invariant triangle mesher (TRI, F11 item 3) moved it.
    check_wedge_route(&d, Some("109480"));
}

#[test]
fn the_strategy_is_listed_and_the_others_are_unchanged() {
    let mut s = server();
    let v = s.call(Request::Query { name: "mesh.auto_strategies".into(), input: json!({}), at: None }).expect("query");
    let names: Vec<&str> = v["strategies"].as_array().expect("rows").iter().filter_map(|r| r["name"].as_str()).collect();
    assert_eq!(names, ["default", "hex_only", "prism", "tet"]);
    // `default` on the pin deck is still the hex route it was (the exit scouts' hex row).
    let hex = run_route(imported(&pin_deck()), "let au = mesh.auto(strategy: \"default\")\n");
    assert!(hex.shapes.contains("Hex") && !hex.shapes.contains("Wedge"), "{}", hex.shapes);
}

#[test]
fn a_volume_a_sweep_cannot_fill_falls_back_with_a_diagnostic() {
    let mut s = server();
    let v = script(
        &mut s,
        "let c = model.create_cylinder(height: 2.0, radius: 1.0)\n\
         let sp = model.create_sphere(radius: 1.0)\n\
         model.move(entities: [sp.body], delta: [4.0, 0.0, 0.0])\n\
         mesh.default_size(size: 0.5)\n\
         let au = mesh.auto(strategy: \"prism\")\n\
         let m = mesh.run(targets: all volumes)\n\
         let mi = mesh.info(mesh: m.mesh[0])\nprint \"shapes\", mi.cell_shapes\n",
    );
    let out = v["output"].as_str().unwrap_or_default();
    let shapes = line(out, "shapes");
    assert!(shapes.contains("Wedge"), "the cylinder is swept as wedges: {shapes}");
    assert!(shapes.contains("Tet"), "the sphere falls back to tets: {shapes}");
    let diags = diagnostics(&v, "mesh.auto");
    let fb: Vec<&Value> = diags.iter().filter(|d| d["code"] == "mesh.auto_prism_fallback").collect();
    assert_eq!(fb.len(), 1, "one fallback volume: {diags:?}");
    let msg = fb[0]["message"].as_str().unwrap_or_default();
    assert!(msg.contains("TopoVolume#2") && msg.contains("tetmesh"), "{msg}");
}

/// Same state hash and mesh hashes on 1 and 4 threads, and on a second run.
#[test]
fn the_strategy_is_deterministic_across_threads_and_runs() {
    let go = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("pool");
        pool.install(|| {
            let w = run_route(imported(&pin_deck()), PRISM);
            (w.state, w.hashes, w.cells)
        })
    };
    let (one, four, again) = (go(1), go(4), go(1));
    assert_eq!(one, four, "1 thread against 4");
    assert_eq!(one, again, "run twice");
}
