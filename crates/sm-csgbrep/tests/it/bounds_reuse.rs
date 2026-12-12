//! INT-BOUNDS-FIX: the user's `bounds` / `bounds_x|y|z` apply on the lattice-reuse path too.
use crate::common;
use common::*;
use sm_csgbrep::OpenmcOptions;

fn total_of(name: &str, o: OpenmcOptions) -> Result<f64, String> {
    let g = fixture(name, "geometry.xml");
    let m = fixture(name, "materials.xml");
    let mut rig = Rig::new();
    let d = rig.import_with(&g, Some(&m), Some(o)).map_err(|e| e.to_string())?;
    Ok(d.outputs["deck_volumes"].iter().map(|v| rig.volume(*v)).sum())
}

/// Number of `import.reuse_skipped` diagnostics of the import of `name` with `o`.
fn reuse_skipped_count(name: &str, o: OpenmcOptions) -> usize {
    let (g, m) = (fixture(name, "geometry.xml"), fixture(name, "materials.xml"));
    let d = Rig::new().import_with(&g, Some(&m), Some(o)).expect("import");
    diag(&d, "import.reuse_skipped").len()
}

fn rel(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs()
}

/// 2-D decks (no z surface) need `bounds_z`: the volume is the analytic area times the height, with
/// and without lattice reuse.
#[test]
fn bounds_z_on_the_ex_decks() {
    let (z0, z1) = (-1.0, 1.5);
    for (name, area) in [
        ("ex_pwr_assembly", 21.42 * 21.42),
        ("ex_pwr_pin_cell", 1.26 * 1.26),
        ("ex_random_ray_lattice", 2.52 * 2.52),
        ("ex_random_ray_pin_cell", 1.26 * 1.26),
    ] {
        let e = total_of(name, OpenmcOptions::default()).unwrap_err();
        assert!(e.contains("csg.unbounded") && e.contains("options.bounds_z"), "{name}: {e}");
        for reuse in [None, Some(false)] {
            let o = OpenmcOptions { bounds_z: Some([z0, z1]), reuse_lattices: reuse, ..Default::default() };
            let v = total_of(name, o).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(rel(v, area * (z1 - z0)), "{name} reuse={reuse:?}: {v} vs {}", area * (z1 - z0));
        }
    }
}

/// The user's bounds apply when lattice reuse would otherwise build the whole array.
#[test]
fn user_bounds_apply_with_lattice_reuse() {
    let name = "ex_random_ray_three_region_cube";
    let whole = total_of(name, OpenmcOptions::default()).unwrap();
    assert!(rel(whole, 27000.0), "{whole}");
    let cases = [
        ("bounds_z", OpenmcOptions { bounds_z: Some([0.0, 1.0]), ..Default::default() }, 900.0),
        ("bounds_x", OpenmcOptions { bounds_x: Some([0.0, 15.0]), ..Default::default() }, 13500.0),
        ("bounds", OpenmcOptions { bounds: Some([0.0, 0.0, 0.0, 30.0, 10.0, 1.0]), ..Default::default() }, 300.0),
        (
            "bounds+z",
            OpenmcOptions { bounds: Some([0.0, 0.0, 0.0, 30.0, 30.0, 30.0]), bounds_z: Some([5.0, 7.5]), ..Default::default() },
            2250.0,
        ),
    ];
    for (what, o, want) in cases {
        for reuse in [None, Some(false)] {
            let v = total_of(name, OpenmcOptions { reuse_lattices: reuse, ..o.clone() }).unwrap();
            assert!(rel(v, want), "{what} reuse={reuse:?}: {v} vs {want}");
            // Bounds that cut into the array make the default path skip reuse, and say so; with reuse off
            // there is nothing to skip.
            let n = reuse_skipped_count(name, OpenmcOptions { reuse_lattices: reuse, ..o.clone() });
            assert_eq!(n, usize::from(reuse.is_none()), "{what} reuse={reuse:?}: import.reuse_skipped diagnostics");
        }
    }
}
