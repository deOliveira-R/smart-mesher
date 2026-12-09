//! Tolerance sewing in `repair: "tolerant"` (`step-dirty-tol-edge`: a unit brick of six unsewn
//! faces, the +x face displaced by 5e-5) and the strict message.

mod common;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::*;
use serde_json::json;
use sm_cadio::{LengthUnit, Note, NoteCode, ReadOptions, SolidKind, StepError, read_step};
use sm_core::Point3;
use sm_server::{ApplyOptions, standard};
use sm_topo_api::{Dim, TopologyView};

const FILE: &str = "step-dirty-tol-edge.step";

fn opts() -> ReadOptions {
    ReadOptions { repair: true, assume_unit: Some(LengthUnit::Mm), ..ReadOptions::default() }
}

fn sewn(notes: &[Note]) -> Vec<&Note> {
    notes.iter().filter(|n| n.code == NoteCode::Sewn).collect()
}

/// The number after `key ` in a note message.
fn num_after(msg: &str, key: &str) -> f64 {
    let rest = msg.split_once(key).expect(key).1.trim_start();
    let end = rest.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | 'e' | '-' | '+'))).unwrap_or(rest.len());
    rest[..end].parse().expect("number")
}

#[test]
fn fixture_is_the_manifest_file() {
    use sha2::{Digest, Sha256};
    let manifest = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/refcorpus/manifest.toml"))
        .expect("manifest");
    let at = manifest.find("path = \"step-dirty-tol-edge/step-dirty-tol-edge.step\"").expect("entry");
    let sha = manifest[at..].lines().nth(1).and_then(|l| l.split('"').nth(1)).expect("sha256 line");
    let got: String = Sha256::digest(data(FILE)).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(got, sha);
}

#[test]
fn displaced_face_is_sewn_to_one_closed_solid() {
    let m = read_step(&data(FILE), &opts()).expect("sewn");
    assert_eq!(m.solids.len(), 1);
    let s = &m.solids[0];
    assert_eq!((s.kind, s.faces.len(), s.edges.len(), s.vertices.len()), (SolidKind::Manifold, 6, 12, 8));
    // Four sewn pairs, each 5e-5 apart; no cap.
    let notes = sewn(&m.notes);
    assert_eq!(notes.len(), 4);
    for n in &notes {
        assert!((num_after(&n.message, "distance") - 5e-5).abs() < 1e-15, "{}", n.message);
        assert!((num_after(&n.message, "at most") - 2.5e-5).abs() < 1e-15, "{}", n.message);
    }
    assert!(m.notes.iter().all(|n| !n.message.starts_with("closed an open boundary")));
    assert!(m.notes.iter().all(|n| n.code != NoteCode::RepairFailed));
    // The +x face sits at x = 1 + 2.5e-5: vertices at 0 or that.
    let xs: Vec<f64> = s.vertices.iter().map(|v| v.point.x).collect();
    assert_eq!(xs.iter().filter(|x| **x == 0.0).count(), 4);
    assert!(xs.iter().filter(|x| **x != 0.0).all(|x| (x - (1.0 + 2.5e-5)).abs() < 1e-15));
    let want = 1.0 + 2.5e-5;
    let (h, _) = import_into(cell_complex, &m);
    let view: &dyn TopologyView = &*h;
    assert!(issues(view).is_empty(), "{:?}", issues(view));
    let vols = view.cells(Dim::Volume);
    assert_eq!(vols.len(), 1);
    assert!(rel(volume(view, vols[0]), want) < 1e-12);
    assert!(rel(total_area(view), 2.0 + 4.0 * want) < 1e-12);
    assert_eq!((count(view, Dim::Face), count(view, Dim::Edge), count(view, Dim::Vertex)), (6, 12, 8));
    let _: Point3 = s.vertices[0].point;
}

#[test]
fn strict_import_still_refuses_and_a_small_sew_tol_falls_back_to_the_cap() {
    let strict = ReadOptions { assume_unit: Some(LengthUnit::Mm), ..ReadOptions::default() };
    assert!(read_step(&data(FILE), &strict).expect("sheets are skipped").solids.is_empty());
    // 1e-5 < 5e-5: nothing pairs, the open sheet is capped (volume 1) and the face stays dropped.
    let m = read_step(&data(FILE), &ReadOptions { sew_tol: Some(1e-5), ..opts() }).expect("capped");
    assert!(sewn(&m.notes).is_empty());
    assert_eq!(m.solids.len(), 1);
    let (h, _) = import_into(cell_complex, &m);
    let view: &dyn TopologyView = &*h;
    let vols = view.cells(Dim::Volume);
    assert!(rel(volume(view, vols[0]), 1.0) < 1e-12);
    assert!(m.notes.iter().any(|n| n.code == NoteCode::Repaired && n.message.contains("not sewn")));
}

#[test]
fn sew_tol_below_weld_tol_is_refused() {
    let o = ReadOptions { weld_tol: 1e-3, sew_tol: Some(1e-4), ..opts() };
    let Err(e) = read_step(&data(FILE), &o) else { panic!("refused") };
    assert!(matches!(e, StepError::BadOption(_)), "{e}");
    assert_eq!(e.code(), "step.bad_option");
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let o = ReadOptions { sew_tol: Some(bad), ..opts() };
        assert!(matches!(read_step(&data(FILE), &o), Err(StepError::BadOption(_))), "{bad}");
    }
    // At the weld tolerance is allowed.
    let o = ReadOptions { weld_tol: 1e-3, sew_tol: Some(1e-3), ..opts() };
    assert_eq!(read_step(&data(FILE), &o).expect("ok").solids.len(), 1);
}

#[test]
fn a_clean_open_sheet_is_unchanged_by_sewing() {
    // A single sheet has nothing to sew to: same result as before sewing existed.
    let m = read_step(&data("sheet_open_box.stp"), &opts()).expect("repaired");
    assert!(sewn(&m.notes).is_empty());
    assert_eq!(m.solids.len(), 1);
    assert_eq!(m.solids[0].faces.len(), 6);
}

#[test]
fn strict_message_counts_shells_and_sheets() {
    let mut ws = standard().memory().expect("workspace");
    for (bytes, want) in [
        (data(FILE), "no solid but 2 open shell(s) / 2 sheet(s); import with repair: \"tolerant\""),
        (data("sheet_open_box.stp"), "no solid but 1 open shell(s) / 1 sheet(s); import with repair: \"tolerant\""),
    ] {
        let e = ws
            .apply_json("model.import_step", json!({"source": {"inline": STANDARD.encode(&bytes)}}), &ApplyOptions::default())
            .expect_err("strict refuses");
        let msg = e.to_string();
        assert!(msg.contains("step.no_solids") && msg.contains(want), "{msg}");
    }
}

#[test]
fn op_sews_and_heal_check_finds_nothing() {
    let mut ws = standard().memory().expect("workspace");
    let params = json!({"source": {"inline": STANDARD.encode(data(FILE))}, "repair": "tolerant"});
    ws.apply_json("model.import_step", params, &ApplyOptions::default()).expect("import");
    let rep = ws.query("model.heal_check", &json!({})).expect("heal_check");
    assert!(rep["findings"].as_array().expect("findings").is_empty(), "{rep}");
    // sew_tol below weld_tol: step.bad_option at the op.
    let mut ws = standard().memory().expect("workspace");
    let params = json!({"source": {"inline": STANDARD.encode(data(FILE))}, "repair": "tolerant", "weld_tol": 1e-4, "sew_tol": 1e-5});
    let e = ws.apply_json("model.import_step", params, &ApplyOptions::default()).expect_err("refused");
    assert!(e.to_string().contains("step.bad_option"), "{e}");
}

#[test]
fn sewing_is_deterministic_across_runs_and_threads() {
    let run = |threads: usize| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .expect("pool")
            .install(|| format!("{:?}", read_step(&data(FILE), &opts()).expect("read")))
    };
    let a = run(1);
    assert_eq!(a, run(1));
    assert_eq!(a, run(4));
}
