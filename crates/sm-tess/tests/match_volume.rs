//! Display-grade volume match: analytic volumes, watertightness, skips, errors, determinism.

mod common;

use common::{all_faces, build, digest, p64, pool};
use sm_core::{EntityId, Point3};
use sm_tess::{TessError, TessOptions, Tessellation, match_volume, tessellate};
use sm_topo_api::fixtures::{brick, cylinder, sphere};

const PI: f64 = core::f64::consts::PI;

/// Divergence-theorem volume of all triangles about reference point `o`.
fn volume(t: &Tessellation, o: [f64; 3]) -> f64 {
    let mut s = 0.0;
    for tri in t.indices.as_chunks::<3>().0.iter() {
        let [a, b, c] = [0, 1, 2].map(|k| {
            let p = p64(t, tri[k]);
            [p[0] - o[0], p[1] - o[1], p[2] - o[2]]
        });
        let cr = [b[1] * c[2] - b[2] * c[1], b[2] * c[0] - b[0] * c[2], b[0] * c[1] - b[1] * c[0]];
        s += a[0] * cr[0] + a[1] * cr[1] + a[2] * cr[2];
    }
    s / 6.0
}

/// Every undirected triangle edge is used by exactly two triangles.
fn assert_closed(t: &Tessellation) {
    let mut m = std::collections::BTreeMap::new();
    for tri in t.indices.as_chunks::<3>().0.iter() {
        for k in 0..3 {
            let (a, b) = (tri[k], tri[(k + 1) % 3]);
            *m.entry((a.min(b), a.max(b))).or_insert(0u32) += 1;
        }
    }
    assert!(m.values().all(|&n| n == 2), "mesh is not closed");
}

fn opts(c: f64) -> TessOptions {
    TessOptions::with_chord(c)
}

#[test]
fn cylinder_volume_is_exact_and_watertight() {
    let (r, h) = (0.41, 3.66);
    let exact = PI * r * r * h;
    let (c, ids) = build(|t| cylinder(t, r, h));
    for chord in [0.0025, 0.0183] {
        let mut t = tessellate(&c, &all_faces(&c), &opts(chord)).unwrap();
        let before = volume(&t, [0.0; 3]);
        assert!(before < exact, "inscribed mesh is smaller");
        let rep = match_volume(&mut t, &c, &[ids.volume]).unwrap();
        assert_eq!(rep.matched.len(), 1);
        let m = &rep.matched[0];
        assert!((m.target / exact - 1.0).abs() < 1e-6, "target {} vs {exact}", m.target);
        assert!((m.before / before - 1.0).abs() < 1e-12);
        for o in [[0.0; 3], [5.0, -3.0, 2.0], [0.1, 0.2, 100.0]] {
            let v = volume(&t, o);
            assert!((v / exact - 1.0).abs() < 1e-6, "chord {chord} ref {o:?}: {v} vs {exact} (before {before})");
        }
        assert_closed(&t);
        assert!((m.after / exact - 1.0).abs() < 1e-6);
        eprintln!(
            "cylinder chord {chord}: before {:+.4}%, after {:+.2e}, scale {:.6}, tris {}",
            100.0 * (before / exact - 1.0),
            volume(&t, [0.0; 3]) / exact - 1.0,
            m.scale,
            t.triangle_count()
        );
    }
}

#[test]
fn sphere_volume_is_exact() {
    let (c, ids) = build(|t| sphere(t, 1.0));
    let mut t = tessellate(&c, &all_faces(&c), &opts(0.01)).unwrap();
    let before = volume(&t, [0.0; 3]);
    match_volume(&mut t, &c, &[ids.volume]).unwrap();
    let exact = 4.0 * PI / 3.0;
    assert!(before < exact);
    for o in [[0.0; 3], [2.0, 1.0, -1.0]] {
        assert!((volume(&t, o) / exact - 1.0).abs() < 1e-6, "{} vs {exact}", volume(&t, o));
    }
    assert_closed(&t);
}

#[test]
fn brick_is_skipped_and_untouched_and_errors_are_typed() {
    let (c, ids) = build(|t| brick(t, Point3::new(0.0, 0.0, 0.0), [1.0, 2.0, 3.0]));
    let mut t = tessellate(&c, &all_faces(&c), &opts(0.01)).unwrap();
    let before = t.clone();
    let rep = match_volume(&mut t, &c, &[ids.volume]).unwrap();
    assert!(rep.matched.is_empty() && rep.skipped.len() == 1);
    assert_eq!(t, before);
    assert_eq!(match_volume(&mut t, &c, &[]), Err(TessError::NoVolumes));
    let face: EntityId = ids.faces[0];
    assert_eq!(match_volume(&mut t, &c, &[face]), Err(TessError::NotAVolume(face)));
}

#[test]
fn deterministic_across_runs_and_threads() {
    let (c, ids) = build(|t| cylinder(t, 0.41, 3.66));
    let run = || {
        let mut t = tessellate(&c, &all_faces(&c), &opts(0.0025)).unwrap();
        match_volume(&mut t, &c, &[ids.volume]).unwrap();
        digest(&t)
    };
    let a = pool(1, run);
    assert_eq!(a, pool(1, run));
    assert_eq!(a, pool(4, run));
    assert_eq!(a, run());
}
