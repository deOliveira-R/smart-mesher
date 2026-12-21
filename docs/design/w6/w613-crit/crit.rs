//! W6-13 CRIT: `mesh.validate` under both criteria on the mini BEAVRS fixture, before and after
//! `mesh.preserve_volume`. Not part of the suite: `run.sh` copies this file and
//! `twist-criterion/twist.rs` into `crates/sm-mesher/tests/it/`. Rows `W613CRIT|...`.

use std::path::PathBuf;

use serde_json::json;
use sm_core::EntityId;
use sm_protocol::{Endpoint, Request};

use crate::beavrs_sweep::{SIZING, lines, mini};
use crate::prism::{imported, script};
use sm_server::Server;

const CYL: &str = "let cyl = all faces - all faces\nfor f in all faces {\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {\n    set cyl = cyl | f\n  }\n}\n";

fn both(s: &mut Server, id: EntityId, label: &str) {
    for (name, arg) in [("default", ""), ("flat", ", criterion: \"flat\""), ("sound", ", criterion: \"sound\"")] {
        let v = script(
            s,
            &format!(
                "let val = mesh.validate(mesh: \"{id}\"{arg})\nprint \"valid\", val.valid, val.total\nprint \"by_code\", val.by_code\nprint \"json\", val\n"
            ),
        );
        let o = v["output"].as_str().unwrap_or_default();
        println!(
            "W613CRIT|{label}|{name}|valid {} | by_code {}",
            lines(o, "valid").next().unwrap_or(""),
            lines(o, "by_code").next().unwrap_or("")
        );
        // The keys the report carries, to show `criterion` and `information` are there only under sound.
        let j = lines(o, "json").next().unwrap_or("");
        println!("W613CRIT|{label}|{name}|has criterion {} | has information {}", j.contains("criterion"), j.contains("information"));
    }
}

#[test]
#[ignore]
fn w613_crit() {
    let deck = std::env::var("W613_DECK").map(PathBuf::from).unwrap_or_else(|_| mini());
    let body = match std::env::var("W613_SCRIPT") {
        Ok(p) => std::fs::read_to_string(p).expect("script"),
        Err(_) => format!("{SIZING}let au = mesh.auto(strategy: \"prism\")\n"),
    };
    let mut s = imported(&deck);
    let v = script(
        &mut s,
        &format!("{body}let pl = mesh.plan(targets: all volumes)\nlet m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\n{CYL}for f in cyl {{\n  print \"cyl\", f\n}}\n"),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().unwrap_or_else(|_| panic!("mesh id"));
    let cyl: Vec<String> = lines(&out, "cyl").map(str::to_owned).collect();
    both(&mut s, id, "before_move");
    s.call(Request::Apply { op: "mesh.preserve_volume".into(), params: json!({"mesh": id.to_string(), "surfaces": cyl}), version: None })
        .unwrap_or_else(|e| panic!("preserve: {e} {}", e.data));
    both(&mut s, id, "after_move");
}
