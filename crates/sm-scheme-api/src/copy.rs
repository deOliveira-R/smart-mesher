//! Copy constraints: correspondence construction, the built-in copy generator (user copy,
//! mirror, deck pairs, sweep targets) at curve and surface level, and the post-generation
//! verification of members that another job writes. Transform algebra is `sm_core::Transform`
//! (`compose`, `inverse`); this module keeps only the index-map helpers.

use crate::error::{Result, SchemeError};
use crate::geom;
use crate::patch::{ElemShape, Elements, NodeGrid, Patch, PatchBuilder, PatchNode, PatchSet};
use crate::plan::{CopyClass, CopyMember};
use crate::problem::{ConstraintId, CopyConstraint};
use crate::slits::{SlitMap, SlitPos};
use crate::target::{NodeKey, Target};
use serde::{Deserialize, Serialize};
use sm_core::{EntityId, Point3, Transform, Vector3};
use sm_mesh_api::Param;
use sm_topo_api::{TopologyView, TopologyViewExt};
use std::collections::{BTreeMap, BTreeSet};

fn corr(source: Target, target: Target, reason: impl Into<String>) -> SchemeError {
    SchemeError::Correspondence { source_target: source, target, reason: reason.into() }
}

/// Compose two sorted correspondences: `(a, b)` then `(b, c)` gives `(a, c)`.
pub fn compose_maps(first: &[(EntityId, EntityId)], second: &[(EntityId, EntityId)]) -> Vec<(EntityId, EntityId)> {
    let s: BTreeMap<EntityId, EntityId> = second.iter().copied().collect();
    let mut out: Vec<(EntityId, EntityId)> = first.iter().filter_map(|(a, b)| s.get(b).map(|c| (*a, *c))).collect();
    out.sort_unstable();
    out
}

/// Swap the two sides of a correspondence (sorted by the new source).
pub fn invert_map(m: &[(EntityId, EntityId)]) -> Vec<(EntityId, EntityId)> {
    let mut out: Vec<(EntityId, EntityId)> = m.iter().map(|(a, b)| (*b, *a)).collect();
    out.sort_unstable();
    out
}

/// Vertices of a curve or surface target, ascending.
pub fn target_vertices(t: &dyn TopologyView, target: Target) -> Vec<EntityId> {
    let mut v: Vec<EntityId> = match target {
        Target::Curve(e) => t.edge_ends(e).map(|(a, b)| vec![a, b]).unwrap_or_default(),
        Target::Surface(f) => t.face_edges(f).iter().filter_map(|e| t.edge_ends(*e)).flat_map(|(a, b)| [a, b]).collect(),
        Target::Volume(v) => t
            .volume_faces(v)
            .iter()
            .flat_map(|f| t.face_edges(*f).iter().filter_map(|e| t.edge_ends(*e)).flat_map(|(a, b)| [a, b]).collect::<Vec<_>>())
            .collect(),
        _ => Vec::new(),
    };
    v.sort_unstable();
    v.dedup();
    v
}

/// Build the vertex correspondence of a copy geometrically: every source vertex maps to the
/// target vertex at `transform(p)` within the summed vertex tolerances. Errors if a vertex
/// has no image or two share one.
pub fn derive_vertex_map(t: &dyn TopologyView, c: &CopyConstraint) -> Result<Vec<(EntityId, EntityId)>> {
    let src = target_vertices(t, c.source);
    let dst = target_vertices(t, c.target);
    let mut pts: Vec<(EntityId, Point3)> = Vec::with_capacity(dst.len());
    for w in &dst {
        pts.push((*w, geom::vertex_point(t, *w)?));
    }
    let mut out = Vec::with_capacity(src.len());
    for v in &src {
        let p = c.transform.apply_point(geom::vertex_point(t, *v)?);
        let hit: Vec<EntityId> =
            pts.iter().filter(|(w, q)| (*q - p).norm() <= t.tolerance_of(*v) + t.tolerance_of(*w)).map(|x| x.0).collect();
        match hit.as_slice() {
            [w] => out.push((*v, *w)),
            [] => return Err(corr(c.source, c.target, format!("vertex {v} has no image"))),
            _ => {
                return Err(corr(c.source, c.target, format!("vertex {v} has several images")));
            }
        }
    }
    let mut imgs: Vec<EntityId> = out.iter().map(|x| x.1).collect();
    imgs.sort_unstable();
    if imgs.windows(2).any(|w| w[0] == w[1]) {
        return Err(corr(c.source, c.target, "two vertices map to one"));
    }
    out.sort_unstable();
    Ok(out)
}

/// For each edge of the source face, the target-face edge whose ends are the images of its
/// ends under the constraint's vertex map, and whether it runs the same way. Edges sharing
/// the same ends (an arc and its chord, two arcs of a circle) are told apart by the edge
/// midpoint against `transform(source midpoint)`.
pub fn edge_map(t: &dyn TopologyView, c: &CopyConstraint) -> Result<Vec<(EntityId, EntityId, bool)>> {
    // The slits a morph carries into the target face have no image edge there.
    let mut skip: Vec<EntityId> = c.fit.carried().iter().filter(|(_, f)| c.target.entity() == Some(*f)).map(|x| x.0).collect();
    skip.sort_unstable();
    edge_map_skipping(t, c.source, c.target, &c.vertex_map, &c.transform, &skip)
}

/// True if `transform` maps the direction of edge `e` onto that of edge `f` (tangents at the
/// midpoints). Decides the direction of closed curves, whose ends cannot.
pub(crate) fn same_direction(t: &dyn TopologyView, e: EntityId, f: EntityId, g: &Transform) -> Result<bool> {
    Ok(g.apply_vector(geom::edge_tangent(t, e, 0.5)?).dot(geom::edge_tangent(t, f, 0.5)?) >= 0.0)
}

/// [`edge_map`] for an explicit pair of faces, vertex correspondence and transform (class
/// members).
pub fn edge_map_for(
    t: &dyn TopologyView,
    source: Target,
    target: Target,
    vertex_map: &[(EntityId, EntityId)],
    transform: &Transform,
) -> Result<Vec<(EntityId, EntityId, bool)>> {
    edge_map_skipping(t, source, target, vertex_map, transform, &[])
}

/// [`edge_map_for`] without the source edges in `skip`: the carried slits of a morph (face-sets design
/// 2), which have no image edge in the target face. `skip` is ascending.
pub fn edge_map_skipping(
    t: &dyn TopologyView,
    source: Target,
    target: Target,
    vertex_map: &[(EntityId, EntityId)],
    transform: &Transform,
    skip: &[EntityId],
) -> Result<Vec<(EntityId, EntityId, bool)>> {
    let (Target::Surface(s), Target::Surface(d)) = (source, target) else {
        return Err(corr(source, target, "edge maps exist for surface copies only"));
    };
    let vm: BTreeMap<EntityId, EntityId> = vertex_map.iter().copied().collect();
    let mut out: Vec<(EntityId, EntityId, bool)> = Vec::new();
    for e in t.face_edges(s) {
        if skip.binary_search(e).is_ok() {
            continue;
        }
        let Some((a, b)) = t.edge_ends(*e) else {
            continue;
        };
        let (Some(&ma), Some(&mb)) = (vm.get(&a), vm.get(&b)) else {
            return Err(corr(source, target, format!("edge {e}: ends not in the vertex map")));
        };
        let mut cands: Vec<(EntityId, bool)> = Vec::new();
        for f in t.face_edges(d) {
            if let Some((x, y)) = t.edge_ends(*f) {
                if (x, y) == (ma, mb) {
                    cands.push((*f, true));
                } else if (x, y) == (mb, ma) {
                    cands.push((*f, false));
                }
            }
        }
        cands.dedup_by_key(|c| c.0);
        let (f, mut same) = match cands.as_slice() {
            [] => return Err(corr(source, target, format!("edge {e} has no image"))),
            [one] => *one,
            many => {
                let want = transform.apply_point(geom::edge_point(t, *e, 0.5)?);
                let mut best: Option<(f64, (EntityId, bool))> = None;
                for &(f, same) in many {
                    if out.iter().any(|o| o.1 == f) {
                        continue;
                    }
                    let dist = (geom::edge_point(t, f, 0.5)? - want).norm();
                    if dist <= t.tolerance_of(*e) + t.tolerance_of(f) && best.is_none_or(|b| dist < b.0) {
                        best = Some((dist, (f, same)));
                    }
                }
                best.ok_or_else(|| corr(source, target, format!("edge {e}: several candidate images, none at the transformed midpoint")))?.1
            }
        };
        if ma == mb {
            same = same_direction(t, *e, f, transform)?;
        }
        out.push((*e, f, same));
    }
    // A correspondence is one-to-one: two source edges must not share an image (for example
    // two source edges with the same ends against a single target edge).
    let mut imgs: Vec<EntityId> = out.iter().map(|o| o.1).collect();
    imgs.sort_unstable();
    if let Some(w) = imgs.windows(2).find(|w| w[0] == w[1]) {
        return Err(corr(source, target, format!("two source edges map to target edge {}", w[0])));
    }
    Ok(out)
}

/// The correspondence of a volume copy: what every boundary entity of the source volume maps to.
/// All three tables are sorted by the source entity.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumeMaps {
    /// `(source vertex, target vertex)`.
    pub vertices: Vec<(EntityId, EntityId)>,
    /// `(source edge, target edge, same direction)`.
    pub edges: Vec<(EntityId, EntityId, bool)>,
    /// `(source face, target face)`.
    pub faces: Vec<(EntityId, EntityId)>,
}

/// Samples of the face-congruence check, as fractions along an edge.
const FACE_SAMPLES: [f64; 3] = [0.25, 0.5, 0.75];

/// True if face `g` is the image of face `f` under the rigid `transform`: the surface normal at the
/// vertices and at samples of every edge of `f` equals the normal of `g` at the image point, and the
/// image point lies on `g`'s surface (within the face tolerances).
fn face_congruent(t: &dyn TopologyView, f: EntityId, g: EntityId, transform: &Transform) -> Result<bool> {
    let tol = t.tolerance_of(f).max(t.tolerance_of(g)).max(t.tolerance().linear);
    let mut pts: Vec<Point3> = Vec::new();
    for e in t.face_edges(f) {
        if let Some((a, b)) = t.edge_ends(*e) {
            pts.push(geom::vertex_point(t, a)?);
            pts.push(geom::vertex_point(t, b)?);
        }
        for s in FACE_SAMPLES {
            pts.push(geom::edge_point(t, *e, s)?);
        }
    }
    for p in pts {
        let q = transform.apply_point(p);
        let nf = transform.apply_vector(geom::face_normal(t, f, p)?);
        let ng = geom::face_normal(t, g, q)?;
        if nf.dot(ng) < 1.0 - 1e-9 {
            return Ok(false);
        }
        let (on, _) = geom::snap_to_face(t, g, q)?;
        if (on - q).norm() > tol {
            return Ok(false);
        }
    }
    Ok(true)
}

/// [`volume_maps`] for an explicit pair of volumes, vertex correspondence and transform.
///
/// Faces are matched by the image of their vertex set and checked against the image geometry
/// (`face_congruent`); edges follow from the matched faces (`edge_map_for`). Errors if a face
/// has no image or two, or the transform is improper (a mirror is not a volume copy here).
pub fn volume_maps_for(
    t: &dyn TopologyView,
    source: Target,
    target: Target,
    vertex_map: &[(EntityId, EntityId)],
    transform: &Transform,
) -> Result<VolumeMaps> {
    let (Target::Volume(s), Target::Volume(d)) = (source, target) else {
        return Err(corr(source, target, "volume maps exist for volume copies only"));
    };
    if transform.is_improper() {
        return Err(corr(source, target, "a volume copy is a proper rigid motion"));
    }
    let vm: BTreeMap<EntityId, EntityId> = vertex_map.iter().copied().collect();
    let (sf, df) = (t.volume_faces(s), t.volume_faces(d));
    if sf.len() != df.len() {
        return Err(corr(source, target, format!("{} faces against {}", sf.len(), df.len())));
    }
    let mut faces: Vec<(EntityId, EntityId)> = Vec::with_capacity(sf.len());
    let mut taken: BTreeSet<EntityId> = BTreeSet::new();
    for &f in sf {
        let mut image: Vec<EntityId> = Vec::new();
        for v in target_vertices(t, Target::Surface(f)) {
            image.push(*vm.get(&v).ok_or_else(|| corr(source, target, format!("vertex {v} of face {f} is not in the vertex map")))?);
        }
        image.sort_unstable();
        let mut hit: Option<EntityId> = None;
        for &g in df {
            if taken.contains(&g) || target_vertices(t, Target::Surface(g)) != image || !face_congruent(t, f, g, transform)? {
                continue;
            }
            hit = Some(g);
            break;
        }
        let g = hit.ok_or_else(|| corr(source, target, format!("face {f} has no image")))?;
        taken.insert(g);
        faces.push((f, g));
    }
    faces.sort_unstable();
    let mut edges: BTreeMap<EntityId, (EntityId, bool)> = BTreeMap::new();
    for &(f, g) in &faces {
        for (e, h, same) in edge_map_for(t, Target::Surface(f), Target::Surface(g), vertex_map, transform)? {
            match edges.insert(e, (h, same)) {
                Some(old) if old != (h, same) => {
                    return Err(corr(source, target, format!("edge {e} has two images ({} and {h})", old.0)));
                }
                _ => {}
            }
        }
    }
    let mut imgs: Vec<EntityId> = edges.values().map(|x| x.0).collect();
    imgs.sort_unstable();
    if imgs.windows(2).any(|w| w[0] == w[1]) {
        return Err(corr(source, target, "two source edges map to one target edge"));
    }
    Ok(VolumeMaps { vertices: vertex_map.to_vec(), edges: edges.into_iter().map(|(e, (h, same))| (e, h, same)).collect(), faces })
}

/// The correspondence of the volume copy `c` (source and target must be volumes): vertices from
/// the constraint's vertex map (derived geometrically from the transform when it is empty),
/// faces and edges from them. Closure: every face and edge of the source has exactly one image.
pub fn volume_maps(t: &dyn TopologyView, c: &CopyConstraint) -> Result<VolumeMaps> {
    let vm = if c.vertex_map.is_empty() { derive_vertex_map(t, c)? } else { c.vertex_map.clone() };
    volume_maps_for(t, c.source, c.target, &vm, &c.transform)
}

/// Maps node keys of a source face or curve to the target's, through the vertex and edge
/// correspondences. Nodes owned by the source entity keep their index.
struct KeyMapper {
    source: Target,
    target: Target,
    s_ent: EntityId,
    d_ent: EntityId,
    vm: BTreeMap<EntityId, EntityId>,
    em: BTreeMap<EntityId, (EntityId, bool, u32)>,
    /// Face images (volume copies): nodes owned by a boundary face keep their index.
    fm: BTreeMap<EntityId, EntityId>,
    /// Carried slits between two faces of a class (face-sets design 2).
    slit: Option<SlitMap>,
}

impl KeyMapper {
    fn new(
        t: &dyn TopologyView,
        source: Target,
        target: Target,
        vertex_map: &[(EntityId, EntityId)],
        transform: &Transform,
        intervals: &dyn Fn(EntityId) -> Option<u32>,
        slits: &[SlitPos],
    ) -> Result<Self> {
        let (Some(s_ent), Some(d_ent)) = (source.entity(), target.entity()) else {
            return Err(corr(source, target, "groups cannot be copied"));
        };
        let vm: BTreeMap<EntityId, EntityId> = vertex_map.iter().copied().collect();
        let mut em: BTreeMap<EntityId, (EntityId, bool, u32)> = BTreeMap::new();
        let mut fm: BTreeMap<EntityId, EntityId> = BTreeMap::new();
        let mut slit: Option<SlitMap> = None;
        let n_of = |f: EntityId| intervals(f).ok_or_else(|| corr(source, target, format!("edge {f} has no intervals")));
        match (source, target) {
            (Target::Curve(a), Target::Curve(b)) => {
                let (Some((sa, _)), Some((ta, tb))) = (t.edge_ends(a), t.edge_ends(b)) else {
                    return Err(corr(source, target, "edge without ends"));
                };
                let img = vm.get(&sa).copied().ok_or_else(|| corr(source, target, "start vertex not mapped"))?;
                let same = if ta == tb { same_direction(t, a, b, transform)? } else { img != tb };
                em.insert(a, (b, same, n_of(b)?));
            }
            (Target::Surface(_), Target::Surface(_)) => {
                slit = SlitMap::new(slits, s_ent, d_ent, intervals)?;
                let skip = slit.as_ref().map(SlitMap::skip_edges).unwrap_or_default();
                for (e, f, same) in edge_map_skipping(t, source, target, vertex_map, transform, &skip)? {
                    em.insert(e, (f, same, n_of(f)?));
                }
            }
            (Target::Volume(_), Target::Volume(_)) => {
                let maps = volume_maps_for(t, source, target, vertex_map, transform)?;
                for (e, f, same) in maps.edges {
                    em.insert(e, (f, same, n_of(f)?));
                }
                fm.extend(maps.faces);
            }
            _ => {
                return Err(corr(source, target, "only curve, surface and volume copies are supported"));
            }
        }
        Ok(Self { source, target, s_ent, d_ent, vm, em, fm, slit })
    }

    /// The image of an element owner (a claimed child, or the entity itself).
    fn map_owner(&self, o: EntityId) -> Result<EntityId> {
        if o == self.s_ent {
            return Ok(self.d_ent);
        }
        if let Some(w) = self.vm.get(&o) {
            return Ok(*w);
        }
        if let Some(g) = self.fm.get(&o) {
            return Ok(*g);
        }
        match self.em.get(&o) {
            Some((f, _, _)) => Ok(*f),
            None => Err(corr(self.source, self.target, format!("element owner {o} is outside the source"))),
        }
    }

    fn map(&self, k: NodeKey) -> Result<NodeKey> {
        if let Some(m) = self.slit.as_ref().and_then(|s| s.map(k)) {
            return Ok(m);
        }
        if k.owner == self.s_ent && !matches!(self.source, Target::Curve(_)) {
            return Ok(NodeKey::new(self.d_ent, k.index));
        }
        if let Some(w) = self.vm.get(&k.owner) {
            return Ok(NodeKey::vertex(*w));
        }
        if let Some(g) = self.fm.get(&k.owner) {
            return Ok(NodeKey::new(*g, k.index));
        }
        match self.em.get(&k.owner) {
            Some((f, same, n)) => Ok(NodeKey::new(*f, if *same { k.index } else { n.saturating_sub(k.index) })),
            None => Err(corr(self.source, self.target, format!("node owner {} is outside the source", k.owner))),
        }
    }
}

/// Generate the target patch of a copy from the source patch: `transform` places the nodes,
/// keys map through the vertex and edge correspondences (nodes of the source entity keep their
/// index), parameters are dropped (`Param::None`) and surface elements are reversed when the
/// mapped orientation disagrees with the target face normal.
///
/// Volumes copy too ([`volume_maps`]): nodes owned by a boundary face keep their index on the
/// image face, so the image face's patch must hold the same nodes (checked by
/// [`copy_volume_patches`]).
pub fn copy_patch(
    t: &dyn TopologyView,
    ps: &PatchSet,
    source: Target,
    target: Target,
    transform: &Transform,
    vertex_map: &[(EntityId, EntityId)],
    intervals: &dyn Fn(EntityId) -> Option<u32>,
) -> Result<Patch> {
    copy_patch_with(t, ps, source, target, transform, vertex_map, intervals, false)
}

/// [`copy_patch`], optionally restoring the parameters of the nodes the target owns (`keep_params`,
/// used by instance copies so the copy carries what a fresh generation carries): a curve node
/// keeps the source parameter when the copy runs the same way, a face node is projected onto the
/// target face; everything else is `Param::None`.
#[allow(clippy::too_many_arguments)]
pub fn copy_patch_with(
    t: &dyn TopologyView,
    ps: &PatchSet,
    source: Target,
    target: Target,
    transform: &Transform,
    vertex_map: &[(EntityId, EntityId)],
    intervals: &dyn Fn(EntityId) -> Option<u32>,
    keep_params: bool,
) -> Result<Patch> {
    copy_patch_fit(t, ps, source, target, transform, vertex_map, intervals, keep_params, 0.0, &[])
}

/// `copy_patch_with` for a member whose path from the class root holds a morph: `max_shift` is
/// [`CopyMember::max_shift`] (0: a plain copy, byte for byte as before).
///
/// With `max_shift > 0` the patch is the image of the root's under `transform` (face-sets design
/// section 5.0), then corrected against the target's own boundary, which was generated first:
/// - a **curve** keeps the root's normalised parameters, now on the target's own curve;
/// - a **face** moves every node of the root's boundary to the node of the same key on the
///   target's own edges, and the interior follows by `MORPH_SWEEPS` Jacobi sweeps of the graph
///   Laplacian over the elements, in node order. Every element must keep its orientation and at
///   least half of its smallest angle, else the copy fails with [`SchemeError::Correspondence`].
///
/// # Errors
/// As `copy_patch_with`; and the morph failures above, a morphed closed curve, a morphed face
/// that claims children, and a boundary node of the target that is not generated.
#[allow(clippy::too_many_arguments)]
pub(crate) fn copy_patch_fit(
    t: &dyn TopologyView,
    ps: &PatchSet,
    source: Target,
    target: Target,
    transform: &Transform,
    vertex_map: &[(EntityId, EntityId)],
    intervals: &dyn Fn(EntityId) -> Option<u32>,
    keep_params: bool,
    max_shift: f64,
    slits: &[SlitPos],
) -> Result<Patch> {
    let src = ps.get(source).ok_or_else(|| corr(source, target, "source patch not generated"))?;
    let km = KeyMapper::new(t, source, target, vertex_map, transform, intervals, slits)?;
    // A carried slit that the target holds as a real edge (or the other way round) changes who owns its
    // nodes: the patch is rebuilt, with created nodes and references told apart by the mapped key.
    if km.slit.as_ref().is_some_and(SlitMap::changes_ownership) {
        return copy_across_slits(t, ps, src, &km, transform, max_shift);
    }
    let mut out = Patch::new(target);
    out.nodes.reserve(src.nodes.len());
    // A curve copy keeps parameters only if it runs the same way.
    let curve_same = match (source, target) {
        (Target::Curve(a), Target::Curve(_)) => km.em.get(&a).is_some_and(|x| x.1),
        _ => false,
    };
    for n in &src.nodes {
        let key = km.map(n.key)?;
        let point = transform.apply_point(n.point);
        let param = match (keep_params, target) {
            (true, Target::Curve(_)) if curve_same && matches!(n.param, Param::Curve(_)) => n.param,
            (true, Target::Surface(f)) if key.owner == f => geom::snap_to_face(t, f, point)?.1,
            _ => Param::None,
        };
        out.nodes.push(PatchNode::new(key, point, param));
    }
    out.refs.reserve(src.refs.len());
    for r in &src.refs {
        out.refs.push(km.map(*r)?);
    }
    out.owners.reserve(src.owners.len());
    for o in &src.owners {
        out.owners.push(km.map_owner(*o)?);
    }
    let flip = match (source, target) {
        (Target::Surface(sf), Target::Surface(df)) => orientation_flip(t, sf, df, transform)?,
        _ => false,
    };
    out.elements = Elements::with_capacity(src.elements.len(), 4);
    let mut buf: Vec<u32> = Vec::with_capacity(8);
    for (i, (shape, nodes)) in src.elements.iter().enumerate() {
        if shape == ElemShape::Polyhedron {
            let faces: Vec<&[u32]> = src.elements.polyhedron_faces(i).into_iter().flatten().collect();
            out.elements.push_polyhedron(&faces);
            continue;
        }
        buf.clear();
        buf.extend_from_slice(nodes);
        if flip && matches!(shape, ElemShape::Tri | ElemShape::Quad | ElemShape::Polygon) && buf.len() > 1 {
            buf[1..].reverse();
        }
        out.elements.push(shape, &buf);
    }
    if let Some(g) = &src.grid {
        let mut nodes = Vec::with_capacity(g.nodes.len());
        for k in &g.nodes {
            nodes.push(km.map(*k)?);
        }
        out.grid = Some(NodeGrid { ni: g.ni, nj: g.nj, nodes });
    }
    if max_shift > 0.0 {
        match (source, target) {
            (Target::Curve(a), Target::Curve(b)) => {
                let same = km.em.get(&a).is_some_and(|x| x.1);
                morph_curve(t, src, &mut out, a, b, same)?;
            }
            (Target::Surface(_), Target::Surface(b)) => {
                let mut here: Vec<Point3> = out.nodes.iter().map(|x| x.point).collect();
                for r in &src.refs {
                    let p =
                        ps.point(*r).ok_or_else(|| corr(source, target, format!("boundary node {r:?} of the root is not generated")))?;
                    here.push(transform.apply_point(p));
                }
                morph_face(t, ps, &mut out, here, b)?;
            }
            _ => return Err(corr(source, target, "only curves and faces can be morphed")),
        }
    }
    Ok(out)
}

/// Jacobi sweeps that spread the boundary correction of a morphed face into its interior.
pub(crate) const MORPH_SWEEPS: usize = 20;

/// Fraction of the edge `e` (from its start vertex) of the curve parameter `u`.
fn edge_fraction(cc: &sm_topo_api::CurveCarrier, u: f64) -> f64 {
    let (lo, hi) = (cc.range.lo, cc.range.hi);
    match cc.sense {
        sm_topo_api::Sense::Forward => (u - lo) / (hi - lo),
        sm_topo_api::Sense::Reversed => (hi - u) / (hi - lo),
    }
}

/// Fractions of the parameter range at which [`uniform_speed`] samples `|C'|` (not symmetric, so
/// that an ellipse's symmetric pairs do not pass for a uniform curve).
const SPEED_SAMPLES: [f64; 7] = [0.0, 0.137, 0.31, 0.5, 0.713, 0.93, 1.0];

/// True if the curve has the same speed `|C'|` (to 1e-12, relative) everywhere on `range`: a line, a
/// circle. There the parameter fraction equals the normalised arc length exactly.
fn uniform_speed(c: &dyn sm_geom_api::ParametricCurve, range: sm_geom_api::Interval) -> bool {
    let at = |f: f64| c.d1(range.lo + f * (range.hi - range.lo)).norm();
    let v0 = at(SPEED_SAMPLES[0]);
    SPEED_SAMPLES[1..].iter().all(|f| (at(*f) - v0).abs() <= 1e-12 * v0.max(f64::MIN_POSITIVE))
}

/// Arc length from the start of the edge (`range`, `sense`) to the parameter `u` of the curve.
fn arc_to(c: &dyn sm_geom_api::ParametricCurve, range: sm_geom_api::Interval, sense: sm_topo_api::Sense, u: f64, tol: f64) -> Result<f64> {
    let u = range.clamp(u);
    let r = match sense {
        sm_topo_api::Sense::Forward => sm_geom_api::Interval::new(range.lo, u),
        sm_topo_api::Sense::Reversed => sm_geom_api::Interval::new(u, range.hi),
    };
    if r.hi <= r.lo {
        return Ok(0.0);
    }
    c.length(r, tol).map_err(|e| SchemeError::Input(format!("arc length: {e}")))
}

/// The curve parameter at arc length `target` from the start of the edge (`range`, `sense`), which
/// is `total` long: bisection on the monotone arc length, finished with Newton steps.
fn param_at_arc(
    c: &dyn sm_geom_api::ParametricCurve,
    range: sm_geom_api::Interval,
    sense: sm_topo_api::Sense,
    total: f64,
    target: f64,
    tol: f64,
) -> Result<f64> {
    // `x` in [0, 1] runs from the start of the edge: the parameter is `lo + x len` or `hi - x len`.
    let len = range.hi - range.lo;
    let param = |x: f64| match sense {
        sm_topo_api::Sense::Forward => range.lo + x * len,
        sm_topo_api::Sense::Reversed => range.hi - x * len,
    };
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    let mut x = (target / total).clamp(0.0, 1.0);
    for _ in 0..100 {
        let err = arc_to(c, range, sense, param(x), tol)? - target;
        if err.abs() <= 1e-13 * total {
            break;
        }
        if err > 0.0 {
            hi = x
        } else {
            lo = x
        }
        // Newton step on x (d arc / dx = |C'| len), kept inside the bracket.
        let speed = c.d1(param(x)).norm() * len.abs();
        let nx = if speed > 0.0 { x - err / speed } else { f64::NAN };
        x = if nx > lo && nx < hi { nx } else { 0.5 * (lo + hi) };
        if hi - lo < 1e-15 {
            break;
        }
    }
    Ok(param(x))
}

/// The nodes of a morphed curve member: each keeps the normalised arc length it has on the root edge
/// `a`, now on its own edge `b` (`same`: the member runs the same way as the root). On a curve of
/// uniform speed (a line, a circle) the normalised arc length is the fraction of the curve parameter
/// and that is used directly (the bits of every such plan are those of the parameter fraction); on any
/// other curve it is the arc length itself, found by a root find on `b`.
fn morph_curve(t: &dyn TopologyView, src: &Patch, out: &mut Patch, a: EntityId, b: EntityId, same: bool) -> Result<()> {
    let bad = |reason: String| corr(Target::Curve(a), Target::Curve(b), reason);
    if t.edge_ends(a).is_some_and(|(x, y)| x == y) || t.edge_ends(b).is_some_and(|(x, y)| x == y) {
        return Err(bad("a closed curve cannot be morphed".into()));
    }
    let (cs, ccs) = geom::edge_curve(t, a)?;
    let (cb, ccb) = geom::edge_curve(t, b)?;
    let mid = geom::edge_param(&ccs, 0.5);
    let uniform = uniform_speed(cs, ccs.range) && uniform_speed(cb, ccb.range);
    let mut lens = None;
    if !uniform {
        let (la, lb) = (geom::edge_length(t, a)?, geom::edge_length(t, b)?);
        if !(la > 0.0 && lb > 0.0) {
            return Err(bad("an edge of no length cannot be morphed".into()));
        }
        lens = Some((la, lb));
    }
    for (i, n) in src.nodes.iter().enumerate() {
        let mut u = cs.project(n.point, Some(mid)).map_err(|e| bad(format!("node of edge {a}: {e}")))?.t;
        out.nodes[i].point = match lens {
            None => {
                let s = edge_fraction(&ccs, u);
                geom::edge_point(t, b, if same { s } else { 1.0 - s })?
            }
            Some((la, lb)) => {
                // The projection lies in the principal range of a periodic curve: bring it next to the edge.
                if let Some(p) = cs.domain().period {
                    while u < ccs.range.lo - 1e-9 * p {
                        u += p;
                    }
                    while u > ccs.range.hi + 1e-9 * p {
                        u -= p;
                    }
                }
                let s = (arc_to(cs, ccs.range, ccs.sense, u, 1e-13 * la)? / la).clamp(0.0, 1.0);
                let s = if same { s } else { 1.0 - s };
                let ub = param_at_arc(cb, ccb.range, ccb.sense, lb, s * lb, 1e-13 * lb)?;
                cb.eval(ub)
            }
        };
    }
    Ok(())
}

/// Smallest corner angle of a ring and its Newell normal.
fn ring_angle_and_normal(ring: &[Point3]) -> (f64, Vector3) {
    use sm_fmath::FMath;
    let n = ring.len();
    let mut least = f64::INFINITY;
    let mut nrm = Vector3::default();
    for i in 0..n {
        let (p, q, r) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
        let (u, v) = (p - q, r - q);
        least = least.min(u.cross(v).norm().fm_atan2(u.dot(v)));
        let (a, b) = (Vector3::new(q.x, q.y, q.z), Vector3::new(r.x, r.y, r.z));
        nrm = nrm + a.cross(b);
    }
    (least, nrm)
}

/// The nodes of a morphed face member (see `copy_patch_fit`): `out` is the copy of the root's patch
/// on the target face `b`, `here` the image (under the copy's transform) of every local node of `out`,
/// nodes then references. A reference is a node of the target's own boundary (or of another job): it
/// is pinned where `ps` puts it, and the created nodes follow by the relaxation.
fn morph_face(t: &dyn TopologyView, ps: &PatchSet, out: &mut Patch, here: Vec<Point3>, b: EntityId) -> Result<()> {
    let bad = |reason: String| corr(Target::Surface(b), Target::Surface(b), reason);
    if out.nodes.iter().any(|n| n.key.owner != b) {
        return Err(bad("a face that claims children cannot be morphed".into()));
    }
    let (n, m) = (out.nodes.len(), out.refs.len());
    // The displacement of every local node: fixed on the references (the target's own node minus the
    // image of the root's), relaxed inside.
    let mut disp: Vec<Vector3> = vec![Vector3::default(); n + m];
    for (j, k) in out.refs.iter().enumerate() {
        let own = ps.point(*k).ok_or_else(|| bad(format!("boundary node {k:?} of the target is not generated")))?;
        disp[n + j] = own - here[n + j];
    }
    // Adjacency: the elements' edges, CSR.
    let mut deg: Vec<u32> = vec![0; n + m + 1];
    let ring_edges = |nodes: &[u32], f: &mut dyn FnMut(u32, u32)| {
        let k = nodes.len();
        for i in 0..k {
            f(nodes[i], nodes[(i + 1) % k]);
        }
    };
    let surface = |shape: ElemShape| matches!(shape, ElemShape::Tri | ElemShape::Quad | ElemShape::Polygon);
    for (_, nodes) in out.elements.iter().filter(|e| surface(e.0)) {
        ring_edges(nodes, &mut |p, q| {
            deg[p as usize + 1] += 1;
            deg[q as usize + 1] += 1;
        });
    }
    for i in 0..n + m {
        deg[i + 1] += deg[i];
    }
    let mut fill = deg.clone();
    let mut adj: Vec<u32> = vec![0; deg[n + m] as usize];
    for (_, nodes) in out.elements.iter().filter(|e| surface(e.0)) {
        ring_edges(nodes, &mut |p, q| {
            adj[fill[p as usize] as usize] = q;
            fill[p as usize] += 1;
            adj[fill[q as usize] as usize] = p;
            fill[q as usize] += 1;
        });
    }
    let mut next = disp.clone();
    for _ in 0..MORPH_SWEEPS {
        for i in 0..n {
            let nb = &adj[deg[i] as usize..deg[i + 1] as usize];
            if nb.is_empty() {
                continue;
            }
            let mut sum = Vector3::default();
            for q in nb {
                sum = sum + disp[*q as usize];
            }
            next[i] = sum * (1.0 / nb.len() as f64);
        }
        std::mem::swap(&mut disp, &mut next);
    }
    // The planar caps stay in their plane; a curved face puts its interior back on the surface.
    let planar = t.face_plane(b, t.tolerance_of(b).max(t.tolerance().linear)).ok().flatten().is_some();
    let mut want: Vec<Point3> = Vec::with_capacity(n + m);
    for i in 0..n {
        let p = here[i] + disp[i];
        out.nodes[i].point = if planar { p } else { geom::snap_to_face(t, b, p)?.0 };
        want.push(out.nodes[i].point);
    }
    for j in 0..m {
        want.push(here[n + j] + disp[n + j]);
    }
    // Quality: no element flips, none loses more than half of its smallest angle.
    let mut r0: Vec<Point3> = Vec::with_capacity(8);
    let mut r1: Vec<Point3> = Vec::with_capacity(8);
    for (i, (shape, nodes)) in out.elements.iter().enumerate() {
        if !surface(shape) {
            continue;
        }
        r0.clear();
        r1.clear();
        r0.extend(nodes.iter().map(|l| here[*l as usize]));
        r1.extend(nodes.iter().map(|l| want[*l as usize]));
        let ((a0, n0), (a1, n1)) = (ring_angle_and_normal(&r0), ring_angle_and_normal(&r1));
        if !(n0.dot(n1) > 0.0 && a1 >= 0.5 * a0) {
            return Err(bad(format!(
                "the morph spoils element {i}: smallest angle {a0:.4} -> {a1:.4} rad, orientation {}",
                if n0.dot(n1) > 0.0 { "kept" } else { "reversed" }
            )));
        }
    }
    Ok(())
}

/// The copy of a face patch across carried slits whose nodes change hands (face-sets design 2): a
/// carried node of the root is a node of the target's own slit edge there (a reference), and a node of
/// the root's own slit is a carried node of the target (created). Keys come from `km`; every other
/// node keeps its kind. The target's nodes are the images of the root's, then morphed when `max_shift`
/// is positive.
fn copy_across_slits(
    t: &dyn TopologyView,
    ps: &PatchSet,
    src: &Patch,
    km: &KeyMapper,
    transform: &Transform,
    max_shift: f64,
) -> Result<Patch> {
    let (source, target) = (km.source, km.target);
    let (Target::Surface(sf), Target::Surface(df)) = (source, target) else {
        return Err(corr(source, target, "carried slits are copied between faces"));
    };
    if src.grid.is_some() {
        return Err(corr(source, target, "a structured patch cannot be copied across carried slits"));
    }
    let mut pb = PatchBuilder::new(target);
    let mut img: BTreeMap<NodeKey, Point3> = BTreeMap::new();
    let mut local: Vec<u32> = Vec::with_capacity(src.nodes.len() + src.refs.len());
    let mut place = |pb: &mut PatchBuilder, key: NodeKey, p: Point3| -> u32 {
        img.insert(key, p);
        if key.owner == df { pb.node(key, p, Param::None) } else { pb.refer(key) }
    };
    for n in &src.nodes {
        let key = km.map(n.key)?;
        local.push(place(&mut pb, key, transform.apply_point(n.point)));
    }
    for r in &src.refs {
        let key = km.map(*r)?;
        let p = ps.point(*r).ok_or_else(|| corr(source, target, format!("boundary node {r:?} of the root is not generated")))?;
        local.push(place(&mut pb, key, transform.apply_point(p)));
    }
    let flip = orientation_flip(t, sf, df, transform)?;
    let mut buf: Vec<u32> = Vec::with_capacity(8);
    for (i, (shape, nodes)) in src.elements.iter().enumerate() {
        if let Some(o) = src.owners.get(i) {
            pb.owner(km.map_owner(*o)?);
        }
        if shape == ElemShape::Polyhedron {
            let faces: Vec<Vec<u32>> =
                src.elements.polyhedron_faces(i).into_iter().flatten().map(|f| f.iter().map(|l| local[*l as usize]).collect()).collect();
            let refs: Vec<&[u32]> = faces.iter().map(Vec::as_slice).collect();
            pb.push_polyhedron(&refs);
            continue;
        }
        buf.clear();
        buf.extend(nodes.iter().map(|l| local[*l as usize]));
        if flip && matches!(shape, ElemShape::Tri | ElemShape::Quad | ElemShape::Polygon) && buf.len() > 1 {
            buf[1..].reverse();
        }
        pb.push(shape, &buf);
    }
    let mut out = pb.finish();
    if max_shift > 0.0 {
        let mut here: Vec<Point3> = Vec::with_capacity(out.local_len());
        for l in 0..out.local_len() as u32 {
            let k = out.key(l).ok_or_else(|| corr(source, target, "local index out of range"))?;
            here.push(*img.get(&k).ok_or_else(|| corr(source, target, format!("node {k:?} has no image")))?);
        }
        morph_face(t, ps, &mut out, here, df)?;
    }
    Ok(out)
}

/// The patches of a volume copy job, children first and the volume last (the order the driver
/// merges them in): every child the root claims is copied onto the image the correspondence gives
/// (it must be exactly the member's claimed children), then the volume patch.
///
/// **Closure check.** Every node the root's volume patch references (boundary nodes owned by
/// faces, edges and vertices) must exist in `ps` at the image position within `tol`, so a member
/// whose neighbours were generated differently is refused here, with
/// [`SchemeError::CopyMismatch`], and the driver generates it by its own scheme instead.
#[allow(clippy::too_many_arguments)]
pub fn copy_volume_patches(
    t: &dyn TopologyView,
    ps: &PatchSet,
    class: &CopyClass,
    m: &CopyMember,
    claimed_root: &[Target],
    claimed_member: &[Target],
    intervals: &dyn Fn(EntityId) -> Option<u32>,
    tol: f64,
) -> Result<Vec<Patch>> {
    let last = m.constraints.last().copied().unwrap_or(ConstraintId(0));
    let mismatch = |reason: String| SchemeError::CopyMismatch { constraint: last, reason };
    let (root, member) = (class.root, m.target);
    let maps = volume_maps_for(t, root, member, &m.vertex_map, &m.from_root)?;
    let face_of: BTreeMap<EntityId, EntityId> = maps.faces.iter().copied().collect();
    let edge_of: BTreeMap<EntityId, EntityId> = maps.edges.iter().map(|e| (e.0, e.1)).collect();
    let mut want: Vec<Target> = Vec::with_capacity(claimed_root.len());
    let mut out: Vec<Patch> = Vec::with_capacity(claimed_root.len() + 1);
    for &c in claimed_root {
        let image = match c {
            Target::Surface(f) => face_of.get(&f).map(|g| Target::Surface(*g)),
            Target::Curve(e) => edge_of.get(&e).map(|g| Target::Curve(*g)),
            _ => None,
        }
        .ok_or_else(|| mismatch(format!("the claimed child {c:?} of the root has no image")))?;
        want.push(image);
        out.push(copy_patch_with(t, ps, c, image, &m.from_root, &m.vertex_map, intervals, true)?);
    }
    let (mut a, mut b) = (want.clone(), claimed_member.to_vec());
    a.sort_unstable();
    b.sort_unstable();
    if a != b {
        return Err(mismatch("the member claims other children than the images of the root's".into()));
    }
    // The closure: boundary nodes of the root's volume patch exist at the image positions. The
    // member's own claimed children were just made, so look in both.
    let src = ps.get(root).ok_or_else(|| mismatch(format!("root {root:?} has no patch")))?;
    let mut main = copy_patch_with(t, ps, root, member, &m.from_root, &m.vertex_map, intervals, false)?;
    let km = KeyMapper::new(t, root, member, &m.vertex_map, &m.from_root, intervals, &[])?;
    let find = |k: NodeKey| -> Option<Point3> {
        ps.point(k).or_else(|| out.iter().find_map(|p| p.nodes.iter().find(|n| n.key == k).map(|n| n.point)))
    };
    for r in &src.refs {
        let k = km.map(*r)?;
        let want = m.from_root.apply_point(ps.point(*r).ok_or_else(|| mismatch(format!("reference {r:?} of the root is not generated")))?);
        let got = find(k).ok_or_else(|| mismatch(format!("image node {k:?} of {r:?} does not exist")))?;
        if (got - want).norm() > tol {
            return Err(mismatch(format!("node {k:?} is {:.3e} away from the image of {r:?}", (got - want).norm())));
        }
    }
    // A volume copy keeps the node order of its source.
    main.notes.clear();
    out.push(main);
    Ok(out)
}

/// True if elements oriented with the source normal, once mapped, point against the target
/// normal (`det(M) M n_s . n_t < 0`).
pub(crate) fn orientation_flip(t: &dyn TopologyView, s: EntityId, d: EntityId, g: &Transform) -> Result<bool> {
    let ps = t.face_outline(s).first().copied().ok_or_else(|| SchemeError::Input(format!("face {s} has no outline")))?;
    let ns = geom::face_normal(t, s, ps)?;
    // Target normal at the image of the same point (matters for curved faces).
    let nd = geom::face_normal(t, d, g.apply_point(ps))?;
    let m = g.apply_vector(ns) * g.det().signum();
    Ok(m.dot(nd) < 0.0)
}

/// Canonical element list: flat key storage and element ranges sorted by their key lists.
type Canon = (Vec<NodeKey>, Vec<(usize, usize)>);

/// Elements in a comparable form. Surface elements (`Tri`, `Quad`, `Polygon`) keep their
/// cyclic orientation: they are rotated to start at the smallest key, after reversing the cycle
/// when `flip` (the copy reverses orientation); other elements are compared as key sets.
fn canonical_elements(p: &Patch, map: &dyn Fn(NodeKey) -> Result<NodeKey>, flip: bool) -> Result<Canon> {
    let mut keys: Vec<NodeKey> = Vec::new();
    let mut ends: Vec<usize> = Vec::with_capacity(p.elements.len());
    for (shape, nodes) in p.elements.iter() {
        let start = keys.len();
        for &l in nodes {
            let k =
                p.key(l).ok_or_else(|| SchemeError::InvalidPatch { target: p.target, reason: format!("local index {l} out of range") })?;
            keys.push(map(k)?);
        }
        let el = &mut keys[start..];
        if matches!(shape, ElemShape::Tri | ElemShape::Quad | ElemShape::Polygon) && !el.is_empty() {
            if flip {
                el[1..].reverse();
            }
            let lo = el.iter().enumerate().min_by_key(|(_, k)| **k).map_or(0, |(i, _)| i);
            el.rotate_left(lo);
        } else {
            el.sort_unstable();
        }
        ends.push(keys.len());
    }
    let mut ranges: Vec<(usize, usize)> = ends
        .iter()
        .scan(0, |s, &e| {
            let r = (*s, e);
            *s = e;
            Some(r)
        })
        .collect();
    ranges.sort_unstable_by(|a, b| keys[a.0..a.1].cmp(&keys[b.0..b.1]));
    Ok((keys, ranges))
}

/// Check that the patch of `m.target` equals the image of the class root's patch: the same
/// node keys at `from_root(p)` within `tol`, and the same elements by key with the same cyclic
/// orientation (the root's surface elements reversed when the copy reverses orientation, as the
/// copy generator does). Used for members that a parent writes (claimed) instead of the
/// driver. The constraint reported on failure is the last one on the member's path.
pub fn verify_copy(t: &dyn TopologyView, ps: &PatchSet, class: &CopyClass, m: &CopyMember, tol: f64) -> Result<()> {
    let last = m.constraints.last().copied().unwrap_or(ConstraintId(0));
    let mismatch = |reason: String| SchemeError::CopyMismatch { constraint: last, reason };
    let src = ps.get(class.root).ok_or_else(|| mismatch(format!("root {:?} has no patch", class.root)))?;
    let dst = ps.get(m.target).ok_or_else(|| mismatch(format!("{:?} has no patch", m.target)))?;
    let n_of = |e: EntityId| ps.get(Target::Curve(e)).map(|p| p.nodes.len() as u32 + 1);
    let km = KeyMapper::new(t, class.root, m.target, &m.vertex_map, &m.from_root, &n_of, &class.slits)?;
    // Along a morphed path the image is only as exact as the sum of its shifts; elsewhere `tol` holds.
    let tol = tol + m.max_shift;
    for n in &src.nodes {
        let k = km.map(n.key)?;
        let want = m.from_root.apply_point(n.point);
        let got = ps.point(k).ok_or_else(|| mismatch(format!("image node {k:?} of {:?} does not exist", n.key)))?;
        if (got - want).norm() > tol {
            return Err(mismatch(format!("node {k:?} is {:.3e} away from the image of {:?}", (got - want).norm(), n.key)));
        }
    }
    if src.nodes.len() != dst.nodes.len() {
        return Err(mismatch(format!("{} nodes against {} in the root", dst.nodes.len(), src.nodes.len())));
    }
    let flip = match (class.root, m.target) {
        (Target::Surface(sf), Target::Surface(df)) => orientation_flip(t, sf, df, &m.from_root)?,
        _ => false,
    };
    let a = canonical_elements(src, &|k| km.map(k), flip)?;
    let b = canonical_elements(dst, &|k| Ok(k), false)?;
    let same = a.1.len() == b.1.len() && a.1.iter().zip(&b.1).all(|(x, y)| a.0[x.0..x.1] == b.0[y.0..y.1]);
    if !same {
        return Err(mismatch(format!("element connectivity or orientation differs ({} elements against {})", b.1.len(), a.1.len())));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    //! The morph of a member and the tolerance of `verify_copy` (face-sets design 5.0): two bricks,
    //! `A = [0,1] x [0,1] x [0,1]` and `B = [0,1+d] x [3,4] x [0,1]`, and the copy of the face `z = 0`
    //! of `A` onto that of `B` under the translation by `(0, 3, 0)`. The `+x` edge of `B` is `d` away
    //! from the image of that of `A`.
    use super::*;
    use crate::patch::PatchBuilder;
    use crate::problem::CopyReason;
    use sm_geom_api::Interval;
    use sm_topo_api::CellComplex;
    use sm_topo_api::fixtures::{BrickIds, brick, with_op};

    /// Intervals per edge of the grids below.
    const N: u32 = 4;

    struct Setup {
        topo: CellComplex,
        a: BrickIds,
        b: BrickIds,
        shift: Transform,
        vm: Vec<(EntityId, EntityId)>,
    }

    fn setup(d: f64) -> Setup {
        let mut topo = CellComplex::new();
        let (a, b) = with_op(&mut topo, sm_topo_api::OpId(1), |t| {
            Ok((brick(t, Point3::new(0.0, 0.0, 0.0), [1.0, 1.0, 1.0])?, brick(t, Point3::new(0.0, 3.0, 0.0), [1.0 + d, 1.0, 1.0])?))
        })
        .expect("bricks");
        // The corners of the face z = 0 are the vertices `i + 2j`.
        let vm = (0..4).map(|k| (a.vertices[k], b.vertices[k])).collect();
        Setup { topo, a, b, shift: Transform::translation(Vector3::new(0.0, 3.0, 0.0)), vm }
    }

    /// The vertex nodes, the nodes of the four edges (`N - 1` each, at the uniform fractions of their own
    /// curve) of the face `z = 0` of the brick, in a patch set; returns the key of every grid point
    /// `(i, j)` of the face (`N + 1` squared).
    fn boundary(ps: &mut PatchSet, topo: &CellComplex, ids: &BrickIds) -> Vec<NodeKey> {
        for k in 0..4 {
            assert!(ps.add_vertex_node(NodeKey::vertex(ids.vertices[k]), geom::vertex_point(topo, ids.vertices[k]).expect("vertex")));
        }
        // x-edges `j` (k = 0) and y-edges `4 + i`.
        for e in [ids.edges[0], ids.edges[1], ids.edges[4], ids.edges[5]] {
            let mut p = Patch::new(Target::Curve(e));
            for k in 1..N {
                let pt = geom::edge_point(topo, e, f64::from(k) / f64::from(N)).expect("edge point");
                p.nodes.push(PatchNode::new(NodeKey::new(e, k), pt, Param::None));
            }
            ps.insert(p).expect("edge patch");
        }
        let mut keys = Vec::new();
        let mut inner = 0u32;
        for j in 0..=N {
            for i in 0..=N {
                keys.push(match (i, j) {
                    (0 | N, 0 | N) => NodeKey::vertex(ids.vertices[usize::from(i == N) + 2 * usize::from(j == N)]),
                    (_, 0) => NodeKey::new(ids.edges[0], i),
                    (_, N) => NodeKey::new(ids.edges[1], i),
                    (0, _) => NodeKey::new(ids.edges[4], j),
                    (N, _) => NodeKey::new(ids.edges[5], j),
                    _ => {
                        inner += 1;
                        NodeKey::new(ids.faces[4], inner - 1)
                    }
                });
            }
        }
        keys
    }

    /// The grid patch of the face `z = 0`: `N x N` quads (or two triangles each) over `keys`, the
    /// interior nodes at the uniform positions of the face.
    fn face_patch(topo: &CellComplex, ids: &BrickIds, keys: &[NodeKey], triangles: bool) -> Patch {
        let f = ids.faces[4];
        let mut b = PatchBuilder::new(Target::Surface(f));
        let at = |i: u32, j: u32| keys[(j * (N + 1) + i) as usize];
        let mut local: BTreeMap<NodeKey, u32> = BTreeMap::new();
        for j in 0..=N {
            for i in 0..=N {
                let k = at(i, j);
                let id = if k.owner == f {
                    let (x, y) =
                        (ids.min.x + ids.size[0] * f64::from(i) / f64::from(N), ids.min.y + ids.size[1] * f64::from(j) / f64::from(N));
                    b.node(k, Point3::new(x, y, ids.min.z), Param::None)
                } else {
                    b.refer(k)
                };
                local.insert(k, id);
            }
        }
        let _ = topo;
        for j in 0..N {
            for i in 0..N {
                let q = [local[&at(i, j)], local[&at(i + 1, j)], local[&at(i + 1, j + 1)], local[&at(i, j + 1)]];
                if triangles {
                    b.push(ElemShape::Tri, &[q[0], q[1], q[2]]);
                    b.push(ElemShape::Tri, &[q[0], q[2], q[3]]);
                } else {
                    b.push(ElemShape::Quad, &q);
                }
            }
        }
        b.finish()
    }

    fn intervals(_: EntityId) -> Option<u32> {
        Some(N)
    }

    /// Both boundaries and the root patch in a set.
    fn world(s: &Setup, triangles: bool) -> (PatchSet, Vec<NodeKey>, Vec<NodeKey>) {
        let mut ps = PatchSet::new();
        let ka = boundary(&mut ps, &s.topo, &s.a);
        let kb = boundary(&mut ps, &s.topo, &s.b);
        ps.insert(face_patch(&s.topo, &s.a, &ka, triangles)).expect("root patch");
        (ps, ka, kb)
    }

    fn morph(s: &Setup, ps: &PatchSet, shift: f64) -> Result<Patch> {
        copy_patch_fit(
            &s.topo,
            ps,
            Target::Surface(s.a.faces[4]),
            Target::Surface(s.b.faces[4]),
            &s.shift,
            &s.vm,
            &intervals,
            false,
            shift,
            &[],
        )
    }

    #[test]
    fn a_morphed_face_has_its_boundary_on_its_own_edges_and_a_harmonic_interior() {
        let d = 0.05;
        let s = setup(d);
        let (ps, ka, kb) = world(&s, false);
        let out = morph(&s, &ps, d).unwrap_or_else(|e| panic!("{e}"));
        // The boundary references are the nodes of B's own edges, at B's own positions.
        for r in &out.refs {
            assert!(kb.contains(r), "{r:?}");
            assert!(ps.point(*r).is_some());
        }
        assert_eq!(out.refs.len(), ka.iter().filter(|k| k.owner != s.a.faces[4]).count());
        // The boundary data are linear in x (node i sits at i/4 on A and at i(1+d)/4 on B), so the
        // harmonic extension is linear too: interior node (i, j) moves by d i / 4 along x and not along y.
        // Twenty sweeps on this grid are within 1e-3 of that limit (the sweep matrix has radius 0.71).
        assert_eq!(out.nodes.len(), 9);
        for (m, n) in out.nodes.iter().enumerate() {
            let (i, j) = (m as u32 % 3 + 1, m as u32 / 3 + 1);
            let want = Point3::new(f64::from(i) / f64::from(N), 3.0 + f64::from(j) / f64::from(N), 0.0);
            let moved = n.point - want;
            assert!(moved.y.abs() < 1e-15 && moved.z.abs() < 1e-15, "{moved:?}");
            let line = d * f64::from(i) / f64::from(N);
            assert!(moved.x > 0.0 && moved.x < d, "maximum principle: {}", moved.x);
            assert!((moved.x - line).abs() < 2e-3 * d, "node ({i},{j}): moved {} against the harmonic {line}", moved.x);
        }
        // Run twice: the same bits (fixed sweep order, no reductions).
        let again = morph(&s, &ps, d).expect("again");
        let bits = |p: &Patch| p.nodes.iter().map(|n| [n.point.x.to_bits(), n.point.y.to_bits(), n.point.z.to_bits()]).collect::<Vec<_>>();
        assert_eq!(bits(&out), bits(&again));
    }

    #[test]
    fn a_member_without_a_morph_is_the_plain_translation() {
        let s = setup(0.0);
        let (ps, _, _) = world(&s, false);
        let plain =
            copy_patch_with(&s.topo, &ps, Target::Surface(s.a.faces[4]), Target::Surface(s.b.faces[4]), &s.shift, &s.vm, &intervals, false)
                .expect("plain");
        for (m, n) in plain.nodes.iter().enumerate() {
            let src = &ps.get(Target::Surface(s.a.faces[4])).expect("root").nodes[m];
            assert_eq!(n.point, s.shift.apply_point(src.point));
        }
        // With a shift but equal boundaries the interior does not move either.
        let morphed = morph(&s, &ps, 1e-3).expect("morph");
        for (p, q) in plain.nodes.iter().zip(&morphed.nodes) {
            assert!((p.point - q.point).norm() < 1e-14);
        }
    }

    #[test]
    fn a_morph_that_spoils_an_element_is_refused() {
        // B is a fifth as wide: the right isoceles triangles of A (smallest angle 45 degrees) get legs
        // 0.05 and 0.25, so 11 degrees, which is under half of what they had.
        let s = setup(-0.8);
        let (ps, _, _) = world(&s, true);
        let e = morph(&s, &ps, 0.8).expect_err("spoiled");
        assert!(e.to_string().contains("spoils element"), "{e}");
        // The same morph over quads (right angles stay right angles) is fine.
        let (ps, _, _) = world(&s, false);
        morph(&s, &ps, 0.8).expect("quads stay quads");
    }

    #[test]
    fn a_morphed_curve_keeps_its_parameters_on_its_own_curve() {
        let s = setup(0.5);
        // The x-edge at y = 0, z = 0 of A (length 1) and of B (length 1.5), run the same way.
        let (ea, eb) = (s.a.edges[0], s.b.edges[0]);
        let mut ps = PatchSet::new();
        let mut p = Patch::new(Target::Curve(ea));
        for (k, x) in [(1u32, 0.25), (2, 0.5), (3, 0.9)] {
            p.nodes.push(PatchNode::new(NodeKey::new(ea, k), Point3::new(x, 0.0, 0.0), Param::None));
        }
        ps.insert(p).expect("root");
        let vm = [(s.a.vertices[0], s.b.vertices[0]), (s.a.vertices[1], s.b.vertices[1])];
        let out = copy_patch_fit(&s.topo, &ps, Target::Curve(ea), Target::Curve(eb), &s.shift, &vm, &|_| Some(4), false, 0.5, &[])
            .expect("morph");
        for (n, x) in out.nodes.iter().zip([0.25, 0.5, 0.9]) {
            assert!((n.point - Point3::new(1.5 * x, 3.0, 0.0)).norm() < 1e-14, "{:?}", n.point);
        }
        // Run the other way (the image of the start vertex is the end of B's edge): fractions are mirrored,
        // and the key index runs the other way.
        let vm = [(s.a.vertices[0], s.b.vertices[1]), (s.a.vertices[1], s.b.vertices[0])];
        let out = copy_patch_fit(&s.topo, &ps, Target::Curve(ea), Target::Curve(eb), &s.shift, &vm, &|_| Some(4), false, 0.5, &[])
            .expect("morph");
        for (n, (k, x)) in out.nodes.iter().zip([(3u32, 0.25), (2, 0.5), (1, 0.9)]) {
            assert_eq!(n.key, NodeKey::new(eb, k));
            assert!((n.point - Point3::new(1.5 * (1.0 - x), 3.0, 0.0)).norm() < 1e-14, "{:?}", n.point);
        }
    }

    /// A member that is the exact image of its root shifted by `eps` along x.
    fn shifted_member(s: &Setup, ps: &mut PatchSet, eps: f64, ka: &[NodeKey]) -> CopyClass {
        let mut p =
            copy_patch_with(&s.topo, ps, Target::Surface(s.a.faces[4]), Target::Surface(s.b.faces[4]), &s.shift, &s.vm, &intervals, false)
                .expect("copy");
        for n in &mut p.nodes {
            n.point = n.point + Vector3::new(eps, 0.0, 0.0);
        }
        let _ = ka;
        ps.insert(p).expect("member");
        CopyClass { root: Target::Surface(s.a.faces[4]), members: Vec::new(), slits: Vec::new() }
    }

    fn member(s: &Setup, max_shift: f64) -> CopyMember {
        CopyMember {
            target: Target::Surface(s.b.faces[4]),
            from_root: s.shift,
            vertex_map: s.vm.clone(),
            mode: crate::plan::CopyMode::Verify,
            constraints: vec![ConstraintId(7)],
            max_shift,
        }
    }

    /// An exact copy that is off by 3.4e-4 still fails; along a morphed path of at least that shift it
    /// passes; one more than the shift and the tolerance fails again.
    #[test]
    fn verify_copy_is_loosened_by_the_shift_of_a_morphed_path_and_only_by_that() {
        let _ = CopyReason::User;
        let eps = 3.4e-4;
        for (offset, max_shift, ok) in [
            (eps, 0.0, false),
            (eps, eps / 2.0, false),
            (eps, eps, true),
            (eps, 10.0 * eps, true),
            (eps + 2e-9, eps, false),
            (eps + 0.5e-9, eps, true),
            (0.0, 0.0, true),
        ] {
            let s = setup(0.0);
            let (mut ps, ka, _) = world(&s, false);
            let class = shifted_member(&s, &mut ps, offset, &ka);
            let r = verify_copy(&s.topo, &ps, &class, &member(&s, max_shift), 1e-9);
            assert_eq!(r.is_ok(), ok, "offset {offset:e}, max_shift {max_shift:e}: {r:?}");
            if let Err(e) = r {
                assert!(e.to_string().contains("away from the image"), "{e}");
            }
        }
    }

    /// A curve of varying speed: nodes at equal normalised arc length of one ellipse arc land at
    /// equal normalised arc length of another, and the uniform-speed test tells a circle from an ellipse.
    #[test]
    fn an_ellipse_member_gets_equal_arc_length_spacing() {
        use sm_geom_api::{Circle, Ellipse, Frame, Interval, ParametricCurve};
        use sm_topo_api::Sense;
        let fr = Frame::at(sm_core::Point3::new(0.0, 0.0, 0.0));
        let ell = Ellipse::new(fr, 3.0, 1.0).unwrap();
        let ell2 = Ellipse::new(fr, 3.3, 1.1).unwrap();
        let circ = Circle::new(fr, 2.0).unwrap();
        let range = Interval::new(0.0, 2.0);
        assert!(uniform_speed(&circ, range), "a circle is uniform");
        assert!(!uniform_speed(&ell, range), "an ellipse is not");
        for sense in [Sense::Forward, Sense::Reversed] {
            let (la, lb) = (ell.length(range, 1e-13).unwrap(), ell2.length(range, 1e-13).unwrap());
            // Node k of 8 at arc length k/8 of the root edge, mapped to the other edge.
            let mut prev = 0.0;
            for k in 1..8 {
                let s = f64::from(k) / 8.0;
                let u = param_at_arc(&ell, range, sense, la, s * la, 1e-13 * la).unwrap();
                assert!((arc_to(&ell, range, sense, u, 1e-13 * la).unwrap() / la - s).abs() < 1e-12);
                let ub = param_at_arc(&ell2, range, sense, lb, s * lb, 1e-13 * lb).unwrap();
                let sb = arc_to(&ell2, range, sense, ub, 1e-13 * lb).unwrap() / lb;
                assert!((sb - s).abs() < 1e-12, "{sense:?} k={k}: {sb} against {s}");
                // The parameter fraction would not do: an ellipse is not uniform.
                let frac = (ub - range.lo) / (range.hi - range.lo);
                let frac = if sense == Sense::Forward { frac } else { 1.0 - frac };
                if k == 1 {
                    assert!(
                        (frac - s).abs() > 1e-3,
                        "the parameter fraction {frac} is the arc length {s}: the curve is too tame for the test"
                    );
                }
                assert!(sb > prev);
                prev = sb;
            }
        }
    }

    /// Two open edges on the given curves: the start vertex of an edge is the point of its range end that
    /// its sense calls the start. Returns the edges and their vertices (start, end).
    #[allow(clippy::type_complexity)]
    fn two_arcs(
        a: (sm_geom_api::CurveDef, Interval, sm_topo_api::Sense),
        b: (sm_geom_api::CurveDef, Interval, sm_topo_api::Sense),
    ) -> (CellComplex, [EntityId; 2], [[EntityId; 2]; 2]) {
        use sm_topo_api::{CurveCarrier, Sense, TopologyEdit};
        let mut topo = CellComplex::new();
        let out = with_op(&mut topo, sm_topo_api::OpId(1), |t| {
            let mut edges = Vec::new();
            let mut verts = Vec::new();
            for (def, range, sense) in [a.clone(), b.clone()] {
                let pt = |u: f64| match &def {
                    sm_geom_api::CurveDef::Ellipse(x) => sm_geom_api::ParametricCurve::eval(x, u),
                    sm_geom_api::CurveDef::Circle(x) => sm_geom_api::ParametricCurve::eval(x, u),
                    sm_geom_api::CurveDef::Line(x) => sm_geom_api::ParametricCurve::eval(x, u),
                    other => panic!("not a curve of this test: {other:?}"),
                };
                let (u0, u1) = if sense == Sense::Forward { (range.lo, range.hi) } else { (range.hi, range.lo) };
                let (v0, v1) = (t.make_vertex(pt(u0))?, t.make_vertex(pt(u1))?);
                let curve = t.shapes_mut()?.add_curve(def.clone())?;
                edges.push(t.make_edge(v0, v1, Some(CurveCarrier { curve, range, sense }))?);
                verts.push([v0, v1]);
            }
            Ok((edges, verts))
        })
        .expect("edges");
        (topo, [out.0[0], out.0[1]], [out.1[0], out.1[1]])
    }

    /// Run `morph_curve` through `copy_patch_fit` with `max_shift > 0`: root nodes at the given curve
    /// parameters of the root edge, the member running the same way as the root (`same`) or not.
    fn morph_arcs(topo: &CellComplex, e: [EntityId; 2], v: [[EntityId; 2]; 2], root_points: &[Point3], same: bool) -> Vec<Point3> {
        let mut ps = PatchSet::new();
        let mut p = Patch::new(Target::Curve(e[0]));
        for (k, pt) in root_points.iter().enumerate() {
            p.nodes.push(PatchNode::new(NodeKey::new(e[0], k as u32 + 1), *pt, Param::None));
        }
        ps.insert(p).expect("root");
        let vm = if same { [(v[0][0], v[1][0]), (v[0][1], v[1][1])] } else { [(v[0][0], v[1][1]), (v[0][1], v[1][0])] };
        let n = root_points.len() as u32 + 1;
        let shift = Transform::translation(Vector3::new(0.0, 5.0, 0.0));
        let out = copy_patch_fit(topo, &ps, Target::Curve(e[0]), Target::Curve(e[1]), &shift, &vm, &|_| Some(n), false, 0.5, &[])
            .unwrap_or_else(|e| panic!("{e}"));
        out.nodes.iter().map(|x| x.point).collect()
    }

    /// Arc length from the start of the edge (range, sense) to the parameter `u`, normalised by the edge length.
    fn arc_fraction(c: &dyn sm_geom_api::ParametricCurve, r: Interval, sense: sm_topo_api::Sense, u: f64) -> f64 {
        let part = |lo: f64, hi: f64| if hi > lo { c.length(Interval::new(lo, hi), 1e-14).expect("length") } else { 0.0 };
        let total = part(r.lo, r.hi);
        let to = if sense == sm_topo_api::Sense::Forward { part(r.lo, u) } else { part(u, r.hi) };
        to / total
    }

    /// The parameter of `p` on a curve of the test, next to `range` (the projection is in the principal range).
    fn param_near(c: &dyn sm_geom_api::ParametricCurve, p: Point3, range: Interval) -> f64 {
        let mut u = c.project(p, Some(0.5 * (range.lo + range.hi))).expect("projection").t;
        if let Some(period) = c.domain().period {
            while u > range.hi + 1e-9 {
                u -= period;
            }
            while u < range.lo - 1e-9 {
                u += period;
            }
        }
        u
    }

    /// The arc-length arm of `morph_curve` (a curve of varying speed): on non-closed ellipse arcs of two
    /// different ellipses, whose ranges straddle the point where the projection wraps, every member node lies
    /// on the member curve at the normalised arc length of its root node (or one minus it when the member
    /// runs the other way), for each sense of each edge. The parameter fraction would be far from that.
    #[test]
    fn a_morphed_ellipse_arc_keeps_the_normalised_arc_length_of_its_nodes() {
        use sm_geom_api::{CurveDef, Ellipse, Frame, ParametricCurve};
        use sm_topo_api::Sense;
        let e1 = Ellipse::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), 3.0, 1.0).expect("ellipse");
        let e2 = Ellipse::new(Frame::at(Point3::new(0.0, 5.0, 0.0)), 3.3, 1.1).expect("ellipse");
        // Ranges inside the principal range of the projection, across it and past 2 pi, where the projection
        // comes back a period away from the edge (above or below) and the arm must wrap it.
        let ranges = [
            (Interval::new(-1.0, 1.2), Interval::new(-0.8, 1.1), [-0.7, -0.1, 0.4, 1.0]),
            (Interval::new(2.6, 3.9), Interval::new(2.5, 3.7), [2.8, 3.1, 3.4, 3.7]),
            (Interval::new(6.5, 7.8), Interval::new(6.4, 7.6), [6.7, 7.0, 7.3, 7.6]),
        ];
        let mut far_from_the_parameter = false;
        let senses = [
            (Sense::Forward, Sense::Forward, true),
            (Sense::Forward, Sense::Forward, false),
            (Sense::Reversed, Sense::Forward, true),
            (Sense::Forward, Sense::Reversed, false),
            (Sense::Reversed, Sense::Reversed, true),
            (Sense::Reversed, Sense::Reversed, false),
        ];
        for ((r1, r2, us), (s1, s2, same)) in ranges.into_iter().flat_map(|r| senses.into_iter().map(move |c| (r, c))) {
            let (topo, e, v) = two_arcs((CurveDef::Ellipse(e1.clone()), r1, s1), (CurveDef::Ellipse(e2.clone()), r2, s2));
            let root: Vec<Point3> = us.iter().map(|u| e1.eval(*u)).collect();
            let got = morph_arcs(&topo, e, v, &root, same);
            assert_eq!(got.len(), us.len());
            for (u, p) in us.iter().zip(&got) {
                let s_root = arc_fraction(&e1, r1, s1, *u);
                let want = if same { s_root } else { 1.0 - s_root };
                let ub = param_near(&e2, *p, r2);
                assert!((e2.eval(ub) - *p).norm() < 1e-12, "{s1:?} {s2:?} same={same}: the node is off the member curve");
                let have = arc_fraction(&e2, r2, s2, ub);
                assert!((have - want).abs() < 1e-12, "{s1:?} {s2:?} same={same} u={u}: arc length {have} against {want}");
                // The parameter fraction, as a line or a circle would use it.
                let frac = (ub - r2.lo) / (r2.hi - r2.lo);
                let frac = if s2 == Sense::Forward { frac } else { 1.0 - frac };
                far_from_the_parameter |= (frac - want).abs() > 1e-3;
            }
        }
        assert!(far_from_the_parameter, "the parameter fraction is the arc length: the ellipse is too tame for the test");
    }

    /// Lines and circle arcs have uniform speed: the arm is not taken, the node is the point at the parameter
    /// fraction of the root node (the bits of the plan before the arc-length arm).
    #[test]
    fn a_morphed_line_or_circle_arc_keeps_the_bits_of_the_parameter_fraction() {
        use sm_geom_api::{Circle, CurveDef, Frame, Line};
        use sm_topo_api::Sense;
        let line = |o: Point3, d: Vector3| CurveDef::Line(Line::new(o, d).expect("line"));
        let circle = |c: Point3, r: f64| CurveDef::Circle(Circle::new(Frame::at(c), r).expect("circle"));
        let cases = [
            (
                line(Point3::new(0.0, 0.0, 0.0), Vector3::new(1.0, 0.0, 0.0)),
                Interval::new(0.0, 1.0),
                line(Point3::new(0.0, 5.0, 0.0), Vector3::new(1.0, 0.1, 0.0)),
                Interval::new(0.0, 1.5),
            ),
            (
                circle(Point3::new(0.0, 0.0, 0.0), 2.0),
                Interval::new(0.2, 1.5),
                circle(Point3::new(0.0, 5.0, 0.0), 2.5),
                Interval::new(0.2, 1.4),
            ),
        ];
        for (a, ra, b, rb) in cases {
            for (s1, s2, same) in [
                (Sense::Forward, Sense::Forward, true),
                (Sense::Reversed, Sense::Forward, false),
                (Sense::Forward, Sense::Reversed, true),
                (Sense::Reversed, Sense::Reversed, false),
            ] {
                let (topo, e, v) = two_arcs((a.clone(), ra, s1), (b.clone(), rb, s2));
                let root: Vec<Point3> = [0.15, 0.4, 0.55, 0.9].iter().map(|f| geom::edge_point(&topo, e[0], *f).expect("point")).collect();
                let got = morph_arcs(&topo, e, v, &root, same);
                let (cs, ccs) = geom::edge_curve(&topo, e[0]).expect("curve");
                let mid = geom::edge_param(&ccs, 0.5);
                for (p, q) in root.iter().zip(&got) {
                    let u = cs.project(*p, Some(mid)).expect("projection").t;
                    let s = edge_fraction(&ccs, u);
                    let want = geom::edge_point(&topo, e[1], if same { s } else { 1.0 - s }).expect("point");
                    let bits = |x: Point3| [x.x.to_bits(), x.y.to_bits(), x.z.to_bits()];
                    assert_eq!(bits(*q), bits(want), "{s1:?} {s2:?} same={same}");
                }
            }
        }
    }
}
