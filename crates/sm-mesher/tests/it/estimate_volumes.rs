//! W6-11 ESTIMATE: the plan's cell estimate against the cells of the mesh, per kind of volume, on
//! the committed 3x3 BEAVRS fixture (`sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3`, 371 volumes,
//! the wedge route of the exit milestone).
//!
//! The estimate is a memory guard: it must never be below what the mesh has, and it is within
//! `MAX_RATIO` of it (criteria, asserted for the plan and for every kind). The volumes come in kinds
//! by how their faces are meshed, read from the plan:
//! - `assembled`: a face of the volume is assembled by a set copy from the finer faces of its partner;
//! - `own`: a face is meshed by its own scheme (`trimesh`) and none is assembled;
//! - `copy`: every face is a copy of another face's mesh, or claimed;
//! - `other`: the volume is not swept.
//!
//! Per kind, two volumes are planned alone in a fresh session (the lowest id and the one with the
//! most cells) and their estimate is held to the cells of their own mesh.

use std::collections::{BTreeMap, BTreeSet};

use sm_core::EntityId;
use sm_layer_api::ModelLayer;
use sm_topo_api::Dim;

use crate::beavrs_sweep::{SIZING, lines, mini};
use crate::prism::{imported, script};

/// The most the estimate may exceed the cells of the plan and of a kind (the W6-11 end test).
const MAX_RATIO: f64 = 1.25;

fn serial(s: &str) -> u64 {
    s.rsplit('#').next().and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// `(volumes, cells, [(representative volume, its estimate alone, its cells)])` of a kind.
type Row = (u64, u64, Vec<(u64, u64, u64)>);

/// The rows per kind, the estimate and the cells of the whole plan.
fn measure() -> (BTreeMap<String, Row>, u64, u64) {
    let mut s = imported(&mini());
    let v = script(
        &mut s,
        &format!(
            "{SIZING}let au = mesh.auto(strategy: \"prism\")\nlet pl = mesh.plan(targets: all volumes)\nprint \"est_all\", pl.estimated_cells\n\
             let m = mesh.run(targets: all volumes)\nlet ran = mesh.plan(mesh: m.mesh[0])\n\
             for en in ran.entities {{\n  if en.kind == \"volume\" {{\n    print \"act\", en.target, en.scheme, en.cells\n  }}\n  if en.kind == \"surface\" {{\n    print \"face\", en.target, en.how, en.scheme\n  }}\n}}\n"
        ),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let est_all: u64 = lines(&out, "est_all ").next().and_then(|x| x.parse().ok()).unwrap_or_else(|| panic!("no est_all in {out}"));
    // Cells and scheme of every volume; how every face is meshed.
    let mut act: BTreeMap<u64, (String, u64)> = BTreeMap::new();
    for l in lines(&out, "act ") {
        let w: Vec<&str> = l.split_whitespace().collect();
        if w.len() == 3 {
            act.insert(serial(w[0]), (w[1].to_owned(), w[2].parse().unwrap_or(0)));
        }
    }
    let mut face: BTreeMap<u64, (String, String)> = BTreeMap::new();
    for l in lines(&out, "face ") {
        let w: Vec<&str> = l.split_whitespace().collect();
        if w.len() == 3 {
            face.insert(serial(w[0]), (w[1].to_owned(), w[2].to_owned()));
        }
    }
    // Kinds, from the faces of each volume.
    let faces_of: BTreeMap<u64, Vec<u64>> = {
        let st = s.workspace().state();
        let ml = st.layer::<ModelLayer>().expect("model");
        let topo = ml.topo();
        topo.cells(Dim::Volume)
            .iter()
            .map(|&v: &EntityId| (v.serial(), topo.volume_faces(v).iter().map(|f| f.serial()).collect()))
            .collect()
    };
    let kind_of = |v: u64| -> &'static str {
        if act.get(&v).is_none_or(|(sch, _)| sch != "sweep") {
            return "other";
        }
        let fs: Vec<&(String, String)> = faces_of.get(&v).into_iter().flatten().filter_map(|f| face.get(f)).collect();
        if fs.iter().any(|(how, _)| how == "assembled") {
            "assembled"
        } else if fs.iter().any(|(_, sch)| sch == "trimesh") {
            "own"
        } else {
            "copy"
        }
    };
    let mut kinds: BTreeMap<&str, BTreeSet<u64>> = BTreeMap::new();
    for v in act.keys() {
        kinds.entry(kind_of(*v)).or_default().insert(*v);
    }
    // Per kind: the plan of two of its volumes, each alone in a fresh session (a volume planned
    // alone has its own estimate; in a session that holds the other volumes' assignments it has
    // not), against the cells of its own mesh (not the cells it has in the mesh of all: there a cap can be assembled
    // from a neighbour's finer faces, which a plan of the volume alone does not know).
    let mut rows = BTreeMap::new();
    for (k, vs) in &kinds {
        let cells: u64 = vs.iter().map(|v| act[v].1).sum();
        let first = *vs.iter().next().expect("kind has a volume");
        let biggest = *vs.iter().max_by_key(|v| (act[v].1, std::cmp::Reverse(**v))).expect("kind has a volume");
        let reps: BTreeSet<u64> = [first, biggest].into_iter().collect();
        let mut reps_row = Vec::new();
        for r in reps {
            let mut one = imported(&mini());
            let o = script(
                &mut one,
                &format!(
                    "{SIZING}let sel = [Volume#{r}]\nlet a1 = mesh.auto(strategy: \"prism\", targets: sel)\nlet p1 = mesh.plan(targets: sel)\nprint \"st\", p1.status\nif p1.status == \"will_run\" {{\n  print \"est\", p1.estimated_cells\n  let m1 = mesh.run(targets: sel)\n  let mi = mesh.info(mesh: m1.mesh[0])\n  print \"cells\", mi.cells\n}}\nif p1.status == \"infeasible\" {{\n  print \"why\", p1.failure.message\n}}\n"
                ),
            );
            let o = o["output"].as_str().unwrap_or_default().to_owned();
            let e: u64 =
                lines(&o, "est ").next().and_then(|x| x.parse().ok()).unwrap_or_else(|| panic!("no estimate for Volume#{r} ({k}) in {o}"));
            let c: u64 =
                lines(&o, "cells ").next().and_then(|x| x.parse().ok()).unwrap_or_else(|| panic!("no cells for Volume#{r} in {o}"));
            reps_row.push((r, e, c));
        }
        rows.insert((*k).to_owned(), (vs.len() as u64, cells, reps_row));
    }
    (rows, est_all, act.values().map(|a| a.1).sum())
}

/// The kinds, their volumes and cells in the mesh of all, and per representative volume (lowest id,
/// then the one with the most cells) the estimate and the cells of its own mesh. Counts that move
/// by design with the estimate; the ratio of a volume is `estimate / cells`.
/// A kind, its volumes, its cells, and its representatives `(volume, estimate, cells)`.
type Pin = (&'static str, u64, u64, &'static [(u64, u64, u64)]);
const PINS: &[Pin] = &[
    ("assembled", 90, 377_824, &[(84, 483, 430), (527, 34_304, 29_367)]),
    ("copy", 231, 414_325, &[(82, 967, 860), (849, 15_934, 14_274)]),
    ("own", 50, 216_808, &[(220, 535, 416), (865, 16_164, 13_182)]),
];
/// The estimate and the cells of the plan of all 371 volumes.
const PLAN: (u64, u64) = (1_162_793, 1_008_957);

#[test]
fn the_mini_beavrs_estimate_is_an_upper_bound_per_volume_kind_and_within_the_factor() {
    let (rows, est_all, cells_all) = measure();
    println!("plan: estimate {est_all} cells {cells_all} ratio {:.3}", est_all as f64 / cells_all as f64);
    for (k, (n, c, reps)) in &rows {
        println!("kind {k}: {n} volumes, {c} cells; representatives (volume, estimate, cells) {reps:?}");
    }
    assert_eq!(rows.values().map(|r| r.0).sum::<u64>(), 371);
    // Criteria: never below the cells, for the plan and for every representative volume; the plan is
    // within MAX_RATIO of its cells.
    assert!(est_all >= cells_all, "the plan estimate {est_all} is below the {cells_all} cells");
    assert!(est_all as f64 <= MAX_RATIO * cells_all as f64, "the plan estimate {est_all} is above {MAX_RATIO} times the {cells_all} cells");
    for (k, (_, _, reps)) in &rows {
        for (v, e, c) in reps {
            assert!(e >= c, "kind {k}, Volume#{v}: estimate {e} below the {c} cells");
        }
    }
    // Pins (counts).
    assert_eq!((est_all, cells_all), PLAN, "plan estimate and cells");
    assert_eq!(rows.len(), PINS.len(), "kinds: {:?}", rows.keys().collect::<Vec<_>>());
    for (k, n, c, reps) in PINS {
        let (rn, rc, rreps) = rows.get(*k).unwrap_or_else(|| panic!("no kind {k}"));
        assert_eq!((*rn, *rc), (*n, *c), "kind {k}: volumes and cells");
        assert_eq!(rreps.as_slice(), *reps, "kind {k}: (volume, estimate, cells) of the representatives");
    }
}
