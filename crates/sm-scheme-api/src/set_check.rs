//! Plan-time check of a [`SetCopy`] against the topology and geometry (face-sets design §4.2).
//!
//! The shape rules that need no geometry live in [`SetCopy::check_shape`]; this adds the three
//! that do: the sources cover the target by area, every source edge is accounted for, and every
//! chain runs from the start to the end of its target edge.

use crate::error::{Result, SchemeError};
use crate::geom::{edge_curve, edge_length, edge_param, edge_tangent, vertex_point};
use crate::problem::{ConstraintId, SetCopy};
use sm_core::{EntityId, EntityKind, Vector3};
use sm_topo_api::{CoedgeKind, Sense, Side, TopologyView, TopologyViewExt};
use std::collections::BTreeSet;

/// Gauss-Legendre 5-point nodes and weights on `[-1, 1]`.
const GX: [f64; 5] = [0.0, 0.538_469_310_105_683_1, -0.538_469_310_105_683_1, 0.906_179_845_938_664, -0.906_179_845_938_664];
const GW: [f64; 5] =
    [0.568_888_888_888_888_9, 0.478_628_670_499_366_5, 0.478_628_670_499_366_5, 0.236_926_885_056_189_1, 0.236_926_885_056_189_1];
/// Panels per edge in the boundary integral (exact for lines and circles, ample for splines).
const PANELS: usize = 16;

/// `1/2 ∫ r × dr` along the edge in its own direction (the edge's contribution to the area vector).
fn edge_area_term(t: &dyn TopologyView, e: EntityId) -> Result<Vector3> {
    let (c, cc) = edge_curve(t, e)?;
    let span = cc.range.hi - cc.range.lo;
    let dpds = if cc.sense == Sense::Reversed { -span } else { span };
    let h = 1.0 / PANELS as f64;
    let mut sum = Vector3::new(0.0, 0.0, 0.0);
    for k in 0..PANELS {
        let mid = (k as f64 + 0.5) * h;
        for (x, w) in GX.iter().zip(GW.iter()) {
            let u = edge_param(&cc, mid + 0.5 * h * x);
            let p = c.eval(u);
            let r = Vector3::new(p.x, p.y, p.z);
            sum = sum + r.cross(c.d1(u) * dpds) * *w;
        }
    }
    Ok(sum * (0.5 * h * 0.5))
}

/// Area vector and perimeter of a face from its boundary loops (holes count with their own sense).
fn face_area_perimeter(t: &dyn TopologyView, f: EntityId) -> Result<(f64, f64)> {
    let (mut a, mut per) = (Vector3::new(0.0, 0.0, 0.0), 0.0);
    for ce in t.coedges(f).filter(|c| c.kind == CoedgeKind::Edge) {
        let v = edge_area_term(t, ce.key.edge)?;
        a = a + if ce.key.side == Side::Right { -v } else { v };
        per += edge_length(t, ce.key.edge)?;
    }
    Ok((a.norm(), per))
}

/// Check the set copy `s` (id `id`) against `t`; `tol` is the copy tolerance.
///
/// # Errors
/// [`SchemeError::CopyMismatch`] naming the set copy and the first offending entity: the sources
/// do not cover the target by area within `tol` times its perimeter; a source edge is in no chain,
/// not inner (a cut between two sources is inner too); an inner edge that is no source edge or is
/// walked once by the sources; an inner vertex that is no vertex of a source edge, is in the
/// vertex map or lies on the outer boundary of the union (an end of a chain edge); a vertex of a
/// source edge that is in the vertex map, inner or a chain joint in none; the chain targets differ
/// from the target's edges; a chain edge is no boundary edge of a source; a chain is not connected
/// or does not run from the start to the end of its target edge (judged by the image of the
/// chain's vertices under `s.transform`).
pub fn check_set_copy(t: &dyn TopologyView, id: ConstraintId, s: &SetCopy, tol: f64) -> Result<()> {
    let bad = |reason: String| SchemeError::CopyMismatch { constraint: id, reason: format!("set copy to {}: {reason}", s.target) };
    s.check_shape().map_err(bad)?;
    // 1. Area.
    let (at, per) = face_area_perimeter(t, s.target)?;
    let mut sum = 0.0;
    for f in &s.sources {
        sum += face_area_perimeter(t, *f)?.0;
    }
    if (at - sum).abs() > tol * per {
        return Err(bad(format!("the sources cover {sum:.9e}, the target {at:.9e} (perimeter {per:.6e}, tolerance {tol:.1e})")));
    }
    // 2. Every source edge is in a chain, inner, or a cut between two sources.
    let in_chain: BTreeSet<EntityId> = s.chains.iter().flat_map(|c| c.sources.iter().map(|x| x.0)).collect();
    let mut edges = BTreeSet::new();
    for f in &s.sources {
        edges.extend(t.coedges(*f).filter(|c| c.kind == CoedgeKind::Edge).map(|c| c.key.edge));
    }
    if let Some(e) = in_chain.iter().find(|e| !edges.contains(e)) {
        return Err(bad(format!("chain edge {e} is no boundary edge of a source")));
    }
    // Coedges per edge over the sources: 1 means a boundary edge of the union, 2 a cut or a slit.
    let mut walks: std::collections::BTreeMap<EntityId, usize> = std::collections::BTreeMap::new();
    for f in &s.sources {
        for c in t.coedges(*f).filter(|c| c.kind == CoedgeKind::Edge) {
            *walks.entry(c.key.edge).or_default() += 1;
        }
    }
    // Every inner edge is a source edge (a stray one would be unkeyed and unread).
    if let Some(e) = s.inner.iter().filter(|i| i.kind() == EntityKind::TopoEdge).find(|e| !edges.contains(e)) {
        return Err(bad(format!("inner edge {e} is no edge of a source")));
    }
    for e in &edges {
        let inner = s.inner.binary_search(e).is_ok();
        if inner && walks.get(e).copied().unwrap_or(0) < 2 {
            return Err(bad(format!("inner edge {e} is a boundary edge of the sources (walked once)")));
        }
        let uses = t.coboundary(*e).iter().filter(|i| s.sources.binary_search(&i.cell).is_ok()).count();
        let chained = in_chain.contains(e);
        // A cut between two sources is inner too: the driver keys the nodes of `inner` entities only.
        let ok = if chained { uses == 1 && !inner } else { inner };
        if !ok {
            return Err(bad(format!(
                "source edge {e} is {}",
                if chained { "in a chain but shared by two sources or also inner" } else { "in no chain and not inner" }
            )));
        }
    }
    // 3. Chains run from the start to the end of the target edge.
    let mut joints: BTreeSet<EntityId> = BTreeSet::new();
    let close = |v: EntityId, w: EntityId| -> Result<bool> {
        Ok((s.transform.apply_point(vertex_point(t, v)?) - vertex_point(t, w)?).norm() <= tol.max(1e-12))
    };
    for c in &s.chains {
        let (ts, te) = t.edge_ends(c.target).ok_or_else(|| bad(format!("target edge {} has no ends", c.target)))?;
        let mut at: Option<EntityId> = None;
        let mut first = true;
        for (e, same) in &c.sources {
            let (a, b) = t.edge_ends(*e).ok_or_else(|| bad(format!("source edge {e} has no ends")))?;
            let (tail, head) = if *same { (a, b) } else { (b, a) };
            if a == b {
                // A closed edge has the same end vertex both ways: its direction comes from the tangents.
                let along = s.transform.apply_vector(edge_tangent(t, *e, 0.5)?).dot(edge_tangent(t, c.target, 0.5)?) >= 0.0;
                if along != *same {
                    return Err(bad(format!(
                        "source edge {e} of the chain of {} runs {} the target edge",
                        c.target,
                        if along { "along" } else { "against" }
                    )));
                }
            }
            match at {
                None => {
                    if !close(tail, ts)? {
                        return Err(bad(format!("the chain of {} does not start at its start vertex (source edge {e})", c.target)));
                    }
                }
                Some(prev) if prev != tail => {
                    return Err(bad(format!("the chain of {} is broken at source edge {e}", c.target)));
                }
                Some(prev) => {
                    joints.insert(prev);
                }
            }
            first = false;
            at = Some(head);
        }
        debug_assert!(!first);
        if !close(at.expect("chains are non-empty (check_shape)"), te)? {
            return Err(bad(format!("the chain of {} does not end at its end vertex", c.target)));
        }
    }
    // 4. The chain targets are exactly the edges of the target.
    let target_edges: BTreeSet<EntityId> = t.coedges(s.target).filter(|c| c.kind == CoedgeKind::Edge).map(|c| c.key.edge).collect();
    let chain_targets: BTreeSet<EntityId> = s.chains.iter().map(|c| c.target).collect();
    if let Some(e) = target_edges.difference(&chain_targets).next() {
        return Err(bad(format!("target edge {e} has no chain")));
    }
    if let Some(e) = chain_targets.difference(&target_edges).next() {
        return Err(bad(format!("chain target {e} is no edge of the target face")));
    }
    // 5. Every vertex of a source edge is keyed: mapped to a target vertex, inner, or a chain joint;
    // an inner vertex is one of them and strictly inside the union.
    let mut ends: BTreeSet<EntityId> = BTreeSet::new();
    let mut outer: BTreeSet<EntityId> = BTreeSet::new();
    for e in &edges {
        let (a, b) = t.edge_ends(*e).ok_or_else(|| bad(format!("source edge {e} has no ends")))?;
        ends.extend([a, b]);
        if in_chain.contains(e) {
            outer.extend([a, b]);
        }
    }
    let mapped = |v: &EntityId| s.vertex_map.binary_search_by(|p| p.0.cmp(v)).is_ok();
    for v in s.inner.iter().filter(|i| i.kind() == EntityKind::TopoVertex) {
        if !ends.contains(v) {
            return Err(bad(format!("inner vertex {v} is no end of a source edge")));
        }
        if outer.contains(v) || mapped(v) {
            return Err(bad(format!("inner vertex {v} is on the outer boundary of the sources or in the vertex map")));
        }
    }
    if let Some(v) = ends.iter().find(|v| !mapped(v) && s.inner.binary_search(v).is_err() && !joints.contains(v)) {
        return Err(bad(format!("source vertex {v} is in no vertex map pair, not inner and no chain joint")));
    }
    Ok(())
}
