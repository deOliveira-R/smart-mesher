//! W5-INT-MEASURE harness (scratch, not part of any crate): copied to
//! `crates/sm-mesher/tests/measure_tmp.rs` to run, removed afterwards.
//! `MEASURE_VARIANT` = m4 | u02 | c<size*100> (c08, c04, c02), `MEASURE_CONFORM` = none | measure | protect | protect3.
//! `MEASURE_DUAL=1` also tries `mesh.to_poly circumcentric`.
//! Run: `cargo test -p sm-mesher --test measure_tmp -- --ignored --nocapture` (test profile).

use serde_json::{Value, json};
use sm_core::EntityKind;
use sm_layer_api::MeshLayer;
use sm_mesh_api::{MeshEntityKind, MeshRead};
use sm_protocol::{Endpoint, Request};
use sm_server::{Server, standard_with};
use std::collections::BTreeSet;

fn script(s: &mut Server, text: &str) -> Result<Value, sm_protocol::RpcError> {
    s.call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() })
}

/// The pin deck through `model.import_openmc` (as `tools/w4_poly.smesh`), then the sizing of the
/// variant. `m4` is the milestone's sizing verbatim. `u02`: uniform 0.02 on every volume (the
/// scout's timeout case). `c<k>`: size k on the fuel, void and clad volumes (the three cylinders),
/// 0.15 on the water, no hand intervals (so the CONFORM point field can reach every edge).
fn deck(variant: &str, dir: &str) -> String {
    let head = format!(
        "let gs = session.stage(\"{dir}/geometry.xml\")\n\
         let ms = session.stage(\"{dir}/materials.xml\")\n\
         let imp = model.import_openmc(geometry: {{sha256: gs.sha256}}, materials: {{sha256: ms.sha256}})\n"
    );
    let sizing = match variant {
        "m4" => "for e in all edges {\n\
          let me = model.measure(entity: e)\n\
          let dx = me.bbox.hi[0] - me.bbox.lo[0]\n\
          let dy = me.bbox.hi[1] - me.bbox.lo[1]\n\
          let dz = me.bbox.hi[2] - me.bbox.lo[2]\n\
          if me.length > ((dx * dx + dy * dy + dz * dz) ** 0.5) * 1.000001 {\n\
            mesh.intervals(targets: e, count: if me.length < 1.0 { 6 } else { 30 })\n\
          } else if me.length < 2.0 {\n\
            mesh.intervals(targets: e, count: 7)\n\
          } else {\n\
            mesh.intervals(targets: e, count: 14)\n\
          }\n\
        }\n\
        mesh.size(targets: all volumes, size: 2.0)\n\
        mesh.default_size(function: \"curvature\", params: {tol: 0.0025, h_max: 2.0})\n"
            .to_owned(),
        "u02" => "mesh.size(targets: all volumes, size: 0.02)\n".to_owned(),
        v if v.starts_with('c') => {
            let k: f64 = v[1..].parse::<f64>().expect("c<k>") / 100.0;
            format!(
                "mesh.size(targets: all volumes, size: 0.15)\n\
                 for v in all volumes {{\n\
                   let mv = model.measure(entity: v)\n\
                   if mv.volume < 3.0 {{ mesh.size(targets: v, size: {k}) }}\n\
                 }}\n"
            )
        }
        v => panic!("variant {v}"),
    };
    // MEASURE_RESTORE=restore|protect: CONFORM-A Delaunay restoration / CONFORM-C interior-point
    // protection plus restoration, as `delaunay` params of the tet scheme.
    let restore = match std::env::var("MEASURE_RESTORE") {
        Ok(m) => format!("mesh.scheme(targets: all volumes, scheme: \"tetmesh\", params: {{delaunay: \"{m}\"}})\n"),
        Err(_) => String::new(),
    };
    format!("{head}{sizing}{restore}mesh.auto(strategy: \"tet\")\n")
}

#[test]
#[ignore = "measurement"]
fn measure_pin() {
    let variant = std::env::var("MEASURE_VARIANT").unwrap_or("m4".into());
    let conform = std::env::var("MEASURE_CONFORM").unwrap_or("none".into());
    let mut s = Server::new(standard_with(Some("tester".into()), Some("2026-12-09T00:00:00Z".into()))).expect("server");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../sm-csgio/tests/fixtures/openmc/pin").canonicalize().expect("deck dir");
    script(&mut s, &deck(&variant, &dir.to_string_lossy())).unwrap_or_else(|e| panic!("deck: {e}"));
    let c = match conform.as_str() {
        "none" => String::new(),
        "measure" => ", conform: {protect: false}".to_owned(),
        "protect" => ", conform: {}".to_owned(),
        "protect3" => ", conform: {max_rounds: 3}".to_owned(),
        c => panic!("conform {c}"),
    };
    let t = std::time::Instant::now();
    let r = script(&mut s, &format!("mesh.run(targets: all volumes{c})\n")).unwrap_or_else(|e| panic!("mesh.run: {e}"));
    let secs = t.elapsed().as_secs_f64();
    fn walk(v: &Value) {
        match v {
            Value::Object(o) => {
                if o.get("code").and_then(|c| c.as_str()).is_some_and(|c| c.starts_with("mesh.run.conform")) {
                    println!("DIAG {} {}", o["code"], o["message"]);
                }
                o.values().for_each(walk);
            }
            Value::Array(a) => a.iter().for_each(walk),
            _ => {}
        }
    }
    walk(&r);
    let st = s.workspace().state();
    let meshes = st.layer::<MeshLayer>().expect("meshes");
    let id = "Mesh#1".parse().expect("id");
    let m = meshes.get(id).expect("mesh").mesh();
    println!(
        "RESULT variant={variant} conform={conform} mesh_run_secs={secs:.1} cells={} nodes={}",
        m.count(MeshEntityKind::Cell),
        m.count(MeshEntityKind::Vertex)
    );
    let el = sm_poly::dual_eligibility(m);
    println!("ELIG {el:?}");
    let enc = sm_poly::encroached_wall_triangles(m);
    let refl = sm_poly::reflex_wall_edges(m, 185.0);
    let rv: BTreeSet<usize> = refl.iter().flat_map(|r| r.edge.map(|v| v.get())).collect();
    let (mut interior, mut near_reflex, mut iface, mut by_wall, mut by_wall_far) = (0, 0, 0, 0, 0);
    for (f, v) in &enc {
        let wall_node = m.vertex_class(*v).entity.kind() != EntityKind::TopoVolume;
        if !wall_node {
            interior += 1;
        } else {
            by_wall += 1;
        }
        let touches = m.face_vertices(*f).iter().any(|x| rv.contains(&x.get()));
        if touches {
            near_reflex += 1;
        } else if wall_node {
            by_wall_far += 1;
        }
        if m.face_cells(*f).1.is_some() {
            iface += 1;
        }
    }
    println!(
        "RESID encroached={} by_interior_node={interior} by_wall_node={by_wall} face_touches_reflex_edge_vertex={near_reflex} wall_node_encroacher_not_reflex={by_wall_far} on_interface_faces={iface} reflex_pairs={} reflex_vertices={}",
        enc.len(),
        refl.len(),
        rv.len()
    );
    drop(st);
    if std::env::var("MEASURE_DUAL").is_ok() {
        let t = std::time::Instant::now();
        let d = s.call(Request::Apply { op: "mesh.to_poly".into(), params: json!({"mesh": "Mesh#1", "dual": "circumcentric"}), version: None });
        println!(
            "DUAL circumcentric secs={:.1} {}",
            t.elapsed().as_secs_f64(),
            match d {
                Ok(_) => "ok".to_owned(),
                Err(e) => format!("refused: {e}"),
            }
        );
    }
}
