//! The feature index of the size fields against the linear loop: bitwise equal answers at
//! seeded query points (on the carriers, near them, far away, outside the model box, on box
//! faces and axes), for the curvature field with and without grade, the thickness field and the
//! `grade` wrapper around it, on a cylinder, a torus, a sphere and a pin lattice.

use std::f64::consts::TAU;

use serde_json::{Value, json};
use sm_core::Point3;
use sm_scheme_api::{Params, SizingSpec};
use sm_sizing::curvature::size_field_geo_linear;
use sm_sizing::size_field_geo;
use sm_testkit::determinism::par_map;
use sm_topo_api::fixtures::{cylinder, sphere, torus, with_op};
use sm_topo_api::{CellComplex, OpId};

use crate::common::lattice;

/// SplitMix64: an explicitly seeded generator.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform in `[0, 1)`.
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1_u64 << 53) as f64
    }
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// A model with a box and a sampler of points exactly on its carriers.
struct Model {
    name: &'static str,
    topo: CellComplex,
    bbox: [f64; 6],
    on_carrier: Box<dyn Fn(&mut Rng) -> Point3 + Sync>,
    /// Coordinates that sit on carrier boundaries (snapped queries).
    special: [Vec<f64>; 3],
}

fn cylinder_model() -> Model {
    let (r, h) = (1.3, 2.0);
    let mut topo = CellComplex::new();
    with_op(&mut topo, OpId(1), |t| cylinder(t, r, h)).expect("cylinder");
    Model {
        name: "cylinder",
        topo,
        bbox: [-r, -r, 0.0, r, r, h],
        on_carrier: Box::new(move |g| {
            let a = g.range(0.0, TAU);
            Point3::new(r * a.cos(), r * a.sin(), if g.below(4) == 0 { [0.0, h][g.below(2)] } else { g.range(0.0, h) })
        }),
        special: [vec![-r, 0.0, r], vec![-r, 0.0, r], vec![0.0, h, 0.5 * h]],
    }
}

fn torus_model() -> Model {
    let (rr, r) = (1.5, 0.4);
    let mut topo = CellComplex::new();
    with_op(&mut topo, OpId(1), |t| torus(t, rr, r)).expect("torus");
    Model {
        name: "torus",
        topo,
        bbox: [-(rr + r), -(rr + r), -r, rr + r, rr + r, r],
        on_carrier: Box::new(move |g| {
            let (u, v) = (g.range(0.0, TAU), g.range(0.0, TAU));
            let rho = rr + r * v.cos();
            Point3::new(rho * u.cos(), rho * u.sin(), r * v.sin())
        }),
        special: [vec![-(rr + r), 0.0, rr, rr + r], vec![-(rr + r), 0.0, rr, rr + r], vec![-r, 0.0, r]],
    }
}

fn sphere_model() -> Model {
    let r = 0.9;
    let mut topo = CellComplex::new();
    with_op(&mut topo, OpId(1), |t| sphere(t, r)).expect("sphere");
    Model {
        name: "sphere",
        topo,
        bbox: [-r, -r, -r, r, r, r],
        on_carrier: Box::new(move |g| {
            let (u, s) = (g.range(0.0, TAU), g.range(-1.0, 1.0));
            let c = (1.0_f64 - s * s).sqrt();
            Point3::new(r * c * u.cos(), r * c * u.sin(), r * s)
        }),
        special: [vec![-r, 0.0, r], vec![-r, 0.0, r], vec![-r, 0.0, r]],
    }
}

/// `nx * ny` pins of three rings 0.018 apart (thin gaps), pitch 1.26.
fn lattice_model(n: usize) -> Model {
    let (r0, dr, h, pitch) = (0.40, 0.018, 1.0, 1.26);
    let l = lattice(n, n, 3, r0, dr, h, pitch);
    let (centres, radii) = (l.centres.clone(), l.radii.clone());
    let mut special = [vec![0.0, h, 0.5 * h], vec![0.0], vec![0.0]];
    special[1] = special[0].clone();
    let xs: Vec<f64> = centres.iter().flat_map(|c| radii.iter().flat_map(move |r| [c.0 + r, c.0 - r, c.0])).collect();
    let ys: Vec<f64> = centres.iter().flat_map(|c| radii.iter().flat_map(move |r| [c.1 + r, c.1 - r, c.1])).collect();
    let special = [xs, ys, special[0].clone()];
    Model {
        name: "lattice",
        topo: l.topo,
        bbox: l.bbox,
        on_carrier: Box::new(move |g| {
            let c = centres[g.below(centres.len())];
            let r = radii[g.below(radii.len())];
            let a = g.range(0.0, TAU);
            Point3::new(c.0 + r * a.cos(), c.1 + r * a.sin(), if g.below(3) == 0 { [0.0, h][g.below(2)] } else { g.range(0.0, h) })
        }),
        special,
    }
}

fn query(m: &Model, g: &mut Rng) -> Point3 {
    let b = &m.bbox;
    let ext = |k: usize| b[k + 3] - b[k];
    let inside = |g: &mut Rng, grow: f64| {
        Point3::new(
            g.range(b[0] - grow * ext(0), b[3] + grow * ext(0)),
            g.range(b[1] - grow * ext(1), b[4] + grow * ext(1)),
            g.range(b[2] - grow * ext(2), b[5] + grow * ext(2)),
        )
    };
    match g.below(12) {
        0..=3 => inside(g, 0.25),
        4 | 5 => (m.on_carrier)(g),
        6..=8 => {
            let p = (m.on_carrier)(g);
            let s = [1e-12, 1e-9, 1e-6, 1e-3, 1e-2, 0.1, 0.5][g.below(7)];
            Point3::new(p.x + g.range(-s, s), p.y + g.range(-s, s), p.z + g.range(-s, s))
        }
        9 => {
            let c = inside(g, 0.0);
            let f = [3.0, 10.0, 100.0, 1e4][g.below(4)];
            Point3::new(c.x * f, c.y * f, c.z * f)
        }
        10 => {
            let pick = |g: &mut Rng, k: usize| m.special[k][g.below(m.special[k].len())];
            Point3::new(pick(g, 0), pick(g, 1), pick(g, 2))
        }
        _ => {
            // On a face of the box (and its extension), or on the axis.
            let mut p = inside(g, 0.1);
            match g.below(4) {
                0 => p.x = b[[0, 3][g.below(2)]],
                1 => p.y = b[[1, 4][g.below(2)]],
                2 => p.z = b[[2, 5][g.below(2)]],
                _ => {
                    p.x = 0.0;
                    p.y = 0.0;
                }
            }
            p
        }
    }
}

/// Number of queries whose bits differ (and the queries run).
fn bit_mismatches(m: &Model, spec: &SizingSpec, n: usize, seed: u64) -> (usize, usize) {
    let fast = size_field_geo(&m.topo, &[], spec).expect("field").expect("some");
    let slow = size_field_geo_linear(&m.topo, &[], spec).expect("field").expect("some");
    const CHUNK: usize = 10_000;
    let chunks = n.div_ceil(CHUNK);
    let threads = std::thread::available_parallelism().map_or(1, |t| t.get().min(8));
    let bad: Vec<usize> = par_map(threads, chunks, |c| {
        let mut g = Rng(seed ^ (c as u64).wrapping_mul(0xD1B5_4A32_D192_ED03));
        let mut bad = 0;
        for _ in 0..CHUNK {
            let p = query(m, &mut g);
            let (a, b) = (fast.size(p), slow.size(p));
            if a.to_bits() != b.to_bits() {
                eprintln!("{} {spec:?}: {p:?}: indexed {a:e} linear {b:e}", m.name);
                bad += 1;
            }
        }
        bad
    });
    (bad.iter().sum(), chunks * CHUNK)
}

fn func(name: &str, params: Value) -> SizingSpec {
    SizingSpec::Function { name: name.into(), params: Params(params) }
}

/// Queries per model and field kind; three models per kind make three times this.
const N: usize = 350_000;

fn check(kind: &str, specs: impl Fn(&Model) -> SizingSpec, models: &[Model]) {
    let mut total = 0;
    for (i, m) in models.iter().enumerate() {
        let (bad, ran) = bit_mismatches(m, &specs(m), N, 0x5EED_0000 + i as u64);
        assert_eq!(bad, 0, "{kind} on {}: {bad} of {ran} queries differ", m.name);
        total += ran;
    }
    eprintln!("{kind}: {total} queries bitwise equal");
}

fn models() -> Vec<Model> {
    vec![cylinder_model(), torus_model(), lattice_model(6)]
}

fn scale(m: &Model) -> f64 {
    m.bbox[3] - m.bbox[0]
}

#[test]
fn curvature_without_grade_matches_the_linear_loop_bit_for_bit() {
    check("local", |m| func("curvature", json!({ "tol": 0.003, "h_max": 0.2 * scale(m), "grade": "off" })), &models());
}

#[test]
fn curvature_with_grade_matches_the_linear_loop_bit_for_bit() {
    check("graded", |m| func("curvature", json!({ "tol": 0.003, "h_max": 0.2 * scale(m), "samples": 6 })), &models());
    // A reach that covers the whole model (the scout setting of the lattice profile).
    check("graded wide", |m| func("curvature", json!({ "tol": 0.01, "h_max": 3.0 * scale(m), "grade": 0.5 })), &models());
    // A steep grade, a zero grade and an angle cap.
    check("graded steep", |m| func("curvature", json!({ "tol": 0.003, "h_max": scale(m), "grade": 3.0, "angle": 0.3 })), &models());
    check("graded flat", |m| func("curvature", json!({ "tol": 0.003, "h_max": scale(m), "grade": 0.0 })), &models());
}

#[test]
fn thickness_matches_the_linear_loop_bit_for_bit() {
    check("thickness", |m| func("thickness", json!({ "tol": 0.003, "h_max": 0.5 * scale(m) })), &models());
    check("thickness wide", |m| func("thickness", json!({ "tol": 0.01, "h_max": 3.0 * scale(m), "k": 0.5 })), &models());
}

#[test]
fn the_grade_wrapper_of_thickness_matches_the_linear_loop_bit_for_bit() {
    let inner = |m: &Model| json!({ "name": "thickness", "params": { "tol": 0.003, "h_max": 0.4 * scale(m) } });
    check("grade(thickness)", |m| func("grade", json!({ "grade": 0.3, "of": inner(m) })), &models());
    check("grade(thickness) steep", |m| func("grade", json!({ "grade": 1.5, "of": inner(m) })), &models());
}

#[test]
fn spheres_and_nonfinite_queries_match_too() {
    let sph = [sphere_model()];
    check("sphere", |m| func("curvature", json!({ "tol": 0.002, "h_max": scale(m) })), &sph);
    let m = lattice_model(4);
    for spec in [
        func("curvature", json!({ "tol": 0.003, "h_max": 3.0, "grade": "off" })),
        func("curvature", json!({ "tol": 0.003, "h_max": 3.0 })),
        func("thickness", json!({ "tol": 0.003, "h_max": 3.0 })),
    ] {
        let fast = size_field_geo(&m.topo, &[], &spec).expect("f").expect("some");
        let slow = size_field_geo_linear(&m.topo, &[], &spec).expect("f").expect("some");
        for p in [
            Point3::new(f64::NAN, 0.0, 0.0),
            Point3::new(0.0, f64::INFINITY, 0.0),
            Point3::new(0.0, 0.0, f64::NEG_INFINITY),
            Point3::new(1e300, -1e300, 0.0),
            Point3::new(f64::MAX, f64::MAX, f64::MAX),
            Point3::new(f64::MIN_POSITIVE, -0.0, 0.0),
        ] {
            assert_eq!(fast.size(p).to_bits(), slow.size(p).to_bits(), "{spec:?} at {p:?}");
        }
    }
}

/// A huge reach (large `h_max` or tiny grade) with far queries: the box distance must not
/// overflow into a bogus prune. Checks every kind on several models.
#[test]
fn huge_reach_and_far_queries_match_the_linear_loop() {
    let curv = |extra: Value| {
        let mut p = json!({ "tol": 0.003 });
        for (k, v) in extra.as_object().expect("obj") {
            p[k] = v.clone();
        }
        func("curvature", p)
    };
    let thick = |extra: Value| {
        let mut p = json!({ "tol": 0.003 });
        for (k, v) in extra.as_object().expect("obj") {
            p[k] = v.clone();
        }
        func("thickness", p)
    };
    let specs = [
        curv(json!({ "h_max": 1.0, "grade": 1e-160 })),
        curv(json!({ "h_max": 1e300 })),
        curv(json!({ "h_max": 1e300, "grade": "off" })),
        curv(json!({ "h_max": 1.0, "grade": 1e-300 })),
        thick(json!({ "h_max": 1.0, "grade": 1e-160 })),
        thick(json!({ "h_max": 1e300 })),
        thick(json!({ "h_max": 1e300, "grade": 1e-160 })),
        SizingSpec::Function {
            name: "grade".into(),
            params: Params(json!({ "of": { "name": "thickness", "params": { "tol": 0.003, "h_max": 1.0 } }, "grade": 1e-160 })),
        },
    ];
    let pts = [
        [1e155, 0.5, 0.5],
        [-1e155, 1.0, 0.2],
        [0.3, 0.3, 1.58e154],
        [1e160, 0.0, 0.0],
        [1e154, 1e154, 1e154],
        [1.34e154, 0.0, 0.0],
        [1e200, -1e200, 1e200],
        [1e300, 1e300, -1e300],
        [-1e305, 0.4, 0.4],
        [f64::MAX, 0.0, 0.0],
        [f64::MAX, -f64::MAX, f64::MAX],
    ];
    let mut n = 0;
    let mut built = [0usize; 8];
    for (mi, m) in [lattice_model(4), cylinder_model(), torus_model(), sphere_model()].into_iter().enumerate() {
        for (si, spec) in specs.iter().enumerate() {
            // A spec may build no field on a model (Ok(None)), but never an error, and the
            // indexed and linear builds must agree on that.
            let fast = size_field_geo(&m.topo, &[], spec).unwrap_or_else(|e| panic!("{} {spec:?}: {e:?}", m.name));
            let slow = size_field_geo_linear(&m.topo, &[], spec).unwrap_or_else(|e| panic!("{} {spec:?}: {e:?}", m.name));
            let (fast, slow) = match (fast, slow) {
                (Some(f), Some(s)) => (f, s),
                (None, None) => {
                    assert!(mi != 0, "{spec:?} builds no field on the lattice");
                    continue;
                }
                _ => panic!("{} {spec:?}: indexed and linear builds disagree on whether a field exists", m.name),
            };
            built[si] += 1;
            for p in pts {
                let p = Point3::new(p[0], p[1], p[2]);
                assert_eq!(fast.size(p).to_bits(), slow.size(p).to_bits(), "{} {spec:?} at {p:?}", m.name);
                n += 1;
            }
        }
    }
    assert_eq!(built.len(), specs.len());
    assert!(built.iter().all(|&b| b >= 1), "every spec must build a field: {built:?}");
    assert!(n > 100, "only {n} comparisons ran");
}

/// The field is the same whatever the thread count and the run (the build sorts with total
/// orders, the queries are pure).
#[test]
fn the_indexed_field_is_deterministic_across_threads_and_runs() {
    let m = lattice_model(5);
    let spec = func("thickness", json!({ "tol": 0.003, "h_max": 3.0 }));
    let run = |threads: usize| {
        let f = size_field_geo(&m.topo, &[], &spec).expect("f").expect("some");
        let v = par_map(threads, 20_000, |i| {
            let mut g = Rng(i as u64);
            f.size(query(&m, &mut g)).to_bits()
        });
        sm_testkit::determinism::hash_f64_bits(&v.iter().map(|b| f64::from_bits(*b)).collect::<Vec<_>>())
    };
    let one = run(1);
    assert_eq!(one, run(1));
    assert_eq!(one, run(4));
}

/// The lattice really exercises the trees: many thin planar faces.
#[test]
fn the_lattice_has_many_thin_planar_faces() {
    let m = lattice_model(6);
    let p = json!({ "tol": 0.003, "h_max": 3.0 });
    let (_, rep) = sm_sizing::thickness_field_report(&m.topo, &[], &p).expect("report");
    // 36 pins, 2 gaps each, both ends.
    assert_eq!(rep.planar_faces, 36 * 2 * 2, "{rep:?}");
    assert_eq!(rep.thin_faces, rep.planar_faces, "{rep:?}");
}
