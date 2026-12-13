//! W6-BL-2: a sphere tool concentric with the spherical faces of the target (the TRISO particle:
//! kernel, buffer and coatings are concentric shells 0.004 apart) used to end in `csg.kernel`
//! ("singular configuration: projection from sphere centre"), because the "does the sphere reach
//! a face" check projected the tool centre onto the concentric sphere. Concentric spheres are a
//! constant distance `|r1 - r2|` apart.

use crate::common;

use common::*;
use core::f64::consts::PI;
use sm_boolean::{CutTool, WebcutOptions, webcut};
use sm_core::{Point3, Vector3};
use sm_geom_api::{Frame, Sphere, SurfaceDef};
use sm_topo_api::{CellComplex, OpId, fixtures};

/// Kernel ball, then two shells 0.004 thick.
const RADII: [f64; 3] = [0.5, 0.504, 0.508];

fn tool(c: [f64; 3], r: f64) -> CutTool {
    let f = Frame::from_z(Point3::new(c[0], c[1], c[2]), Vector3::new(0.0, 0.0, 1.0)).unwrap();
    CutTool::Surface { surface: SurfaceDef::Sphere(Sphere::new(f, r).unwrap()), window: None }
}

/// Volumes of the pieces after cutting the whole particle with `tool`, ascending.
fn cut(tool: &CutTool) -> Result<Vec<f64>, sm_boolean::BooleanError> {
    let mut t = CellComplex::new();
    let n = fixtures::with_op(&mut t, OpId(1), |t| fixtures::nested_spheres(t, &RADII)).expect("nested spheres");
    let o = in_op(&mut t, 2, |t| webcut(t, &[n.body], tool, &WebcutOptions::default()))?;
    let mut v: Vec<f64> = o.volumes.iter().map(|&v| volume_of(&t, v)).collect();
    v.sort_by(f64::total_cmp);
    Ok(v)
}

fn ball(r: f64) -> f64 {
    4.0 / 3.0 * PI * r.powi(3)
}

fn assert_volumes(got: &[f64], mut want: Vec<f64>) {
    want.sort_by(f64::total_cmp);
    assert_eq!(got.len(), want.len(), "{got:?} vs {want:?}");
    for (g, w) in got.iter().zip(&want) {
        assert!((g - w).abs() < 1e-9, "{got:?} vs {want:?}");
    }
}

#[test]
fn concentric_tool_inside_the_kernel_splits_it_and_leaves_the_shells() {
    for r in [0.4, 0.496] {
        let got = cut(&tool([0.0; 3], r)).unwrap_or_else(|e| panic!("R = {r}: {e}"));
        let want = vec![ball(r), ball(0.5) - ball(r), ball(0.504) - ball(0.5), ball(0.508) - ball(0.504)];
        assert_volumes(&got, want);
    }
}

#[test]
fn concentric_tool_between_the_faces_of_a_shell_splits_that_shell() {
    // R = 0.502 is inside the first shell, 0.002 from both of its faces.
    let got = cut(&tool([0.0; 3], 0.502)).expect("concentric R = 0.502");
    let want = vec![ball(0.5), ball(0.502) - ball(0.5), ball(0.504) - ball(0.502), ball(0.508) - ball(0.504)];
    assert_volumes(&got, want);
}

#[test]
fn concentric_tool_around_the_particle_cuts_nothing() {
    let got = cut(&tool([0.0; 3], 0.6)).expect("concentric R = 0.6");
    assert_volumes(&got, vec![ball(0.5), ball(0.504) - ball(0.5), ball(0.508) - ball(0.504)]);
}

#[test]
fn non_concentric_tool_still_cuts() {
    // Control: a tool 0.01 off the common centre crosses every shell; the pieces add up to the
    // particle whatever their number.
    let got = cut(&tool([0.01, 0.0, 0.0], 0.502)).expect("non-concentric");
    let total: f64 = got.iter().sum();
    assert!((total - ball(0.508)).abs() < 1e-9, "{got:?}");
    assert!(got.len() > 3, "{got:?}");
}
