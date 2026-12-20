//! W6-13 SPREAD: the even spread of the gradual shift, before and after, on the BEAVRS decks. Not part of the suite:
//! `run.sh` copies this file (and `twist-criterion/twist.rs`) into `crates/sm-mesher/tests/it/`.
//!
//! The same mesh is made with the spread on (the default) and off (`"spread": false` in the params of every sweep
//! assignment of `mesh.auto`, re-applied through `mesh.scheme`), and both are measured before and after
//! `mesh.preserve_volume`. Rows `W613|<variant>|<stage>|<what>|...`; `twist.rs::report` adds the `W612|` rows (twist,
//! smallest scaled Jacobian, flatness).
//!
//! Environment: `W613_DECK`, `W613_SCRIPT` (as `twist.rs`), `W613_VARIANTS` (`off,on` default; `on` alone for the
//! full deck, one variant per job), `W613_ROUNDS` (timing rounds of `mesh.run` on the mini, interleaved, default 0).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use serde_json::json;
use sm_core::EntityId;
use sm_layer_api::MeshLayer;
use sm_mesh_api::MeshRead;
use sm_protocol::{Endpoint, Request};
use sm_quality::{RT_PLANARITY_TOL, convexity_report};

use crate::beavrs_sweep::{SIZING, lines, mini, owner_volumes};
use crate::prism::{imported, script};
use crate::w612twist::report as twist_report;

const CYL: &str = "let cyl = all faces - all faces\nfor f in all faces {\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {\n    set cyl = cyl | f\n  }\n}\n";

fn body() -> String {
    match std::env::var("W613_SCRIPT") {
        Ok(p) => std::fs::read_to_string(p).expect("script"),
        Err(_) => format!("{SIZING}let au = mesh.auto(strategy: \"prism\")\n"),
    }
}

/// A session with the deck imported and `mesh.auto` applied; every sweep assignment is re-applied with `"spread": <spread>`
/// added to its params, for both settings, so that the two variants take the same path (the setting does not depend on
/// the default of the scheme).
fn session(deck: &PathBuf, spread: bool) -> sm_server::Server {
    let mut s = imported(deck);
    script(&mut s, &body());
    {
        let rec = {
            let w = s.workspace();
            let h = w.session().position().expect("head");
            w.timeline().get(h).expect("node").body.op.clone()
        };
        assert_eq!(rec.name, "mesh.auto", "the last step of the script is mesh.auto");
        let mut n = 0;
        for a in rec.params["assignments"].as_array().expect("assignments") {
            if a["scheme"] != "sweep" {
                continue;
            }
            let mut p = a.get("params").cloned().unwrap_or_else(|| json!({}));
            p["spread"] = json!(spread);
            s.call(Request::Apply { op: "mesh.scheme".into(), params: json!({"targets": [a["target"]], "scheme": "sweep", "params": p}), version: None })
                .unwrap_or_else(|e| panic!("scheme: {e} {}", e.data));
            n += 1;
        }
        println!("W613|sweep assignments re-applied with spread {spread}|{n}");
    }
    s
}

/// Rows of every figure of the table for the mesh `id` of `s`.
fn measure(label: &str, s: &mut sm_server::Server, id: EntityId, cad: &BTreeMap<u64, f64>) {
    let t = Instant::now();
    let text = format!(
        "let vf = mesh.validate(mesh: \"{id}\", criterion: \"flat\")\nprint \"flat\", vf.valid, vf.total\nprint \"flat_codes\", vf.by_code\n\
         let vs = mesh.validate(mesh: \"{id}\", criterion: \"sound\")\nprint \"sound\", vs.valid, vs.total, vs.information\nprint \"sound_codes\", vs.by_code\n\
         let vl = mesh.validate(mesh: \"{id}\", planarity: 0.001, criterion: \"flat\")\nprint \"loose\", vl.valid, vl.total\nprint \"loose_codes\", vl.by_code\n\
         let qo = mesh.quality(mesh: \"{id}\", profile: \"openfoam\")\nfor mt in qo.metrics {{\n  print \"openfoam\", mt.metric, mt.n_warn, mt.n_fail, mt.summary.min, mt.summary.max\n}}\n\
         let qt = mesh.quality(mesh: \"{id}\", profile: \"transport\")\nfor mt in qt.metrics {{\n  print \"transport\", mt.metric, mt.n_warn, mt.n_fail, mt.summary.min, mt.summary.max\n}}\n\
         let mi = mesh.info(mesh: \"{id}\")\nprint \"cells\", mi.cells\nprint \"hashes\", mi.topology_hash, mi.geometry_hash\nprint \"by_owner\", mi.volume_by_owner\n"
    );
    let v = script(s, &text);
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    for k in ["flat", "flat_codes", "sound", "sound_codes", "loose", "loose_codes", "cells", "hashes"] {
        println!("W613|{label}|{k}|{}", lines(&out, k).next().unwrap_or(""));
    }
    for k in ["openfoam", "transport"] {
        for l in lines(&out, k) {
            println!("W613|{label}|{k}|{l}");
        }
    }
    let owner = owner_volumes(lines(&out, "by_owner").next().unwrap_or(""));
    let mut worst = (0.0_f64, 0u64);
    for (id, m) in &owner {
        if let Some(c) = cad.get(id) {
            let r = (m - c).abs() / c;
            if r > worst.0 {
                worst = (r, *id);
            }
        }
    }
    println!("W613|{label}|cad_volume|{} volumes|worst relative {:.3e} (Volume#{})", owner.len(), worst.0, worst.1);
    {
        let st = s.workspace().state();
        let m: &dyn MeshRead = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
        let c = convexity_report(m, RT_PLANARITY_TOL);
        println!("W613|{label}|convexity_1e-9|cells {}|convex {}|eligible {}|max {:.3e}", c.cells, c.convex, c.eligible, c.max_convexity);
        twist_report(label, m);
    }
    println!("W613|{label}|measure_seconds|{:.1}", t.elapsed().as_secs_f64());
}

fn one(variant: &str, deck: &PathBuf, cad: &mut Option<BTreeMap<u64, f64>>) -> f64 {
    let spread = variant == "on";
    let t0 = Instant::now();
    let mut s = session(deck, spread);
    let v = script(&mut s, &format!("let m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\n{CYL}for f in cyl {{\n  print \"cyl\", f\n}}\n"));
    let run_s = t0.elapsed().as_secs_f64();
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().unwrap_or_else(|_| panic!("mesh id"));
    let cyl: Vec<String> = lines(&out, "cyl").map(str::to_owned).collect();
    println!("W613|{variant}|stage|auto+mesh.run|{run_s:.1}");
    if cad.is_none() {
        let o = script(&mut s, "for v in all volumes {\n  let vm = model.measure(entity: v)\n  print \"cad\", v, vm.volume\n}\n");
        let text = o["output"].as_str().unwrap_or_default().to_owned();
        *cad = Some(
            lines(&text, "cad")
                .filter_map(|l| {
                    let (i, x) = l.strip_prefix("Volume#")?.split_once(' ')?;
                    Some((i.parse().ok()?, x.parse().ok()?))
                })
                .collect(),
        );
    }
    let cad = cad.as_ref().expect("cad");
    measure(&format!("{variant}_before_move"), &mut s, id, cad);
    let t = Instant::now();
    s.call(Request::Apply { op: "mesh.preserve_volume".into(), params: json!({"mesh": id.to_string(), "surfaces": cyl}), version: None })
        .unwrap_or_else(|e| panic!("preserve: {e} {}", e.data));
    println!("W613|{variant}|stage|preserve_volume|{:.1}", t.elapsed().as_secs_f64());
    measure(&format!("{variant}_after_move"), &mut s, id, cad);
    run_s
}

#[test]
#[ignore]
fn w613_spread() {
    let deck = std::env::var("W613_DECK").map(PathBuf::from).unwrap_or_else(|_| mini());
    let variants: Vec<String> = std::env::var("W613_VARIANTS").unwrap_or_else(|_| "off,on".into()).split(',').map(str::to_owned).collect();
    let mut cad = None;
    for v in &variants {
        one(v, &deck, &mut cad);
    }
    // Timing of the whole `mesh.auto` + `mesh.run` call, interleaved, the first round a warm-up.
    let rounds: usize = std::env::var("W613_ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(0);
    let mut times: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for r in 0..rounds {
        for v in ["off", "on"] {
            let t0 = Instant::now();
            let mut s = session(&deck, v == "on");
            let t1 = Instant::now();
            script(&mut s, "let m = mesh.run(targets: all volumes)\n");
            let run = t1.elapsed().as_secs_f64();
            println!("W613|timing_round|{r}|{v}|mesh.run {run:.3}|total {:.3}{}", t0.elapsed().as_secs_f64(), if r == 0 { "|warm-up, not counted" } else { "" });
            if r > 0 {
                times.entry(if v == "on" { "on" } else { "off" }).or_default().push(run);
            }
        }
    }
    for (v, t) in &mut times {
        t.sort_by(f64::total_cmp);
        println!("W613|timing_median|{v}|mesh.run {:.3}|rounds {}|min {:.3}|max {:.3}", t[t.len() / 2], t.len(), t[0], t[t.len() - 1]);
    }
}
