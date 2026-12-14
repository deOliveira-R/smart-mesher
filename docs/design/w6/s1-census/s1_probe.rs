//! S1 census probe (throwaway, not part of the suite): the thickness field on the 0.4096 / 0.418
//! annulus against the analytic field `cap + grade * distance to the true face`, sampled on and
//! around both rims. Prints one line per point to the file in `S1_PROBE_OUT`:
//! `rim offset angle z h h_true`.
use std::f64::consts::TAU;
use std::io::Write;

use serde_json::json;
use sm_core::{EntityId, Point3, Vector3};
use sm_geom_api::{Circle, CurveDef, Frame, Interval, Plane, SurfaceDef};
use sm_scheme_api::{Params, SizeField, SizingSpec};
use sm_sizing::size_field_geo;
use sm_topo_api::fixtures::{FixtureError, with_op};
use sm_topo_api::{CellComplex, CoedgeSpec, CurveCarrier, OpId, Sense, SurfaceCarrier, TopologyEdit};

const R_IN: f64 = 0.4096;
const R_OUT: f64 = 0.418;

fn func(name: &str, params: serde_json::Value) -> SizingSpec {
    SizingSpec::Function { name: name.into(), params: Params(params) }
}

fn geo(topo: &CellComplex, targets: &[EntityId], spec: &SizingSpec) -> Box<dyn SizeField> {
    size_field_geo(topo, targets, spec).expect("field").expect("some")
}

/// A planar annulus sheet in z = 0 between `r_in` and `r_out` (one face, two circle edges).
fn annulus(r_in: f64, r_out: f64) -> (CellComplex, EntityId) {
    annulus_ecc(r_in, r_out, 0.0)
}

/// Like [`annulus`] with the inner circle's centre moved to `(dx, 0, 0)`.
fn annulus_ecc(r_in: f64, r_out: f64, dx: f64) -> (CellComplex, EntityId) {
    let mut topo = CellComplex::new();
    let f = with_op(&mut topo, OpId(1), |t| -> Result<EntityId, FixtureError> {
        let frame = Frame::from_zx(Point3::new(0.0, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0), Vector3::new(1.0, 0.0, 0.0))?;
        let mut ring = |r: f64, cx: f64| -> Result<EntityId, FixtureError> {
            let fr = Frame::from_zx(Point3::new(cx, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0), Vector3::new(1.0, 0.0, 0.0))?;
            let v = t.make_vertex(Point3::new(cx + r, 0.0, 0.0))?;
            let curve = t.shapes_mut()?.add_curve(CurveDef::Circle(Circle::new(fr, r)?))?;
            Ok(t.make_edge(v, v, Some(CurveCarrier { curve, range: Interval::new(0.0, TAU), sense: Sense::Forward }))?)
        };
        let (eo, ei) = (ring(r_out, 0.0)?, ring(r_in, dx)?);
        let s = t.shapes_mut()?.add_surface(SurfaceDef::Plane(Plane { frame }))?;
        Ok(t.make_face(
            &[&[CoedgeSpec { edge: eo, sense: Sense::Forward }], &[CoedgeSpec { edge: ei, sense: Sense::Reversed }]],
            Some(SurfaceCarrier { surface: s, sense: Sense::Forward }),
        )?)
    })
    .expect("annulus");
    (topo, f)
}


#[test]
fn s1_probe() {
    let Ok(path) = std::env::var("S1_PROBE_OUT") else { return };
    let (topo, f) = annulus(R_IN, R_OUT);
    // The fuel-gap annulus of the OpenMC pins and the deck's k and grade; tol only keeps the curvature term away.
    let (k, g, tol, h_max) = (0.25, 0.5, 0.01, 0.65);
    let cap = (R_OUT - R_IN) / k;
    let spec = func("thickness", json!({ "tol": tol, "h_max": h_max, "k": k, "grade": g }));
    let fld = size_field_geo(&topo, &[f], &spec).expect("field").expect("some");
    let mut out = std::io::BufWriter::new(std::fs::File::create(path).expect("file"));
    let offs = [-4e-4, -2e-4, -1e-4, -6.4e-5, -3e-5, -1e-5, 0.0, 1e-5, 3e-5, 6.4e-5, 1e-4, 2e-4, 4e-4, 1e-3, 3e-3];
    for (name, rim) in [("out", R_OUT), ("in", R_IN)] {
        for z in [0.0, 0.003] {
            for i in 0..2048 {
                let a = TAU * ((f64::from(i) * 0.618_033_988_749_894_9) % 1.0);
                for off in offs {
                    let r = rim + off;
                    let p = Point3::new(r * a.cos(), r * a.sin(), z);
                    // Analytic distance to the true annulus sheet.
                    let din = if r > R_OUT { r - R_OUT } else if r < R_IN { R_IN - r } else { 0.0 };
                    let want = (cap + g * din.hypot(z)).min(h_max);
                    writeln!(out, "{name} {off:e} {a:.17e} {z:e} {:.17e} {want:.17e}", fld.size(p)).expect("write");
                }
            }
        }
    }
}
