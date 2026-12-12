//! `mesh.run conform` (W5-TR-CONFORM-B): encroachment protection of the walls of tet meshes.

use serde_json::{Value, json};
use sm_core::{EntityId, EntityKind};
use sm_layer_api::MeshLayer;
use sm_mesh_api::{MeshEntityKind, MeshRead};
use sm_protocol::{Endpoint, Request, RpcError};
use sm_server::{Server, standard_with};

fn server() -> Server {
    Server::new(standard_with(Some("tester".into()), Some("2026-12-09T00:00:00Z".into()))).expect("server")
}

fn script(s: &mut Server, text: &str) -> Result<Value, RpcError> {
    s.call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() })
}

/// Single cylinder (r = 1, h = 2), curvature sizing, tet scheme with Delaunay restoration.
fn cylinder(h_max: f64) -> Server {
    let mut s = server();
    script(
        &mut s,
        &format!(
            "let c = model.create_cylinder(height: 2.0, radius: 1.0)\n\
             mesh.default_size(function: \"curvature\", params: {{tol: 0.02, h_max: {h_max}}})\n\
             mesh.scheme(targets: all volumes, scheme: \"tetmesh\", params: {{delaunay: \"restore\"}})\n"
        ),
    )
    .unwrap_or_else(|e| panic!("setup: {e}"));
    s
}

/// `mesh.run` with `conform`; the response.
fn run(s: &mut Server, conform: Option<Value>) -> Value {
    let mut params = json!({"targets": ["TopoVolume#1"]});
    if let Some(c) = conform {
        params["conform"] = c;
    }
    s.call(Request::Apply { op: "mesh.run".into(), params, version: None }).unwrap_or_else(|e| panic!("mesh.run: {e}"))
}

fn with_mesh<T>(s: &Server, id: &str, f: impl FnOnce(&dyn MeshRead) -> T) -> T {
    let st = s.workspace().state();
    let meshes = st.layer::<MeshLayer>().expect("meshes");
    f(meshes.get(id.parse::<EntityId>().expect("id")).expect("mesh").mesh())
}

/// `(cells, nodes, encroached, by interior node)` of a mesh.
fn stats(s: &Server, id: &str) -> (usize, usize, usize, usize) {
    with_mesh(s, id, |m| {
        let e = sm_poly::encroached_wall_triangles(m);
        let inner = e.iter().filter(|(_, v)| m.vertex_class(*v).entity.kind() == EntityKind::TopoVolume).count();
        (m.count(MeshEntityKind::Cell), m.count(MeshEntityKind::Vertex), e.len(), inner)
    })
}

fn meshes_hash(s: &Server) -> String {
    format!("{:?}", s.workspace().state().layer_hash("meshes").expect("meshes layer"))
}

/// The report of the `mesh.run.conform_residual` warning of a response, if the run left encroachers.
fn residual(r: &Value) -> Option<Value> {
    let d = r["delta"]["diagnostics"].as_array()?;
    let w = d.iter().find(|x| x["code"] == "mesh.run.conform_residual")?;
    serde_json::from_str(w["message"].as_str()?).ok()
}

#[test]
fn option_off_and_measure_only_are_byte_identical() {
    let mut a = cylinder(0.6);
    run(&mut a, None);
    let mut b = cylinder(0.6);
    run(&mut b, Some(json!({"protect": false})));
    assert_eq!(meshes_hash(&a), meshes_hash(&b));
    // Canonical params of an op without the option carry no `conform` key.
    let op = sm_mesher::MeshRun { targets: vec!["TopoVolume#1".parse().expect("id")], conform: None };
    assert_eq!(serde_json::to_value(&op).expect("json"), json!({"targets": ["TopoVolume#1"]}));
}

#[test]
fn protection_is_deterministic_never_worse_and_reported_truthfully() {
    let mut a = cylinder(0.6);
    run(&mut a, None);
    let before = stats(&a, "Mesh#1");
    let (mut b, mut c) = (cylinder(0.6), cylinder(0.6));
    let r1 = run(&mut b, Some(json!({})));
    let r2 = run(&mut c, Some(json!({})));
    assert_eq!(meshes_hash(&b), meshes_hash(&c));
    let after = stats(&b, "Mesh#1");
    assert!(after.2 <= before.2, "{before:?} -> {after:?}");
    // The report agrees with an independent measurement of the stored mesh.
    let rep = residual(&r1).expect("the cylinder keeps encroachers");
    assert_eq!(rep["encroached_before"], before.2);
    assert_eq!(rep["encroached_after"], after.2);
    assert_eq!(rep["rounds"][0]["cells"], before.0);
    assert_eq!(residual(&r1), residual(&r2));
}

/// Acceptance 4: every wall node of the protected mesh lies on the cylinder or its caps.
#[test]
fn protected_wall_nodes_lie_on_the_model_faces() {
    let mut s = cylinder(0.6);
    run(&mut s, Some(json!({})));
    with_mesh(&s, "Mesh#1", |m| {
        let c = m.coords();
        let mut wall = 0;
        for v in 0..m.vertex_count() {
            if m.vertex_class(sm_mesh_api::VertexIx::new(v)).entity.kind() == EntityKind::TopoVolume {
                continue;
            }
            wall += 1;
            let p = c.get(v);
            let r = p.x.hypot(p.y);
            let on_side = (r - 1.0).abs() < 1e-9;
            let on_cap = (p.z.abs() - 1.0).abs() < 1e-9 && r < 1.0 + 1e-9;
            assert!(on_side || on_cap, "wall node {v} at {p:?} (r = {r})");
        }
        assert!(wall > 0);
    });
}

/// Known limit (the CONFORM-C contingency): the encroachers of the single cylinder are interior
/// nodes, which surface refinement does not remove, so acceptance 1 (zero encroached) is not met.
/// When CONFORM-C lands this test turns into the positive acceptance.
#[test]
fn known_limit_cylinder_keeps_interior_encroachers() {
    for h in [0.6, 0.3] {
        let mut s = cylinder(h);
        let r = run(&mut s, Some(json!({})));
        let rep = residual(&r).expect("residual warning");
        let last = rep["rounds"].as_array().expect("rounds").last().expect("round").clone();
        assert!(last["encroached_by_interior_node"].as_u64().unwrap_or(0) > 0, "{rep}");
        assert!(stats(&s, "Mesh#1").3 > 0);
        assert_eq!(rep["stop"], "max_rounds");
    }
}

/// Measurement, not asserted: the numbers of the report (run with `--nocapture`).
#[test]
fn measurement_of_the_cylinder() {
    for h in [0.6, 0.3] {
        for conform in [None, Some(json!({}))] {
            let mut s = cylinder(h);
            run(&mut s, conform.clone());
            let st = stats(&s, "Mesh#1");
            let el = with_mesh(&s, "Mesh#1", sm_poly::dual_eligibility);
            let dual = s.call(Request::Apply {
                op: "mesh.to_poly".into(),
                params: json!({"mesh": "Mesh#1", "dual": "circumcentric", "keep_source": true}),
                version: None,
            });
            eprintln!(
                "h_max {h} conform {} (cells, nodes, encroached, by interior) {st:?} eligibility {el:?} circumcentric dual {}",
                conform.is_some(),
                dual.as_ref().map_or_else(|e| e.to_string().chars().take(160).collect(), |_| "ok".to_owned())
            );
        }
    }
}

/// The OpenMC `pin` deck as B-rep (fuel r 0.4, void gap to 0.42, clad to 0.46, water in a 1.26
/// square, z in [-2, 2]), sized as `tools/w4_poly.smesh`.
const PIN: &str = "let br = model.create_brick(x: 1.26, y: 1.26, z: 4.0)\n\
    let fu = model.create_cylinder(height: 4.0, radius: 0.4)\n\
    let g1 = model.create_cylinder(height: 4.0, radius: 0.42)\n\
    let g2 = model.create_cylinder(height: 4.0, radius: 0.4)\n\
    let c1 = model.create_cylinder(height: 4.0, radius: 0.46)\n\
    let c2 = model.create_cylinder(height: 4.0, radius: 0.42)\n\
    let w2 = model.create_cylinder(height: 4.0, radius: 0.46)\n\
    let gap = model.subtract(targets: g1.body, tools: g2.body)\n\
    let clad = model.subtract(targets: c1.body, tools: c2.body)\n\
    let wat = model.subtract(targets: br.body, tools: w2.body)\n\
    model.imprint(bodies: all bodies)\n\
    model.merge()\n\
    for e in all edges {\n\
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
    mesh.default_size(function: \"curvature\", params: {tol: 0.0025, h_max: 2.0})\n\
    mesh.auto(strategy: \"tet\")\n";

/// Measurement, not asserted (`--ignored --nocapture`): the pin deck of the W4 milestone with
/// `conform`, four regions. The circle edges keep their user intervals, so the loop cannot
/// refine them.
#[test]
#[ignore = "measurement (about a minute)"]
fn measurement_of_the_pin_deck() {
    for conform in [None, Some(json!({"max_rounds": 3}))] {
        let mut s = server();
        script(&mut s, PIN).unwrap_or_else(|e| panic!("pin: {e}"));
        let c = conform.as_ref().map_or(String::new(), |_| ", conform: {max_rounds: 3}".to_owned());
        let t = std::time::Instant::now();
        let r = script(&mut s, &format!("mesh.run(targets: all volumes{c})\n")).unwrap_or_else(|e| panic!("mesh.run: {e}"));
        let _ = &r;
        let st = stats(&s, "Mesh#1");
        let el = with_mesh(&s, "Mesh#1", sm_poly::dual_eligibility);
        eprintln!("conform {conform:?}: {:?}s (cells, nodes, encroached, by interior) {st:?}\n  {el:?}", t.elapsed().as_secs());
    }
}

#[test]
fn refusals_are_typed() {
    let mut s = cylinder(0.6);
    let e = s
        .call(Request::Apply {
            op: "mesh.run".into(),
            params: json!({"targets": ["TopoVolume#1"], "conform": {"max_rounds": 21}}),
            version: None,
        })
        .expect_err("max_rounds");
    assert!(e.to_string().contains("max_rounds"), "{e}");
    let e = s
        .call(Request::Apply {
            op: "mesh.run".into(),
            params: json!({"targets": ["TopoVolume#1"], "conform": {"rounds": 3}}),
            version: None,
        })
        .expect_err("unknown field");
    assert!(e.to_string().contains("rounds"), "{e}");
}
