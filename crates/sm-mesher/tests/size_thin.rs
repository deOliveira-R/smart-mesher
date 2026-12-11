//! W5-SIZE-THIN end to end: the opt-in `thickness` size function through `standard_with`.
//!
//! The committed `ref_pin_h2` deck (`crates/sm-csgio/tests/fixtures/openmc/ref_pin_h2`: fuel to
//! 0.4096, gap to 0.418, clad to 0.475, water in a 1.26 square, z in [-1, 1]) has a gap annulus
//! 0.0084 wide (`Face#18` in the scout's numbering). At the default size the tet chain refuses it
//! (loop with fewer than 3 nodes); with `mesh.default_size(function: "thickness")` it runs tet
//! `mesh.auto` + `mesh.run` + `mesh.to_poly` + `mesh.validate`. The step 1 survey over the other
//! inputs is the ignored driver `crates/sm-sizing/tests/thin_survey.rs` at commit e5e67fa (removed from the
//! tip: it needed dev-dependencies on the server stack; `git show e5e67fa:crates/sm-sizing/tests/thin_survey.rs`).

use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{Value, json};
use sm_protocol::{Endpoint, Request};
use sm_server::{Server, standard_with};

fn server() -> Server {
    Server::new(standard_with(Some("tester".into()), Some("2026-12-08T00:00:00Z".into()))).expect("server")
}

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

fn deck() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sm-csgio/tests/fixtures/openmc/ref_pin_h2")
}

fn script(s: &mut Server, text: &str) -> Result<String, String> {
    s.call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() })
        .map(|v| v["output"].as_str().unwrap_or_default().to_owned())
        .map_err(|e| format!("{e} {}", e.data["rendered"].as_str().unwrap_or("")))
}

fn num(text: &str, key: &str) -> Option<f64> {
    text.lines()
        .find_map(|l| l.strip_prefix(key).and_then(|r| r.split_whitespace().next()).and_then(|x| x.trim_end_matches(',').parse().ok()))
}

fn word(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| l.strip_prefix(key).map(|r| r.trim().to_owned()))
}

fn imported() -> Server {
    let dir = deck();
    let geometry = std::fs::read(dir.join("geometry.xml")).expect("geometry.xml");
    let materials = std::fs::read(dir.join("materials.xml")).expect("materials.xml");
    let mut s = server();
    s.call(Request::Apply {
        op: "model.import_openmc".into(),
        params: json!({"geometry": {"inline": b64(&geometry)}, "materials": {"inline": b64(&materials)}}),
        version: None,
    })
    .unwrap_or_else(|e| panic!("import: {e} {}", e.data));
    s
}

const CHAIN: &str = "let au = mesh.auto(strategy: \"tet\")\nlet m = mesh.run(targets: all volumes)\nlet mi = mesh.info(mesh: m.mesh[0])\n\
    print \"cells\", mi.cells\nprint \"tet\", m.mesh[0]\nlet tv = mesh.validate(mesh: m.mesh[0])\nprint \"tvalid\", tv.total\n\
    let p = mesh.to_poly(mesh: m.mesh[0])\nlet pi = mesh.info(mesh: p.mesh[0])\nprint \"poly\", pi.cells\nprint \"polyid\", p.mesh[0]\n\
    let pv = mesh.validate(mesh: p.mesh[0])\nprint \"pvalid\", pv.total\n";

/// Thickness sizing: the gap annulus is 0.0084 wide, `k = 0.25` caps the size at four widths
/// (the uniform-size threshold measured by the survey); `tol` and `h_max` are the survey's
/// `smallest extent / 200` and `diagonal / 8`.
const SIZING: &str = "mesh.default_size(function: \"thickness\", params: {tol: 0.0040960, h_max: 0.3348, k: 0.25})\n";

struct Run {
    out: String,
    hash: String,
    quality: Value,
    secs: f64,
}

fn run(threads: usize) -> Run {
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("pool");
    pool.install(|| {
        let mut s = imported();
        let t0 = Instant::now();
        let out = script(&mut s, &format!("{SIZING}{CHAIN}")).unwrap_or_else(|e| panic!("thickness chain failed: {e}"));
        let secs = t0.elapsed().as_secs_f64();
        let mut q = |id: &str| {
            s.call(Request::Query { name: "mesh.quality".into(), input: json!({"mesh": id, "profile": "generic"}), at: None })
                .expect("mesh.quality")
        };
        let quality = json!({"tet": q(&word(&out, "tet").expect("tet id")), "poly": q(&word(&out, "polyid").expect("poly id"))});
        Run { out, hash: format!("{:?}", s.workspace().state().hash()), quality, secs }
    })
}

#[test]
fn ref_pin_h2_thin_gap_meshes_to_a_valid_poly() {
    // The scout's failure: no sizing, tet chain.
    let mut s = imported();
    let err = script(&mut s, CHAIN).expect_err("the default size must still fail (opt-in only)");
    // With the default `align_seams` (W5 OR-j) the circle is one vertex, and the refusal says so.
    assert!(err.contains("loop with fewer than 3") || err.contains("boundary nodes coincide"), "{err}");

    // Negative control: the curvature field at the same tol and h_max does not rescue the deck.
    let mut s = imported();
    let curv = "mesh.default_size(function: \"curvature\", params: {tol: 0.0040960, h_max: 0.3348})\n";
    let err = script(&mut s, &format!("{curv}{CHAIN}")).expect_err("curvature alone must fail on the thin gap");
    println!("curvature control: {}", err.chars().take(300).collect::<String>());

    let one = run(1);
    println!("ref_pin_h2 thickness (k 0.25): {:.1} s\n{}", one.secs, one.out);
    for which in ["tet", "poly"] {
        for m in one.quality[which]["metrics"].as_array().expect("metrics") {
            let (sm, n) = (&m["summary"], |k: &str| m[k].as_u64().unwrap_or(0));
            println!(
                "quality {which} {} min {:.4} max {:.4} mean {:.4} fail {} warn {}",
                m["metric"],
                sm["min"],
                sm["max"],
                sm["mean"],
                n("n_fail"),
                n("n_warn")
            );
        }
    }
    let (cells, poly) = (num(&one.out, "cells").expect("cells"), num(&one.out, "poly").expect("poly"));
    assert_eq!(num(&one.out, "tvalid"), Some(0.0), "{}", one.out);
    assert_eq!(num(&one.out, "pvalid"), Some(0.0), "{}", one.out);
    // Hand count: a uniform size of four gap widths (0.0336) on this 3.175-volume deck is about
    // V / (0.1178 h^3) = 710k tets (measured 492k by the survey); the local cap needs a small
    // fraction of that and still resolves the gap (a gap tet is at most 0.0336 across, so the
    // two annulus caps of area 0.0109 each carry at least 2 * 0.0109 / (0.433 * 0.0336^2) = 44
    // triangles).
    assert!(cells > 2000.0 && cells < 100_000.0, "{}", one.out);
    assert!(poly > 500.0 && poly < cells, "{}", one.out);

    // Thread independence: the same state hash and counts on 4 threads.
    let four = run(4);
    assert_eq!(one.hash, four.hash);
    assert_eq!(num(&four.out, "cells"), Some(cells));
}
