//! Single-file `model.xml` (W5 INT-MODELXML). `tests/fixtures/openmc_model/<name>/` holds OpenMC
//! 0.16.0's own `Model.export_to_model_xml` of the nine `openmc.examples` decks next to the same
//! model as `geometry.xml` + `materials.xml` (`gen_model.py`). The reader must give the same model
//! from either.
use sm_csgio::{CsgIr, ImportError, ImportOptions, ImportedCsg, openmc};
use std::path::PathBuf;

const NAMES: [&str; 9] = [
    "pwr_pin_cell",
    "pwr_core",
    "pwr_assembly",
    "slab_mg",
    "random_ray_pin_cell",
    "random_ray_lattice",
    "random_ray_three_region_cube",
    "random_ray_three_region_cube_with_detectors",
    "sphere_with_shielded_pocket",
];

fn read(sub: &str, name: &str, file: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(sub).join(name).join(file);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn model(name: &str) -> String {
    read("openmc_model", name, "model.xml")
}

fn hash(ir: &CsgIr, what: &str) -> u128 {
    ImportedCsg::instantiate(ir, &ImportOptions::default()).unwrap_or_else(|e| panic!("{what}: {e}")).content_hash().0
}

fn pair(name: &str) -> CsgIr {
    openmc::import(&read("openmc_model", name, "geometry.xml"), Some(&read("openmc_model", name, "materials.xml")))
        .unwrap_or_else(|e| panic!("{name} pair: {e}"))
}

#[test]
fn model_xml_hashes_like_its_geometry_and_materials_pair() {
    for name in NAMES {
        let m = openmc::import_model(&model(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let p = pair(name);
        assert_eq!(hash(&m, name), hash(&p, name), "{name}: model.xml and its geometry.xml + materials.xml pair differ");
        assert_eq!(m.surfaces.len(), p.surfaces.len(), "{name}");
        assert_eq!(m.cells.len(), p.cells.len(), "{name}");
        assert_eq!(m.materials, p.materials, "{name}: names and ids");
        // `import` takes a <model> root too (so `model.import_openmc` needs no second source).
        let via_import = openmc::import(&model(name), None).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(hash(&via_import, name), hash(&p, name), "{name}");
    }
}

#[test]
fn the_committed_example_pair_matches_the_oracle_decks() {
    // `openmc/ex_<name>` (dummy multi-group materials, with an oracle) has the geometry and the
    // material ids and names of the real export, so it flattens to the same model.
    for name in NAMES.iter().filter(|n| **n != "pwr_core") {
        let ex = format!("ex_{name}");
        let ir = openmc::import(&read("openmc", &ex, "geometry.xml"), Some(&read("openmc", &ex, "materials.xml")))
            .unwrap_or_else(|e| panic!("{ex}: {e}"));
        let p = pair(name);
        assert_eq!(hash(&ir, &ex), hash(&p, name), "{ex}");
        assert_eq!(hash(&ir, &ex), hash(&ir, &ex), "{ex}: the import is deterministic");
    }
}

#[test]
fn settings_and_tallies_are_ignored_with_one_warning_that_lists_them() {
    let text = model("random_ray_pin_cell");
    assert!(text.contains("<settings>") && text.contains("<tallies>"), "the fixture has both");
    let ir = openmc::import_model(&text).unwrap();
    assert_eq!(ir.dropped.iter().filter(|d| d.contains("model.xml children")).count(), 1, "{:?}", ir.dropped);
    let m = ImportedCsg::instantiate(&ir, &ImportOptions::default()).unwrap();
    let w: Vec<_> = m.report().warnings.iter().filter(|w| w.code == "import.ignored").collect();
    assert_eq!(w.len(), 1, "{:?}", m.report().warnings);
    assert!(w[0].message.contains("<settings>") && w[0].message.contains("<tallies>"), "{}", w[0].message);
    assert!(!w[0].message.contains("<geometry>") && !w[0].message.contains("<materials>"), "{}", w[0].message);
    assert!(m.report().dropped.iter().all(|d| !d.contains("model.xml children")), "a warning is not also a dropped entry");
    // A deck from two files has no such warning.
    let p = ImportedCsg::instantiate(&pair("random_ray_pin_cell"), &ImportOptions::default()).unwrap();
    assert!(p.report().warnings.iter().all(|w| w.code != "import.ignored"));
}

#[test]
fn a_model_without_geometry_names_the_missing_child() {
    for text in ["<model><materials/><settings/></model>", "<model/>"] {
        for r in [openmc::import_model(text), openmc::import(text, None)] {
            match r {
                Err(ImportError::Invalid(m)) => assert!(m.contains("<geometry>"), "{m}"),
                other => panic!("expected Invalid naming <geometry>, got {other:?}"),
            }
        }
    }
    // A wrong root is a parse error that says what was expected.
    match openmc::import_model("<geometry/>") {
        Err(ImportError::Parse { line: 1, col: 1, msg }) => assert!(msg.contains("<model>"), "{msg}"),
        other => panic!("{other:?}"),
    }
    match openmc::import("<settings/>", None) {
        Err(ImportError::Parse { msg, .. }) => assert!(msg.contains("<geometry>"), "{msg}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn decks_that_differ_only_in_an_ignored_child_hash_alike() {
    let a = model("pwr_assembly");
    let b = a
        .replace("<settings>", "<settings><seed>12345</seed>")
        .replace("</model>", "<plots><plot id=\"1\" type=\"slice\"/></plots></model>");
    assert_ne!(a, b);
    let (ia, ib) = (openmc::import_model(&a).unwrap(), openmc::import_model(&b).unwrap());
    assert_eq!(hash(&ia, "a"), hash(&ib, "b"));
    // Not read at all: a malformed ignored child is skipped as long as the XML is well formed.
    let c = a.replace("</model>", "<tallies2><anything at=\"all\"/></tallies2></model>");
    assert_eq!(hash(&openmc::import_model(&c).unwrap(), "c"), hash(&ia, "a"));
}

#[test]
fn model_materials_win_and_a_second_file_fills_in_only_when_there_are_none() {
    let full = model("pwr_pin_cell");
    // Without <materials> the separate materials.xml is used.
    let start = full.find("<materials>").unwrap();
    let end = full.find("</materials>").unwrap() + "</materials>".len();
    let bare = format!("{}{}", &full[..start], &full[end..]);
    let mats = read("openmc_model", "pwr_pin_cell", "materials.xml");
    let with_file = openmc::import(&bare, Some(&mats)).unwrap();
    assert_eq!(with_file.materials, pair("pwr_pin_cell").materials);
    let without = openmc::import(&bare, None).unwrap();
    assert!(without.materials.values().all(|m| m.name.is_none()));
    // With <materials>, a second file is not consulted.
    let both = openmc::import(&full, Some("<materials/>")).unwrap();
    assert_eq!(both.materials, with_file.materials);
}

#[test]
fn parse_errors_carry_model_xml_lines() {
    let mut text = model("pwr_pin_cell");
    text = text.replacen("<geometry>", "<geometry>\n<surface id=\"1\" type=\"bogus\" coeffs=\"1\"/>", 1);
    let line = text.lines().position(|l| l.contains("type=\"bogus\"")).unwrap() + 1;
    match openmc::import_model(&text) {
        Err(ImportError::Unsupported { line: Some(l), .. }) => assert_eq!(l as usize, line),
        Err(ImportError::Invalid(m)) => assert!(m.contains(&format!("line {line}")), "{m}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn smcsg_reads_a_model_xml() {
    let deck = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/openmc_model/random_ray_pin_cell/model.xml");
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_smcsg")).arg("info").arg(&deck).output().unwrap();
    let (out, err) = (String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert_eq!(o.status.code(), Some(0), "{err}");
    assert!(err.lines().filter(|l| l.starts_with("warning: import.ignored")).count() == 1 && err.contains("<tallies>"), "{err}");
    assert!(out.contains("materials: 2"), "{out}");
    assert!(!out.contains("import.ignored") && !out.contains("<tallies>"), "marker leaked to stdout: {out}");
    let j = std::process::Command::new(env!("CARGO_BIN_EXE_smcsg")).args(["info", "--json"]).arg(&deck).output().unwrap();
    let text = String::from_utf8_lossy(&j.stdout);
    assert_eq!(text.matches("import.ignored").count(), 1, "{text}");
}
