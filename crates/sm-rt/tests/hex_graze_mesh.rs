//! W5 H5-RT: hex-lattice grazing with mesh leaves and nested lattices.
//!
//! Lattice of flat-to-flat pitch `p`, side `s = p / sqrt 3`. The world is built from `sm-rt-api`
//! types only (mesh-leaf hexagonal prisms built with `sm-testkit`, no `sm-csgio`). Everything is
//! checked in the pointy-top frame (`LatticeKind::Hex`, flats at 0, 60, 120 degrees); the flat-top
//! lattice (`HexYRows`) is the same world with x and y swapped, so its rays and indices are swapped.
//!
//! * (a) a ray through cell centres, perpendicular to a pair of flats, crosses `n` cells with chord `p`;
//! * (b) a ray on the line of a vertical edge alternates a grazing segment of length `s` (a shared
//!   edge) with an interior vertex-to-vertex chord of `2 s`, so `2 m` rows sum to `3 m s`; a grazing
//!   segment is reported in one of the two cells sharing the edge, the cell of the ray displaced
//!   `1e-9 p` to that side;
//! * (c) the only step of a vertex-line ray of at most the world tolerance is the last one (the exit at
//!   the vertex of the last edge; the exact vertices put it near 1e-16) and the run ends within `3 n` steps; two runs and one thread against many give identical event hashes.
#[path = "common/csg.rs"]
mod csg;

use csg::{SplitMix64, p3, v3};
use rayon::prelude::*;
use sm_core::{Point3, Transform, Vector3};
use sm_mesh_api::SerialAlloc;
use sm_mesh_api::reference::ReferenceMesh;
use sm_rt::{MeshTrackerBuilder, WorldTracker};
use sm_rt_api::{
    BoundarySpec, BuildInput, BuildOptions, ComplementPolicy, ComponentId, ComponentKind, HierInput, InstancePolicy, Lattice, LatticeKind,
    LeafInput, MeshInput, Placement, RegionRule, Scratch, StepEnd, Tracker, WorldSpec,
};
use sm_testkit::meshes::{CellSpec, build_mesh};

const P: f64 = 1.5;
const H: f64 = 2.0;
/// Lattice width and number of rows.
const N: u32 = 8;
const S3: f64 = 1.732_050_807_568_877_2;
/// Side of a hexagon.
const S: f64 = P / S3;

/// Lattice orientation; the pointy-top one is the canonical frame.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Or {
    Pointy,
    Flat,
}
const ORS: [Or; 2] = [Or::Pointy, Or::Flat];

impl Or {
    /// A canonical triple in the world frame (flat-top swaps x and y).
    fn w(self, x: f64, y: f64, z: f64) -> (f64, f64, f64) {
        if self == Or::Pointy { (x, y, z) } else { (y, x, z) }
    }
    fn pt(self, x: f64, y: f64, z: f64) -> Point3 {
        let (a, b, c) = self.w(x, y, z);
        p3(a, b, c)
    }
    fn dir(self, x: f64, y: f64, z: f64) -> Vector3 {
        let (a, b, c) = self.w(x, y, z);
        v3(a, b, c)
    }
    /// Canonical `(q, r)` of a world lattice index.
    fn canon(self, i: [i32; 3]) -> (i32, i32) {
        if self == Or::Pointy { (i[0], i[1]) } else { (i[1], i[0]) }
    }
    fn kind(self, z_pitch: f64) -> LatticeKind {
        if self == Or::Pointy { LatticeKind::Hex { pitch: P, z_pitch } } else { LatticeKind::HexYRows { pitch: P, z_pitch } }
    }
}

/// A hexagonal prism, z in `[0, H]`, circumradius `S`, with exact closed-form vertices (no libm
/// trig, so the mesh is the same on every platform): pointy-top has vertices at `(0, +-S)` and
/// `(+-P/2, +-S/2)`; flat-top is the same with x and y swapped.
fn prism(pointy: bool) -> ReferenceMesh {
    let ring = [(0.5 * P, 0.5 * S), (0.0, S), (-0.5 * P, 0.5 * S), (-0.5 * P, -0.5 * S), (0.0, -S), (0.5 * P, -0.5 * S)];
    let mut pts = Vec::new();
    for z in [0.0, H] {
        for k in 0..6 {
            // The swap mirrors the ring, so flat-top walks it backwards to stay counter-clockwise.
            let (x, y) = if pointy { ring[k] } else { ring[(6 - k) % 6] };
            pts.push(if pointy { [x, y, z] } else { [y, x, z] });
        }
    }
    let mut loops: Vec<Vec<usize>> = vec![(0..6).rev().collect(), (6..12).collect()];
    for i in 0..6 {
        let j = (i + 1) % 6;
        loops.push(vec![i, j, 6 + j, 6 + i]);
    }
    build_mesh(&pts, &[CellSpec::Poly(loops)], &mut SerialAlloc::new()).expect("prism")
}

/// The lattice world; with `nested` the hex lattice sits in the element frame of a 1 x 1 x 2 stack of
/// a large rectangular lattice (layer `k` centred at `z = k H`, so the hex lattice is at `z = k H`).
fn world(o: Or, nested: bool) -> WorldTracker {
    let mesh = prism(o == Or::Pointy);
    let (rules, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
    let leaves = [LeafInput::Mesh(MeshInput::new(&mesh, &rules, &bnd, &comp))];
    let n = N as usize;
    let lat = Lattice::new(o.kind(H), p3(0.0, 0.0, 0.0), [N, N, 1], vec![ComponentId(1); n * n], None);
    let mut comps = vec![
        ComponentKind::Leaf { input: 0 },
        ComponentKind::Union { placements: vec![Placement::new(ComponentId(0), Transform::translation(Vector3::new(0.0, 0.0, -0.5 * H)))] },
        ComponentKind::Lattice(lat),
    ];
    let root = if nested {
        let big = 40.0 * P;
        comps.push(ComponentKind::Union {
            placements: vec![Placement::new(ComponentId(2), Transform::translation(Vector3::new(0.0, 0.0, 0.0)))],
        });
        comps.push(ComponentKind::Lattice(Lattice::new(
            LatticeKind::Rect { pitch: [big, big, H] },
            p3(-0.5 * big, -0.5 * big, -0.5 * H),
            [1, 1, 2],
            vec![ComponentId(3); 2],
            None,
        )));
        4
    } else {
        2
    };
    let spec = WorldSpec::new(comps, ComponentId(root), InstancePolicy::Hierarchical);
    MeshTrackerBuilder
        .build_world(&BuildInput::Hier(HierInput::new(&spec, &leaves, &bnd)), &BuildOptions::default())
        .expect("hex mesh world builds")
        .0
}

/// `(canonical (q, r) of the hex element, distance)`.
type Hop = ((i32, i32), f64);
/// Variants: orientation, nested, z of the lattice.
type Variant = (Or, bool, f64);

/// The steps of one ray merged per element.
struct Run {
    hops: Vec<Hop>,
    steps: usize,
    /// Indices (in order of travel) of the steps of at most the world tolerance.
    tiny: Vec<usize>,
    lost: bool,
}

fn run(w: &WorldTracker, o: Or, org: Point3, d: Vector3) -> Option<Run> {
    let tol = w.info().tol.linear;
    let mut sc = Scratch::new();
    let mut st = w.init_state(org, d, None, &mut sc).ok()?;
    if st.cell.is_none() {
        return None;
    }
    let mut r = Run { hops: Vec::new(), steps: 0, tiny: Vec::new(), lost: false };
    for _ in 0..1000 {
        let before = st.clone();
        let Ok(s) = w.step(&mut st, f64::INFINITY, &mut sc) else {
            r.lost = true;
            return Some(r);
        };
        r.steps += 1;
        // The hex lattice is component 2; the nested rectangular one is level 0 of the nested world.
        let lat = before.levels.iter().rev().find(|l| l.component == ComponentId(2)).map_or([0; 3], |l| l.lattice);
        let e = o.canon(lat);
        if s.dist <= tol {
            r.tiny.push(r.steps - 1);
        }
        // A step of at most tol is an ulp-scale exit step, not a chord: it makes no hop.
        if s.dist > tol {
            match r.hops.last_mut() {
                Some(h) if h.0 == e => h.1 += s.dist,
                _ => r.hops.push((e, s.dist)),
            }
        }
        match s.end {
            StepEnd::Lost(_) => {
                r.lost = true;
                return Some(r);
            }
            StepEnd::Boundary { .. } => return Some(r),
            StepEnd::RegionBoundary { .. } if st.cell.is_none() => return Some(r),
            _ => {}
        }
    }
    r.lost = true;
    Some(r)
}

/// Worlds to test: the single lattice, and both layers of the nested stack.
fn variants() -> Vec<Variant> {
    let mut v = Vec::new();
    for o in ORS {
        v.push((o, false, 0.0));
        v.push((o, true, 0.0));
        v.push((o, true, H));
    }
    v
}

/// A walk: start element, element step, direction.
type Walk = ((i32, i32), (i32, i32), (f64, f64));

/// Canonical centre of element `(q, r)`.
fn centre(q: i32, r: i32) -> (f64, f64) {
    (P * (f64::from(q) + 0.5 * f64::from(r)), 1.5 * S * f64::from(r))
}

#[test]
fn rays_through_centres_cross_n_cells_with_chord_p() {
    let n = N as i32;
    // Lattice directions (perpendicular to the flat pairs): `(start element, step, direction)`.
    let walks: [Walk; 6] = [
        ((0, 0), (1, 0), (1.0, 0.0)),
        ((n - 1, 0), (-1, 0), (-1.0, 0.0)),
        ((0, 0), (0, 1), (0.5, S3 / 2.0)),
        ((0, n - 1), (0, -1), (-0.5, -S3 / 2.0)),
        ((n - 1, 0), (-1, 1), (-0.5, S3 / 2.0)),
        ((0, n - 1), (1, -1), (0.5, -S3 / 2.0)),
    ];
    for (o, nested, z0) in variants() {
        let w = world(o, nested);
        for (start, step, dir) in walks {
            let c = centre(start.0, start.1);
            let r = run(&w, o, o.pt(c.0, c.1, z0), o.dir(dir.0, dir.1, 0.0)).expect("start in the model");
            assert!(!r.lost, "{o:?} nested {nested}: lost");
            assert_eq!(r.hops.len(), N as usize, "{o:?} nested {nested} {start:?}: {:?}", r.hops);
            for (k, h) in r.hops.iter().enumerate() {
                let want = (start.0 + step.0 * k as i32, start.1 + step.1 * k as i32);
                assert_eq!(h.0, want, "{o:?} nested {nested}");
                // The first chord is half a cell (the start is a centre).
                let chord = if k == 0 { 0.5 * P } else { P };
                assert!((h.1 - chord).abs() < 1e-12 * P, "{o:?} nested {nested} {start:?} cell {k}: {} vs {chord}", h.1);
            }
        }
    }
}

/// Canonical y-interval of row `r` on a vertex line: odd rows are interior (`2 s`, vertex to vertex
/// through the centre), even rows graze the shared edge (`s`).
fn row_span(r: i32) -> (f64, f64) {
    let y = 1.5 * S * f64::from(r);
    if r % 2 == 1 { (y - S, y + S) } else { (y - 0.5 * S, y + 0.5 * S) }
}

/// `x = p (a + 1/2)` is a vertex line whose every row has its elements in the rhombus for `a` in `3..=6`.
fn line_x(a: i32) -> f64 {
    P * (f64::from(a) + 0.5)
}

/// The elements of row `r` on line `a`: the one interior (odd rows) or the two sharing the edge (even
/// rows, lower `q` first).
fn row_elements(a: i32, r: i32) -> Vec<(i32, i32)> {
    if r % 2 == 1 { vec![(a - (r - 1) / 2, r)] } else { vec![(a - r / 2, r), (a - r / 2 + 1, r)] }
}

/// Seeded rays on the vertex lines, each checked against the closed form. Returns the number of
/// grazing segments reported in the upper-`q` and lower-`q` element, and an event hash.
fn grazing_battery(w: &WorldTracker, o: Or, z_mid: f64, seed: u64, count: usize) -> (usize, usize, u64) {
    let tol = w.info().tol.linear;
    let mut rng = SplitMix64(seed);
    let (mut hi_q, mut lo_q) = (0usize, 0usize);
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |v: u64| hash = (hash ^ v).wrapping_mul(0x100_0000_01b3);
    for i in 0..count {
        let a = 3 + (rng.next_u64() % 4) as i32;
        let r0 = 1 + 2 * (rng.next_u64() % 4) as i32;
        let up = rng.next_u64().is_multiple_of(2);
        let (lo, hi) = row_span(r0);
        let y0 = 0.5 * (lo + hi) + 0.9 * rng.unit() * S;
        let z = z_mid + 0.8 * 0.5 * H * rng.unit();
        let r = run(w, o, o.pt(line_x(a), y0, z), o.dir(0.0, if up { 1.0 } else { -1.0 }, 0.0)).expect("start inside the model");
        assert!(!r.lost, "{o:?} ray {i}: lost");
        assert!(r.steps <= 3 * N as usize, "{o:?} ray {i}: {} steps", r.steps);
        // A ray leaving the model at the vertex of its last edge may end with a step of ulp length (the
        // documented zero-length leaf exit); no other step is that short, so no hand-back chain forms.
        assert!(r.tiny.iter().all(|&k| k + 1 == r.steps), "{o:?} ray {i}: steps of at most {tol} at {:?} of {}", r.tiny, r.steps);
        // Rows in order of travel.
        let rows: Vec<i32> = if up { (r0..N as i32).collect() } else { (0..=r0).rev().collect() };
        assert_eq!(r.hops.len(), rows.len(), "{o:?} ray {i}: {:?}", r.hops);
        let mut total = 0.0;
        for (k, (&row, h)) in rows.iter().zip(&r.hops).enumerate() {
            let (rlo, rhi) = row_span(row);
            let want = if k == 0 { if up { rhi - y0 } else { y0 - rlo } } else { rhi - rlo };
            assert!((h.1 - want).abs() < 1e-12 * P, "{o:?} ray {i} row {row}: chord {} vs {want}", h.1);
            let els = row_elements(a, row);
            assert!(els.contains(&h.0), "{o:?} ray {i} row {row}: element {:?} not in {els:?}", h.0);
            if els.len() == 2 {
                if h.0 == els[1] {
                    hi_q += 1;
                } else {
                    lo_q += 1;
                }
            }
            total += h.1;
            mix(((h.0.0 as u64) << 32) ^ h.0.1 as u64);
            mix(h.1.to_bits());
        }
        let span = if up { row_span(N as i32 - 1).1 - y0 } else { y0 - row_span(0).0 };
        assert!((total - span).abs() < 1e-12 * P, "{o:?} ray {i}: total {total} vs {span}");
        // Whole rows after the first: `m` grazing and the interior ones sum to `s` and `2 s` each.
        let sum: f64 = r.hops[1..].iter().map(|h| h.1).sum();
        let expect: f64 = rows[1..].iter().map(|q| if q % 2 == 0 { S } else { 2.0 * S }).sum();
        assert!((sum - expect).abs() < 1e-12 * P, "{o:?} ray {i}: rows sum {sum} vs {expect}");
    }
    (hi_q, lo_q, hash)
}

#[test]
fn rays_on_a_vertex_line_alternate_graze_and_interior_chords() {
    for (o, nested, z0) in variants() {
        let w = world(o, nested);
        let seed = 0x5eed_0001 ^ (o as u64) << 8 ^ u64::from(nested) << 16 ^ z0.to_bits();
        let (hi_q, lo_q, _) = grazing_battery(&w, o, z0, seed, 10_000);
        eprintln!("{o:?} nested {nested} z {z0}: grazing segments in the upper-q element {hi_q}, lower-q {lo_q}");
        // The documented tie rule (descending `(r, q)`): always the upper-`q` element, never a hashed side.
        assert_eq!(lo_q, 0, "{o:?} nested {nested}: tie side");
        assert!(hi_q > 10_000, "{o:?} nested {nested}: {hi_q} grazing segments");
    }
}

/// The reported element of a grazing segment is the one of the ray displaced `1e-9 p` to its side.
#[test]
fn a_grazing_segment_is_in_the_element_of_the_displaced_ray() {
    for (o, nested, z0) in variants() {
        let w = world(o, nested);
        let mut rng = SplitMix64(0xd15b_1ace ^ (o as u64) << 8 ^ u64::from(nested));
        let mut matched = 0;
        for i in 0..200 {
            let a = 3 + (rng.next_u64() % 4) as i32;
            let r0 = 1 + 2 * (rng.next_u64() % 4) as i32;
            let y0 = 1.5 * S * f64::from(r0) + 0.5 * rng.unit() * S;
            let z = z0 + 0.4 * H * rng.unit();
            let up = i % 2 == 0;
            let dy = if up { 1.0 } else { -1.0 };
            let rows: Vec<i32> = if up { (r0..N as i32).collect() } else { (0..=r0).rev().collect() };
            let on = run(&w, o, o.pt(line_x(a), y0, z), o.dir(0.0, dy, 0.0)).expect("on the line");
            let sides: Vec<Run> = [-1.0, 1.0]
                .iter()
                .map(|s| run(&w, o, o.pt(line_x(a) + s * 1e-9 * P, y0, z), o.dir(0.0, dy, 0.0)).expect("displaced"))
                .collect();
            for (k, &row) in rows.iter().enumerate() {
                let els = row_elements(a, row);
                if els.len() != 2 {
                    continue;
                }
                for (side, off) in sides.iter().enumerate() {
                    assert!(!off.lost);
                    // The displaced ray is interior: its element is the one on that side of the line.
                    assert_eq!(off.hops[k].0, els[side], "{o:?} ray {i}: displaced ray element");
                }
                // The on-line ray reports one of the two, equal to a displaced ray's element.
                assert!(sides.iter().any(|s| s.hops[k].0 == on.hops[k].0), "{o:?} ray {i}");
                matched += 1;
            }
        }
        assert!(matched >= 200, "{o:?} nested {nested}: {matched}");
    }
}

/// A ray on the wall between the two layers of the nested stack, along a vertex line, is not lost and
/// has the closed-form length.
#[test]
fn a_vertex_line_in_the_z_wall_of_a_nested_stack_is_carried_through() {
    for o in ORS {
        let w = world(o, true);
        let mut ran = 0;
        for a in 3..=6 {
            for up in [true, false] {
                let y0 = 1.5 * S * 7.0;
                let Some(r) = run(&w, o, o.pt(line_x(a), y0, 0.5 * H), o.dir(0.0, if up { 1.0 } else { -1.0 }, 0.0)) else {
                    continue;
                };
                assert!(!r.lost, "{o:?} a {a}: lost in the wall");
                assert!(r.steps <= 3 * N as usize, "{o:?} a {a}: {} steps", r.steps);
                let total: f64 = r.hops.iter().map(|h| h.1).sum();
                let want = if up { row_span(N as i32 - 1).1 - y0 } else { y0 - row_span(0).0 };
                assert!((total - want).abs() < 1e-12 * P, "{o:?} a {a} up {up}: {total} vs {want}");
                ran += 1;
            }
        }
        assert!(ran >= 4, "{o:?}: only {ran} wall rays started in the model");
    }
}

/// Two runs, and one thread against many, give identical event hashes.
#[test]
fn grazing_events_are_identical_in_two_runs_and_at_one_thread() {
    for o in ORS {
        let w = world(o, true);
        let go = |threads: usize| -> Vec<u64> {
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("pool");
            pool.install(|| (0..8u64).into_par_iter().map(|k| grazing_battery(&w, o, 0.0, 0xabc0 + k, 300).2).collect())
        };
        let (one, many, again) = (go(1), go(0), go(0));
        assert_eq!(one, many, "{o:?}: one thread vs many");
        assert_eq!(many, again, "{o:?}: two runs");
    }
}
