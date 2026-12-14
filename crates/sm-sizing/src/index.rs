//! A bounding-box tree over the features of a size field, so a query visits only the features
//! that can decide the answer. Internal to the crate.
//!
//! **Why the result is bit-identical to the linear loop.** A feature is skipped only when it is
//! *proven* unable to change the running minimum:
//!
//! * `stab`: the query is outside the box the feature itself tests first (the very same
//!   `lo`/`hi` values, so the comparison is exact: the feature would answer `None`); or
//! * `reach`: the query is farther from the feature's `enclosure` than the feature's reach, so
//!   its distance `d` exceeds the reach and it answers `None`; or
//! * `value`: its value is `base + grade * d` with `d >= dist(query, enclosure)` and `base`
//!   a lower bound of the size term, and that bound is already above the running minimum.
//!
//! The `enclosure` is a box that contains every point of the carrier the feature can measure a
//! distance to (see the constructors in `curvature` and `thickness`; anything not enclosed
//! rigorously gets the infinite box, which is never pruned by distance). Floating-point rounding
//! in the distance bound is absorbed by shrinking the bound by [`SAFETY`] times the coordinate
//! scale (`1e-9`, about `10^7` ulps), and every enclosure is inflated by the same amount when it
//! is built. A feature that is not skipped is evaluated by the unchanged code, so it has the
//! same bits as before.
//!
//! The tree is built by sorting with total orders (ties by feature index), so it is the same
//! for any thread count; queries use a fixed-size stack and no heap.

/// Relative safety margin applied to every distance bound (see the module docs).
pub(crate) const SAFETY: f64 = 1e-9;

/// Most items in a leaf.
const LEAF: usize = 4;
/// Stack capacity: both build modes halve the item range, so the depth is at most 32.
pub(crate) const STACK: usize = 64;

/// An axis-aligned box.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Aabb {
    pub lo: [f64; 3],
    pub hi: [f64; 3],
}

impl Aabb {
    /// The box that contains everything (never prunes by distance).
    pub const ALL: Aabb = Aabb { lo: [f64::NEG_INFINITY; 3], hi: [f64::INFINITY; 3] };

    /// The box a feature tests the query against (`lo`, `hi` as it compares them). A NaN bound
    /// never rejects in that comparison, so it is the infinite box here too.
    pub fn stab(lo: [f64; 3], hi: [f64; 3]) -> Aabb {
        if lo.iter().chain(&hi).any(|x| x.is_nan()) { Aabb::ALL } else { Aabb { lo, hi } }
    }

    /// The box of `pts`, inflated by [`SAFETY`] times its coordinate scale; the infinite box if
    /// there are none or a coordinate is not finite.
    pub fn of_points(pts: impl IntoIterator<Item = [f64; 3]>) -> Aabb {
        let mut b = Aabb { lo: [f64::INFINITY; 3], hi: [f64::NEG_INFINITY; 3] };
        for p in pts {
            if p.iter().any(|x| !x.is_finite()) {
                return Aabb::ALL;
            }
            for (k, x) in p.into_iter().enumerate() {
                b.lo[k] = b.lo[k].min(x);
                b.hi[k] = b.hi[k].max(x);
            }
        }
        b.inflated()
    }

    /// Inflate by [`SAFETY`] times the scale (largest absolute coordinate plus the extent).
    pub fn inflated(self) -> Aabb {
        if !self.finite() {
            return Aabb::ALL;
        }
        let pad = SAFETY * (self.scale() + 1e-300);
        Aabb { lo: self.lo.map(|x| x - pad), hi: self.hi.map(|x| x + pad) }
    }

    fn finite(&self) -> bool {
        (0..3).all(|k| self.lo[k].is_finite() && self.hi[k].is_finite() && self.lo[k] <= self.hi[k])
    }

    /// Largest absolute coordinate plus the largest extent; 0 for an infinite box.
    pub fn scale(&self) -> f64 {
        if !self.finite() {
            return 0.0;
        }
        let m = (0..3).map(|k| self.lo[k].abs().max(self.hi[k].abs())).fold(0.0, f64::max);
        let e = (0..3).map(|k| self.hi[k] - self.lo[k]).fold(0.0, f64::max);
        m + e
    }

    fn union(&mut self, o: &Aabb) {
        for k in 0..3 {
            self.lo[k] = self.lo[k].min(o.lo[k]);
            self.hi[k] = self.hi[k].max(o.hi[k]);
        }
    }

    fn center(&self) -> [f64; 3] {
        let c = |k: usize| 0.5 * (self.lo[k] + self.hi[k]);
        let v = [c(0), c(1), c(2)];
        if v.iter().all(|x| x.is_finite()) { v } else { [0.0; 3] }
    }

    /// Euclidean distance from `p` to the box (0 inside, 0 for the infinite box). The sum of
    /// squares is scaled by the largest component, so it does not overflow for components up
    /// to `f64::MAX`; the result is `inf` only when the distance itself exceeds `f64::MAX`
    /// (or a component does, or `p` is not finite). The few-ulp rounding is absorbed by
    /// [`SAFETY`] in `live`.
    pub fn dist(&self, p: [f64; 3]) -> f64 {
        let c = |k: usize| (self.lo[k] - p[k]).max(p[k] - self.hi[k]).max(0.0);
        let v = [c(0), c(1), c(2)];
        let m = v[0].max(v[1]).max(v[2]);
        if m == 0.0 || !m.is_finite() {
            return m;
        }
        let s: f64 = v.iter().map(|x| (x / m) * (x / m)).sum();
        m * s.sqrt()
    }
}

/// What bounds a feature (or all the features below a node).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bounds {
    /// The box the feature tests the query against first (its own padded box).
    pub stab: Aabb,
    /// Box containing every carrier point the feature can measure a distance to.
    pub enc: Aabb,
    /// Lower bound of the feature's size term (value is `base + grade * d`).
    pub base: f64,
    /// The feature answers `None` when `d` exceeds this.
    pub reach: f64,
}

/// What the tree knows about one feature.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Item {
    /// Index of the feature in the caller's list.
    pub idx: u32,
    /// Its bounds.
    pub b: Bounds,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    bd: Bounds,
    /// Leaf: first item and count (count > 0). Inner: children `a`, `b` (count == 0).
    a: u32,
    b: u32,
    count: u32,
}

/// How the items are grouped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Order {
    /// By position (median splits): the query visits the nearer child first; for results that
    /// do not depend on visit order.
    Spatial,
    /// By index (halving the index range): a depth-first query visits items in ascending index
    /// order, which a result that depends on the running minimum needs.
    Index,
}

/// The tree. Items are stored in tree order.
#[derive(Debug)]
pub(crate) struct Bvh {
    nodes: Vec<Node>,
    items: Vec<Item>,
    order: Order,
}

/// May a feature (or a node) with these bounds still change a running minimum `best`?
/// `grade >= 0` is the added size per unit distance.
#[inline]
fn live(b: &Bounds, q: &Query, best: f64) -> bool {
    if q.p.iter().zip(b.stab.lo.iter().zip(&b.stab.hi)).any(|(x, (lo, hi))| x < lo || x > hi) {
        return false;
    }
    let raw = b.enc.dist(q.p);
    // An overflowed distance of a finite query proves nothing (the projection in the feature
    // uses `hypot` and may stay finite): do not prune by distance then. Non-finite queries keep
    // the plain bound (a NaN never prunes, an infinite one is beyond every finite reach).
    let d = if !raw.is_finite() && q.p.iter().all(|x| x.is_finite()) { 0.0 } else { raw - SAFETY * (q.pscale + b.enc.scale()) };
    if d > b.reach {
        return false;
    }
    // A NaN bound (grade 0 with an infinite distance) is not above `best`: not pruned.
    b.base + q.grade * d.max(0.0) <= best || (b.base + q.grade * d.max(0.0)).is_nan()
}

/// A query point and the grade.
struct Query {
    p: [f64; 3],
    pscale: f64,
    grade: f64,
}

impl Bvh {
    /// Build over `items` (given in feature order).
    pub fn build(mut items: Vec<Item>, order: Order) -> Bvh {
        let mut nodes = Vec::with_capacity(2 * items.len() / LEAF + 2);
        if !items.is_empty() {
            build(&mut items, 0, order, &mut nodes);
        }
        Bvh { nodes, items, order }
    }

    /// Visit the live items, calling `f(feature index, &mut best)`; `f` lowers `best` (a running
    /// minimum). Item order is the feature order for [`Order::Index`], nearest first for
    /// [`Order::Spatial`].
    #[inline]
    pub fn visit(&self, p: [f64; 3], grade: f64, best: &mut f64, mut f: impl FnMut(usize, &mut f64)) {
        if self.nodes.is_empty() {
            return;
        }
        let q = Query { p, pscale: p.iter().fold(0.0_f64, |m, x| m.max(x.abs())), grade };
        let mut stack = [0_u32; STACK];
        let mut sp = 1;
        while sp > 0 {
            sp -= 1;
            let n = &self.nodes[stack[sp] as usize];
            if !live(&n.bd, &q, *best) {
                continue;
            }
            if n.count > 0 {
                for it in &self.items[n.a as usize..(n.a + n.count) as usize] {
                    if live(&it.b, &q, *best) {
                        f(it.idx as usize, best);
                    }
                }
                continue;
            }
            let (first, second) =
                if self.order == Order::Spatial && self.nodes[n.b as usize].bd.enc.dist(p) < self.nodes[n.a as usize].bd.enc.dist(p) {
                    (n.b, n.a)
                } else {
                    (n.a, n.b)
                };
            // The one to visit first goes on top of the stack.
            stack[sp] = second;
            stack[sp + 1] = first;
            sp += 2;
        }
    }
}

fn build(items: &mut [Item], first: usize, order: Order, nodes: &mut Vec<Node>) -> u32 {
    let id = nodes.len() as u32;
    let mut b = items[0].b;
    for it in items.iter() {
        b.stab.union(&it.b.stab);
        b.enc.union(&it.b.enc);
        b.base = b.base.min(it.b.base);
        b.reach = b.reach.max(it.b.reach);
    }
    nodes.push(Node { bd: b, a: first as u32, b: 0, count: items.len() as u32 });
    if items.len() <= LEAF {
        return id;
    }
    let mid = items.len() / 2;
    if order == Order::Spatial {
        // Split on the widest axis of the centres; total order (ties by index).
        let cs: Vec<[f64; 3]> = items.iter().map(|i| i.b.enc.center()).collect();
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for c in &cs {
            for k in 0..3 {
                lo[k] = lo[k].min(c[k]);
                hi[k] = hi[k].max(c[k]);
            }
        }
        let axis = (0..3).fold(0, |a, k| if hi[k] - lo[k] > hi[a] - lo[a] { k } else { a });
        let mut keyed: Vec<(f64, u32, Item)> = items.iter().zip(&cs).map(|(it, c)| (c[axis], it.idx, *it)).collect();
        keyed.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        for (slot, k) in items.iter_mut().zip(keyed) {
            *slot = k.2;
        }
    }
    let (l, r) = items.split_at_mut(mid);
    let a = build(l, first, order, nodes);
    let b = build(r, first + mid, order, nodes);
    let n = &mut nodes[id as usize];
    n.a = a;
    n.b = b;
    n.count = 0;
    id
}
