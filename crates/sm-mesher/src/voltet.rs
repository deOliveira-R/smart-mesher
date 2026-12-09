//! `mesh.preserve_volume method: "radial"` (W5-TR-VOLTET, ruling OR-f): volume-matched meshes of
//! coaxial cylinders and concentric spheres for any cell shape (tet, hex, ...).
//!
//! Closed form, no iteration. Let shell `k` be the closed mesh surface of one model cylinder (its
//! lateral nodes plus two planar caps normal to the axis) or sphere. By the divergence theorem with
//! the field `(0,0,z)` the enclosed volume depends only on the shell's boundary nodes (a planar cap
//! holds the area of its boundary polygon whatever its interior nodes do). Scaling every shell node
//! radially about the axis by `f` scales that volume by exactly `f^2` (`f^3` for a sphere about its
//! centre). So `f_k = sqrt(T_k / C_k)` with `C_k` the mesh volume inside the shell and `T_k` the
//! model volume from `TopologyView::volume_moments`. Nodes strictly between shells follow a
//! monotone piecewise-linear radial map through `(rho_k, f_k rho_k)` that tapers to the identity at
//! the nearest fixed node outside the outermost shell; the map moves no volume of any shell, it only
//! spreads the shift over the neighbouring cells. The guard of the op refuses any inverted cell, and
//! a final check reads the cumulative volumes back from the moved mesh.

use std::collections::BTreeMap;

use serde::Serialize;
use sm_core::{EntityId, EntityKind, Point3, Vector3};
use sm_geom_api::SurfaceDef;
use sm_mesh_api::{CellIx, MeshDim, MeshEntityKind, MeshRead, VertexIx, cell_volume_centroid};
use sm_op_api::OpError;
use sm_topo_api::{Carrier, TopologyView};

/// Relative tolerance for "two faces lie on the same cylinder or sphere".
const SAME: f64 = 1e-7;
/// A shell with `|f - 1|` at or below this is left untouched (no node written).
const SKIP: f64 = 1e-12;
/// Relative tolerance of the read-back of the cumulative volumes.
const READBACK: f64 = 1e-11;
/// A shell node farther than this fraction from the model radius is a misclassified node.
const NEAR: f64 = 0.1;

fn bad(msg: impl Into<String>) -> OpError {
    OpError::Invalid(format!("mesh.preserve_volume: {}", msg.into()))
}

/// Cylinder (axis line) or sphere (centre).
#[derive(Clone, Copy)]
enum Form {
    Cylinder { origin: Point3, axis: Vector3 },
    Sphere { centre: Point3 },
}

/// One shell: the faces of one model cylinder or sphere.
struct Shell {
    faces: Vec<EntityId>,
    radius: f64,
    /// Nodes on the faces, their edges and the end vertices of those edges.
    nodes: Vec<usize>,
    rho_lo: f64,
    rho_hi: f64,
}

/// What one shell did (or would do), for the report.
#[derive(Debug, Clone, Serialize)]
pub struct RadialShellReport {
    /// The faces of the shell, ascending.
    pub faces: Vec<EntityId>,
    /// Model radius.
    pub radius: f64,
    /// Nodes of the shell (faces, their edges and end vertices).
    pub nodes: usize,
    /// Mesh volume inside the shell before the move (compensated sum in cell order).
    pub mesh_volume: f64,
    /// Model volume inside the shell (`TopologyView::volume_moments`).
    pub model_volume: f64,
    /// The radial scale `f` (`sqrt` of the volume ratio for a cylinder, cube root for a sphere).
    pub scale: f64,
    /// `f - 1`.
    pub shift_rel: f64,
    /// `|f - 1|` is at most 1e-12: the shell is left untouched.
    pub skipped: bool,
}

/// Report of `mesh.preserve_volume method: "radial"`.
#[derive(Debug, Clone, Serialize)]
pub struct RadialReport {
    /// Always `"radial"`.
    pub method: &'static str,
    /// One row per shell, by ascending radius.
    pub shells: Vec<RadialShellReport>,
    /// Number of shells left untouched.
    pub skipped_shells: usize,
    /// Free and in-plane nodes moved by the interior map.
    pub interior_moved: usize,
    /// All nodes moved (shell nodes plus interior).
    pub moved: usize,
    /// Radius where the interior map returns to the identity, if a map was built.
    pub taper_radius: Option<f64>,
}

/// Dry run of the radial match: the report the op would produce, with no change to the mesh.
pub fn radial_report(m: &dyn MeshRead, t: &dyn TopologyView, faces: &[EntityId]) -> Result<RadialReport, OpError> {
    plan_radial(m, t, faces).map(|p| p.summary)
}

/// The volumes inside a shell (model entities) and their model volume, for the read-back.
pub(crate) struct Check {
    pub(crate) regions: Vec<EntityId>,
    pub(crate) target: f64,
}

/// The planned moves, the report text and the read-back checks.
pub(crate) struct Plan {
    pub(crate) summary: RadialReport,
    pub(crate) moves: Vec<(usize, Point3)>,
    pub(crate) report: String,
    pub(crate) checks: Vec<Check>,
}

/// Neumaier compensated sum in the order given (as `mesh.volume_check`).
fn neumaier<I: IntoIterator<Item = f64>>(it: I) -> f64 {
    let (mut s, mut c) = (0.0f64, 0.0f64);
    for x in it {
        let t = s + x;
        c += if s.abs() >= x.abs() { (s - t) + x } else { (x - t) + s };
        s = t;
    }
    s + c
}

fn kind_name(d: &SurfaceDef) -> &'static str {
    match d {
        SurfaceDef::Plane(_) => "plane",
        SurfaceDef::Cylinder(_) => "cylinder",
        SurfaceDef::Cone(_) => "cone",
        SurfaceDef::Sphere(_) => "sphere",
        SurfaceDef::Torus(_) => "torus",
        SurfaceDef::Nurbs(_) => "B-spline",
        SurfaceDef::Implicit(_) => "implicit quadric",
        SurfaceDef::EllipticCylinder(_) => "elliptic cylinder",
        SurfaceDef::EllipticCone(_) => "elliptic cone",
        _ => "unknown",
    }
}

/// Form and radius of the surface under face `f`; typed refusal for every other surface kind.
fn face_form(t: &dyn TopologyView, f: EntityId) -> Result<(Form, f64), OpError> {
    if !t.is_alive(f) || f.kind() != EntityKind::TopoFace {
        return Err(bad(format!("{f} is not a live face")));
    }
    let sc = match t.carrier(f) {
        Carrier::Surface(sc) => Some(*sc),
        _ => t.composite_surface(f),
    };
    let Some(def) = sc.and_then(|sc| t.shapes().surface_def(sc.surface)) else {
        return Err(bad(format!("face {f} has no single analytic surface (radial supports cylinders and spheres)")));
    };
    match def {
        SurfaceDef::Cylinder(c) => Ok((Form::Cylinder { origin: c.frame.origin, axis: c.frame.z }, c.radius)),
        SurfaceDef::Sphere(s) => Ok((Form::Sphere { centre: s.frame.origin }, s.radius)),
        d => Err(bad(format!(
            "face {f} lies on a {} surface; method radial supports coaxial cylinders and concentric spheres only",
            kind_name(d)
        ))),
    }
}

fn same_form(a: &Form, b: &Form, r: f64) -> bool {
    match (a, b) {
        (Form::Cylinder { origin: oa, axis: xa }, Form::Cylinder { origin: ob, axis: xb }) => {
            let d = *oa - *ob;
            xa.cross(*xb).norm() <= SAME && (d - *xb * d.dot(*xb)).norm() <= SAME * r
        }
        (Form::Sphere { centre: a }, Form::Sphere { centre: b }) => (*a - *b).norm() <= SAME * r,
        _ => false,
    }
}

/// Distance of `p` from the axis (cylinder) or the centre (sphere), and the radial vector.
fn radial(form: &Form, p: Point3) -> (f64, Vector3) {
    match form {
        Form::Cylinder { origin, axis } => {
            let d = p - *origin;
            let r = d - *axis * d.dot(*axis);
            (r.norm(), r)
        }
        Form::Sphere { centre } => {
            let d = p - *centre;
            (d.norm(), d)
        }
    }
}

/// Piecewise-linear monotone map through `knots` (ascending `x`, ascending `y`).
fn map_rho(knots: &[(f64, f64)], rho: f64) -> f64 {
    let i = knots.partition_point(|k| k.0 <= rho);
    if i == 0 {
        return rho;
    }
    if i >= knots.len() {
        return rho;
    }
    let (a, b) = (knots[i - 1], knots[i]);
    a.1 + (rho - a.0) * ((b.1 - a.1) / (b.0 - a.0))
}

/// Plan the radial volume match for the `faces` (every face of every cylinder or sphere to match).
pub(crate) fn plan_radial(m: &dyn MeshRead, t: &dyn TopologyView, faces: &[EntityId]) -> Result<Plan, OpError> {
    if m.dim() != MeshDim::Three {
        return Err(bad("method radial needs a volume mesh (tet, hex, ...); a surface mesh has no volume to match"));
    }
    let mut ids: Vec<EntityId> = faces.to_vec();
    ids.sort();
    ids.dedup();

    // Group the faces into shells; all must share one axis line or one centre.
    let mut form: Option<Form> = None;
    let mut groups: Vec<(f64, Vec<EntityId>)> = Vec::new();
    for &f in &ids {
        let (fm, r) = face_form(t, f)?;
        match &form {
            None => form = Some(fm),
            Some(g) if same_form(g, &fm, r) => {}
            Some(_) => return Err(bad(format!("face {f} is not coaxial (or concentric) with the first selected face"))),
        }
        match groups.iter_mut().find(|g| (g.0 - r).abs() <= SAME * r) {
            Some(g) => g.1.push(f),
            None => groups.push((r, vec![f])),
        }
    }
    let Some(form) = form else { return Err(bad("give at least one face")) };
    groups.sort_by(|a, b| a.0.total_cmp(&b.0));
    let is_cyl = matches!(form, Form::Cylinder { .. });

    // Mesh vertices by the model entity they are classified on.
    let nv = m.count(MeshEntityKind::Vertex);
    let mut on: BTreeMap<EntityId, Vec<usize>> = BTreeMap::new();
    for v in 0..nv {
        on.entry(m.vertex_class(VertexIx::new(v)).entity).or_default().push(v);
    }
    let nodes_of = |id: EntityId| on.get(&id).map_or(&[][..], Vec::as_slice);

    let mut owner: BTreeMap<usize, usize> = BTreeMap::new();
    let mut shells: Vec<Shell> = Vec::new();
    for (k, (radius, fs)) in groups.iter().enumerate() {
        let mut ents: Vec<EntityId> = Vec::new();
        for &f in fs {
            ents.push(f);
            for &e in t.face_edges(f) {
                ents.push(e);
                ents.extend(t.boundary(e).iter().filter(|i| i.cell.kind() == EntityKind::TopoVertex).map(|i| i.cell));
            }
        }
        let mut nodes: Vec<usize> = ents.iter().flat_map(|&e| nodes_of(e).iter().copied()).collect();
        nodes.sort_unstable();
        nodes.dedup();
        if nodes.is_empty() {
            return Err(bad(format!("faces {fs:?} carry no mesh node; mesh the volumes first")));
        }
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for &v in &nodes {
            if let Some(&o) = owner.get(&v) {
                return Err(bad(format!("node {v} belongs to two shells ({o} and {k}); the shells touch")));
            }
            owner.insert(v, k);
            let (rho, _) = radial(&form, m.point(v));
            if (rho - radius).abs() > NEAR * radius {
                return Err(bad(format!("node {v} of faces {fs:?} is at distance {rho} from the axis, not near the radius {radius}")));
            }
            lo = lo.min(rho);
            hi = hi.max(rho);
        }
        shells.push(Shell { faces: fs.clone(), radius: *radius, nodes, rho_lo: lo, rho_hi: hi });
    }
    for w in shells.windows(2) {
        if w[0].rho_hi >= w[1].rho_lo {
            return Err(bad("the node radii of two shells overlap; the shells are not nested"));
        }
    }

    // Regions: mesh volume, and the largest centroid radius (to tell which side of a shell).
    let mut regions: BTreeMap<EntityId, (Vec<f64>, f64)> = BTreeMap::new();
    for c in 0..m.count(MeshEntityKind::Cell) {
        let ci = CellIx::new(c);
        if !m.cell_active(ci) {
            continue;
        }
        let (v, ctr) = cell_volume_centroid(m, ci);
        let ent = m.classification(MeshEntityKind::Cell, c as u32).entity;
        if ent.kind() != EntityKind::TopoVolume {
            return Err(bad(format!("cell {c} is classified on {ent}, not a model volume")));
        }
        let e = regions.entry(ent).or_insert((Vec::new(), 0.0));
        e.0.push(v);
        e.1 = e.1.max(radial(&form, ctr).0);
    }

    let mut scales = Vec::with_capacity(shells.len());
    let mut srep: Vec<RadialShellReport> = Vec::with_capacity(shells.len());
    let mut checks = Vec::with_capacity(shells.len());
    for sh in &shells {
        let inside: Vec<EntityId> = regions.iter().filter(|(_, r)| r.1 <= sh.rho_hi * (1.0 + 1e-9)).map(|(e, _)| *e).collect();
        if inside.is_empty() {
            return Err(bad(format!("no mesh region lies inside the shell of faces {:?}", sh.faces)));
        }
        let c = neumaier(inside.iter().flat_map(|e| regions[e].0.iter().copied()));
        let mut parts = Vec::with_capacity(inside.len());
        for e in &inside {
            let mo = t.volume_moments(*e).map_err(|x| bad(format!("model volume of {e}: {x}")))?;
            parts.push(mo.volume);
        }
        let target = neumaier(parts);
        if !(c > 0.0 && target > 0.0) {
            return Err(bad(format!("shell of faces {:?}: mesh volume {c} or model volume {target} is not positive", sh.faces)));
        }
        let f = if is_cyl { (target / c).sqrt() } else { sm_fmath::FMath::fm_cbrt(target / c) };
        let skipped = (f - 1.0).abs() <= SKIP;
        srep.push(RadialShellReport {
            faces: sh.faces.clone(),
            radius: sh.radius,
            nodes: sh.nodes.len(),
            mesh_volume: c,
            model_volume: target,
            scale: f,
            shift_rel: f - 1.0,
            skipped,
        });
        scales.push((f, skipped));
        checks.push(Check { regions: inside, target });
    }

    let skipped_shells = scales.iter().filter(|s| s.1).count();
    let mut report = RadialReport { method: "radial", shells: srep, skipped_shells, interior_moved: 0, moved: 0, taper_radius: None };
    if skipped_shells == shells.len() {
        let text = serde_json::to_string(&report).unwrap_or_default();
        return Ok(Plan { summary: report, moves: Vec::new(), report: text, checks });
    }

    // Interior map. Free nodes (classified on a volume) and, for cylinders, nodes on planar faces
    // normal to the axis move radially; every other node outside the shells is fixed and caps the
    // map where the first one lies beyond the outermost shell.
    let rho_top = shells.last().map_or(0.0, |s| s.rho_hi);
    let mut plane_ok: BTreeMap<EntityId, bool> = BTreeMap::new();
    let mut movable = |ent: EntityId| -> bool {
        match ent.kind() {
            EntityKind::TopoVolume => true,
            EntityKind::TopoFace => match form {
                Form::Cylinder { axis, .. } => *plane_ok
                    .entry(ent)
                    .or_insert_with(|| matches!(t.face_plane(ent, t.tolerance().linear), Ok(Some((n, _))) if n.cross(axis).norm() <= 1e-9)),
                Form::Sphere { .. } => false,
            },
            _ => false,
        }
    };
    let mut taper = f64::INFINITY;
    let mut free: Vec<(usize, f64)> = Vec::new();
    for v in 0..nv {
        if owner.contains_key(&v) {
            continue;
        }
        let (rho, _) = radial(&form, m.point(v));
        if movable(m.vertex_class(VertexIx::new(v)).entity) {
            free.push((v, rho));
        } else if rho > rho_top * (1.0 + 1e-9) {
            taper = taper.min(rho);
        }
    }
    if !taper.is_finite() {
        taper = 2.0 * rho_top;
    }
    let mut knots: Vec<(f64, f64)> = vec![(0.0, 0.0)];
    for (sh, (f, skip)) in shells.iter().zip(&scales) {
        // A skipped shell keeps its place exactly: no interior remap writes through it.
        knots.push((sh.rho_hi, if *skip { sh.rho_hi } else { f * sh.rho_hi }));
    }
    knots.push((taper, taper));
    if knots.windows(2).any(|w| w[1].0 <= w[0].0 || w[1].1 <= w[0].1) {
        return Err(bad("the radial map through the shells is not monotone; the shells are too close to a fixed node"));
    }

    let mut moves: Vec<(usize, Point3)> = Vec::new();
    for (sh, (f, skip)) in shells.iter().zip(&scales) {
        if *skip {
            continue;
        }
        for &v in &sh.nodes {
            let p = m.point(v);
            let (_, r) = radial(&form, p);
            moves.push((v, p + r * (f - 1.0)));
        }
    }
    let shell_moves = moves.len();
    for (v, rho) in free {
        if rho <= 0.0 || rho >= taper {
            continue;
        }
        let p = m.point(v);
        let s = map_rho(&knots, rho) / rho;
        if s != 1.0 {
            let (_, r) = radial(&form, p);
            moves.push((v, p + r * (s - 1.0)));
        }
    }
    moves.sort_by_key(|x| x.0);
    report.interior_moved = moves.len() - shell_moves;
    report.moved = moves.len();
    report.taper_radius = Some(taper);
    let text = serde_json::to_string(&report).unwrap_or_default();
    Ok(Plan { summary: report, moves, report: text, checks })
}

/// Read the cumulative volumes back from the moved mesh: the worst relative error against the model.
pub(crate) fn readback(m: &dyn MeshRead, checks: &[Check]) -> f64 {
    let mut by: BTreeMap<EntityId, Vec<f64>> = BTreeMap::new();
    for c in 0..m.count(MeshEntityKind::Cell) {
        let ci = CellIx::new(c);
        if m.cell_active(ci) {
            by.entry(m.classification(MeshEntityKind::Cell, c as u32).entity).or_default().push(cell_volume_centroid(m, ci).0);
        }
    }
    let mut worst = 0.0f64;
    for ck in checks {
        let v = neumaier(ck.regions.iter().flat_map(|e| by.get(e).into_iter().flatten().copied()));
        worst = worst.max(((v - ck.target) / ck.target).abs());
    }
    worst
}

/// Tolerance of the read-back; above it the closed form did not hold and the op refuses.
pub(crate) const fn readback_tol() -> f64 {
    READBACK
}
