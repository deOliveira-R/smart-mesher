//! Level layers (W6-11 MARKS; `docs/design/w6/beavrs-quality.md` sections 10 and 12).
//!
//! A swept piece is a set of columns (paths of vertical edges). When the columns of a piece have
//! vertices at different heights, its cells are slanted. Level layers give every column of a piece
//! the same layer boundaries: the heights of the piece are closed over the vertical edges that
//! pieces share ([`close_levels`]), the number of intervals of every slab (a layer of a piece) is
//! decided here ([`slab_count`], then the weight limiter), and the plan stores, per marked edge,
//! the cuts and the counts of its slabs ([`EdgeSlabs`]). The interval solver only sees hard counts.
//!
//! **Heights and directions (binding).** A height is the coordinate along the sweep axis: one scalar
//! for the whole model, not the distance from a source cap. A column's heights are strictly monotone
//! (up or down). The own direction of an edge is its start vertex to its end vertex; cuts and counts
//! follow it, so `counts[0]` is the slab at the start vertex. Nothing downstream flips them.

use crate::target::Target;
use serde::{Deserialize, Serialize};
use sm_core::EntityId;
use std::collections::{BTreeMap, BTreeSet};

/// Whether level layers are on (a model setting, `Defaults::layers`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum LayerMode {
    /// No leveling: the plan is what it was before this option existed.
    #[default]
    Off,
    /// Close the heights of the swept pieces over shared vertical edges and fix the slab counts.
    Level,
}

impl LayerMode {
    /// True for [`LayerMode::Off`] (serde skip predicate).
    pub fn is_off(&self) -> bool {
        matches!(self, LayerMode::Off)
    }
}

/// Which end of a piece a cap face closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub enum CapSide {
    /// The face at the lowest height of the piece.
    Lower,
    /// The face at the highest height of the piece.
    Upper,
}

/// One column of a swept piece, in walk order from its start vertex.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LevelColumn {
    /// Per step: the edge, and whether the walk follows the edge's own direction (start vertex to end vertex).
    pub steps: Vec<(EntityId, bool)>,
    /// `steps.len() + 1` heights: `heights[k]` is the height of the k-th vertex of the walk.
    pub heights: Vec<f64>,
}

/// What a swept piece tells the planner about its columns ([`crate::Scheme::level_columns`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LevelColumns {
    /// The columns.
    pub columns: Vec<LevelColumn>,
    /// The faces that close the piece at its lowest and its highest height. Two pieces that list the
    /// same face, one `Upper` and one `Lower`, are stacked on it (the weight check).
    pub caps: Vec<(EntityId, CapSide)>,
}

/// The slabs of one marked vertical edge, in the edge's own direction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EdgeSlabs {
    /// The edge.
    pub edge: EntityId,
    /// Arc-length fractions in (0, 1), strictly increasing along the edge's own direction.
    pub cuts: Vec<f64>,
    /// Intervals of each slab in that same order (`counts[0]` touches the start vertex); `cuts.len() + 1` values, each at least 1.
    pub counts: Vec<u32>,
    /// Per cut, the piece of least id whose own columns hold the height the cut comes from.
    pub asked_by: Vec<Target>,
}

impl EdgeSlabs {
    /// Total intervals of the edge.
    pub fn total(&self) -> u32 {
        self.counts.iter().sum()
    }

    /// The marks resolved: `(node index from the start vertex, fraction)` per cut. The cuts are nodes.
    pub fn marks(&self) -> Vec<(u32, f64)> {
        let mut acc = 0u32;
        self.cuts
            .iter()
            .zip(&self.counts)
            .map(|(f, n)| {
                acc += n;
                (acc, *f)
            })
            .collect()
    }
}

/// The count of an edge decided by the closure (every edge of a leveled piece has one).
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeTotal {
    /// The edge.
    pub edge: EntityId,
    /// Its total number of intervals.
    pub count: u32,
    /// The piece that asked (least id), for the refusals that name it.
    pub asked_by: Target,
}

/// Settings of [`close_levels`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelConfig {
    /// Two heights closer than this are one height (the linear tolerance of the model).
    pub tolerance: f64,
    /// Interpolation-weight floor of the limiter (`t / (t + H)` of two stacked layers); 0 or less switches it off.
    pub weight_floor: f64,
}

impl Default for LevelConfig {
    fn default() -> Self {
        Self { tolerance: 1e-6, weight_floor: 0.05 }
    }
}

/// Counts of the closure (the figures of section 12.2 of the design).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelStats {
    /// Pieces given.
    pub pieces: usize,
    /// Distinct heights.
    pub heights: usize,
    /// Rounds to the fixed point.
    pub rounds: usize,
    /// New (piece, height) pairs per round.
    pub per_round: Vec<usize>,
    /// Pieces whose columns have different height sets.
    pub asking: usize,
    /// Pieces that gain a height.
    pub reached: usize,
    /// Of those, pieces that did not ask.
    pub reached_not_asking: usize,
    /// Most heights one piece gains.
    pub max_gained: usize,
    /// Vertical edges in the columns.
    pub edges: usize,
    /// Edges owned by two pieces or more.
    pub shared_edges: usize,
    /// Edges that get a mark, and the marks `(edge, height)`.
    pub marked_edges: usize,
    /// Marks `(edge, height)`.
    pub marks: usize,
    /// Pieces by distance from an asking piece along marked edges (index 0 asks).
    pub distance: Vec<usize>,
    /// Pieces on no path from an asking piece.
    pub unreached: usize,
    /// Slab classes.
    pub classes: usize,
    /// Class pairs stacked inside a piece, and across a cap face.
    pub pairs_within: usize,
    /// Class pairs stacked across a cap face.
    pub pairs_cross: usize,
    /// Slab classes the limiter refined.
    pub refined: usize,
    /// Layers of all the pieces by the count rule, and after the limiter.
    pub layers_rule: u64,
    /// Layers after the limiter.
    pub layers: u64,
    /// Smallest weight of the stacked pairs after the limiter (1.0 with no pair).
    pub min_weight: f64,
}

/// The result of [`close_levels`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelClosure {
    /// The marked edges, ascending.
    pub slabs: Vec<EdgeSlabs>,
    /// The count of every edge of a leveled piece, ascending by edge.
    pub totals: Vec<EdgeTotal>,
    /// The pieces that ask, are reached, or own a refined slab; ascending.
    pub leveled: Vec<Target>,
    /// Layers per piece after the limiter, in the order of the pieces.
    pub layers: Vec<(Target, u32)>,
    /// Layers per piece by the count rule alone, before the limiter.
    pub layers_rule: Vec<(Target, u32)>,
    /// The counts.
    pub stats: LevelStats,
}

/// Why the heights could not be closed.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum LevelError {
    /// A column is malformed (lengths, order, non-finite or repeated heights).
    #[error("{piece}: level columns are malformed: {reason}")]
    Shape {
        /// The piece.
        piece: String,
        /// What is wrong.
        reason: String,
    },
    /// Two columns give one edge different heights.
    #[error("edge {edge}: two columns disagree on its heights ({a} and {b})")]
    Direction {
        /// The edge.
        edge: EntityId,
        /// One piece.
        a: String,
        /// The other piece.
        b: String,
    },
    /// The goal of an edge is not a positive number.
    #[error("edge {edge}: no positive interval goal ({goal})")]
    Goal {
        /// The edge.
        edge: EntityId,
        /// The goal given.
        goal: f64,
    },
    /// The weight limiter did not settle.
    #[error("the weight limiter did not settle in {0} rounds")]
    Limiter(usize),
}

fn name(t: Target) -> String {
    t.entity().map_or_else(|| format!("{t:?}"), |e| e.to_string())
}

/// Intervals of a stretch of `len` for the size goal `size`: the nearest integer, at least 1. An exact half
/// (`len / size = 1.5`) goes **down**, as the interval solver does today; the tolerance is 1e-9 on the ratio.
pub fn slab_count(len: f64, size: f64) -> u32 {
    slab_count_ratio(len / size)
}

/// [`slab_count`] of the ratio `len / size`.
pub fn slab_count_ratio(x: f64) -> u32 {
    (x + 0.5 - 1e-9).floor().max(1.0) as u32
}

/// The fewest intervals of a stretch of `len` whose layers are at most `ratio` times as thick as `thin`.
fn limited_count(len: f64, ratio: f64, thin: f64) -> u32 {
    (len / (ratio * thin) * (1.0 - 1e-12)).ceil().max(1.0) as u32
}

fn find(d: &mut [usize], mut x: usize) -> usize {
    while d[x] != x {
        d[x] = d[d[x]];
        x = d[x];
    }
    x
}

struct Col {
    edges: Vec<EntityId>,
    h: Vec<usize>,
}

/// Close the heights of `pieces` over the vertical edges they share and decide the slab counts.
///
/// `goal_of(edge)` is the real-valued interval goal of the edge (its length over its size). The result
/// is the least fixed point of the closure and does not depend on the order of `pieces` (they are
/// sorted by target first) or on any thread count.
///
/// # Errors
/// [`LevelError`] for malformed columns, edges that two columns give different heights, a goal that is not positive.
pub fn close_levels(
    pieces: &[(Target, LevelColumns)],
    goal_of: &dyn Fn(EntityId) -> f64,
    cfg: &LevelConfig,
) -> Result<LevelClosure, LevelError> {
    let mut order: Vec<usize> = (0..pieces.len()).collect();
    order.sort_by_key(|&i| pieces[i].0);
    let pcs: Vec<&(Target, LevelColumns)> = order.iter().map(|&i| &pieces[i]).collect();
    let np = pcs.len();

    // Heights: clusters at the tolerance, global, so that pieces agree on a height.
    let mut zs: Vec<f64> = Vec::new();
    for (t, lc) in &pcs {
        for c in &lc.columns {
            if c.heights.len() != c.steps.len() + 1 || c.steps.is_empty() {
                return Err(LevelError::Shape {
                    piece: name(*t),
                    reason: "a column needs at least one step and one more height than steps".into(),
                });
            }
            if c.heights.iter().any(|z| !z.is_finite()) {
                return Err(LevelError::Shape { piece: name(*t), reason: "a height is not finite".into() });
            }
            zs.extend_from_slice(&c.heights);
        }
    }
    zs.sort_by(f64::total_cmp);
    let mut reps: Vec<f64> = Vec::new();
    for z in &zs {
        if reps.last().is_none_or(|r| z - r > cfg.tolerance) {
            reps.push(*z);
        }
    }
    let idx = |z: f64| reps.partition_point(|r| *r < z - cfg.tolerance);

    // Columns with cluster heights; own direction of every edge; owners.
    let mut cols: Vec<Vec<Col>> = Vec::with_capacity(np);
    let mut span: BTreeMap<EntityId, (usize, usize)> = BTreeMap::new();
    let mut own: BTreeMap<EntityId, (usize, usize, usize)> = BTreeMap::new();
    let mut owners: BTreeMap<EntityId, Vec<usize>> = BTreeMap::new();
    for (pi, (t, lc)) in pcs.iter().enumerate() {
        let mut v = Vec::new();
        for c in &lc.columns {
            let h: Vec<usize> = c.heights.iter().map(|z| idx(*z)).collect();
            let up = h[0] < h[h.len() - 1];
            if h.windows(2).any(|w| if up { w[0] >= w[1] } else { w[0] <= w[1] }) {
                return Err(LevelError::Shape { piece: name(*t), reason: "the heights of a column are not strictly monotone".into() });
            }
            for (k, (e, fwd)) in c.steps.iter().enumerate() {
                let (a, b) = (h[k], h[k + 1]);
                span.insert(*e, (a.min(b), a.max(b)));
                let (zs, ze) = if *fwd { (a, b) } else { (b, a) };
                if let Some(prev) = own.insert(*e, (zs, ze, pi))
                    && (prev.0, prev.1) != (zs, ze)
                {
                    return Err(LevelError::Direction { edge: *e, a: name(pcs[prev.2].0), b: name(*t) });
                }
                let o = owners.entry(*e).or_default();
                if o.last() != Some(&pi) {
                    o.push(pi);
                }
            }
            v.push(Col { edges: c.steps.iter().map(|s| s.0).collect(), h });
        }
        cols.push(v);
    }
    // `owners` lists are ascending (pieces are visited in order); an edge walked by two columns of one piece counts once.

    // U0 and the closure; `origin[p][g]` is the piece whose own columns hold the height `g` that reached `p`.
    let own_sets: Vec<BTreeSet<usize>> = cols.iter().map(|cs| cs.iter().flat_map(|c| c.h.iter().copied()).collect()).collect();
    let mut u = own_sets.clone();
    let mut origin: Vec<BTreeMap<usize, usize>> = own_sets.iter().enumerate().map(|(p, s)| s.iter().map(|g| (*g, p)).collect()).collect();
    let asks: Vec<bool> =
        cols.iter().enumerate().map(|(p, cs)| cs.iter().any(|c| c.h.iter().copied().collect::<BTreeSet<_>>() != own_sets[p])).collect();
    let mut per_round: Vec<usize> = Vec::new();
    loop {
        let mut add: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for (e, o) in &owners {
            if o.len() < 2 {
                continue;
            }
            let (lo, hi) = span[e];
            for &p in o {
                for &g in u[p].range(lo + 1..hi) {
                    for &q in o {
                        if q != p && !u[q].contains(&g) {
                            let from = origin[p][&g];
                            let slot = add.entry((q, g)).or_insert(from);
                            *slot = (*slot).min(from);
                        }
                    }
                }
            }
        }
        if add.is_empty() {
            break;
        }
        per_round.push(add.len());
        for ((q, g), from) in add {
            u[q].insert(g);
            origin[q].insert(g, from);
        }
    }
    let gained: Vec<usize> = (0..np).map(|p| u[p].len() - own_sets[p].len()).collect();
    let reached: Vec<bool> = gained.iter().map(|g| *g > 0).collect();

    // Marks of every edge: the heights strictly inside it that any owner holds.
    let mut marks: BTreeMap<EntityId, Vec<usize>> = BTreeMap::new();
    for (e, o) in &owners {
        let (lo, hi) = span[e];
        let m: BTreeSet<usize> = o.iter().flat_map(|&p| u[p].range(lo + 1..hi).copied()).collect();
        if !m.is_empty() {
            marks.insert(*e, m.into_iter().collect());
        }
    }

    // Distance from the asking pieces along marked edges.
    let mut dist: Vec<Option<usize>> = vec![None; np];
    let mut frontier: Vec<usize> = (0..np).filter(|p| asks[*p]).collect();
    for p in &frontier {
        dist[*p] = Some(0);
    }
    let mut d = 0;
    while !frontier.is_empty() {
        d += 1;
        let mut next: BTreeSet<usize> = BTreeSet::new();
        for e in marks.keys() {
            let o = &owners[e];
            if o.iter().any(|p| frontier.binary_search(p).is_ok()) {
                for &q in o {
                    if dist[q].is_none() {
                        next.insert(q);
                    }
                }
            }
        }
        for q in &next {
            dist[*q] = Some(d);
        }
        frontier = next.into_iter().collect();
    }
    let max_d = dist.iter().flatten().copied().max().unwrap_or(0);
    let mut distance = vec![0usize; if dist.iter().any(Option::is_some) { max_d + 1 } else { 0 }];
    for x in dist.iter().flatten() {
        distance[*x] += 1;
    }

    // Slab classes: a slab is (edge, lower height, upper height); the slabs of the columns of a piece are tied and two
    // pieces share a slab through the edge. A class has the count of its finest member.
    let mut key_ix: BTreeMap<(EntityId, usize, usize), usize> = BTreeMap::new();
    let mut dsu: Vec<usize> = Vec::new();
    let mut key_x: Vec<f64> = Vec::new();
    let mut piece_slabs: Vec<Vec<(usize, usize, usize)>> = Vec::with_capacity(np);
    for p in 0..np {
        let gs: Vec<usize> = u[p].iter().copied().collect();
        let mut layer: Vec<Option<usize>> = vec![None; gs.len().saturating_sub(1)];
        for c in &cols[p] {
            for (k, e) in c.edges.iter().enumerate() {
                let (lo, hi) = (c.h[k].min(c.h[k + 1]), c.h[k].max(c.h[k + 1]));
                let (i0, i1) = (gs.binary_search(&lo).unwrap_or(0), gs.binary_search(&hi).unwrap_or(0));
                let goal = goal_of(*e);
                if !(goal.is_finite() && goal > 0.0) {
                    return Err(LevelError::Goal { edge: *e, goal });
                }
                let edge_len = reps[hi] - reps[lo];
                for i in i0..i1 {
                    let (w0, w1) = (gs[i], gs[i + 1]);
                    let id = *key_ix.entry((*e, w0, w1)).or_insert_with(|| {
                        dsu.push(dsu.len());
                        key_x.push(0.0);
                        dsu.len() - 1
                    });
                    let x = (reps[w1] - reps[w0]) * goal / edge_len;
                    key_x[id] = key_x[id].max(x);
                    match layer[i] {
                        None => layer[i] = Some(id),
                        Some(f) => {
                            let (ra, rb) = (find(&mut dsu, f), find(&mut dsu, id));
                            dsu[ra] = rb;
                        }
                    }
                }
            }
        }
        let mut v = Vec::with_capacity(layer.len());
        for (i, l) in layer.into_iter().enumerate() {
            match l {
                Some(id) => v.push((gs[i], gs[i + 1], id)),
                None => {
                    return Err(LevelError::Shape {
                        piece: name(pcs[p].0),
                        reason: "a layer of the closed heights has no column edge".into(),
                    });
                }
            }
        }
        piece_slabs.push(v);
    }
    // Class numbering in first-appearance order; x of a class is the largest of its members.
    let mut root_class: BTreeMap<usize, usize> = BTreeMap::new();
    let mut cls_len: Vec<f64> = Vec::new();
    let mut cls_x: Vec<f64> = Vec::new();
    let mut pcls: Vec<Vec<usize>> = Vec::with_capacity(np);
    for slabs in &piece_slabs {
        let mut v = Vec::with_capacity(slabs.len());
        for &(g0, g1, id) in slabs {
            let r = find(&mut dsu, id);
            let n = root_class.len();
            let c = *root_class.entry(r).or_insert_with(|| {
                cls_len.push(reps[g1] - reps[g0]);
                cls_x.push(0.0);
                n
            });
            v.push(c);
        }
        pcls.push(v);
    }
    for (id, x) in key_x.iter().enumerate() {
        let r = find(&mut dsu, id);
        let c = root_class[&r];
        cls_x[c] = cls_x[c].max(*x);
    }
    let ncls = cls_len.len();
    let cnt0: Vec<u32> = cls_x.iter().map(|x| slab_count_ratio(*x)).collect();
    let mut cnt = cnt0.clone();

    // Weight limiter: pairs of classes stacked inside a piece or across a cap face.
    let mut within: BTreeSet<(usize, usize)> = BTreeSet::new();
    for v in &pcls {
        for w in v.windows(2) {
            within.insert((w[0].min(w[1]), w[0].max(w[1])));
        }
    }
    let mut by_face: BTreeMap<EntityId, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for (pi, (_, lc)) in pcs.iter().enumerate() {
        for (f, side) in &lc.caps {
            let e = by_face.entry(*f).or_default();
            match side {
                CapSide::Upper => e.0.push(pi),
                CapSide::Lower => e.1.push(pi),
            }
        }
    }
    let mut cross: BTreeSet<(usize, usize)> = BTreeSet::new();
    for (up, low) in by_face.values() {
        for &a in up {
            for &b in low {
                if let (Some(x), Some(y)) = (pcls[a].last(), pcls[b].first()) {
                    cross.insert((*x.min(y), *x.max(y)));
                }
            }
        }
    }
    let th = |c: usize, cnt: &[u32]| cls_len[c] / f64::from(cnt[c]);
    let floor = cfg.weight_floor;
    let mut min_weight = 1.0f64;
    if floor > 0.0 && floor.is_finite() {
        let ratio = 1.0 / floor - 1.0;
        let cap = 100_000usize;
        let mut rounds = 0usize;
        loop {
            let mut changed = false;
            for (a, b) in within.iter().chain(cross.iter()) {
                let (ta, tb) = (th(*a, &cnt), th(*b, &cnt));
                if ta.min(tb) / (ta + tb) >= floor {
                    continue;
                }
                let (thick, thin) = if ta > tb { (*a, tb) } else { (*b, ta) };
                let need = limited_count(cls_len[thick], ratio, thin);
                if need > cnt[thick] {
                    cnt[thick] = need;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
            rounds += 1;
            if rounds > cap {
                return Err(LevelError::Limiter(cap));
            }
        }
    }
    for (a, b) in within.iter().chain(cross.iter()) {
        let (ta, tb) = (th(*a, &cnt), th(*b, &cnt));
        min_weight = min_weight.min(ta.min(tb) / (ta + tb));
    }
    let refined: Vec<bool> = (0..ncls).map(|c| cnt[c] != cnt0[c]).collect();

    // Leveled pieces, their layers.
    let layers: Vec<u32> = pcls.iter().map(|v| v.iter().map(|c| cnt[*c]).sum()).collect();
    let layers_rule: Vec<u32> = pcls.iter().map(|v| v.iter().map(|c| cnt0[*c]).sum()).collect();
    let leveled_ix: Vec<usize> = (0..np).filter(|p| asks[*p] || reached[*p] || pcls[*p].iter().any(|c| refined[*c])).collect();
    let is_leveled: Vec<bool> = {
        let mut v = vec![false; np];
        for p in &leveled_ix {
            v[*p] = true;
        }
        v
    };

    // Edge records.
    let class_of = |dsu: &mut Vec<usize>, e: EntityId, a: usize, b: usize| -> usize { root_class[&find(dsu, key_ix[&(e, a, b)])] };
    let mut slabs: Vec<EdgeSlabs> = Vec::new();
    for (e, m) in &marks {
        let (lo, hi) = span[e];
        let (zs_, ze_, _) = own[e];
        let mut hs: Vec<usize> = Vec::with_capacity(m.len() + 2);
        hs.push(lo);
        hs.extend(m.iter().copied());
        hs.push(hi);
        let mut counts: Vec<u32> = hs.windows(2).map(|w| cnt[class_of(&mut dsu, *e, w[0], w[1])]).collect();
        let mut cut_g: Vec<usize> = m.clone();
        let denom = reps[ze_] - reps[zs_];
        if zs_ > ze_ {
            counts.reverse();
            cut_g.reverse();
        }
        let cuts: Vec<f64> = cut_g.iter().map(|g| (reps[*g] - reps[zs_]) / denom).collect();
        let asked_by: Vec<Target> = cut_g
            .iter()
            .map(|g| {
                let from = owners[e].iter().filter_map(|p| origin[*p].get(g).copied()).min().unwrap_or(owners[e][0]);
                pcs[from].0
            })
            .collect();
        slabs.push(EdgeSlabs { edge: *e, cuts, counts, asked_by });
    }
    let mut totals: Vec<EdgeTotal> = Vec::new();
    let mut seen: BTreeSet<EntityId> = BTreeSet::new();
    for &p in &leveled_ix {
        for c in &cols[p] {
            for e in &c.edges {
                if !seen.insert(*e) {
                    continue;
                }
                let (lo, hi) = span[e];
                let hs: Vec<usize> =
                    std::iter::once(lo).chain(marks.get(e).into_iter().flatten().copied()).chain(std::iter::once(hi)).collect();
                let count: u32 = hs.windows(2).map(|w| cnt[class_of(&mut dsu, *e, w[0], w[1])]).sum();
                let asked_by = match slabs.binary_search_by(|s| s.edge.cmp(e)) {
                    Ok(i) => slabs[i].asked_by[0],
                    Err(_) => pcs[owners[e].iter().copied().find(|q| is_leveled[*q]).unwrap_or(p)].0,
                };
                totals.push(EdgeTotal { edge: *e, count, asked_by });
            }
        }
    }
    totals.sort_by_key(|t| t.edge);

    let stats = LevelStats {
        pieces: np,
        heights: reps.len(),
        rounds: per_round.len(),
        per_round,
        asking: asks.iter().filter(|a| **a).count(),
        reached: reached.iter().filter(|a| **a).count(),
        reached_not_asking: (0..np).filter(|p| reached[*p] && !asks[*p]).count(),
        max_gained: gained.iter().copied().max().unwrap_or(0),
        edges: span.len(),
        shared_edges: owners.values().filter(|o| o.len() > 1).count(),
        marked_edges: marks.len(),
        marks: marks.values().map(Vec::len).sum(),
        distance,
        unreached: dist.iter().filter(|d| d.is_none()).count(),
        classes: ncls,
        pairs_within: within.len(),
        pairs_cross: cross.len(),
        refined: refined.iter().filter(|r| **r).count(),
        layers_rule: layers_rule.iter().map(|x| u64::from(*x)).sum(),
        layers: layers.iter().map(|x| u64::from(*x)).sum(),
        min_weight,
    };
    Ok(LevelClosure {
        slabs,
        totals,
        leveled: leveled_ix.iter().map(|p| pcs[*p].0).collect(),
        layers: pcs.iter().zip(&layers).map(|(p, l)| (p.0, *l)).collect(),
        layers_rule: pcs.iter().zip(&layers_rule).map(|(p, l)| (p.0, *l)).collect(),
        stats,
    })
}
