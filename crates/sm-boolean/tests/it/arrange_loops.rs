//! INT-ARRANGE-LOOPS: a cut that runs from an inner loop back to the same inner loop.
//!
//! The region `(-1 | -2)` of two overlapping cylinders (r = 1, centres 1 apart) in a brick: the
//! brick is webcut by cylinder 1, each piece by cylinder 2, and the pieces inside either cylinder
//! are united.

use crate::common;

use common::*;
use sm_boolean::{BoolOptions, BoolRule, CutTool, WebcutOptions, boolean, webcut};
use sm_core::{EntityId, Point3, Vector3};
use sm_geom_api::{Cylinder, Frame, SurfaceDef};
use sm_topo_api::{CellComplex, TopologyView};

fn cyl(cx: f64, r: f64) -> CutTool {
    let f = Frame::from_zx(Point3::new(cx, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0), Vector3::new(1.0, 0.0, 0.0)).unwrap();
    CutTool::Surface { surface: SurfaceDef::Cylinder(Cylinder::new(f, r).unwrap()), window: None }
}

#[test]
fn two_overlapping_cylinders_unite_to_the_analytic_volume() {
    let h = 2.0;
    let mut t = CellComplex::new();
    let b = brick(&mut t, 1, [-3.0, -3.0, 0.0], [7.0, 6.0, h]);
    let mut op = 2;
    let mut cut = |t: &mut CellComplex, body: EntityId, c: CutTool| {
        let r = in_op(t, op, |t| webcut(t, &[body], &c, &WebcutOptions::default()));
        op += 1;
        r
    };
    let r1 = cut(&mut t, b.body, cyl(0.0, 1.0)).expect("cut by cylinder 1");
    let mut pieces: Vec<EntityId> = Vec::new();
    for (inside1, bodies) in [(true, r1.negative.clone()), (false, r1.positive.clone())] {
        for body in bodies {
            let r2 = cut(&mut t, body, cyl(1.0, 1.0)).expect("cut by cylinder 2");
            // Inside cylinder 1: both halves count; outside: only the part inside cylinder 2.
            pieces.extend(r2.negative.iter().copied());
            if inside1 {
                pieces.extend(r2.positive.iter().copied());
            }
        }
    }
    assert_eq!(pieces.len(), 3);
    let mut cur = pieces[0];
    for (i, &p) in pieces.iter().enumerate().skip(1) {
        let r = in_op(&mut t, 100 + i as u64, |t| boolean(t, BoolRule::Unite, &[cur], &[p], &BoolOptions::default())).expect("unite");
        cur = r.bodies[0];
    }
    assert_valid(&t);
    let lens = 2.0 * core::f64::consts::FRAC_PI_3 - 3f64.sqrt() / 2.0;
    let want = (2.0 * core::f64::consts::PI - lens) * h;
    let got = volume_of(&t, t.boundary(cur)[0].cell);
    assert!((got - want).abs() < 1e-9, "{got} vs {want}");
}
