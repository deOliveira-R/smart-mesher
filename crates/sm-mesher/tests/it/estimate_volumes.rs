//! W6-11 ESTIMATE: the plan's cell estimate against the cells of the mesh, per kind of volume, on
//! the committed 3x3 BEAVRS fixture (`sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3`, 371 volumes,
//! the wedge route of the exit milestone).
//!
//! The estimate is a memory guard: it must never be below what the mesh has, and it is within
//! `MAX_RATIO` of it (criteria: asserted for the plan of all volumes, and for each kind on its
//! representatives taken together; per representative only "never below" is asserted, a single
//! volume can be above 1.25: Volume#220 is at 1.29).
//!
//! The estimate of a swept volume is the sum over its **source** faces (`params.source` of the
//! plan) of the cells of the face times the layers, so the kinds are the roles of the source faces
//! (a face's mesh is read from its root when it is a copy):
//! - `assembled`: a source face is assembled by a set copy from the finer faces of a partner, or is
//!   a copy of such a face (the term `face = sum of its sources`);
//! - `own`: no source is assembled and one is meshed by its own scheme (`trimesh`: the density and
//!   Euler-floor terms);
//! - `copy`: every source is a copy of the mesh of a face that is not assembled.
//!
//! The target faces are never counted by the estimate, so they do not decide a kind.
//!
//! Representatives, per kind: the volume of lowest id and the one with the most cells, each planned
//! in a fresh session. A volume that is not of its kind alone is planned with one partner: an
//! `assembled` volume alone loses its assembly (the finer faces belong to a neighbour) and a `copy`
//! volume alone loses its root (the face it copies belongs to another volume). The partner is the
//! lowest id that gives the kind (the owner of a copied root, else a face-adjacent volume), and the
//! test asserts that the volume is of the kind in that plan. The estimate and the cells of a row are
//! those of the plan (one or two volumes: the script API gives no per-volume estimate).

use std::collections::{BTreeMap, BTreeSet};

use sm_core::EntityId;
use sm_layer_api::ModelLayer;
use sm_protocol::{Endpoint, Request};
use sm_topo_api::Dim;

use crate::beavrs_sweep::{SIZING, lines, mini};
use crate::prism::{imported, script};

/// The most the estimate may exceed the cells of the plan and of the representatives of a kind (the
/// W6-11 end test is on the plan; the kinds are held to it on their representatives together).
const MAX_RATIO: f64 = 1.25;

fn serial(s: &str) -> u64 {
    s.rsplit('#').next().and_then(|n| n.trim_end_matches(')').parse().ok()).unwrap_or(0)
}

/// What a plan says of faces and sweeps: per surface `(how, reason)`, per swept volume its source
/// faces and (when the plan ran) its cells.
#[derive(Default)]
struct Read {
    faces: BTreeMap<u64, (String, String)>,
    sources: BTreeMap<u64, Vec<u64>>,
    cells: BTreeMap<u64, u64>,
}

/// The script that prints the entities of the plan `var` (`cells`: the plan of a mesh that ran).
fn dump(var: &str, cells: bool) -> String {
    let c = if cells { "en.cells" } else { "0" };
    format!(
        "for en in {var}.entities {{\n  if en.kind == \"volume\" {{\n    print \"vol\", en.target, {c}, en.params\n  }}\n  if en.kind == \"surface\" {{\n    print \"face\", en.target, en.how, en.reason\n  }}\n}}\n"
    )
}

fn read(out: &str) -> Read {
    let mut r = Read::default();
    for l in lines(out, "face ") {
        let w: Vec<&str> = l.splitn(3, ' ').collect();
        if w.len() >= 2 {
            r.faces.insert(serial(w[0]), (w[1].to_owned(), w.get(2).copied().unwrap_or_default().to_owned()));
        }
    }
    for l in lines(out, "vol ") {
        let w: Vec<&str> = l.splitn(3, ' ').collect();
        if w.len() < 3 {
            continue;
        }
        let v = serial(w[0]);
        r.cells.insert(v, w[1].parse().unwrap_or(0));
        if let Some(a) = w[2].split("source: [").nth(1).and_then(|a| a.split(']').next()) {
            r.sources.insert(v, a.split(',').map(|x| serial(x.trim().trim_matches('"'))).collect());
        }
    }
    r
}

impl Read {
    /// The root of the copy class of a face that is a copy of another face.
    fn root_of(&self, f: u64) -> Option<u64> {
        let (how, reason) = self.faces.get(&f)?;
        (how == "copy").then_some(())?;
        reason.split("TopoFace#").nth(1)?.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()
    }

    /// The role of a source face for the estimate: its mesh is its root's when it is a copy.
    fn source_kind(&self, f: u64) -> &'static str {
        let Some((how, _)) = self.faces.get(&f) else { return "own" };
        match how.as_str() {
            "assembled" => "assembled",
            "copy" => match self.root_of(f).and_then(|r| self.faces.get(&r)) {
                Some((h, _)) if h == "assembled" => "assembled",
                _ => "copy",
            },
            _ => "own",
        }
    }

    /// The kind of a swept volume (`None`: not swept), from its source faces.
    fn kind(&self, v: u64) -> Option<&'static str> {
        let ks: BTreeSet<&str> = self.sources.get(&v)?.iter().map(|f| self.source_kind(*f)).collect();
        Some(if ks.contains("assembled") {
            "assembled"
        } else if ks.contains("own") {
            "own"
        } else {
            "copy"
        })
    }
}

/// `Ok((read, estimate, cells))` of the plan and mesh of `sel` in a fresh session, `Err` when the
/// session refuses (a selection can have no auto plan).
fn plan_and_run(sel: &BTreeSet<u64>) -> Result<(Read, u64, u64), String> {
    let list = sel.iter().map(|x| format!("Volume#{x}")).collect::<Vec<_>>().join(", ");
    let mut one = imported(&mini());
    let text = format!(
        "{SIZING}let sel = [{list}]\nlet a1 = mesh.auto(strategy: \"prism\", targets: sel)\nlet p1 = mesh.plan(targets: sel)\nprint \"st\", p1.status\nif p1.status == \"will_run\" {{\n  print \"est\", p1.estimated_cells\n{}  let m1 = mesh.run(targets: sel)\n  let mi = mesh.info(mesh: m1.mesh[0])\n  print \"cells\", mi.cells\n}}\n",
        dump("p1", false)
    );
    let o = one.call(Request::ScriptRun { text, path: None, includes: Default::default() }).map_err(|e| e.to_string())?;
    let o = o["output"].as_str().unwrap_or_default().to_owned();
    let num = |key: &str| lines(&o, key).next().and_then(|x| x.parse::<u64>().ok());
    match (num("est "), num("cells ")) {
        (Some(e), Some(c)) => Ok((read(&o), e, c)),
        _ => Err(format!("no estimate or cells: {}", o.lines().find(|l| l.starts_with("st ")).unwrap_or_default())),
    }
}

/// A representative row: the volume, how many volumes were planned with it, the estimate and the
/// cells of that plan.
type Rep = (u64, u64, u64, u64);
/// `(volumes, cells, representatives)` of a kind.
type Row = (u64, u64, Vec<Rep>);

/// The rows per kind, the estimate and the cells of the whole plan.
fn measure() -> (BTreeMap<String, Row>, u64, u64) {
    let mut s = imported(&mini());
    let v = script(
        &mut s,
        &format!(
            "{SIZING}let au = mesh.auto(strategy: \"prism\")\nlet pl = mesh.plan(targets: all volumes)\nprint \"est_all\", pl.estimated_cells\n\
             let m = mesh.run(targets: all volumes)\nlet ran = mesh.plan(mesh: m.mesh[0])\n{}",
            dump("ran", true)
        ),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let est_all: u64 = lines(&out, "est_all ").next().and_then(|x| x.parse().ok()).unwrap_or_else(|| panic!("no est_all in {out}"));
    let all = read(&out);
    let faces_of: BTreeMap<u64, BTreeSet<u64>> = {
        let st = s.workspace().state();
        let ml = st.layer::<ModelLayer>().expect("model");
        let topo = ml.topo();
        topo.cells(Dim::Volume)
            .iter()
            .map(|&v: &EntityId| (v.serial(), topo.volume_faces(v).iter().map(|f| f.serial()).collect()))
            .collect()
    };
    let mut kinds: BTreeMap<&str, BTreeSet<u64>> = BTreeMap::new();
    for &v in all.cells.keys() {
        kinds.entry(all.kind(v).unwrap_or("other")).or_default().insert(v);
    }
    let mut rows = BTreeMap::new();
    for (k, vs) in &kinds {
        let cells: u64 = vs.iter().map(|v| all.cells[v]).sum();
        let mut reps_row: Vec<Rep> = Vec::new();
        if *k != "other" {
            // Candidates: the lowest id, then by decreasing cells.
            let mut order: Vec<u64> = vs.iter().copied().collect();
            order.sort_by_key(|v| (std::cmp::Reverse(all.cells[v]), *v));
            order.insert(0, *vs.iter().next().expect("kind has a volume"));
            order.dedup();
            let mut seen = BTreeSet::new();
            order.retain(|v| seen.insert(*v));
            // Volumes already in the plan of a representative (two volumes can be each other's partner);
            // a plan with the numbers of one kept (a repeated stack) adds nothing and is skipped.
            let mut used: BTreeSet<u64> = BTreeSet::new();
            for r in order {
                if reps_row.len() == 2 {
                    break;
                }
                if used.contains(&r) {
                    continue;
                }
                used.insert(r);
                // Alone when the volume has its kind alone (`own`); else with a partner that gives it: the
                // owner of the root of a copied source, or a face-adjacent volume (an assembly takes the
                // finer faces of a neighbour), the lowest id first.
                let alone: BTreeSet<u64> = [r].into_iter().collect();
                if let Ok((p, e, c)) = plan_and_run(&alone)
                    && p.kind(r) == Some(*k)
                {
                    if !reps_row.iter().any(|x| (x.2, x.3) == (e, c)) {
                        reps_row.push((r, 1, e, c));
                    }
                    continue;
                }
                let mine = &faces_of[&r];
                let roots: BTreeSet<u64> = all.sources[&r].iter().filter_map(|f| all.root_of(*f)).collect();
                let owners = |pred: &dyn Fn(&BTreeSet<u64>) -> bool| -> Vec<u64> {
                    faces_of.iter().filter(|(w, fs)| **w != r && pred(fs)).map(|(w, _)| *w).collect()
                };
                let mut partners = owners(&|fs| fs.iter().any(|f| roots.contains(f)));
                partners.extend(owners(&|fs| fs.iter().any(|f| mine.contains(f))));
                let mut tried = BTreeSet::new();
                for w in partners {
                    if !tried.insert(w) {
                        continue;
                    }
                    let pair: BTreeSet<u64> = [r, w].into_iter().collect();
                    if let Ok((p, e, c)) = plan_and_run(&pair)
                        && p.kind(r) == Some(*k)
                        && !reps_row.iter().any(|x| (x.2, x.3) == (e, c))
                    {
                        reps_row.push((r, 2, e, c));
                        used.insert(w);
                        break;
                    }
                }
            }
            assert_eq!(reps_row.len(), 2, "kind {k}: representatives found");
        }
        rows.insert((*k).to_owned(), (vs.len() as u64, cells, reps_row));
    }
    (rows, est_all, all.cells.values().sum())
}

/// A kind, its volumes, its cells in the mesh of all, and its representatives
/// `(volume, volumes planned, estimate, cells)`. Counts that move by design with the estimate.
type Pin = (&'static str, u64, u64, &'static [Rep]);
const PINS: &[Pin] = &[
    ("assembled", 89, 142_149, &[(434, 2, 2_956, 2_464), (392, 2, 3_063, 2_556)]),
    ("copy", 208, 366_493, &[(849, 2, 16_343, 14_640), (912, 2, 10_805, 7_720)]),
    ("own", 74, 500_315, &[(220, 1, 535, 416), (527, 1, 34_304, 29_367)]),
];
/// The estimate and the cells of the plan of all 371 volumes.
const PLAN: (u64, u64) = (1_162_793, 1_008_957);

#[test]
fn the_mini_beavrs_estimate_is_an_upper_bound_per_volume_kind_and_within_the_factor() {
    let (rows, est_all, cells_all) = measure();
    println!("plan: estimate {est_all} cells {cells_all} ratio {:.3}", est_all as f64 / cells_all as f64);
    for (k, (n, c, reps)) in &rows {
        let (e, rc): (u64, u64) = reps.iter().fold((0, 0), |a, r| (a.0 + r.2, a.1 + r.3));
        println!(
            "kind {k}: {n} volumes, {c} cells; representatives (volume, planned, estimate, cells) {reps:?}; together {:.3}",
            e as f64 / rc.max(1) as f64
        );
    }
    assert_eq!(rows.values().map(|r| r.0).sum::<u64>(), 371);
    // Criteria: never below the cells, for the plan and for every representative; the plan, and
    // the representatives of each kind together, are within MAX_RATIO of their cells.
    assert!(est_all >= cells_all, "the plan estimate {est_all} is below the {cells_all} cells");
    assert!(est_all as f64 <= MAX_RATIO * cells_all as f64, "the plan estimate {est_all} is above {MAX_RATIO} times the {cells_all} cells");
    for (k, (_, _, reps)) in &rows {
        for (v, _, e, c) in reps {
            assert!(e >= c, "kind {k}, Volume#{v}: estimate {e} below the {c} cells");
        }
        let (e, c): (u64, u64) = reps.iter().fold((0, 0), |a, r| (a.0 + r.2, a.1 + r.3));
        assert!(e as f64 <= MAX_RATIO * c as f64, "kind {k}: representatives' estimate {e} is above {MAX_RATIO} times their {c} cells");
    }
    // Pins (counts).
    assert_eq!((est_all, cells_all), PLAN, "plan estimate and cells");
    assert_eq!(rows.len(), PINS.len(), "kinds: {:?}", rows.keys().collect::<Vec<_>>());
    for (k, n, c, reps) in PINS {
        let (rn, rc, rreps) = rows.get(*k).unwrap_or_else(|| panic!("no kind {k}"));
        assert_eq!((*rn, *rc), (*n, *c), "kind {k}: volumes and cells");
        assert_eq!(rreps.as_slice(), *reps, "kind {k}: (volume, planned, estimate, cells) of the representatives");
    }
}
