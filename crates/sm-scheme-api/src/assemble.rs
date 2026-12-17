//! Assembled faces (face-sets design 1.3 and 4.5): the patch of a face written by a
//! [`SetCopy`] is the elements of its source faces, moved by the set copy's transform, with
//! every node key mapped through the key table below. Nothing is meshed here and no geometry is
//! derived: the partition, the vertex map and the chains are the record's.
//!
//! **The key table.** The face `F` owns the nodes that its contributors bring: first the
//! sources, in id order, then the `inner` edges, then the `inner` vertices, each in id order.
//! Contributor `j` gets a base `base_j`, with `base_0 = 0` and `base_{j+1} = base_j + span_j`,
//! where `span_j` is one more than the largest index of the nodes the contributor owns in its
//! patch (0 when it owns none; 1 for a vertex). A node `(c_j, k)` becomes `(F, base_j + k)`. The
//! bases come from the patches of the plan, which are the same for every thread count, so the
//! table is deterministic. A vertex of the vertex map becomes its target vertex, and the node
//! `k` of a source edge of a chain of length one becomes the node `k` of the target edge, counted
//! from the other end when the senses differ.

use crate::copy::same_direction;
use crate::error::{Result, SchemeError};
use crate::patch::{ElemShape, Patch, PatchBuilder, PatchSet};
use crate::problem::{ConstraintId, SetCopy};
use crate::target::{NodeKey, Target};
use sm_core::{EntityId, EntityKind};
use sm_mesh_api::Param;
use sm_topo_api::{TopologyView, TopologyViewExt};
use std::collections::BTreeMap;

/// The key table of a [`SetCopy`] (see the module text): where the node of a source, an inner
/// edge or an inner vertex of the set copy goes on the assembled face. Built by
/// [`GenCtx::set_keys`](crate::GenCtx::set_keys); a sweep reads its column ends from it.
#[derive(Debug)]
pub struct SetKeys {
    face: EntityId,
    base: BTreeMap<EntityId, u32>,
    vertex: BTreeMap<EntityId, EntityId>,
    /// Source edge -> (target edge, same sense, intervals of the target edge).
    edge: BTreeMap<EntityId, (EntityId, bool, u32)>,
    /// The set copy and its target, for error texts.
    bad: (ConstraintId, EntityId),
}

impl SetKeys {
    /// The node key on the assembled face of the node `k` of a source, inner edge or inner
    /// vertex, of a mapped vertex, or of a chain edge.
    ///
    /// # Errors
    /// [`SchemeError::CopyMismatch`] if `k` belongs to none of them or its index overflows.
    pub fn key(&self, k: NodeKey) -> Result<NodeKey> {
        let bad = self.bad.clone();
        self.map(k, &|r| SchemeError::CopyMismatch { constraint: bad.0, reason: format!("set copy to {}: {r}", bad.1) })
    }

    fn map(&self, k: NodeKey, mismatch: &dyn Fn(String) -> SchemeError) -> Result<NodeKey> {
        if let Some(b) = self.base.get(&k.owner) {
            return b
                .checked_add(k.index)
                .map(|i| NodeKey::new(self.face, i))
                .ok_or_else(|| mismatch(format!("node index of {k:?} overflows")));
        }
        if let Some(w) = self.vertex.get(&k.owner) {
            return Ok(NodeKey::vertex(*w));
        }
        match self.edge.get(&k.owner) {
            Some((e, same, n)) => Ok(NodeKey::new(*e, if *same { k.index } else { n.saturating_sub(k.index) })),
            None => Err(mismatch(format!("node {k:?} belongs to no source, inner entity, mapped vertex or chain edge"))),
        }
    }
}

/// The key table of the set copy `s` (id `id`): the bases of its contributors from the patches in
/// `ps`, its vertex map and its chains of length one.
///
/// # Errors
/// [`SchemeError::CopyMismatch`] naming the set copy: a patch it reads is missing, an index
/// overflows, a target edge has no intervals or a chain has more than one edge (assembled curves
/// are a later step).
pub(crate) fn key_table(
    t: &dyn TopologyView,
    ps: &PatchSet,
    id: ConstraintId,
    s: &SetCopy,
    intervals: &dyn Fn(EntityId) -> Option<u32>,
) -> Result<SetKeys> {
    let mismatch = |reason: String| SchemeError::CopyMismatch { constraint: id, reason: format!("set copy to {}: {reason}", s.target) };
    let face = s.target;
    // Contributors in key order: sources, inner edges, inner vertices.
    let mut base: BTreeMap<EntityId, u32> = BTreeMap::new();
    let mut next: u32 = 0;
    let mut advance = |owner: EntityId, span: u32| -> Result<()> {
        base.insert(owner, next);
        next = next.checked_add(span).ok_or_else(|| mismatch(format!("the node indices of the face overflow at {owner}")))?;
        Ok(())
    };
    let span_of = |p: &Patch, owner: EntityId| p.nodes.iter().filter(|n| n.key.owner == owner).map(|n| n.key.index + 1).max().unwrap_or(0);
    let patch_of = |x: Target| ps.get(x).ok_or_else(|| mismatch(format!("{x:?} has no patch")));
    for f in &s.sources {
        advance(*f, span_of(patch_of(Target::Surface(*f))?, *f))?;
    }
    for e in s.inner.iter().filter(|e| e.kind() == EntityKind::TopoEdge) {
        advance(*e, span_of(patch_of(Target::Curve(*e))?, *e))?;
    }
    for v in s.inner.iter().filter(|e| e.kind() == EntityKind::TopoVertex) {
        advance(*v, 1)?;
    }
    let mut edge: BTreeMap<EntityId, (EntityId, bool, u32)> = BTreeMap::new();
    for c in &s.chains {
        let [(e, same)] = c.sources.as_slice() else {
            return Err(mismatch(format!(
                "the edge {} is a chain of {} source edges; assembled curves are not supported yet",
                c.target,
                c.sources.len()
            )));
        };
        let n = intervals(c.target).ok_or_else(|| mismatch(format!("target edge {} has no intervals", c.target)))?;
        // A closed edge has the same vertex at both ends: its sense comes from the tangents.
        let same = match t.edge_ends(*e) {
            Some((a, b)) if a == b => same_direction(t, *e, c.target, &s.transform)?,
            _ => *same,
        };
        edge.insert(*e, (c.target, same, n));
    }
    Ok(SetKeys { face, base, vertex: s.vertex_map.iter().copied().collect(), edge, bad: (id, s.target) })
}

/// The patch of the face `s.target`, assembled from the patches of its sources, inner edges and
/// the vertex nodes in `ps`. `intervals` gives the planned count of an edge; `id` names the set
/// copy in errors.
///
/// # Errors
/// [`SchemeError::CopyMismatch`] naming the set copy: a patch it reads is missing, a node cannot be
/// keyed, an index overflows, a source patch holds anything but surface elements without owners, or
/// a chain has more than one edge (assembled curves are a later step).
pub(crate) fn assemble_face(
    t: &dyn TopologyView,
    ps: &PatchSet,
    id: ConstraintId,
    s: &SetCopy,
    intervals: &dyn Fn(EntityId) -> Option<u32>,
) -> Result<Patch> {
    let mismatch = |reason: String| SchemeError::CopyMismatch { constraint: id, reason: format!("set copy to {}: {reason}", s.target) };
    let face = s.target;
    let patch_of = |x: Target| ps.get(x).ok_or_else(|| mismatch(format!("{x:?} has no patch")));
    let inner_edges: Vec<EntityId> = s.inner.iter().copied().filter(|e| e.kind() == EntityKind::TopoEdge).collect();
    let inner_vertices: Vec<EntityId> = s.inner.iter().copied().filter(|e| e.kind() == EntityKind::TopoVertex).collect();
    let table = key_table(t, ps, id, s, intervals)?;
    let key = |k: NodeKey| table.map(k, &mismatch);

    // Own nodes first, in contributor order, so every reference to one finds its local index.
    let mut b = PatchBuilder::new(Target::Surface(face));
    let mut own: BTreeMap<NodeKey, u32> = BTreeMap::new();
    let mut add = |b: &mut PatchBuilder, k: NodeKey, p: sm_core::Point3| -> Result<()> {
        let nk = key(k)?;
        let ix = b.node(nk, s.transform.apply_point(p), Param::None);
        if own.insert(nk, ix).is_some() {
            return Err(mismatch(format!("two nodes map to {nk:?}")));
        }
        Ok(())
    };
    for f in &s.sources {
        for n in patch_of(Target::Surface(*f))?.nodes.iter() {
            if n.key.owner != *f {
                return Err(mismatch(format!("source {f} holds the node {:?} of another owner", n.key)));
            }
            add(&mut b, n.key, n.point)?;
        }
    }
    for e in &inner_edges {
        for n in patch_of(Target::Curve(*e))?.nodes.iter() {
            add(&mut b, n.key, n.point)?;
        }
    }
    for v in &inner_vertices {
        let k = NodeKey::vertex(*v);
        let p = ps.point(k).ok_or_else(|| mismatch(format!("inner vertex {v} has no node")))?;
        add(&mut b, k, p)?;
    }
    // Elements, source by source; orientation follows the target normal.
    for f in &s.sources {
        let p = patch_of(Target::Surface(*f))?;
        if !p.owners.is_empty() {
            return Err(mismatch(format!("source {f} has elements owned by claimed children")));
        }
        let flip = crate::copy::orientation_flip(t, *f, face, &s.transform)?;
        let mut local: Vec<u32> = Vec::with_capacity(p.local_len());
        for l in 0..p.local_len() as u32 {
            let k = p.key(l).ok_or_else(|| mismatch(format!("source {f}: local index {l} out of range")))?;
            let nk = key(k)?;
            local.push(match own.get(&nk) {
                Some(ix) => *ix,
                None if nk.owner == face => {
                    return Err(mismatch(format!("source {f} references {k:?}, which no contributor of the face owns")));
                }
                None => b.refer(nk),
            });
        }
        let mut buf: Vec<u32> = Vec::with_capacity(8);
        for (shape, nodes) in p.elements.iter() {
            if !matches!(shape, ElemShape::Tri | ElemShape::Quad | ElemShape::Polygon) {
                return Err(mismatch(format!("source {f} holds a {shape:?} element, not a surface element")));
            }
            buf.clear();
            for &l in nodes {
                buf.push(*local.get(l as usize).ok_or_else(|| mismatch(format!("source {f}: element index {l} out of range")))?);
            }
            if flip && buf.len() > 1 {
                buf[1..].reverse();
            }
            b.push(shape, &buf);
        }
    }
    Ok(b.finish())
}
