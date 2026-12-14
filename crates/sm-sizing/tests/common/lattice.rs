//! A pin lattice fixture for the size-field index tests.
use std::f64::consts::TAU;

use sm_core::{EntityId, Point3, Vector3};
use sm_geom_api::{Circle, CurveDef, Cylinder, Frame, Interval, Line, Plane, SurfaceDef};
use sm_topo_api::fixtures::{FixtureError, with_op};
use sm_topo_api::{CellComplex, CoedgeSpec, CurveCarrier, OpId, Sense, SurfaceCarrier, TopologyEdit};

/// A lattice of pins with concentric hollow cylinders plus the planar annulus faces between
/// neighbouring rings at both ends. Faces only (no volumes, no pcurves): the size fields read
/// carriers, edges and faces.
pub struct Lattice {
    pub topo: CellComplex,
    /// `[x0, y0, z0, x1, y1, z1]` of the lattice.
    pub bbox: [f64; 6],
    /// Pin centres.
    pub centres: Vec<(f64, f64)>,
    /// Ring radii.
    pub radii: Vec<f64>,
    pub h: f64,
}

/// `nx * ny` pins, `rings` radii `r0 + k dr`, height `h`, centre spacing `pitch`.
pub fn lattice(nx: usize, ny: usize, rings: usize, r0: f64, dr: f64, h: f64, pitch: f64) -> Lattice {
    let z = Vector3::new(0.0, 0.0, 1.0);
    let x = Vector3::new(1.0, 0.0, 0.0);
    let radii: Vec<f64> = (0..rings).map(|k| r0 + dr * k as f64).collect();
    let mut centres = Vec::new();
    let mut topo = CellComplex::new();
    with_op(&mut topo, OpId(1), |t| -> Result<(), FixtureError> {
        for i in 0..nx {
            for j in 0..ny {
                let (cx, cy) = (pitch * i as f64, pitch * j as f64);
                centres.push((cx, cy));
                let ring = |t: &mut CellComplex, r: f64, zz: f64| -> Result<(EntityId, EntityId), FixtureError> {
                    let v = t.make_vertex(Point3::new(cx + r, cy, zz))?;
                    let fr = Frame::from_zx(Point3::new(cx, cy, zz), z, x)?;
                    let c = t.shapes_mut()?.add_curve(CurveDef::Circle(Circle::new(fr, r)?))?;
                    let e = t.make_edge(v, v, Some(CurveCarrier { curve: c, range: Interval::new(0.0, TAU), sense: Sense::Forward }))?;
                    Ok((e, v))
                };
                for &r in &radii {
                    let (e0, v0) = ring(t, r, 0.0)?;
                    let (e1, v1) = ring(t, r, h)?;
                    let cl = t.shapes_mut()?.add_curve(CurveDef::Line(Line::new(Point3::new(cx + r, cy, 0.0), z)?))?;
                    let seam =
                        t.make_edge(v0, v1, Some(CurveCarrier { curve: cl, range: Interval::new(0.0, h), sense: Sense::Forward }))?;
                    let s = t
                        .shapes_mut()?
                        .add_surface(SurfaceDef::Cylinder(Cylinder::new(Frame::from_zx(Point3::new(cx, cy, 0.0), z, x)?, r)?))?;
                    let lateral = [
                        CoedgeSpec { edge: e0, sense: Sense::Forward },
                        CoedgeSpec { edge: seam, sense: Sense::Forward },
                        CoedgeSpec { edge: e1, sense: Sense::Reversed },
                        CoedgeSpec { edge: seam, sense: Sense::Reversed },
                    ];
                    t.make_face(&[&lateral], Some(SurfaceCarrier { surface: s, sense: Sense::Forward }))?;
                }
                for k in 0..rings.saturating_sub(1) {
                    for zz in [0.0, h] {
                        let (eo, _) = ring(t, radii[k + 1], zz)?;
                        let (ei, _) = ring(t, radii[k], zz)?;
                        let s = t
                            .shapes_mut()?
                            .add_surface(SurfaceDef::Plane(Plane { frame: Frame::from_zx(Point3::new(cx, cy, zz), z, x)? }))?;
                        t.make_face(
                            &[&[CoedgeSpec { edge: eo, sense: Sense::Forward }], &[CoedgeSpec { edge: ei, sense: Sense::Reversed }]],
                            Some(SurfaceCarrier { surface: s, sense: Sense::Forward }),
                        )?;
                    }
                }
            }
        }
        Ok(())
    })
    .expect("lattice");
    let rmax = radii.last().copied().unwrap_or(0.0);
    let bbox = [-rmax, -rmax, 0.0, pitch * (nx - 1) as f64 + rmax, pitch * (ny - 1) as f64 + rmax, h];
    Lattice { topo, bbox, centres, radii, h }
}
