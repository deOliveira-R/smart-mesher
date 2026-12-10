//! W5-BOOL-SLAB-TESTS: regression tests for the slab over the hexagon ring (INT-ARRANGE-LOOPS),
//! with and without a pin cylinder in each hexagon, imprinted in one pass and pairwise.
//!
//! The tests that pass pin what works. Imprinting the slab and all annuli and pins in ONE pass
//! used to return Ok but silently wrong (no interface faces, no pin circles); it is now refused
//! with `Unsupported` (W6-BL-9 keeps the real fix). Pairwise with pins works for half = 6 and is
//! refused (`Unsupported`) for half = 3.
//!
//! Contact plane z = 1. Each hexagon (flat-to-flat 2) has area 2 sqrt(3); a pin of radius 0.5
//! cuts a disc of area pi/4 out of it (the pin is its own body, the hexagon keeps the annulus).

mod common;

use common::*;
use sm_boolean::{BoolOptions, BoolRule, BooleanError, CutTool, ImprintOptions, WebcutOptions, boolean, imprint_bodies, webcut};
use sm_core::{EntityId, Point3, Vector3};
use sm_geom_api::{Cylinder, Frame, SurfaceDef};
use sm_topo_api::{CellComplex, Dim, TopologyView, TopologyViewExt};

const PITCH: f64 = 2.0;
const PIN_R: f64 = 0.5;

fn hex_area() -> f64 {
    2.0 * 3f64.sqrt()
}

/// A hexagonal prism between `z0` and `z1`, cut from a brick by six planes.
fn hex_prism(t: &mut CellComplex, op: &mut u64, c: [f64; 2], z0: f64, z1: f64) -> EntityId {
    let big = PITCH * 4.0;
    let mut body = brick(t, *op, [c[0] - big, c[1] - big, z0], [2.0 * big, 2.0 * big, z1 - z0]).body;
    *op += 1;
    for k in 0..6 {
        let a = f64::from(k) * core::f64::consts::FRAC_PI_3;
        let n = Vector3::new(a.cos(), a.sin(), 0.0);
        let o = Point3::new(c[0] + 0.5 * PITCH * n.x, c[1] + 0.5 * PITCH * n.y, 0.0);
        let r =
            in_op(t, *op, |t| webcut(t, &[body], &CutTool::Plane { origin: o, normal: n }, &WebcutOptions::default())).expect("hex cut");
        *op += 1;
        body = r.negative[0];
    }
    body
}

fn ring_centres() -> Vec<[f64; 2]> {
    let mut v = vec![[0.0, 0.0]];
    for k in 0..6 {
        let a = f64::from(k) * core::f64::consts::FRAC_PI_3;
        v.push([PITCH * a.cos(), PITCH * a.sin()]);
    }
    v
}

/// Split a hexagonal prism by a pin cylinder: returns (annulus body, pin body).
fn add_pin(t: &mut CellComplex, op: &mut u64, hex: EntityId, c: [f64; 2]) -> (EntityId, EntityId) {
    let f = Frame::from_zx(Point3::new(c[0], c[1], 0.0), Vector3::new(0.0, 0.0, 1.0), Vector3::new(1.0, 0.0, 0.0)).unwrap();
    let tool = CutTool::Surface { surface: SurfaceDef::Cylinder(Cylinder::new(f, PIN_R).unwrap()), window: None };
    let r = in_op(t, *op, |t| webcut(t, &[hex], &tool, &WebcutOptions::default())).expect("pin cut");
    *op += 1;
    assert_eq!((r.negative.len(), r.positive.len()), (1, 1));
    (r.positive[0], r.negative[0])
}

/// Which ring bodies take part in the imprint.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Ring {
    /// Plain hexagonal prisms (no pins).
    Hexes,
    /// Hexagons with a cylindrical hole (the pin bodies are left out).
    Annuli,
    /// The pin cylinders alone.
    Pins,
    /// Annuli and pins together.
    Both,
}

struct Scene {
    t: CellComplex,
    op: u64,
    slab: EntityId,
    /// The bodies to imprint on the slab, in ring order.
    ring: Vec<EntityId>,
}

/// A slab `[-half, half]^2` of height 1 over (`above`) or under the ring; contact plane z = 1.
fn build(half: f64, above: bool, mode: Ring) -> Scene {
    let mut t = CellComplex::new();
    let mut op = 1;
    let (z0, zs0) = if above { (0.0, 1.0) } else { (1.0, 0.0) };
    let slab = brick(&mut t, op, [-half, -half, zs0], [2.0 * half, 2.0 * half, 1.0]).body;
    op += 1;
    let mut ring = Vec::new();
    for c in ring_centres() {
        let h = hex_prism(&mut t, &mut op, c, z0, z0 + 1.0);
        if mode == Ring::Hexes {
            ring.push(h);
            continue;
        }
        let (annulus, pin) = add_pin(&mut t, &mut op, h, c);
        if matches!(mode, Ring::Annuli | Ring::Both) {
            ring.push(annulus);
        }
        if matches!(mode, Ring::Pins | Ring::Both) {
            ring.push(pin);
        }
    }
    Scene { t, op, slab, ring }
}

/// Check the slab's contact-plane faces analytically and return the canonical hash.
///
/// Expected interface faces (area): `Hexes` 7 x hexagon; `Annuli` 7 x (hexagon - disc), the discs
/// being free faces; `Pins` 7 x disc; `Both` both sets. The contact plane is tiled exactly.
fn verify(r: &Scene, half: f64, mode: Ring) -> u64 {
    let t = &r.t;
    assert_valid(t);
    let slab_vol = t.boundary(r.slab)[0].cell;
    let disc = core::f64::consts::PI * PIN_R * PIN_R;
    let full = 4.0 * half * half;
    let (mut iface, mut free, mut sum) = (Vec::new(), Vec::new(), 0.0);
    for &f in t.volume_faces(slab_vol) {
        if !t.face_outline(f).iter().all(|p| (p.z - 1.0).abs() < 1e-12) {
            continue;
        }
        let area = t.face_moments(f).expect("moments").area;
        sum += area;
        if t.is_interface_face(f) {
            iface.push(area);
        } else {
            free.push(area);
        }
    }
    assert!((sum - full).abs() < 1e-12 * full, "{sum} vs {full}");
    let hex_if = match mode {
        Ring::Hexes => hex_area(),
        Ring::Annuli | Ring::Both => hex_area() - disc,
        Ring::Pins => 0.0,
    };
    let n_hex = if mode == Ring::Pins { 0 } else { 7 };
    let n_disc = if matches!(mode, Ring::Pins | Ring::Both) { 7 } else { 0 };
    assert_eq!(iface.len(), n_hex + n_disc, "interface faces {iface:?}");
    let near = |v: &[f64], a: f64| v.iter().filter(|x| (**x - a).abs() < 1e-9).count();
    if n_hex > 0 {
        assert_eq!(near(&iface, hex_if), 7, "{iface:?}");
    }
    assert_eq!(near(&iface, disc), n_disc, "{iface:?}");
    // Free faces: the outer remainder, plus the empty discs when the pins are not imprinted.
    let discs_free = if mode == Ring::Annuli { 7 } else { 0 };
    assert_eq!(near(&free, disc), discs_free, "{free:?}");
    let covered = match mode {
        Ring::Pins => 7.0 * disc,
        _ => 7.0 * hex_area(),
    };
    let remainder: f64 = free.iter().sum::<f64>() - discs_free as f64 * disc;
    assert!((remainder - (full - covered)).abs() < 1e-9, "{remainder}");
    let vol = volume_of(t, slab_vol);
    assert!((vol - full).abs() < 1e-9 * full, "{vol} vs {full}");
    // Every face bounds one volume, or two different ones and then it is an interface face.
    for &f in t.cells(Dim::Face) {
        let mut vols: Vec<EntityId> = t.coboundary(f).iter().map(|u| u.cell).collect();
        vols.sort();
        vols.dedup();
        assert!((1..=2).contains(&vols.len()), "face {f:?} bounds {} volumes", vols.len());
        assert_eq!(t.is_interface_face(f), vols.len() == 2, "face {f:?}");
    }
    t.canonical_hash()
}

fn imprint(r: &mut Scene, bodies: &[EntityId], op: u64) -> Result<(), BooleanError> {
    in_op(&mut r.t, op, |t| imprint_bodies(t, bodies, &ImprintOptions { merge: true, tol: None })).map(|_| ())
}

fn one_pass(half: f64, above: bool, mode: Ring) -> u64 {
    let mut r = build(half, above, mode);
    let mut bodies = vec![r.slab];
    bodies.extend(r.ring.iter().copied());
    let op = r.op;
    imprint(&mut r, &bodies, op).expect("one-pass imprint");
    verify(&r, half, mode)
}

/// The slab against each ring body in turn.
fn pairwise(half: f64, above: bool, mode: Ring) -> Result<u64, BooleanError> {
    let mut r = build(half, above, mode);
    for (i, &b) in r.ring.clone().iter().enumerate() {
        let (slab, op) = (r.slab, r.op + i as u64);
        imprint(&mut r, &[slab, b], op)?;
    }
    Ok(verify(&r, half, mode))
}

const CASES: [(f64, bool); 4] = [(6.0, true), (6.0, false), (3.0, true), (3.0, false)];

#[test]
fn one_pass_slab_over_plain_hexagons() {
    for (half, above) in CASES {
        one_pass(half, above, Ring::Hexes);
    }
}

#[test]
fn one_pass_slab_over_hexagons_with_holes() {
    for (half, above) in CASES {
        one_pass(half, above, Ring::Annuli);
    }
}

#[test]
fn one_pass_slab_over_pins() {
    for (half, above) in CASES {
        one_pass(half, above, Ring::Pins);
    }
}

#[test]
fn pairwise_slab_over_pins() {
    for (half, above) in CASES {
        pairwise(half, above, Ring::Pins).expect("pairwise pins");
    }
}

#[test]
fn pairwise_slab_over_plain_hexagons() {
    for above in [true, false] {
        pairwise(6.0, above, Ring::Hexes).expect("pairwise hexagons");
        pairwise(6.0, above, Ring::Annuli).expect("pairwise annuli");
    }
}

#[test]
fn pairwise_slab_with_edges_on_the_hull_is_refused_not_wrong() {
    // With the slab edges on the outer hexagon flats (half = 3) a later cut joins two loops of
    // the slab face: Unsupported today (the one-pass imprint is the supported route).
    for above in [true, false] {
        let e = pairwise(3.0, above, Ring::Hexes).expect_err("pairwise, hull edges");
        assert!(matches!(e, BooleanError::Unsupported(_)), "{e}");
    }
}

#[test]
fn one_pass_slab_over_hexagons_with_pins_is_refused_not_wrong() {
    for (half, above) in CASES {
        let mut r = build(half, above, Ring::Both);
        let mut bodies = vec![r.slab];
        bodies.extend(r.ring.iter().copied());
        let op = r.op;
        let e = imprint(&mut r, &bodies, op).expect_err("one-pass, annuli and pins");
        assert!(matches!(e, BooleanError::Unsupported(m) if m.contains("pairwise")), "{e}");
    }
}

#[test]
fn pairwise_slab_over_hexagons_with_pins() {
    // 14 interface faces: 7 (hexagon - disc) and 7 discs, tiling the contact plane exactly.
    for above in [true, false] {
        pairwise(6.0, above, Ring::Both).expect("pairwise annuli and pins");
    }
}

#[test]
fn pairwise_pinned_slab_with_edges_on_the_hull_is_refused_not_wrong() {
    for above in [true, false] {
        let e = pairwise(3.0, above, Ring::Both).expect_err("pairwise pinned, hull edges");
        assert!(matches!(e, BooleanError::Unsupported(_)), "{e}");
    }
}

#[test]
fn slab_against_the_united_pinned_ring_imprints() {
    for half in [6.0, 3.0] {
        united_ring(half);
    }
}

fn united_ring(half: f64) {
    // The importer's shape: one body made of the ring (annuli and pins united).
    let mut r = build(half, true, Ring::Both);
    let mut op = r.op;
    let mut cur = r.ring[0];
    for &b in &r.ring[1..] {
        let o = op;
        op += 1;
        cur = in_op(&mut r.t, o, |t| boolean(t, BoolRule::Unite, &[cur], &[b], &BoolOptions::default())).expect("unite").bodies[0];
    }
    let slab = r.slab;
    imprint(&mut r, &[slab, cur], op).expect("imprint");
    assert_valid(&r.t);
    let slab_vol = r.t.boundary(slab)[0].cell;
    let full = 4.0 * half * half;
    assert!((volume_of(&r.t, slab_vol) - full).abs() < 1e-9 * full);
    // Analytic: 7 interface faces of area 2 sqrt(3), the remainder 144 - 14 sqrt(3) is free.
    let (mut iface, mut free) = (Vec::new(), Vec::new());
    for &f in r.t.volume_faces(slab_vol) {
        if !r.t.face_outline(f).iter().all(|p| (p.z - 1.0).abs() < 1e-12) {
            continue;
        }
        let area = r.t.face_moments(f).expect("moments").area;
        if r.t.is_interface_face(f) { iface.push(area) } else { free.push(area) }
    }
    assert_eq!(iface.len(), 7, "{iface:?}");
    assert!(iface.iter().all(|a| (a - hex_area()).abs() < 1e-9), "{iface:?}");
    let rem = full - 7.0 * hex_area();
    assert!((free.iter().sum::<f64>() - rem).abs() < 1e-9, "{free:?}");
    if half == 3.0 {
        // The hull cuts the remainder into two free faces.
        assert_eq!(free.len(), 2, "{free:?}");
        assert!(free.iter().all(|a| (a - rem / 2.0).abs() < 1e-9), "{free:?}");
    }
}

#[test]
fn the_slab_imprints_are_deterministic_across_runs_and_thread_counts() {
    let run = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| {
            (
                one_pass(6.0, true, Ring::Annuli),
                one_pass(3.0, false, Ring::Pins),
                pairwise(3.0, false, Ring::Pins).unwrap(),
                pairwise(6.0, true, Ring::Both).unwrap(),
            )
        })
    };
    let base = run(1);
    for threads in [1, 4] {
        assert_eq!(run(threads), base, "{threads} threads");
    }
}

#[test]
fn one_pass_slab_over_polygonal_hole_and_filler_works() {
    // Plate [0,4]^2 with a square hole [1,3]^2, a filler brick, and a slab above or below.
    for above in [true, false] {
        let mut t = new_cc();
        let (z0, zs) = if above { (0.0, 1.0) } else { (1.0, 0.0) };
        let a = brick(&mut t, 1, [0.0, 0.0, z0], [4.0, 4.0, 1.0]).body;
        let b = brick(&mut t, 2, [1.0, 1.0, z0 - 1.0], [2.0, 2.0, 3.0]).body;
        let holed = in_op(&mut t, 3, |t| boolean(t, BoolRule::Subtract, &[a], &[b], &BoolOptions::default())).expect("sub").bodies[0];
        let fill = brick(&mut t, 4, [1.0, 1.0, z0], [2.0, 2.0, 1.0]).body;
        let slab = brick(&mut t, 5, [-1.0, -1.0, zs], [6.0, 6.0, 1.0]).body;
        in_op(&mut t, 6, |t| imprint_bodies(t, &[slab, holed, fill], &ImprintOptions { merge: true, tol: None })).expect("imprint");
        assert_valid(&t);
        let sv = t.boundary(slab)[0].cell;
        let mut faces = Vec::new();
        for &f in t.volume_faces(sv) {
            if t.face_outline(f).iter().all(|p| (p.z - 1.0).abs() < 1e-12) {
                faces.push((t.face_moments(f).expect("moments").area, t.is_interface_face(f)));
            }
        }
        faces.sort_by(|x, y| x.0.total_cmp(&y.0));
        let want = [(4.0, true), (12.0, true), (20.0, false)];
        assert_eq!(faces.len(), 3, "{faces:?}");
        for (g, w) in faces.iter().zip(want) {
            assert!((g.0 - w.0).abs() < 1e-9 && g.1 == w.1, "above={above} {faces:?}");
        }
    }
}
