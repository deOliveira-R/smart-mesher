//! W5-BOOL-SLAB-TESTS: regression tests for the slab over the hexagon ring (INT-ARRANGE-LOOPS),
//! with and without a pin cylinder in each hexagon, imprinted in one pass and pairwise.
//!
//! W6-BL-9: imprinting the slab and all annuli and pins in ONE pass used to return Ok but silently
//! wrong (no interface faces, no pin circles). Cause: a closed circle edge that nothing cuts was
//! dropped from the coplanar pieces (its two ends are one point), and the pin's wall face, which
//! would have supplied the circle, is shared with the annulus and so excluded. Fixed; the imprint
//! also checks its own outcome (`ImprintIncomplete`). Pairwise with pins works for half = 6 and
//! is refused (`Unsupported`) for half = 3.
//!
//! Contact plane z = 1. Each hexagon (flat-to-flat 2) has area 2 sqrt(3); a pin of radius 0.5
//! cuts a disc of area pi/4 out of it (the pin is its own body, the hexagon keeps the annulus).

use crate::common;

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
fn one_pass_slab_over_hexagons_with_pins() {
    for (half, above) in CASES {
        one_pass(half, above, Ring::Both);
    }
}

#[test]
fn pairwise_slab_over_hexagons_with_pins() {
    // 14 interface faces: 7 (hexagon - disc) and 7 discs, tiling the contact plane exactly.
    for above in [true, false] {
        pairwise(6.0, above, Ring::Both).expect("pairwise annuli and pins");
    }
}

/// W6-0b part 2 follow-up: a slab whose edge x = 0.5 is tangent to the pin circle (r = 0.5) at
/// (0.5, 0), over one hexagon annulus and its pin, is valid input that the kernel cannot imprint:
/// a face of the contact plane has a chain from the vertex where the boundary touches itself to a
/// plain vertex. It is the typed `TangentContact` (a limit the caller can work around by moving the
/// slab edge), not `Internal` (a kernel defect). The slab on either side of the contact plane, and
/// with a slab edge a little off the circle (x = 0.55, a proper overlap), give the other results.
#[test]
fn a_slab_edge_tangent_to_a_pin_circle_is_a_typed_tangent_contact() {
    for above in [false, true] {
        let e = tangent_slab(0.5, above).expect_err("tangent slab edge");
        assert!(
            matches!(e, BooleanError::TangentContact { detail, .. } if detail.contains("touches itself")),
            "above={above}: {e:?}"
        );
        let msg = e.to_string();
        assert!(msg.contains("tangent contact") && !msg.contains("internal error"), "{msg}");
        let op: sm_op_api::OpError = e.into();
        assert_eq!(op.code(), "unsupported");
    }
}

/// The neighbouring valid cases of the tangent slab: the edge cuts the circle (x = 0.45) and the
/// edge clears it (x = 0.55) both imprint.
#[test]
fn a_slab_edge_off_the_pin_circle_imprints() {
    for x in [0.45, 0.55] {
        for above in [false, true] {
            tangent_slab(x, above).unwrap_or_else(|e| panic!("edge x = {x}, above={above}: {e:?}"));
        }
    }
}

/// A slab `[x0, 3] x [-3, 3]` of height 1 on one side of the contact plane z = 1, imprinted in one
/// pass with the hexagon annulus and the pin of the centre hexagon (pin circle r = 0.5 at the origin).
fn tangent_slab(x0: f64, above: bool) -> Result<(), BooleanError> {
    let mut t = CellComplex::new();
    let mut op = 1;
    let (z0, zs0) = if above { (0.0, 1.0) } else { (1.0, 0.0) };
    let slab = brick(&mut t, op, [x0, -3.0, zs0], [3.0 - x0, 6.0, 1.0]).body;
    op += 1;
    let h = hex_prism(&mut t, &mut op, [0.0, 0.0], z0, z0 + 1.0);
    let (annulus, pin) = add_pin(&mut t, &mut op, h, [0.0, 0.0]);
    in_op(&mut t, op, |t| imprint_bodies(t, &[slab, annulus, pin], &ImprintOptions { merge: true, tol: None })).map(|_| ())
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
    // The importer's shape: one body made of the ring (annuli and pins united).
    let mut r = build(6.0, true, Ring::Both);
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
    assert!((volume_of(&r.t, slab_vol) - 144.0).abs() < 1e-9 * 144.0);
    let n = r.t.volume_faces(slab_vol).iter().filter(|&&f| r.t.is_interface_face(f)).count();
    assert!(n >= 1, "the ring's contact face is an interface face");
}

#[test]
fn the_slab_imprints_are_deterministic_across_runs_and_thread_counts() {
    let run = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| (one_pass(6.0, true, Ring::Annuli), one_pass(3.0, false, Ring::Pins), pairwise(3.0, false, Ring::Pins).unwrap()))
    };
    let base = run(1);
    for threads in [1, 4] {
        assert_eq!(run(threads), base, "{threads} threads");
    }
}

#[test]
fn one_pass_nested_pin_deck_is_complete() {
    // Slab over a hexagon annulus, a pin annulus and a core pin, imprinted in one pass: the outcome
    // check passes and the contact plane is tiled by the four interface faces.
    let mut t = CellComplex::new();
    let mut op = 1;
    let slab = brick(&mut t, op, [-3.0, -3.0, 1.0], [6.0, 6.0, 1.0]).body;
    op += 1;
    let h = hex_prism(&mut t, &mut op, [0.0, 0.0], 0.0, 1.0);
    let (annulus, pin) = add_pin(&mut t, &mut op, h, [0.0, 0.0]);
    let f = Frame::from_zx(Point3::new(0.0, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0), Vector3::new(1.0, 0.0, 0.0)).unwrap();
    let tool = CutTool::Surface { surface: SurfaceDef::Cylinder(Cylinder::new(f, 0.25).unwrap()), window: None };
    let r = in_op(&mut t, op, |t| webcut(t, &[pin], &tool, &WebcutOptions::default())).expect("core cut");
    op += 1;
    let bodies = [slab, annulus, r.positive[0], r.negative[0]];
    in_op(&mut t, op, |t| imprint_bodies(t, &bodies, &ImprintOptions { merge: true, tol: None })).expect("one-pass nested");
    assert_valid(&t);
    let slab_vol = t.boundary(slab)[0].cell;
    let mut areas: Vec<f64> = Vec::new();
    for &f in t.volume_faces(slab_vol) {
        if t.face_outline(f).iter().all(|p| (p.z - 1.0).abs() < 1e-12) && t.is_interface_face(f) {
            areas.push(t.face_moments(f).unwrap().area);
        }
    }
    areas.sort_by(f64::total_cmp);
    let pi = core::f64::consts::PI;
    let want = [pi * 0.0625, pi * (0.25 - 0.0625), hex_area() - pi * 0.25];
    assert_eq!(areas.len(), 3, "{areas:?}");
    for (a, w) in areas.iter().zip(want) {
        assert!((a - w).abs() < 1e-9, "{areas:?} vs {want:?}");
    }
}
