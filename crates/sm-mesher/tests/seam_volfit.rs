//! W5-SEAM-VOLFIT: the mesh-level proof of E3 (the cutting-cylinder seam sits at `angle0`).
//! A solid pin cut into 3 equal-area rings x S sectors and meshed hex-only with n = 48 on every
//! circle holds: (1) S equal arcs per circle, (2) the inscribed-polygon closed form per region
//! before VOLFIT, (3) pi r^2 h / (3 S) per region to 1e-12 after `mesh.preserve_volume`.
//! No per-angle interval counting: every arc gets n / S.

use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

use serde_json::{Value, json};
use sm_core::EntityId;
use sm_layer_api::ModelLayer;
use sm_protocol::{Endpoint, Request, RpcError};
use sm_scheme_api::geom::{edge_curve, edge_length, edge_point};
use sm_server::{Server, standard_with};
use sm_topo_api::Dim;

const R: f64 = 0.5;
const H: f64 = 1.0;
const N: u32 = 48;

fn server() -> Server {
    Server::new(standard_with(Some("tester".into()), Some("2026-12-08T00:00:00Z".into()))).expect("server")
}

fn script(s: &mut Server, text: &str) -> Result<Value, RpcError> {
    s.call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() })
}

fn brief(e: &RpcError) -> String {
    e.to_string().chars().take(3000).collect()
}

fn apply(s: &mut Server, op: &str, params: Value) -> Result<Value, RpcError> {
    s.call(Request::Apply { op: op.into(), params, version: None })
}

fn info(s: &mut Server) -> Value {
    s.call(Request::Query { name: "mesh.info".into(), input: json!({"mesh": "Mesh#1"}), at: None }).expect("info")
}

fn circles_and_cylinders(s: &Server) -> (Vec<EntityId>, Vec<EntityId>) {
    let st = s.workspace().state();
    let l = st.layer::<ModelLayer>().expect("model");
    let t = l.topo();
    let circles =
        t.cells(Dim::Edge).iter().copied().filter(|&e| edge_curve(t, e).is_ok_and(|(c, _)| c.domain().period.is_some())).collect();
    let cyl = t.cells(Dim::Face).iter().copied().filter(|&f| t.face_plane(f, 1e-6).ok().flatten().is_none()).collect();
    (circles, cyl)
}

/// Circle arcs grouped by (radius, z) in 1e-9 units: the angle each arc spans.
fn arcs_by_circle(s: &Server, circles: &[EntityId]) -> BTreeMap<(i64, i64), Vec<f64>> {
    let st = s.workspace().state();
    let l = st.layer::<ModelLayer>().expect("model");
    let t = l.topo();
    let mut out: BTreeMap<(i64, i64), Vec<f64>> = BTreeMap::new();
    for &e in circles {
        let p = edge_point(t, e, 0.5).expect("point");
        let r = p.x.hypot(p.y);
        let a = edge_length(t, e).expect("length") / r;
        out.entry(((r * 1e9).round() as i64, (p.z * 1e9).round() as i64)).or_default().push(a);
    }
    out
}

/// (size 0.1, not 0.3: at 0.3 pave rejects the 60-degree pie wedge of S = 6, a quality limit, not a seam defect.)
/// The pin, S sectors at `angle0` (rad), body rotated by `angle0`, n = 48 on every circle, hex mesh.
fn pin_mesh(sectors: u32, angle0: f64) -> Server {
    let mut s = server();
    let deg = angle0.to_degrees();
    let rot =
        if angle0 == 0.0 { String::new() } else { format!("model.rotate(entities: fu.body, angle_deg: {deg:?}, axis: [0.0, 0.0, 1.0])\n") };
    script(
        &mut s,
        &format!(
            "let fu = model.create_cylinder(height: {H:?}, radius: {R:?})\n{rot}\
             model.subdivide_pin(volumes: fu.volume, axis: [0.0, 0.0, 1.0], center: [0.0, 0.0, 0.0], \
             rings: {{count: 3, mode: \"equal_area\"}}, sectors: {{count: {sectors}, angle0_deg: {deg:?}}})\n"
        ),
    )
    .unwrap_or_else(|e| panic!("pin: {}", brief(&e)));
    let (circles, _) = circles_and_cylinders(&s);
    // Item 1: every circle (outer and both ring circles, top and bottom) has exactly S arcs of TAU/S.
    let groups = arcs_by_circle(&s, &circles);
    assert_eq!(groups.len(), 6, "3 radii x 2 heights: {:?}", groups.keys());
    for (k, arcs) in &groups {
        assert_eq!(arcs.len(), sectors as usize, "S = {sectors}, angle0 = {angle0}: circle {k:?} has {} arcs", arcs.len());
        for a in arcs {
            assert!((a - TAU / f64::from(sectors)).abs() < 1e-12, "S = {sectors}, angle0 = {angle0}: arc {a}");
        }
    }
    for e in &circles {
        apply(&mut s, "mesh.intervals", json!({"targets": [e.to_string()], "count": N / sectors})).expect("intervals");
    }
    script(
        &mut s,
        "mesh.size(targets: all volumes, size: 0.1)\nmesh.auto(strategy: \"hex_only\")\nlet m = mesh.run(targets: all volumes)\n",
    )
    .unwrap_or_else(|e| panic!("mesh S={sectors} a={angle0}: {}", brief(&e)));
    s
}

fn regions(i: &Value) -> Vec<f64> {
    let mut v: Vec<f64> = i["volume_by_owner"].as_object().expect("by owner").values().map(|v| v.as_f64().expect("f64")).collect();
    v.sort_by(f64::total_cmp);
    v
}

/// Items 1, 2, 3 for one (S, angle0); returns the final state hash.
fn check(sectors: u32, angle0: f64) -> String {
    let mut s = pin_mesh(sectors, angle0);
    let sf = f64::from(sectors);

    // (Asserted in `pin_mesh`, before meshing, so a bad seam is reported as such.)
    let (_, cyl) = circles_and_cylinders(&s);

    // 2. pre-VOLFIT: inscribed-polygon closed form, differenced between rings.
    let before = info(&mut s);
    assert_eq!(before["cell_shapes"]["Hex"], before["cells"], "all hex: {before}");
    let got = regions(&before);
    assert_eq!(got.len(), 3 * sectors as usize, "3 rings x S sectors: {before}");
    let poly = |k: f64| (f64::from(N) / sf) * 0.5 * (R * R * k / 3.0) * (TAU / f64::from(N)).sin() * H;
    let mut want: Vec<f64> = Vec::new();
    for k in 1..=3 {
        let v = poly(f64::from(k)) - poly(f64::from(k - 1));
        want.extend(std::iter::repeat_n(v, sectors as usize));
    }
    want.sort_by(f64::total_cmp);
    for (g, w) in got.iter().zip(&want) {
        assert!((g / w - 1.0).abs() < 1e-12, "S = {sectors}, angle0 = {angle0}: region {g} vs closed form {w}");
    }

    // 3. after VOLFIT every region is pi r^2 h / (3 S).
    let ids: Vec<String> = cyl.iter().map(|e| e.to_string()).collect();
    apply(&mut s, "mesh.preserve_volume", json!({"mesh": "Mesh#1", "surfaces": ids}))
        .unwrap_or_else(|e| panic!("preserve S={sectors} a={angle0}: {e} (cyl {})", cyl.len()));
    let after = info(&mut s);
    let exact = PI * R * R * H / (3.0 * sf);
    let got = regions(&after);
    assert_eq!(got.len(), 3 * sectors as usize);
    for g in &got {
        assert!((g / exact - 1.0).abs() < 1e-12, "S = {sectors}, angle0 = {angle0}: after VOLFIT {g} vs pi r^2 h / (3S) = {exact}");
    }
    let val = s.call(Request::Query { name: "mesh.validate".into(), input: json!({"mesh": "Mesh#1"}), at: None }).expect("validate");
    assert_eq!(val["total"], 0, "{val}");
    format!("{:?}", s.workspace().state_hash())
}

#[test]
fn default_seam_gives_equal_arcs_closed_form_and_exact_volumes() {
    for s in [1, 2, 4, 6, 8] {
        check(s, 0.0);
    }
}

#[test]
fn rotated_body_and_angle0_hold_the_same_items() {
    for a in [0.3, PI / 7.0] {
        check(4, a);
    }
}

/// Item 4: the radii that failed with the old default frame cut at angle0 = 0 (the B-rep
/// validity of the annulus is asserted in sm-boolean's tests).
#[test]
fn the_old_failing_radii_cut_at_angle0_zero() {
    let mut s = server();
    script(
        &mut s,
        "let a = model.create_cylinder(height: 1.0, radius: 0.475)\n\
         model.subdivide_pin(volumes: a.volume, axis: [0.0, 0.0, 1.0], center: [0.0, 0.0, 0.0], rings: {radii: [0.418]}, sectors: {count: 4})\n",
    )
    .unwrap_or_else(|e| panic!("cut: {}", brief(&e)));
    let st = s.workspace().state();
    let l = st.layer::<ModelLayer>().expect("model");
    assert_eq!(l.topo().cells(Dim::Volume).len(), 8, "2 rings x 4 sectors");
}

/// Item 6: two runs and 1 vs 4 threads give the same state hash.
#[test]
fn same_input_same_state_hash_and_thread_count() {
    let run = || check(4, 0.0);
    assert_eq!(run(), run());
    let in_pool = |n: usize| rayon::ThreadPoolBuilder::new().num_threads(n).build().expect("pool").install(run);
    assert_eq!(in_pool(1), in_pool(4), "1 vs 4 threads");
}
