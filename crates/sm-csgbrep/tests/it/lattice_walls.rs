//! W6-BL-26: lattice elements of one universe disagree on the subdivision of their walls.
//!
//! A BEAVRS-like lattice (the cells, surfaces and 1.25984 pitch of `ref_beavrs_assembly`, a small
//! array) imported with prototype reuse used to be refused with `csg.merge`: the prototype of the
//! fuel universe has an extra vertex where a grid-strap plane meets the box wall on one wall and
//! not on the opposite one, so a prototype and its translate overlap without matching boundaries.
//! The importer now gives the walls of all prototypes one subdivision before it copies them
//! (`sm_csgbrep::walls`). The model must be the one the flat partition gives.
use crate::common;
use common::*;
use core::f64::consts::PI;
use sm_csgbrep::OpenmcOptions;
use sm_model_api::{Domain, Tolerance};
use sm_topo_api::Dim;
use std::collections::BTreeMap;

const PITCH: f64 = 1.25984;
/// Top of the short test deck: it holds the grid at 98 to 104 cm and the fuel from 36.748 cm.
const ZTOP: f64 = 110.0;
const FUEL_Z0: f64 = 36.748;

fn flat() -> Option<OpenmcOptions> {
    Some(OpenmcOptions { reuse_lattices: Some(false), ..Default::default() })
}

/// Replace the text between `open` and `close` (the first occurrence) by `new`.
fn between(s: &str, open: &str, close: &str, new: &str) -> String {
    let a = s.find(open).unwrap_or_else(|| panic!("{open}")) + open.len();
    let b = a + s[a..].find(close).unwrap_or_else(|| panic!("{close}"));
    format!("{}{new}{}", &s[..a], &s[b..])
}

/// The coefficient of surface `id` set to `v`.
fn set_surface(s: &str, id: u32, v: f64) -> String {
    let at = s.find(&format!("<surface id=\"{id}\"")).unwrap_or_else(|| panic!("surface {id}"));
    let c = at + s[at..].find("coeffs=\"").unwrap() + "coeffs=\"".len();
    let e = c + s[c..].find('"').unwrap();
    format!("{}{v:?}{}", &s[..c], &s[e..])
}

/// The BEAVRS assembly deck with an `n x n` lattice (rows of universe ids, top row first as in the
/// deck) in the box `z in [0, ZTOP]`.
fn beavrs_lattice(n: usize, rows: &[&str]) -> String {
    let g = fixture("ref_beavrs_assembly", "geometry.xml");
    let h = n as f64 * PITCH / 2.0;
    let mut s = between(&g, "<dimension>", "</dimension>", &format!("{n} {n}"));
    s = between(&s, "<lower_left>", "</lower_left>", &format!("{:?} {:?}", -h, -h));
    s = between(&s, "<universes>", "</universes>", &format!("\n{}\n", rows.join("\n")));
    for (id, v) in [(150, -h), (151, h), (152, -h), (153, h), (155, ZTOP)] {
        s = set_surface(&s, id, v);
    }
    s
}

/// Per block (material) volume sum, and the shared / boundary face counts of the deck volumes.
struct Facts {
    volumes: usize,
    faces: usize,
    shared: usize,
    boundary: usize,
    by_block: BTreeMap<String, f64>,
    /// The codes of the `model.validate` errors, with how often each occurs.
    errors: BTreeMap<String, usize>,
}

fn facts(r: &Rig, d: &sm_op_api::Delta) -> Facts {
    let topo = r.topo();
    let mut faces = std::collections::BTreeSet::new();
    for &v in &d.outputs["deck_volumes"] {
        faces.extend(topo.volume_faces(v).iter().copied());
    }
    let (mut shared, mut boundary) = (0, 0);
    for &f in &faces {
        match topo.coboundary(f).iter().filter(|i| topo.dim_of(i.cell) == Some(Dim::Volume)).count() {
            2 => shared += 1,
            1 => boundary += 1,
            n => panic!("face {f:?} is used by {n} volumes"),
        }
    }
    let mut by_block = BTreeMap::new();
    for c in r.model().colors().filter(|c| c.domain == Domain::Volume) {
        let s: f64 = r.model().volumes_of_color(c.id).iter().filter(|v| d.outputs["deck_volumes"].contains(v)).map(|&v| r.volume(v)).sum();
        by_block.insert(c.name.clone(), s);
    }
    let mut errors = BTreeMap::new();
    for i in sm_model_api::validate(r.model(), r.topo(), Tolerance::default())
        .issues
        .iter()
        .filter(|i| i.severity == sm_model_api::Severity::Error)
    {
        *errors.entry(format!("{:?}", i.code)).or_default() += 1;
    }
    Facts { volumes: d.outputs["deck_volumes"].len(), faces: faces.len(), shared, boundary, by_block, errors }
}

/// Import `deck` with prototype reuse and flat and compare: same volume, face and sharing counts,
/// the same volume in every block, the analytic fuel and total, a valid model.
fn same_as_flat(deck: &str, fuel_rods: f64, n: usize) {
    let mats = fixture("ref_beavrs_assembly", "materials.xml");
    let mut a = Rig::new();
    let da = a.import(deck, Some(&mats)).unwrap_or_else(|e| panic!("{e}"));
    let mut b = Rig::new();
    let db = b.import_with(deck, Some(&mats), flat()).unwrap_or_else(|e| panic!("{e}"));
    let (fa, fb) = (facts(&a, &da), facts(&b, &db));
    assert!(diag(&da, "import.partition")[0].contains("lattice reuse: 1 lattices"), "{:?}", diag(&da, "import.partition"));
    assert_eq!((fa.volumes, fa.faces, fa.shared, fa.boundary), (fb.volumes, fb.faces, fb.shared, fb.boundary));
    assert_eq!(fa.errors, fb.errors, "model.validate errors: reuse against flat");
    // The import assigns no deck boundary kinds (the same for the flat partition): that is the only issue.
    let want: BTreeMap<String, usize> = [("BoundaryFaceNoKind".to_owned(), fa.boundary)].into();
    assert_eq!(fa.errors, want, "model.validate");
    assert_eq!(fa.by_block.keys().collect::<Vec<_>>(), fb.by_block.keys().collect::<Vec<_>>());
    for (k, x) in &fa.by_block {
        assert!((x - fb.by_block[k]).abs() <= 1e-9 * x.abs().max(1.0), "{k}: {x} vs flat {}", fb.by_block[k]);
    }
    let fuel = fuel_rods * PI * 0.39218_f64.powi(2) * (ZTOP - FUEL_Z0);
    let got = fa.by_block["Fuel 1.6%"];
    assert!((got - fuel).abs() < 1e-6 * fuel, "Fuel 1.6%: {got} vs analytic {fuel}");
    let total: f64 = fa.by_block.values().sum();
    let box_v = (n as f64 * PITCH).powi(2) * ZTOP;
    assert!((total - box_v).abs() < 1e-9 * box_v, "total {total} vs box {box_v}");
}

/// The 2x2 deck of the study (fuel, fuel / guide tube, instrument tube): two copies of the fuel
/// universe next to each other were refused.
#[test]
fn a_2x2_beavrs_lattice_imports_as_the_flat_partition_does() {
    same_as_flat(&beavrs_lattice(2, &["15 15", "27 33"]), 2.0, 2);
}

/// The 3x3 deck: seven fuel rods, a guide tube in a corner and the instrument tube in the middle.
#[test]
fn a_3x3_beavrs_lattice_imports_as_the_flat_partition_does() {
    same_as_flat(&beavrs_lattice(3, &["27 15 15", "15 33 15", "15 15 15"]), 7.0, 3);
}

/// The shared subdivision is deterministic: two imports of the same deck give one state hash.
#[test]
fn the_shared_subdivision_is_repeatable() {
    let deck = beavrs_lattice(2, &["15 15", "27 33"]);
    let mats = fixture("ref_beavrs_assembly", "materials.xml");
    let hashes: Vec<_> = (0..2)
        .map(|_| {
            let mut r = Rig::new();
            r.import(&deck, Some(&mats)).unwrap_or_else(|e| panic!("{e}"));
            r.hash()
        })
        .collect();
    assert_eq!(hashes[0], hashes[1]);
}

/// Two universes whose walls differ in geometry, not in subdivision (one splits its element in two
/// cells by a z plane, the other does not), are still refused with the typed `csg.merge`: sharing
/// the edge subdivision does not make a face of one equal to the two faces of the other.
#[test]
fn walls_that_differ_in_geometry_are_still_refused() {
    let deck = "<?xml version='1.0' encoding='UTF-8'?><geometry>\
        <cell id='1' fill='20' region='11 -12 13 -14 15 -16' universe='0'/>\
        <cell id='10' material='1' region='-7' universe='10'/>\
        <cell id='11' material='2' region='7' universe='10'/>\
        <cell id='12' material='3' universe='11'/>\
        <lattice id='20'><pitch>1.0 1.0</pitch><dimension>2 2</dimension><lower_left>-1.0 -1.0</lower_left>\
        <universes>\n10 11\n11 10\n</universes></lattice>\
        <surface id='7' type='z-plane' coeffs='0.0'/>\
        <surface id='11' type='x-plane' boundary='vacuum' coeffs='-1.0'/><surface id='12' type='x-plane' boundary='vacuum' coeffs='1.0'/>\
        <surface id='13' type='y-plane' boundary='vacuum' coeffs='-1.0'/><surface id='14' type='y-plane' boundary='vacuum' coeffs='1.0'/>\
        <surface id='15' type='z-plane' boundary='vacuum' coeffs='-1.0'/><surface id='16' type='z-plane' boundary='vacuum' coeffs='1.0'/>\
        </geometry>"
        .replace('\'', "\"");
    let mut r = Rig::new();
    let e = r.import(&deck, Some(&materials(3))).expect_err("two different wall layouts do not conform");
    assert_eq!(e.refusal().map(|r| r.code.as_ref()), Some("csg.merge"), "{e}");
}
