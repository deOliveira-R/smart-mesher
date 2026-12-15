//! W6-7 MESH item 3: the volume copy (`InstanceMode::Detect`, ruling F11 item 3, variant A').
//!
//! With the mode on a member volume's mesh equals what a fresh generation gives: the same cells
//! and boundary faces on the same classified entities, with vertices at the same positions. The
//! vertex numbering differs (a copy changes the waves, so the patches merge in another order) and the
//! coordinates differ at the last bits (translated against computed), so equality is up to both;
//! `canon` is that equality. With the mode off nothing moves (the other test binaries).

use crate::auto::brick_n;
use crate::common::*;

use serde_json::json;
use sm_layer_api::MeshLayer;
use sm_mesh_api::{CellIx, FaceIx, MeshEntityKind, MeshRead, VertexIx};
use sm_mesher::MesherConfig;
use sm_op_api::{DerivedCache, QuietControl, Session};
use sm_scheme_api::{InstanceMode, stubs};

/// Coordinates quantised so that rounding differences do not reorder equal points.
fn q(v: f64) -> i64 {
    (v * 1e8).round() as i64
}

type Key = [i64; 3];

/// The mesh as a numbering-free multiset: cells (class, sorted corner positions), boundary faces
/// (class, sorted corner positions) and vertices (class, position), all sorted.
#[derive(Debug, PartialEq, Eq)]
struct Canon {
    cells: Vec<(u64, Vec<Key>)>,
    faces: Vec<(u64, Vec<Key>)>,
    verts: Vec<(u64, Key)>,
}

fn key(m: &dyn MeshRead, v: VertexIx) -> Key {
    let c = m.coords();
    let i = v.get();
    [q(c.x[i]), q(c.y[i]), q(c.z[i])]
}

fn canon(m: &dyn MeshRead) -> Canon {
    let mut cells = Vec::new();
    for c in 0..m.count(MeshEntityKind::Cell) {
        let cix = CellIx::new(c);
        let mut ks: Vec<Key> = m.cell_corners(cix).map(|vs| vs.iter().map(|v| key(m, *v)).collect()).unwrap_or_default();
        ks.sort_unstable();
        cells.push((m.cell_class(cix).entity.to_raw(), ks));
    }
    let mut faces = Vec::new();
    for f in 0..m.count(MeshEntityKind::Face) {
        let fix = FaceIx::new(f);
        let mut ks: Vec<Key> = m.face_vertices(fix).iter().map(|v| key(m, *v)).collect();
        ks.sort_unstable();
        faces.push((m.face_class(fix).entity.to_raw(), ks));
    }
    let mut verts = Vec::new();
    for v in 0..m.count(MeshEntityKind::Vertex) {
        let vix = VertexIx::new(v);
        verts.push((m.vertex_class(vix).entity.to_raw(), key(m, vix)));
    }
    cells.sort();
    faces.sort();
    verts.sort();
    Canon { cells, faces, verts }
}

/// The largest coordinate difference between two meshes with equal `canon`s, matching vertices by
/// the sort order of their quantised position (equal meshes: the same points).
fn max_coord_diff(a: &dyn MeshRead, b: &dyn MeshRead) -> f64 {
    let pts = |m: &dyn MeshRead| {
        let c = m.coords();
        let mut v: Vec<([i64; 3], [f64; 3])> =
            (0..c.len()).map(|i| ([q(c.x[i]), q(c.y[i]), q(c.z[i])], [c.x[i], c.y[i], c.z[i]])).collect();
        v.sort_by_key(|p| p.0);
        v
    };
    pts(a).iter().zip(pts(b)).map(|(p, r)| (0..3).map(|k| (p.1[k] - r.1[k]).abs()).fold(0.0, f64::max)).fold(0.0, f64::max)
}

fn cfg(mode: InstanceMode) -> MesherConfig {
    MesherConfig::new(stubs::registry()).with_plan_reuse(false).with_instances(mode)
}

fn session_of(c: &MesherConfig) -> Session {
    Session::new(engine_cfg(c.clone(), DerivedCache::default()))
}

fn query(s: &Session, name: &str, input: serde_json::Value) -> serde_json::Value {
    let q = QuietControl::new();
    s.engine().run_query(s.state(), name, &input, &q.control()).expect("query")
}

/// `n` bricks in a row, sized 0.5, auto with `strategy`, run; the session.
fn flow(mode: InstanceMode, strategy: &str, n: usize) -> (Session, Vec<String>) {
    let c = cfg(mode);
    let mut s = session_of(&c);
    brick_n(&mut s, n);
    let all: Vec<String> = (1..=n).map(|i| format!("TopoVolume#{i}")).collect();
    run_json(&mut s, "mesh.size", json!({"targets": all, "size": 0.5})).expect("size");
    run_json(&mut s, "mesh.auto", json!({"strategy": strategy})).expect("auto");
    run_json(&mut s, "mesh.run", json!({"targets": all})).expect("run");
    (s, all)
}

/// Run `f` on the (single) mesh of the session.
fn with_mesh<T>(s: &Session, f: impl FnOnce(&dyn MeshRead) -> T) -> T {
    let st = s.state();
    let layer = st.layer::<MeshLayer>().expect("mesh layer");
    let (_, e) = layer.meshes().next().expect("a mesh");
    f(e.mesh())
}

#[test]
fn a_row_of_bricks_is_one_class_and_the_copies_equal_a_fresh_generation() {
    for strategy in ["default", "hex_only"] {
        for n in [2usize, 3, 5] {
            let (off, all) = flow(InstanceMode::Off, strategy, n);
            let (on, _) = flow(InstanceMode::Detect, strategy, n);
            // The plan reports the class.
            let r = query(&on, "mesh.plan", json!({"targets": all}));
            let inst = &r["instances"];
            assert_eq!(inst["copied_volumes"], n - 1, "{strategy} x{n}: {inst}");
            assert_eq!(inst["classes"].as_array().expect("classes").len(), 1);
            assert_eq!(inst["classes"][0]["root"], "TopoVolume#1");
            // The Off plan has no such section.
            let r0 = query(&off, "mesh.plan", json!({"targets": all}));
            assert!(r0.get("instances").is_none());
            // The mesh equals the fresh one.
            with_mesh(&off, |a| {
                with_mesh(&on, |b| {
                    assert_eq!(canon(a), canon(b), "{strategy} x{n}");
                    let d = max_coord_diff(a, b);
                    assert!(d <= 1e-12, "{strategy} x{n}: coordinates differ by {d:e}");
                })
            });
        }
    }
}

#[test]
fn the_copy_is_deterministic() {
    let hash = || {
        let (s, _) = flow(InstanceMode::Detect, "default", 4);
        with_mesh(&s, |m| (sm_mesh_api::topology_hash(m), sm_mesh_api::geometry_hash(m)))
    };
    assert_eq!(hash(), hash());
}

#[test]
fn different_sizes_split_the_class() {
    // Volume 2 has a finer size: it is not in the class of 1 and 3.
    let c = cfg(InstanceMode::Detect);
    let mut s = session_of(&c);
    brick_n(&mut s, 3);
    run_json(&mut s, "mesh.size", json!({"targets": ["TopoVolume#1", "TopoVolume#3"], "size": 0.5})).expect("size");
    run_json(&mut s, "mesh.size", json!({"targets": ["TopoVolume#2"], "size": 0.25})).expect("size 2");
    let all = ["TopoVolume#1", "TopoVolume#2", "TopoVolume#3"];
    run_json(&mut s, "mesh.auto", json!({})).expect("auto");
    let r = query(&s, "mesh.plan", json!({"targets": all}));
    let classes = r["instances"]["classes"].as_array().expect("classes").clone();
    assert_eq!(classes.len(), 1, "{r}");
    assert_eq!(classes[0]["root"], "TopoVolume#1");
    assert_eq!(classes[0]["members"], json!(["TopoVolume#3"]));
    run_json(&mut s, "mesh.run", json!({"targets": all})).expect("run");
    let off = {
        let c = cfg(InstanceMode::Off);
        let mut s = session_of(&c);
        brick_n(&mut s, 3);
        run_json(&mut s, "mesh.size", json!({"targets": ["TopoVolume#1", "TopoVolume#3"], "size": 0.5})).expect("size");
        run_json(&mut s, "mesh.size", json!({"targets": ["TopoVolume#2"], "size": 0.25})).expect("size 2");
        run_json(&mut s, "mesh.auto", json!({})).expect("auto");
        run_json(&mut s, "mesh.run", json!({"targets": all})).expect("run");
        with_mesh(&s, canon)
    };
    assert_eq!(with_mesh(&s, canon), off);
}

#[test]
fn impose_by_shape_is_a_typed_error_not_off() {
    let c = cfg(InstanceMode::ImposeByShape);
    let mut s = session_of(&c);
    brick_n(&mut s, 2);
    let e = run_json(&mut s, "mesh.run", json!({"targets": ["TopoVolume#1", "TopoVolume#2"]}));
    let text = format!("{:?}", e.expect_err("refused"));
    assert!(text.contains("impose_by_shape"), "{text}");
}
