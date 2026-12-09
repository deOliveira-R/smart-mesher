//! `options.align_seams` (W5 TR-PINHEX): the imported OpenMC `pin` deck meshes all-hex and
//! `mesh.preserve_volume` makes every region volume the closed form; the default import does not.
mod common;

use base64::Engine as _;
use core::f64::consts::PI;
use serde_json::{Value, json};
use sm_protocol::{Endpoint, Request};
use sm_server::{Server, standard_with};

fn server() -> Server {
    Server::new(standard_with(Some("tester".into()), Some("2026-10-24T00:00:00Z".into()))).expect("server")
}

fn b64(s: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(s.as_bytes())
}

fn import(s: &mut Server, deck: &str, align: bool) {
    let options = if align { json!({"align_seams": true}) } else { json!({}) };
    s.call(Request::Apply {
        op: "model.import_openmc".into(),
        params: json!({
            "geometry": {"inline": b64(&common::fixture(deck, "geometry.xml"))},
            "materials": {"inline": b64(&common::fixture(deck, "materials.xml"))},
            "options": options,
        }),
        version: None,
    })
    .unwrap_or_else(|e| panic!("import: {e} {}", e.data));
}

fn script(s: &mut Server, text: &str) -> Result<Value, String> {
    s.call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() })
        .map_err(|e| format!("{e}\n{}", e.data["rendered"].as_str().unwrap_or("")))
}

fn num(text: &str, key: &str) -> Vec<f64> {
    text.lines()
        .filter_map(|l| l.strip_prefix(key))
        .filter_map(|r| r.strip_prefix(' '))
        .map(|r| r.trim().parse::<f64>().expect("number"))
        .collect()
}

const MESH: &str = r#"
for e in all edges {
  let me = model.measure(entity: e)
  let dx = me.bbox.hi[0] - me.bbox.lo[0]
  let dy = me.bbox.hi[1] - me.bbox.lo[1]
  let dz = me.bbox.hi[2] - me.bbox.lo[2]
  if me.length > ((dx * dx + dy * dy + dz * dz) ** 0.5) * 1.000001 {
    mesh.intervals(targets: e, count: 36)
  }
}
mesh.size(targets: all volumes, size: 0.3)
let au = mesh.auto(strategy: "hex_only")
let m = mesh.run(targets: all volumes)
let mi = mesh.info(mesh: m.mesh[0])
print "cells", mi.cells
let pi = mesh.poly_info(mesh: m.mesh[0])
print "convex", pi.convex_cells
print "ncells", pi.cells
print "convexity", pi.max_cell_convexity
print "nonplanarity", pi.max_nonplanarity
let cyl = all faces - all faces
for f in all faces {
  let me = model.measure(entity: f)
  let bb = me.bbox
  let w = bb.hi[0] - bb.lo[0]
  if bb.hi[2] - bb.lo[2] > 3.0 and w > 0.79 and w < 0.93 {
    set cyl = cyl | f
  }
}
print "ncyl", count(cyl)
mesh.preserve_volume(mesh: m.mesh[0], surfaces: cyl)
for v in all volumes {
  print "region_vol", model.measure(entity: v).volume
}
let mj = mesh.info(mesh: m.mesh[0])
print "total", mj.volume
print "owners", mj.volume_by_owner
let q = mesh.quality(mesh: m.mesh[0], profile: "openfoam")
for mt in q.metrics {
  print "metric", mt.metric, mt.summary.mean, mt.summary.max, mt.n_fail, mt.n_warn
}
let pj = mesh.poly_info(mesh: m.mesh[0])
print "convex_after", pj.convex_cells
print "convexity_after", pj.max_cell_convexity
"#;

#[test]
fn default_import_of_the_pin_cannot_mesh_all_hex() {
    let mut s = server();
    import(&mut s, "pin", false);
    let r = script(&mut s, "let au = mesh.auto(strategy: \"hex_only\")");
    assert!(r.is_err(), "the turned seam leaves two vertices per circle and one seam edge");
}

#[test]
fn aligned_pin_meshes_all_hex_with_exact_volumes() {
    let mut s = server();
    import(&mut s, "pin", true);
    let out = script(&mut s, MESH).unwrap_or_else(|e| panic!("{e}"));
    let text = out["output"].as_str().unwrap_or_default().to_owned();
    println!("{text}");
    assert_eq!(num(&text, "convex")[0], num(&text, "ncells")[0], "every cell convex");
    assert!(num(&text, "convexity")[0] <= 1e-12 && num(&text, "convexity_after")[0] <= 1e-12);
    assert_eq!(num(&text, "convex_after")[0], num(&text, "ncells")[0]);
    assert_eq!(num(&text, "ncyl")[0], 3.0);
    let h = 4.0;
    let ring = |a: f64, b: f64| PI * (b * b - a * a) * h;
    let mut want = vec![ring(0.0, 0.4), ring(0.4, 0.42), ring(0.42, 0.46), 1.26 * 1.26 * h - ring(0.0, 0.46)];
    want.sort_by(f64::total_cmp);
    // The fitted mesh volumes by owner (what VOLFIT promises), not only the B-rep volumes.
    let owners = text.lines().find_map(|l| l.strip_prefix("owners ")).expect("owners");
    let parse = |e: &str| e.split(": ").nth(1).unwrap().trim_matches([',', '}', ' ']).parse::<f64>().unwrap();
    let mut got: Vec<f64> = owners.split("TopoVolume#").skip(1).map(parse).collect();
    let mut brep = num(&text, "region_vol");
    brep.sort_by(f64::total_cmp);
    for (g, w) in brep.iter().zip(&want) {
        assert!(((g - w) / w).abs() < 1e-12, "brep {g} vs {w}");
    }
    got.sort_by(f64::total_cmp);
    assert_eq!(got.len(), 4);
    for (g, w) in got.iter().zip(&want) {
        assert!(((g - w) / w).abs() < 1e-12, "{g} vs {w}");
    }
    let total = num(&text, "total")[0];
    assert!((total - 1.26 * 1.26 * h).abs() < 1e-12 * total, "{total}");
}

/// Same deck, same options: the same output text (import, mesh and fit are deterministic).
#[test]
fn aligned_pin_is_deterministic() {
    let run = || {
        let mut s = server();
        import(&mut s, "pin", true);
        script(&mut s, MESH).unwrap_or_else(|e| panic!("{e}"))["output"].as_str().unwrap_or_default().to_owned()
    };
    assert_eq!(run(), run());
}

/// PROBE item 2: `ref_mini3x3_h2` with `align_seams` (reports the outcome; see the task notes).
#[test]
fn mini3x3_h2_aligned_hex_only_probe() {
    let mut s = server();
    import(&mut s, "ref_mini3x3_h2", true);
    let r = script(
        &mut s,
        "mesh.size(targets: all volumes, size: 0.3)\nlet au = mesh.auto(strategy: \"hex_only\")\nlet m = mesh.run(targets: all volumes)\nprint \"cells\", mesh.info(mesh: m.mesh[0]).cells",
    );
    println!("mini3x3_h2: {r:?}");
    // It still fails on its 0.0084 gap and the 0.6 / 0.6000000000000001 pair of cylinders (a
    // face ogrid/pave failure), but no longer on the sweep columns of the turned seam.
    if let Err(e) = r {
        assert!(!e.contains("no pair of faces gives columns"), "{e}");
    }
}
