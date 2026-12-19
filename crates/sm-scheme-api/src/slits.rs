//! Carried slits (face-sets design sections 2 and 5.2).
//!
//! A **slit** is an edge that one planar face walks both ways: a bridge that cuts a frame strip
//! open. Two caps of one copy class (joined by morphs) may hold their slits at different places.
//! The mesh of such a class is made once, at its root, and every member copies it, so each face of
//! the class must mesh **every** position of the class: its own slit is a real edge, every other
//! position is a **carried** chain of mesh edges between the two vertices of the face that match
//! the slit's ends. The chain's interior nodes belong to the face (keys `(face, 0..c)`, numbered
//! before any node the face's scheme makes), and are the images of the real slit's nodes in the
//! faces that hold it.
//!
//! The table of a class ([`SlitPos`]) is built by the planner from the composed root-to-member
//! vertex maps and read by [`SlitMap`], which maps node keys from one face of the class to
//! another: the copy of a member, and the emission of a sweep from one cap to the next.

use crate::error::{Result, SchemeError};
use crate::target::NodeKey;
use serde::{Deserialize, Serialize};
use sm_core::{EntityId, Point3};
use sm_topo_api::{CellFlags, CoedgeKind, TopologyView, TopologyViewExt};
use std::collections::BTreeMap;

/// How one face of a copy class holds a slit position.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SlitHold {
    /// The face.
    pub face: EntityId,
    /// The vertices of the face that are the images of [`SlitPos::ends`] (in the same order).
    pub ends: [EntityId; 2],
    /// The face's own slit edge at this position and whether it runs from `ends[0]` to `ends[1]`;
    /// `None`: the face carries the slit as a chain of mesh edges.
    pub edge: Option<(EntityId, bool)>,
}

/// A slit position of a copy class: one row per face of the class.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SlitPos {
    /// The two vertices of the class root that the slit joins, ascending. The canonical direction
    /// of the position runs from the first to the second.
    pub ends: [EntityId; 2],
    /// One row per face of the class (the root included), ascending by face.
    pub holds: Vec<SlitHold>,
}

impl SlitPos {
    /// The row of `face`.
    pub fn hold(&self, face: EntityId) -> Option<&SlitHold> {
        self.holds.binary_search_by(|h| h.face.cmp(&face)).ok().map(|i| &self.holds[i])
    }

    /// The real slit edges at this position, ascending.
    pub fn edges(&self) -> Vec<EntityId> {
        let mut v: Vec<EntityId> = self.holds.iter().filter_map(|h| h.edge.map(|e| e.0)).collect();
        v.sort_unstable();
        v
    }
}

/// The slits of `face`: the edges of a planar face that its loops walk at least twice (a bridge
/// that cuts a ring open), ascending. A seam of a periodic surface is walked twice too, so a face
/// that is not planar has none.
pub fn face_slits(t: &dyn TopologyView, face: EntityId) -> Vec<EntityId> {
    let mut walks: BTreeMap<EntityId, u32> = BTreeMap::new();
    for c in t.coedges(face).filter(|c| c.kind == CoedgeKind::Edge) {
        *walks.entry(c.key.edge).or_insert(0) += 1;
    }
    let mut out: Vec<EntityId> =
        walks.into_iter().filter(|(e, n)| *n >= 2 && !t.flags(*e).contains(CellFlags::DEGENERATE)).map(|x| x.0).collect();
    if out.is_empty() {
        return out;
    }
    let tol = t.tolerance_of(face).max(t.tolerance().linear);
    if !matches!(t.face_plane(face, tol), Ok(Some(_))) {
        out.clear();
    }
    out
}

/// One face of a class, for [`class_slits`]: its id and the map from the root's vertices to its own.
pub(crate) struct ClassFace<'a> {
    pub face: EntityId,
    /// `(root vertex, vertex of this face)`, ascending by root vertex.
    pub vm: &'a [(EntityId, EntityId)],
}

/// The slit positions of a class (root first in `faces`).
///
/// # Errors
/// Text naming the first problem: a slit end that no vertex of the root matches, a slit whose ends
/// are one vertex, two slits of one face at one position, or a position whose ends are not vertices
/// of some face of the class.
pub(crate) fn class_slits(t: &dyn TopologyView, faces: &[ClassFace<'_>]) -> std::result::Result<Vec<SlitPos>, String> {
    let mut found: BTreeMap<[EntityId; 2], Vec<(usize, EntityId, bool)>> = BTreeMap::new();
    for (fi, cf) in faces.iter().enumerate() {
        let inv: BTreeMap<EntityId, EntityId> = cf.vm.iter().map(|(r, v)| (*v, *r)).collect();
        for e in face_slits(t, cf.face) {
            let Some((a, b)) = t.edge_ends(e) else { continue };
            let (Some(&ra), Some(&rb)) = (inv.get(&a), inv.get(&b)) else {
                return Err(format!("the slit {e} of face {} ends at a vertex that no vertex of the class root matches", cf.face));
            };
            if ra == rb {
                return Err(format!("the slit {e} of face {} is closed", cf.face));
            }
            let key = [ra.min(rb), ra.max(rb)];
            let rows = found.entry(key).or_default();
            if rows.iter().any(|r| r.0 == fi) {
                return Err(format!("face {} has two slits between the same matched vertices", cf.face));
            }
            rows.push((fi, e, ra == key[0]));
        }
    }
    let mut out = Vec::with_capacity(found.len());
    for (key, rows) in found {
        let mut holds: Vec<SlitHold> = Vec::with_capacity(faces.len());
        for (fi, cf) in faces.iter().enumerate() {
            let vm: BTreeMap<EntityId, EntityId> = cf.vm.iter().copied().collect();
            let (Some(&x), Some(&y)) = (vm.get(&key[0]), vm.get(&key[1])) else {
                return Err(format!("the ends {} and {} of a slit are not both vertices of face {}", key[0], key[1], cf.face));
            };
            let edge = rows.iter().find(|r| r.0 == fi).map(|r| (r.1, r.2));
            holds.push(SlitHold { face: cf.face, ends: [x, y], edge });
        }
        holds.sort_by_key(|h| h.face);
        out.push(SlitPos { ends: key, holds });
    }
    Ok(out)
}

/// The number of interior nodes of the slit at `pos`: the interval count of its real edges, less
/// one. Every real edge of the position must have the same count (the planner ties them).
fn position_nodes(pos: &SlitPos, intervals: &dyn Fn(EntityId) -> Option<u32>) -> Result<u32> {
    let mut n: Option<u32> = None;
    for e in pos.edges() {
        let c = intervals(e).ok_or_else(|| SchemeError::Input(format!("slit edge {e} has no interval count")))?;
        match n {
            None => n = Some(c),
            Some(m) if m != c => {
                return Err(SchemeError::Input(format!(
                    "the slits {:?} of one position have different interval counts ({m}, {c})",
                    pos.edges()
                )));
            }
            Some(_) => {}
        }
    }
    let n = n.ok_or_else(|| SchemeError::Input("a slit position has no real slit".into()))?;
    Ok(n.saturating_sub(1))
}

/// Where a face keeps the interior nodes of one position.
#[derive(Clone, Copy, Debug)]
struct Slot {
    /// First face-owned node index of the carried chain (carried only).
    base: u32,
    /// Interior nodes of the position (`n - 1`).
    inner: u32,
}

/// Node keys of the slit nodes of one face of a class, mapped to another face of it.
#[derive(Clone, Debug)]
pub struct SlitMap {
    from: EntityId,
    to: EntityId,
    /// Per position: how `from` and `to` hold it, and the interior node count.
    rows: Vec<(SlitHold, SlitHold, Slot, Slot)>,
    /// Face-owned nodes that `from` and `to` number before their scheme's own.
    carried_from: u32,
    carried_to: u32,
}

impl SlitMap {
    /// The map from face `from` to face `to` of the class with positions `slits`, or `None` when
    /// the class has none or either face is not in it.
    ///
    /// # Errors
    /// [`SchemeError::Input`] if a real slit has no interval count or the real slits of one position
    /// differ in count.
    pub fn new(slits: &[SlitPos], from: EntityId, to: EntityId, intervals: &dyn Fn(EntityId) -> Option<u32>) -> Result<Option<Self>> {
        if slits.is_empty() {
            return Ok(None);
        }
        let mut rows = Vec::with_capacity(slits.len());
        let (mut cf, mut ct) = (0u32, 0u32);
        for pos in slits {
            let (Some(hf), Some(ht)) = (pos.hold(from), pos.hold(to)) else { return Ok(None) };
            let inner = position_nodes(pos, intervals)?;
            let sf = Slot { base: cf, inner };
            let st = Slot { base: ct, inner };
            if hf.edge.is_none() {
                cf = cf.checked_add(inner).ok_or_else(|| SchemeError::Input("carried slit nodes overflow".into()))?;
            }
            if ht.edge.is_none() {
                ct = ct.checked_add(inner).ok_or_else(|| SchemeError::Input("carried slit nodes overflow".into()))?;
            }
            rows.push((hf.clone(), ht.clone(), sf, st));
        }
        Ok(Some(Self { from, to, rows, carried_from: cf, carried_to: ct }))
    }

    /// Face-owned node indices that the face takes for its carried chains: its scheme numbers its
    /// own nodes from this index on.
    pub fn carried_from(&self) -> u32 {
        self.carried_from
    }

    /// The same for the target face.
    pub fn carried_to(&self) -> u32 {
        self.carried_to
    }

    /// True if some slit with interior nodes is a real edge in one face and carried in the other:
    /// its nodes then change from references to created nodes or the other way round.
    pub fn changes_ownership(&self) -> bool {
        self.rows.iter().any(|r| r.2.inner > 0 && r.0.edge.is_some() != r.1.edge.is_some())
    }

    /// The real slit edges of `from` whose position `to` carries: they have no image edge.
    pub fn skip_edges(&self) -> Vec<EntityId> {
        let mut v: Vec<EntityId> = self.rows.iter().filter(|r| r.1.edge.is_none()).filter_map(|r| r.0.edge.map(|e| e.0)).collect();
        v.sort_unstable();
        v
    }

    /// Interior node `j` of position `k` (canonical order, from the first end) in the target face.
    fn to_node(&self, k: usize, j: u32) -> NodeKey {
        let (_, ht, _, st) = &self.rows[k];
        match ht.edge {
            Some((e, fwd)) => NodeKey::new(e, if fwd { j + 1 } else { st.inner - j }),
            None => NodeKey::new(self.to, st.base + j),
        }
    }

    /// The key in the target face of a node of the source face that belongs to a slit: a real slit
    /// edge's node, a carried node, or any other node the face owns (shifted past the carried
    /// chains). `None` for every other key (vertices, other edges), which the ordinary
    /// correspondences map.
    pub fn map(&self, key: NodeKey) -> Option<NodeKey> {
        if key.owner == self.from {
            if key.index >= self.carried_from {
                return Some(NodeKey::new(self.to, key.index - self.carried_from + self.carried_to));
            }
            let k = self.rows.iter().position(|r| r.0.edge.is_none() && r.2.base <= key.index && key.index < r.2.base + r.2.inner)?;
            return Some(self.to_node(k, key.index - self.rows[k].2.base));
        }
        let k = self.rows.iter().position(|r| r.0.edge.is_some_and(|(e, _)| e == key.owner))?;
        let (_, fwd) = self.rows[k].0.edge?;
        let sf = self.rows[k].2;
        if key.index == 0 || key.index > sf.inner {
            return None;
        }
        Some(self.to_node(k, if fwd { key.index - 1 } else { sf.inner - key.index }))
    }

    /// True if `key` is a carried node or a real slit node of the source face (what [`SlitMap::map`]
    /// maps through a slit rather than the ordinary correspondences).
    pub fn is_slit_key(&self, key: NodeKey) -> bool {
        if key.owner == self.from {
            return key.index < self.carried_from;
        }
        self.rows.iter().any(|r| r.0.edge.is_some_and(|(e, _)| e == key.owner))
    }
}

/// The real slit that gives the interior positions of a carried chain at `pos`: the lowest edge, with
/// whether it runs from the first to the second end of the position.
pub(crate) fn rep_edge(pos: &SlitPos) -> Option<(EntityId, bool)> {
    pos.holds.iter().filter_map(|h| h.edge).min_by_key(|e| e.0)
}

/// The real slit edges that the root of a class reads to place its carried chains.
pub(crate) fn root_reads(slits: &[SlitPos], root: EntityId) -> Vec<EntityId> {
    slits.iter().filter(|p| p.hold(root).is_some_and(|h| h.edge.is_none())).filter_map(rep_edge).map(|e| e.0).collect()
}

/// Total interior nodes of the carried chains of `face` (the face's own numbering starts here).
pub(crate) fn carried_total(slits: &[SlitPos], face: EntityId, intervals: &dyn Fn(EntityId) -> Option<u32>) -> Result<u32> {
    let mut c = 0u32;
    for pos in slits {
        if pos.hold(face).is_some_and(|h| h.edge.is_none()) {
            c = c.checked_add(position_nodes(pos, intervals)?).ok_or_else(|| SchemeError::Input("carried slit nodes overflow".into()))?;
        }
    }
    Ok(c)
}

/// Position of the carried node `j` of a chain from `start` to `end` whose interior nodes sit at the
/// fractions `frac` of the segment (the fractions of the real slit's nodes along it).
pub(crate) fn chain_point(a: Point3, b: Point3, f: f64) -> Point3 {
    Point3::new(a.x + f * (b.x - a.x), a.y + f * (b.y - a.y), a.z + f * (b.z - a.z))
}

/// Fraction along the straight segment `a`-`b` of the real slit's node `p` (projection).
pub(crate) fn fraction_along(a: Point3, b: Point3, p: Point3) -> f64 {
    let d = b - a;
    let len2 = d.dot(d);
    if len2 <= 0.0 { 0.0 } else { (p - a).dot(d) / len2 }
}
