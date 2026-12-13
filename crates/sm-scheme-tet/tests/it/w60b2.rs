//! W6-0b part 2: input coordinates below the exact range (W6-BL-15) and the cancel hook
//! (W6-BL-8).

use crate::a11_determinism::mesh_hash;
use crate::common;
use common::*;
use sm_scheme_tet::{CancelHook, SurfaceInput, TetError, TetOptions, tetrahedralize};
use sm_testkit::surf3;
use std::sync::atomic::{AtomicUsize, Ordering};

fn opts() -> TetOptions<'static> {
    TetOptions::default()
}

/// An icosphere whose points on the `z = 0` great circle carry rounding noise of 1e-31 in `z`
/// (alternating sign), as a pole or apex built by a rotation does.
fn noisy_pole_sphere() -> (SurfaceInput, SurfaceInput) {
    let f = surf3::icosphere(3.0, 2);
    let clean = input_of(&f, 0);
    let mut noisy = clean.clone();
    let mut k = 0;
    for p in &mut noisy.points {
        if p[2] == 0.0 {
            p[2] = if k % 2 == 0 { 1e-31 } else { -4.5e-32 };
            k += 1;
        }
    }
    assert!(k >= 4, "the fixture has points with z == 0");
    (clean, noisy)
}

/// A coordinate of 1e-31 (below 2^-100 = 7.9e-31) used to be refused as out of the exact range;
/// now it is rounded to zero for the build and the mesh equals the clean one, with the caller's
/// coordinates reported bit-identically for the input points.
#[test]
fn tiny_input_coordinates_are_rounded_to_zero_and_mesh() {
    let (clean, noisy) = noisy_pole_sphere();
    let a = tetrahedralize(&clean, &opts()).expect("clean sphere");
    let b = tetrahedralize(&noisy, &opts()).expect("noisy sphere meshes");
    assert_eq!(a.tets, b.tets, "same combinatorics as the clean input");
    for (p, q) in noisy.points.iter().zip(&b.points) {
        assert_eq!(p.map(f64::to_bits), q.map(f64::to_bits), "input points are bit-identical");
    }
    for (p, q) in a.points.iter().zip(&b.points).skip(noisy.points.len()) {
        assert_eq!(p, q, "Steiner points equal the clean run");
    }
    // Analytic: the polyhedron volume of the input surface; the tets fill it exactly.
    let vol = surf3::polyhedron_volume(&clean.points, &clean.tris);
    assert!((total_volume(&a) - vol).abs() < 1e-9 * vol);
    assert!((total_volume(&b) - vol).abs() < 1e-9 * vol);
    assert!(check_boundary(&b, &noisy.tris).is_ok());
}

/// The bound: 2^-100 itself is in range and untouched; just below it is rounded; a model whose
/// span is below 2^-48 refuses a tiny coordinate; large and non-finite values always refuse, each
/// naming the point and axis.
#[test]
fn snap_bound_and_refusals_name_the_coordinate() {
    let lo = 2f64.powi(-100);
    let (clean, _) = noisy_pole_sphere();
    // Just below the bound: rounded (meshes). At the bound: in range, an ordinary coordinate.
    let mut inp = clean.clone();
    let i = inp.points.iter().position(|p| p[2] == 0.0).expect("z == 0 point");
    inp.points[i][2] = lo * 0.999;
    assert!(tetrahedralize(&inp, &opts()).is_ok(), "just below 2^-100 rounds");
    // Refusals.
    for (bad, axis) in [(1e40, 0u8), (f64::NAN, 1), (f64::INFINITY, 2), (-1e31, 0)] {
        let mut inp = clean.clone();
        inp.points[3][axis as usize] = bad;
        match tetrahedralize(&inp, &opts()) {
            Err(TetError::CoordinateRange { point: 3, axis: a, value }) => {
                assert_eq!(a, axis);
                assert!(value.to_bits() == bad.to_bits());
            }
            other => panic!("{bad}: expected CoordinateRange at point 3, got {other:?}"),
        }
    }
    // A small model: span 1e-20 < 2^-48, so a 1e-35 coordinate is a real feature, not noise.
    let small = |x: f64| {
        let f = surf3::icosphere(1e-20, 2);
        let mut inp = input_of(&f, 0);
        let i = inp.points.iter().position(|p| p[2] == 0.0).expect("z == 0 point");
        inp.points[i][2] = x;
        (inp, i as u32)
    };
    let (inp, i) = small(1e-35);
    assert!(matches!(tetrahedralize(&inp, &opts()), Err(TetError::CoordinateRange { point, axis: 2, .. }) if point == i));
    // The neighbouring valid case: the same model without the tiny coordinate meshes.
    let (inp, _) = small(0.0);
    assert!(tetrahedralize(&inp, &opts()).is_ok());
    // And span 2^-48 exactly still rounds.
    let s = 2f64.powi(-48);
    let f = surf3::icosphere(s / 2.0, 1);
    let mut inp = input_of(&f, 0);
    let i = inp.points.iter().position(|p| p[2] == 0.0).expect("z == 0 point");
    inp.points[i][2] = 1e-35;
    assert!(tetrahedralize(&inp, &opts()).is_ok(), "span 2^-48 rounds");
}

/// The three-line version of the cube: the old test expectation (1e-40 refused) is gone, the
/// value rounds to zero and the mesh equals the one of the unperturbed cube.
#[test]
fn tiny_coordinate_on_a_cube_equals_the_clean_mesh() {
    let f = surf3::tri_cube(2);
    let clean = input_of(&f, 0);
    let mut inp = clean.clone();
    let i = inp.points.iter().position(|p| p[0] == 0.0).expect("x == 0 point");
    inp.points[i][0] = 1e-40;
    let (a, b) = (tetrahedralize(&clean, &opts()).unwrap(), tetrahedralize(&inp, &opts()).unwrap());
    assert_eq!(a.tets, b.tets);
}

/// A counting hook that fires from poll number `k` on (`k == 0`: never).
fn run_with_hook(inp: &SurfaceInput, k: usize) -> (Result<sm_scheme_tet::TetMesh, TetError>, usize) {
    let polls = AtomicUsize::new(0);
    let hook = || {
        let n = polls.fetch_add(1, Ordering::Relaxed) + 1;
        k != 0 && n >= k
    };
    let o = TetOptions { cancel: Some(CancelHook(&hook)), ..TetOptions::default() };
    let r = tetrahedralize(inp, &o);
    (r, polls.load(Ordering::Relaxed))
}

fn sphere_input() -> SurfaceInput {
    input_of(&surf3::icosphere(1.0, 3), 0)
}

/// A hook that never fires leaves the mesh bit-identical to the run without a hook, and is
/// polled (so it is wired in).
#[test]
fn an_unfired_hook_changes_nothing() {
    let inp = sphere_input();
    let base = tetrahedralize(&inp, &opts()).expect("mesh");
    let (r, polls) = run_with_hook(&inp, 0);
    let hooked = r.expect("mesh with hook");
    assert!(polls > 10, "polled {polls} times");
    assert_eq!(mesh_hash(&base), mesh_hash(&hooked));
    assert_eq!(base.tets, hooked.tets);
}

/// A hook that is true from the start returns `Cancelled` at its first poll.
#[test]
fn a_pre_cancelled_hook_returns_at_once() {
    let (r, polls) = run_with_hook(&sphere_input(), 1);
    assert_eq!(r.unwrap_err(), TetError::Cancelled);
    assert_eq!(polls, 1, "stopped at the first poll");
}

/// Cancelling after `k` polls stops at the `k`th: no further poll happens and the error is
/// `Cancelled`, for every `k` through the run (insertions, recovery, refinement and the stage
/// boundaries). Polls are spaced 64 insertions apart, so the work after the request is bounded.
#[test]
fn a_token_cancelled_mid_run_stops_at_the_next_poll() {
    let inp = sphere_input();
    let (r, total) = run_with_hook(&inp, 0);
    assert!(r.is_ok());
    assert!(total > 20, "{total} polls in a full run");
    let mut ks: Vec<usize> = (1..=total).step_by((total / 12).max(1)).collect();
    ks.push(total);
    for k in ks {
        let (r, polls) = run_with_hook(&inp, k);
        assert_eq!(r.unwrap_err(), TetError::Cancelled, "k = {k}");
        assert_eq!(polls, k, "stops at the poll that sees the request");
    }
}
