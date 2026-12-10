//! The deck placed in the global frame: canonical surfaces and cell regions as expressions over
//! them, with the origin of every cell (deck cell, lattice elements) for diagnostics and tags.
//!
//! This mirrors sm-csgio's flattening (`instantiate.rs`) but keeps the regions as expressions (no
//! DNF, so no term cap) and keeps the kernel surfaces: planes, cylinders, spheres, tori, elliptic
//! cylinders and cone nappes are cut with. A deck cone (both nappes) is placed as an apex plane
//! plus two one-nappe surfaces, and its half-spaces become `(+apex & n0) | (-apex & n1)`
//! expressions. Hexagonal lattices (both orientations) are placed as hexagonal prisms, six planes
//! each. A quadric that classifies as a plane, sphere, cylinder, elliptic cylinder or cone is
//! replaced by the exact surface; the other classes (ellipsoid, hyperboloid, paraboloid, elliptic
//! torus) are refused with `csg.unsupported`.

use sm_fmath::FMath;
use std::collections::{BTreeMap, BTreeSet};

use crate::error::CsgbrepError;
use crate::quadric::{DeckSurface, classify};
use sm_core::{Point3, Transform, Vector3};
use sm_csgio::ir::{BoundaryFlag, CsgIr, Expr, Fill, HexLattice, HexOrientation, Lattice, Sign};
use sm_csgio::resolve_region_names;
use sm_geom_api::{Cone, Cylinder, EllipticCylinder, Frame, ImplicitDef, Plane, Sense, ShapeValue, Sphere, SurfaceDef, Torus};

/// Maximum nesting of universes.
const MAX_DEPTH: usize = 64;

/// One level of an [`Origin`] path.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hop {
    /// The deck cell whose fill was entered.
    pub cell: u32,
    /// The lattice and the element `[i, j, k]` entered, when the fill is a lattice (`[q, r, k]`,
    /// centred axial indices and layer, for a hexagonal one).
    pub element: Option<(u32, [i32; 3])>,
}

/// Where a placed cell comes from: the deck cell and the fills it was reached through.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Origin {
    /// The deck cell that carries the material.
    pub cell: u32,
    /// The filled cells (and lattice elements), outermost first.
    pub path: Vec<Hop>,
}

impl core::fmt::Display for Origin {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        for h in &self.path {
            match h.element {
                Some((_, [i, j, k])) => write!(f, "{}[{i},{j},{k}]/", h.cell)?,
                None => write!(f, "{}/", h.cell)?,
            }
        }
        write!(f, "{}", self.cell)
    }
}

/// A placed surface: the kernel definition (plane, cylinder, sphere, torus, elliptic cylinder or
/// one cone nappe), its flag and the deck surface it first came from.
#[derive(Clone, Debug)]
pub struct PSurf {
    /// The positive side is the side of the plane normal, or the outside.
    pub def: SurfaceDef,
    /// Boundary condition.
    pub flag: BoundaryFlag,
    /// The deck surface id this one was placed from first (for messages).
    pub deck_id: u32,
}

/// A placed cell.
#[derive(Clone, Debug)]
pub struct PCell {
    /// The region over placed surface ids.
    pub expr: Expr,
    /// The region name (ruling C9).
    pub name: String,
    /// Where it comes from.
    pub origin: Origin,
    /// For the cells of a hexagonal lattice's `outer` universe: the region without the exclusion of
    /// the array (the clips and the cell's own region only). `expr` is the true region; a builder
    /// that makes the array from prisms cuts with `core` and subtracts the array afterwards, so the
    /// triple junctions of the wall planes are never cut through.
    pub core: Option<Expr>,
}

/// One element of a hexagonal lattice as placed in the global frame.
#[derive(Clone, Debug)]
pub struct HexElement {
    /// The deck lattice id.
    pub lattice: u32,
    /// The path to the element, including the element hop; the cells of the element are the placed
    /// cells whose origin path starts with it.
    pub path: Vec<Hop>,
    /// The six corners in the xy plane of the global frame, counter-clockwise.
    pub polygon: [[f64; 2]; 6],
}

/// The deck data of a lattice that a frame needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LatticeGeom {
    /// Elements per axis.
    pub dims: [u32; 3],
    /// Element size (infinite on an unbounded one-element axis).
    pub pitch: [f64; 3],
    /// Lower-left corner of element `[0, 0, 0]` in the lattice frame.
    pub lower_left: [f64; 3],
}

/// The deck data of a hexagonal lattice that a frame needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HexGeom {
    /// Orientation (OpenMC `orientation`).
    pub orientation: HexOrientation,
    /// Number of rings.
    pub n_rings: u32,
    /// Number of axial layers.
    pub n_axial: u32,
    /// Flat-to-flat pitch, which is also the centre-to-centre distance.
    pub pitch: f64,
    /// Layer pitch (infinite without z extent).
    pub z_pitch: f64,
    /// Lattice centre in the lattice frame.
    pub center: [f64; 3],
}

/// Where a lattice was first placed.
#[derive(Clone, Debug)]
pub struct LatticePlacement {
    /// Deck data of a rectangular lattice. For a hexagonal one (`hex` is `Some`) only a
    /// placeholder (`dims = [n_rings, 1, n_axial]`, `pitch = [pitch, pitch, z_pitch]`,
    /// `lower_left = center`) that no consumer should read.
    pub geometry: LatticeGeom,
    /// Deck data of a hexagonal lattice; `None` for a rectangular one.
    pub hex: Option<HexGeom>,
    /// The deck lattice id.
    pub id: u32,
    /// Lattice frame to global frame.
    pub xf: Transform,
    /// The enclosing lattice (by deck id), if any.
    pub parent: Option<u32>,
    /// More than one placement of this lattice exists.
    pub placements: usize,
    /// The placements differ in their parent lattice.
    pub parents_differ: bool,
    /// The placement carries a rotation (or other non-translation).
    pub rotated: bool,
    /// The universe of each element, `[i + nx * (j + ny * k)]` (deck order); in OpenMC ring order
    /// for a hexagonal lattice ([`HexLattice::universes`]).
    pub universes: Vec<u32>,
    /// The parent clips (region parts of the enclosing cells) of the first placement.
    pub clips: Vec<Expr>,
}

/// The placed deck.
#[derive(Clone, Debug)]
pub struct Placed {
    /// Surfaces in canonical order (planes first, then by definition bytes).
    pub surfaces: Vec<PSurf>,
    /// Cells in canonical order.
    pub cells: Vec<PCell>,
    /// Lattices in ascending deck id.
    pub lattices: Vec<LatticePlacement>,
    /// Every element of every hexagonal lattice, in placement order.
    pub hex_elements: Vec<HexElement>,
}

fn axis_vec(a: usize) -> Vector3 {
    let mut v = [0.0; 3];
    v[a] = 1.0;
    Vector3::new(v[0], v[1], v[2])
}

fn axis_plane(axis: usize, c: f64) -> SurfaceDef {
    let mut o = [0.0; 3];
    o[axis] = c;
    // `from_z` cannot fail for a unit axis.
    let frame = Frame::from_z(Point3::new(o[0], o[1], o[2]), axis_vec(axis)).unwrap_or_else(|_| Frame::at(Point3::new(o[0], o[1], o[2])));
    SurfaceDef::Plane(Plane { frame })
}

/// Byte key of a definition (exact bits, `-0.0` as `0.0`), prefixed by its kind.
fn def_key(def: &SurfaceDef) -> Vec<u8> {
    let f = |x: f64| (if x == 0.0 { 0.0 } else { x }).to_le_bytes();
    let mut k = vec![match def {
        SurfaceDef::Plane(_) => 0u8,
        _ => 1u8,
    }];
    def.for_each_value(|v| match v {
        ShapeValue::Int(x) => {
            k.push(1);
            k.extend(x.to_le_bytes());
        }
        ShapeValue::Length(x) => {
            k.push(2);
            k.extend(f(x));
        }
        ShapeValue::Angle(x) => {
            k.push(3);
            k.extend(f(x));
        }
        ShapeValue::Unitless(x) => {
            k.push(4);
            k.extend(f(x));
        }
        ShapeValue::Param(x) => {
            k.push(5);
            k.extend(f(x));
        }
        other => k.extend(format!("{other:?}").bytes()),
    });
    k
}

/// Two placed planes or cylinders closer than this are one surface (below the kernel's linear
/// tolerance, so merging them cannot change a result the kernel could resolve).
const MERGE_TOL: f64 = 1e-7;

/// True when `a` and `b` are the same surface within `tol`: planes (equal normal, offset), cylinders
/// (equal axis, axis offset, radius), spheres, tori, cone nappes (equal apex, axis and half-angle),
/// elliptic cylinders and elliptic cone nappes (as the circular ones, equal semi-axes, and an equal
/// major axis where the section is not circular). Both are canonical.
fn same_within(a: &SurfaceDef, b: &SurfaceDef, tol: f64) -> bool {
    let axis = |u: Vector3, w: Vector3| u.dot(w) >= 1.0 - 1e-14;
    match (a, b) {
        (SurfaceDef::Plane(p), SurfaceDef::Plane(q)) => {
            let (n, m) = (p.frame.z, q.frame.z);
            n.dot(m) >= 1.0 - 1e-14 && (p.frame.origin - q.frame.origin).dot(n).abs() <= tol
        }
        (SurfaceDef::Cylinder(p), SurfaceDef::Cylinder(q)) => {
            axis(p.frame.z, q.frame.z) && (p.radius - q.radius).abs() <= tol && (q.frame.origin - p.frame.origin).norm() <= tol
        }
        (SurfaceDef::Sphere(p), SurfaceDef::Sphere(q)) => {
            (p.radius - q.radius).abs() <= tol && (q.frame.origin - p.frame.origin).norm() <= tol
        }
        (SurfaceDef::Torus(p), SurfaceDef::Torus(q)) => {
            axis(p.frame.z, q.frame.z)
                && (p.major - q.major).abs() <= tol
                && (p.minor - q.minor).abs() <= tol
                && (q.frame.origin - p.frame.origin).norm() <= tol
        }
        (SurfaceDef::Cone(p), SurfaceDef::Cone(q)) => {
            axis(p.frame.z, q.frame.z) && (p.half_angle - q.half_angle).abs() <= tol && (q.apex() - p.apex()).norm() <= tol
        }
        (SurfaceDef::EllipticCylinder(p), SurfaceDef::EllipticCylinder(q)) => {
            axis(p.frame.z, q.frame.z)
                && (p.a - q.a).abs() <= tol
                && (p.b - q.b).abs() <= tol
                && ((p.a - p.b).abs() <= tol || p.frame.x.dot(q.frame.x).abs() >= 1.0 - 1e-14)
                && (q.frame.origin - p.frame.origin).norm() <= tol
        }
        (SurfaceDef::EllipticCone(p), SurfaceDef::EllipticCone(q)) => {
            axis(p.frame.z, q.frame.z)
                && (p.a - q.a).abs() <= tol
                && (p.b - q.b).abs() <= tol
                && (p.half_angle - q.half_angle).abs() <= tol
                && ((p.a - p.b).abs() <= tol || p.frame.x.dot(q.frame.x) >= 1.0 - 1e-14)
                && (q.apex() - p.apex()).norm() <= tol
        }
        _ => false,
    }
}

fn invalid(e: impl core::fmt::Display) -> CsgbrepError {
    CsgbrepError::Invalid(e.to_string())
}

/// Plane in canonical form: unit normal with its first nonzero component positive, frame at the
/// point nearest the origin. Returns the sense flip.
fn canonical_plane(p: &Plane) -> Result<(SurfaceDef, bool), CsgbrepError> {
    let (mut n, o) = (p.frame.z, p.frame.origin);
    let mut d = n.x * o.x + n.y * o.y + n.z * o.z;
    let first = [n.x, n.y, n.z].into_iter().find(|c| *c != 0.0).unwrap_or(1.0);
    let flip = first < 0.0;
    if flip {
        n = Vector3::new(-n.x, -n.y, -n.z);
        d = -d;
    }
    let frame = Frame::from_z(Point3::new(n.x * d, n.y * d, n.z * d), n).map_err(invalid)?;
    Ok((SurfaceDef::Plane(Plane { frame }), flip))
}

/// Cylinder in canonical form: axis direction with its first nonzero component positive, origin
/// the axis point nearest the world origin (so a cylinder shifted along its own axis is the same
/// surface), default frame.
fn canonical_cylinder(c: &Cylinder) -> Result<SurfaceDef, CsgbrepError> {
    let mut z = c.frame.z;
    let first = [z.x, z.y, z.z].into_iter().find(|v| *v != 0.0).unwrap_or(1.0);
    if first < 0.0 {
        z = Vector3::new(-z.x, -z.y, -z.z);
    }
    let o = c.frame.origin;
    let t = o.x * z.x + o.y * z.y + o.z * z.z;
    let p = Point3::new(o.x - t * z.x, o.y - t * z.y, o.z - t * z.z);
    let frame = Frame::from_z(p, z).map_err(invalid)?;
    Ok(SurfaceDef::Cylinder(Cylinder::new(frame, c.radius).map_err(invalid)?))
}

/// Unit axis with its first nonzero component positive, and whether it was reversed.
fn canonical_axis(z: Vector3) -> (Vector3, bool) {
    let first = [z.x, z.y, z.z].into_iter().find(|v| *v != 0.0).unwrap_or(1.0);
    if first < 0.0 { (Vector3::new(-z.x, -z.y, -z.z), true) } else { (z, false) }
}

/// Sphere in canonical form: default frame at the centre (the surface has no seam preference).
fn canonical_sphere(s: &Sphere) -> Result<SurfaceDef, CsgbrepError> {
    Ok(SurfaceDef::Sphere(Sphere::new(Frame::at(s.frame.origin), s.radius).map_err(invalid)?))
}

/// Torus in canonical form: axis direction with its first nonzero component positive, default
/// frame about it (the torus is symmetric under the axis flip).
fn canonical_torus(t: &Torus) -> Result<SurfaceDef, CsgbrepError> {
    let (z, _) = canonical_axis(t.frame.z);
    let frame = Frame::from_z(t.frame.origin, z).map_err(invalid)?;
    Ok(SurfaceDef::Torus(Torus::new(frame, t.major, t.minor).map_err(invalid)?))
}

/// Elliptic cylinder in canonical form: origin the axis point nearest the world origin, axis with
/// its first nonzero component positive, major axis `x` with its largest component positive (the
/// surface is symmetric under both sign changes).
fn canonical_elliptic_cylinder(c: &EllipticCylinder) -> Result<SurfaceDef, CsgbrepError> {
    let (z, _) = canonical_axis(c.frame.z);
    let o = c.frame.origin;
    let t = o.x * z.x + o.y * z.y + o.z * z.z;
    let origin = Point3::new(o.x - t * z.x, o.y - t * z.y, o.z - t * z.z);
    let (x, _) = canonical_axis_by_max(c.frame.x);
    let frame = Frame::from_zx(origin, z, x).map_err(invalid)?;
    Ok(SurfaceDef::EllipticCylinder(EllipticCylinder::new(frame, c.a, c.b).map_err(invalid)?))
}

/// The vector or its negation, whichever has its largest-magnitude component positive.
fn canonical_axis_by_max(v: Vector3) -> (Vector3, bool) {
    let a = [v.x.abs(), v.y.abs(), v.z.abs()];
    let k = if a[0] >= a[1] && a[0] >= a[2] {
        0
    } else if a[1] >= a[2] {
        1
    } else {
        2
    };
    if [v.x, v.y, v.z][k] < 0.0 { (Vector3::new(-v.x, -v.y, -v.z), true) } else { (v, false) }
}

/// A placed deck surface.
#[derive(Clone, Copy, Debug)]
enum Stored {
    /// One surface; `true` when the deck's negative side is the placed surface's positive side.
    One(usize, bool),
    /// A double cone: the apex plane (and whether its canonical normal is reversed against the
    /// nappe-0 axis), the two nappes, and whether the deck's negative side is the outside.
    Cone { apex: (usize, bool), n0: usize, n1: usize, outside: bool },
}

/// The half-space of the placed plane `(id, flip)`: the side of the nappe-0 axis (`up`) or its opposite.
fn plane_side(id: usize, flip: bool, up: bool) -> Expr {
    Expr::Half(id as u32, if up != flip { Sign::Positive } else { Sign::Negative })
}

impl Stored {
    /// The region `f < 0` (`negative`) or `f > 0` of the deck surface as an expression.
    fn region(self, negative: bool) -> Expr {
        match self {
            Stored::One(id, flip) => Expr::Half(id as u32, if negative != flip { Sign::Negative } else { Sign::Positive }),
            Stored::Cone { apex: (a, af), n0, n1, outside } => {
                let side = if negative != outside { Sign::Negative } else { Sign::Positive };
                Expr::Or(vec![
                    Expr::And(vec![plane_side(a, af, true), Expr::Half(n0 as u32, side)]),
                    Expr::And(vec![plane_side(a, af, false), Expr::Half(n1 as u32, side)]),
                ])
            }
        }
    }
}

struct Placer<'a> {
    ir: &'a CsgIr,
    names: BTreeMap<u32, String>,
    max_cells: usize,
    by_universe: BTreeMap<u32, Vec<u32>>,
    defs: Vec<SurfaceDef>,
    keys: Vec<Vec<u8>>,
    flags: Vec<BoundaryFlag>,
    deck_ids: Vec<u32>,
    index: BTreeMap<Vec<u8>, usize>,
    cells: Vec<(Expr, Option<u32>, Origin)>,
    stack: Vec<u32>,
    path: Vec<Hop>,
    lattice_stack: Vec<u32>,
    lattices: BTreeMap<u32, LatticePlacement>,
    hex_elements: Vec<HexElement>,
    /// While set, cells go to `core_cells` (the second placement of a hex `outer`).
    core_mode: bool,
    core_cells: BTreeMap<Origin, Expr>,
}

fn unsupported(id: u32, what: String) -> CsgbrepError {
    CsgbrepError::Unsupported { line: None, what: format!("surface {id}: {what}") }
}

impl Placer<'_> {
    /// Store `def` placed by `t`. A quadric is classified into its exact surface first; a cone
    /// (both nappes) becomes an apex plane and two one-nappe surfaces.
    fn store(&mut self, deck_id: u32, def: &SurfaceDef, t: &Transform, flag: BoundaryFlag) -> Result<Stored, CsgbrepError> {
        let (mut moved, sense) = if *t == Transform::IDENTITY {
            (def.clone(), Sense::Forward)
        } else {
            def.transformed(t).map_err(|e| CsgbrepError::Invalid(format!("surface {deck_id}: cannot place: {e}")))?
        };
        let mut flip = sense == Sense::Reversed;
        if let SurfaceDef::Implicit(ImplicitDef::Quadric(q)) = &moved {
            let c = classify(q, DeckSurface { id: deck_id, line: None })
                .map_err(|e| CsgbrepError::Unsupported { line: None, what: e.to_string() })?;
            flip ^= c.sign < 0.0;
            match c.surfaces.as_slice() {
                [s] => moved = s.clone(),
                [n0 @ (SurfaceDef::Cone(_) | SurfaceDef::EllipticCone(_)), n1 @ (SurfaceDef::Cone(_) | SurfaceDef::EllipticCone(_))] => {
                    return self.store_cone(deck_id, n0, n1, flip, flag);
                }
                _ => return Err(unsupported(deck_id, "a quadric of this kind is not supported by the import".into())),
            }
        }
        match &moved {
            SurfaceDef::Plane(p) => {
                let (d, f) = canonical_plane(p)?;
                moved = d;
                flip ^= f;
            }
            SurfaceDef::Cylinder(c) => moved = canonical_cylinder(c)?,
            SurfaceDef::Sphere(sp) => moved = canonical_sphere(sp)?,
            SurfaceDef::Torus(tr) => moved = canonical_torus(tr)?,
            SurfaceDef::EllipticCylinder(ec) => moved = canonical_elliptic_cylinder(ec)?,
            SurfaceDef::Cone(_) | SurfaceDef::EllipticCone(_) => {
                return Err(unsupported(deck_id, "a single cone nappe is not a deck surface (a deck cone has both nappes)".into()));
            }
            other => return Err(unsupported(deck_id, format!("surface kind {other:?} is not supported by the import"))),
        }
        let id = self.intern(deck_id, moved, flag)?;
        Ok(Stored::One(id, flip))
    }

    /// The two nappes of a deck cone and the plane through the apex normal to the axis.
    fn store_cone(
        &mut self,
        deck_id: u32,
        n0: &SurfaceDef,
        n1: &SurfaceDef,
        outside: bool,
        flag: BoundaryFlag,
    ) -> Result<Stored, CsgbrepError> {
        let (apex, axis) = match n0 {
            SurfaceDef::Cone(c) => (c.apex(), c.frame.z),
            SurfaceDef::EllipticCone(c) => (c.apex(), c.frame.z),
            _ => return Err(unsupported(deck_id, "not a cone".into())),
        };
        let plane = SurfaceDef::Plane(Plane { frame: Frame::from_z(apex, axis).map_err(invalid)? });
        let (pl, pflip) = match self.store(deck_id, &plane, &Transform::IDENTITY, BoundaryFlag::None)? {
            Stored::One(i, f) => (i, f),
            Stored::Cone { .. } => return Err(unsupported(deck_id, "not a plane".into())),
        };
        // A circular nappe gets the default frame about its axis (the same surface for any x).
        let canon = |n: &SurfaceDef| -> Result<SurfaceDef, CsgbrepError> {
            match n {
                SurfaceDef::Cone(c) => {
                    let frame = Frame::from_z(c.frame.origin, c.frame.z).map_err(invalid)?;
                    Ok(SurfaceDef::Cone(Cone::new(frame, c.radius, c.half_angle).map_err(invalid)?))
                }
                other => Ok(other.clone()),
            }
        };
        let i0 = self.intern(deck_id, canon(n0)?, flag)?;
        let i1 = self.intern(deck_id, canon(n1)?, flag)?;
        Ok(Stored::Cone { apex: (pl, pflip), n0: i0, n1: i1, outside })
    }

    /// Id of the canonical surface `moved` in the store (merging round-off twins).
    fn intern(&mut self, deck_id: u32, moved: SurfaceDef, flag: BoundaryFlag) -> Result<usize, CsgbrepError> {
        let key = def_key(&moved);
        let near = if self.index.contains_key(&key) { None } else { self.defs.iter().position(|d| same_within(d, &moved, MERGE_TOL)) };
        let id = match (self.index.get(&key).copied(), near) {
            (Some(i), _) => i,
            (None, Some(i)) => {
                // Round-off twin of surface `i`: one surface, represented by the smaller key and
                // the smaller deck id so the choice does not depend on the order of placement.
                self.index.insert(key.clone(), i);
                if key < self.keys[i] {
                    self.defs[i] = moved;
                    self.keys[i] = key;
                }
                self.deck_ids[i] = self.deck_ids[i].min(deck_id);
                i
            }
            (None, None) => {
                let i = self.defs.len();
                self.defs.push(moved);
                self.keys.push(key.clone());
                self.flags.push(BoundaryFlag::None);
                self.deck_ids.push(deck_id);
                self.index.insert(key, i);
                i
            }
        };
        if flag != BoundaryFlag::None {
            let cur = &mut self.flags[id];
            if *cur != BoundaryFlag::None && *cur != flag {
                return Err(CsgbrepError::Invalid(format!("surface {deck_id}: one surface carries two different boundary conditions")));
            }
            *cur = flag;
        }
        Ok(id)
    }

    fn map_expr(&mut self, e: &Expr, t: &Transform, memo: &mut BTreeMap<u32, Stored>) -> Result<Expr, CsgbrepError> {
        Ok(match e {
            Expr::Half(s, sign) => {
                let st = match memo.get(s) {
                    Some(x) => *x,
                    None => {
                        let surf = self.ir.surfaces.get(s).ok_or_else(|| CsgbrepError::Invalid(format!("undefined surface {s}")))?;
                        let x = self.store(*s, &surf.def.clone(), t, surf.flag)?;
                        memo.insert(*s, x);
                        x
                    }
                };
                st.region(*sign == Sign::Negative)
            }
            Expr::Not(x) => Expr::Not(Box::new(self.map_expr(x, t, memo)?)),
            Expr::And(v) => Expr::And(v.iter().map(|x| self.map_expr(x, t, memo)).collect::<Result<_, _>>()?),
            Expr::Or(v) => Expr::Or(v.iter().map(|x| self.map_expr(x, t, memo)).collect::<Result<_, _>>()?),
        })
    }

    /// The half-space `axis >= c` (`upper == false`) or `axis <= c` (`upper`) in the frame of `t`.
    fn axis_half(&mut self, axis: usize, c: f64, upper: bool, t: &Transform) -> Result<Expr, CsgbrepError> {
        // `axis >= c` is the positive side of the plane, `axis <= c` the negative one.
        Ok(self.store(0, &axis_plane(axis, c), t, BoundaryFlag::None)?.region(upper))
    }

    fn push_cell(&mut self, parts: Vec<Expr>, material: Option<u32>, cell: u32) -> Result<(), CsgbrepError> {
        if self.core_mode {
            self.core_cells.insert(Origin { cell, path: self.path.clone() }, Expr::And(parts));
            return Ok(());
        }
        if self.cells.len() >= self.max_cells {
            return Err(CsgbrepError::TooLarge(format!("the flat model has more than {} cells; raise options.max_cells", self.max_cells)));
        }
        self.cells.push((Expr::And(parts), material, Origin { cell, path: self.path.clone() }));
        Ok(())
    }

    fn place_universe(&mut self, uid: u32, t: &Transform, clips: &[Expr]) -> Result<(), CsgbrepError> {
        if self.stack.contains(&uid) {
            return Err(CsgbrepError::Invalid(format!("universe {uid} contains itself")));
        }
        if self.stack.len() >= MAX_DEPTH {
            return Err(CsgbrepError::Invalid(format!("universes are nested deeper than {MAX_DEPTH}")));
        }
        self.stack.push(uid);
        let ir = self.ir;
        let mut memo = BTreeMap::new();
        let ids = self.by_universe.get(&uid).cloned().unwrap_or_default();
        for cid in ids {
            let cell = &ir.cells[&cid];
            let region = self.map_expr(&cell.region, t, &mut memo)?;
            let mut parts: Vec<Expr> = clips.to_vec();
            parts.push(region);
            match &cell.fill {
                Fill::None => self.push_cell(parts, cell.material, cid)?,
                Fill::Universe { id, xf } => {
                    self.path.push(Hop { cell: cid, element: None });
                    let r = self.place_universe(*id, &t.compose(xf), &parts);
                    self.path.pop();
                    r?;
                }
                Fill::Lattice { id, xf } => {
                    if let Some(hl) = ir.hex_lattices.get(id) {
                        self.place_hex_lattice(cid, *id, hl, &t.compose(xf), &parts)?;
                    } else {
                        let lat = &ir.lattices[id];
                        self.place_lattice(cid, *id, lat, &t.compose(xf), &parts)?;
                    }
                }
            }
        }
        self.stack.pop();
        Ok(())
    }

    fn note_lattice(&mut self, id: u32, lat: &Lattice, t: &Transform, clips: &[Expr]) {
        let parent = self.lattice_stack.last().copied();
        let rotated = !is_translation(t);
        match self.lattices.get_mut(&id) {
            Some(p) => {
                p.placements += 1;
                if p.parent != parent {
                    p.parents_differ = true;
                }
            }
            None => {
                let geometry = LatticeGeom { dims: lat.dims, pitch: lat.pitch, lower_left: lat.lower_left };
                self.lattices.insert(
                    id,
                    LatticePlacement {
                        geometry,
                        hex: None,
                        id,
                        xf: *t,
                        parent,
                        placements: 1,
                        parents_differ: false,
                        rotated,
                        universes: lat.universes.clone(),
                        clips: clips.to_vec(),
                    },
                );
            }
        }
    }

    fn place_lattice(&mut self, cid: u32, lid: u32, lat: &Lattice, t: &Transform, clips: &[Expr]) -> Result<(), CsgbrepError> {
        if self.lattice_stack.contains(&lid) {
            return Err(CsgbrepError::Invalid(format!("lattice {lid} contains itself")));
        }
        self.note_lattice(lid, lat, t, clips);
        self.lattice_stack.push(lid);
        let [nx, ny, nz] = lat.dims;
        let bound = |a: usize| lat.pitch[a].is_finite();
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let idx = [i as usize, j as usize, k as usize];
                    let uid = lat.universes[(k as usize * ny as usize + j as usize) * nx as usize + i as usize];
                    let mut parts: Vec<Expr> = clips.to_vec();
                    let mut centre = [0.0; 3];
                    for a in 0..3 {
                        if bound(a) {
                            let lo = lat.lower_left[a] + idx[a] as f64 * lat.pitch[a];
                            let hi = lat.lower_left[a] + (idx[a] + 1) as f64 * lat.pitch[a];
                            centre[a] = 0.5 * (lo + hi);
                            parts.push(self.axis_half(a, lo, false, t)?);
                            parts.push(self.axis_half(a, hi, true, t)?);
                        }
                    }
                    let el = t.compose(&Transform::translation(Vector3::new(centre[0], centre[1], centre[2])));
                    self.path.push(Hop { cell: cid, element: Some((lid, [i as i32, j as i32, k as i32])) });
                    let r = self.place_universe(uid, &el, &parts);
                    self.path.pop();
                    r?;
                }
            }
        }
        if let Some(outer) = lat.outer {
            let mut bx = Vec::new();
            for a in 0..3 {
                if bound(a) {
                    let lo = lat.lower_left[a];
                    let hi = lat.lower_left[a] + f64::from(lat.dims[a]) * lat.pitch[a];
                    bx.push(self.axis_half(a, lo, false, t)?);
                    bx.push(self.axis_half(a, hi, true, t)?);
                }
            }
            let mut parts: Vec<Expr> = clips.to_vec();
            parts.push(Expr::Not(Box::new(Expr::And(bx))));
            self.path.push(Hop { cell: cid, element: None });
            let r = self.place_universe(outer, t, &parts);
            self.path.pop();
            r?;
        }
        self.lattice_stack.pop();
        Ok(())
    }
}

impl Placer<'_> {
    /// The half-space `normal . (x - centre) >= off` (`upper == false`) or `<= off`, in the frame of `t`.
    fn hex_half(&mut self, l: &HexLattice, n: [f64; 2], off: f64, upper: bool, t: &Transform) -> Result<Expr, CsgbrepError> {
        let o = Point3::new(l.center[0] + n[0] * off, l.center[1] + n[1] * off, l.center[2]);
        let frame = Frame::from_z(o, Vector3::new(n[0], n[1], 0.0)).map_err(invalid)?;
        Ok(self.store(0, &SurfaceDef::Plane(Plane { frame }), t, BoundaryFlag::None)?.region(upper))
    }

    /// The six walls of the element `(q, r)` in the xy plane.
    fn hex_prism(&mut self, l: &HexLattice, q: i32, r: i32, t: &Transform) -> Result<Vec<Expr>, CsgbrepError> {
        let mut parts = Vec::with_capacity(6);
        for dir in 0..3 {
            let (n, m) = (HexLattice::wall_normal(l.orientation, dir), HexLattice::wall_m(l.orientation, dir, i64::from(q), i64::from(r)));
            parts.push(self.hex_half(l, n, l.wall_offset(m - 1), false, t)?);
            parts.push(self.hex_half(l, n, l.wall_offset(m + 1), true, t)?);
        }
        Ok(parts)
    }

    /// z of the lower wall of layer `k` (`k == n_axial` is the top of the last layer).
    fn hex_z(l: &HexLattice, k: u32) -> f64 {
        l.center[2] + l.z_pitch * (f64::from(k) - f64::from(l.n_axial) / 2.0)
    }

    fn note_hex_lattice(&mut self, id: u32, l: &HexLattice, t: &Transform, clips: &[Expr]) {
        let parent = self.lattice_stack.last().copied();
        let rotated = !is_translation(t);
        match self.lattices.get_mut(&id) {
            Some(p) => {
                p.placements += 1;
                if p.parent != parent {
                    p.parents_differ = true;
                }
            }
            None => {
                let geometry = LatticeGeom { dims: [l.n_rings, 1, l.n_axial], pitch: [l.pitch, l.pitch, l.z_pitch], lower_left: l.center };
                let hex = HexGeom {
                    orientation: l.orientation,
                    n_rings: l.n_rings,
                    n_axial: l.n_axial,
                    pitch: l.pitch,
                    z_pitch: l.z_pitch,
                    center: l.center,
                };
                self.lattices.insert(
                    id,
                    LatticePlacement {
                        geometry,
                        hex: Some(hex),
                        id,
                        xf: *t,
                        parent,
                        placements: 1,
                        parents_differ: false,
                        rotated,
                        universes: l.universes.clone(),
                        clips: clips.to_vec(),
                    },
                );
            }
        }
    }

    /// A hexagonal lattice: one hexagonal prism per element (six planes, plus the layer walls), the
    /// universe placed at its centre; `outer` fills the space outside the array: the notches of its
    /// zigzag outline (the elements of the first ring outside, `HexLattice::outside_ring`),
    /// everything beyond the hull planes and beyond the layers. The hop element is `[q, r, k]`.
    fn place_hex_lattice(&mut self, cid: u32, lid: u32, l: &HexLattice, t: &Transform, clips: &[Expr]) -> Result<(), CsgbrepError> {
        if self.lattice_stack.contains(&lid) {
            return Err(CsgbrepError::Invalid(format!("lattice {lid} contains itself")));
        }
        self.note_hex_lattice(lid, l, t, clips);
        self.lattice_stack.push(lid);
        let bounded_z = l.z_pitch.is_finite();
        for k in 0..l.n_axial {
            for ring in 0..l.n_rings {
                for pos in 0..HexLattice::ring_len(l.n_rings, ring) as u32 {
                    let (q, r) = HexLattice::ring_axial(l.orientation, l.n_rings, ring, pos)
                        .ok_or_else(|| invalid("hex lattice index out of range"))?;
                    let uid = l
                        .flat_index(k, ring, pos)
                        .and_then(|i| l.universes.get(i))
                        .copied()
                        .ok_or_else(|| invalid("hex lattice universes do not match its size"))?;
                    let mut parts: Vec<Expr> = clips.to_vec();
                    parts.extend(self.hex_prism(l, q, r, t)?);
                    if bounded_z {
                        parts.push(self.axis_half(2, Self::hex_z(l, k), false, t)?);
                        parts.push(self.axis_half(2, Self::hex_z(l, k + 1), true, t)?);
                    }
                    let c = l.element_center(q, r, k);
                    let el = t.compose(&Transform::translation(Vector3::new(c[0], c[1], c[2])));
                    self.path.push(Hop { cell: cid, element: Some((lid, [q, r, k as i32])) });
                    if !self.core_mode {
                        // The corners of the hexagon (circumradius `pitch / sqrt(3)`; the first corner is at 0 degrees
                        // for `Y` and at 30 degrees for `X`), in the global frame. Every layer has the same corners; each is recorded.
                        let rad = l.pitch / 3f64.sqrt();
                        let first = if l.orientation == HexOrientation::X { 30.0_f64 } else { 0.0 };
                        let mut polygon = [[0.0; 2]; 6];
                        for (i, v) in polygon.iter_mut().enumerate() {
                            let a = (first + 60.0 * i as f64).to_radians();
                            let g = el.apply_point(Point3::new(rad * a.fm_cos(), rad * a.fm_sin(), 0.0));
                            *v = [g.x, g.y];
                        }
                        self.hex_elements.push(HexElement { lattice: lid, path: self.path.clone(), polygon });
                    }
                    let res = self.place_universe(uid, &el, &parts);
                    self.path.pop();
                    res?;
                }
            }
        }
        if let Some(outer) = l.outer {
            let mut outside = Vec::new();
            for (q, r) in l.outside_ring() {
                outside.push(Expr::And(self.hex_prism(l, q, r, t)?));
            }
            let mut hull = Vec::with_capacity(6);
            for dir in 0..3 {
                let n = HexLattice::hull_normal(l.orientation, dir);
                hull.push(self.hex_half(l, n, -l.hull_offset(), false, t)?);
                hull.push(self.hex_half(l, n, l.hull_offset(), true, t)?);
            }
            outside.push(Expr::Not(Box::new(Expr::And(hull))));
            if bounded_z {
                let slab = vec![self.axis_half(2, Self::hex_z(l, 0), false, t)?, self.axis_half(2, Self::hex_z(l, l.n_axial), true, t)?];
                outside.push(Expr::Not(Box::new(Expr::And(slab))));
            }
            let mut parts: Vec<Expr> = clips.to_vec();
            parts.push(Expr::Or(outside));
            self.path.push(Hop { cell: cid, element: None });
            let mut res = self.place_universe(outer, t, &parts);
            if res.is_ok() && !self.core_mode {
                // Again without the array exclusion, for the builders that subtract the array.
                self.core_mode = true;
                res = self.place_universe(outer, t, clips);
                self.core_mode = false;
            }
            self.path.pop();
            res?;
        }
        self.lattice_stack.pop();
        Ok(())
    }
}

/// True when `t` is a pure translation (linear part the identity).
fn is_translation(t: &Transform) -> bool {
    let o = t.apply_point(Point3::new(0.0, 0.0, 0.0));
    [(1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)].iter().all(|&(x, y, z)| {
        let p = t.apply_point(Point3::new(x, y, z));
        (p.x - o.x - x).abs() < 1e-12 && (p.y - o.y - y).abs() < 1e-12 && (p.z - o.z - z).abs() < 1e-12
    })
}

fn expr_key(e: &Expr, out: &mut String) {
    match e {
        Expr::Half(s, sg) => out.push_str(&format!("{}{s}", if *sg == Sign::Positive { '+' } else { '-' })),
        Expr::Not(x) => {
            out.push('!');
            expr_key(x, out);
        }
        Expr::And(v) | Expr::Or(v) => {
            out.push(if matches!(e, Expr::And(_)) { '(' } else { '[' });
            for x in v {
                expr_key(x, out);
                out.push(',');
            }
            out.push(')');
        }
    }
}

fn remap(e: &Expr, renum: &[u32]) -> Expr {
    match e {
        Expr::Half(s, sg) => Expr::Half(renum[*s as usize], *sg),
        Expr::Not(x) => Expr::Not(Box::new(remap(x, renum))),
        Expr::And(v) => Expr::And(sorted(v.iter().map(|x| remap(x, renum)).collect())),
        Expr::Or(v) => Expr::Or(sorted(v.iter().map(|x| remap(x, renum)).collect())),
    }
}

fn sorted(mut v: Vec<Expr>) -> Vec<Expr> {
    v.sort_by_cached_key(|e| {
        let mut s = String::new();
        expr_key(e, &mut s);
        s
    });
    v.dedup();
    v
}

fn used(e: &Expr, into: &mut BTreeSet<u32>) {
    match e {
        Expr::Half(s, _) => {
            into.insert(*s);
        }
        Expr::Not(x) => used(x, into),
        Expr::And(v) | Expr::Or(v) => v.iter().for_each(|x| used(x, into)),
    }
}

/// Place the deck: universes and lattices flattened into cells over canonical global surfaces.
///
/// # Errors
/// [`CsgbrepError::Unsupported`] for a surface the cutter does not handle (naming the deck
/// surface), [`CsgbrepError::Invalid`] for a structurally bad deck (unknown ids, cycles) or more
/// than `max_cells` placed cells.
pub fn place(ir: &CsgIr, material_names: &BTreeMap<u32, String>, max_cells: usize) -> Result<Placed, CsgbrepError> {
    let names = resolve_region_names(&ir.materials, material_names).map_err(invalid)?;
    let mut by_universe: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (id, c) in &ir.cells {
        by_universe.entry(c.universe).or_default().push(*id);
    }
    if !by_universe.contains_key(&ir.root_universe) {
        return Err(CsgbrepError::Invalid(format!("the root universe {} has no cells", ir.root_universe)));
    }
    for (id, c) in &ir.cells {
        if let Some(m) = c.material
            && !ir.materials.contains_key(&m)
        {
            return Err(CsgbrepError::Invalid(format!("cell {id} uses undefined material {m}")));
        }
        match &c.fill {
            Fill::Universe { id: u, .. } if !by_universe.contains_key(u) => {
                return Err(CsgbrepError::Invalid(format!("cell {id} fills with undefined universe {u}")));
            }
            Fill::Lattice { id: l, .. } if !ir.lattices.contains_key(l) && !ir.hex_lattices.contains_key(l) => {
                return Err(CsgbrepError::Invalid(format!("cell {id} fills with undefined lattice {l}")));
            }
            Fill::Lattice { id: l, .. } if ir.lattices.contains_key(l) && ir.hex_lattices.contains_key(l) => {
                return Err(CsgbrepError::Invalid(format!("id {l} is both a rectangular and a hexagonal lattice")));
            }
            _ => {}
        }
    }
    for (id, l) in &ir.lattices {
        let n: u64 = l.dims.iter().map(|d| u64::from(*d)).product();
        if l.dims.contains(&0) || l.universes.len() as u64 != n {
            return Err(CsgbrepError::Invalid(format!("lattice {id} has dimensions {:?} and {} universes", l.dims, l.universes.len())));
        }
        for a in 0..3 {
            let p = l.pitch[a];
            if !((l.dims[a] == 1 && p == f64::INFINITY) || (p.is_finite() && p > 0.0 && l.lower_left[a].is_finite())) {
                return Err(CsgbrepError::Invalid(format!("lattice {id} has pitch {:?} and lower left {:?}", l.pitch, l.lower_left)));
            }
        }
        if let Some(u) = l.universes.iter().chain(l.outer.iter()).find(|u| !by_universe.contains_key(u)) {
            return Err(CsgbrepError::Invalid(format!("lattice {id} uses undefined universe {u}")));
        }
    }
    for (id, l) in &ir.hex_lattices {
        l.check().map_err(|e| CsgbrepError::Invalid(format!("hex lattice {id}: {e}")))?;
        if let Some(u) = l.universes.iter().chain(l.outer.iter()).find(|u| !by_universe.contains_key(u)) {
            return Err(CsgbrepError::Invalid(format!("hex lattice {id} uses undefined universe {u}")));
        }
        if l.universes.len() > max_cells.saturating_mul(1024) {
            return Err(CsgbrepError::TooLarge(format!("the flat model has more than {max_cells} cells; raise options.max_cells")));
        }
    }
    let mut p = Placer {
        ir,
        names,
        max_cells,
        by_universe,
        defs: Vec::new(),
        keys: Vec::new(),
        flags: Vec::new(),
        deck_ids: Vec::new(),
        index: BTreeMap::new(),
        cells: Vec::new(),
        stack: Vec::new(),
        path: Vec::new(),
        lattice_stack: Vec::new(),
        lattices: BTreeMap::new(),
        hex_elements: Vec::new(),
        core_mode: false,
        core_cells: BTreeMap::new(),
    };
    p.place_universe(ir.root_universe, &Transform::IDENTITY, &[])?;

    // Canonical surface order: referenced surfaces only, planes first, then by definition bytes.
    let mut referenced = BTreeSet::new();
    for (e, _, _) in &p.cells {
        used(e, &mut referenced);
    }
    let mut order: Vec<u32> = referenced.into_iter().collect();
    order.sort_by(|a, b| p.keys[*a as usize].cmp(&p.keys[*b as usize]));
    let mut renum = vec![u32::MAX; p.defs.len()];
    for (new, old) in order.iter().enumerate() {
        renum[*old as usize] = new as u32;
    }
    let surfaces = order
        .iter()
        .map(|o| PSurf { def: p.defs[*o as usize].clone(), flag: p.flags[*o as usize], deck_id: p.deck_ids[*o as usize] })
        .collect();
    let mut cells: Vec<(String, String, PCell)> = p
        .cells
        .iter()
        .map(|(e, m, o)| {
            let expr = remap(e, &renum);
            let core = p.core_cells.get(o).map(|c| remap(c, &renum));
            let mut key = String::new();
            expr_key(&expr, &mut key);
            let name = m.and_then(|m| p.names.get(&m).cloned()).unwrap_or_else(|| sm_csgio::VOID_REGION.to_string());
            (name.clone(), key, PCell { expr, name, origin: o.clone(), core })
        })
        .collect();
    cells.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.origin.cmp(&b.2.origin)));
    let mut lattices: Vec<LatticePlacement> = p.lattices.into_values().collect();
    for l in &mut lattices {
        l.clips = l.clips.iter().map(|e| remap(e, &renum)).collect();
    }
    Ok(Placed { surfaces, cells: cells.into_iter().map(|c| c.2).collect(), lattices, hex_elements: p.hex_elements })
}

/// Axis-aligned bounds of a region with the provenance of each side.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    /// Lower corner.
    pub lo: [f64; 3],
    /// Upper corner.
    pub hi: [f64; 3],
    /// The lower side on that axis is an axis-aligned deck plane.
    pub lo_plane: [bool; 3],
    /// The upper side on that axis is an axis-aligned deck plane.
    pub hi_plane: [bool; 3],
}

impl Bounds {
    const ALL: Self = Self { lo: [f64::NEG_INFINITY; 3], hi: [f64::INFINITY; 3], lo_plane: [false; 3], hi_plane: [false; 3] };
    const NONE: Self = Self { lo: [f64::INFINITY; 3], hi: [f64::NEG_INFINITY; 3], lo_plane: [false; 3], hi_plane: [false; 3] };

    fn meet(&mut self, o: &Self) {
        for a in 0..3 {
            if o.lo[a] > self.lo[a] {
                self.lo[a] = o.lo[a];
                self.lo_plane[a] = o.lo_plane[a];
            }
            if o.hi[a] < self.hi[a] {
                self.hi[a] = o.hi[a];
                self.hi_plane[a] = o.hi_plane[a];
            }
        }
    }

    fn join(&mut self, o: &Self) {
        for a in 0..3 {
            if o.lo[a] < self.lo[a] {
                self.lo[a] = o.lo[a];
                self.lo_plane[a] = o.lo_plane[a];
            }
            if o.hi[a] > self.hi[a] {
                self.hi[a] = o.hi[a];
                self.hi_plane[a] = o.hi_plane[a];
            }
        }
    }

    /// True when every side is finite.
    pub fn finite(&self) -> bool {
        (0..3).all(|a| self.lo[a].is_finite() && self.hi[a].is_finite() && self.lo[a] < self.hi[a])
    }
}

fn unit_axis(v: Vector3) -> Option<usize> {
    let a = [v.x.abs(), v.y.abs(), v.z.abs()];
    (0..3).find(|&i| (a[i] - 1.0).abs() < 1e-12 && a[(i + 1) % 3] < 1e-12 && a[(i + 2) % 3] < 1e-12)
}

/// Bounds of the region `e` (infinite where the expression does not bound an axis).
pub fn bounds_of(e: &Expr, surfaces: &[PSurf]) -> Bounds {
    bounds_in(e, surfaces, &Bounds::ALL)
}

fn world_axes(v: Vector3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

/// A box about `c` with half widths `h` (not axis-aligned plane sides).
fn around(c: [f64; 3], h: [f64; 3]) -> Bounds {
    Bounds { lo: [0, 1, 2].map(|a| c[a] - h[a]), hi: [0, 1, 2].map(|a| c[a] + h[a]), lo_plane: [false; 3], hi_plane: [false; 3] }
}

impl Bounds {
    /// `NONE` when any axis is empty (lo > hi), so that a join ignores it.
    fn normalised(self) -> Self {
        if (0..3).any(|a| self.lo[a] > self.hi[a]) { Self::NONE } else { self }
    }
}

/// Bounds of the negative side of a one-nappe cone (`widths` = half widths per frame axis at unit
/// height; the nappe widens toward `frame.z`), read inside the context `ctx`: the furthest axial
/// distance from the apex inside `ctx` on the nappe side limits the cross section. Infinite
/// without a finite axial context or for an axis that is not a coordinate axis.
fn nappe_bounds(apex: Point3, frame: &Frame, widths: [f64; 2], ctx: &Bounds) -> Bounds {
    let Some(ax) = unit_axis(frame.z) else { return Bounds::ALL };
    let up = world_axes(frame.z)[ax] > 0.0;
    let apex_c = [apex.x, apex.y, apex.z];
    let far = if up { ctx.hi[ax] - apex_c[ax] } else { apex_c[ax] - ctx.lo[ax] };
    if !far.is_finite() {
        return Bounds::ALL;
    }
    let h = far.max(0.0);
    // The frame x and y reference directions give the width along each world axis.
    let (fx, fy) = (world_axes(frame.x), world_axes(frame.y));
    let half: [f64; 3] =
        std::array::from_fn(|k| if k == ax { 0.0 } else { h * ((widths[0] * fx[k]).powi(2) + (widths[1] * fy[k]).powi(2)).sqrt() });
    let mut b = around(apex_c, half);
    b.lo[ax] = f64::NEG_INFINITY;
    b.hi[ax] = f64::INFINITY;
    // The axial side comes from the apex plane that always accompanies the nappe.
    b
}

#[cfg(test)]
thread_local! {
    /// Number of `bounds_in` visits on this thread (a work counter for the linearity test).
    static VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// True when the bounds of `e` can depend on the context: a cone nappe, which is limited by the
/// axial extent of its surroundings, is somewhere inside.
fn needs_context(e: &Expr, surfaces: &[PSurf]) -> bool {
    match e {
        Expr::Half(s, Sign::Negative) => matches!(surfaces[*s as usize].def, SurfaceDef::Cone(_) | SurfaceDef::EllipticCone(_)),
        Expr::Half(..) | Expr::Not(_) => false,
        Expr::And(v) | Expr::Or(v) => v.iter().any(|x| needs_context(x, surfaces)),
    }
}

/// The half-space `n . x <= d` (`n` a unit vector) of `e` when it is a half-space of a general
/// (not axis-aligned) deck plane, else `None`.
fn general_plane(e: &Expr, surfaces: &[PSurf]) -> Option<[f64; 4]> {
    let Expr::Half(s, sign) = e else { return None };
    let SurfaceDef::Plane(p) = &surfaces[*s as usize].def else { return None };
    if unit_axis(p.frame.z).is_some() {
        return None;
    }
    let (n, o) = (p.frame.z, p.frame.origin);
    let d = n.x * o.x + n.y * o.y + n.z * o.z;
    Some(if *sign == Sign::Negative { [n.x, n.y, n.z, d] } else { [-n.x, -n.y, -n.z, -d] })
}

/// Most general planes an `And` clips with (the elimination below is quadratic per step).
const MAX_CLIP_PLANES: usize = 24;

/// The extent `(lo, hi)` of `x_k` over `{x : a . x <= d for every row}`; an unbounded side is
/// infinite, and `lo > hi` means the set is empty. Fourier-Motzkin elimination of the other two
/// variables, exact for a convex set (rows are unit-scaled; a coefficient below `1e-12` of the
/// largest is zero). `None` when the elimination grows past its cap.
fn extent_along(rows: &[[f64; 4]], k: usize) -> Option<(f64, f64)> {
    let mut rows: Vec<[f64; 4]> = rows.to_vec();
    for j in (0..3).filter(|j| *j != k) {
        let (mut pos, mut neg, mut out) = (Vec::new(), Vec::new(), Vec::new());
        for r in rows {
            if r[j] > 0.0 {
                pos.push(r);
            } else if r[j] < 0.0 {
                neg.push(r);
            } else {
                out.push(r);
            }
        }
        for p in &pos {
            for q in &neg {
                let (up, uq) = (-q[j], p[j]);
                let mut r: [f64; 4] = std::array::from_fn(|i| p[i] * up + q[i] * uq);
                r[j] = 0.0;
                let m = r[..3].iter().fold(0.0_f64, |m, c| m.max(c.abs()));
                if m > 0.0 {
                    for c in &mut r {
                        *c /= m;
                    }
                    for c in &mut r[..3] {
                        if c.abs() < 1e-12 {
                            *c = 0.0;
                        }
                    }
                }
                out.push(r);
            }
        }
        if out.len() > 4096 {
            return None;
        }
        rows = out;
    }
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    for r in &rows {
        if r[k] > 0.0 {
            hi = hi.min(r[3] / r[k]);
        } else if r[k] < 0.0 {
            lo = lo.max(r[3] / r[k]);
        } else if r[3] < -1e-9 {
            return Some((f64::INFINITY, f64::NEG_INFINITY));
        }
    }
    Some((lo, hi))
}

/// Fill the infinite sides of `b` from the general planes `planes` (`n . x <= d`) that bound the
/// same region: the exact box of the convex polyhedron `b` intersect the planes. A side that is
/// already finite is left as it is (tightening it would move the start box of every deck that has
/// one). A side that comes from a general plane is not marked as an axis-aligned plane, so the
/// start box keeps its margin there.
fn clip_to_planes(mut b: Bounds, planes: &[[f64; 4]]) -> Bounds {
    if planes.is_empty() || planes.len() > MAX_CLIP_PLANES || (0..3).any(|a| b.lo[a] > b.hi[a]) {
        return b;
    }
    let mut rows: Vec<[f64; 4]> = planes.to_vec();
    for k in 0..3 {
        if b.hi[k].is_finite() {
            let mut e = [0.0; 4];
            e[k] = 1.0;
            e[3] = b.hi[k];
            rows.push(e);
        }
        if b.lo[k].is_finite() {
            let mut e = [0.0; 4];
            e[k] = -1.0;
            e[3] = -b.lo[k];
            rows.push(e);
        }
    }
    for k in 0..3 {
        if b.lo[k].is_finite() && b.hi[k].is_finite() {
            continue;
        }
        let Some((lo, hi)) = extent_along(&rows, k) else { continue };
        if lo > hi {
            return Bounds::NONE;
        }
        if !b.lo[k].is_finite() && lo.is_finite() {
            b.lo[k] = lo;
            b.lo_plane[k] = false;
        }
        if !b.hi[k].is_finite() && hi.is_finite() {
            b.hi[k] = hi;
            b.hi_plane[k] = false;
        }
    }
    b
}

/// The operands of an intersection with nested intersections spliced in (the deck reader wraps
/// every factor of a region in its own `And`).
fn flatten_and<'a>(v: &'a [Expr], out: &mut Vec<&'a Expr>) {
    for x in v {
        match x {
            Expr::And(w) => {
                #[cfg(test)]
                VISITS.with(|c| c.set(c.get() + 1));
                flatten_and(w, out);
            }
            other => out.push(other),
        }
    }
}

/// Bounds of the region `e` inside the context `ctx`, a box the region is known to lie in.
/// Visits each node of `e` once.
fn bounds_in(e: &Expr, surfaces: &[PSurf], ctx: &Bounds) -> Bounds {
    #[cfg(test)]
    VISITS.with(|c| c.set(c.get() + 1));
    match e {
        Expr::Half(s, sign) => {
            let mut b = Bounds::ALL;
            match &surfaces[*s as usize].def {
                SurfaceDef::Plane(p) => {
                    if let Some(a) = unit_axis(p.frame.z) {
                        let c = [p.frame.origin.x, p.frame.origin.y, p.frame.origin.z][a];
                        let up = p.frame.z.x + p.frame.z.y + p.frame.z.z > 0.0;
                        // The normal is +axis (canonical) or -axis; f < 0 is below along the normal.
                        if (*sign == Sign::Negative) == up {
                            b.hi[a] = c;
                            b.hi_plane[a] = true;
                        } else {
                            b.lo[a] = c;
                            b.lo_plane[a] = true;
                        }
                    }
                }
                SurfaceDef::Cylinder(cy) if *sign == Sign::Negative => {
                    if let Some(ax) = unit_axis(cy.frame.z) {
                        let o = [cy.frame.origin.x, cy.frame.origin.y, cy.frame.origin.z];
                        for a in (0..3).filter(|a| *a != ax) {
                            b.lo[a] = o[a] - cy.radius;
                            b.hi[a] = o[a] + cy.radius;
                        }
                    }
                }
                SurfaceDef::Sphere(sp) if *sign == Sign::Negative => {
                    let o = sp.frame.origin;
                    b = around([o.x, o.y, o.z], [sp.radius; 3]);
                }
                SurfaceDef::Torus(t) if *sign == Sign::Negative => {
                    // Extent along a world axis k: the ring (radius R in the plane normal to the
                    // tube axis) reaches R sqrt(1 - z_k^2), the tube adds r.
                    let (o, z) = (t.frame.origin, world_axes(t.frame.z));
                    b = around([o.x, o.y, o.z], z.map(|zk| t.major * (1.0 - zk * zk).max(0.0).sqrt() + t.minor));
                }
                SurfaceDef::EllipticCylinder(c) if *sign == Sign::Negative => {
                    if let Some(ax) = unit_axis(c.frame.z) {
                        let (o, x, y) = (c.frame.origin, world_axes(c.frame.x), world_axes(c.frame.y));
                        let oc = [o.x, o.y, o.z];
                        for k in (0..3).filter(|k| *k != ax) {
                            let h = ((c.a * x[k]).powi(2) + (c.b * y[k]).powi(2)).sqrt();
                            b.lo[k] = oc[k] - h;
                            b.hi[k] = oc[k] + h;
                        }
                    }
                }
                SurfaceDef::Cone(c) if *sign == Sign::Negative => {
                    let t = c.half_angle.fm_tan();
                    b = nappe_bounds(c.apex(), &c.frame, [t, t], ctx);
                }
                SurfaceDef::EllipticCone(c) if *sign == Sign::Negative => {
                    b = nappe_bounds(c.apex(), &c.frame, [c.a, c.b], ctx);
                }
                _ => {}
            }
            b.normalised()
        }
        Expr::And(v) => {
            // Children that need no context fix the context of the ones that do; those follow in
            // order, each seeing the bounds of the earlier ones. Every child is visited once.
            let mut kids: Vec<&Expr> = Vec::new();
            flatten_and(v, &mut kids);
            let mut inner = *ctx;
            let mut res: Vec<Bounds> = vec![Bounds::ALL; kids.len()];
            let mut planes: Vec<[f64; 4]> = Vec::new();
            for (i, &x) in kids.iter().enumerate() {
                if let Some(p) = general_plane(x, surfaces) {
                    planes.push(p);
                } else if !needs_context(x, surfaces) {
                    res[i] = bounds_in(x, surfaces, ctx);
                    inner.meet(&res[i]);
                }
            }
            for (i, &x) in kids.iter().enumerate() {
                if needs_context(x, surfaces) {
                    res[i] = bounds_in(x, surfaces, &inner);
                    inner.meet(&res[i]);
                }
            }
            let mut b = Bounds::ALL;
            for r in &res {
                b.meet(r);
            }
            clip_to_planes(b.normalised(), &planes).normalised()
        }
        Expr::Or(v) => {
            let mut b = Bounds::NONE;
            for x in v {
                b.join(&bounds_in(x, surfaces, ctx));
            }
            b
        }
        Expr::Not(_) => Bounds::ALL,
    }
}

impl Placed {
    /// The hull of every cell's bounds.
    pub fn bounds(&self) -> Bounds {
        let ids: Vec<usize> = (0..self.cells.len()).collect();
        self.bounds_of_cells(&ids)
    }

    /// The hull of the bounds of the cells `ids`.
    pub fn bounds_of_cells(&self, ids: &[usize]) -> Bounds {
        let mut b = Bounds::NONE;
        for &i in ids {
            b.join(&bounds_of(&self.cells[i].expr, &self.surfaces));
        }
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use sm_geom_api::{EllipticCone, Frame};

    fn plane(origin: [f64; 3], n: [f64; 3]) -> PSurf {
        let frame = Frame::from_z(Point3::new(origin[0], origin[1], origin[2]), Vector3::new(n[0], n[1], n[2])).unwrap();
        PSurf { def: SurfaceDef::Plane(Plane { frame }), flag: BoundaryFlag::None, deck_id: 0 }
    }

    fn surf(def: SurfaceDef) -> PSurf {
        PSurf { def, flag: BoundaryFlag::None, deck_id: 0 }
    }

    /// The six planes of a hexagonal prism with circumradius `r`, corners at angles `rot + 60 k`
    /// degrees (corner 0 on the rotated x axis), unbounded in z; the region is the inside.
    fn hex_prism(r: f64, rot: f64) -> (Vec<PSurf>, Expr) {
        let apothem = r * 3f64.sqrt() / 2.0;
        let surfaces: Vec<PSurf> = (0..6)
            .map(|k| {
                let a = rot + (60.0 * f64::from(k) + 30.0).to_radians();
                let n = [a.fm_cos(), a.fm_sin(), 0.0];
                plane([apothem * n[0], apothem * n[1], 0.0], n)
            })
            .collect();
        (surfaces, Expr::And((0..6).map(Expr::neg).collect()))
    }

    fn corners(r: f64, rot: f64) -> Vec<[f64; 2]> {
        (0..6)
            .map(|k| {
                let a = rot + (60.0 * f64::from(k)).to_radians();
                [r * a.fm_cos(), r * a.fm_sin()]
            })
            .collect()
    }

    #[test]
    fn a_hexagonal_prism_of_general_planes_has_the_analytic_box() {
        // Flat-top (corner on x): x half-extent R, y half-extent R sqrt(3)/2; z stays open.
        let r = 2.5;
        let (s, e) = hex_prism(r, 0.0);
        let b = bounds_of(&e, &s);
        let h = r * 3f64.sqrt() / 2.0;
        for (got, want) in [(b.lo[0], -r), (b.hi[0], r), (b.lo[1], -h), (b.hi[1], h)] {
            assert!((got - want).abs() <= 1e-12, "{got} vs {want}");
        }
        assert!(b.lo[2] == f64::NEG_INFINITY && b.hi[2] == f64::INFINITY);
        // A z-plane pair finishes the prism; the clip leaves those sides as axis planes.
        let mut s = s;
        s.push(plane([0.0, 0.0, -1.0], [0.0, 0.0, 1.0]));
        s.push(plane([0.0, 0.0, 3.0], [0.0, 0.0, 1.0]));
        let Expr::And(mut v) = e else { unreachable!() };
        v.extend([Expr::pos(6), Expr::neg(7)]);
        let b = bounds_of(&Expr::And(v), &s);
        assert!(b.finite() && b.lo[2] == -1.0 && b.hi[2] == 3.0 && b.lo_plane[2] && b.hi_plane[2]);
        assert!(!b.lo_plane[0] && !b.hi_plane[0], "general-plane sides keep the start-box margin");
    }

    proptest! {
        #![proptest_config(sm_testkit::strategies::config(64))]
        #[test]
        fn the_box_of_a_rotated_prism_is_the_hull_of_its_corners(rot in 0.0..360.0f64, r in 0.1..20.0f64) {
            let (s, e) = hex_prism(r, rot.to_radians());
            let b = bounds_of(&e, &s);
            let c = corners(r, rot.to_radians());
            for a in 0..2 {
                let lo = c.iter().map(|p| p[a]).fold(f64::INFINITY, f64::min);
                let hi = c.iter().map(|p| p[a]).fold(f64::NEG_INFINITY, f64::max);
                // Contains every corner and touches them (to round-off).
                prop_assert!((b.lo[a] - lo).abs() <= 1e-12 * r, "lo[{}] {} vs {}", a, b.lo[a], lo);
                prop_assert!((b.hi[a] - hi).abs() <= 1e-12 * r, "hi[{}] {} vs {}", a, b.hi[a], hi);
            }
        }
    }

    #[test]
    fn an_oblique_wedge_and_an_unbounded_side_stay_open_where_they_are_open() {
        // x + y <= 1 with x >= 0 and y >= 0: a triangle, unbounded in z only.
        let s =
            vec![plane([0.5, 0.5, 0.0], [1.0, 1.0, 0.0]), plane([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]), plane([0.0, 0.0, 0.0], [0.0, 1.0, 0.0])];
        let b = bounds_of(&Expr::And(vec![Expr::neg(0), Expr::pos(1), Expr::pos(2)]), &s);
        assert!(b.lo[0] == 0.0 && b.lo[1] == 0.0, "{b:?}");
        assert!((b.hi[0] - 1.0).abs() < 1e-12 && (b.hi[1] - 1.0).abs() < 1e-12, "{b:?}");
        assert!(b.lo[2].is_infinite() && b.hi[2].is_infinite());
        // x + y <= 1 alone bounds nothing from below.
        let b = bounds_of(&Expr::neg(0), &s);
        assert!(b.lo[0].is_infinite() && b.lo[1].is_infinite());
        // Two contradictory half-spaces are the empty region.
        let t = vec![plane([0.0, 0.0, 0.0], [1.0, 1.0, 0.0]), plane([5.0, 0.0, 0.0], [1.0, 1.0, 0.0])];
        let b = bounds_of(&Expr::And(vec![Expr::neg(0), Expr::pos(1)]), &t);
        assert!(!b.finite() && b.lo[0] > b.hi[0]);
    }

    /// Nodes of an expression.
    fn nodes(e: &Expr) -> usize {
        match e {
            Expr::Half(..) => 1,
            Expr::Not(x) => 1 + nodes(x),
            Expr::And(v) | Expr::Or(v) => 1 + v.iter().map(nodes).sum::<usize>(),
        }
    }

    /// Visits of `bounds_of` on `e`.
    fn visits(e: &Expr, s: &[PSurf]) -> usize {
        VISITS.with(|c| c.set(0));
        let _ = bounds_of(e, s);
        VISITS.with(std::cell::Cell::get)
    }

    #[test]
    fn nested_ands_are_visited_once_per_node() {
        // 60 levels: `And(plane_k, And(plane_k+1, ...))`. Two visits per child would be 2^60.
        let depth = 60u32;
        let mut surfaces: Vec<PSurf> = (0..=depth).map(|k| plane([0.0, 0.0, f64::from(k)], [0.0, 0.0, 1.0])).collect();
        let mut e = Expr::neg(depth);
        for k in (0..depth).rev() {
            e = Expr::And(vec![Expr::neg(k), e]);
        }
        assert_eq!(visits(&e, &surfaces), nodes(&e));
        assert_eq!(bounds_of(&e, &surfaces).hi[2], 0.0, "the lowest plane of the chain is the tightest");
        // The same chain with a cone nappe at the bottom, which needs the context of its surroundings.
        let cone = Cone::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), 0.0, 0.3).unwrap();
        surfaces.push(surf(SurfaceDef::Cone(cone)));
        let c = surfaces.len() as u32 - 1;
        let mut e = Expr::And(vec![Expr::neg(depth), Expr::neg(c)]);
        for k in (0..depth).rev() {
            e = Expr::And(vec![Expr::neg(k), e]);
        }
        assert_eq!(visits(&e, &surfaces), nodes(&e));
        let b = bounds_of(&e, &surfaces);
        assert!(b.hi[0].is_finite(), "the nappe is limited by the plane z <= 0 of the chain: {:?}", b.hi);
        // An Or of Ands is one visit per node too.
        let o = Expr::Or(vec![e.clone(), e]);
        assert_eq!(visits(&o, &surfaces), nodes(&o));
    }

    fn sphere(r: f64, o: [f64; 3]) -> SurfaceDef {
        SurfaceDef::Sphere(Sphere::new(Frame::at(Point3::new(o[0], o[1], o[2])), r).unwrap())
    }

    #[test]
    fn same_within_merges_every_wired_kind_and_only_within_tolerance() {
        let tol = MERGE_TOL;
        let (near, far) = (tol / 10.0, tol * 100.0);
        let at = |o: [f64; 3]| Frame::at(Point3::new(o[0], o[1], o[2]));
        let sp = |r: f64, x: f64| sphere(r, [x, 0.0, 0.0]);
        assert!(same_within(&sp(1.0, 0.0), &sp(1.0 + near, near), tol));
        assert!(!same_within(&sp(1.0, 0.0), &sp(1.0 + far, 0.0), tol));
        assert!(!same_within(&sp(1.0, 0.0), &sp(1.0, far), tol));
        let tor = |r: f64, x: f64| SurfaceDef::Torus(Torus::new(at([x, 0.0, 0.0]), 2.0, r).unwrap());
        assert!(same_within(&tor(0.5, 0.0), &tor(0.5 + near, near), tol));
        assert!(!same_within(&tor(0.5, 0.0), &tor(0.5 + far, 0.0), tol));
        assert!(!same_within(&tor(0.5, 0.0), &tor(0.5, far), tol));
        let cone = |ha: f64, z: f64| SurfaceDef::Cone(Cone::new(at([0.0, 0.0, z]), 0.0, ha).unwrap());
        assert!(same_within(&cone(0.3, 0.0), &cone(0.3 + near, near), tol));
        assert!(!same_within(&cone(0.3, 0.0), &cone(0.3 + far, 0.0), tol));
        assert!(!same_within(&cone(0.3, 0.0), &cone(0.3, far), tol), "a shifted apex is another cone");
        let ec = |a: f64, b: f64, x: Vector3| {
            let frame = Frame::from_zx(Point3::new(0.0, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0), x).unwrap();
            SurfaceDef::EllipticCylinder(EllipticCylinder::new(frame, a, b).unwrap())
        };
        let (ex, ey) = (Vector3::new(1.0, 0.0, 0.0), Vector3::new(0.0, 1.0, 0.0));
        assert!(same_within(&ec(2.0, 1.0, ex), &ec(2.0 + near, 1.0, ex), tol));
        assert!(!same_within(&ec(2.0, 1.0, ex), &ec(2.0, 1.0 + far, ex), tol));
        assert!(!same_within(&ec(2.0, 1.0, ex), &ec(2.0, 1.0, ey), tol), "the major axis turned by 90 degrees");
        assert!(same_within(&ec(1.5, 1.5, ex), &ec(1.5, 1.5, ey), tol), "a circular section has no major axis");
        let eco = |a: f64, ha: f64| SurfaceDef::EllipticCone(EllipticCone::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), a, 1.0, ha).unwrap());
        assert!(same_within(&eco(2.0, 0.3), &eco(2.0 + near, 0.3), tol));
        assert!(!same_within(&eco(2.0, 0.3), &eco(2.0, 0.3 + far), tol));
        // Different kinds never merge.
        assert!(!same_within(&sp(1.0, 0.0), &tor(0.5, 0.0), tol));
    }
}
