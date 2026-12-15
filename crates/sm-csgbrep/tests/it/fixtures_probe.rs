//! Every committed OpenMC fixture imports or is refused with a typed error naming the element.
//! `deck_o`, `nested` and `grammar` (sphere, cone and torus decks) import since W5 INT-TOOLS-WIRE
//! (their membership is checked by `oracle.rs`). `lattice3d`, `rotations` and `translated` hold a
//! sphere that touches a cell plane at one point (a sphere of radius 0.4 against the plane
//! `z = -0.3`, or in a 0.8 high element): the kernel refuses that cut as a tangent contact
//! (`csg.kernel`). `surfaces` holds an ellipsoid (`csg.unsupported`), `outer_structured` is refused
//! by the reader. `ref_beavrs_assembly` (460 cm) is checked by two tests of `oracle.rs`
//! (`the_full_beavrs_assembly_imports_conformal_with_the_analytic_volumes` and
//! `the_full_beavrs_assembly_agrees_with_openmc_at_the_600_oracle_points`). Anything else, an untyped kernel error or a panic, fails the test.
use crate::common;
use common::*;

/// `(fixture, imports)`: the expected outcome of each committed fixture today.
const EXPECTED: [(&str, bool); 20] = [
    ("pin", true),
    ("lattice2d", true),
    ("lattice_xf", true),
    ("lattice3d", false),
    ("deck_o", true),
    ("nested", true),
    ("rotations", false),
    ("translated", false),
    ("surfaces", false),
    ("outer_structured", false),
    ("grammar", true),
    // CSGBREP-ORACLE fixtures. The tall corpus decks meet kernel limits (see `oracle.rs`).
    ("quadric_cyl", true),
    ("disconnected", true),
    ("placed_z", true),
    ("ref_pin_h2", true),
    ("ref_mini3x3_h2", true),
    ("ref_assembly17_h2", true),
    ("ref_pin", true),
    ("ref_mini3x3", true),
    ("ref_assembly17", true),
];

#[test]
fn every_fixture_imports_or_is_refused_typed() {
    let mut report = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    for (name, imports) in EXPECTED {
        let geom = fixture(name, "geometry.xml");
        let mats = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../sm-csgio/tests/fixtures/openmc").join(name).join("materials.xml"),
        )
        .ok();
        let mut r = Rig::new();
        match (r.import(&geom, mats.as_deref()), imports) {
            (Ok(d), true) => report.push(format!("{name}: {} volumes", d.outputs["deck_volumes"].len())),
            (Err(e), false) => {
                let e = e.to_string();
                if !(e.contains("csg.unsupported") || e.contains("csg.kernel")) || !(e.contains("surface ") || e.contains("line ")) {
                    problems.push(format!("{name}: not a typed refusal naming an element: {e}"));
                }
                report.push(format!("{name}: {e}"));
            }
            (Ok(_), false) => problems.push(format!("{name}: imports now; update EXPECTED")),
            (Err(e), true) => problems.push(format!("{name}: {e}")),
        }
    }
    println!("\n{}", report.join("\n"));
    assert!(problems.is_empty(), "{problems:#?}");
}

/// W5 INT-CODES: the `ex_*` decks (OpenMC examples, `ex_pwr_core` is `refused` in `errors_catalogue.rs`):
/// `(fixture, code of the refusal)`; `None` imports. The 2-D decks need `options.bounds_z`, so they are
/// `csg.unbounded` here (their bounded imports are in `bounds_reuse.rs`).
const EX_ROWS: [(&str, Option<&str>); 8] = [
    ("ex_pwr_assembly", Some("csg.unbounded")),
    ("ex_pwr_pin_cell", Some("csg.unbounded")),
    ("ex_random_ray_lattice", Some("csg.unbounded")),
    ("ex_random_ray_pin_cell", Some("csg.unbounded")),
    ("ex_random_ray_three_region_cube", None),
    ("ex_random_ray_three_region_cube_with_detectors", None),
    ("ex_slab_mg", Some("csg.unbounded")),
    ("ex_sphere_with_shielded_pocket", Some("csg.kernel")),
];

#[test]
fn the_ex_decks_import_or_are_refused_with_the_catalogued_code() {
    let mut problems: Vec<String> = Vec::new();
    for (name, code) in EX_ROWS {
        let (g, m) = (fixture(name, "geometry.xml"), fixture(name, "materials.xml"));
        match (Rig::new().import(&g, Some(&m)), code) {
            (Ok(_), None) => {}
            (Err(e), Some(code)) => {
                let e = e.to_string();
                if !e.contains(code) || !(e.contains("surface ") || e.contains("cell ")) {
                    problems.push(format!("{name}: want {code} naming a surface or cell: {e}"));
                }
            }
            (Ok(_), Some(code)) => problems.push(format!("{name}: imports now (was {code}); update EX_ROWS")),
            (Err(e), None) => problems.push(format!("{name}: {e}")),
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
