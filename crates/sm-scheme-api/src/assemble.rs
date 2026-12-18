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
//! `k` of a source edge of a chain becomes the node `off + k` of the target edge, counted from the
//! other end of the source edge when the senses differ, where `off` is the sum of the interval
//! counts of the chain edges before it (in the sense of the target edge); a chain joint (the
//! vertex between two chain edges) becomes the node of the target edge at the offset where the
//! chain edge after it starts. The target edge of a chain of two or more edges is itself assembled
//! ([`assemble_curve`]): its nodes are the images of the chain's nodes, so the joint's image is a
//! node of it, not a node that its own curve scheme would have placed.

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
    /// Source edge -> (target edge, same sense, offset along the target edge, intervals of the source edge).
    edge: BTreeMap<EntityId, (EntityId, bool, u32, u32)>,
    /// Chain joint (a vertex between two chain edges) -> its node on the target edge.
    joint: BTreeMap<EntityId, NodeKey>,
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
        let bad = self.bad;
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
        if let Some(j) = self.joint.get(&k.owner) {
            return Ok(*j);
        }
        match self.edge.get(&k.owner) {
            Some((e, same, off, n)) => {
                let i = if *same { Some(k.index) } else { n.checked_sub(k.index) };
                i.and_then(|i| off.checked_add(i))
                    .map(|i| NodeKey::new(*e, i))
                    .ok_or_else(|| mismatch(format!("node index of {k:?} is out of range of its chain edge")))
            }
            None => Err(mismatch(format!("node {k:?} belongs to no source, inner entity, mapped vertex, chain joint or chain edge"))),
        }
    }
}

/// The chain part of the key table: source edge -> (target edge, same sense, offset, intervals) and
/// joint vertex -> its node on the target edge. Reads no patch, so an assembled edge can use it
/// while the source faces are still being meshed.
#[allow(clippy::type_complexity)]
fn chain_keys(
    t: &dyn TopologyView,
    id: ConstraintId,
    s: &SetCopy,
    intervals: &dyn Fn(EntityId) -> Option<u32>,
) -> Result<(BTreeMap<EntityId, (EntityId, bool, u32, u32)>, BTreeMap<EntityId, NodeKey>)> {
    let mismatch = |reason: String| SchemeError::CopyMismatch { constraint: id, reason: format!("set copy to {}: {reason}", s.target) };
    let mut edge: BTreeMap<EntityId, (EntityId, bool, u32, u32)> = BTreeMap::new();
    let mut joint: BTreeMap<EntityId, NodeKey> = BTreeMap::new();
    for c in &s.chains {
        let n = intervals(c.target).ok_or_else(|| mismatch(format!("target edge {} has no intervals", c.target)))?;
        let mut off: u32 = 0;
        for (i, (e, same)) in c.sources.iter().enumerate() {
            let ni = intervals(*e).ok_or_else(|| mismatch(format!("source edge {e} has no intervals")))?;
            // A closed edge has the same vertex at both ends: its sense comes from the tangents.
            let same = match t.edge_ends(*e) {
                Some((a, b)) if a == b => same_direction(t, *e, c.target, &s.transform)?,
                _ => *same,
            };
            edge.insert(*e, (c.target, same, off, ni));
            off = off.checked_add(ni).ok_or_else(|| mismatch(format!("the intervals of the chain of {} overflow", c.target)))?;
            if let Some((next, _)) = c.sources.get(i + 1) {
                // The joint is the end of this edge that the next edge starts from.
                let (a, b) = t.edge_ends(*e).ok_or_else(|| mismatch(format!("source edge {e} has no ends")))?;
                let (x, y) = t.edge_ends(*next).ok_or_else(|| mismatch(format!("source edge {next} has no ends")))?;
                let head = if same { b } else { a };
                if head != x && head != y {
                    return Err(mismatch(format!("the chain of {} is broken between {e} and {next}", c.target)));
                }
                joint.insert(head, NodeKey::new(c.target, off));
            }
        }
        if off != n {
            return Err(mismatch(format!(
                "the chain of {} has {off} intervals in all, the edge {n}: the counts of a chain add up to the target edge's",
                c.target
            )));
        }
    }
    Ok((edge, joint))
}

/// The key table of the set copy `s` (id `id`): the bases of its contributors from the patches in
/// `ps`, its vertex map and its chains of length one.
///
/// # Errors
/// [`SchemeError::CopyMismatch`] naming the set copy: a patch it reads is missing, an index
/// overflows, a target or source edge of a chain has no intervals, the counts of a chain do not add
/// up to its target edge's, or a chain is broken.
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
    let (edge, joint) = chain_keys(t, id, s, intervals)?;
    Ok(SetKeys { face, base, vertex: s.vertex_map.iter().copied().collect(), edge, joint, bad: (id, s.target) })
}

/// The patch of the edge `edge`, the target of a chain of two or more source edges of `s`
/// (face-sets design 1.3, "Curve"): its nodes `(edge, 1..n-1)` are the images, under the set copy's
/// transform, of the chain's nodes and joints, so the joint of the fine side lies on a node of the
/// coarse edge. The patch is the segments between them and the two end vertices.
///
/// # Errors
/// [`SchemeError::CopyMismatch`] naming the set copy: the edge is no chain target of `s`, a patch or
/// a joint node it reads is missing, the counts of the chain do not add up, or a node cannot be keyed.
pub(crate) fn assemble_curve(
    t: &dyn TopologyView,
    ps: &PatchSet,
    id: ConstraintId,
    s: &SetCopy,
    edge: EntityId,
    intervals: &dyn Fn(EntityId) -> Option<u32>,
) -> Result<Patch> {
    let mismatch =
        |reason: String| SchemeError::CopyMismatch { constraint: id, reason: format!("set copy to {}: edge {edge}: {reason}", s.target) };
    let chain = s.chains.iter().find(|c| c.target == edge).ok_or_else(|| mismatch("it is no chain target of the set copy".into()))?;
    let n = intervals(edge).ok_or_else(|| mismatch("it has no intervals".into()))?;
    // Only the chain keys: the source faces may still be in the same wave.
    let (chain_edge, joint) = chain_keys(t, id, s, intervals)?;
    let table = SetKeys { face: s.target, base: BTreeMap::new(), vertex: BTreeMap::new(), edge: chain_edge, joint, bad: (id, s.target) };
    let (a, b) = t.edge_ends(edge).ok_or_else(|| mismatch("it has no ends".into()))?;
    // (index along the edge, image of the node), then sorted.
    let mut at: Vec<(u32, sm_core::Point3)> = Vec::with_capacity(n as usize);
    for (e, _) in &chain.sources {
        let p = ps.get(Target::Curve(*e)).ok_or_else(|| mismatch(format!("source edge {e} has no patch")))?;
        for node in p.nodes.iter() {
            let k = table.key(node.key)?;
            if k.owner != edge {
                return Err(mismatch(format!("the node {:?} of source edge {e} is keyed outside the edge", node.key)));
            }
            at.push((k.index, s.transform.apply_point(node.point)));
        }
    }
    for (v, k) in table.joint.iter().filter(|(_, k)| k.owner == edge) {
        let p = ps.point(NodeKey::vertex(*v)).ok_or_else(|| mismatch(format!("joint vertex {v} has no node")))?;
        at.push((k.index, s.transform.apply_point(p)));
    }
    at.sort_by_key(|x| x.0);
    let want = n.saturating_sub(1) as usize;
    if at.len() != want || at.iter().enumerate().any(|(i, x)| x.0 as usize != i + 1) {
        return Err(mismatch(format!(
            "the chain gives {} nodes with indices {:?}, the edge needs 1..={}",
            at.len(),
            at.iter().map(|x| x.0).collect::<Vec<_>>(),
            want
        )));
    }
    let mut b_ = PatchBuilder::new(Target::Curve(edge));
    let mut line: Vec<u32> = Vec::with_capacity(n as usize + 1);
    line.push(b_.refer(NodeKey::vertex(a)));
    for (i, p) in &at {
        line.push(b_.node(NodeKey::new(edge, *i), *p, Param::None));
    }
    line.push(b_.refer(NodeKey::vertex(b)));
    for w in line.windows(2) {
        b_.push(ElemShape::Segment, w);
    }
    Ok(b_.finish())
}

/// The patch of the face `s.target`, assembled from the patches of its sources, inner edges and
/// the vertex nodes in `ps`. `intervals` gives the planned count of an edge; `id` names the set
/// copy in errors.
///
/// # Errors
/// [`SchemeError::CopyMismatch`] naming the set copy: a patch it reads is missing, a node cannot be
/// keyed, an index overflows, or a source patch holds anything but surface elements without owners.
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
