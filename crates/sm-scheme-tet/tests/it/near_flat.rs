//! W5-MESH-TET (W5 OR-an): the shell of the box region of the curvature-sized `fx-quadric_cyl`
//! deck (a 3 x 3 x 0.2 slab around a faceted cylinder, `tests/data/quadric_cyl_region2.surf`,
//! dumped from the release CLI mesh). Its top and bottom points are vertical pairs, so every tet
//! with two such pairs is flat: neighbouring prisms that split their common quad by different
//! diagonals leave one (the old output had a tet on the corners 3, 7, 551 and 305 of that mesh,
//! volume `8e-17` against a longest edge near 0.5, mean ratio `3.6e-10`).
#![allow(missing_docs)]

use sm_scheme_tet::{SurfaceInput, TetMesh, TetOptions, tetrahedralize};

fn load() -> SurfaceInput {
    let txt = include_str!("../data/quadric_cyl_region2.surf");
    let mut it = txt.lines().filter(|l| !l.starts_with('#'));
    let h: Vec<usize> = it.next().unwrap().split(' ').map(|x| x.parse().unwrap()).collect();
    let points = (0..h[0])
        .map(|_| {
            let v: Vec<f64> = it.next().unwrap().split(' ').map(|x| x.parse().unwrap()).collect();
            [v[0], v[1], v[2]]
        })
        .collect();
    let tris = (0..h[1])
        .map(|_| {
            let v: Vec<u32> = it.next().unwrap().split(' ').map(|x| x.parse().unwrap()).collect();
            [v[0], v[1], v[2]]
        })
        .collect();
    SurfaceInput { points, tris }
}

fn vol6(p: [[f64; 3]; 4]) -> f64 {
    let d = |i: usize| [p[i][0] - p[0][0], p[i][1] - p[0][1], p[i][2] - p[0][2]];
    let (u, v, w) = (d(1), d(2), d(3));
    u[0] * (v[1] * w[2] - v[2] * w[1]) - u[1] * (v[0] * w[2] - v[2] * w[0]) + u[2] * (v[0] * w[1] - v[1] * w[0])
}

/// `(min 6 V / l^3, total volume)` of the mesh.
fn measure(m: &TetMesh) -> (f64, f64) {
    let mut worst = f64::MAX;
    let mut vol = 0.0;
    for t in &m.tets {
        let p = t.map(|i| m.points[i as usize]);
        let mut l2 = 0.0f64;
        for a in 0..4 {
            for b in a + 1..4 {
                l2 = l2.max((0..3).map(|k| (p[a][k] - p[b][k]).powi(2)).sum());
            }
        }
        let v = vol6(p);
        worst = worst.min(v / (l2 * l2.sqrt()));
        vol += v / 6.0;
    }
    (worst, vol)
}

/// Volume enclosed by the shell (divergence theorem, an independent route to the tet sum).
fn shell_volume(s: &SurfaceInput) -> f64 {
    s.tris
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| s.points[i as usize]);
            (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0
        })
        .sum()
}

#[test]
fn slab_shell_has_no_flat_tet_and_fills_the_shell_volume() {
    let s = load();
    let m = tetrahedralize(&s, &TetOptions::default()).unwrap();
    assert_eq!(m.stats.n_quality_violations, 0, "{:?}", m.stats.quality_diagnostics);
    let (worst, vol) = measure(&m);
    // Measured 9.6e-2 for 6 V / l^3 (the sliver was 2.6e-15).
    assert!(worst > 1e-3, "min 6 V / l^3 {worst:e}");
    assert!(m.stats.min_mean_ratio > 0.05, "min mean ratio {}", m.stats.min_mean_ratio);
    let want = shell_volume(&s);
    assert!(want > 0.0 && want < 1.8, "shell volume {want}");
    assert!((vol - want).abs() <= 1e-12 * want, "tet volume {vol} vs shell {want}");
}

#[test]
fn slab_shell_is_deterministic() {
    let s = load();
    let a = tetrahedralize(&s, &TetOptions::default()).unwrap();
    let b = tetrahedralize(&s, &TetOptions::default()).unwrap();
    assert_eq!(a.tets, b.tets);
    let bits = |m: &TetMesh| m.points.iter().flatten().map(|x| x.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&a), bits(&b));
}
