//! W6-9 combine: the full BEAVRS deck (12,043 volumes) on the wedge route with the settings of
//! `profile-beavrs.md` (thickness field k 0.25, tol 3.5e-4, h_max 0.65; 10 cm axial; `prism`;
//! budget 1e8). Not part of the test suite: `full.sh` copies it to
//! `crates/sm-mesher/tests/it/w610full.rs` on the cloud machine. The script text comes from
//! `mk.py` (`W610_SCRIPT`, import lines removed); the deck from `W610_DECK`.
//!
//! Prints rows `W610|<what>|...`: stage seconds, plan status, cells, validity, quality, and per
//! material the CAD volume and the mesh volume (as `mesh.run` leaves it) of the meshed volumes.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use serde_json::{Value, json};
use sm_core::{EntityId, EntityKind};
use sm_layer_api::{MeshLayer, ModelLayer};
use sm_protocol::{Endpoint, Request};

use crate::prism::imported;

fn run(s: &mut sm_server::Server, what: &str, text: &str, t0: Instant) -> Option<String> {
    let t = Instant::now();
    let r = s.call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() });
    println!("W610|stage|{what}|{:.1}|{:.1}|{}", t.elapsed().as_secs_f64(), t0.elapsed().as_secs_f64(), mem());
    match r {
        Ok(v) => {
            let out = v["output"].as_str().unwrap_or_default().to_owned();
            for l in out.lines().filter(|l| !l.starts_with("cad ")) {
                println!("W610|out|{what}|{l}");
            }
            Some(out)
        }
        Err(e) => {
            println!("W610|error|{what}|{e}");
            println!("W610|error-data|{what}|{}", e.data.to_string().chars().take(4000).collect::<String>());
            None
        }
    }
}

/// Resident and peak resident memory of this process, from /proc (Linux only).
fn mem() -> String {
    let t = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let f = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)).map(|v| v.trim().to_owned()).unwrap_or_default();
    format!("rss {} hwm {}", f("VmRSS:"), f("VmHWM:"))
}

fn serial(id: &str) -> u64 {
    id.rsplit('#').next().and_then(|n| n.parse().ok()).unwrap_or(0)
}

#[test]
#[ignore]
fn w610_full_beavrs() {
    let dir = PathBuf::from(std::env::var("W610_DECK").expect("W610_DECK"));
    let body = std::fs::read_to_string(std::env::var("W610_SCRIPT").expect("W610_SCRIPT")).expect("script");
    let t0 = Instant::now();
    let mut s = imported(&dir);
    println!("W610|stage|import|{:.1}|{:.1}", t0.elapsed().as_secs_f64(), t0.elapsed().as_secs_f64());

    let plan = format!(
        "{body}let pl = mesh.plan(targets: all volumes)\nprint \"status\", pl.status\nif pl.status == \"will_run\" {{\n  print \"estimated\", pl.estimated_cells\n}}\nfor b in pl.blockers {{\n  print \"blocker\", b\n}}\n"
    );
    let Some(p) = run(&mut s, "setup+plan", &plan, t0) else { return };
    if !p.lines().any(|l| l == "status will_run") {
        println!("W610|stop|plan is not will_run");
        return;
    }
    let mesh_text = "let m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\nlet mi = mesh.info(mesh: m.mesh[0])\nprint \"cells\", mi.cells\nprint \"shapes\", mi.cell_shapes\nprint \"vertices\", mi.vertices\n";
    let Some(m) = run(&mut s, "run+info", mesh_text, t0) else { return };
    let Some(mesh) = m.lines().find_map(|l| l.strip_prefix("mesh ")).map(str::trim).map(str::to_owned) else { return };
    let val = |s: &mut sm_server::Server, tag: &str, mesh: &str| {
        // Both criteria (ruling F24): `sound` judges BEAVRS, `flat` stays visible.
        let text = format!(
            "let v1 = mesh.validate(mesh: {mesh}, criterion: \"flat\")\nprint \"valid_flat\", v1.valid, v1.total\nprint \"by_code_flat\", v1.by_code\nprint \"by_owner\", v1.by_owner\nlet vs = mesh.validate(mesh: {mesh}, criterion: \"sound\")\nprint \"valid_sound\", vs.valid, vs.total\nprint \"information\", vs.information\nprint \"by_code_sound\", vs.by_code\nlet v2 = mesh.validate(mesh: {mesh}, planarity: 0.001, criterion: \"flat\")\nprint \"loose\", v2.valid, v2.total\nprint \"loose_by_code\", v2.by_code\n"
        );
        if let Some(o) = run(s, tag, &text, t0) {
            let jac = o.lines().find_map(|l| l.strip_prefix("by_code_sound ")).and_then(|l| l.split("geom.jacobian").nth(1)).map(|r| r.trim_start_matches([':', ' ']).split([',', '}']).next().unwrap_or("0").trim().to_owned());
            println!("W610|jacobian|{tag}|{}", jac.unwrap_or_else(|| "missing".into()));
        }
    };
    let qual = |s: &mut sm_server::Server, tag: &str, mesh: &str| {
        run(
            s,
            tag,
            &format!("let q = mesh.quality(mesh: {mesh}, profile: \"openfoam\")\nfor mt in q.metrics {{\n  print \"metric\", mt.metric, mt.n_fail, mt.summary.max\n}}\n"),
            t0,
        );
    };
    val(&mut s, "validate", &mesh);
    qual(&mut s, "quality", &mesh);
    // Conformity across every interface: the test of beavrs_sweep.rs on the whole mesh.
    {
        let t = Instant::now();
        let id: EntityId = mesh.parse().expect("mesh id");
        let st = s.workspace().state();
        let bad = crate::beavrs_sweep::nonconformal_faces(st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh());
        println!("W610|stage|conformity|{:.1}|{:.1}|{}", t.elapsed().as_secs_f64(), t0.elapsed().as_secs_f64(), mem());
        println!("W610|nonconformal|{}", bad.len());
        for b in bad.iter().take(40) {
            println!("W610|nonconformal-face|{b}");
        }
    }
    // The volume-preserving move on the cylinder faces, as the mini test does. The faces come from
    // a script; the op is applied directly so that its diagnostics are in hand (W6-12 LEFT 3): the
    // `preserve_volume.columns` warning carries the counts of blocked nodes and of conflicts, and
    // is absent when both are 0.
    let cyl_out = run(
        &mut s,
        "cylinders",
        "let cyl = all faces - all faces\nfor f in all faces {\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {\n    set cyl = cyl | f\n  }\n}\nfor f in cyl {\n  print \"cyl\", f\n}\n",
        t0,
    )
    .unwrap_or_default();
    let cyl: Vec<String> = cyl_out.lines().filter_map(|l| l.strip_prefix("cyl ")).map(str::to_owned).collect();
    let tp = Instant::now();
    match s.call(Request::Apply { op: "mesh.preserve_volume".into(), params: serde_json::json!({"mesh": mesh, "surfaces": cyl}), version: None }) {
        Ok(v) => {
            println!("W610|stage|preserve_volume|{:.1}|{:.1}|{}", tp.elapsed().as_secs_f64(), t0.elapsed().as_secs_f64(), mem());
            let diags = v["delta"]["diagnostics"].as_array().cloned().unwrap_or_default();
            let msg = diags.iter().find(|d| d["code"] == "preserve_volume.columns").and_then(|d| d["message"].as_str()).unwrap_or("");
            // "N column nodes were not moved ..." and "M column nodes were reached ...".
            let count = |what: &str| -> u64 {
                msg.split("; ").find(|p| p.contains(what)).and_then(|p| p.rsplit("mesh.preserve_volume: ").next()).and_then(|p| p.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or(0)
            };
            println!("W610|preserve|blocked|{}|conflicts|{}", count("were not moved"), count("were reached"));
            println!("W610|preserve|warning|{msg}");
        }
        Err(e) => {
            println!("W610|error|preserve_volume|{e}");
            println!("W610|error-data|preserve_volume|{}", e.data.to_string().chars().take(4000).collect::<String>());
        }
    }
    val(&mut s, "validate_after", &mesh);
    qual(&mut s, "quality_after", &mesh);
    let cad_out = run(&mut s, "cad", "for v in all volumes {\n  let vm = model.measure(entity: v)\n  print \"cad\", v, vm.volume\n}\n", t0).unwrap_or_default();
    let cad: BTreeMap<u64, f64> = cad_out
        .lines()
        .filter_map(|l| l.strip_prefix("cad "))
        .filter_map(|l| {
            let (id, x) = l.split_once(' ')?;
            Some((serial(id), x.trim().parse().ok()?))
        })
        .collect();
    let t = Instant::now();
    let info: Value = s.call(Request::Query { name: "mesh.info".into(), input: json!({"mesh": mesh}), at: None }).expect("mesh.info");
    println!("W610|stage|info|{:.1}|{:.1}", t.elapsed().as_secs_f64(), t0.elapsed().as_secs_f64());
    let owner: BTreeMap<u64, f64> = info["volume_by_owner"]
        .as_object()
        .map(|o| o.iter().filter(|(k, _)| k.contains("Volume")).map(|(k, v)| (serial(k), v.as_f64().unwrap_or(f64::NAN))).collect())
        .unwrap_or_default();
    let st = s.workspace().state();
    let ml = st.layer::<ModelLayer>().expect("model");
    let model = ml.model();
    // material -> (volumes, meshed volumes, CAD of all, CAD of meshed, mesh of meshed, max relative error of one volume)
    let mut mats: BTreeMap<String, (usize, usize, f64, f64, f64, f64)> = BTreeMap::new();
    for (&vi, &c) in &cad {
        let id = EntityId::new(EntityKind::TopoVolume, vi).expect("volume id");
        let name = model.volume_color(id).and_then(|k| model.color(k)).map(|k| k.name.clone()).unwrap_or_else(|| "?".into());
        let e = mats.entry(name).or_default();
        e.0 += 1;
        e.2 += c;
        if let Some(&mv) = owner.get(&vi) {
            e.1 += 1;
            e.3 += c;
            e.4 += mv;
            e.5 = e.5.max(((mv - c) / c).abs());
        }
    }
    println!("W610|matcols|material|volumes|meshed|cad_all|cad_meshed|mesh_meshed|rel_sum|max_rel_one");
    for (n, (nv, nm, ca, cm, mm, mx)) in &mats {
        println!("W610|mat|{n}|{nv}|{nm}|{ca:.9e}|{cm:.9e}|{mm:.9e}|{:.3e}|{mx:.3e}", if *cm > 0.0 { (mm - cm) / cm } else { 0.0 });
    }
    println!("W610|stage|total|{:.1}|{:.1}", t0.elapsed().as_secs_f64(), t0.elapsed().as_secs_f64());
}
