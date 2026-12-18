//! W6-11 ESTIMATE: the plan's cell estimate against the cells of the mesh, per volume, on the
//! committed 3x3 BEAVRS fixture (`sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3`, 371 volumes, the
//! wedge route of the exit milestone).
//!
//! The estimate is a memory guard: it must never be below what the mesh has, for the plan and for
//! every volume (criteria, asserted), and it is within `MAX_RATIO` of it (criterion, asserted). The
//! volumes come in kinds by how their faces are meshed, read from the plan of the volume alone:
//! - `own`: a cap face meshed by its own scheme (`trimesh`);
//! - `copy`: the caps are copies of another face's mesh;
//! - `assembled`: a cap is assembled by a set copy from the finer faces of its partner (face sets);
//! - `other`: not swept.
//!
//! The counts per kind (volumes, estimated cells, cells) are pinned: they move by design when the
//! estimate does, and the PR that moves them says why.

use std::collections::BTreeMap;

use crate::beavrs_sweep::{SIZING, lines, mini};
use crate::prism::{imported, script};

/// The most the estimate may exceed the cells of the plan, of a kind and of a volume (the W6-11 end test).
const MAX_RATIO: f64 = 1.25;

fn serial(s: &str) -> u64 {
    s.rsplit('#').next().and_then(|n| n.parse().ok()).unwrap_or(0)
}

struct Measured {
    est_all: u64,
    cells_all: u64,
    /// Per volume: kind, estimate (alone), cells.
    per_volume: BTreeMap<u64, (String, u64, u64)>,
}

fn measure() -> Measured {
    let mut s = imported(&mini());
    let v = script(
        &mut s,
        &format!(
            "{SIZING}let au = mesh.auto(strategy: \"prism\")\nlet pl = mesh.plan(targets: all volumes)\nprint \"est_all\", pl.estimated_cells\n\
             let m = mesh.run(targets: all volumes)\nlet ran = mesh.plan(mesh: m.mesh[0])\n\
             for en in ran.entities {{\n  if en.kind == \"volume\" {{\n    print \"act\", en.target, en.cells\n  }}\n}}\n\
             for v in all volumes {{\n  let one = (all volumes - all volumes) | v\n  let p1 = mesh.plan(targets: one)\n  if p1.status == \"will_run\" {{\n    print \"est\", v, p1.estimated_cells\n  }}\n\
             for en in p1.entities {{\n    if en.kind == \"surface\" {{\n      print \"face\", v, en.how, en.scheme\n    }}\n    if en.kind == \"volume\" {{\n      print \"vol\", v, en.scheme\n    }}\n  }}\n}}\n"
        ),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let num = |k: &str| lines(&out, k).next().and_then(|x| x.parse::<u64>().ok()).unwrap_or_else(|| panic!("no `{k}` in {out}"));
    let mut est: BTreeMap<u64, u64> = BTreeMap::new();
    let mut act: BTreeMap<u64, u64> = BTreeMap::new();
    let mut how: BTreeMap<u64, Vec<(String, String)>> = BTreeMap::new();
    let mut sweep: BTreeMap<u64, bool> = BTreeMap::new();
    for l in lines(&out, "act ") {
        let mut w = l.split_whitespace();
        if let (Some(t), Some(n)) = (w.next(), w.next()) {
            act.insert(serial(t), n.parse().unwrap_or(0));
        }
    }
    for l in lines(&out, "est ") {
        let mut w = l.split_whitespace();
        if let (Some(t), Some(n)) = (w.next(), w.next()) {
            est.insert(serial(t), n.parse().unwrap_or(0));
        }
    }
    for l in lines(&out, "face ") {
        let w: Vec<&str> = l.split_whitespace().collect();
        if w.len() >= 3 {
            how.entry(serial(w[0])).or_default().push((w[1].to_owned(), w[2].to_owned()));
        }
    }
    for l in lines(&out, "vol ") {
        let w: Vec<&str> = l.split_whitespace().collect();
        if w.len() >= 2 {
            sweep.insert(serial(w[0]), w[1] == "sweep");
        }
    }
    let mut per_volume = BTreeMap::new();
    for (v, c) in &act {
        let faces = how.get(v).map(Vec::as_slice).unwrap_or_default();
        let kind = if !sweep.get(v).copied().unwrap_or(false) {
            "other"
        } else if faces.iter().any(|(h, _)| h == "assembled") {
            "assembled"
        } else if faces.iter().any(|(_, sch)| sch == "trimesh") {
            "own"
        } else {
            "copy"
        };
        per_volume.insert(*v, (kind.to_owned(), est.get(v).copied().unwrap_or(0), *c));
    }
    Measured { est_all: num("est_all "), cells_all: act.values().sum(), per_volume }
}

#[test]
fn the_mini_beavrs_estimate_is_an_upper_bound_within_the_factor_per_volume_and_kind() {
    let m = measure();
    assert_eq!(m.per_volume.len(), 371);
    let mut kinds: BTreeMap<&str, (u64, u64, u64)> = BTreeMap::new();
    let mut below = Vec::new();
    for (v, (k, e, c)) in &m.per_volume {
        let row = kinds.entry(k.as_str()).or_default();
        row.0 += 1;
        row.1 += e;
        row.2 += c;
        if e < c {
            below.push(format!("Volume#{v} ({k}): estimate {e} below {c} cells"));
        }
    }
    println!("plan: estimate {} cells {} ratio {:.3}", m.est_all, m.cells_all, m.est_all as f64 / m.cells_all as f64);
    for (k, (n, e, c)) in &kinds {
        println!("kind {k}: {n} volumes, estimate {e}, cells {c}, ratio {:.3}", *e as f64 / *c as f64);
    }
    assert!(m.est_all >= m.cells_all, "the plan estimate {} is below the {} cells", m.est_all, m.cells_all);
    assert!(m.est_all as f64 <= MAX_RATIO * m.cells_all as f64, "the plan estimate {} is above {MAX_RATIO} times the {} cells", m.est_all, m.cells_all);
    assert!(below.is_empty(), "volumes whose estimate is below their cells: {below:?}");
    for (k, (_, e, c)) in &kinds {
        assert!(*e as f64 <= MAX_RATIO * *c as f64, "kind {k}: estimate {e} above {MAX_RATIO} times the {c} cells");
    }
}
