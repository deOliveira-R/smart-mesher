//! W5-MESH-TET (intake D1): the shell of `step-dirty-small-hole` (a 1 x 1 x 0.1 plate with a
//! through-hole of radius 1e-3) under curvature sizing, dumped from the release CLI
//! (`tests/data/small_hole_nonmanifold.surf`, 547 points, 1094 triangles).
//!
//! Producer of the defect: the surface scheme `trimesh` (sm-scheme-tri), not this crate. The
//! hole wall (`Face#7`, a periodic cylinder) is meshed with only two nodes around the
//! circumference at 25 heights, so the wall covers itself: 25 triangles occur twice with opposite
//! winding, and the 51 edges of those triangles that are not shared with another pair are used by
//! four triangles.
#![allow(missing_docs)]

use sm_scheme_tet::{SurfaceInput, TetError, TetOptions, tetrahedralize};
use std::collections::BTreeMap;

fn load() -> SurfaceInput {
    let txt = include_str!("../data/small_hole_nonmanifold.surf");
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

#[test]
fn fixture_shell_is_refused_as_non_manifold() {
    let inp = load();
    assert_eq!((inp.points.len(), inp.tris.len()), (547, 1094));
    let e = tetrahedralize(&inp, &TetOptions::default()).unwrap_err();
    let TetError::NonManifold { edge } = e else { panic!("expected NonManifold, got {e:?}") };
    assert!(inp.tris.iter().filter(|t| edge.iter().all(|x| t.contains(x))).count() > 2, "{edge:?}");
}

#[test]
fn defect_is_25_doubly_covered_triangles() {
    let inp = load();
    let mut cover: BTreeMap<[u32; 3], u32> = BTreeMap::new();
    for t in &inp.tris {
        let mut k = *t;
        k.sort_unstable();
        *cover.entry(k).or_default() += 1;
    }
    assert_eq!(cover.values().filter(|&&c| c == 2).count(), 25, "triangles used twice");
    assert!(cover.values().all(|&c| c <= 2));
    let mut edges: BTreeMap<[u32; 2], u32> = BTreeMap::new();
    for t in &inp.tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *edges.entry([a.min(b), a.max(b)]).or_default() += 1;
        }
    }
    assert_eq!(edges.values().filter(|&&c| c > 2).count(), 51);
    assert!(edges.values().all(|&c| c == 2 || c == 4));
}
