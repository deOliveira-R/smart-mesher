//! W5 INT-TOOLS-WIRE on the reference-corpus decks (W4-REFCORPUS): `openmc-cone-torus` imports with
//! analytic volumes and its 600 membership points equal the analytic tracker's; `openmc-triso-lattice`
//! is refused with a typed kernel error (concentric spheres, see `tools_wire.rs`).
//!
//! Gated on the corpus (`SM_REFCORPUS_DIR`, else `~/.cache/smart-mesh/refcorpus`): without it the
//! tests print a note and pass.
use crate::common;

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::path::PathBuf;

use common::*;
use sm_boolean::{PointLocation, locate_point};
use sm_core::{EntityId, Point3};
use sm_csgio::{ImportOptions, ImportedCsg, openmc};
use sm_model_api::Domain;
use sm_rt_api::{BuildOptions, Scratch, Tracker};
use sm_testkit::surf3::SplitMix64;

fn corpus() -> Option<PathBuf> {
    let d = std::env::var_os("SM_REFCORPUS_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache/smart-mesh/refcorpus")))?;
    d.is_dir().then_some(d)
}

/// `(geometry, materials)` of a corpus deck, or `None` (a note is printed) without the corpus.
fn deck(id: &str) -> Option<(String, String)> {
    let Some(dir) = corpus() else {
        eprintln!("{id}: no reference corpus (SM_REFCORPUS_DIR); skipped");
        return None;
    };
    let read = |f: &str| std::fs::read_to_string(dir.join(id).join(f)).ok();
    let (g, m) = (read("geometry.xml"), read("materials.xml"));
    if g.is_none() {
        eprintln!("{id}: not in the corpus; skipped");
    }
    Some((g?, m?))
}

fn close(what: &str, got: f64, want: f64, tol: f64) {
    assert!((got - want).abs() <= tol * want.abs().max(1.0), "{what}: {got} vs analytic {want}");
}

#[test]
fn the_cone_torus_deck_imports_with_analytic_volumes_and_the_tracker_membership() {
    let Some((g, m)) = deck("openmc-cone-torus") else { return };
    let mut r = Rig::new();
    let d = r.import(&g, Some(&m)).unwrap_or_else(|e| panic!("{e}"));
    assert!(sm_topo_api::validate(r.topo()).is_empty(), "topo.validate");
    let volumes = d.outputs["deck_volumes"].clone();
    let mut blocks: BTreeMap<EntityId, String> = BTreeMap::new();
    let mut by: BTreeMap<String, f64> = BTreeMap::new();
    for c in r.model().colors().filter(|c| c.domain == Domain::Volume) {
        for v in r.model().volumes_of_color(c.id) {
            if volumes.contains(&v) {
                blocks.insert(v, c.name.clone());
                *by.entry(c.name.clone()).or_default() += r.volume(v);
            }
        }
    }
    // Cell 1: the frustum r = 0.5 z, z in [1, 4] (UO2 3.1%); cell 2: the ring torus R = 1.5, r = 0.4
    // (Zircaloy); cell 3: the ball r = 0.8 (Helium); cell 4 fills the 12 x 12 x 5 box.
    let (frustum, torus, ball) = (PI * 3.0 / 3.0 * (0.25 + 1.0 + 4.0), 2.0 * PI * PI * 1.5 * 0.16, 4.0 / 3.0 * PI * 0.512);
    close("frustum", by["UO2 3.1%"], frustum, 1e-9);
    close("torus", by["Zircaloy"], torus, 1e-9);
    close("ball", by["Helium"], ball, 1e-9);
    close("water", by["Borated water"], 720.0 - frustum - torus - ball, 1e-9);

    // 600 points uniform in the hull of the volumes, seeded from the deck's content hash.
    let ir = openmc::import(&g, Some(&m)).unwrap();
    let csg = ImportedCsg::import(&ir, &ImportOptions::default()).unwrap();
    let seed = csg.content_hash().0 as u64;
    let tracker = csg.tracker(&BuildOptions::default()).unwrap().0;
    let q = sm_op_api::QuietControl::new();
    let boxes: Vec<([f64; 3], [f64; 3])> = volumes
        .iter()
        .map(|v| {
            let out =
                r.s.engine()
                    .run_query(r.s.state(), "model.measure", &serde_json::json!({ "entity": v.to_string() }), &q.control())
                    .expect("model.measure");
            let a = |k: &str| {
                let a = out["bbox"][k].as_array().unwrap();
                [a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_f64().unwrap()]
            };
            (a("lo"), a("hi"))
        })
        .collect();
    let lo = [0, 1, 2].map(|a| boxes.iter().map(|b| b.0[a]).fold(f64::INFINITY, f64::min));
    let hi = [0, 1, 2].map(|a| boxes.iter().map(|b| b.1[a]).fold(f64::NEG_INFINITY, f64::max));
    let mut rng = SplitMix64(seed);
    let mut sc = Scratch::new();
    let (mut decided, mut undecided, mut contested, mut disagreements) = (0, 0, 0, Vec::new());
    for _ in 0..600 {
        let p = [0, 1, 2].map(|a| lo[a] + (hi[a] - lo[a]) * 0.5 * (rng.unit() + 1.0));
        let pt = Point3::new(p[0], p[1], p[2]);
        let (mut inside, mut on) = (Vec::new(), false);
        for (v, (l, h)) in volumes.iter().zip(&boxes) {
            if !(0..3).all(|k| p[k] >= l[k] - 1e-3 && p[k] <= h[k] + 1e-3) {
                continue;
            }
            match locate_point(r.topo(), *v, pt) {
                Ok(PointLocation::In) => inside.push(*v),
                Ok(PointLocation::Out) => {}
                Ok(PointLocation::On) | Err(_) => on = true,
            }
        }
        if inside.len() > 1 {
            contested += 1;
        }
        if on {
            undecided += 1;
            continue;
        }
        decided += 1;
        let l = tracker.locate(pt, None, None, &mut sc).unwrap();
        let want = tracker.regions().get(l.region).map(|reg| reg.name.clone());
        let got = inside.first().map(|v| blocks[v].clone());
        if want != got {
            disagreements.push(format!("{p:?}: tracker {want:?}, B-rep {got:?}"));
        }
    }
    eprintln!("openmc-cone-torus: {decided} decided, {undecided} undecided, {contested} contested, {} disagreements", disagreements.len());
    assert!(disagreements.is_empty(), "{disagreements:?}");
    assert!(contested == 0 && decided >= 595 && undecided <= 5, "{decided} decided, {undecided} undecided, {contested} contested");
}

/// `openmc-triso-lattice` (concentric spheres in a lattice) was a `csg.kernel` refusal (W6-BL-2, the
/// sphere-centre projection); with that fixed in sm-boolean it imports with a valid topology. The
/// analytic shell volumes are checked in `tools_wire::concentric_spheres_have_shell_volumes`.
#[test]
fn the_triso_deck_imports_since_the_sphere_centre_projection_is_fixed() {
    let Some((g, m)) = deck("openmc-triso-lattice") else { return };
    let mut r = Rig::new();
    let d = r.import(&g, Some(&m)).unwrap_or_else(|e| panic!("{e}"));
    assert!(sm_topo_api::validate(r.topo()).is_empty(), "topo.validate");
    assert!(!d.outputs["deck_volumes"].is_empty());
}
