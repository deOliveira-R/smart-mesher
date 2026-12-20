//! Column discovery: which edges join the source vertices to the target vertices, and which
//! faces link the two.

use crate::error::SweepError;
use serde::{Deserialize, Serialize};
use sm_core::{EntityId, Vector3};
use sm_scheme_api::geom;
use sm_topo_api::{CellFlags, CoedgeKind, TopologyView, TopologyViewExt};
use std::collections::BTreeMap;
use std::collections::BTreeSet;

/// Longest column (edges) the walk follows before giving up.
const MAX_STEPS: usize = 64;
/// Minimum cosine between consecutive column edges at an interior vertex of a composite stack.
const STRAIGHT: f64 = 0.9;
/// The near rule (face-sets design section 5, ruling F18 item 1): two vertices are matched when
/// the distance from the image of one to the other is at most this fraction of the shortest model
/// edge at either of them. Geometric, no absolute floor.
pub const NEAR_KAPPA: f64 = 0.1;

/// One column: the path of edges from a source vertex to its target vertex.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Column {
    /// The source vertex.
    pub vertex: EntityId,
    /// `(edge, runs along its own direction)` from the source vertex to the target vertex.
    pub path: Vec<(EntityId, bool)>,
}

/// The analysis of a sweep: source, target, linking faces and the column of every source vertex.
/// It is computed while planning and stored as scheme data for the interval and generation
/// phases.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Columns {
    /// Member volumes in stacking order (one for a plain sweep or a composite piece).
    pub members: Vec<EntityId>,
    /// The source face (the first source face of a set sweep).
    pub source: EntityId,
    /// The target face (the image of `source`).
    pub target: EntityId,
    /// Further `[source, target]` face pairs of a many-to-many sweep over imprinted faces,
    /// ascending by source; empty (and absent from the serialised form) for a 1-to-1 sweep.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<[EntityId; 2]>,
    /// Faces between consecutive members (empty for a single piece).
    pub interfaces: Vec<EntityId>,
    /// Linking faces, ascending.
    pub linking: Vec<EntityId>,
    /// One column per source vertex that has a vertical edge, ascending by vertex.
    pub columns: Vec<Column>,
    /// `[source vertex, target vertex]` of the vertices that have no vertical edge (an
    /// imprinted line's own vertex inside a cap, put there by a neighbour): their target is the
    /// vertex one common sweep translation away. Ascending by source; empty (and absent from
    /// the serialised form) when every cap vertex has a column.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interior: Vec<[EntityId; 2]>,
    /// Set copies this sweep requires (face-sets design 1.2): the coarse cap faces assembled from
    /// the finer side. Empty (and absent from the serialised form) for every sweep that needs none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sets: Vec<sm_scheme_api::ConstraintId>,
    /// `[inner source vertex, target face]`: source vertices strictly inside a coarse target face
    /// (the cuts of the finer side). Ascending by vertex; empty (and absent from the serialised
    /// form) when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inner: Vec<[EntityId; 2]>,
    /// `[joint vertex, coarse edge]`: vertices of the finer caps that have no vertical edge and lie
    /// on the boundary of the coarse face, where two fine edges meet along one coarse edge (a chain
    /// joint, face-sets design 1.3). Ascending by vertex; empty (and absent from the serialised
    /// form) when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joints: Vec<[EntityId; 2]>,
    /// `[source vertex, target vertex]` of the pairs of `interior` that are not one translation
    /// apart but near it (face-sets design section 5, case 2): the target vertex lies within
    /// `NEAR_KAPPA` of the shortest model edge at the two vertices from the image of the source
    /// vertex. The caps are merged by a gradual shift (`CopyFit::Morph`); the transform of the sweep
    /// is fitted without these pairs. A subset of `interior`, ascending by source; empty (and absent
    /// from the serialised form) when every pair is exact.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub near: Vec<[EntityId; 2]>,
    /// The member owning each step of a column.
    pub step_member: Vec<usize>,
}

impl Columns {
    /// Every `[source, target]` face pair, ascending by source (one pair for a 1-to-1 sweep).
    pub fn pairs(&self) -> Vec<[EntityId; 2]> {
        let mut v = Vec::with_capacity(1 + self.more.len());
        v.push([self.source, self.target]);
        v.extend_from_slice(&self.more);
        v
    }

    /// True for a sweep of nested caps: several fine source faces and one coarse target face
    /// (every pair of [`Columns::pairs`] has the same target); the target is then assembled by a
    /// set copy of the finer partition (face-sets design 1.4).
    pub fn is_set(&self) -> bool {
        self.more.first().is_some_and(|p| p[1] == self.target)
    }

    /// `(source vertex, target vertex)` of the columns that start on the vertices of `face`.
    pub fn face_vertex_map(&self, t: &dyn TopologyView, face: EntityId) -> Vec<(EntityId, EntityId)> {
        let vs = face_vertices(t, face);
        self.vertex_map(t).into_iter().filter(|(a, _)| vs.binary_search(a).is_ok()).collect()
    }

    /// [`Columns::face_vertex_map`] without the near pairs: the vertices that a rigid transform maps
    /// onto each other, which is what the transform of the copy is fitted to.
    pub fn exact_face_vertex_map(&self, t: &dyn TopologyView, face: EntityId) -> Vec<(EntityId, EntityId)> {
        let mut v = self.face_vertex_map(t, face);
        v.retain(|(a, _)| self.near.binary_search_by_key(a, |p| p[0]).is_err());
        v
    }

    /// The near pairs `(source vertex, target vertex)` on the vertices of `face`.
    pub fn near_pairs(&self, t: &dyn TopologyView, face: EntityId) -> Vec<(EntityId, EntityId)> {
        let vs = face_vertices(t, face);
        self.near.iter().filter(|p| vs.binary_search(&p[0]).is_ok()).map(|p| (p[0], p[1])).collect()
    }

    /// The linking face a vertex without a vertical edge lies on, if any (a vertex of an
    /// imprinted line inside a cap has none).
    pub fn link_of_bare(&self, t: &dyn TopologyView, v: EntityId) -> Option<EntityId> {
        self.linking.iter().copied().find(|l| t.face_edges(*l).iter().any(|e| t.edge_ends(*e).is_some_and(|(a, b)| a == v || b == v)))
    }

    /// The end (target) vertex of a column.
    pub fn end_vertex(&self, t: &dyn TopologyView, c: &Column) -> Option<EntityId> {
        let (e, fwd) = c.path.last()?;
        let (a, b) = t.edge_ends(*e)?;
        Some(if *fwd { b } else { a })
    }

    /// `(source vertex, target vertex)` for every column and every vertex without a vertical edge, ascending by source.
    pub fn vertex_map(&self, t: &dyn TopologyView) -> Vec<(EntityId, EntityId)> {
        let mut v: Vec<(EntityId, EntityId)> = self.columns.iter().filter_map(|c| Some((c.vertex, self.end_vertex(t, c)?))).collect();
        if !self.interior.is_empty() {
            v.extend(self.interior.iter().map(|p| (p[0], p[1])));
            v.sort_unstable();
        }
        v
    }
}

fn face_vertices(t: &dyn TopologyView, f: EntityId) -> Vec<EntityId> {
    let mut v: Vec<EntityId> = t
        .face_edges(f)
        .iter()
        .filter(|e| !t.flags(**e).contains(CellFlags::DEGENERATE))
        .filter_map(|e| t.edge_ends(*e))
        .flat_map(|(a, b)| [a, b])
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Number of real (non-pole) coedges of the loops of `f`.
fn coedge_count(t: &dyn TopologyView, f: EntityId) -> usize {
    t.loops(f).map(|lp| lp.keys().filter(|k| !t.flags(k.edge).contains(CellFlags::DEGENERATE)).count()).sum()
}

/// Work counters for tests (feature `test-hooks`): how often the full column walk ran.
#[cfg(feature = "test-hooks")]
pub mod counters {
    use std::cell::Cell;
    thread_local! {
        static DISCOVER_CALLS: Cell<u64> = const { Cell::new(0) };
    }
    /// Reset this thread's `discover_columns` call counter.
    pub fn reset_discover_calls() {
        DISCOVER_CALLS.with(|c| c.set(0));
    }
    /// Number of `discover_columns` calls on this thread since the last reset.
    pub fn discover_calls() -> u64 {
        DISCOVER_CALLS.with(Cell::get)
    }
    pub(crate) fn bump() {
        DISCOVER_CALLS.with(|c| c.set(c.get() + 1));
    }
}

/// Cheap necessary conditions on a source/target pair given their sorted vertex lists: no
/// shared vertex and equal vertex counts. Returns the exact error `discover_columns` gives.
pub(crate) fn prefilter(vs: &[EntityId], vg: &[EntityId]) -> Result<(), SweepError> {
    if vs.iter().any(|v| vg.binary_search(v).is_ok()) {
        return Err(no("source and target share a vertex"));
    }
    if vs.len() != vg.len() {
        return Err(no(format!("source has {} vertices, target {} (many-to-one sweeps are not supported)", vs.len(), vg.len())));
    }
    Ok(())
}

/// Sorted vertex lists of faces (for pair prefiltering).
pub(crate) fn vertex_lists(t: &dyn TopologyView, faces: &[EntityId]) -> Vec<Vec<EntityId>> {
    faces.iter().map(|f| face_vertices(t, *f)).collect()
}

fn no(reason: impl Into<String>) -> SweepError {
    SweepError::NoColumns(reason.into())
}

/// Find the columns of a stack of `members` (volumes with their faces) between `source` and
/// `target`.
///
/// For each source vertex the walk follows the single edge that is not an edge of the source,
/// the target or an interface face; at a vertex with several candidates (an interior vertex of
/// a composite stack) the one continuing straight on (cosine above 0.9) is taken. Handles a
/// single volume, a composite piece (merged volumes; the layer count is the sum of the step
/// counts) and a source with several loops.
///
/// # Errors
/// [`SweepError::NoColumns`] naming why: the faces touch, the vertex counts differ (many-to-one
/// is not supported), a vertex has no column or no straight continuation, two columns end at
/// one target vertex, the columns differ in length, a linking face has fewer than four
/// coedges, or a linking face is not a strip (inner loops, or fewer than two column coedges).
pub fn discover_columns(
    t: &dyn TopologyView,
    members: &[(EntityId, Vec<EntityId>)],
    source: EntityId,
    target: EntityId,
) -> Result<Columns, SweepError> {
    discover_column_sets(t, members, &[source], &[target])
}

/// How much of the imprinted-cap support a discovery may use.
///
/// The automatic search tries [`Strict`](Reach::Strict) first on every candidate, so a piece that
/// had a valid pair keeps the pair it always had; only a piece with none goes on to
/// [`Relaxed`](Reach::Relaxed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    /// Every cap vertex has a vertical edge, and the columns of a single piece have equal length.
    Strict,
    /// A cap vertex without a vertical edge is paired with its image one translation away, and
    /// the columns of a single piece may differ in length (their interval counts add up).
    Relaxed,
    /// [`Relaxed`](Reach::Relaxed), and a vertex with no image one translation away is paired with
    /// the free target vertex near that image (within [`NEAR_KAPPA`] of the shortest model edge at
    /// the two vertices). Tried last, so a piece that any other pass takes keeps its choice.
    Near,
}

/// [`discover_columns`] for sets of faces: many-to-many over imprinted faces (a volume whose
/// bottom and top are each split into several faces by imprinted lines, with no internal
/// face). Every source face must have a target face whose vertices are exactly the ends of
/// its columns; the pairs come out ascending by source face. One face on each side is the
/// plain 1-to-1 analysis, unchanged. True many-to-one (a face set against a different number
/// of faces) is not supported.
///
/// # Errors
/// As [`discover_columns`]; a set that has no face-to-face correspondence names the source and
/// target face ids and the vertices that find no image.
pub fn discover_column_sets(
    t: &dyn TopologyView,
    members: &[(EntityId, Vec<EntityId>)],
    sources: &[EntityId],
    targets: &[EntityId],
) -> Result<Columns, SweepError> {
    discover_sets_with(t, members, sources, targets, Reach::Relaxed)
}

/// [`discover_column_sets`] with the given [`Reach`]. A finer set against one coarse face (nested
/// caps) names both sets in every refusal.
pub(crate) fn discover_sets_with(
    t: &dyn TopologyView,
    members: &[(EntityId, Vec<EntityId>)],
    sources: &[EntityId],
    targets: &[EntityId],
    reach: Reach,
) -> Result<Columns, SweepError> {
    let r = discover_sets_inner(t, members, sources, targets, reach);
    // A refusal of a finer set against one coarse face names both sets; a near-limit refusal keeps its type.
    let wrap = |e: &str| format!("source faces {sources:?} against target face {}: {e}; no face-to-face correspondence", targets[0]);
    let nested_set = sources.len() > 1 && targets.len() == 1;
    match r {
        Err(SweepError::NoColumns(e)) if nested_set && !e.contains("no face-to-face correspondence") => Err(no(wrap(&e))),
        Err(SweepError::NearBeyondLimit { delta, limit, message }) if nested_set && !message.contains("no face-to-face correspondence") => {
            Err(SweepError::NearBeyondLimit { delta, limit, message: wrap(&message) })
        }
        Err(SweepError::NearAmbiguous(e)) if nested_set && !e.contains("no face-to-face correspondence") => {
            Err(SweepError::NearAmbiguous(wrap(&e)))
        }
        other => other,
    }
}

fn discover_sets_inner(
    t: &dyn TopologyView,
    members: &[(EntityId, Vec<EntityId>)],
    sources: &[EntityId],
    targets: &[EntityId],
    reach: Reach,
) -> Result<Columns, SweepError> {
    #[cfg(feature = "test-hooks")]
    counters::bump();
    let all: BTreeSet<EntityId> = members.iter().flat_map(|m| m.1.iter().copied()).collect();
    let mut sources: Vec<EntityId> = sources.to_vec();
    let mut targets: Vec<EntityId> = targets.to_vec();
    sources.sort_unstable();
    targets.sort_unstable();
    let distinct = |v: &[EntityId]| v.windows(2).all(|w| w[0] != w[1]);
    if sources.is_empty()
        || targets.is_empty()
        || !distinct(&sources)
        || !distinct(&targets)
        || sources.iter().chain(&targets).any(|f| !all.contains(f))
        || sources.iter().any(|f| targets.contains(f))
    {
        return Err(no(match (sources.as_slice(), targets.as_slice()) {
            ([s], [g]) => {
                format!("source {s} and target {g} must be two distinct faces of the piece")
            }
            _ => format!(
                "source faces {sources:?} and target faces {targets:?} must be non-empty sets of distinct faces of the piece, disjoint from each other"
            ),
        }));
    }
    // Nested caps: a finer partition of the source side against one coarse target face.
    let nested = sources.len() > 1 && targets.len() == 1;
    if sources.len() != targets.len() && !nested {
        return Err(no(format!(
            "source faces {sources:?} against target faces {targets:?}: the sets differ in size, so there is no face-to-face correspondence (the finer side must be the source, and the coarser side one face)"
        )));
    }
    if nested && members.len() != 1 {
        return Err(no("nested caps are supported for a single piece only".to_owned()));
    }
    let (source, target) = (sources[0], targets[0]);
    let interfaces_set: BTreeSet<EntityId> =
        all.iter().copied().filter(|f| members.iter().filter(|m| m.1.contains(f)).count() >= 2).collect();
    let union_vertices = |fs: &[EntityId]| {
        let mut v: Vec<EntityId> = fs.iter().flat_map(|f| face_vertices(t, *f)).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let (vs, vg) = (union_vertices(&sources), union_vertices(&targets));
    if nested {
        if vs.iter().any(|v| vg.binary_search(v).is_ok()) {
            return Err(no("source and target share a vertex"));
        }
    } else {
        prefilter(&vs, &vg).map_err(|e| {
            if sources.len() == 1 {
                e
            } else {
                no(format!("source faces {sources:?} against target faces {targets:?}: {e}; there is no face-to-face correspondence"))
            }
        })?;
    }
    let mut excluded: BTreeSet<EntityId> = BTreeSet::new();
    for f in sources.iter().chain(&targets).chain(interfaces_set.iter()) {
        excluded.extend(t.face_edges(*f).iter().copied());
    }
    let piece_edges: BTreeSet<EntityId> = all.iter().flat_map(|f| t.face_edges(*f).iter().copied()).collect();
    let pos = |v: EntityId| geom::vertex_point(t, v).map_err(|e| no(e.to_string()));
    let mut columns = Vec::with_capacity(vs.len());
    let mut bare: Vec<EntityId> = Vec::new();
    'vertices: for &v in &vs {
        let mut path: Vec<(EntityId, bool)> = Vec::new();
        let (mut cur, mut last, mut dir): (EntityId, Option<EntityId>, Option<Vector3>) = (v, None, None);
        for _ in 0..MAX_STEPS {
            if vg.contains(&cur) {
                break;
            }
            let cands: Vec<(EntityId, EntityId)> = piece_edges
                .iter()
                .filter(|e| !excluded.contains(e) && Some(**e) != last)
                .filter_map(|e| {
                    let (a, b) = t.edge_ends(*e)?;
                    if a == cur {
                        Some((*e, b))
                    } else if b == cur {
                        Some((*e, a))
                    } else {
                        None
                    }
                })
                .collect();
            if cands.is_empty() && path.is_empty() && reach != Reach::Strict {
                // No vertical edge: maybe a vertex of an imprinted line (matched below).
                bare.push(v);
                continue 'vertices;
            }
            let pick = match (cands.as_slice(), dir) {
                ([one], _) => *one,
                (many, Some(d)) if !many.is_empty() => {
                    let p0 = pos(cur)?;
                    let mut best: Option<(f64, (EntityId, EntityId))> = None;
                    for c in many {
                        let q = pos(c.1)? - p0;
                        let u = q * (1.0 / q.norm().max(1e-300));
                        let dot = u.dot(d);
                        if best.is_none_or(|b| dot > b.0) {
                            best = Some((dot, *c));
                        }
                    }
                    match best {
                        Some((dot, c)) if dot > STRAIGHT => c,
                        _ => {
                            return Err(no(format!("column at {v}: no straight continuation at {cur}")));
                        }
                    }
                }
                _ => {
                    let hint = interior_vertex_hint(cur == v, cands.len());
                    return Err(no(format!("vertex {cur} needs exactly one linking edge, found {}{hint}", cands.len())));
                }
            };
            let (e, next) = pick;
            let (a, _) = t.edge_ends(e).ok_or_else(|| no("edge without ends"))?;
            let q = pos(next)? - pos(cur)?;
            dir = Some(q * (1.0 / q.norm().max(1e-300)));
            path.push((e, a == cur));
            last = Some(e);
            cur = next;
        }
        if !vg.contains(&cur) {
            return Err(no(format!("column at {v} does not reach the target")));
        }
        columns.push(Column { vertex: v, path });
    }
    // Nested caps: a vertex with no vertical edge is strictly inside the coarse face (an inner
    // vertex of the finer partition) or on its boundary (a chain joint, resolved below).
    let (interior, inner, boundary, near) = if nested {
        let (inner, boundary) = nested_inner(t, &sources, targets[0], &bare)?;
        (Vec::new(), inner, boundary, Vec::new())
    } else {
        let (interior, near) = match_bare_vertices(t, &columns, &bare, &vg, reach == Reach::Near)?;
        (interior, Vec::new(), Vec::new(), near)
    };
    let ends: BTreeSet<EntityId> = columns
        .iter()
        .filter_map(|c| {
            let (e, fwd) = c.path.last()?;
            let (a, b) = t.edge_ends(*e)?;
            Some(if *fwd { b } else { a })
        })
        .chain(interior.iter().map(|p| p[1]))
        .collect();
    if ends.len() != columns.len() + interior.len() {
        return Err(no("two columns end at one target vertex"));
    }
    if nested {
        // Every vertex of the coarse face is the image of a vertex of the finer side.
        if let Some(g) = vg.iter().find(|g| !ends.contains(g)) {
            return Err(no(format!("vertex {g} of the coarse face {} has no vertex of the finer side above it", targets[0])));
        }
    }
    let steps = columns.first().map_or(0, |c| c.path.len());
    // A single piece may have columns of different numbers of edges (a wall split into bands by
    // neighbours of another extent on one side only); their interval counts then add up to the
    // same layer count. A composite stack needs the same steps in every column.
    let uneven = columns.iter().any(|c| c.path.len() != steps);
    if steps == 0 || columns.iter().any(|c| c.path.is_empty()) || (uneven && (members.len() != 1 || reach == Reach::Strict)) {
        return Err(no("columns have different lengths"));
    }
    let linking_of = |m: &(EntityId, Vec<EntityId>)| -> Vec<EntityId> {
        m.1.iter().copied().filter(|f| !sources.contains(f) && !targets.contains(f) && !interfaces_set.contains(f)).collect()
    };
    let mut step_member = Vec::with_capacity(steps);
    for j in 0..steps {
        let e = columns[0].path[j].0;
        let ms: Vec<usize> =
            (0..members.len()).filter(|&i| linking_of(&members[i]).iter().any(|f| t.face_edges(*f).contains(&e))).collect();
        match ms.as_slice() {
            [m] => step_member.push(*m),
            _ => {
                return Err(no(format!("step {j}: edge {e} does not belong to exactly one member")));
            }
        }
    }
    let mut order: Vec<usize> = Vec::new();
    for m in &step_member {
        if !order.contains(m) {
            order.push(*m);
        }
    }
    if order.len() != members.len() {
        return Err(no("a member is not on the column"));
    }
    let step_member: Vec<usize> = step_member.iter().map(|m| order.iter().position(|o| o == m).unwrap_or(0)).collect();
    let mut interfaces = Vec::new();
    for w in order.windows(2) {
        let shared: Vec<EntityId> = members[w[0]].1.iter().copied().filter(|f| members[w[1]].1.contains(f)).collect();
        match shared.as_slice() {
            [f] => interfaces.push(*f),
            _ => return Err(no("consecutive members must share exactly one face")),
        }
    }
    let linking: Vec<EntityId> =
        all.iter().copied().filter(|f| !sources.contains(f) && !targets.contains(f) && !interfaces_set.contains(f)).collect();
    // Face pairing: the ends of the columns of one source face are the vertices of one target.
    let mut pairs: Vec<[EntityId; 2]> = Vec::with_capacity(sources.len());
    if nested {
        pairs.extend(sources.iter().map(|s| [*s, target]));
    } else if sources.len() == 1 {
        pairs.push([source, target]);
    } else {
        let mut taken: Vec<EntityId> = Vec::new();
        for &s in &sources {
            let sv = face_vertices(t, s);
            let mut ends: Vec<EntityId> = columns
                .iter()
                .filter(|c| sv.binary_search(&c.vertex).is_ok())
                .filter_map(|c| {
                    let (e, fwd) = c.path.last()?;
                    let (a, b) = t.edge_ends(*e)?;
                    Some(if *fwd { b } else { a })
                })
                .chain(interior.iter().filter(|p| sv.binary_search(&p[0]).is_ok()).map(|p| p[1]))
                .collect();
            ends.sort_unstable();
            ends.dedup();
            let hits: Vec<EntityId> = targets.iter().copied().filter(|g| face_vertices(t, *g) == ends).collect();
            match hits.as_slice() {
                [g] if !taken.contains(g) => {
                    taken.push(*g);
                    pairs.push([s, *g]);
                }
                _ => {
                    return Err(no(format!(
                        "source face {s}: its columns end at vertices {ends:?}, which are not the vertices of exactly one unused face of the target set {targets:?}; no face-to-face correspondence (many-to-one sweeps are not supported)"
                    )));
                }
            }
        }
    }
    let joints = chain_joints(t, &linking, targets[0], &boundary)?;
    let column_edges: BTreeSet<EntityId> = columns.iter().flat_map(|c| c.path.iter().map(|(e, _)| *e)).collect();
    for l in &linking {
        if coedge_count(t, *l) < 4 {
            return Err(no(format!("linking face {l} has fewer than four coedges")));
        }
        // A linking face must be a strip: one loop, and at least two column coedges
        // (a seam counts twice). Otherwise the pair is not a prism.
        if t.loops(*l).count() != 1 {
            return Err(no(format!("linking face {l} has inner loops (not a strip)")));
        }
        let n = t.coedges(*l).filter(|c| column_edges.contains(&c.key.edge)).count();
        if n < 2 {
            return Err(no(format!("linking face {l} has {n} column coedges")));
        }
    }
    Ok(Columns {
        members: order.iter().map(|&i| members[i].0).collect(),
        source: pairs[0][0],
        target: pairs[0][1],
        more: pairs[1..].to_vec(),
        interfaces,
        linking,
        columns,
        interior,
        sets: Vec::new(),
        inner,
        joints,
        near,
        step_member,
    })
}

/// The vertices of the finer partition `fine` that have no vertical edge: `[vertex, coarse]` for the
/// inner vertices of the face `coarse` (ascending), and the vertices that end an edge walked once by
/// the finer faces. Those lie on the boundary of the union: a joint of a chain of fine edges (see
/// [`chain_joints`]).
fn nested_inner(
    t: &dyn TopologyView,
    fine: &[EntityId],
    coarse: EntityId,
    bare: &[EntityId],
) -> Result<(Vec<[EntityId; 2]>, Vec<EntityId>), SweepError> {
    let walks = walks_of(t, fine);
    let mut inner = Vec::with_capacity(bare.len());
    let mut boundary = Vec::new();
    for &v in bare {
        let ends = |pred: &dyn Fn(usize) -> bool| {
            walks.iter().filter(|(e, (n, _))| pred(*n) && t.edge_ends(**e).is_some_and(|(a, b)| a == v || b == v)).count()
        };
        if ends(&|n| n == 1) > 0 {
            boundary.push(v);
        } else {
            inner.push([v, coarse]);
        }
    }
    inner.sort_unstable();
    boundary.sort_unstable();
    Ok((inner, boundary))
}

/// `[joint, coarse edge]` of the boundary vertices `boundary` of the finer caps that have no vertical
/// edge: the vertex lies on one linking face, and on one edge of that face that is an edge of the
/// coarse face `coarse`, which the fine edges meeting there chain onto (face-sets design 1.3).
///
/// # Errors
/// [`SweepError::NoColumns`] naming the vertex: it is on no linking face or on several, or the
/// linking face has no edge or several edges on the coarse face.
fn chain_joints(
    t: &dyn TopologyView,
    linking: &[EntityId],
    coarse: EntityId,
    boundary: &[EntityId],
) -> Result<Vec<[EntityId; 2]>, SweepError> {
    let coarse_edges: BTreeSet<EntityId> = t.face_edges(coarse).iter().copied().collect();
    let mut out = Vec::with_capacity(boundary.len());
    for &v in boundary {
        let on: Vec<EntityId> = linking
            .iter()
            .copied()
            .filter(|l| t.face_edges(*l).iter().any(|e| t.edge_ends(*e).is_some_and(|(a, b)| a == v || b == v)))
            .collect();
        let [l] = on.as_slice() else {
            return Err(no(format!(
                "vertex {v} of the finer caps has no vertical edge and lies on {} linking faces (a joint is on exactly one)",
                on.len()
            )));
        };
        let es: Vec<EntityId> =
            t.face_edges(*l).iter().copied().filter(|e| coarse_edges.contains(e)).collect::<BTreeSet<_>>().into_iter().collect();
        let [e] = es.as_slice() else {
            return Err(no(format!(
                "vertex {v} of the finer caps lies on the boundary of the coarse face {coarse}, but the linking face {l} has {} edges on it (a joint needs exactly one)",
                es.len()
            )));
        };
        out.push([v, *e]);
    }
    out.sort_unstable();
    Ok(out)
}

/// Per edge of the faces `faces`: the number of coedges walked and the distinct faces walking it.
pub(crate) fn walks_of(t: &dyn TopologyView, faces: &[EntityId]) -> BTreeMap<EntityId, (usize, Vec<EntityId>)> {
    let mut walks: BTreeMap<EntityId, (usize, Vec<EntityId>)> = BTreeMap::new();
    for &f in faces {
        for c in t.coedges(f).filter(|c| c.kind == CoedgeKind::Edge) {
            let row = walks.entry(c.key.edge).or_default();
            row.0 += 1;
            if !row.1.contains(&f) {
                row.1.push(f);
            }
        }
    }
    walks
}

/// Every `[source, target]` bare-vertex pair, and the near ones among them (both ascending).
type Matched = (Vec<[EntityId; 2]>, Vec<[EntityId; 2]>);

/// Match the vertices that have no vertical edge to target vertices: the target is the free
/// target vertex one common translation away, the translation being that of every column.
/// Refuses (with the interior-vertex sentence) when the columns do not share one translation
/// (a twist) or a vertex finds no unique image.
///
/// With `near`, a vertex that has no image within the tolerance is matched to the free target vertex
/// nearest its image if that is within [`NEAR_KAPPA`] of the shortest model edge at the two vertices
/// and no other free target vertex is (and no other bare vertex claims it); else the refusal names
/// the distance and the limit. Returns every pair and the near ones among them, both ascending.
fn match_bare_vertices(
    t: &dyn TopologyView,
    columns: &[Column],
    bare: &[EntityId],
    vg: &[EntityId],
    near: bool,
) -> Result<Matched, SweepError> {
    let Some(&first_bare) = bare.first() else { return Ok((Vec::new(), Vec::new())) };
    let refuse =
        |why: &str| no(format!("vertex {first_bare} needs exactly one linking edge, found 0{}{why}", interior_vertex_hint(true, 0)));
    let pos = |v: EntityId| geom::vertex_point(t, v).map_err(|e| no(e.to_string()));
    let tol = t.tolerance().linear;
    let mut shift: Option<Vector3> = None;
    let mut used: BTreeSet<EntityId> = BTreeSet::new();
    for c in columns {
        let Some((e, fwd)) = c.path.last() else { continue };
        let (a, b) = t.edge_ends(*e).ok_or_else(|| no("edge without ends"))?;
        let end = if *fwd { b } else { a };
        let d = pos(end)? - pos(c.vertex)?;
        match shift {
            None => shift = Some(d),
            Some(s) if (d - s).norm() > tol => return Err(refuse(" (the columns are not one translation)")),
            Some(_) => {}
        }
        used.insert(end);
    }
    let shift = shift.ok_or_else(|| refuse(""))?;
    let mut out = Vec::with_capacity(bare.len());
    let mut loose: Vec<EntityId> = Vec::new();
    for &v in bare {
        let want = pos(v)? + shift;
        let mut hit: Option<EntityId> = None;
        for &g in vg.iter().filter(|g| !used.contains(*g)) {
            if (pos(g)? - want).norm() <= tol {
                if hit.is_some() {
                    return Err(refuse(" (two target vertices match)"));
                }
                hit = Some(g);
            }
        }
        match hit {
            Some(g) => {
                used.insert(g);
                out.push([v, g]);
            }
            None if near => loose.push(v),
            None => return Err(refuse(" (no target vertex one translation away)")),
        }
    }
    // The near pairs are made after every exact one, among the target vertices left.
    let mut nears: Vec<[EntityId; 2]> = Vec::with_capacity(loose.len());
    for &v in &loose {
        let want = pos(v)? + shift;
        let mut free: Vec<(f64, EntityId)> = Vec::new();
        for &g in vg.iter().filter(|g| !used.contains(*g)) {
            free.push(((pos(g)? - want).norm(), g));
        }
        free.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let Some(&(delta, g)) = free.first() else {
            return Err(no(format!("vertex {v} of the source has no free vertex on the target to match")));
        };
        let l = shortest_edge_at(t, &[v, g])?;
        let limit = NEAR_KAPPA * l;
        if delta > limit {
            return Err(SweepError::near_beyond_limit(v, g, delta, limit, NEAR_KAPPA, l));
        }
        // Another target vertex within the limit of this image: the match is not unique.
        if let Some(&(d2, g2)) = free.get(1).filter(|x| x.0 <= NEAR_KAPPA * shortest_edge_at(t, &[v, x.1]).unwrap_or(l)) {
            return Err(SweepError::NearAmbiguous(format!(
                "vertex {v} of the source: the target vertices {g} ({delta:.3e}) and {g2} ({d2:.3e}) are both within the near limit of its image"
            )));
        }
        // Another source vertex that would take the same target vertex.
        for &w in loose.iter().filter(|w| **w != v) {
            let d = (pos(g)? - (pos(w)? + shift)).norm();
            if d <= NEAR_KAPPA * shortest_edge_at(t, &[w, g]).unwrap_or(l) {
                return Err(SweepError::NearAmbiguous(format!(
                    "vertices {v} and {w} of the source are both within the near limit of the target vertex {g} ({delta:.3e} and {d:.3e})"
                )));
            }
        }
        used.insert(g);
        nears.push([v, g]);
    }
    out.extend(nears.iter().copied());
    out.sort_unstable();
    nears.sort_unstable();
    Ok((out, nears))
}

/// The length of the shortest edge of the model that ends at one of `vs`.
fn shortest_edge_at(t: &dyn TopologyView, vs: &[EntityId]) -> Result<f64, SweepError> {
    let mut least = f64::INFINITY;
    for &v in vs {
        for inc in t.coboundary(v) {
            if inc.cell.kind() != sm_core::EntityKind::TopoEdge || t.flags(inc.cell).contains(CellFlags::DEGENERATE) {
                continue;
            }
            least = least.min(geom::edge_length(t, inc.cell).map_err(|e| no(e.to_string()))?);
        }
    }
    if least.is_finite() { Ok(least) } else { Err(no(format!("vertices {vs:?} have no edge"))) }
}

/// The interior-vertex hint: only when the walk is still at its start vertex with no linking edge.
fn interior_vertex_hint(at_start: bool, n_cands: usize) -> &'static str {
    if at_start && n_cands == 0 {
        "; an imprinted line with an interior vertex is not supported (end the line at vertices of the source boundary)"
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::interior_vertex_hint;

    #[test]
    fn hint_only_at_the_start_vertex_without_candidates() {
        assert!(interior_vertex_hint(true, 0).contains("interior vertex"));
        assert_eq!(interior_vertex_hint(false, 0), "", "mid-path dead end must not claim an imprint");
        assert_eq!(interior_vertex_hint(true, 2), "");
        assert_eq!(interior_vertex_hint(false, 2), "");
    }
}
