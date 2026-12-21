//! W6-13 FOLD: `geom.jacobian` on the BEAVRS meshes, the cross-check against `twist.rs`, and the timing of V2.
//! Not part of the suite: `run.sh` copies this file and `twist-criterion/twist.rs` into `crates/sm-mesher/tests/it/`.
//!
//! Rows `W613|...`:
//! - counts of every code of `validate_geometry` before and after `mesh.preserve_volume`, the first flagged cell;
//! - the cross-check: every wedge flagged by `geom.jacobian` against `w612twist::cell_measures(..).fold` (exact too);
//! - timing: `validate_geometry` as at base `09e6cae1` (the copy `old_validate_geometry` below, verbatim minus the
//!   sink) against the current one, interleaved, `W613_ROUNDS` rounds.
//!
//! Environment: `W613_DECK`, `W613_SCRIPT` (as `W612_*` of `twist.rs`), `W613_ROUNDS` (default 5),
//! `W613_SCRIPT_VALIDATE=1` also runs `mesh.validate` through the server once (the by-code counts of sm-diag).

use std::path::PathBuf;
use std::time::Instant;

use rayon::prelude::*;
use serde_json::json;
use sm_core::EntityId;
use sm_layer_api::MeshLayer;
use sm_mesh_api::{
    CellIx, CellShape, FaceIx, GeomTol, MeshDim, MeshEntityKind, MeshRead, Side, ViolationCode, cell_volume, cell_volume_centroid, face_geometry,
    validate_geometry,
};
use sm_protocol::{Endpoint, Request};

use crate::beavrs_sweep::{SIZING, lines, mini};
use crate::prism::{imported, script};
use crate::w612twist::cell_measures;

/// `validate_geometry` at base `09e6cae1` (dimension 3 only), counting `[volume, side_tet, normal, planar]`.
fn old_validate_geometry(m: &dyn MeshRead, tol: &GeomTol) -> [usize; 4] {
    let mut n = [0usize; 4];
    let (nf, nc) = (m.count(MeshEntityKind::Face), m.count(MeshEntityKind::Cell));
    let cent: Vec<(f64, sm_core::Point3)> = (0..nc).map(|c| cell_volume_centroid(m, CellIx::new(c))).collect();
    let co = m.coords();
    for (c, (vol, g)) in cent.iter().enumerate() {
        let ci = CellIx::new(c);
        if *vol <= tol.min_volume {
            n[0] += 1;
            continue;
        }
        'cell: for sf in m.cell_faces(ci) {
            let l = m.face_vertices(sf.face());
            let fg = face_geometry(m, sf.face());
            for i in 0..l.len() {
                let (mut a, mut b) = (co.get(l[i].get()), co.get(l[(i + 1) % l.len()].get()));
                if sf.side() == Side::Right {
                    std::mem::swap(&mut a, &mut b);
                }
                if (fg.apex - *g).dot((a - *g).cross(b - *g)) <= 0.0 {
                    n[1] += 1;
                    break 'cell;
                }
            }
        }
    }
    for f in 0..nf {
        let fi = FaceIx::new(f);
        let g = face_geometry(m, fi);
        let lc = cent[m.face_left(fi).get()].1;
        let target = match m.face_right(fi) {
            Some(rc) => cent[rc.get()].1 - lc,
            None => g.centroid - lc,
        };
        if g.area_vector.dot(target) <= 0.0 {
            n[2] += 1;
        }
        let l = m.face_vertices(fi);
        let len = g.area_vector.norm();
        if l.len() > 3 && len > 0.0 {
            let nhat = g.area_vector * (1.0 / len);
            let dev = l.iter().map(|v| (co.get(v.get()) - g.apex).dot(nhat).abs()).fold(0.0, f64::max);
            if dev / len.sqrt() > tol.planarity {
                n[3] += 1;
            }
        }
    }
    n
}

fn report(label: &str, m: &dyn MeshRead) {
    let t0 = Instant::now();
    assert_eq!(m.dim(), MeshDim::Three);
    let tol = GeomTol::default();
    let v = validate_geometry(m, &tol);
    let dt = t0.elapsed().as_secs_f64();
    let count = |c: ViolationCode| v.iter().filter(|x| x.code == c).count();
    println!(
        "W613|{label}|codes|volume {}|side_tet {}|normal {}|planar {}|jacobian {}|total {}|cells {}|{dt:.1}s",
        count(ViolationCode::GeomVolume),
        count(ViolationCode::GeomSideTet),
        count(ViolationCode::GeomNormal),
        count(ViolationCode::GeomPlanar),
        count(ViolationCode::GeomJacobian),
        v.len(),
        m.count(MeshEntityKind::Cell)
    );
    if let Some(x) = v.iter().find(|x| x.code == ViolationCode::GeomJacobian) {
        println!("W613|{label}|first_jacobian|{:?}|{}", x.entity, x.detail);
    }
    // Cross-check against the harness of W6-12: its exact fold test (quadratic through three samples per column).
    let nc = m.count(MeshEntityKind::Cell);
    let flagged: std::collections::BTreeSet<usize> = v
        .iter()
        .filter(|x| x.code == ViolationCode::GeomJacobian)
        .filter_map(|x| match x.entity {
            Some(sm_mesh_api::MeshEntity::Cell(c)) => Some(c.get()),
            _ => None,
        })
        .collect();
    let co = m.coords();
    let (wedges, disagree): (usize, usize) = (0..nc)
        .into_par_iter()
        .map(|c| {
            let ci = CellIx::new(c);
            if m.cell_shape(ci) != CellShape::Wedge {
                return (0, 0);
            }
            let Some(k) = m.cell_corners(ci) else { return (0, 0) };
            let x: Vec<[f64; 3]> = k.iter().map(|q| [co.x[q.get()], co.y[q.get()], co.z[q.get()]]).collect();
            let Some(r) = cell_measures(CellShape::Wedge, &x, cell_volume(m, ci)) else { return (0, 0) };
            (1, usize::from(r.fold != flagged.contains(&c)))
        })
        .reduce(|| (0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    println!("W613|{label}|crosscheck_twist_rs|wedges {wedges}|disagreements {disagree}|flagged {}", flagged.len());
}

fn timing(label: &str, m: &dyn MeshRead) {
    let rounds: usize = std::env::var("W613_ROUNDS").ok().and_then(|s| s.parse().ok()).unwrap_or(5);
    let tol = GeomTol::default();
    let (mut before, mut after) = (Vec::new(), Vec::new());
    for r in 0..rounds + 1 {
        let t = Instant::now();
        let o = old_validate_geometry(m, &tol);
        let tb = t.elapsed().as_secs_f64();
        let t = Instant::now();
        let v = validate_geometry(m, &tol);
        let ta = t.elapsed().as_secs_f64();
        let n = |c: ViolationCode| v.iter().filter(|x| x.code == c).count();
        assert_eq!(o, [n(ViolationCode::GeomVolume), n(ViolationCode::GeomSideTet), n(ViolationCode::GeomNormal), n(ViolationCode::GeomPlanar)]);
        println!("W613|{label}|timing_round|{r}|before {tb:.3}|after {ta:.3}{}", if r == 0 { "|warm-up, not counted" } else { "" });
        if r > 0 {
            before.push(tb);
            after.push(ta);
        }
    }
    let med = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let (mb, ma) = (med(&mut before), med(&mut after));
    println!("W613|{label}|timing_median|before {mb:.3}|after {ma:.3}|added {:.3}|share_of_after {:.2}%|rounds {rounds}", ma - mb, 100.0 * (ma - mb) / ma);
}

const CYL: &str = "let cyl = all faces - all faces\nfor f in all faces {\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {\n    set cyl = cyl | f\n  }\n}\n";

#[test]
#[ignore]
fn w613_fold() {
    let t0 = Instant::now();
    let deck = std::env::var("W613_DECK").map(PathBuf::from).unwrap_or_else(|_| mini());
    let body = match std::env::var("W613_SCRIPT") {
        Ok(p) => std::fs::read_to_string(p).expect("script"),
        Err(_) => format!("{SIZING}let au = mesh.auto(strategy: \"prism\")\n"),
    };
    let mut s = imported(&deck);
    let v = script(
        &mut s,
        &format!("{body}let pl = mesh.plan(targets: all volumes)\nlet m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\n{CYL}for f in cyl {{\n  print \"cyl\", f\n}}\n"),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().unwrap_or_else(|_| panic!("mesh id"));
    let cyl: Vec<String> = lines(&out, "cyl").map(str::to_owned).collect();
    println!("W613|stage|mesh.run|{:.1}", t0.elapsed().as_secs_f64());
    {
        let st = s.workspace().state();
        let m = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
        report("before_move", m);
    }
    s.call(Request::Apply { op: "mesh.preserve_volume".into(), params: json!({"mesh": id.to_string(), "surfaces": cyl}), version: None })
        .unwrap_or_else(|e| panic!("preserve: {e} {}", e.data));
    println!("W613|stage|preserve_volume|{:.1}", t0.elapsed().as_secs_f64());
    {
        let st = s.workspace().state();
        let m = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
        report("after_move", m);
        timing("after_move", m);
    }
    if std::env::var("W613_SCRIPT_VALIDATE").is_ok() {
        let t = Instant::now();
        let v = script(&mut s, &format!("let val = mesh.validate(mesh: \"{id}\")\nprint \"valid\", val.valid, val.total\nprint \"by_code\", val.by_code\n"));
        let o = v["output"].as_str().unwrap_or_default();
        println!("W613|mesh.validate|{:.1}s|{}", t.elapsed().as_secs_f64(), o.replace('\n', " / "));
    }
    println!("W613|stage|done|{:.1}", t0.elapsed().as_secs_f64());
}
