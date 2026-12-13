//! W5 INT-TOOLS-WIRE: sphere, torus, cone and elliptic cylinder decks import with analytic
//! volumes, `bounds_of` reads them, and what stays refused is typed and names the surface.
//!
//! Every deck is inline (nothing touches `$TMPDIR`); the corpus decks are in
//! `tools_wire_refcorpus.rs` (gated on the reference corpus).
use crate::common;

use std::collections::BTreeMap;
use std::f64::consts::PI;

use common::*;
use proptest::prelude::*;
use sm_csgbrep::deck::{Bounds, Placed, bounds_of, place};
use sm_csgio::openmc;
use sm_model_api::Domain;

/// A deck: `cells` are `(material id, region)` of universe 0, `surfaces` extra surface elements,
/// and the container box `[-b, b]^2 x [zl, zh]` is surfaces 101 to 106 (vacuum).
fn deck(cells: &[(u32, &str)], surfaces: &str, b: f64, (zl, zh): (f64, f64)) -> String {
    let mut s = String::from("<?xml version='1.0' encoding='UTF-8'?>\n<geometry>\n");
    for (i, (m, r)) in cells.iter().enumerate() {
        s.push_str(&format!("  <cell id=\"{}\" material=\"{m}\" region=\"{r}\" universe=\"0\"/>\n", i + 1));
    }
    s.push_str(surfaces);
    for (id, ty, c) in
        [(101, "x-plane", -b), (102, "x-plane", b), (103, "y-plane", -b), (104, "y-plane", b), (105, "z-plane", zl), (106, "z-plane", zh)]
    {
        s.push_str(&format!("  <surface id=\"{id}\" type=\"{ty}\" boundary=\"vacuum\" coeffs=\"{c}\"/>\n"));
    }
    s.push_str("</geometry>\n");
    s
}

const BOX: &str = "101 -102 103 -104 105 -106";

/// Volume per material name of an imported deck, after the structural checks every import must pass.
fn per_material(geometry: &str, n_mats: u32) -> BTreeMap<String, f64> {
    let mut r = Rig::new();
    let d = r.import(geometry, Some(&materials(n_mats))).unwrap_or_else(|e| panic!("{e}"));
    assert!(sm_topo_api::validate(r.topo()).is_empty(), "topo.validate");
    // Conformal: every face is used by at most two volumes, and the interior ones by exactly two.
    let vols = &d.outputs["deck_volumes"];
    let mut uses: BTreeMap<sm_core::EntityId, usize> = BTreeMap::new();
    for &v in vols {
        for &f in r.topo().volume_faces(v) {
            *uses.entry(f).or_default() += 1;
        }
    }
    for (f, n) in &uses {
        let owners = r.topo().coboundary(*f).iter().filter(|i| r.topo().dim_of(i.cell) == Some(sm_topo_api::Dim::Volume)).count();
        assert_eq!(*n, owners, "face {f} is used by {owners} volumes, {n} of them deck volumes");
        assert!(*n <= 2);
    }
    let mut by = BTreeMap::new();
    for c in r.model().colors().filter(|c| c.domain == Domain::Volume) {
        for v in r.model().volumes_of_color(c.id) {
            if vols.contains(&v) {
                *by.entry(c.name.clone()).or_default() += r.volume(v);
            }
        }
    }
    by
}

fn close(what: &str, got: f64, want: f64, tol: f64) {
    assert!((got - want).abs() <= tol * want.abs().max(1.0), "{what}: {got} vs analytic {want}");
}

fn surf_sphere(id: u32, c: [f64; 3], r: f64) -> String {
    format!("  <surface id=\"{id}\" type=\"sphere\" coeffs=\"{} {} {} {r}\"/>\n", c[0], c[1], c[2])
}

#[test]
fn a_sphere_in_a_box_has_the_analytic_volumes() {
    let g = deck(&[(1, "-1"), (2, &format!("1 {BOX}"))], &surf_sphere(1, [0.0; 3], 3.0), 5.0, (-5.0, 5.0));
    let by = per_material(&g, 2);
    let ball = 4.0 / 3.0 * PI * 27.0;
    close("ball", by["m1"], ball, 1e-9);
    close("rest", by["m2"], 1000.0 - ball, 1e-9);
}

#[test]
fn a_ring_torus_has_the_volume_two_pi_squared_r_r_squared() {
    // z-torus about (0, 0, 0.5): A = R = 3, B = C = r = 0.6.
    let s = "  <surface id=\"1\" type=\"z-torus\" coeffs=\"0 0 0.5 3 0.6 0.6\"/>\n";
    let g = deck(&[(1, "-1"), (2, &format!("1 {BOX}"))], s, 5.0, (-5.0, 5.0));
    let by = per_material(&g, 2);
    let tor = 2.0 * PI * PI * 3.0 * 0.36;
    close("torus", by["m1"], tor, 1e-9);
    close("rest", by["m2"], 1000.0 - tor, 1e-9);
}

#[test]
fn a_cone_nappe_between_two_planes_is_a_frustum() {
    // z-cone x0 = -3, R^2 = 0.25 (r = 0.5 z): the frustum z in [1, 4], and the slab outside it.
    let s = "  <surface id=\"1\" type=\"z-cone\" coeffs=\"-3 0 0 0.25\"/>\n  <surface id=\"2\" type=\"z-plane\" coeffs=\"1\"/>\n  <surface id=\"3\" type=\"z-plane\" coeffs=\"4\"/>\n";
    let g = deck(&[(1, "-1 2 -3"), (2, "1 2 -3 101 -102 103 -104")], s, 6.0, (0.0, 5.0));
    let by = per_material(&g, 2);
    let frustum = PI * 3.0 / 3.0 * (0.5f64.powi(2) + 0.5 * 2.0 + 2.0f64.powi(2));
    close("frustum", by["m1"], frustum, 1e-9);
    close("outside", by["m2"], 12.0 * 12.0 * 3.0 - frustum, 1e-9);
}

#[test]
fn a_double_nappe_cone_and_its_outside_fill_the_box() {
    // The apex is inside the box (off its centre line, see the known-limit test): both nappes,
    // z in [-2, 2], r = 0.5 |z|.
    let s = "  <surface id=\"1\" type=\"z-cone\" coeffs=\"0.3 0.2 0 0.25\"/>\n  <surface id=\"2\" type=\"z-plane\" coeffs=\"-2\"/>\n  <surface id=\"3\" type=\"z-plane\" coeffs=\"2\"/>\n";
    let g = deck(&[(1, "-1 2 -3"), (2, "1 2 -3 101 -102 103 -104")], s, 3.0, (-3.0, 3.0));
    let by = per_material(&g, 2);
    // 2/3 pi k h^3 with k = R^2 = 0.25, h = 2.
    let two = 2.0 / 3.0 * PI * 0.25 * 8.0;
    close("double nappe", by["m1"], two, 1e-9);
    close("outside", by["m2"], 6.0 * 6.0 * 4.0 - two, 1e-9);
}

#[test]
fn plus_cone_and_minus_cone_sum_to_the_box() {
    let s = "  <surface id=\"1\" type=\"z-cone\" coeffs=\"0.5 -0.25 0.5 0.3\"/>\n";
    let g = deck(&[(1, "-1 101 -102 103 -104 105 -106"), (2, &format!("1 {BOX}"))], s, 5.0, (-5.0, 5.0));
    // Both nappes of the cone span the box in z, so the volume inside is a closed form too:
    // each nappe 1/3 pi k h^3 with k = 0.3, up to z0 + 5 (4.5) and down to z0 - 5 (-5.5 -> 5.5 away),
    // but the radius 0.5477 * 4.5 = 2.46 and 0.5477 * 5.5 = 3.01 stay inside x, y in [-5, 5].
    let by = per_material(&g, 2);
    let inside = PI / 3.0 * 0.3 * (4.5f64.powi(3) + 5.5f64.powi(3));
    close("-cone", by["m1"], inside, 1e-9);
    close("+cone + -cone", by["m1"] + by["m2"], 1000.0, 1e-9);
}

#[test]
fn an_elliptic_cylinder_quadric_has_the_volume_pi_a_b_h() {
    // x^2 / 4 + y^2 - 1 = 0: a = 2, b = 1 about the z axis; z in [-2, 3].
    let s = "  <surface id=\"1\" type=\"quadric\" coeffs=\"0.25 1 0 0 0 0 0 0 0 -1\"/>\n";
    let g = deck(&[(1, "-1 105 -106"), (2, &format!("1 {BOX}"))], s, 5.0, (-2.0, 3.0));
    let by = per_material(&g, 2);
    let ell = PI * 2.0 * 1.0 * 5.0;
    close("ellipse", by["m1"], ell, 1e-9);
    close("rest", by["m2"], 10.0 * 10.0 * 5.0 - ell, 1e-9);
}

#[test]
fn a_sphere_written_as_a_quadric_is_a_sphere() {
    // (x-1)^2 + y^2 + z^2 - 4 = 0.
    let s = "  <surface id=\"1\" type=\"quadric\" coeffs=\"1 1 1 0 0 0 -2 0 0 -3\"/>\n";
    let g = deck(&[(1, "-1"), (2, &format!("1 {BOX}"))], s, 5.0, (-5.0, 5.0));
    let by = per_material(&g, 2);
    close("ball", by["m1"], 4.0 / 3.0 * PI * 8.0, 1e-9);
}

/// Five nested spheres of the radii of a TRISO particle, in a 0.1 cube; `shift` moves the centre of
/// sphere `i` by `shift * i` along x.
fn triso_deck(shift: f64) -> (String, [f64; 5]) {
    let r = [0.02125, 0.0345, 0.0385, 0.0425, 0.0465];
    let mut s = String::new();
    let mut cells = vec![(1, "-1".to_string())];
    for (i, x) in r.iter().enumerate() {
        s.push_str(&surf_sphere(i as u32 + 1, [shift * i as f64, 0.0, 0.0], *x));
    }
    for i in 1..5 {
        cells.push((i as u32 + 1, format!("{} -{}", i, i + 1)));
    }
    cells.push((6, format!("5 {BOX}")));
    let refs: Vec<(u32, &str)> = cells.iter().map(|(m, r)| (*m, r.as_str())).collect();
    (deck(&refs, &s, 0.05, (-0.05, 0.05)), r)
}

#[test]
fn nested_spheres_have_shell_volumes() {
    // Centres 1e-4 apart: still nested (the gaps are 3e-3 and more), so the shells are analytic.
    let (g, r) = triso_deck(1e-4);
    let by = per_material(&g, 6);
    let ball = |x: f64| 4.0 / 3.0 * PI * x.powi(3);
    close("kernel", by["m1"], ball(r[0]), 1e-9);
    for i in 1..5 {
        close(&format!("shell {i}"), by[&format!("m{}", i + 1)], ball(r[i]) - ball(r[i - 1]), 1e-9);
    }
    close("matrix", by["m6"], 0.001 - ball(r[4]), 1e-9);
}

/// Concentric spheres (TRISO probe (b) of INT-CODES; W6-BL-2). The ball cut by its inner sphere has
/// its centre as interior point, which the kernel used to project onto the tool sphere (whose
/// centre it is): `csg.kernel`, "projection from sphere centre". Fixed in sm-boolean (W6-0b part 2),
/// so the deck now imports with analytic shell volumes, like the same spheres 1e-4 off-centre.
#[test]
fn concentric_spheres_have_shell_volumes() {
    let (g, r) = triso_deck(0.0);
    let by = per_material(&g, 6);
    let ball = |x: f64| 4.0 / 3.0 * PI * x.powi(3);
    close("kernel", by["m1"], ball(r[0]), 1e-9);
    for i in 1..5 {
        close(&format!("shell {i}"), by[&format!("m{}", i + 1)], ball(r[i]) - ball(r[i - 1]), 1e-9);
    }
    close("matrix", by["m6"], 0.001 - ball(r[4]), 1e-9);
}

/// KNOWN LIMIT (sm-boolean, W5 follow-up; the "cone apex on a face" probe of INT-TOOLS-WIRE step 1):
/// the nappe cut of a piece whose bottom face is centred on the apex is refused (the same piece
/// with the apex off the centre line cuts, see `a_double_nappe_cone_and_its_outside_fill_the_box`).
#[test]
fn known_limit_a_cone_apex_at_the_centre_of_a_piece_face_is_refused() {
    let s = "  <surface id=\"1\" type=\"z-cone\" coeffs=\"0 0 0 0.25\"/>\n  <surface id=\"2\" type=\"z-plane\" coeffs=\"-2\"/>\n  <surface id=\"3\" type=\"z-plane\" coeffs=\"2\"/>\n";
    let g = deck(&[(1, "-1 2 -3"), (2, "1 2 -3 101 -102 103 -104")], s, 3.0, (-3.0, 3.0));
    let e = Rig::new().import(&g, Some(&materials(2))).unwrap_err().to_string();
    assert!(e.contains("csg.kernel") && e.contains("deck surface 1"), "{e}");
}

fn bounds_of_cell(geometry: &str, cell: usize) -> Bounds {
    let ir = openmc::import(geometry, None).expect("deck");
    let placed: Placed = place(&ir, &BTreeMap::new(), 1000).expect("place");
    bounds_of(&placed.cells[cell].expr, &placed.surfaces)
}

/// The cell of material `m` (one per material in these decks).
fn cell_of(geometry: &str, m: u32) -> Bounds {
    let ir = openmc::import(geometry, None).expect("deck");
    let placed = place(&ir, &BTreeMap::new(), 1000).expect("place");
    let i = placed.cells.iter().position(|c| c.origin.cell == m).expect("cell");
    bounds_of(&placed.cells[i].expr, &placed.surfaces)
}

fn assert_box(what: &str, b: &Bounds, lo: [f64; 3], hi: [f64; 3]) {
    for a in 0..3 {
        assert!((b.lo[a] - lo[a]).abs() <= 1e-12 * lo[a].abs().max(1.0) || b.lo[a] == lo[a], "{what}: lo[{a}] = {} vs {}", b.lo[a], lo[a]);
        assert!((b.hi[a] - hi[a]).abs() <= 1e-12 * hi[a].abs().max(1.0) || b.hi[a] == hi[a], "{what}: hi[{a}] = {} vs {}", b.hi[a], hi[a]);
    }
}

#[test]
fn bounds_of_a_lone_sphere_torus_and_elliptic_cylinder_are_the_analytic_boxes() {
    let sphere = deck(&[(1, "-1")], &surf_sphere(1, [1.0, -2.0, 0.5], 1.5), 9.0, (-9.0, 9.0));
    assert_box("sphere", &cell_of(&sphere, 1), [-0.5, -3.5, -1.0], [2.5, -0.5, 2.0]);
    // Axis-aligned torus about (1, 2, 3): R = 3, r = 0.6, axis z, and axis x.
    for (ty, lo, hi) in [("z-torus", [-2.6, -1.6, 2.4], [4.6, 5.6, 3.6]), ("x-torus", [0.4, -1.6, -0.6], [1.6, 5.6, 6.6])] {
        let s = format!("  <surface id=\"1\" type=\"{ty}\" coeffs=\"1 2 3 3 0.6 0.6\"/>\n");
        let g = deck(&[(1, "-1")], &s, 9.0, (-9.0, 9.0));
        assert_box(ty, &cell_of(&g, 1), lo, hi);
    }
    // Elliptic cylinder x^2/4 + (y-1)^2 - 1 = 0 about the z axis: x in [-2, 2], y in [0, 2], z open.
    let s = "  <surface id=\"1\" type=\"quadric\" coeffs=\"0.25 1 0 0 0 0 0 -2 0 0\"/>\n";
    let g = deck(&[(1, "-1")], s, 9.0, (-9.0, 9.0));
    let b = cell_of(&g, 1);
    assert_box(
        "elliptic cylinder xy",
        &Bounds { lo: [b.lo[0], b.lo[1], 0.0], hi: [b.hi[0], b.hi[1], 0.0], ..b },
        [-2.0, 0.0, 0.0],
        [2.0, 2.0, 0.0],
    );
    assert!(b.lo[2] == f64::NEG_INFINITY && b.hi[2] == f64::INFINITY, "the axis stays open");
}

#[test]
fn bounds_of_the_cone_frustum_cell_reads_the_context_planes() {
    // Cell 1 of openmc-cone-torus: `-1 2 -3`, z-cone x0 = -3, k = 0.25, planes z = 1 and z = 4.
    let s = "  <surface id=\"1\" type=\"z-cone\" coeffs=\"-3 0 0 0.25\"/>\n  <surface id=\"2\" type=\"z-plane\" coeffs=\"1\"/>\n  <surface id=\"3\" type=\"z-plane\" coeffs=\"4\"/>\n";
    let g = deck(&[(1, "-1 2 -3")], s, 9.0, (-9.0, 9.0));
    assert_box("frustum", &cell_of(&g, 1), [-5.0, -2.0, 1.0], [-1.0, 2.0, 4.0]);
    // Also with the planes in the other order of the region, and the apex above the slab: the
    // lower nappe is the one that meets z in [-4, -1] (r = 0.5 |z|).
    let g = deck(&[(1, "3 -2 -1")], &s.replace("coeffs=\"1\"", "coeffs=\"-1\"").replace("coeffs=\"4\"", "coeffs=\"-4\""), 9.0, (-9.0, 9.0));
    assert_box("lower nappe", &cell_of(&g, 1), [-5.0, -2.0, -4.0], [-1.0, 2.0, -1.0]);
}

#[test]
fn bounds_of_a_cone_without_an_axial_limit_stays_open() {
    let s = "  <surface id=\"1\" type=\"z-cone\" coeffs=\"0 0 0 0.25\"/>\n";
    let g = deck(&[(1, "-1")], s, 9.0, (-9.0, 9.0));
    let b = bounds_of_cell(&g, 0);
    assert!(!b.finite() && b.lo[0] == f64::NEG_INFINITY && b.hi[0] == f64::INFINITY);
}

#[test]
fn unsupported_quadrics_stay_typed_and_name_the_surface() {
    for (what, coeffs) in
        [("ellipsoid", "1 2 3 0 0 0 0 0 0 -1"), ("hyperboloid", "1 1 -1 0 0 0 0 0 0 -1"), ("paraboloid", "1 1 0 0 0 0 0 0 -1 0")]
    {
        let s = format!("  <surface id=\"7\" type=\"quadric\" coeffs=\"{coeffs}\"/>\n");
        let g = deck(&[(1, &format!("-7 {BOX}"))], &s, 5.0, (-5.0, 5.0));
        let e = Rig::new().import(&g, Some(&materials(1))).unwrap_err().to_string();
        assert!(e.contains("csg.unsupported") && e.contains("surface 7") && e.contains(what), "{what}: {e}");
    }
    // An elliptic torus is refused by the reader, and names the surface type.
    let s = "  <surface id=\"7\" type=\"z-torus\" coeffs=\"0 0 0 3 0.6 0.7\"/>\n";
    let g = deck(&[(1, &format!("-7 {BOX}"))], s, 5.0, (-5.0, 5.0));
    let e = Rig::new().import(&g, Some(&materials(1))).unwrap_err().to_string();
    assert!(e.contains("csg.unsupported") && e.contains("elliptic torus"), "{e}");
}

proptest! {
    #![proptest_config(sm_testkit::strategies::config(8))]

    /// Placed spheres in boxes: ball and remainder have the analytic volumes, for any centre that
    /// keeps the ball clear of the walls.
    #[test]
    fn random_spheres_in_boxes_have_analytic_volumes(r in 0.4..2.0_f64, cx in -1.0..1.0_f64, cy in -1.0..1.0_f64, cz in -1.0..1.0_f64, b in 3.2..5.0_f64) {
        let g = deck(&[(1, "-1"), (2, &format!("1 {BOX}"))], &surf_sphere(1, [cx, cy, cz], r), b, (-b, b));
        let by = per_material(&g, 2);
        let ball = 4.0 / 3.0 * PI * r.powi(3);
        prop_assert!((by["m1"] - ball).abs() <= 1e-9 * ball);
        prop_assert!((by["m1"] + by["m2"] - (2.0 * b).powi(3)).abs() <= 1e-9 * (2.0 * b).powi(3));
    }
}

#[test]
fn the_import_is_deterministic_across_threads() {
    let s = "  <surface id=\"1\" type=\"z-cone\" coeffs=\"-3 0 0 0.25\"/>\n  <surface id=\"2\" type=\"z-plane\" coeffs=\"1\"/>\n  <surface id=\"3\" type=\"z-plane\" coeffs=\"4\"/>\n  <surface id=\"4\" type=\"sphere\" coeffs=\"2 1 3 0.7\"/>\n  <surface id=\"5\" type=\"z-torus\" coeffs=\"2 -2 2.5 1.5 0.3 0.3\"/>\n";
    let g = deck(&[(1, "-1 2 -3"), (2, "-4"), (3, "-5"), (4, "1 2 -3 4 5 101 -102 103 -104")], s, 6.0, (0.0, 5.0));
    let run = || {
        let mut r = Rig::new();
        r.import(&g, Some(&materials(4))).expect("import");
        format!("{:?}", r.hash())
    };
    let a = run();
    assert_eq!(a, run());
    let pool = |n: usize| rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap().install(run);
    assert_eq!(a, pool(1));
    assert_eq!(a, pool(4));
}

#[test]
fn an_elliptic_cone_has_the_frustum_volume_and_bounds() {
    // x^2 / 0.8^2 + y^2 / 0.5^2 - z^2 = 0 between z = 1 and z = 3: sections pi a b z^2.
    let s = "  <surface id=\"1\" type=\"quadric\" coeffs=\"1.5625 4 -1 0 0 0 0 0 0 0\"/>\n  <surface id=\"2\" type=\"z-plane\" coeffs=\"1\"/>\n  <surface id=\"3\" type=\"z-plane\" coeffs=\"3\"/>\n";
    let g = deck(&[(1, "-1 2 -3"), (2, "1 2 -3 101 -102 103 -104")], s, 4.0, (0.0, 5.0));
    let by = per_material(&g, 2);
    let frustum = PI * 0.8 * 0.5 * (27.0 - 1.0) / 3.0;
    close("elliptic frustum", by["m1"], frustum, 1e-9);
    close("outside", by["m2"], 8.0 * 8.0 * 2.0 - frustum, 1e-9);
    assert_box("elliptic cone", &cell_of(&g, 1), [-2.4, -1.5, 1.0], [2.4, 1.5, 3.0]);
}

#[test]
fn a_vacuum_sphere_and_torus_are_sideset_faces() {
    for (s, id) in [
        ("  <surface id=\"1\" type=\"sphere\" boundary=\"vacuum\" coeffs=\"0 0 0 2\"/>\n", "sphere"),
        ("  <surface id=\"1\" type=\"z-torus\" boundary=\"vacuum\" coeffs=\"0 0 0 3 0.6 0.6\"/>\n", "torus"),
    ] {
        let g = format!("<?xml version=\"1.0\"?><geometry><cell id=\"1\" material=\"1\" region=\"-1\" universe=\"0\"/>\n{s}</geometry>");
        let mut r = Rig::new();
        r.import(&g, Some(&materials(1))).unwrap_or_else(|e| panic!("{id}: {e}"));
        let m = r.model();
        let faces = m.color_by_name("vacuum").map(|c| m.faces_of_color(c).len());
        assert_eq!(faces, Some(1), "{id}: the one curved face is the vacuum sideset");
    }
}

/// The literal "cone apex on a face" geometry of the intake draft: the z-cone of `openmc-cone-torus`
/// with its apex (-3, 0, 0) on the bottom face of the box [-6, 6]^2 x [0, 5], whole nappe in the cell.
#[test]
fn a_cone_nappe_with_its_apex_on_the_box_face_has_the_analytic_volume() {
    let s = "  <surface id=\"1\" type=\"z-cone\" coeffs=\"-3 0 0 0.25\"/>\n";
    let g = deck(&[(1, "-1 105 -106"), (2, &format!("1 {BOX}"))], s, 6.0, (0.0, 5.0));
    let by = per_material(&g, 2);
    let nappe = PI * 0.25 * 125.0 / 3.0;
    close("nappe", by["m1"], nappe, 1e-9);
    close("rest", by["m2"], 12.0 * 12.0 * 5.0 - nappe, 1e-9);
}
