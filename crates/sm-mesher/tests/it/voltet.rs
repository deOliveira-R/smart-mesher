//! `mesh.preserve_volume method: "radial"` (W5-TR-VOLTET): analytic region volumes on tet meshes of
//! coaxial cylinders and spheres, the skip rule on exact meshes, refusals, determinism.

use std::f64::consts::PI;

use serde_json::{Value, json};
use sm_core::EntityId;
use sm_layer_api::{MeshLayer, ModelLayer};
use sm_math::{Point3, Sign, orient3d};
use sm_mesh_api::{CellIx, MeshEntityKind, MeshRead, cell_volume};
use sm_mesher::{MeshPreserveVolume, RadialReport, radial_report};
use sm_protocol::{Endpoint, Request, RpcError};
use sm_server::{Server, standard_with};
use sm_topo_api::Dim;

fn server() -> Server {
    Server::new(standard_with(Some("tester".into()), Some("2026-12-08T00:00:00Z".into()))).expect("server")
}

fn script(s: &mut Server, text: &str) -> Result<Value, RpcError> {
    s.call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() })
}

fn apply(s: &mut Server, params: Value) -> Result<Value, RpcError> {
    s.call(Request::Apply { op: "mesh.preserve_volume".into(), params, version: None })
}

fn query(s: &mut Server, name: &str) -> Value {
    s.call(Request::Query { name: name.into(), input: json!({"mesh": "Mesh#1"}), at: None }).expect(name)
}

fn radial(s: &mut Server, faces: &[String]) -> Result<Value, RpcError> {
    apply(s, json!({"mesh": "Mesh#1", "surfaces": faces, "method": "radial"}))
}

/// Non-planar faces (cylinders, spheres, cones), ascending.
fn curved_faces(s: &Server) -> Vec<String> {
    let st = s.workspace().state();
    let t = st.layer::<ModelLayer>().expect("model").topo();
    t.cells(Dim::Face).iter().copied().filter(|&f| t.face_plane(f, 1e-9).ok().flatten().is_none()).map(|f| f.to_string()).collect()
}

/// `(model volume, relative deficit)` per region, and the total relative deficit.
fn deficits(s: &mut Server) -> (Vec<(f64, f64)>, f64) {
    let v = query(s, "mesh.volume_check");
    let per = v["regions"]
        .as_array()
        .expect("regions")
        .iter()
        .map(|r| (r["model_volume"].as_f64().expect("model"), r["relative_deficit"].as_f64().expect("deficit")))
        .collect();
    (per, v["total_deficit"].as_f64().expect("td") / v["total_model_volume"].as_f64().expect("tm"))
}

fn with_mesh<T>(s: &Server, f: impl FnOnce(&dyn MeshRead) -> T) -> T {
    let st = s.workspace().state();
    let meshes = st.layer::<MeshLayer>().expect("meshes");
    f(meshes.get("Mesh#1".parse::<EntityId>().expect("id")).expect("mesh").mesh())
}

/// Dry-run report of the op on `Mesh#1`.
fn dry(s: &Server, faces: &[String]) -> RadialReport {
    let st = s.workspace().state();
    let t = st.layer::<ModelLayer>().expect("model").topo();
    let ids: Vec<EntityId> = faces.iter().map(|f| f.parse().expect("face")).collect();
    with_mesh(s, |m| radial_report(m, t, &ids).expect("report"))
}

/// The OpenMC `pin` deck as B-rep: fuel r 0.4, void gap to 0.42, clad to 0.46, water in a 1.26 square, z in [-2, 2].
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
    model.merge()\n";

/// Intervals as in `tools/w4_poly.smesh`: 6 + 30 on every circle (the seam splits it), 7 on the
/// square, 14 on the verticals; curvature sizing as the milestone.
const PIN_SIZING: &str = "for e in all edges {\n\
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
    mesh.default_size(function: \"curvature\", params: {tol: 0.0025, h_max: 2.0})\n";

fn pin_tet() -> Server {
    let mut s = server();
    script(&mut s, PIN).unwrap_or_else(|e| panic!("pin: {e}"));
    script(&mut s, PIN_SIZING).unwrap_or_else(|e| panic!("sizing: {e}"));
    script(&mut s, "mesh.auto(strategy: \"tet\")\nlet m = mesh.run(targets: all volumes)\n").unwrap_or_else(|e| panic!("mesh: {e}"));
    s
}

/// Cylinder radii of the pin deck, ascending, and its height.
const RADII: [f64; 3] = [0.4, 0.42, 0.46];
const HEIGHT: f64 = 4.0;

/// Closed-form model volumes of the four regions: fuel, gap, clad, water.
fn pin_volumes() -> [f64; 4] {
    let c = |r: f64| PI * r * r * HEIGHT;
    [c(0.4), c(0.42) - c(0.4), c(0.46) - c(0.42), 1.26 * 1.26 * HEIGHT - c(0.46)]
}

/// Radii about the z axis of all nodes within 1 percent of `r` (the cylinders are 5 percent apart).
fn radii_near(s: &Server, r: f64) -> Vec<f64> {
    with_mesh(s, |m| {
        (0..m.count(MeshEntityKind::Vertex))
            .map(|v| {
                let p = m.point(v);
                p.x.hypot(p.y)
            })
            .filter(|rho| (rho - r).abs() < 0.01 * r)
            .collect()
    })
}

fn stat(s: &mut Server, metric: &str, which: &str) -> f64 {
    let q = query(s, "mesh.quality");
    let m = q["metrics"].as_array().expect("metrics").iter().find(|m| m["metric"] == metric).unwrap_or_else(|| panic!("{metric} in {q}"));
    m["summary"][which].as_f64().expect("stat")
}

fn min_cell_volume(s: &Server) -> f64 {
    with_mesh(s, |m| (0..m.count(MeshEntityKind::Cell)).map(|c| cell_volume(m, CellIx::new(c))).fold(f64::MAX, f64::min))
}

#[test]
fn the_pin_deck_tet_mesh_holds_every_region_volume_to_1e_12() {
    let mut s = pin_tet();
    let (before, total_before) = deficits(&mut s);
    let want = pin_volumes();
    assert_eq!(before.len(), 4);
    for (mv, _) in &before {
        assert!(want.iter().any(|w| (mv / w - 1.0).abs() < 1e-12), "model volume {mv} is not one of {want:?}");
    }
    // The faceted tets miss by up to 0.7 percent.
    assert!(before.iter().any(|(_, d)| d.abs() > 1e-3), "{before:?}");
    assert!(total_before.abs() < 1e-15, "{total_before}");
    let cells = query(&mut s, "mesh.info")["cells"].as_u64().expect("cells");
    let (sj0, no0) = (stat(&mut s, "scaled_jacobian", "min"), stat(&mut s, "non_orthogonality", "max"));
    let faces = curved_faces(&s);
    assert_eq!(faces.len(), 3, "one cylinder face per radius: {faces:?}");

    // Independent f_k: cumulative mesh volumes from `mesh.volume_check` before the op.
    let vc = query(&mut s, "mesh.volume_check");
    let mesh_of = |w: f64| {
        let r = vc["regions"].as_array().expect("regions").iter().find(|r| (r["model_volume"].as_f64().expect("m") / w - 1.0).abs() < 1e-9);
        r.expect("region")["mesh_volume"].as_f64().expect("mesh volume")
    };
    let f_indep: Vec<f64> =
        (0..3).map(|k| (want[..=k].iter().sum::<f64>() / (0..=k).map(|j| mesh_of(want[j])).sum::<f64>()).sqrt()).collect();

    // Dry run first: f_k = sqrt(T_k / C_k) and the shift below 0.5 percent of the radius.
    let rep = dry(&s, &faces);
    assert_eq!(rep.skipped_shells, 0);
    for (k, sh) in rep.shells.iter().enumerate() {
        assert!((sh.radius - RADII[k]).abs() < 1e-12);
        let cum: f64 = want[..=k].iter().sum();
        assert!((sh.model_volume / cum - 1.0).abs() < 1e-12, "{} vs {cum}", sh.model_volume);
        assert!((sh.scale - f_indep[k]).abs() < 1e-14, "f_{k}: {} vs {}", sh.scale, f_indep[k]);
        assert!(sh.shift_rel > 0.0 && sh.shift_rel < 0.005, "shift {}", sh.shift_rel);
    }

    radial(&mut s, &faces).expect("radial");
    let (after, total_after) = deficits(&mut s);
    for (mv, d) in &after {
        assert!(d.abs() < 1e-12, "region of model volume {mv}: relative deficit {d}");
    }
    assert!(total_after.abs() < 1e-12, "{total_after}");
    assert_eq!(query(&mut s, "mesh.info")["cells"].as_u64().expect("cells"), cells, "no cell added or removed");

    // Every node of cylinder k sits at radius f_k r_k, to 1e-14.
    for (k, sh) in rep.shells.iter().enumerate() {
        let target = sh.scale * RADII[k];
        let on: Vec<f64> = radii_near(&s, RADII[k]).into_iter().filter(|rho| (rho / target - 1.0).abs() < 1e-9).collect();
        assert_eq!(on.len(), sh.nodes, "shell {k}: every shell node is at f r");
        for rho in &on {
            assert!((rho / target - 1.0).abs() < 1e-14, "shell {k}: radius {rho} vs {target}");
        }
    }
    // No tet inverted, mesh still valid, quality change reported (printed).
    assert!(min_cell_volume(&s) > 0.0);
    let val = query(&mut s, "mesh.validate");
    assert_eq!(val["total"], 0, "{val}");
    let (sj1, no1) = (stat(&mut s, "scaled_jacobian", "min"), stat(&mut s, "non_orthogonality", "max"));
    eprintln!("VOLTET pin: {cells} tets; scaled_jacobian min {sj0:.4} -> {sj1:.4}; non_orthogonality max {no0:.2} -> {no1:.2} deg");
    eprintln!("VOLTET pin: scales {:?}", rep.shells.iter().map(|x| x.scale).collect::<Vec<_>>());
    assert!(sj1 > 0.0 && sj1 > 0.9 * sj0, "quality floor: {sj0} -> {sj1}");

    // Idempotent: the second application finds every shell exact and writes nothing.
    let g = query(&mut s, "mesh.info")["geometry_hash"].clone();
    let rep2 = dry(&s, &faces);
    assert_eq!(rep2.skipped_shells, 3, "{rep2:?}");
    radial(&mut s, &faces).expect("again");
    assert_eq!(query(&mut s, "mesh.info")["geometry_hash"], g);
}

fn set_intervals(s: &mut Server, edge: &str, n: u32) {
    s.call(Request::Apply { op: "mesh.intervals".into(), params: json!({"targets": [edge], "count": n}), version: None })
        .expect("intervals");
}

#[test]
fn a_swept_hex_pin_after_volfit_is_left_untouched() {
    use sm_scheme_api::geom::{edge_length, edge_point};
    let mut s = server();
    script(
        &mut s,
        "let fu = model.create_cylinder(height: 1.0, radius: 0.5)\n\
         model.subdivide_pin(volumes: fu.volume, axis: [0.0, 0.0, 1.0], center: [0.0, 0.0, 0.0], rings: {count: 3}, sectors: {count: 4})\n",
    )
    .expect("pin");
    // 16 intervals per circle (one per 22.5 degrees).
    let circles: Vec<(String, u32)> = {
        let st = s.workspace().state();
        let t = st.layer::<ModelLayer>().expect("model").topo();
        t.cells(Dim::Edge)
            .iter()
            .copied()
            .filter(|&e| sm_scheme_api::geom::edge_curve(t, e).is_ok_and(|(c, _)| c.domain().period.is_some()))
            .map(|e| {
                let p = edge_point(t, e, 0.5).expect("p");
                let a = edge_length(t, e).expect("len") / p.x.hypot(p.y).max(1e-300);
                (e.to_string(), ((a / (2.0 * PI / 16.0)).round() as u32).max(1))
            })
            .collect()
    };
    for (e, n) in &circles {
        set_intervals(&mut s, e, *n);
    }
    script(
        &mut s,
        "mesh.size(targets: all volumes, size: 0.2)\nmesh.auto(strategy: \"hex_only\")\nlet m = mesh.run(targets: all volumes)\n",
    )
    .expect("mesh");
    let faces = curved_faces(&s);
    // The linear hex mesh under-fills the rings: radial alone would move every shell.
    let rep = dry(&s, &faces);
    assert!(rep.shells.iter().all(|x| !x.skipped && x.shift_rel > 0.0), "{rep:?}");
    // VOLFIT (equal-area circle nodes), then radial: every shell is already exact.
    apply(&mut s, json!({"mesh": "Mesh#1", "surfaces": faces})).expect("volfit");
    let rep = dry(&s, &faces);
    assert_eq!(rep.shells.len(), 3, "{rep:?}");
    assert_eq!(rep.skipped_shells, rep.shells.len(), "{rep:?}");
    let g = query(&mut s, "mesh.info")["geometry_hash"].clone();
    radial(&mut s, &faces).expect("radial after volfit");
    assert_eq!(query(&mut s, "mesh.info")["geometry_hash"], g, "the swept hex pin keeps its hash");
}

#[test]
fn the_unit_sphere_tet_mesh_holds_4_pi_over_3() {
    let mut s = server();
    script(
        &mut s,
        "let sp = model.create_sphere(radius: 1.0)\nmesh.size(targets: all volumes, size: 0.3)\nmesh.auto(strategy: \"tet\")\nlet m = mesh.run(targets: all volumes)\n",
    )
    .unwrap_or_else(|e| panic!("sphere: {e}"));
    let exact = 4.0 * PI / 3.0;
    let (before, _) = deficits(&mut s);
    assert!(before[0].1 > 1e-3, "the faceted sphere is below 4 pi / 3: {before:?}");
    let faces = curved_faces(&s);
    assert_eq!(faces.len(), 1);
    let rep = dry(&s, &faces);
    let f = rep.shells[0].scale;
    assert!((f - (rep.shells[0].model_volume / rep.shells[0].mesh_volume).cbrt()).abs() < 1e-12);
    radial(&mut s, &faces).expect("radial");
    let v = query(&mut s, "mesh.volume_check");
    let mv = v["regions"][0]["mesh_volume"].as_f64().expect("mesh volume");
    assert!((mv / exact - 1.0).abs() < 1e-12, "{mv} vs {exact}");
    eprintln!("VOLTET sphere: {} tets, scale {f:.6}, volume {mv} vs {exact}", query(&mut s, "mesh.info")["cells"]);
    assert!(min_cell_volume(&s) > 0.0);
    // Every surface node is on the sphere of radius f.
    with_mesh(&s, |m| {
        let mut on = 0;
        for v in 0..m.count(MeshEntityKind::Vertex) {
            let p = m.point(v);
            let r = (p.x * p.x + p.y * p.y + p.z * p.z).sqrt();
            if (r - f).abs() < 1e-9 {
                on += 1;
                assert!((r / f - 1.0).abs() < 1e-14, "node {v}: radius {r} vs {f}");
            }
        }
        assert_eq!(on, rep.shells[0].nodes, "every shell node is at f");
    });
}

#[test]
fn refusals_name_the_face_and_leave_the_state_alone() {
    let mut s = server();
    script(
        &mut s,
        "let br = model.create_brick(x: 4.0, y: 4.0, z: 4.0)\n\
         mesh.size(targets: br.volume, size: 1.5)\n\
         mesh.auto(strategy: \"tet\")\n\
         let m = mesh.run(targets: br.volume)\n\
         let cn = model.create_frustum(height: 1.0, radius: 0.5, top: 0.2)\n\
         let c1 = model.create_cylinder(height: 1.0, radius: 0.3)\n\
         model.move(entities: [c1.body], delta: [1.0, 0.0, 0.0])\n\
         let c0 = model.create_cylinder(height: 1.0, radius: 0.2)\n",
    )
    .unwrap_or_else(|e| panic!("model: {e}"));
    let faces = curved_faces(&s);
    assert_eq!(faces.len(), 3, "cone, two cylinders: {faces:?}");
    let h0 = s.workspace().state_hash();
    let text = |r: Result<Value, RpcError>| r.expect_err("must refuse").to_string();
    // A cone face is refused by name.
    let cone = text(radial(&mut s, &faces[..1]));
    assert!(cone.contains(&faces[0]) && cone.contains("cone"), "{cone}");
    // Two cylinders on different axes are not coaxial.
    let apart = text(radial(&mut s, &faces[1..]));
    assert!(apart.contains("not coaxial"), "{apart}");
    // A planar face is not a shell.
    let planar = {
        let st = s.workspace().state();
        let t = st.layer::<ModelLayer>().expect("model").topo();
        t.cells(Dim::Face).iter().copied().find(|&f| t.face_plane(f, 1e-9).ok().flatten().is_some()).expect("planar").to_string()
    };
    let p = text(radial(&mut s, &[planar]));
    assert!(p.contains("plane"), "{p}");
    // `curves` do not combine with radial, and a list is required.
    let c = text(apply(&mut s, json!({"mesh": "Mesh#1", "curves": ["TopoEdge#1"], "method": "radial"})));
    assert!(c.contains("surfaces"), "{c}");
    let e = text(radial(&mut s, &[]));
    assert!(e.contains("surfaces"), "{e}");
    assert_eq!(s.workspace().state_hash(), h0, "a refused op leaves the state alone");
}

#[test]
fn the_default_op_keeps_its_canonical_params() {
    let old: MeshPreserveVolume = serde_json::from_value(json!({"mesh": "Mesh#1", "surfaces": ["TopoFace#1"]})).expect("old params");
    let v = serde_json::to_value(&old).expect("json");
    assert!(v.get("method").is_none(), "default params omit `method`: {v}");
    let circle: MeshPreserveVolume =
        serde_json::from_value(json!({"mesh": "Mesh#1", "surfaces": ["TopoFace#1"], "method": "circle"})).expect("circle params");
    assert!(serde_json::to_value(&circle).expect("json").get("method").is_none(), "an explicit default is omitted too");
    let new: MeshPreserveVolume =
        serde_json::from_value(json!({"mesh": "Mesh#1", "surfaces": ["TopoFace#1"], "method": "radial"})).expect("radial params");
    assert_eq!(serde_json::to_value(&new).expect("json")["method"], "radial");
}

#[test]
fn same_input_same_state_hash_and_node_bits() {
    let run = || {
        let mut s = pin_tet();
        let faces = curved_faces(&s);
        radial(&mut s, &faces).expect("radial");
        (s.workspace().state_hash(), query(&mut s, "mesh.info")["geometry_hash"].clone())
    };
    assert_eq!(run(), run());
    let in_pool = |threads: usize| rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("pool").install(run);
    assert_eq!(in_pool(1), in_pool(4), "1 vs 4 threads");
}

#[test]
fn replay_from_the_root_and_a_fork_reach_the_same_hash() {
    let mut s = pin_tet();
    let faces = curved_faces(&s);
    radial(&mut s, &faces).expect("radial");
    let h = s.workspace().state_hash();
    let head = s.workspace().log(None, 1).expect("log")[0].node;
    assert_eq!(s.workspace().state_from_root(head).expect("replay").hash(), h, "replay from the root");
    s.call(Request::Branch { name: "fork".into(), at: None }).expect("fork");
    assert_eq!(s.workspace().state_hash(), h, "a fork at the head keeps the state");
}

#[test]
fn a_surface_mesh_is_refused() {
    let mut s = server();
    script(&mut s, "let br = model.create_brick(x: 1.0, y: 1.0, z: 1.0)\nmesh.size(targets: all faces, size: 0.5)\nlet m = mesh.run(targets: all faces)\n")
        .unwrap_or_else(|e| panic!("surface mesh: {e}"));
    let h0 = s.workspace().state_hash();
    let e = radial(&mut s, &["TopoFace#1".to_string()]).expect_err("must refuse").to_string();
    assert!(e.contains("volume mesh") && e.contains("invalid-params"), "typed refusal: {e}");
    assert_eq!(s.workspace().state_hash(), h0);
}

/// Exact `orient3d` sign of every tet, with its vertices taken in ascending index order (the
/// sign then depends only on the geometry, so it must survive a radial move unchanged).
fn tet_orients(s: &Server) -> Vec<Sign> {
    with_mesh(s, |m| {
        (0..m.count(MeshEntityKind::Cell))
            .map(|c| {
                let mut v: Vec<usize> =
                    m.cell_faces(CellIx::new(c)).iter().flat_map(|sf| m.face_vertices(sf.face()).iter().map(|x| x.get())).collect();
                v.sort_unstable();
                v.dedup();
                assert_eq!(v.len(), 4, "cell {c} is a tet");
                let p = |i: usize| -> Point3 { m.point(v[i]) };
                orient3d(p(0), p(1), p(2), p(3))
            })
            .collect()
    })
}

#[test]
fn no_tet_is_inverted_after_the_radial_match_by_the_exact_orient3d() {
    let mut s = pin_tet();
    let before = tet_orients(&s);
    assert!(before.iter().all(|&o| o != Sign::Zero), "no sliver is exactly flat before the move");
    let faces = curved_faces(&s);
    radial(&mut s, &faces).expect("radial");
    let after = tet_orients(&s);
    assert_eq!(before.len(), after.len());
    let flipped = before.iter().zip(&after).filter(|(b, a)| b != a).count();
    assert_eq!(flipped, 0, "{flipped} of {} tets changed orientation", after.len());
    assert!(after.iter().all(|&o| o != Sign::Zero), "no tet collapsed to exactly flat");
}

#[test]
fn a_b_spline_face_is_refused_by_name_and_kind() {
    let s = {
        let mut s = server();
        script(&mut s, "let br = model.create_brick(x: 2.0, y: 2.0, z: 2.0)\nmesh.size(targets: br.volume, size: 1.0)\nmesh.auto(strategy: \"tet\")\nlet m = mesh.run(targets: br.volume)\n")
            .unwrap_or_else(|e| panic!("mesh: {e}"));
        s
    };
    // This passes only because the face-kind check runs before any mesh node is read: the mesh
    // above is the brick's, not the prism's.
    // A twisted prism: its four linking faces are bilinear NURBS patches.
    let fx = sm_testkit::topo::twisted_prism(2.0, 3.0, 0.5).expect("prism");
    let face = fx.linking[0];
    let err = with_mesh(&s, |m| radial_report(m, &fx.topo.complex, &[face]).expect_err("a NURBS face must be refused"));
    let text = err.to_string();
    assert!(matches!(err, sm_op_api::OpError::Invalid(_)), "typed refusal: {err:?}");
    assert!(text.contains(&face.to_string()) && text.contains("B-spline"), "{text}");
}
