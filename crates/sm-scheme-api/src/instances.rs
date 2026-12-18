//! Volume copy classes (instancing; ruling F11 item 3, variant A', `docs/design/w6/instancing.md`
//! section 4).
//!
//! **The class.** Two volumes are in one *weak class* when one is the other translated and the
//! plan treats them alike: the same scheme and parameters on the volume, the same scheme,
//! parameters, corner layout, roles and kind of writer on every boundary face and edge (with the
//! entity ids of the parameters mapped through the correspondence), and the same planned interval
//! count on every boundary edge. It is a *strong class* when, in addition, the size field sampled
//! over every face whose scheme reads it is equal to a relative tolerance (default
//! [`DEFAULT_FIELD_TOL`], zero: bit-equal): the generators of those faces read the field, so equal faces under an
//! equal field are the same mesh up to translation, which is what makes a copy equal a fresh
//! generation.
//!
//! **What is not a member.** A volume with a free face on a curved surface that a generator reads
//! the field on (the triangle mesher is translation-invariant on planar faces only, W6-5), a
//! tetrahedral volume, a volume with embedded edges or in a group, and a volume the generation
//! rejected as a copy before. They are counted in [`InstanceStats`], never copied.
//!
//! **Where it runs.** After the interval solve and before scheduling (`Planner::apply_instances`):
//! the adding of the class equalities changes no count, because the minimiser is unique and the
//! class already satisfies them. A member volume becomes a `copy` row of its root, its free boundary
//! faces and their edges copies of the root's (the existing face and edge classes), and the volume
//! job copies the root's volume patch and the children it claims ([`crate::copy::copy_volume_patches`]).

use crate::error::{Result, SchemeError};
use crate::geom;
use crate::problem::{MeshingProblem, Role, Selection, TargetPlan};
use crate::scheme::MeshInput;
use crate::sizing::SizeField;
use crate::target::Target;
use crate::vertex::FaceLayout;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sm_core::{EntityId, Point3, Transform, Vector3};
use sm_topo_api::TopologyView;
use std::collections::{BTreeMap, BTreeSet};

/// Default relative tolerance of the size-field equality of a strong class: **zero**, the sampled
/// values must be bit-equal. Measured (5x5 lattice, wedge route, thickness field): the field of
/// two congruent faces differs by about 2e-15 relative (the sample point is translated, so it
/// rounds differently), and with a tolerance of 1e-12 the fresh meshes of 15 of 22 members are not
/// the translated root (the triangle mesher decides on that noise); with zero tolerance the classes
/// that remain are copied equal. A tolerance above zero is an option for measurements.
pub const DEFAULT_FIELD_TOL: f64 = 0.0;

/// Relative tolerance of the numeric comparison of plan rows (layouts, parameters).
const ROW_TOL: f64 = 1e-9;

/// Samples per direction of the field grid over a face's bounding box.
const GRID: usize = 6;

/// Whether and how volumes are copied.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum InstanceMode {
    /// No volume copy (the default): the plan and the mesh are exactly what they were.
    #[default]
    Off,
    /// Detect strong volume classes after the solve and mesh each class from its root.
    Detect,
    /// Impose equal counts by shape (ruling F11 item 5, U1). Deferred: planning with it is a
    /// typed error, never a silent `Off`.
    ImposeByShape,
}

/// One member of a detected class.
#[derive(Clone, Debug)]
pub(crate) struct Member {
    pub volume: EntityId,
    pub from_root: Transform,
    pub maps: crate::copy::VolumeMaps,
}

/// A detected class: a root and its members (ascending).
#[derive(Clone, Debug)]
pub(crate) struct Detected {
    pub root: EntityId,
    pub members: Vec<Member>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// What the detector saw (all counts are volumes unless stated).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct InstanceStats {
    /// Volumes the plan has.
    pub volumes: usize,
    /// Volumes that may be members (not excluded below).
    pub candidates: usize,
    /// Excluded: a free face the generator reads the field on lies on a curved surface.
    pub excluded_curved: usize,
    /// Excluded: tetrahedral (the field is read inside the volume).
    pub excluded_tet: usize,
    /// Excluded: embedded edges, a degenerate edge, a group member or a decomposition piece.
    pub excluded_other: usize,
    /// Excluded: rejected as a copy by an earlier generation attempt (the class was split).
    pub excluded_rejected: usize,
    /// Excluded: touched by a set copy (face-sets design 4.3): the volume has a source or target
    /// face of one, or a face of the class a target is the root of. Absent from the serialized
    /// stats when zero.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub excluded_face_sets: usize,
    /// Classes of shape, scheme and planned counts (weak classes), among the candidates.
    pub weak_classes: usize,
    /// Classes that also have an equal size field (strong classes), among the candidates.
    pub strong_classes: usize,
    /// Strong classes with at least two volumes: the ones that are copied.
    pub copied_classes: usize,
    /// Volumes meshed by copy (members that are not roots).
    pub copied_volumes: usize,
}

/// The result of detection.
pub(crate) struct Detection {
    pub classes: Vec<Detected>,
    pub stats: InstanceStats,
}

/// Everything the detector reads. Nothing here is written.
pub(crate) struct Facts<'a> {
    pub input: &'a MeshInput<'a>,
    pub plans: &'a BTreeMap<Target, TargetPlan>,
    pub problem: &'a MeshingProblem,
    pub intervals: &'a [(EntityId, u32)],
    pub layouts: &'a [FaceLayout],
    pub field: Option<&'a dyn SizeField>,
    pub tol: f64,
    pub field_tol: f64,
    /// Volumes a generation attempt refused to copy.
    pub rejected: &'a BTreeSet<EntityId>,
    /// Volumes touched by a set copy, which are never copied or copied from.
    pub face_sets: &'a BTreeSet<EntityId>,
}

/// How a boundary entity is written, for the equality of plan rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Writer {
    /// By its own job.
    Own,
    /// By the volume itself (claimed).
    ThisVolume,
    /// By another volume's job (claimed): that volume's class decides.
    OtherVolume,
    /// A copy member (face and edge classes).
    Copy,
}

fn writer_of(tp: &TargetPlan, volume: Target) -> Writer {
    match tp.selection {
        Selection::Claimed { by } if by == volume => Writer::ThisVolume,
        Selection::Claimed { .. } => Writer::OtherVolume,
        Selection::Copy { .. } => Writer::Copy,
        _ => Writer::Own,
    }
}

/// `v` with every string that is a key of `map` replaced by its value.
fn mapped(v: &Value, map: &BTreeMap<String, String>) -> Value {
    match v {
        Value::String(s) => Value::String(map.get(s).cloned().unwrap_or_else(|| s.clone())),
        Value::Array(a) => Value::Array(a.iter().map(|x| mapped(x, map)).collect()),
        Value::Object(o) => {
            Value::Object(o.iter().map(|(k, x)| (map.get(k).cloned().unwrap_or_else(|| k.clone()), mapped(x, map))).collect())
        }
        other => other.clone(),
    }
}

/// `v` with every `TopoVolume#..` string that is not in `own` replaced by `*`.
fn other_volumes(v: &Value, own: &[String]) -> Value {
    match v {
        Value::String(s) if s.starts_with("TopoVolume#") && !own.contains(s) => Value::String("*".into()),
        Value::Array(a) => Value::Array(a.iter().map(|x| other_volumes(x, own)).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), other_volumes(x, own))).collect()),
        other => other.clone(),
    }
}

/// Equality of two JSON values, numbers to a relative tolerance.
fn json_close(a: &Value, b: &Value, tol: f64) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) => (x - y).abs() <= tol * x.abs().max(y.abs()).max(1.0),
            _ => x == y,
        },
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| json_close(p, q, tol)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, p)| y.get(k).is_some_and(|q| json_close(p, q, tol)))
        }
        _ => a == b,
    }
}

fn js<T: Serialize>(x: &T) -> Value {
    serde_json::to_value(x).unwrap_or(Value::Null)
}

/// The integer invariants of a volume (the bucket of the pairwise test): scheme, counts, the sorted
/// planned edge counts, and the sorted `(scheme, writer)` of the boundary faces.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Shape {
    scheme: String,
    faces: usize,
    edges: usize,
    counts: Vec<u32>,
    face_rows: Vec<(String, u8)>,
    /// The extents of the vertices' bounding box in 1e-4 units: translation-invariant, and it
    /// keeps volumes of different shape out of one bucket (a split at a rounding edge only makes
    /// two classes of one, never merges).
    extent: [i64; 3],
}

struct Vol {
    id: EntityId,
    faces: Vec<EntityId>,
    edges: Vec<EntityId>,
    /// The minimum corner of the vertices: translates with the volume.
    anchor: Point3,
    shape: Shape,
}

fn counts_of(intervals: &[(EntityId, u32)], e: EntityId) -> Option<u32> {
    intervals.binary_search_by(|p| p.0.cmp(&e)).ok().map(|i| intervals[i].1)
}

/// The volumes' classes. See the module docs.
pub(crate) fn detect(f: &Facts<'_>) -> Result<Detection> {
    let topo = f.input.topo;
    let mut stats = InstanceStats::default();
    let layouts: BTreeMap<EntityId, &FaceLayout> = f.layouts.iter().map(|l| (l.face, l)).collect();
    let roles: BTreeMap<Target, Vec<Role>> = {
        let mut m: BTreeMap<Target, Vec<Role>> = BTreeMap::new();
        for r in &f.problem.roles {
            m.entry(r.item.0).or_default().push(r.item.1);
        }
        m
    };
    let mut vols: Vec<Vol> = Vec::new();
    for (t, tp) in f.plans {
        let Target::Volume(v) = *t else { continue };
        stats.volumes += 1;
        if !matches!(
            tp.selection,
            Selection::Intent { .. } | Selection::Registry { .. } | Selection::Auto { .. } | Selection::Imposed { .. }
        ) {
            stats.excluded_other += 1;
            continue;
        }
        if v.kind() != sm_core::EntityKind::TopoVolume || !f.input.embedded_edges(v).is_empty() {
            stats.excluded_other += 1;
            continue;
        }
        if f.rejected.contains(&v) {
            stats.excluded_rejected += 1;
            continue;
        }
        if f.face_sets.contains(&v) {
            stats.excluded_face_sets += 1;
            continue;
        }
        if tp.caps.contains(crate::Caps::TET) && !tp.caps.intersects(crate::Caps::HEX | crate::Caps::WEDGE) {
            stats.excluded_tet += 1;
            continue;
        }
        let faces = f.input.piece_faces(*t)?;
        let mut edges: Vec<EntityId> = faces.iter().flat_map(|&g| f.input.face_edges(g)).collect();
        edges.sort_unstable();
        edges.dedup();
        if edges.iter().any(|&e| topo.flags(e).contains(sm_topo_api::CellFlags::DEGENERATE)) {
            stats.excluded_other += 1;
            continue;
        }
        // Free faces whose generator reads the field must be planar.
        let mut curved = false;
        let mut face_rows: Vec<(String, u8)> = Vec::with_capacity(faces.len());
        let mut bad = false;
        for &g in &faces {
            let Some(fp) = f.plans.get(&Target::Surface(g)) else {
                bad = true;
                break;
            };
            let w = writer_of(fp, *t);
            if w == Writer::Own && reads_field(fp) && !matches!(topo.face_plane(g, topo.tolerance_of(g).max(f.tol)), Ok(Some(_))) {
                curved = true;
            }
            face_rows.push((fp.scheme.as_str().to_owned(), w as u8));
        }
        if bad {
            stats.excluded_other += 1;
            continue;
        }
        if curved {
            stats.excluded_curved += 1;
            continue;
        }
        face_rows.sort();
        let mut counts: Vec<u32> = Vec::with_capacity(edges.len());
        for &e in &edges {
            counts.push(counts_of(f.intervals, e).ok_or_else(|| SchemeError::Input(format!("edge {e} has no solved count")))?);
        }
        counts.sort_unstable();
        let mut anchor = Point3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut top = Point3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for e in &edges {
            if let Some((a, b)) = sm_topo_api::TopologyViewExt::edge_ends(topo, *e) {
                for p in [geom::vertex_point(topo, a)?, geom::vertex_point(topo, b)?] {
                    anchor = Point3::new(anchor.x.min(p.x), anchor.y.min(p.y), anchor.z.min(p.z));
                    top = Point3::new(top.x.max(p.x), top.y.max(p.y), top.z.max(p.z));
                }
            }
        }
        let ext = |a: f64, b: f64| ((b - a) * 1e4).round() as i64;
        let extent = [ext(anchor.x, top.x), ext(anchor.y, top.y), ext(anchor.z, top.z)];
        let shape = Shape { scheme: tp.scheme.as_str().to_owned(), faces: faces.len(), edges: edges.len(), counts, face_rows, extent };
        vols.push(Vol { id: v, faces, edges, anchor, shape });
    }
    stats.candidates = vols.len();

    // Buckets by the integer invariants, then the pairwise test against the roots found so far.
    let mut buckets: BTreeMap<&Shape, Vec<usize>> = BTreeMap::new();
    for (i, v) in vols.iter().enumerate() {
        buckets.entry(&v.shape).or_default().push(i);
    }
    let mut classes: Vec<Detected> = Vec::new();
    let mut weak_roots = 0usize;
    // A weak class: its root and the strong classes inside it (root, members, root's field samples).
    type Strong = (usize, Vec<Member>, Vec<(Point3, f64)>);
    for ixs in buckets.values() {
        let mut weak: Vec<(usize, Vec<Strong>)> = Vec::new();
        for &i in ixs {
            // The first weak class this volume is congruent to (one congruence test per weak root).
            let mut found: Option<(usize, crate::copy::VolumeMaps)> = None;
            for (w, (r, _)) in weak.iter().enumerate() {
                if let Some((_, maps)) = congruent(f, &vols[*r], &vols[i], &layouts, &roles)? {
                    found = Some((w, maps));
                    break;
                }
            }
            let Some((w, maps_w)) = found else {
                let samples = field_samples(f, &vols[i])?;
                weak.push((i, vec![(i, Vec::new(), samples)]));
                continue;
            };
            // Within the class: the first strong root whose field over the free faces is equal.
            let mut placed = false;
            for k in 0..weak[w].1.len() {
                let s = weak[w].1[k].0;
                let tr = translation(&vols[s], &vols[i]);
                if !field_equal(f, &weak[w].1[k].2, &tr) {
                    continue;
                }
                let maps = if s == weak[w].0 {
                    maps_w.clone()
                } else {
                    match congruent(f, &vols[s], &vols[i], &layouts, &roles)? {
                        Some((_, m)) => m,
                        None => continue,
                    }
                };
                weak[w].1[k].1.push(Member { volume: vols[i].id, from_root: tr, maps });
                placed = true;
                break;
            }
            if !placed {
                let samples = field_samples(f, &vols[i])?;
                weak[w].1.push((i, Vec::new(), samples));
            }
        }
        weak_roots += weak.len();
        for (_, strongs) in weak {
            stats.strong_classes += strongs.len();
            for (r, members, _) in strongs {
                if !members.is_empty() {
                    stats.copied_classes += 1;
                    stats.copied_volumes += members.len();
                    classes.push(Detected { root: vols[r].id, members });
                }
            }
        }
    }
    stats.weak_classes = weak_roots;
    classes.sort_by_key(|c| c.root);
    Ok(Detection { classes, stats })
}

/// Whether the generator of a free face reads the size field (and so the equality of the field
/// matters): every surface scheme but the structured ones, which follow the planned counts only.
fn reads_field(tp: &TargetPlan) -> bool {
    !tp.caps.intersects(crate::Caps::STRUCTURED)
}

/// `Some((transform, maps))` if `v` is `r` translated and the plan treats both alike.
fn congruent(
    f: &Facts<'_>,
    r: &Vol,
    v: &Vol,
    layouts: &BTreeMap<EntityId, &FaceLayout>,
    roles: &BTreeMap<Target, Vec<Role>>,
) -> Result<Option<(Transform, crate::copy::VolumeMaps)>> {
    let topo = f.input.topo;
    let shift = Vector3::new(v.anchor.x - r.anchor.x, v.anchor.y - r.anchor.y, v.anchor.z - r.anchor.z);
    let tr = Transform::translation(shift);
    // Vertex correspondence by position.
    let verts = |vol: &Vol| -> Vec<EntityId> {
        let mut x: Vec<EntityId> =
            vol.edges.iter().filter_map(|e| sm_topo_api::TopologyViewExt::edge_ends(topo, *e)).flat_map(|(a, b)| [a, b]).collect();
        x.sort_unstable();
        x.dedup();
        x
    };
    let (rv, vv) = (verts(r), verts(v));
    if rv.len() != vv.len() {
        return Ok(None);
    }
    let mut pts: Vec<(EntityId, Point3)> = Vec::with_capacity(vv.len());
    for &w in &vv {
        pts.push((w, geom::vertex_point(topo, w)?));
    }
    let mut vmap: Vec<(EntityId, EntityId)> = Vec::with_capacity(rv.len());
    for &a in &rv {
        let p = tr.apply_point(geom::vertex_point(topo, a)?);
        let mut hit: Option<EntityId> = None;
        for (w, q) in &pts {
            if (*q - p).norm() <= topo.tolerance_of(a).max(topo.tolerance_of(*w)).max(f.tol) {
                if hit.is_some() {
                    return Ok(None);
                }
                hit = Some(*w);
            }
        }
        match hit {
            Some(w) => vmap.push((a, w)),
            None => return Ok(None),
        }
    }
    let mut imgs: Vec<EntityId> = vmap.iter().map(|x| x.1).collect();
    imgs.sort_unstable();
    imgs.dedup();
    if imgs.len() != vmap.len() {
        return Ok(None);
    }
    let maps = match crate::copy::volume_maps_for(topo, Target::Volume(r.id), Target::Volume(v.id), &vmap, &tr) {
        Ok(m) => m,
        Err(_) => return Ok(None),
    };
    // Plan rows alike under the maps.
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    names.insert(r.id.to_string(), v.id.to_string());
    for (a, b) in &maps.vertices {
        names.insert(a.to_string(), b.to_string());
    }
    for (a, b, _) in &maps.edges {
        names.insert(a.to_string(), b.to_string());
    }
    for (a, b) in &maps.faces {
        names.insert(a.to_string(), b.to_string());
    }
    let (rt, vt) = (Target::Volume(r.id), Target::Volume(v.id));
    let (Some(rp), Some(vp)) = (f.plans.get(&rt), f.plans.get(&vt)) else {
        return Ok(None);
    };
    let row_alike = |a: &TargetPlan, b: &TargetPlan, wa: Writer, wb: Writer| -> bool {
        a.scheme == b.scheme
            && wa == wb
            && a.caps == b.caps
            && json_close(&mapped(&js(&a.params), &names), &js(&b.params), ROW_TOL)
            && json_close(&mapped(&js(&a.data), &names), &js(&b.data), ROW_TOL)
    };
    if !row_alike(rp, vp, Writer::Own, Writer::Own) {
        return Ok(None);
    }
    // A role names volumes. The volume itself is compared through the map; a neighbour's role
    // is the neighbour's class's business, so only its kind is compared.
    let role_of = |t: Target, names: &BTreeMap<String, String>| -> Vec<Value> {
        let own = [r.id.to_string(), v.id.to_string()];
        let mut x: Vec<Value> = roles.get(&t).into_iter().flatten().map(|r| other_volumes(&mapped(&js(r), names), &own)).collect();
        x.sort_by_key(Value::to_string);
        x
    };
    let role_of_img = |t: Target| -> Vec<Value> {
        let own = [r.id.to_string(), v.id.to_string()];
        let mut x: Vec<Value> = roles.get(&t).into_iter().flatten().map(|r| other_volumes(&js(r), &own)).collect();
        x.sort_by_key(Value::to_string);
        x
    };
    for &(a, b) in &maps.faces {
        let (ta, tb) = (Target::Surface(a), Target::Surface(b));
        let (Some(pa), Some(pb)) = (f.plans.get(&ta), f.plans.get(&tb)) else {
            return Ok(None);
        };
        if !row_alike(pa, pb, writer_of(pa, rt), writer_of(pb, vt)) {
            return Ok(None);
        }
        if role_of(ta, &names) != role_of_img(tb) {
            return Ok(None);
        }
        match (layouts.get(&a), layouts.get(&b)) {
            (None, None) => {}
            (Some(la), Some(lb)) if json_close(&mapped(&js(la), &names), &js(lb), ROW_TOL) => {}
            _ => return Ok(None),
        }
    }
    for &(a, b, _) in &maps.edges {
        if counts_of(f.intervals, a) != counts_of(f.intervals, b) {
            return Ok(None);
        }
        let (Some(pa), Some(pb)) = (f.plans.get(&Target::Curve(a)), f.plans.get(&Target::Curve(b))) else {
            continue;
        };
        if pa.scheme != pb.scheme || !json_close(&mapped(&js(&pa.params), &names), &js(&pb.params), ROW_TOL) {
            return Ok(None);
        }
    }
    Ok(Some((tr, maps)))
}

/// The translation that takes `r` onto `v` (their anchors translate with the volume).
fn translation(r: &Vol, v: &Vol) -> Transform {
    Transform::translation(Vector3::new(v.anchor.x - r.anchor.x, v.anchor.y - r.anchor.y, v.anchor.z - r.anchor.z))
}

/// The size field at the sample points of every free face of `r` whose generator reads it. No field,
/// or none of its faces reads it: no samples.
fn field_samples(f: &Facts<'_>, r: &Vol) -> Result<Vec<(Point3, f64)>> {
    let Some(field) = f.field else {
        return Ok(Vec::new());
    };
    let topo = f.input.topo;
    let mut out = Vec::new();
    for &g in &r.faces {
        let Some(tp) = f.plans.get(&Target::Surface(g)) else { continue };
        if writer_of(tp, Target::Volume(r.id)) != Writer::Own || !reads_field(tp) {
            continue;
        }
        for p in face_samples(topo, g)? {
            out.push((p, field.size(p)));
        }
    }
    Ok(out)
}

/// Whether the size field at the root's sample points (`samples`) equals the field at their images
/// under `tr`, to the relative tolerance [`Facts::field_tol`].
fn field_equal(f: &Facts<'_>, samples: &[(Point3, f64)], tr: &Transform) -> bool {
    let Some(field) = f.field else {
        return true;
    };
    samples.iter().all(|(p, a)| {
        let b = field.size(tr.apply_point(*p));
        !(a.is_nan() || b.is_nan() || (a - b).abs() > f.field_tol * a.abs().max(b.abs()))
    })
}

/// Sample points of a (planar) face: its vertices, points along its edges and a grid over the
/// bounding box of its outline. Points off the face are harmless: they only make the test stricter.
fn face_samples(topo: &dyn TopologyView, g: EntityId) -> Result<Vec<Point3>> {
    let mut pts: Vec<Point3> = Vec::new();
    for e in topo.face_edges(g) {
        for s in [0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875] {
            pts.push(geom::edge_point(topo, *e, s)?);
        }
    }
    let (mut lo, mut hi) =
        (Point3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY), Point3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY));
    for p in &pts {
        lo = Point3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
        hi = Point3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
    }
    // A flat face has a degenerate bounding direction: one sample there.
    let n = |a: f64, b: f64| if (b - a).abs() > 1e-12 { GRID } else { 0 };
    let (nx, ny, nz) = (n(lo.x, hi.x), n(lo.y, hi.y), n(lo.z, hi.z));
    let w = |a: f64, b: f64, i: usize, m: usize| if m == 0 { a } else { a + (b - a) * (i as f64 / m as f64) };
    for i in 0..=nx {
        for j in 0..=ny {
            for k in 0..=nz {
                pts.push(Point3::new(w(lo.x, hi.x, i, nx), w(lo.y, hi.y, j, ny), w(lo.z, hi.z, k, nz)));
            }
        }
    }
    Ok(pts)
}
