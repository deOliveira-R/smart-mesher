//! W6-11 ESTIMATE: per-volume and per-face estimate against what the mesh has. Not part of the
//! suite: `measure.sh` copies it to `crates/sm-mesher/tests/it/w611measure.rs` on the cloud machine.
//! The estimator prints `ESTV|volume|estimate` and `ESTF|...` rows on stderr when `SM_EST_TRACE`
//! is set (the instrumentation patch); this test prints the generated side.
//!
//! Rows: `W611|stage|...`, `W611|status|...`, `W611|estimated|N`, `W611|cells|N`,
//! `W611|vol|<id>|<cells>`, `W611|face|<topo face id>|<tris>|<quads>` (mesh faces of a topology
//! face, counted once per boundary or interior mesh face of the face).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use sm_core::{EntityId, EntityKind};
use sm_protocol::Endpoint;
use sm_layer_api::MeshLayer;
use sm_mesh_api::{CellIx, FaceIx, MeshEntityKind, MeshRead};

use crate::prism::imported;

#[test]
#[ignore]
fn w611_measure() {
    let dir = PathBuf::from(std::env::var("W611_DECK").expect("W611_DECK"));
    let body = std::fs::read_to_string(std::env::var("W611_SCRIPT").expect("W611_SCRIPT")).expect("script");
    let t0 = Instant::now();
    let mut s = imported(&dir);
    let plan = format!("{body}let pl = mesh.plan(targets: all volumes)\nprint \"status\", pl.status\nprint \"estimated\", pl.estimated_cells\n");
    let r = s.call(sm_protocol::Request::ScriptRun { text: plan, path: None, includes: Default::default() }).expect("plan");
    for l in r["output"].as_str().unwrap_or_default().lines().filter(|l| !l.starts_with("cad ")) {
        println!("W611|plan|{l}");
    }
    println!("W611|stage|plan|{:.1}", t0.elapsed().as_secs_f64());
    if std::env::var_os("W611_PLAN_ONLY").is_some() {
        return;
    }
    let r = s
        .call(sm_protocol::Request::ScriptRun {
            text: "let m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\nlet mi = mesh.info(mesh: m.mesh[0])\nprint \"cells\", mi.cells\n".into(),
            path: None,
            includes: Default::default(),
        })
        .expect("run");
    let out = r["output"].as_str().unwrap_or_default().to_owned();
    println!("W611|stage|run|{:.1}", t0.elapsed().as_secs_f64());
    for l in out.lines() {
        println!("W611|out|{l}");
    }
    let id: EntityId = out.lines().find_map(|l| l.strip_prefix("mesh ")).expect("mesh id").trim().parse().expect("id");
    let st = s.workspace().state();
    let m: &dyn MeshRead = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
    let mut vol: BTreeMap<EntityId, u64> = BTreeMap::new();
    for c in 0..m.count(MeshEntityKind::Cell) {
        *vol.entry(m.cell_class(CellIx::new(c)).entity).or_default() += 1;
    }
    for (v, n) in &vol {
        if v.kind() == EntityKind::TopoVolume {
            println!("W611|vol|{v}|{n}");
        }
    }
    let mut face: BTreeMap<EntityId, (u64, u64)> = BTreeMap::new();
    for f in 0..m.count(MeshEntityKind::Face) {
        let fx = FaceIx::new(f);
        let on = m.face_class(fx).entity;
        if on.kind() != EntityKind::TopoFace {
            continue;
        }
        let e = face.entry(on).or_default();
        if m.face_vertices(fx).len() == 3 {
            e.0 += 1;
        } else {
            e.1 += 1;
        }
    }
    for (f, (t, q)) in &face {
        println!("W611|face|{f}|{t}|{q}");
    }
    println!("W611|stage|total|{:.1}", t0.elapsed().as_secs_f64());
}
