//! INT-BOUNDS: bounds read from general planes, per-axis `bounds_x|y|z`, and the refusal that names
//! the unbounded axis and the cell.
use crate::common;
use common::*;
use sm_csgbrep::OpenmcOptions;

/// A deck of a regular hexagonal prism of apothem `a` (six general planes, no z limit) with a
/// z-cylinder of radius `r` in it.
fn hex_deck(a: f64, r: f64) -> String {
    let mut s = String::from("<?xml version='1.0' encoding='UTF-8'?>\n<geometry>\n");
    let ring = "-1 -2 -3 -4 -5 -6";
    s.push_str(&format!("  <cell id=\"1\" material=\"1\" region=\"-7 {ring}\" universe=\"0\"/>\n"));
    s.push_str(&format!("  <cell id=\"2\" material=\"2\" region=\"7 {ring}\" universe=\"0\"/>\n"));
    for k in 0..6 {
        let ang = (30.0 + 60.0 * f64::from(k)).to_radians();
        s.push_str(&format!(
            "  <surface id=\"{}\" type=\"plane\" boundary=\"vacuum\" coeffs=\"{:.17e} {:.17e} 0.0 {a}\"/>\n",
            k + 1,
            ang.cos(),
            ang.sin()
        ));
    }
    s.push_str(&format!("  <surface id=\"7\" type=\"z-cylinder\" coeffs=\"0.0 0.0 {r}\"/>\n</geometry>\n"));
    s
}

fn total(r: &Rig, d: &sm_op_api::Delta) -> f64 {
    d.outputs["deck_volumes"].iter().map(|v| r.volume(*v)).sum()
}

fn with(f: impl FnOnce(&mut OpenmcOptions)) -> Option<OpenmcOptions> {
    let mut o = OpenmcOptions::default();
    f(&mut o);
    Some(o)
}

#[test]
fn a_hexagonal_container_of_general_planes_needs_only_bounds_z() {
    let (a, r, h) = (2.0, 0.5, 3.0);
    let g = hex_deck(a, r);
    let m = materials(2);
    let hex_area = 2.0 * 3f64.sqrt() * a * a;

    // Without z: refused, naming the axis and the cell, and not the axes the planes bound.
    let e = Rig::new().import(&g, Some(&m)).unwrap_err().to_string();
    assert!(e.contains("csg.unbounded"), "{e}");
    assert!(e.contains("axis z has no bounding surface in cell "), "{e}");
    assert!(e.contains("options.bounds_z"), "{e}");
    assert!(!e.contains("axis x") && !e.contains("axis y"), "{e}");

    // With bounds_z only, x and y come from the planes: the volumes are the analytic ones.
    let mut rig = Rig::new();
    let d = rig.import_with(&g, Some(&m), with(|o| o.bounds_z = Some([0.0, h]))).expect("import with bounds_z");
    let vols = &d.outputs["deck_volumes"];
    assert_eq!(vols.len(), 2);
    let sum = total(&rig, &d);
    assert!((sum - hex_area * h).abs() <= 1e-9 * hex_area * h, "{sum} vs {}", hex_area * h);
    let fuel = vols.iter().map(|v| rig.volume(*v)).fold(f64::INFINITY, f64::min);
    let want = std::f64::consts::PI * r * r * h;
    assert!((fuel - want).abs() <= 1e-9 * want, "fuel {fuel} vs {want}");

    // The six-number box that holds the prism gives the same volumes; a given axis replaces that
    // axis of `bounds`.
    let mut six = Rig::new();
    let d6 = six.import_with(&g, Some(&m), with(|o| o.bounds = Some([-3.0, -3.0, 0.0, 3.0, 3.0, h]))).expect("six numbers");
    assert!((total(&six, &d6) - sum).abs() <= 1e-9 * sum);
    let mut over = Rig::new();
    let d7 = over
        .import_with(
            &g,
            Some(&m),
            with(|o| {
                o.bounds = Some([-3.0, -3.0, -9.0, 3.0, 3.0, 9.0]);
                o.bounds_z = Some([0.0, h]);
            }),
        )
        .expect("bounds with bounds_z");
    assert!((total(&over, &d7) - sum).abs() <= 1e-9 * sum);
}

#[test]
fn the_refusal_names_every_unbounded_axis_and_the_cell() {
    // A slab between two x planes: y and z are open.
    let g = fixture("ex_slab_mg", "geometry.xml");
    let m = fixture("ex_slab_mg", "materials.xml");
    let e = Rig::new().import(&g, Some(&m)).unwrap_err().to_string();
    assert!(e.contains("csg.unbounded") && e.contains("axis y") && e.contains("axis z") && !e.contains("axis x"), "{e}");
    assert!(e.contains("in cell 1") && e.contains("options.bounds_y") && e.contains("options.bounds_z"), "{e}");
    // Giving one of the two leaves the other named.
    let e = Rig::new().import_with(&g, Some(&m), with(|o| o.bounds_y = Some([-1.0, 1.0]))).unwrap_err().to_string();
    assert!(e.contains("axis z") && !e.contains("axis y"), "{e}");
    // Giving both imports: the slab volume is length x width x height.
    let mut rig = Rig::new();
    let d = rig
        .import_with(
            &g,
            Some(&m),
            with(|o| {
                o.bounds_y = Some([-1.0, 1.0]);
                o.bounds_z = Some([0.0, 2.0]);
            }),
        )
        .expect("slab with bounds_y and bounds_z");
    let want = 929.45 * 2.0 * 2.0;
    assert!((total(&rig, &d) - want).abs() <= 1e-9 * want);
}

#[test]
fn a_bad_axis_interval_is_refused_naming_the_key() {
    let g = hex_deck(2.0, 0.5);
    let m = materials(2);
    for (name, o) in [
        ("bounds_z", with(|o| o.bounds_z = Some([2.0, 1.0]))),
        ("bounds_x", with(|o| o.bounds_x = Some([1.0, 1.0]))),
        ("bounds_y", with(|o| o.bounds_y = Some([3.0, -3.0]))),
    ] {
        let e = Rig::new().import_with(&g, Some(&m), o).unwrap_err().to_string();
        assert!(e.contains("csg.invalid") && e.contains(name), "{name}: {e}");
    }
}

/// `slab_hex7` without its z planes: a hexagonal lattice of seven pins in a box with no z limit.
#[test]
fn a_hexagonal_lattice_without_z_planes_takes_bounds_z() {
    let g = hex_fixture("slab_hex7", "geometry.xml")
        .replace("region=\"10 -11 12 -13 8 -9\"", "region=\"10 -11 12 -13\"")
        .replace("  <cell id=\"2\" material=\"2\" region=\"10 -11 12 -13 9 -14\" universe=\"0\"/>\n", "");
    let m = hex_fixture("slab_hex7", "materials.xml");
    let e = Rig::new().import(&g, Some(&m)).unwrap_err().to_string();
    assert!(e.contains("csg.unbounded") && e.contains("axis z has no bounding surface") && e.contains("options.bounds_z"), "{e}");
    let mut rig = Rig::new();
    let d = rig.import_with(&g, Some(&m), with(|o| o.bounds_z = Some([-1.0, 1.0]))).expect("import with bounds_z");
    let want = 12.0 * 12.0 * 2.0;
    let sum = total(&rig, &d);
    assert!((sum - want).abs() <= 1e-9 * want, "{sum} vs {want}");
}

/// A region with 40 nested parenthesised intersections (a deck written by a generator) used to cost
/// two visits per level, 2^40 in all; it now places and bounds at once.
#[test]
fn a_deeply_nested_region_is_bounded_at_once() {
    use sm_csgbrep::deck::{bounds_of, place};
    let depth = 40;
    let mut region = format!("-{}", depth + 1);
    for k in (1..=depth).rev() {
        region = format!("{k} ({region})");
    }
    let mut s = format!("<geometry>\n  <cell id=\"1\" material=\"1\" region=\"{region}\" universe=\"0\"/>\n");
    for k in 1..=depth + 1 {
        s.push_str(&format!("  <surface id=\"{k}\" type=\"z-plane\" coeffs=\"{}\"/>\n", f64::from(k)));
    }
    s.push_str("</geometry>\n");
    let ir = sm_csgio::openmc::import(&s, None).expect("deck");
    let placed = place(&ir, &std::collections::BTreeMap::new(), 100).expect("place");
    let b = bounds_of(&placed.cells[0].expr, &placed.surfaces);
    // z > 1, ..., z > 40 and z < 41: the tightest lower side is 40.
    assert_eq!((b.lo[2], b.hi[2]), (f64::from(depth), f64::from(depth) + 1.0));
}
