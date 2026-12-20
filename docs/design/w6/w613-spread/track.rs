//! W6-13 SPREAD, the tracker part (`sm-rt`, read only): on the mini fixture, for the mesh after the volume move with the
//! spread off and on, the faces the tracker follows through their fan (`TrackerInfo::faceted_faces`, planarity 1e-9 of the
//! face diameter), the convex cells, and the time of a fixed seeded set of rays, interleaved over rounds. Not part of the
//! suite: `run.sh track` copies this file to `crates/sm-cli/tests/it/w613track.rs` (sm-cli has `sm-rt` as a dev dependency).
//! Rows `W613T|...`. Environment: `W613_ROUNDS` (default 5, the first a warm-up), `W613_RAYS` (default 200000).

use std::path::Path;
use std::time::Instant;

use serde_json::json;
use sm_core::{EntityId, Point3, Vector3};
use sm_geom_api::Ray;
use sm_layer_api::MeshLayer;
use sm_mesh_api::MeshRead;
use sm_protocol::{Endpoint, Request};
use sm_rt::MeshTrackerBuilder;
use sm_rt_api::{BoundarySpec, BuildInput, BuildOptions, ComplementPolicy, MeshInput, RegionRule, TraceOptions, Tracker};
use sm_server::{Server, standard_with};

const SIZING: &str = "mesh.default_size(function: \"thickness\", params: {k: 0.25, tol: 0.00035, h_max: 0.65})\n\
    let vert = all edges - all edges\n\
    for e in all edges {\n  let me = model.measure(entity: e)\n  if (me.bbox.hi[2] - me.bbox.lo[2]) > 0.000001 and (me.bbox.hi[0] - me.bbox.lo[0]) < 0.000001 and (me.bbox.hi[1] - me.bbox.lo[1]) < 0.000001 {\n    set vert = vert | e\n  }\n}\n\
    mesh.size(targets: vert, size: 10.0)\n";
const CYL: &str = "let cyl = all faces - all faces\nfor f in all faces {\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {\n    set cyl = cyl | f\n  }\n}\n";

fn b64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            out.push(if i <= c.len() { T[((n >> (18 - 6 * i)) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

fn script(s: &mut Server, text: &str) -> String {
    let v = s
        .call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() })
        .unwrap_or_else(|e| panic!("script: {e} {}", e.data["rendered"].as_str().unwrap_or("")));
    v["output"].as_str().unwrap_or_default().to_owned()
}

/// The mini fixture meshed (all volumes, `prism`), with `spread` on or off, and moved (`mesh.preserve_volume`).
fn mesh(spread: bool) -> (Server, EntityId) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3");
    let mut s = Server::new(standard_with(Some("tester".into()), Some("2026-12-20T00:00:00Z".into()))).expect("server");
    s.call(Request::Apply {
        op: "model.import_openmc".into(),
        params: json!({"geometry": {"inline": b64(&std::fs::read(dir.join("geometry.xml")).expect("geometry"))}, "materials": {"inline": b64(&std::fs::read(dir.join("materials.xml")).expect("materials"))}}),
        version: None,
    })
    .unwrap_or_else(|e| panic!("import: {e}"));
    script(&mut s, &format!("{SIZING}let au = mesh.auto(strategy: \"prism\")\n"));
    {
        let rec = {
            let w = s.workspace();
            let h = w.session().position().expect("head");
            w.timeline().get(h).expect("node").body.op.clone()
        };
        for a in rec.params["assignments"].as_array().expect("assignments") {
            if a["scheme"] != "sweep" {
                continue;
            }
            let mut p = a.get("params").cloned().unwrap_or_else(|| json!({}));
            p["spread"] = json!(spread);
            s.call(Request::Apply { op: "mesh.scheme".into(), params: json!({"targets": [a["target"]], "scheme": "sweep", "params": p}), version: None })
                .unwrap_or_else(|e| panic!("scheme: {e} {}", e.data));
        }
    }
    let out = script(&mut s, &format!("let m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\n{CYL}for f in cyl {{\n  print \"cyl\", f\n}}\n"));
    let id: EntityId = out.lines().find_map(|l| l.strip_prefix("mesh ")).expect("mesh line").trim().parse().expect("mesh id");
    let cyl: Vec<&str> = out.lines().filter_map(|l| l.strip_prefix("cyl ")).collect();
    s.call(Request::Apply { op: "mesh.preserve_volume".into(), params: json!({"mesh": id.to_string(), "surfaces": cyl}), version: None })
        .unwrap_or_else(|e| panic!("preserve: {e} {}", e.data));
    (s, id)
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[test]
#[ignore]
fn w613_track() {
    let rounds: usize = std::env::var("W613_ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(5);
    let n_rays: usize = std::env::var("W613_RAYS").ok().and_then(|r| r.parse().ok()).unwrap_or(200_000);
    let variants = [("off", mesh(false)), ("on", mesh(true))];
    let (rules, spec, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
    let mut trackers = Vec::new();
    let mut bbox = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for (name, (s, id)) in &variants {
        let st = s.workspace().state();
        let m: &dyn MeshRead = st.layer::<MeshLayer>().expect("meshes").get(*id).expect("mesh").mesh();
        let c = m.coords();
        for i in 0..c.x.len() {
            for (k, v) in [c.x[i], c.y[i], c.z[i]].into_iter().enumerate() {
                bbox.0[k] = bbox.0[k].min(v);
                bbox.1[k] = bbox.1[k].max(v);
            }
        }
        let input = BuildInput::Mesh(MeshInput::new(m, &rules, &spec, &comp));
        let t0 = Instant::now();
        let (t, rep) = MeshTrackerBuilder.build_concrete(&input, &BuildOptions::default()).expect("tracker");
        let i = t.info();
        println!(
            "W613T|{name}|build {:.2}s|cells {}|faces {}|faceted (followed through the fan) {}|exact {}|convex cells {}|build issues {}",
            t0.elapsed().as_secs_f64(),
            i.cells,
            i.faces,
            i.faceted_faces,
            i.exact_faces,
            i.convex_cells,
            rep.issues.len()
        );
        trackers.push(t);
    }
    let mut g = Lcg(0x57A3);
    let rays: Vec<Ray> = (0..n_rays)
        .map(|_| {
            let p = |k: usize, g: &mut Lcg| bbox.0[k] + (bbox.1[k] - bbox.0[k]) * g.next();
            let (x, y, z) = (p(0, &mut g), p(1, &mut g), p(2, &mut g));
            let (u, w) = (g.next(), g.next());
            let cz = 2.0 * u - 1.0;
            let s = (1.0 - cz * cz).max(0.0).sqrt();
            let ph = std::f64::consts::TAU * w;
            Ray { origin: Point3 { x, y, z }, dir: Vector3 { x: s * ph.cos(), y: s * ph.sin(), z: cz } }
        })
        .collect();
    let opts = TraceOptions::default();
    let mut times: [Vec<f64>; 2] = [Vec::new(), Vec::new()];
    for r in 0..rounds {
        for (k, t) in trackers.iter().enumerate() {
            let t0 = Instant::now();
            let b = t.trace_bundle(&rays, &opts).expect("trace");
            let dt = t0.elapsed().as_secs_f64();
            println!("W613T|round {r}|{}|{} rays|{dt:.3}s|segments {}|bundle {:?}{}", variants[k].0, rays.len(), b.length.len(), b.content_hash(), if r == 0 { "|warm-up, not counted" } else { "" });
            if r > 0 {
                times[k].push(dt);
            }
        }
    }
    for k in 0..2 {
        times[k].sort_by(f64::total_cmp);
        let t = &times[k];
        if !t.is_empty() {
            println!("W613T|median|{}|{:.3}s|rounds {}|min {:.3}|max {:.3}", variants[k].0, t[t.len() / 2], t.len(), t[0], t[t.len() - 1]);
        }
    }
}
