//! A deck with a rectangular and a hexagonal lattice (INT-HEX-PERF): the rectangular one keeps its
//! prototype reuse, and the result equals the flat partition in volumes per region.
use crate::common;
use core::f64::consts::PI;
use std::collections::BTreeMap;

use common::*;
use sm_csgbrep::OpenmcOptions;
use sm_model_api::Domain;

/// Left half: a 3 x 3 rectangular lattice (pitch 3, pins of radius 0.4 in 5 slots, water in 4);
/// right half: a 2-ring hexagonal lattice (pitch 1.5, orientation x, pins of radius 0.5 in 4
/// elements, water in 3). z in [-1, 1].
fn mixed_deck() -> String {
    r#"<geometry>
  <cell id="1" fill="30" region="1 -2 5 -6 7 -8" universe="0"/>
  <cell id="2" fill="40" region="2 -3 5 -6 7 -8" universe="0"/>
  <cell id="10" material="1" region="-10" universe="11"/>
  <cell id="11" material="2" region="10" universe="11"/>
  <cell id="12" material="2" universe="12"/>
  <cell id="20" material="1" region="-20" universe="21"/>
  <cell id="21" material="2" region="20" universe="21"/>
  <cell id="22" material="2" universe="22"/>
  <cell id="900" material="3" universe="900"/>
  <lattice id="30">
    <pitch>3.0 3.0</pitch>
    <dimension>3 3</dimension>
    <lower_left>-9.0 -4.5</lower_left>
    <universes>
11 12 11
12 11 12
11 12 11</universes>
  </lattice>
  <hex_lattice id="40" n_rings="2" orientation="x">
    <pitch>1.5</pitch>
    <outer>900</outer>
    <center>4.5 0.0</center>
    <universes>
  21 22
22 21 22
  21 21</universes>
  </hex_lattice>
  <surface id="1" type="x-plane" boundary="vacuum" coeffs="-9.0"/>
  <surface id="2" type="x-plane" coeffs="0.0"/>
  <surface id="3" type="x-plane" boundary="vacuum" coeffs="9.0"/>
  <surface id="5" type="y-plane" boundary="vacuum" coeffs="-4.5"/>
  <surface id="6" type="y-plane" boundary="vacuum" coeffs="4.5"/>
  <surface id="7" type="z-plane" boundary="vacuum" coeffs="-1.0"/>
  <surface id="8" type="z-plane" boundary="vacuum" coeffs="1.0"/>
  <surface id="10" type="z-cylinder" coeffs="0.0 0.0 0.4"/>
  <surface id="20" type="z-cylinder" coeffs="0.0 0.0 0.5"/>
</geometry>"#
        .to_owned()
}

/// The mixed deck with a 1-wide water cell (id 3, x in [0, 1]) between the lattices: the plane
/// where a rectangular element meets the hexagonal array directly is not matched by the hex build
/// (it imprints in z planes only), so the lattices are kept apart and the cell between them is
/// imprinted on the rectangular elements.
fn gapped_deck() -> String {
    mixed_deck()
        .replace(
            r#"<cell id="2" fill="40" region="2 -3 5 -6 7 -8" universe="0"/>"#,
            r#"<cell id="2" fill="40" region="4 -3 5 -6 7 -8" universe="0"/>
  <cell id="3" material="3" region="2 -4 5 -6 7 -8" universe="0"/>"#,
        )
        .replace(
            r#"<surface id="5""#,
            r#"<surface id="4" type="x-plane" coeffs="1.0"/>
  <surface id="5""#,
        )
}

/// The number before `what` in the `import.partition` message.
fn stat(d: &sm_op_api::Delta, what: &str) -> usize {
    let msg = diag(d, "import.partition")[0];
    assert!(msg.contains(what), "{what} in {msg}");
    let head = msg.split(what).next().unwrap();
    head.rsplit([' ', ',', ';', ':']).find(|w| !w.is_empty()).and_then(|w| w.parse().ok()).unwrap_or_else(|| panic!("{what}: {msg}"))
}

/// Faces that are neither shared by two volumes nor on the vacuum sideset, and the shared count.
/// In `gapped_deck()` the two lattices do not meet (a water cell lies between them); the hex build
/// imprints only in z planes (a limit of `build_hex`, not of reuse).
fn open_faces(r: &Rig, d: &sm_op_api::Delta) -> (usize, usize) {
    use sm_topo_api::Dim;
    let m = r.model();
    let vac: std::collections::BTreeSet<_> =
        m.color_by_name("vacuum").map(|c| m.faces_of_color(c)).unwrap_or_default().into_iter().collect();
    let mut seen = std::collections::BTreeSet::new();
    let (mut open, mut shared) = (0, 0);
    for &v in &d.outputs["deck_volumes"] {
        for &f in r.topo().volume_faces(v) {
            if !seen.insert(f) {
                continue;
            }
            match r.topo().coboundary(f).iter().filter(|i| r.topo().dim_of(i.cell) == Some(Dim::Volume)).count() {
                2 => shared += 1,
                1 if vac.contains(&f) => {}
                _ => open += 1,
            }
        }
    }
    (open, shared)
}

fn by_region(r: &Rig, d: &sm_op_api::Delta) -> BTreeMap<String, (usize, f64)> {
    let mut out: BTreeMap<String, (usize, f64)> = BTreeMap::new();
    for c in r.model().colors().filter(|c| c.domain == Domain::Volume) {
        for v in r.model().volumes_of_color(c.id) {
            assert!(d.outputs["deck_volumes"].contains(&v));
            let e = out.entry(c.name.clone()).or_default();
            e.0 += 1;
            e.1 += r.volume(v);
        }
    }
    out
}

/// W6-0b part 2 (merge statuses after import): the lattices meet in the plane x = 0, where the faces
/// of a rectangular element and of the hexagonal array's surroundings overlap without matching
/// outlines (the hex build imprints in z planes only). Before, this import returned a model with
/// open faces; it is now a `csg.merge` refusal that names both cells, with and without reuse.
#[test]
fn a_mixed_deck_whose_lattices_meet_in_a_plane_is_refused_with_the_two_cells() {
    for reuse in [true, false] {
        let mut r = Rig::new();
        let e = r
            .import_with(&mixed_deck(), Some(&materials(3)), Some(OpenmcOptions { reuse_lattices: Some(reuse), ..Default::default() }))
            .unwrap_err();
        let msg = format!("{e}");
        assert!(msg.contains("csg.merge") && msg.contains("overlap without matching boundaries"), "reuse={reuse}: {msg}");
        assert!(msg.contains("cell 1[") && msg.contains("cell 2"), "reuse={reuse}: the message names both cells: {msg}");
        // `reuse_lattices: false` cannot help a deck with a hexagonal array: the refusal must not suggest it.
        assert!(!msg.contains("reuse_lattices") && !msg.contains("retry"), "reuse={reuse}: no remedy offered: {msg}");
    }
}

#[test]
fn the_rectangular_lattice_of_a_mixed_deck_is_prototyped_and_copied() {
    let (g, m) = (gapped_deck(), materials(3));
    let mut flat = Rig::new();
    let df = flat.import_with(&g, Some(&m), Some(OpenmcOptions { reuse_lattices: Some(false), ..Default::default() })).unwrap();
    let mut reuse = Rig::new();
    let dr = reuse.import(&g, Some(&m)).unwrap();

    // Reuse: one lattice, copies, and fewer kernel cuts than the flat partition.
    assert_eq!(stat(&df, "lattices"), 0);
    assert_eq!(stat(&dr, "lattices"), 1);
    assert!(stat(&dr, "copies") > 0, "{:?}", diag(&dr, "import.partition"));
    let (cf, cr) = (stat(&df, "kernel cuts"), stat(&dr, "kernel cuts"));
    assert!(cr < cf, "reuse {cr} cuts vs flat {cf}: {:?} {:?}", diag(&dr, "import.partition"), diag(&df, "import.partition"));

    let (of, sf) = open_faces(&flat, &df);
    let (or, sr) = open_faces(&reuse, &dr);
    assert!(or <= of, "reuse leaves {or} open faces, flat {of}");
    assert!(sf > 0 && sr > 0);

    // Analytic: 5 + 4 pins; water and gas fill the rest of 18 x 9 x 2.
    let pins = 5.0 * PI * 0.16 * 2.0 + 4.0 * PI * 0.25 * 2.0;
    for (name, r, d) in [("flat", &flat, &df), ("reuse", &reuse, &dr)] {
        let reg = by_region(r, d);
        let total: f64 = reg.values().map(|v| v.1).sum();
        assert!((total - 18.0 * 9.0 * 2.0).abs() < 1e-9 * 324.0, "{name}: total {total}");
        assert!((reg["m1"].1 - pins).abs() < 1e-9 * pins, "{name}: fuel {} vs {pins}", reg["m1"].1);
        assert_eq!(reg["m1"].0, 9, "{name}: one volume per pin");
    }
    assert_eq!(by_region(&flat, &df).keys().collect::<Vec<_>>(), by_region(&reuse, &dr).keys().collect::<Vec<_>>());
    assert_eq!(df.outputs["deck_volumes"].len(), dr.outputs["deck_volumes"].len());
}
