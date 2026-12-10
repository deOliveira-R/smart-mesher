//! W5-SWEEPDIRS-EXPORT (ruling E5, OR-ap): a `.smsh` export of a `mesh.sweep_order` mesh carries
//! the op's direction table in the header; a mesh without sweep tags exports as before.
mod common;

use base64::Engine as _;
use serde_json::json;
use sm_core::EntityId;
use sm_meshio::SmshFile;
use sm_poly::{QuadKind, Quadrature, SweepOrder};
use sm_protocol::{Endpoint, ExportFormat, ExportResult, ExportSource, Request};
use sm_server::{Server, standard_with};

const TIME: &str = "2026-12-10T00:00:00Z";

const BRICK: &str = r#"
let a = model.create_brick(x: 2.0, y: 2.0, z: 2.0, center: [1.0, 1.0, 1.0])
mesh.size(targets: a.volume, size: 1.0)
mesh.scheme(targets: a.volume, scheme: "map")
let m = mesh.run(targets: a.volume)
"#;

fn server() -> Server {
    let mut s = Server::new(standard_with(Some("tester".into()), Some(TIME.into()))).expect("server");
    s.call(Request::ScriptRun { text: BRICK.into(), path: None, includes: Default::default() }).expect("fixture");
    s
}

fn mesh(n: u64) -> EntityId {
    format!("Mesh#{n}").parse().expect("id")
}

fn sweep(s: &mut Server, params: serde_json::Value) {
    s.call(Request::Apply { op: "mesh.sweep_order".into(), params, version: None }).expect("sweep_order");
}

fn export(s: &mut Server, id: u64) -> Vec<u8> {
    let r = Request::Export {
        path: None,
        format: Some(ExportFormat::Smsh),
        mesh: Some(mesh(id)),
        provenance: false,
        inline: true,
        options: None,
        split_small_determinant: None,
        empty_patches: vec![],
        wedge_patches: vec![],
        split_warped_faces: false,
        source: ExportSource::Mesh,
    };
    let res: ExportResult = serde_json::from_value(s.call(r).expect("export")).expect("ExportResult");
    base64::engine::general_purpose::STANDARD.decode(res.base64.as_deref().expect("inline")).expect("b64")
}

fn dirs_of(bytes: &[u8]) -> (Vec<[f64; 3]>, Option<String>, u32) {
    let f = SmshFile::parse(bytes).expect("parse");
    f.verify_checksums().expect("checksums");
    f.decode().expect("decode");
    let h = f.header();
    let sd = h.sweep_directions.as_ref().expect("sweep_directions");
    (sd.directions.clone(), sd.quadrature.clone(), h.version.minor)
}

fn bits(d: &[[f64; 3]]) -> Vec<[u64; 3]> {
    d.iter().map(|v| v.map(f64::to_bits)).collect()
}

#[test]
fn explicit_directions_reach_the_header_and_k_is_the_list_position() {
    let mut s = server();
    let raw = vec![[1.0, 1.0, 1.0], [-3.0, 0.0, 0.0], [0.0, 0.25, -0.5]];
    sweep(&mut s, json!({"mesh": "Mesh#1", "directions": raw}));
    let bytes = export(&mut s, 2);
    let (dirs, quad, minor) = dirs_of(&bytes);
    let table = SweepOrder { mesh: mesh(1), directions: Some(raw.clone()), quadrature: None, graze_tol: None }.direction_table().unwrap();
    assert_eq!((minor, quad), (2, None));
    assert_eq!(bits(&dirs), bits(&table.directions));
    // Analytic: k = position, unit length, same ray as the input.
    assert_eq!(dirs.len(), 3);
    for (u, r) in dirs.iter().zip(&raw) {
        let n = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt();
        for i in 0..3 {
            assert!((u[i] - r[i] / n).abs() < 1e-15);
        }
    }
    assert_eq!(dirs[1], [-1.0, 0.0, 0.0]);
    // The header has one direction per tag index: tags for k = 0..2 are present.
    let m = SmshFile::parse(&bytes).unwrap().decode().unwrap();
    let names: Vec<_> = m.tags.iter().map(|t| t.name.clone()).collect();
    assert!(names.iter().any(|n| n == "sweep.level.2"), "{names:?}");
}

#[test]
fn quadrature_directions_and_name_reach_the_header() {
    let mut s = server();
    sweep(&mut s, json!({"mesh": "Mesh#1", "quadrature": {"kind": "level_symmetric", "order": 2}}));
    let (dirs, quad, minor) = dirs_of(&export(&mut s, 2));
    let table = SweepOrder {
        mesh: mesh(1),
        directions: None,
        quadrature: Some(Quadrature { kind: QuadKind::LevelSymmetric, order: 2 }),
        graze_tol: None,
    }
    .direction_table()
    .unwrap();
    assert_eq!((minor, quad.as_deref()), (2, Some("level_symmetric_2")));
    assert_eq!(bits(&dirs), bits(&table.directions));
    assert_eq!(dirs.len(), 8);
    // Table order: octant 0 is (+,+,+), octant 1 is (-,+,+), octant 7 is (-,-,-).
    assert!(dirs[0].iter().all(|x| *x > 0.0));
    assert!(dirs[1][0] < 0.0 && dirs[1][1] > 0.0 && dirs[1][2] > 0.0);
    assert!(dirs[7].iter().all(|x| *x < 0.0));
    for d in &dirs {
        assert!((d.iter().map(|x| x * x).sum::<f64>() - 1.0).abs() < 1e-12);
    }
}

#[test]
fn two_sweeps_on_one_source_each_export_their_own_table() {
    let mut s = server();
    sweep(&mut s, json!({"mesh": "Mesh#1", "directions": [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]}));
    sweep(&mut s, json!({"mesh": "Mesh#1", "directions": [[0.0, 0.0, 1.0], [0.0, 0.0, -1.0]]}));
    assert_eq!(dirs_of(&export(&mut s, 2)).0, vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
    assert_eq!(dirs_of(&export(&mut s, 3)).0, vec![[0.0, 0.0, 1.0], [0.0, 0.0, -1.0]]);
}

#[test]
fn a_mesh_without_sweep_tags_exports_unchanged() {
    let mut s = server();
    let before = export(&mut s, 1);
    sweep(&mut s, json!({"mesh": "Mesh#1", "directions": [[1.0, 0.0, 0.0]]}));
    let after = export(&mut s, 1);
    assert_eq!(before, after);
    let f = SmshFile::parse(&before).unwrap();
    assert!(f.header().sweep_directions.is_none());
    assert_eq!(f.header().version.minor, 1);
}

fn export_result(s: &mut Server, id: u64) -> ExportResult {
    let r = Request::Export {
        path: None,
        format: Some(ExportFormat::Smsh),
        mesh: Some(mesh(id)),
        provenance: false,
        inline: true,
        options: None,
        split_small_determinant: None,
        empty_patches: vec![],
        wedge_patches: vec![],
        split_warped_faces: false,
        source: ExportSource::Mesh,
    };
    serde_json::from_value(s.call(r).expect("export")).expect("ExportResult")
}

fn decode(r: &ExportResult) -> Vec<u8> {
    base64::engine::general_purpose::STANDARD.decode(r.base64.as_deref().expect("inline")).expect("b64")
}

/// Inherited sweep tags (`mesh.htet` copy of the swept mesh) followed by a second sweep on the
/// swept mesh: the later call did not make the copy; the first sweep did, and its table exports.
#[test]
fn inherited_tags_with_a_later_sweep_on_the_parent_export_the_first_table() {
    let mut s = server();
    sweep(&mut s, json!({"mesh": "Mesh#1", "directions": [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]}));
    s.call(Request::Apply { op: "mesh.htet".into(), params: json!({"mesh": "Mesh#2"}), version: None }).expect("to_poly");
    sweep(&mut s, json!({"mesh": "Mesh#2", "directions": [[0.0, 0.0, 1.0], [0.0, 0.0, -1.0]]}));
    let r = export_result(&mut s, 3);
    assert!(r.notes.iter().all(|n| n.code != "export.sweep_directions_unknown"), "{:?}", r.notes);
    assert_eq!(dirs_of(&decode(&r)).0, vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
}

/// Inherited tags and no later sweep: the first sweep's table, no note.
#[test]
fn inherited_tags_without_a_later_sweep_export_the_first_table() {
    let mut s = server();
    sweep(&mut s, json!({"mesh": "Mesh#1", "directions": [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]}));
    s.call(Request::Apply { op: "mesh.htet".into(), params: json!({"mesh": "Mesh#2"}), version: None }).expect("to_poly");
    let r = export_result(&mut s, 3);
    assert!(r.notes.iter().all(|n| n.code != "export.sweep_directions_unknown"), "{:?}", r.notes);
    assert_eq!(dirs_of(&decode(&r)).0, vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
}

/// The single candidate that made the mesh still exports its table, with no note.
#[test]
fn a_single_candidate_that_made_the_mesh_still_exports_its_table() {
    let mut s = server();
    sweep(&mut s, json!({"mesh": "Mesh#1", "directions": [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]}));
    let r = export_result(&mut s, 2);
    assert!(r.notes.iter().all(|n| n.code != "export.sweep_directions_unknown"));
    assert_eq!(dirs_of(&decode(&r)).0, vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
}
