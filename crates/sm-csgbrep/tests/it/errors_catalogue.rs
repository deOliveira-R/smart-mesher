//! W5 INT-CODES: the refusal catalogue (`ERRORS.md`) and one test of the exact code, and of the
//! deck element the message names, for each refusal class of the committed decks.
//!
//! Corpus decks (`vtb-startr-openmc`, `openmc-triso-lattice`) are gated on the reference corpus
//! (`SM_REFCORPUS_DIR`, else `~/.cache/smart-mesh/refcorpus`): without it they print a note and pass.
use crate::common;

use std::collections::BTreeSet;
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

use common::*;
use sm_csgbrep::OpenmcOptions;

fn manifest() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The quoted codes (`"csg.x"`, `"import.x"`) of the library sources, by grep over `src/`.
fn source_codes() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut files: Vec<PathBuf> = std::fs::read_dir(manifest().join("src")).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    for f in files.iter().filter(|f| f.extension().is_some_and(|e| e == "rs")) {
        let text = std::fs::read_to_string(f).unwrap();
        for line in text.lines().filter(|l| !l.trim_start().starts_with("//")) {
            for prefix in ["\"csg.", "\"import."] {
                let mut rest = line;
                while let Some(i) = rest.find(prefix) {
                    let tail = &rest[i + 1..];
                    let n =
                        tail.find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')).unwrap_or(tail.len());
                    out.insert(tail[..n].trim_end_matches('.').to_owned());
                    rest = &rest[i + 1..];
                }
            }
        }
    }
    out
}

/// The codes `ERRORS.md` lists: the first backticked word of each table row.
fn catalogue_codes() -> BTreeSet<String> {
    let text = std::fs::read_to_string(manifest().join("ERRORS.md")).unwrap();
    text.lines()
        .filter(|l| l.starts_with("| `"))
        .filter_map(|l| l.split('`').nth(1))
        .filter(|c| c.starts_with("csg.") || c.starts_with("import."))
        .map(str::to_owned)
        .collect()
}

#[test]
fn every_code_the_sources_raise_is_catalogued_and_every_catalogued_code_is_raised() {
    let (src, cat) = (source_codes(), catalogue_codes());
    assert!(src.contains("csg.too_large") && src.contains("csg.unsupported") && src.contains("import.gap"), "{src:?}");
    let missing: Vec<_> = src.difference(&cat).collect();
    let stale: Vec<_> = cat.difference(&src).collect();
    assert!(missing.is_empty(), "codes raised but not in ERRORS.md: {missing:?}");
    assert!(stale.is_empty(), "codes in ERRORS.md that no source raises: {stale:?}");
}

/// The error of an import of the deck `geometry` / `materials` text, which must be a refusal.
fn refused(geometry: &str, materials: Option<&str>, o: Option<OpenmcOptions>) -> String {
    Rig::new().import_with(geometry, materials, o).expect_err("the deck is refused").to_string()
}

fn model_fixture(name: &str, file: &str) -> String {
    let p = manifest().join("../sm-csgio/tests/fixtures/openmc_model").join(name).join(file);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn corpus_deck(id: &str) -> Option<(String, Option<String>)> {
    let dir = std::env::var_os("SM_REFCORPUS_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache/smart-mesh/refcorpus")))
        .filter(|d| d.is_dir());
    let Some(dir) = dir else {
        eprintln!("{id}: no reference corpus (SM_REFCORPUS_DIR); skipped");
        return None;
    };
    // The vtb decks keep their files below the checkout path of the source tree.
    let root = dir.join(id);
    let found = ["", "microreactors/STARTR/OpenMC"].iter().map(|s| root.join(s)).find(|p| p.join("geometry.xml").is_file());
    let Some(p) = found else {
        eprintln!("{id}: not in the corpus; skipped");
        return None;
    };
    Some((std::fs::read_to_string(p.join("geometry.xml")).unwrap(), std::fs::read_to_string(p.join("materials.xml")).ok()))
}

#[test]
fn a_deck_without_bounds_is_csg_unbounded_and_names_the_axis_and_cell() {
    for (name, axis, cell) in
        [("ex_pwr_pin_cell", "axis z", "cell 3"), ("ex_random_ray_pin_cell", "axis z", "cell 3"), ("ex_slab_mg", "axis y", "cell 1")]
    {
        let e = refused(&fixture(name, "geometry.xml"), Some(&fixture(name, "materials.xml")), None);
        assert!(e.contains("csg.unbounded") && e.contains(axis) && e.contains(cell) && e.contains("options.bounds"), "{name}: {e}");
    }
}

#[test]
fn a_model_over_the_cell_cap_is_csg_too_large_and_the_old_code_is_gone() {
    // `pwr_core` (the whole core) hits the default cap of 20000 cells.
    let e = refused(&model_fixture("pwr_core", "geometry.xml"), Some(&model_fixture("pwr_core", "materials.xml")), None);
    assert!(e.contains("csg.too_large") && e.contains("20000") && e.contains("options.max_cells") && !e.contains("csg.invalid"), "{e}");
    // The cap is an option: 10 cells refuse a 17 x 17 assembly, with the cap in the text.
    let o = OpenmcOptions { bounds_z: Some([0.0, 10.0]), max_cells: Some(10), ..Default::default() };
    let e = refused(&fixture("ex_pwr_assembly", "geometry.xml"), Some(&fixture("ex_pwr_assembly", "materials.xml")), Some(o));
    assert!(e.contains("csg.too_large") && e.contains("more than 10 cells"), "{e}");
}

#[test]
fn a_feature_the_builder_lacks_is_csg_unsupported_and_names_the_surface() {
    let e = refused(&fixture("surfaces", "geometry.xml"), Some(&fixture("surfaces", "materials.xml")), None);
    assert!(e.contains("csg.unsupported") && e.contains("surface "), "{e}");
}

/// INT-KERNEL-REPRO hand-off: the unite of the pieces of cell 8 pinches when the pieces are fused
/// in one chain (`sm-boolean/tests/kernel_repro.rs`). The importer skips a pair that would pinch
/// (`partition::would_pinch`) and fuses another, so the deck imports with the analytic volumes.
#[test]
fn the_detectors_deck_imports_with_the_analytic_cell_volumes() {
    let name = "ex_random_ray_three_region_cube_with_detectors";
    let mut r = Rig::new();
    let d = r.import(&fixture(name, "geometry.xml"), Some(&fixture(name, "materials.xml"))).unwrap();
    let mut v: Vec<f64> = d.outputs["deck_volumes"].iter().map(|&x| r.volume(x)).collect();
    v.sort_by(f64::total_cmp);
    // Cell 8 (35^3 - 30^3 - 2 * 5^3), one volume; the two detectors (5^3) and the domain (30^3).
    let near = |x: f64, want: f64| (x - want).abs() <= 1e-9 * want;
    assert_eq!(v.iter().filter(|&&x| near(x, 15625.0)).count(), 1, "{v:?}");
    assert_eq!(v.iter().filter(|&&x| near(x, 125.0)).count(), 2, "{v:?}");
    let total: f64 = v.iter().sum();
    assert!(near(total, 35.0_f64.powi(3)), "{total}");
}

/// The startr tangency (sm-boolean probe `cyl_patch::startr_tangent_cylinders`): cylinder 2 touches
/// cylinder 1 along a line. The kernel's `TangentContact` is a typed `csg.unsupported`.
#[test]
fn tangent_cylinders_are_a_typed_tangent_contact_refusal_naming_the_surface() {
    let g = r#"<?xml version="1.0"?>
<geometry>
  <cell id="1" material="void" region="-1 3 -4" universe="1"/>
  <cell id="2" material="void" region="-2 3 -4" universe="1"/>
  <cell id="3" material="void" region="1 2 3 -4 -5 6 -7 8" universe="1"/>
  <surface id="1" type="z-cylinder" coeffs="0 0 14.12875"/>
  <surface id="2" type="z-cylinder" coeffs="0 21.193125 7.064375"/>
  <surface id="3" type="z-plane" coeffs="0" boundary="vacuum"/>
  <surface id="4" type="z-plane" coeffs="1" boundary="vacuum"/>
  <surface id="5" type="x-plane" coeffs="30" boundary="vacuum"/>
  <surface id="6" type="x-plane" coeffs="-30" boundary="vacuum"/>
  <surface id="7" type="y-plane" coeffs="30" boundary="vacuum"/>
  <surface id="8" type="y-plane" coeffs="-30" boundary="vacuum"/>
</geometry>"#;
    let e = refused(g, None, None);
    assert!(e.contains("csg.unsupported") && e.contains("tangent contact") && e.contains("deck surface 2"), "{e}");
}

/// The shielded pocket: a sphere (radius 66) cuts a thin 8 x 8 box that runs through it. The kernel
/// refuses the cut result as invalid; that is `csg.kernel` and names the deck surface.
#[test]
fn the_shielded_pocket_is_a_csg_kernel_refusal_naming_the_sphere() {
    let name = "ex_sphere_with_shielded_pocket";
    let e = refused(&fixture(name, "geometry.xml"), Some(&fixture(name, "materials.xml")), None);
    assert!(e.contains("csg.kernel") && e.contains("cutting by deck surface 1") && e.contains("invalid"), "{e}");
}

/// W5 OR-ac: `vtb-startr-openmc` stops at a genuine deck overlap, with the location: the two cells
/// (deck paths) and the volume of the shared piece (an exact wedge, 783.759).
#[test]
fn the_startr_deck_ends_in_a_located_overlap() {
    let Some((g, m)) = corpus_deck("vtb-startr-openmc") else { return };
    let e = refused(&g, m.as_deref(), None);
    assert!(e.contains("csg.overlap") && e.contains("33/29/25") && e.contains("33/29/26"), "{e}");
    let v: f64 = e.rsplit("piece of volume ").next().unwrap().trim().parse().unwrap();
    assert!((v - 783.759).abs() < 5e-4, "overlap volume {v}");
}

/// W4 OR-h(1) probe (a): two coaxial cylinders 0.005 apart (radii 0.4 and 0.405, h = 1) import with
/// analytic volumes, so the clearance code the ruling reserved is not built.
#[test]
fn coaxial_cylinders_0_005_apart_import_with_analytic_volumes() {
    let g = r#"<?xml version='1.0'?><geometry>
 <cell id="1" material="1" region="-1 3 -4" universe="0"/>
 <cell id="2" material="2" region="1 -2 3 -4" universe="0"/>
 <cell id="3" material="3" region="2 -5 6 -7 8 3 -4" universe="0"/>
 <surface id="1" type="z-cylinder" coeffs="0 0 0.4"/>
 <surface id="2" type="z-cylinder" coeffs="0 0 0.405"/>
 <surface id="3" type="z-plane" boundary="vacuum" coeffs="0"/>
 <surface id="4" type="z-plane" boundary="vacuum" coeffs="1"/>
 <surface id="5" type="x-plane" boundary="vacuum" coeffs="1"/>
 <surface id="6" type="x-plane" boundary="vacuum" coeffs="-1"/>
 <surface id="7" type="y-plane" boundary="vacuum" coeffs="1"/>
 <surface id="8" type="y-plane" boundary="vacuum" coeffs="-1"/>
</geometry>"#;
    let mut r = Rig::new();
    let d = r.import(g, Some(&materials(3))).unwrap_or_else(|e| panic!("{e}"));
    let mut vols: Vec<f64> = d.outputs["deck_volumes"].iter().map(|&v| r.volume(v)).collect();
    vols.sort_by(f64::total_cmp);
    let want = [PI * 0.4 * 0.4, PI * (0.405 * 0.405 - 0.4 * 0.4), 4.0 - PI * 0.405 * 0.405];
    let mut want = want.to_vec();
    want.sort_by(f64::total_cmp);
    assert_eq!(vols.len(), 3, "{vols:?}");
    for (g, w) in vols.iter().zip(&want) {
        assert!((g - w).abs() <= 1e-9 * w, "{vols:?} vs {want:?}");
    }
}

/// W4 OR-h(1) probe (b) on the corpus deck: the TRISO lattice is refused as `csg.kernel`, and the
/// cause is the sphere-centre projection of concentric spheres, not their clearance (the same five
/// spheres 1e-4 off-centre import with analytic shells: `tools_wire.rs`). The inline TRISO probe
/// is `tools_wire.rs::known_limit_concentric_spheres_hit_the_sphere_centre_projection`.
#[test]
fn the_triso_deck_refusal_is_the_sphere_centre_projection_not_the_clearance() {
    let Some((g, m)) = corpus_deck("openmc-triso-lattice") else { return };
    let e = refused(&g, m.as_deref(), None);
    assert!(e.contains("csg.kernel") && e.contains("projection from sphere centre") && e.contains("deck surface"), "{e}");
}

/// Malformed options and decks are `csg.invalid`.
#[test]
fn bad_options_are_csg_invalid_naming_the_option() {
    let o = OpenmcOptions { bounds_z: Some([2.0, 1.0]), ..Default::default() };
    let e = refused(&fixture("ex_pwr_pin_cell", "geometry.xml"), Some(&fixture("ex_pwr_pin_cell", "materials.xml")), Some(o));
    assert!(e.contains("csg.invalid") && e.contains("options.bounds_z"), "{e}");
}
