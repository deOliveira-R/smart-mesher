//! Synthetic B-rep volumes (through the `sm-topo-api` reference complex) and model fixtures
//! (through `sm-model-api`).
//!
//! The topology fixtures reuse `sm_topo_api::fixtures` (brick, cylinder, sphere, touching
//! bricks, webcut, torus, cone, brick with a void, nested spheres) and wrap each in a [`TopoFixture`] with the counts, Euler characteristic,
//! volumes and area that follow from the construction. [`pin_lattice_stub`] and
//! [`mirror_chamber`] add what the topology crate does not have: instancing and a mirror cut
//! with a deck face.

use core::f64::consts::PI;
use sm_core::{EntityId, Point3, Transform, Vector3};
use sm_model_api::{
    BoundaryKind, CutSpec, Deck, Domain, Fill, InstanceRow, Keep, Lattice, Layout, Model, ModelError, Plane, Tolerance, plan_cut,
};
use sm_topo_api::fixtures::{self, FixtureError, with_op};
use sm_topo_api::{CellComplex, OpId, TopologyEdit, TopologyView, TopologyViewExt};
use std::collections::BTreeMap;

mod assembly;
mod faces;
mod sweeps;

pub use assembly::*;
pub use faces::*;
pub use sweeps::*;

/// A fixture could not be built.
#[derive(Debug, thiserror::Error)]
pub enum BuildError {
    /// A topology fixture failed.
    #[error(transparent)]
    Fixture(#[from] FixtureError),
    /// A model operation failed.
    #[error(transparent)]
    Model(#[from] ModelError),
}

/// A topology complex with the exact expectations of its construction.
#[derive(Clone, Debug)]
pub struct TopoFixture {
    /// Fixture name.
    pub name: &'static str,
    /// The complex.
    pub complex: CellComplex,
    /// Live cell counts `[vertices, edges, faces, volumes, bodies]`.
    pub counts: [usize; 5],
    /// `euler_characteristic` (`V - E + F`, pole edges excluded).
    pub euler: i64,
    /// Exact volume of each volume, ascending. For curved fixtures these are the closed forms;
    /// the reference complex integrates them by quadrature, so compare with a tolerance.
    pub volumes: Vec<f64>,
    /// Exact total boundary-face area (sum over all faces).
    pub area: f64,
}

fn run<T>(t: &mut CellComplex, op: u64, f: impl FnOnce(&mut CellComplex) -> Result<T, FixtureError>) -> Result<T, FixtureError> {
    with_op(t, OpId(op), f)
}

/// Axis-aligned brick `[min, min + size]`: counts `[8, 12, 6, 1, 1]`, Euler 2, volume
/// `sx sy sz`, area `2 (sx sy + sy sz + sx sz)`.
pub fn brick(min: [f64; 3], size: [f64; 3]) -> Result<TopoFixture, FixtureError> {
    let mut t = CellComplex::new();
    run(&mut t, 1, |t| fixtures::brick(t, Point3::new(min[0], min[1], min[2]), size))?;
    Ok(TopoFixture {
        name: "brick",
        complex: t,
        counts: [8, 12, 6, 1, 1],
        euler: 2,
        volumes: vec![size[0] * size[1] * size[2]],
        area: 2.0 * (size[0] * size[1] + size[1] * size[2] + size[0] * size[2]),
    })
}

/// The unit cube: [`brick`] with `min = 0`, `size = 1`: volume 1, area 6.
pub fn cube() -> Result<TopoFixture, FixtureError> {
    let mut f = brick([0.0; 3], [1.0; 3])?;
    f.name = "cube";
    Ok(f)
}

/// Solid cylinder about `z` from 0 to `h`: counts `[2, 3, 3, 1, 1]` (periodic seam used twice
/// by the lateral face), Euler 2, volume `pi r^2 h`, area `2 pi r (r + h)`.
pub fn cylinder(r: f64, h: f64) -> Result<TopoFixture, FixtureError> {
    let mut t = CellComplex::new();
    run(&mut t, 1, |t| fixtures::cylinder(t, r, h))?;
    Ok(TopoFixture {
        name: "cylinder",
        complex: t,
        counts: [2, 3, 3, 1, 1],
        euler: 2,
        volumes: vec![PI * r * r * h],
        area: 2.0 * PI * r * (r + h),
    })
}

/// Solid sphere: counts `[2, 3, 1, 1, 1]` (poles, a seam and two degenerate pole edges), Euler
/// 2 (pole edges excluded), volume `4/3 pi r^3`, area `4 pi r^2`.
///
/// **Limit:** the faces touch the poles, so the reference complex answers
/// `face_moments`/`volume_moments` with an error; the closed forms are expectations for other
/// implementors and not checkable through the reference topology.
pub fn sphere(r: f64) -> Result<TopoFixture, FixtureError> {
    let mut t = CellComplex::new();
    run(&mut t, 1, |t| fixtures::sphere(t, r))?;
    Ok(TopoFixture {
        name: "sphere",
        complex: t,
        counts: [2, 3, 1, 1, 1],
        euler: 2,
        volumes: vec![4.0 / 3.0 * PI * r * r * r],
        area: 4.0 * PI * r * r,
    })
}

/// Two unit bricks `[0,1]^3` and `[1,2] x [0,1]^2` merged along the shared face: counts
/// `[12, 20, 11, 2, 2]`, Euler 3, volumes `[1, 1]`. The shared face exists once, so the 11 faces
/// (each of area 1) sum to 11. Edges on the junction have three faces: not a manifold surface.
pub fn merged_bricks() -> Result<TopoFixture, FixtureError> {
    let mut t = CellComplex::new();
    let (a, b) = run(&mut t, 1, fixtures::two_bricks)?;
    run(&mut t, 2, |t| fixtures::merge_touching_bricks(t, &a, &b))?;
    Ok(TopoFixture { name: "merged_bricks", complex: t, counts: [12, 20, 11, 2, 2], euler: 3, volumes: vec![1.0, 1.0], area: 11.0 })
}

/// A unit cube webcut by the plane `z = frac`: counts `[12, 20, 11, 2, 1]`, Euler 3, volumes
/// `[min(frac, 1 - frac), max(..)]`, area 7 summed over the 11 faces (the cube's 6, split by the
/// chords, plus the cap of area 1).
pub fn webcut_cube(frac: f64) -> Result<TopoFixture, FixtureError> {
    let mut t = CellComplex::new();
    let b = run(&mut t, 1, |t| fixtures::brick(t, Point3::new(0.0, 0.0, 0.0), [1.0; 3]))?;
    run(&mut t, 2, |t| fixtures::webcut_brick(t, &b, frac))?;
    let mut volumes = vec![frac, 1.0 - frac];
    volumes.sort_by(f64::total_cmp);
    Ok(TopoFixture { name: "webcut_cube", complex: t, counts: [12, 20, 11, 2, 1], euler: 3, volumes, area: 7.0 })
}

/// Solid ring torus about `z` (`major > minor > 0`): counts `[1, 2, 1, 1, 1]` (one vertex, the
/// two seam circles, one face), Euler 0, volume `2 pi^2 R r^2`, area `4 pi^2 R r`.
pub fn torus(major: f64, minor: f64) -> Result<TopoFixture, FixtureError> {
    let mut t = CellComplex::new();
    run(&mut t, 1, |t| fixtures::torus(t, major, minor))?;
    Ok(TopoFixture {
        name: "torus",
        complex: t,
        counts: [1, 2, 1, 1, 1],
        euler: 0,
        volumes: vec![2.0 * PI * PI * major * minor * minor],
        area: 4.0 * PI * PI * major * minor,
    })
}

/// Solid cone with base radius `r` at `z = 0` and apex at `(0, 0, h)`: counts `[2, 3, 2, 1, 1]`
/// (apex, base vertex; base circle, generator, degenerate apex pole edge), Euler 2, volume
/// `pi r^2 h / 3`, area `pi r (r + sqrt(r^2 + h^2))`.
pub fn cone(r: f64, h: f64) -> Result<TopoFixture, FixtureError> {
    let mut t = CellComplex::new();
    run(&mut t, 1, |t| fixtures::cone(t, r, h))?;
    Ok(TopoFixture {
        name: "cone",
        complex: t,
        counts: [2, 3, 2, 1, 1],
        euler: 2,
        volumes: vec![PI * r * r * h / 3.0],
        area: PI * r * (r + r.hypot(h)),
    })
}

/// A brick with a box cavity (`Outer` + `Void` shells of one volume): counts `[16, 24, 12, 1, 1]`,
/// Euler 4, volume `prod(size) - prod(void_size)`, area the sum of both boxes' areas.
pub fn brick_with_void(min: [f64; 3], size: [f64; 3], void_min: [f64; 3], void_size: [f64; 3]) -> Result<TopoFixture, FixtureError> {
    let mut t = CellComplex::new();
    let p = |a: [f64; 3]| Point3::new(a[0], a[1], a[2]);
    run(&mut t, 1, |t| fixtures::brick_with_void(t, p(min), size, p(void_min), void_size))?;
    let vol = |s: [f64; 3]| s[0] * s[1] * s[2];
    let area = |s: [f64; 3]| 2.0 * (s[0] * s[1] + s[1] * s[2] + s[0] * s[2]);
    Ok(TopoFixture {
        name: "brick_with_void",
        complex: t,
        counts: [16, 24, 12, 1, 1],
        euler: 4,
        volumes: vec![vol(size) - vol(void_size)],
        area: area(size) + area(void_size),
    })
}

/// Concentric spheres with strictly increasing `radii` (`n` of them): a ball and `n - 1` shells
/// sharing two-sided spherical faces, in one body. Counts `[2n, 3n, n, n, 1]`, Euler `2n`,
/// shell volumes `4/3 pi (r_i^3 - r_{i-1}^3)` (sorted ascending, as the field requires), area
/// `sum 4 pi r_i^2`.
pub fn nested_spheres(radii: &[f64]) -> Result<TopoFixture, FixtureError> {
    let mut t = CellComplex::new();
    run(&mut t, 1, |t| fixtures::nested_spheres(t, radii))?;
    let n = radii.len();
    let cube = |r: f64| 4.0 / 3.0 * PI * r * r * r;
    let mut volumes: Vec<f64> = (0..n).map(|i| cube(radii[i]) - if i == 0 { 0.0 } else { cube(radii[i - 1]) }).collect();
    volumes.sort_by(f64::total_cmp);
    Ok(TopoFixture {
        name: "nested_spheres",
        complex: t,
        counts: [2 * n, 3 * n, n, n, 1],
        euler: 2 * n as i64,
        volumes,
        area: radii.iter().map(|r| 4.0 * PI * r * r).sum(),
    })
}

/// [`tiled_relief_with`] at the W3 recovery-stress setting: `8 x 8` tiles, seed 2, depth 0.9
/// (`tiled_cube(n, 8, 2, 0.9)` of the tet scheme's tests). `n` is raised to a multiple of 8.
pub fn tiled_relief(n: u32) -> crate::surf3::SurfaceFixture {
    tiled_relief_with(n, 8, 2, 0.9)
}

/// A closed triangulated unit cube ([`crate::surf3::tri_cube`]) whose top face (`z = 1`) carries
/// hard relief in every `k x k` tile of its `n x n` grid: tile-interior vertices are pushed down
/// by `depth * (k / n) * |u|`, `u` from a `SplitMix64` seeded with `seed`, drawn in point order;
/// tile borders stay flat, so tiles are independent. `k` is raised to at least 1 and `n` to the
/// next multiple of `k`. The enclosed volume is recomputed from the moved points (divergence
/// theorem), so it is 1 minus the volume of the dents.
pub fn tiled_relief_with(n: u32, k: u32, seed: u64, depth: f64) -> crate::surf3::SurfaceFixture {
    let k = k.max(1);
    let n = n.max(1).div_ceil(k) * k;
    let mut fx = crate::surf3::tri_cube(n);
    let mut rng = crate::surf3::SplitMix64(seed);
    let lim = f64::from(k) / f64::from(n);
    for p in &mut fx.points {
        if p[2] == 1.0 && p[0] > 0.0 && p[0] < 1.0 && p[1] > 0.0 && p[1] < 1.0 {
            let (ix, iy) = ((p[0] * f64::from(n)).round() as u32, (p[1] * f64::from(n)).round() as u32);
            if ix % k != 0 && iy % k != 0 {
                p[2] = 1.0 - depth * lim * rng.unit().abs();
            }
        }
    }
    fx.name = "tiled_relief";
    let tris = fx.oriented_tris(0);
    fx.volumes[0].enclosed_volume = crate::surf3::polyhedron_volume(&fx.points, &tris);
    fx
}

/// A model with its topology.
#[derive(Clone, Debug)]
pub struct ModelFixture {
    /// Fixture name.
    pub name: &'static str,
    /// The topology.
    pub complex: CellComplex,
    /// The model tables.
    pub model: Model,
    /// Number of flattened instance paths (`0` if no instancing).
    pub flat_paths: usize,
    /// Number of flattened `(path, volume)` entries.
    pub flat_entries: usize,
    /// Number of faces that belong to a deck (mirror/translation/rotation) boundary.
    pub deck_faces: usize,
    /// Exact total volume of the base topology.
    pub volume: f64,
}

/// Put every boundary face that has no boundary record on one response boundary named
/// `outer-<label>`, and color those without a color with a fresh face color `label`.
pub fn finish_boundaries(m: &mut Model, t: &dyn TopologyView, label: u32) -> Result<(), ModelError> {
    let free: Vec<EntityId> = t.boundary_faces().filter(|f| m.face_boundary(*f).is_none()).collect();
    if free.is_empty() {
        return Ok(());
    }
    let b = m.add_boundary(&format!("outer-{label}"), BoundaryKind::Response)?;
    m.assign_response(b, &free)?;
    let c = m.add_color(label, &format!("bc-{label}"), Domain::Face)?;
    let uncolored: Vec<EntityId> = free.into_iter().filter(|f| m.face_color(*f).is_none()).collect();
    m.color_faces(c, &uncolored)
}

/// A 3x3 pin lattice stub: a pin of two stacked bricks (fuel `0.4 x 0.4 x 1`, clad on top), a
/// prototype of the two volumes, a Cartesian `3 x 3 x 1` lattice with pitch 1.26 and one
/// instance of the lattice at the origin. Flattening gives 9 paths and 18 entries.
pub fn pin_lattice_stub() -> Result<ModelFixture, BuildError> {
    let mut t = CellComplex::new();
    let fuel_v = run(&mut t, 1, |t| fixtures::brick(t, Point3::new(0.0, 0.0, 0.0), [0.4, 0.4, 1.0]))?;
    let clad_v = run(&mut t, 2, |t| fixtures::brick(t, Point3::new(0.0, 0.0, 1.0), [0.4, 0.4, 1.0]))?;
    let mut m = Model::new();
    let fuel = m.add_color(1, "fuel", Domain::Volume)?;
    let clad = m.add_color(2, "clad", Domain::Volume)?;
    m.color_volumes(fuel, &[fuel_v.volume])?;
    m.color_volumes(clad, &[clad_v.volume])?;
    finish_boundaries(&mut m, &t, 7)?;
    let pin = m.add_prototype(&[clad_v.volume, fuel_v.volume])?;
    let lat = m.add_lattice(Lattice::new(
        Layout::Cartesian { n: [3, 3, 1], pitch: Vector3::new(1.26, 1.26, 0.0) },
        Transform::IDENTITY,
        Fill::Prototype(pin),
        BTreeMap::new(),
    ))?;
    m.add_instance(InstanceRow::new(Fill::Lattice(lat), Transform::IDENTITY))?;
    Ok(ModelFixture {
        name: "pin_lattice_stub",
        complex: t,
        model: m,
        flat_paths: 9,
        flat_entries: 18,
        deck_faces: 0,
        volume: 2.0 * 0.4 * 0.4,
    })
}

/// A mirror-cut chamber: the unit cube is webcut at `z = 1/2`, the upper half discarded, and
/// the cut recorded in the model as a mirror symmetry with plane `z = 1/2` (keep the negative
/// side). The cap is the deck face (self-paired), colored with a face color. Remaining volume
/// 1/2; 1 deck face.
pub fn mirror_chamber() -> Result<ModelFixture, BuildError> {
    let mut t = CellComplex::new();
    let b = run(&mut t, 1, |t| fixtures::brick(t, Point3::new(0.0, 0.0, 0.0), [1.0; 3]))?;
    let mut m = Model::new();
    let mat = m.add_color(1, "mat", Domain::Volume)?;
    m.color_volumes(mat, &[b.volume])?;
    finish_boundaries(&mut m, &t, 7)?;
    let cap_color = m.add_color(9, "cap", Domain::Face)?;
    run(&mut t, 2, |t| {
        let w = fixtures::webcut_brick(t, &b, 0.5)?;
        t.kill_cascade(w.volumes[1])?;
        Ok(())
    })?;
    let plane = Plane::new(Vector3::new(0.0, 0.0, 1.0), 0.5)?;
    let plan = plan_cut(&CutSpec::new(Deck::Mirror { plane }, Keep::Negative, Point3::new(0.0, 0.0, 0.5)))?;
    m.apply_cut(&plan, &t.lineage().cut_outcome(OpId(2)), Some(cap_color), &t)?;
    let deck_faces = m.deck_faces().count();
    Ok(ModelFixture { name: "mirror_chamber", complex: t, model: m, flat_paths: 0, flat_entries: 0, deck_faces, volume: 0.5 })
}

/// Validate a model fixture with the default tolerance; `Ok` when there is no error-level issue.
pub fn model_errors(f: &ModelFixture) -> Vec<String> {
    let r = sm_model_api::validate(&f.model, &f.complex, Tolerance::default());
    r.errors().map(|i| format!("{:?}: {}", i.code, i.detail)).collect()
}

/// All topology fixtures with default parameters.
pub fn all_topo_fixtures() -> Result<Vec<TopoFixture>, FixtureError> {
    Ok(vec![
        cube()?,
        brick([-1.0, 2.0, 0.5], [2.0, 3.0, 4.0])?,
        cylinder(1.0, 2.0)?,
        sphere(1.5)?,
        merged_bricks()?,
        webcut_cube(0.25)?,
        torus(5.0, 1.0)?,
        cone(2.0, 3.0)?,
        brick_with_void([0.0; 3], [10.0; 3], [4.0; 3], [2.0; 3])?,
        nested_spheres(&[1.0, 2.0, 3.0])?,
    ])
}
