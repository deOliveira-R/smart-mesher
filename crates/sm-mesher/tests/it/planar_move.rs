//! W6-11 PLANAR: `mesh.preserve_volume` adds no non-planar face. The move shifts the nodes of a
//! cylinder face and its circles; the columns that hang under them (the swept columns of a
//! neighbour whose cap is nested, and the same ring in every cap of the stack) move with them, so
//! the quads between two columns stay planar. The check is face by face, with the measure of
//! `validate` (distance of a node to the face plane over the square root of the area, above 1e-6),
//! on a synthetic stack with an analytic answer and on the committed 3x3 BEAVRS fixture.

use std::collections::BTreeMap;

use rayon::prelude::*;
use serde_json::{Value, json};
use sm_core::EntityId;
use sm_layer_api::MeshLayer;
use sm_mesh_api::{CellIx, FaceIx, MeshEntityKind, MeshRead, cell_volume, face_geometry};
use sm_protocol::{Endpoint, Request};
use sm_server::{Server, standard_with};

use crate::beavrs_sweep::{SIZING, lines, mini, nonconformal_faces};
use crate::prism::{imported, script};

/// The planarity of `validate` by default.
pub(crate) const PLANARITY: f64 = 1e-6;

/// Every face with more than three nodes whose planarity measure exceeds `tol`, as
/// `(face index, measure)` ascending by face. The measure is the one of `validate_geometry`.
pub(crate) fn findings(m: &dyn MeshRead, tol: f64) -> Vec<(u32, f64)> {
    const CHUNK: usize = 1 << 15;
    let nf = m.count(MeshEntityKind::Face);
    let parts: Vec<Vec<(u32, f64)>> = (0..nf.div_ceil(CHUNK))
        .into_par_iter()
        .map(|k| {
            let co = m.coords();
            let mut v = Vec::new();
            for f in k * CHUNK..((k + 1) * CHUNK).min(nf) {
                let fi = FaceIx::new(f);
                let l = m.face_vertices(fi);
                if l.len() <= 3 {
                    continue;
                }
                let g = face_geometry(m, fi);
                let len = g.area_vector.norm();
                if len > 0.0 {
                    let nhat = g.area_vector * (1.0 / len);
                    let dev = l.iter().map(|x| (co.get(x.get()) - g.apex).dot(nhat).abs()).fold(0.0, f64::max);
                    let rel = dev / len.sqrt();
                    if rel > tol {
                        v.push((f as u32, rel));
                    }
                }
            }
            v
        })
        .collect();
    parts.into_iter().flatten().collect()
}

/// A stage of a mesh run: the findings before and after the move, and what the mesh says after.
pub(crate) struct Moved {
    pub before: Vec<(u32, f64)>,
    pub after: Vec<(u32, f64)>,
    pub info: Value,
    pub cad: BTreeMap<u64, f64>,
    pub nonconformal: Vec<String>,
    /// Cells whose volume is not positive after the move.
    pub flipped: usize,
    pub cells: usize,
}

fn server() -> Server {
    Server::new(standard_with(Some("tester".into()), Some("2026-12-18T00:00:00Z".into()))).expect("server")
}

/// The faces to move: every cylinder face of more than half a unit of height (as the BEAVRS runs).
const CYL: &str = "let cyl = all faces - all faces\nfor f in all faces {\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {\n    set cyl = cyl | f\n  }\n}\n";

/// Mesh every volume of `s` after `setup`, move the cylinders, and compare.
pub(crate) fn run_move(s: &mut Server, setup: &str) -> Moved {
    let v = script(
        s,
        &format!(
            "{setup}let au = mesh.auto(strategy: \"prism\")\nlet m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\n{CYL}for f in cyl {{\n  print \"cyl\", f\n}}\n\
             for v in all volumes {{\n  let vm = model.measure(entity: v)\n  print \"cad\", v, vm.volume\n}}\n"
        ),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().unwrap_or_else(|_| panic!("mesh id in {out}"));
    let cyl: Vec<String> = lines(&out, "cyl").map(str::to_owned).collect();
    let cad: BTreeMap<u64, f64> = lines(&out, "cad")
        .filter_map(|l| {
            let (id, v) = l.strip_prefix("Volume#")?.split_once(' ')?;
            Some((id.parse().ok()?, v.parse().ok()?))
        })
        .collect();
    let before = {
        let st = s.workspace().state();
        findings(st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh(), PLANARITY)
    };
    s.call(Request::Apply { op: "mesh.preserve_volume".into(), params: json!({"mesh": id.to_string(), "surfaces": cyl}), version: None })
        .unwrap_or_else(|e| panic!("preserve: {e} {}", e.data));
    let info = s.call(Request::Query { name: "mesh.info".into(), input: json!({"mesh": id.to_string()}), at: None }).expect("info");
    let st = s.workspace().state();
    let m = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
    let after = findings(m, PLANARITY);
    let cells = m.count(MeshEntityKind::Cell);
    let flipped = (0..cells).into_par_iter().filter(|&c| cell_volume(m, CellIx::new(c)) <= 0.0).count();
    Moved { before, after, info, cad, nonconformal: nonconformal_faces(m), flipped, cells }
}

/// Mesh volume of every owner volume, by serial.
fn by_owner(info: &Value) -> BTreeMap<u64, f64> {
    info["volume_by_owner"]
        .as_object()
        .map(|o| {
            o.iter()
                .filter(|(k, _)| k.contains("Volume"))
                .filter_map(|(k, v)| Some((k.rsplit('#').next()?.parse().ok()?, v.as_f64()?)))
                .collect()
        })
        .unwrap_or_default()
}

/// Faces that are non-planar after the move and were planar before it.
pub(crate) fn newly_non_planar(r: &Moved) -> Vec<(u32, f64)> {
    r.after.iter().filter(|(f, _)| r.before.binary_search_by_key(f, |x| x.0).is_err()).copied().collect()
}

const STACK: &str = "model.create_brick(x: 3.0, y: 3.0, z: 1.0, center: [0.0, 0.0, -1.0])\n\
    model.create_cylinder(height: 1.0, radius: 0.5)\n\
    model.create_brick(x: 3.0, y: 3.0, z: 1.0, center: [0.0, 0.0, 1.0])\n\
    model.imprint(bodies: all bodies)\nmodel.merge()\nmesh.size(targets: all volumes, size: 0.5)\n";

/// The nested stack of `nested_caps.rs` (a cylinder between two wide bricks, the circle cut into the
/// caps of the bricks): the move leaves every face planar, and the volumes are analytic.
#[test]
fn the_move_adds_no_non_planar_face_on_the_nested_stack() {
    let mut s = server();
    let r = run_move(&mut s, STACK);
    println!("nested stack: {} non-planar faces before the move, {} after, {} cells", r.before.len(), r.after.len(), r.cells);
    assert!(r.before.is_empty(), "the unmoved stack is planar: {:?}", r.before);
    assert!(
        r.after.is_empty(),
        "the move makes {} faces non-planar, the worst by {:e}",
        r.after.len(),
        r.after.iter().map(|x| x.1).fold(0.0, f64::max)
    );
    assert_eq!(r.flipped, 0);
    assert!(r.nonconformal.is_empty(), "{:?}", r.nonconformal);
    let mut v: Vec<f64> = by_owner(&r.info).values().copied().collect();
    v.sort_by(f64::total_cmp);
    assert_eq!(v.len(), 3, "{v:?}");
    for (got, want) in v.iter().zip([core::f64::consts::FRAC_PI_4, 9.0, 9.0]) {
        assert!((got - want).abs() < 1e-9 * want, "{v:?}");
    }
}

/// The 3x3 BEAVRS fixture (371 volumes): the planar faces after the move are a subset of the planar
/// faces before it, no cell is inverted, every volume is its CAD volume to 1e-9, the mesh is
/// conformal. The findings that remain (the slanted quads of the near volumes) are the red gate's.
#[test]
fn the_move_adds_no_non_planar_face_on_the_mini_beavrs() {
    let mut s = imported(&mini());
    let r = run_move(&mut s, SIZING);
    let new = newly_non_planar(&r);
    println!(
        "mini BEAVRS: {} non-planar faces before the move, {} after, {} new; {} cells",
        r.before.len(),
        r.after.len(),
        new.len(),
        r.cells
    );
    assert!(
        new.is_empty(),
        "{} faces are planar before the move and not after it, the worst by {:e}",
        new.len(),
        new.iter().map(|x| x.1).fold(0.0, f64::max)
    );
    assert!(r.after.len() <= r.before.len());
    assert_eq!(r.flipped, 0, "inverted cells");
    assert!(r.nonconformal.is_empty(), "not conformal: {:?}", r.nonconformal);
    let mesh = by_owner(&r.info);
    assert_eq!(mesh.len(), r.cad.len(), "every volume is meshed");
    let mut worst = 0.0_f64;
    for (id, m) in &mesh {
        let c = r.cad.get(id).unwrap_or_else(|| panic!("Volume#{id} has no CAD volume"));
        worst = worst.max((m - c).abs() / c);
    }
    println!("worst volume against CAD {worst:.3e}");
    assert!(worst < 1e-9, "a volume differs from its CAD volume by {worst:.3e} relative");
}

/// The move is the same for one thread and four (geometry hash and findings after the move).
#[test]
fn the_move_of_the_nested_stack_is_the_same_for_one_thread_and_four() {
    let go = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("pool");
        pool.install(|| {
            let mut s = server();
            let r = run_move(&mut s, STACK);
            (r.info["geometry_hash"].clone(), r.after, format!("{:?}", s.workspace().state().hash()))
        })
    };
    let (one, four, again) = (go(1), go(4), go(1));
    assert_eq!(one, four, "1 thread against 4");
    assert_eq!(one, again, "run twice");
}

/// A cylinder (radius 0.5) between two bricks of side `w`, meshed and moved: the diagnostics of the op.
fn move_diagnostics(w: f64) -> Vec<Value> {
    let setup = format!(
        "model.create_brick(x: {w}, y: {w}, z: 1.0, center: [0.0, 0.0, -1.0])\n\
         model.create_cylinder(height: 1.0, radius: 0.5)\n\
         model.create_brick(x: {w}, y: {w}, z: 1.0, center: [0.0, 0.0, 1.0])\n\
         model.imprint(bodies: all bodies)\nmodel.merge()\nmesh.size(targets: all volumes, size: 0.5)\n"
    );
    let mut s = server();
    let v = script(
        &mut s,
        &format!(
            "{setup}let au = mesh.auto(strategy: \"prism\")\nlet m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\n{CYL}for f in cyl {{\n  print \"cyl\", f\n}}\n"
        ),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let cyl: Vec<String> = lines(&out, "cyl").map(str::to_owned).collect();
    let id = lines(&out, "mesh").next().unwrap_or("").to_owned();
    let r = s
        .call(Request::Apply { op: "mesh.preserve_volume".into(), params: json!({"mesh": id, "surfaces": cyl}), version: None })
        .unwrap_or_else(|e| panic!("preserve: {e} {}", e.data));
    r["delta"]["diagnostics"].as_array().cloned().unwrap_or_default()
}

/// A column that stops at a model node is said so (LEFT 3): bricks of side 1 are tangent to the
/// circle of radius 0.5, so the columns of the tangent nodes run up the brick walls and are not
/// moved. The wide stack has no such column and no warning.
#[test]
fn a_blocked_column_is_a_warning_naming_the_count_and_the_first_nodes() {
    let wide = move_diagnostics(3.0);
    assert!(wide.iter().all(|d| d["code"] != "preserve_volume.columns"), "{wide:?}");

    let tangent = move_diagnostics(1.0);
    let w = tangent.iter().find(|d| d["code"] == "preserve_volume.columns").unwrap_or_else(|| panic!("no warning in {tangent:?}"));
    assert_eq!(w["severity"], "warning");
    let msg = w["message"].as_str().unwrap_or_default();
    println!("{msg}");
    let blocked: u64 =
        msg.split("mesh.preserve_volume: ").nth(1).and_then(|r| r.split(' ').next()).and_then(|n| n.parse().ok()).expect("the count");
    assert!(blocked > 0);
    assert!(msg.contains(" column nodes were not moved"), "{msg}");
    let first = msg.split("(first: ").nth(1).and_then(|r| r.split(')').next()).expect("first nodes");
    assert_eq!(first.split(", ").count() as u64, blocked.min(5), "{msg}");
    assert!(first.split(", ").all(|n| n.parse::<usize>().is_ok()), "{msg}");
}
