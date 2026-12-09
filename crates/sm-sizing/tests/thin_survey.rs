//! W5-SIZE-THIN step 1 survey (all tests ignored; not part of CI).
//!
//! * `survey` (ignored; the step 1 report of the task): the inputs of the scout's "default size too
//!   coarse" class that exist locally (repo fixtures, and the reference corpus when
//!   `SM_REFCORPUS_DIR` or `~/.cache/smart-mesh/refcorpus` exists). Each job runs in a child
//!   process of this test binary with a wall-clock cap (`SM_THIN_CAP`, default 240 s). Print the
//!   table with `-- --ignored --nocapture survey`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sm_layer_api::ModelLayer;
use sm_protocol::{Endpoint, Request};
use sm_server::{Server, standard_with};
use sm_topo_api::Dim;

fn server() -> Server {
    Server::new(standard_with(Some("tester".into()), Some("2026-12-08T00:00:00Z".into()))).expect("server")
}

fn b64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("repo root")
}

fn script(s: &mut Server, text: &str) -> Result<Value, String> {
    s.call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() })
        .map_err(|e| format!("{e} {}", e.data["rendered"].as_str().unwrap_or("")))
}

fn import_openmc(s: &mut Server, dir: &Path, bounds: Option<[f64; 6]>) -> Result<(), String> {
    let geometry = std::fs::read(dir.join("geometry.xml")).map_err(|e| e.to_string())?;
    let materials = std::fs::read(dir.join("materials.xml")).map_err(|e| e.to_string())?;
    let mut params = json!({"geometry": {"inline": b64(&geometry)}, "materials": {"inline": b64(&materials)}});
    if let Some(b) = bounds {
        params["options"] = json!({ "bounds": b });
    }
    s.call(Request::Apply { op: "model.import_openmc".into(), params, version: None }).map(|_| ()).map_err(|e| format!("{e} {}", e.data))
}

fn import_step(s: &mut Server, file: &Path, tolerant: bool) -> Result<(), String> {
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
    let mut params = json!({"source": {"inline": b64(&bytes)}});
    if tolerant {
        params["repair"] = json!("tolerant");
    }
    s.call(Request::Apply { op: "model.import_step".into(), params, version: None }).map(|_| ()).map_err(|e| format!("{e} {}", e.data))
}

/// `key value` lines of a script's output.
fn out_text(v: &Value) -> String {
    v["output"].as_str().unwrap_or_default().to_owned()
}

fn num(text: &str, key: &str) -> Option<f64> {
    text.lines()
        .find_map(|l| l.strip_prefix(key).and_then(|r| r.split_whitespace().next()).and_then(|x| x.trim_end_matches(',').parse().ok()))
}

/// tet chain: `sizing` (script lines), `mesh.auto tet`, run, to_poly, validate. Prints from the script.
fn chain(s: &mut Server, sizing: &str) -> Result<String, String> {
    let text = format!(
        "{sizing}\nlet au = mesh.auto(strategy: \"tet\")\nlet m = mesh.run(targets: all volumes)\nlet mi = mesh.info(mesh: m.mesh[0])\nprint \"cells\", mi.cells\n\
         let tv = mesh.validate(mesh: m.mesh[0])\nprint \"tvalid\", tv.total\n\
         let p = mesh.to_poly(mesh: m.mesh[0])\nlet pi = mesh.info(mesh: p.mesh[0])\nprint \"poly\", pi.cells\n\
         let pv = mesh.validate(mesh: p.mesh[0])\nprint \"pvalid\", pv.total\n"
    );
    script(s, &text).map(|v| out_text(&v))
}

// ---------------------------------------------------------------- step 1 survey (ignored)

/// The 44 inputs of the scout's rank 1 ("blocked anywhere"): imported and failed the default-size
/// tet -> poly chain with a tri-gate failure. Ids as in the scout table.
const CLASS: &[&str] = &[
    "beavrs-assembly",
    "beavrs-pin",
    "cadio-frustum_r2_r1_h3",
    "cadio-sphere_seam_r3",
    "ex-pwr_assembly",
    "ex-pwr_pin_cell",
    "ex-slab_mg",
    "fx-hex_x",
    "fx-hex_x3d",
    "fx-hex_y",
    "fx-hex_y3d",
    "fx-lattice2d",
    "fx-lattice_xf",
    "fx-pin",
    "fx-placed_z",
    "fx-quadric_cyl",
    "fx-ref_assembly17",
    "fx-ref_assembly17_h2",
    "fx-ref_beavrs_assembly",
    "fx-ref_mini3x3",
    "fx-ref_mini3x3_h2",
    "fx-ref_pin",
    "fx-ref_pin_h2",
    "openmc-assembly-17x17",
    "openmc-hex-x-7ring",
    "openmc-hex-y-7ring",
    "openmc-hex-y-mixed",
    "openmc-mini-3x3",
    "openmc-pin",
    "openmc-pin-layered",
    "step-clean-assembly-can",
    "step-clean-cladded-pin",
    "step-clean-grid-spacer",
    "step-clean-pin",
    "step-dirty-fillet",
    "step-dirty-notch",
    "step-dirty-small-hole",
    "step-dirty-step",
    "testkit-box_fillet1",
    "testkit-cone_r2_h3",
    "testkit-cylinder_r2_h5",
    "testkit-sphere_r3",
    "testkit-torus_R5_r1",
    "testkit-w3a_part",
];

enum Input {
    Deck(PathBuf),
    Step(PathBuf),
}

fn corpus() -> PathBuf {
    std::env::var_os("SM_REFCORPUS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".cache/smart-mesh/refcorpus"))
}

fn first_with(dir: &Path, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = first_with(&p, name) {
                return Some(f);
            }
        } else if p.file_name().is_some_and(|n| n == name) {
            return Some(p);
        }
    }
    None
}

fn locate(id: &str) -> Option<Input> {
    let r = repo();
    if let Some(n) = id.strip_prefix("fx-") {
        for sub in ["openmc", "openmc_hex"] {
            let d = r.join("crates/sm-csgio/tests/fixtures").join(sub).join(n);
            if d.join("geometry.xml").exists() {
                return Some(Input::Deck(d));
            }
        }
        return None;
    }
    if let Some(n) = id.strip_prefix("testkit-") {
        let f = r.join("crates/sm-testkit/data/step").join(format!("{n}.step"));
        return f.exists().then_some(Input::Step(f));
    }
    if let Some(n) = id.strip_prefix("cadio-") {
        let f = r.join("crates/sm-cadio/tests/data").join(format!("{n}.stp"));
        return f.exists().then_some(Input::Step(f));
    }
    let d = corpus().join(id);
    if id.starts_with("step-") {
        let f = d.join(format!("{id}.step"));
        return f.exists().then_some(Input::Step(f));
    }
    first_with(&d, "geometry.xml").map(|g| Input::Deck(g.parent().expect("dir").to_path_buf()))
}

/// Bounds of the unbounded decks (scout rule: +-10 on z, +-max(12, 1.5 x finite extent) on x, y), by id.
fn bounds_of(id: &str) -> Option<[f64; 6]> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(std::env::var("SM_THIN_BOUNDS").ok()?).ok()?).ok()?;
    let a = v.get(id)?.as_array()?;
    let f: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
    (f.len() == 6).then(|| [f[0], f[1], f[2], f[3], f[4], f[5]])
}

fn load(s: &mut Server, id: &str) -> Result<(), String> {
    match locate(id).ok_or("input not available locally")? {
        Input::Deck(d) => import_openmc(s, &d, bounds_of(id)),
        Input::Step(f) => import_step(s, &f, false).or_else(|_| import_step(s, &f, true)),
    }
}

/// Narrowest face width: `(width, face id, faces with a width, faces)`.
fn widths(s: &Server) -> (f64, String, usize, usize) {
    let st = s.workspace().state();
    let t = st.layer::<ModelLayer>().expect("model layer").topo();
    let faces = t.cells(Dim::Face);
    let mut best = (f64::INFINITY, String::new());
    let mut n = 0;
    for &f in faces {
        if let Some(w) = sm_sizing::face_width(t, f) {
            n += 1;
            if w < best.0 {
                best = (w, format!("{f}"));
            }
        }
    }
    (best.0, best.1, n, faces.len())
}

/// Bounding data from `model.measure`: `(diag, smallest volume extent, total volume)`.
fn extents(s: &mut Server) -> (f64, f64, f64) {
    let out = script(
        s,
        "for v in all volumes {\n  let me = model.measure(entity: v)\n  print \"bb\", me.bbox.lo[0], me.bbox.lo[1], me.bbox.lo[2], me.bbox.hi[0], me.bbox.hi[1], me.bbox.hi[2], me.volume\n}\n",
    )
    .map(|v| out_text(&v))
    .unwrap_or_default();
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let (mut small, mut vol) = (f64::INFINITY, 0.0);
    for l in out.lines().filter_map(|l| l.strip_prefix("bb ")) {
        let x: Vec<f64> = l.split_whitespace().filter_map(|t| t.trim_end_matches(',').parse().ok()).collect();
        if x.len() == 7 {
            for k in 0..3 {
                lo[k] = lo[k].min(x[k]);
                hi[k] = hi[k].max(x[3 + k]);
                small = small.min(x[3 + k] - x[k]);
            }
            vol += x[6];
        }
    }
    let d = (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f64>().sqrt();
    (d, small, vol)
}

fn classify(msg: &str) -> &'static str {
    if msg.contains("PANIC") {
        return "panic";
    }
    // The first scheme failure ("trimesh failed on Surface(Face#1) (Geometry): ...").
    let first = msg.split_once(" failed on ").map_or(msg, |(_, r)| r);
    let first = first.split('"').next().unwrap_or(first);
    for (k, v) in [
        ("fewer than 3", "loop<3"),
        ("coincide", "coincident-points"),
        ("minimum angle", "min-angle"),
        ("pole or apex", "apex/pole"),
        ("zero length", "zero-length"),
        ("non-manifold", "non-manifold"),
        ("no perfect matching", "pave-matching"),
        ("star-shaped", "not-star"),
    ] {
        if first.contains(k) {
            return v;
        }
    }
    "other"
}

/// One job: `SM_THIN_JOB = id|mode|k` with mode `probe`, `default`, `width:<factor>` or `thin`.
#[test]
#[ignore = "child of `survey`"]
fn survey_one() {
    let Ok(job) = std::env::var("SM_THIN_JOB") else { return };
    let mut it = job.split('|');
    let (id, mode) = (it.next().expect("id"), it.next().expect("mode"));
    let k: f64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(1.0);
    let t0 = Instant::now();
    let mut s = server();
    let mut r = json!({"id": id, "mode": mode});
    if let Err(e) = load(&mut s, id) {
        r["import_error"] = json!(e.chars().take(160).collect::<String>());
        println!("RESULT {r}");
        return;
    }
    let (w, face, nw, nf) = widths(&s);
    let (d, small, vol) = extents(&mut s);
    r["w_min"] = json!(w);
    r["face"] = json!(face);
    r["faces_with_width"] = json!(nw);
    r["faces"] = json!(nf);
    r["diag"] = json!(d);
    r["small"] = json!(small);
    r["volume"] = json!(vol);
    r["est_tets_at_wmin"] = json!(vol / (0.1178 * w.powi(3)));
    let sizing = if mode == "default" {
        Some(String::new())
    } else if let Some(f) = mode.strip_prefix("width:") {
        let f: f64 = f.parse().expect("factor");
        Some(format!("mesh.size(targets: all volumes, size: {})", w * f))
    } else if mode == "thin" {
        let div: f64 = std::env::var("SM_THIN_TOLDIV").ok().and_then(|x| x.parse().ok()).unwrap_or(200.0);
        let (tol, hm) = (small / div, d / 8.0);
        Some(format!("mesh.default_size(function: \"thickness\", params: {{tol: {tol:.6e}, h_max: {hm:.6e}, k: {k}}})"))
    } else {
        None
    };
    let est = r["est_tets_at_wmin"].as_f64().unwrap_or(0.0);
    let big = mode.strip_prefix("width:").and_then(|f| f.parse::<f64>().ok()).is_some_and(|f| est / f.powi(3) > 3.0e6);
    if big {
        r["ok"] = json!(false);
        r["class"] = json!("skipped-too-many-tets");
    } else if let Some(sz) = sizing {
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| chain(&mut s, &sz))).unwrap_or_else(|p| {
            let m = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|x| (*x).to_owned())).unwrap_or_default();
            Err(format!("PANIC {m}"))
        });
        match res {
            Ok(out) => {
                r["ok"] = json!(true);
                for key in ["cells", "tvalid", "poly", "pvalid"] {
                    r[key] = json!(num(&out, key));
                }
            }
            Err(e) => {
                r["ok"] = json!(false);
                r["class"] = json!(classify(&e));
                r["error"] = json!(e.chars().take(900).collect::<String>());
            }
        }
    }
    r["secs"] = json!(t0.elapsed().as_secs_f64());
    println!("RESULT {r}");
}

fn run_job(job: &str, cap: Duration) -> Value {
    let exe = std::env::current_exe().expect("exe");
    let mut child = Command::new(exe)
        .args(["--ignored", "--exact", "survey_one", "--nocapture", "--test-threads", "1"])
        .env("SM_THIN_JOB", job)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn");
    let t0 = Instant::now();
    let mut stdout = child.stdout.take().expect("stdout");
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut stdout, &mut s).ok();
        s
    });
    loop {
        if child.try_wait().expect("wait").is_some() {
            break;
        }
        if t0.elapsed() > cap {
            child.kill().ok();
            child.wait().ok();
            let (id, mode) = job.split_once('|').map(|(a, b)| (a, b.split('|').next().unwrap_or(""))).unwrap_or((job, ""));
            return json!({"id": id, "mode": mode, "ok": false, "class": "timeout", "secs": cap.as_secs_f64()});
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let text = reader.join().unwrap_or_default();
    text.lines()
        .find_map(|l| l.split_once("RESULT ").and_then(|(_, j)| serde_json::from_str(j).ok()))
        .unwrap_or_else(|| json!({"id": job, "ok": false, "class": "crash"}))
}

/// Step 1: for every available input of the class, the narrowest face width and the outcome of
/// the tet -> poly chain at the default size, at a uniform `mesh.size` of `w_min` times each
/// factor in `SM_THIN_FACTORS` (default `4,1`), and with `thickness` (`SM_THIN_K`, default 1).
/// Rows go to stdout and to `SM_THIN_OUT` (JSON lines) if set.
#[test]
#[ignore = "the step 1 survey: minutes to hours"]
fn survey() {
    let cap = Duration::from_secs(std::env::var("SM_THIN_CAP").ok().and_then(|x| x.parse().ok()).unwrap_or(240));
    let factors = std::env::var("SM_THIN_FACTORS").unwrap_or_else(|_| "4,1".into());
    let k = std::env::var("SM_THIN_K").unwrap_or_else(|_| "1".into());
    let only = std::env::var("SM_THIN_ONLY").ok();
    let mut out = std::env::var("SM_THIN_OUT").ok().map(|p| std::fs::File::create(p).expect("out"));
    for id in CLASS {
        if only.as_deref().is_some_and(|o| !o.split(',').any(|x| x == *id)) {
            continue;
        }
        let mut jobs = if std::env::var_os("SM_THIN_NODEFAULT").is_some() { Vec::new() } else { vec![format!("{id}|default|1")] };
        jobs.extend(factors.split(',').filter(|f| !f.is_empty()).map(|f| format!("{id}|width:{f}|1")));
        jobs.extend(k.split(',').map(|k| format!("{id}|thin|{k}")));
        for job in jobs {
            let r = run_job(&job, cap);
            println!("ROW {r}");
            if let Some(f) = out.as_mut() {
                std::io::Write::write_all(f, format!("{r}\n").as_bytes()).ok();
            }
        }
    }
}
