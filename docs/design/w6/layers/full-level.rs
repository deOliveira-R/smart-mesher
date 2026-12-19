//! W6-11 LAYERS: the full BEAVRS deck with level layers on or off (`W611_LEVEL=on|off`). Copy of the
//! W6-10 harness (`docs/design/w6/w610-beavrs/full.rs`) with the switch, `mesh.level_report`, and the count of
//! slanted wedges. Original header: the full BEAVRS deck (12,043 volumes) on the wedge route with the settings of
//! `profile-beavrs.md` (thickness field k 0.25, tol 3.5e-4, h_max 0.65; 10 cm axial; `prism`;
//! budget 1e8). Not part of the test suite: `full.sh` copies it to
//! `crates/sm-mesher/tests/it/w611full.rs` on the cloud machine. The script text comes from
//! `mk.py` (`W611_SCRIPT`, import lines removed); the deck from `W611_DECK`.
//!
//! Prints rows `W611|<what>|...`: stage seconds, plan status, cells, validity, quality, and per
//! material the CAD volume and the mesh volume (as `mesh.run` leaves it) of the meshed volumes.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use serde_json::{Value, json};
use sm_core::{EntityId, EntityKind};
use sm_layer_api::{MeshLayer, ModelLayer};
use sm_mesh_api::MeshRead;
use sm_protocol::{Endpoint, Request};

use crate::prism::imported;

fn run(s: &mut sm_server::Server, what: &str, text: &str, t0: Instant) -> Option<String> {
    let t = Instant::now();
    let r = s.call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() });
    println!("W611|stage|{what}|{:.1}|{:.1}|{}", t.elapsed().as_secs_f64(), t0.elapsed().as_secs_f64(), mem());
    match r {
        Ok(v) => {
            let out = v["output"].as_str().unwrap_or_default().to_owned();
            for l in out.lines().filter(|l| !l.starts_with("cad ")) {
                println!("W611|out|{what}|{l}");
            }
            Some(out)
        }
        Err(e) => {
            println!("W611|error|{what}|{e}");
            println!("W611|error-data|{what}|{}", e.data.to_string().chars().take(4000).collect::<String>());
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
fn w611_full_beavrs() {
    let dir = PathBuf::from(std::env::var("W611_DECK").expect("W611_DECK"));
    let body = std::fs::read_to_string(std::env::var("W611_SCRIPT").expect("W611_SCRIPT")).expect("script");
    let t0 = Instant::now();
    let mut s = imported(&dir);
    println!("W611|stage|import|{:.1}|{:.1}", t0.elapsed().as_secs_f64(), t0.elapsed().as_secs_f64());

    let level = std::env::var("W611_LEVEL").map(|v| v == "on").unwrap_or(false);
    let layers = if level { "mesh.default_layers(mode: \"level\")\n" } else { "" };
    println!("W611|level|{level}");
    let plan = format!(
        "{layers}{body}let pl = mesh.plan(targets: all volumes)\nprint \"status\", pl.status\nif pl.status == \"will_run\" {{\n  print \"estimated\", pl.estimated_cells\n}}\nfor b in pl.blockers {{\n  print \"blocker\", b\n}}\n"
    );
    let Some(p) = run(&mut s, "setup+plan", &plan, t0) else { return };
    if !p.lines().any(|l| l == "status will_run") {
        println!("W611|stop|plan is not will_run");
        return;
    }
    let mesh_text = "let m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\nlet mi = mesh.info(mesh: m.mesh[0])\nprint \"cells\", mi.cells\nprint \"shapes\", mi.cell_shapes\nprint \"vertices\", mi.vertices\n";
    let Some(m) = run(&mut s, "run+info", mesh_text, t0) else { return };
    let Some(mesh) = m.lines().find_map(|l| l.strip_prefix("mesh ")).map(str::trim).map(str::to_owned) else { return };
    let val = |s: &mut sm_server::Server, tag: &str, mesh: &str| {
        run(s, tag, &format!("let v1 = mesh.validate(mesh: {mesh})\nprint \"valid\", v1.valid, v1.total\nprint \"by_code\", v1.by_code\nprint \"by_owner\", v1.by_owner\nlet v2 = mesh.validate(mesh: {mesh}, planarity: 0.001)\nprint \"loose\", v2.valid, v2.total\nprint \"loose_by_code\", v2.by_code\n"), t0);
    };
    let qual = |s: &mut sm_server::Server, tag: &str, mesh: &str| {
        run(
            s,
            tag,
            &format!("let q = mesh.quality(mesh: {mesh}, profile: \"openfoam\")\nfor mt in q.metrics {{\n  print \"metric\", mt.metric, mt.n_fail, mt.summary.max, mt.summary.min\n}}\n"),
            t0,
        );
    };
    run(
        &mut s,
        "level_report",
        "let lr = mesh.level_report(targets: all volumes)\nprint \"report\", lr.pieces, lr.asking, lr.reached, lr.reached_not_asking, lr.marked_edges, lr.marks, lr.unreached, lr.layers_rule, lr.layers, lr.refined, lr.leveled, lr.rounds, lr.max_gained, lr.min_weight\nprint \"report_distance\", lr.distance\nprint \"report_rounds\", lr.per_round\n",
        t0,
    );
    // Slanted wedges: a cell whose lower corners (by height) are not at one height, or the upper.
    {
        let t = Instant::now();
        let id: EntityId = mesh.parse().expect("mesh id");
        let st = s.workspace().state();
        let m = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
        let co = m.coords();
        let (mut n, mut vols) = (0usize, std::collections::BTreeSet::new());
        for c in 0..m.cell_count() {
            let cx = sm_mesh_api::CellIx::new(c);
            let mut z: Vec<f64> = m.cell_corners(cx).unwrap_or(&[]).iter().map(|v| co.z[v.get()]).collect();
            z.sort_by(f64::total_cmp);
            let h = z.len() / 2;
            let sp = |s: &[f64]| s[s.len() - 1] - s[0];
            if sp(&z[..h]) > 1e-9 || sp(&z[h..]) > 1e-9 {
                n += 1;
                vols.insert(m.cell_class(cx).entity.serial());
            }
        }
        println!("W611|stage|slanted|{:.1}|{:.1}|{}", t.elapsed().as_secs_f64(), t0.elapsed().as_secs_f64(), mem());
        println!("W611|slanted|{n}|volumes {}", vols.len());
    }
    val(&mut s, "validate", &mesh);
    qual(&mut s, "quality", &mesh);
    // Conformity across every interface: the test of beavrs_sweep.rs on the whole mesh.
    {
        let t = Instant::now();
        let id: EntityId = mesh.parse().expect("mesh id");
        let st = s.workspace().state();
        let bad = crate::beavrs_sweep::nonconformal_faces(st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh());
        println!("W611|stage|conformity|{:.1}|{:.1}|{}", t.elapsed().as_secs_f64(), t0.elapsed().as_secs_f64(), mem());
        println!("W611|nonconformal|{}", bad.len());
        for b in bad.iter().take(40) {
            println!("W611|nonconformal-face|{b}");
        }
    }
    // The volume-preserving move on the cylinder faces, as the mini test does.
    run(
        &mut s,
        "preserve_volume",
        &format!(
            "let cyl = all faces - all faces\nfor f in all faces {{\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {{\n    set cyl = cyl | f\n  }}\n}}\nmesh.preserve_volume(mesh: {mesh}, surfaces: cyl)\n"
        ),
        t0,
    );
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
    println!("W611|stage|info|{:.1}|{:.1}", t.elapsed().as_secs_f64(), t0.elapsed().as_secs_f64());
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
    println!("W611|matcols|material|volumes|meshed|cad_all|cad_meshed|mesh_meshed|rel_sum|max_rel_one");
    for (n, (nv, nm, ca, cm, mm, mx)) in &mats {
        println!("W611|mat|{n}|{nv}|{nm}|{ca:.9e}|{cm:.9e}|{mm:.9e}|{:.3e}|{mx:.3e}", if *cm > 0.0 { (mm - cm) / cm } else { 0.0 });
    }
    println!("W611|stage|total|{:.1}|{:.1}", t0.elapsed().as_secs_f64(), t0.elapsed().as_secs_f64());
}
