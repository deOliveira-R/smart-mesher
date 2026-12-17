//! Copy constraints: correspondence construction, the built-in copy generator (user copy,
//! mirror, deck pairs, sweep targets) at curve and surface level, and the post-generation
//! verification of members that another job writes. Transform algebra is `sm_core::Transform`
//! (`compose`, `inverse`); this module keeps only the index-map helpers.

use crate::error::{Result, SchemeError};
use crate::geom;
use crate::patch::{ElemShape, Elements, NodeGrid, Patch, PatchNode, PatchSet};
use crate::plan::{CopyClass, CopyMember};
use crate::problem::{ConstraintId, CopyConstraint};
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
    edge_map_for(t, c.source, c.target, &c.vertex_map, &c.transform)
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
    let (Target::Surface(s), Target::Surface(d)) = (source, target) else {
        return Err(corr(source, target, "edge maps exist for surface copies only"));
    };
    let vm: BTreeMap<EntityId, EntityId> = vertex_map.iter().copied().collect();
    let mut out: Vec<(EntityId, EntityId, bool)> = Vec::new();
    for e in t.face_edges(s) {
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
}

impl KeyMapper {
    fn new(
        t: &dyn TopologyView,
        source: Target,
        target: Target,
        vertex_map: &[(EntityId, EntityId)],
        transform: &Transform,
        intervals: &dyn Fn(EntityId) -> Option<u32>,
    ) -> Result<Self> {
        let (Some(s_ent), Some(d_ent)) = (source.entity(), target.entity()) else {
            return Err(corr(source, target, "groups cannot be copied"));
        };
        let vm: BTreeMap<EntityId, EntityId> = vertex_map.iter().copied().collect();
        let mut em: BTreeMap<EntityId, (EntityId, bool, u32)> = BTreeMap::new();
        let mut fm: BTreeMap<EntityId, EntityId> = BTreeMap::new();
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
                for (e, f, same) in edge_map_for(t, source, target, vertex_map, transform)? {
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
        Ok(Self { source, target, s_ent, d_ent, vm, em, fm })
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
    copy_patch_fit(t, ps, source, target, transform, vertex_map, intervals, keep_params, 0.0)
}

/// [`copy_patch_with`] for a member whose path from the class root holds a morph: `max_shift` is
/// [`CopyMember::max_shift`] (0: a plain copy, byte for byte as before).
///
/// With `max_shift > 0` the patch is the image of the root's under `transform` (face-sets design
/// section 5.0), then corrected against the target's own boundary, which was generated first:
/// - a **curve** keeps the root's normalised parameters, now on the target's own curve;
/// - a **face** moves every node of the root's boundary to the node of the same key on the
///   target's own edges, and the interior follows by [`MORPH_SWEEPS`] Jacobi sweeps of the graph
///   Laplacian over the elements, in node order. Every element must keep its orientation and at
///   least half of its smallest angle, else the copy fails with [`SchemeError::CopyMismatch`].
///
/// # Errors
/// As [`copy_patch_with`]; and the morph failures above, a morphed closed curve, a morphed face
/// that claims children, and a boundary node of the target that is not generated.
#[allow(clippy::too_many_arguments)]
pub fn copy_patch_fit(
    t: &dyn TopologyView,
    ps: &PatchSet,
    source: Target,
    target: Target,
    transform: &Transform,
    vertex_map: &[(EntityId, EntityId)],
    intervals: &dyn Fn(EntityId) -> Option<u32>,
    keep_params: bool,
    max_shift: f64,
) -> Result<Patch> {
    let src = ps.get(source).ok_or_else(|| corr(source, target, "source patch not generated"))?;
    let km = KeyMapper::new(t, source, target, vertex_map, transform, intervals)?;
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
            (Target::Surface(a), Target::Surface(b)) => morph_face(t, ps, src, &mut out, &km, transform, a, b)?,
            _ => return Err(corr(source, target, "only curves and faces can be morphed")),
        }
    }
    Ok(out)
}

/// Jacobi sweeps that spread the boundary correction of a morphed face into its interior.
pub const MORPH_SWEEPS: usize = 20;

/// Fraction of the edge `e` (from its start vertex) of the curve parameter `u`.
fn edge_fraction(cc: &sm_topo_api::CurveCarrier, u: f64) -> f64 {
    let (lo, hi) = (cc.range.lo, cc.range.hi);
    match cc.sense {
        sm_topo_api::Sense::Forward => (u - lo) / (hi - lo),
        sm_topo_api::Sense::Reversed => (hi - u) / (hi - lo),
    }
}

/// The nodes of a morphed curve member: each keeps the normalised parameter it has on the root
/// edge `a`, now on its own edge `b` (`same`: the member runs the same way as the root). The
/// parameter is uniform in the curve parameter, which is the arc length on a line and on a circle.
fn morph_curve(t: &dyn TopologyView, src: &Patch, out: &mut Patch, a: EntityId, b: EntityId, same: bool) -> Result<()> {
    let bad = |reason: String| corr(Target::Curve(a), Target::Curve(b), reason);
    if t.edge_ends(a).is_some_and(|(x, y)| x == y) || t.edge_ends(b).is_some_and(|(x, y)| x == y) {
        return Err(bad("a closed curve cannot be morphed".into()));
    }
    let (cs, ccs) = geom::edge_curve(t, a)?;
    let mid = geom::edge_param(&ccs, 0.5);
    for (i, n) in src.nodes.iter().enumerate() {
        let u = cs.project(n.point, Some(mid)).map_err(|e| bad(format!("node of edge {a}: {e}")))?.t;
        let s = edge_fraction(&ccs, u);
        out.nodes[i].point = geom::edge_point(t, b, if same { s } else { 1.0 - s })?;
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

/// The nodes of a morphed face member (see [`copy_patch_fit`]): `out` is the translated copy of `src`.
#[allow(clippy::too_many_arguments)]
fn morph_face(
    t: &dyn TopologyView,
    ps: &PatchSet,
    src: &Patch,
    out: &mut Patch,
    km: &KeyMapper,
    transform: &Transform,
    a: EntityId,
    b: EntityId,
) -> Result<()> {
    let bad = |reason: String| corr(Target::Surface(a), Target::Surface(b), reason);
    if src.nodes.iter().any(|n| n.key.owner != a) {
        return Err(bad("a face that claims children cannot be morphed".into()));
    }
    let (n, m) = (src.nodes.len(), src.refs.len());
    // The displacement of every local node: fixed on the boundary (the target's own node minus the
    // image of the root's), relaxed inside.
    let mut disp: Vec<Vector3> = vec![Vector3::default(); n + m];
    let mut here: Vec<Point3> = Vec::with_capacity(n + m);
    let mut want: Vec<Point3> = Vec::with_capacity(n + m);
    here.extend(out.nodes.iter().map(|x| x.point));
    for (j, r) in src.refs.iter().enumerate() {
        let from = ps.point(*r).ok_or_else(|| bad(format!("boundary node {r:?} of the root is not generated")))?;
        let k = km.map(*r)?;
        let own = ps.point(k).ok_or_else(|| bad(format!("boundary node {k:?} of the target is not generated")))?;
        let img = transform.apply_point(from);
        disp[n + j] = own - img;
        here.push(img);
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
    for (_, nodes) in src.elements.iter().filter(|e| surface(e.0)) {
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
    for (_, nodes) in src.elements.iter().filter(|e| surface(e.0)) {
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
    for (i, (shape, nodes)) in src.elements.iter().enumerate() {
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
    let km = KeyMapper::new(t, root, member, &m.vertex_map, &m.from_root, intervals)?;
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
    let km = KeyMapper::new(t, class.root, m.target, &m.vertex_map, &m.from_root, &n_of)?;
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
