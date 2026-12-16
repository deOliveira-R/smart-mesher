//! The composable [`State`]: independent layer stores plus the entity table.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};
use sm_core::{EntityId, EntityKind};

use crate::codec::{CodecError, Value, canonical_bytes};
use crate::error::OpError;
use crate::hash::{Hash256, Hasher, MultisetHash};
use crate::layer::{Layer, LayerRole, LayerType, RowChanges, Successors};
use crate::op::Uses;

/// One layer plus its memoized content hash (cleared whenever the layer is borrowed mutably).
#[derive(Clone)]
struct Slot {
    layer: Arc<dyn Layer>,
    hash: OnceLock<Hash256>,
    exact: OnceLock<Hash256>,
}

impl Slot {
    fn new(layer: Arc<dyn Layer>) -> Self {
        Self { layer, hash: OnceLock::new(), exact: OnceLock::new() }
    }

    fn hash(&self) -> Hash256 {
        *self.hash.get_or_init(|| self.layer.content_hash())
    }

    fn exact_hash(&self) -> Hash256 {
        *self.exact.get_or_init(|| self.layer.exact_hash())
    }

    /// Unique mutable access (copy-on-write), invalidating the memos.
    fn make_mut(&mut self) -> &mut dyn Layer {
        self.hash = OnceLock::new();
        self.exact = OnceLock::new();
        if Arc::get_mut(&mut self.layer).is_none() {
            self.layer = Arc::from(self.layer.clone_box());
        }
        // Just made unique above.
        Arc::get_mut(&mut self.layer).expect("unique after copy-on-write")
    }
}

/// Allocation state of one entity kind. Live set = `1..next` minus `retired`, so allocating a
/// million mesh cells costs nothing but a counter bump.
#[derive(Clone, Default)]
struct KindTable {
    next: u64,
    retired: BTreeSet<u64>,
    retired_acc: MultisetHash,
}

/// Per-kind tables are `Arc`-shared so the first alloc/retire in an op copies only the kind it
/// touches (and only its retired set when that set is non-empty), not every kind.
#[derive(Clone, Default)]
struct Entities {
    kinds: BTreeMap<EntityKind, Arc<KindTable>>,
}

/// Persisted form of the allocation state of one entity kind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KindSnapshot {
    /// The entity kind.
    pub kind: EntityKind,
    /// Next serial to allocate.
    pub next: u64,
    /// Retired serials, ascending.
    pub retired: Vec<u64>,
}

/// A persistable copy of a [`State`], produced by [`State::snapshot`] and consumed by
/// `Registry::restore`. Only layers that implement the persisted-snapshot hook appear; derived
/// layers are omitted (rebuildable).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateSnapshot {
    /// Entity allocation state.
    pub kinds: Vec<KindSnapshot>,
    /// Layer name to snapshot bytes.
    pub layers: BTreeMap<String, Vec<u8>>,
}

/// Entity ids as per-kind runs of serials, `first..end` (half open), sorted and disjoint. A
/// million new cells are one run, and no id is materialized.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IdRanges(BTreeMap<EntityKind, Vec<(u64, u64)>>);

impl IdRanges {
    /// Whether `id` is in the set.
    pub fn contains(&self, id: EntityId) -> bool {
        self.0.get(&id.kind()).is_some_and(|v| {
            let s = id.serial();
            let i = v.partition_point(|&(_, end)| end <= s);
            v.get(i).is_some_and(|&(first, _)| first <= s)
        })
    }
    /// True when no id is in the set.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// The runs as `(kind, first, end)` in kind then serial order.
    pub fn ranges(&self) -> impl Iterator<Item = (EntityKind, u64, u64)> + '_ {
        self.0.iter().flat_map(|(k, v)| v.iter().map(move |&(a, b)| (*k, a, b)))
    }
    /// Number of ids in the set.
    pub fn len(&self) -> u64 {
        self.0.values().flatten().map(|&(a, b)| b - a).sum()
    }
    /// A set of one run of `kind`: serials `first..end`.
    pub fn from_run(kind: EntityKind, first: u64, end: u64) -> Self {
        let mut r = Self::default();
        r.push(kind, first, end);
        r
    }
    fn push(&mut self, kind: EntityKind, first: u64, end: u64) {
        if first >= end {
            return;
        }
        let v = self.0.entry(kind).or_default();
        match v.last_mut() {
            Some(l) if l.1 == first => l.1 = end,
            _ => v.push((first, end)),
        }
    }
    /// Whether any id of `ids` is in the set.
    pub fn meets_any<'a>(&self, ids: impl IntoIterator<Item = &'a EntityId>) -> Vec<EntityId> {
        ids.into_iter().copied().filter(|i| self.contains(*i)).collect()
    }
}

/// How two states relate in the timeline, for [`State::changes_since`].
#[derive(Clone, Copy)]
#[non_exhaustive]
pub enum Ancestry<'a> {
    /// One state is an ancestor of the other (or they are equal): no id can have been allocated
    /// separately on both sides, so `reborn` is empty.
    Linear,
    /// The states diverged; this is the state at their common ancestor (the empty state when
    /// they share none). Only its allocation counters are read.
    Common(&'a State),
    /// The relation is unknown: every id live in both states counts as reborn (safe, coarse).
    Unknown,
}

/// What differs between two states, from [`State::changes_since`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct StateChanges {
    /// Ids live in the newer state and not in the older.
    pub born: IdRanges,
    /// Ids live in the older state and not in the newer.
    pub gone: IdRanges,
    /// Ids live in both that were allocated separately on the two sides: the same number names
    /// two different entities.
    pub reborn: IdRanges,
    /// Per authoritative layer that differs: which rows (`None` = the layer cannot tell).
    pub layers: BTreeMap<String, Option<RowChanges>>,
}

/// Why a command's [`Uses`] meet [`StateChanges`] (see [`StateChanges::meets`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Meeting {
    /// Used ids that were born, gone or reborn, or whose rows differ.
    pub ids: Vec<EntityId>,
    /// Layers whose global rows both differ and are used.
    pub settings: Vec<String>,
    /// Used layers that differ and cannot tell which rows.
    pub unknown: Vec<String>,
    /// The command uses everything and something changed.
    pub everything: bool,
}

impl StateChanges {
    /// True when the states are identical as far as the check can see.
    pub fn is_empty(&self) -> bool {
        self.born.is_empty() && self.gone.is_empty() && self.reborn.is_empty() && self.layers.is_empty()
    }

    /// Whether a command with these `uses` is affected: `Some` names why, `None` means none of
    /// what it uses changed. `Everything` meets any change. A declared set meets the changes
    /// when one of its ids (in `live` or any layer) is born, gone or reborn; or a used layer
    /// differs and cannot tell, is used `all`, has a differing row about a used id, or differs
    /// in a global row the command uses.
    pub fn meets(&self, uses: &Uses) -> Option<Meeting> {
        let u = match uses {
            Uses::Everything => return (!self.is_empty()).then(|| Meeting { everything: true, ..Meeting::default() }),
            Uses::Some(u) => u,
        };
        let mut m = Meeting::default();
        let mut ids = BTreeSet::new();
        let named = u.named_ids();
        for set in [&self.born, &self.gone, &self.reborn] {
            ids.extend(set.meets_any(named.iter()));
        }
        for (name, change) in &self.layers {
            let Some(used) = u.layers.get(name.as_str()) else { continue };
            match change {
                None => m.unknown.push(name.clone()),
                Some(RowChanges::Rows { ids: rows, global }) => {
                    if used.all {
                        m.unknown.push(name.clone());
                    }
                    let hit: Vec<EntityId> = used.ids.intersection(rows).copied().collect();
                    ids.extend(hit);
                    if *global && used.global {
                        m.settings.push(name.clone());
                    }
                }
            }
        }
        m.ids = ids.into_iter().collect();
        (!(m.ids.is_empty() && m.settings.is_empty() && m.unknown.is_empty())).then_some(m)
    }
}

/// Serials `lo..hi` that are not in `excl`, as runs.
fn runs_not_in(lo: u64, hi: u64, excl: &BTreeSet<u64>) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    let mut at = lo;
    for &r in excl.range(lo..hi) {
        if r > at {
            out.push((at, r));
        }
        at = r + 1;
    }
    if at < hi {
        out.push((at, hi));
    }
    out
}

/// Intersection of two sorted disjoint run lists.
fn intersect_runs(a: &[(u64, u64)], b: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() && j < b.len() {
        let (lo, hi) = (a[i].0.max(b[j].0), a[i].1.min(b[j].1));
        if lo < hi {
            out.push((lo, hi));
        }
        if a[i].1 < b[j].1 { i += 1 } else { j += 1 }
    }
    out
}

/// Serials live in `a` and not in `b` (live = `1..next` minus `retired`), as runs.
fn live_not_in(a: &KindTable, b: &KindTable) -> Vec<(u64, u64)> {
    let mut out = runs_not_in(1, a.next.max(1), &a.retired);
    // Cut away what is live in `b`: the runs of `1..b.next` minus its retired set.
    let in_b = runs_not_in(1, b.next.max(1), &b.retired);
    let mut cut = Vec::new();
    for &(lo, hi) in &out {
        let mut at = lo;
        for &(bl, bh) in &in_b {
            if bh <= at {
                continue;
            }
            if bl >= hi {
                break;
            }
            if bl > at {
                cut.push((at, bl));
            }
            at = bh.max(at);
            if at >= hi {
                break;
            }
        }
        if at < hi {
            cut.push((at, hi));
        }
    }
    out = cut;
    out
}

/// The whole project state at one timeline node.
///
/// Cloning is cheap: layers and the entity table are `Arc`-shared and copied on first write, so
/// a clone is both a transaction scratchpad and a snapshot. Mutation is only possible through
/// [`ApplyCtx`](crate::ApplyCtx); readers use [`layer`](Self::layer).
#[derive(Clone, Default)]
pub struct State {
    layers: BTreeMap<&'static str, Slot>,
    entities: Arc<Entities>,
}

impl State {
    pub(crate) fn with_layers(layers: BTreeMap<&'static str, Arc<dyn Layer>>) -> Self {
        Self { layers: layers.into_iter().map(|(k, v)| (k, Slot::new(v))).collect(), entities: Arc::default() }
    }

    pub(crate) fn replace_layer(&mut self, name: &'static str, layer: Arc<dyn Layer>) {
        self.layers.insert(name, Slot::new(layer));
    }

    /// Read a layer by type. `None` if no such layer is registered.
    pub fn layer<L: LayerType>(&self) -> Option<&L> {
        self.layers.get(L::NAME)?.layer.as_any().downcast_ref::<L>()
    }

    /// Registered layer names, sorted.
    pub fn layer_names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.layers.keys().copied()
    }

    /// Content hash of one layer by name (memoized until the layer is next mutated).
    pub fn layer_hash(&self, name: &str) -> Result<Hash256, OpError> {
        self.layers.get(name).map(Slot::hash).ok_or_else(|| OpError::MissingLayer(name.to_owned()))
    }

    /// Copy-on-write access to a layer; clears its memoized hash.
    pub(crate) fn layer_mut<L: LayerType>(&mut self) -> Option<&mut L> {
        let slot = self.layers.get_mut(L::NAME)?;
        if !slot.layer.as_any().is::<L>() {
            return None;
        }
        slot.make_mut().as_any_mut().downcast_mut::<L>()
    }

    /// Run `on_retired` on non-empty authoritative layers in `order`. Returns the layers touched.
    pub(crate) fn notify_retired(&mut self, order: &[&'static str], ids: &[EntityId]) -> Vec<&'static str> {
        let mut touched = Vec::new();
        for name in order {
            if let Some(slot) = self.layers.get_mut(name)
                && slot.layer.role() == LayerRole::Authoritative
                && !slot.layer.is_empty()
                && slot.layer.references_any(ids)
            {
                slot.make_mut().on_retired(ids);
                touched.push(*name);
            }
        }
        touched
    }

    /// Run `on_succession` on non-empty authoritative layers in `order` that reference any key.
    /// Returns the layers touched.
    pub(crate) fn notify_succession(&mut self, order: &[&'static str], succ: &Successors) -> Vec<&'static str> {
        let keys: Vec<EntityId> = succ.keys().copied().collect();
        let mut touched = Vec::new();
        for name in order {
            if let Some(slot) = self.layers.get_mut(name)
                && slot.layer.role() == LayerRole::Authoritative
                && !slot.layer.is_empty()
                && slot.layer.references_any(&keys)
            {
                slot.make_mut().on_succession(succ);
                touched.push(*name);
            }
        }
        touched
    }

    /// Live entities of one kind in serial order. Cost is O(serials of that kind).
    pub fn entities_of(&self, kind: EntityKind) -> impl Iterator<Item = EntityId> + '_ {
        self.entities
            .kinds
            .get(&kind)
            .into_iter()
            .flat_map(move |t| (1..t.next).filter(|s| !t.retired.contains(s)).filter_map(move |s| EntityId::new(kind, s)))
    }

    /// Number of live entities of one kind. O(1).
    pub fn count_of(&self, kind: EntityKind) -> usize {
        self.entities.kinds.get(&kind).map_or(0, |t| (t.next.saturating_sub(1) as usize) - t.retired.len())
    }

    /// Quantized content hash of every non-empty authoritative layer, by name: the per-layer
    /// part of [`hash`](Self::hash), recorded in a node's `Check::layers` so a divergence can
    /// name the layers that differ.
    pub fn layer_hashes(&self) -> BTreeMap<String, Hash256> {
        self.layers
            .iter()
            .filter(|(_, s)| s.layer.role() == LayerRole::Authoritative && !s.layer.is_empty())
            .map(|(n, s)| ((*n).to_owned(), s.hash()))
            .collect()
    }

    /// Whether `id` is a live entity.
    pub fn contains(&self, id: EntityId) -> bool {
        self.entities.kinds.get(&id.kind()).is_some_and(|t| id.serial() >= 1 && id.serial() < t.next && !t.retired.contains(&id.serial()))
    }

    /// The kind of `id` if it is live (the kind is also encoded in the id itself).
    pub fn kind_of(&self, id: EntityId) -> Option<EntityKind> {
        self.contains(id).then(|| id.kind())
    }

    /// Live entities in id order.
    pub fn entities(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.entities
            .kinds
            .iter()
            .flat_map(|(kind, t)| (1..t.next).filter(|s| !t.retired.contains(s)).filter_map(move |s| EntityId::new(*kind, s)))
    }

    /// Number of live entities.
    pub fn entity_count(&self) -> usize {
        self.entities.kinds.values().map(|t| (t.next.saturating_sub(1) as usize) - t.retired.len()).sum()
    }

    /// The id the next `ApplyCtx::alloc` of `kind` would return.
    pub fn peek_next(&self, kind: EntityKind) -> Option<EntityId> {
        let n = self.entities.kinds.get(&kind).map_or(1, |t| t.next.max(1));
        EntityId::new(kind, n)
    }

    /// The `next` allocation counter of `kind`: the serial the next allocation would get (1 when
    /// nothing of the kind was ever allocated).
    pub fn next_serial(&self, kind: EntityKind) -> u64 {
        self.entities.kinds.get(&kind).map_or(1, |t| t.next.max(1))
    }

    /// What differs between `before` and `self` (the newer, by convention): the entity
    /// identities from the allocation tables, exactly, as per-kind runs (cost: the two
    /// counters and the retired-set difference per kind, never the number of cells), and per
    /// authoritative layer whether it differs and which rows ([`LayerType::changes`]). A layer
    /// shared by both states, or with an equal memoized hash, costs nothing.
    ///
    /// `ancestry` decides `reborn`, see [`Ancestry`].
    pub fn changes_since(&self, before: &State, ancestry: Ancestry<'_>) -> StateChanges {
        let mut out = StateChanges::default();
        let empty = KindTable::default();
        let kinds: BTreeSet<EntityKind> = self.entities.kinds.keys().chain(before.entities.kinds.keys()).copied().collect();
        for kind in kinds {
            let new = self.entities.kinds.get(&kind).map_or(&empty, |t| t.as_ref());
            let old = before.entities.kinds.get(&kind).map_or(&empty, |t| t.as_ref());
            if std::ptr::eq(new, old) {
                continue;
            }
            for (a, b) in live_not_in(new, old) {
                out.born.push(kind, a, b);
            }
            for (a, b) in live_not_in(old, new) {
                out.gone.push(kind, a, b);
            }
            let from = match ancestry {
                Ancestry::Linear => continue,
                Ancestry::Common(a) => a.next_serial(kind),
                Ancestry::Unknown => 1,
            };
            let both = intersect_runs(&runs_not_in(1, new.next.max(1), &new.retired), &runs_not_in(1, old.next.max(1), &old.retired));
            for (a, b) in both {
                out.reborn.push(kind, a.max(from), b);
            }
        }
        for (name, slot) in &self.layers {
            if slot.layer.role() != LayerRole::Authoritative {
                continue;
            }
            let Some(prev) = before.layers.get(name) else {
                out.layers.insert((*name).to_owned(), None);
                continue;
            };
            if Arc::ptr_eq(&slot.layer, &prev.layer) || slot.hash() == prev.hash() {
                continue;
            }
            out.layers.insert((*name).to_owned(), slot.layer.changes_dyn(prev.layer.as_ref()));
        }
        for (name, prev) in &before.layers {
            if prev.layer.role() == LayerRole::Authoritative && !self.layers.contains_key(name) {
                out.layers.insert((*name).to_owned(), None);
            }
        }
        out
    }

    /// Reserve `n` consecutive serials; returns the first.
    pub(crate) fn alloc_range(&mut self, kind: EntityKind, n: u64) -> Result<EntityId, OpError> {
        let first = self.peek_next(kind).ok_or(OpError::IdExhausted)?;
        let end = first.serial().checked_add(n).ok_or(OpError::IdExhausted)?;
        if n > 0 && end - 1 > EntityId::MAX_SERIAL {
            return Err(OpError::IdExhausted);
        }
        if n > 0 {
            Arc::make_mut(Arc::make_mut(&mut self.entities).kinds.entry(kind).or_default()).next = end;
        }
        Ok(first)
    }

    pub(crate) fn alloc(&mut self, kind: EntityKind) -> Result<EntityId, OpError> {
        self.alloc_range(kind, 1)
    }

    pub(crate) fn retire(&mut self, id: EntityId) -> bool {
        if !self.contains(id) {
            return false;
        }
        let t = Arc::make_mut(Arc::make_mut(&mut self.entities).kinds.entry(id.kind()).or_default());
        t.retired.insert(id.serial());
        t.retired_acc.add(&id.serial().to_le_bytes());
        true
    }

    /// First id of `first..first+n` (one kind) that is not live, if any.
    pub(crate) fn first_dead_in(&self, first: EntityId, n: u64) -> Option<EntityId> {
        let kind = first.kind();
        let s = first.serial();
        let Some(t) = self.entities.kinds.get(&kind) else {
            return Some(first);
        };
        if s < 1 {
            return Some(first);
        }
        let end = s.saturating_add(n);
        let live_end = end.min(t.next);
        if let Some(&d) = t.retired.range(s..live_end.max(s)).next() {
            return EntityId::new(kind, d);
        }
        if end > t.next { EntityId::new(kind, s.max(t.next)).or(Some(first)) } else { None }
    }

    /// Retire `n` consecutive live serials (checked by the caller with `first_dead_in`).
    pub(crate) fn retire_range(&mut self, first: EntityId, n: u64) {
        let t = Arc::make_mut(Arc::make_mut(&mut self.entities).kinds.entry(first.kind()).or_default());
        let s = first.serial();
        let serials = s..s + n;
        for x in serials.clone() {
            t.retired_acc.add(&x.to_le_bytes());
        }
        if t.retired.is_empty() {
            // Sorted input builds the tree in bulk.
            t.retired = serials.collect();
        } else {
            t.retired.extend(serials);
        }
    }

    /// Identity of the state: allocation state and every non-empty
    /// [`Authoritative`](LayerRole::Authoritative) layer in name order. Derived and empty layers
    /// do not contribute. O(kinds + layers) given memoized layer hashes; independent of platform
    /// as long as layers quantize floats in `digest`.
    pub fn hash(&self) -> Hash256 {
        let mut h = Hasher::new("smart-mesh/state/v1");
        for (kind, t) in &self.entities.kinds {
            if t.next == 0 {
                continue;
            }
            h.update(&[*kind as u8]);
            h.update(&t.next.to_le_bytes());
            h.update(&(t.retired.len() as u64).to_le_bytes());
            h.update(&t.retired_acc.bytes());
        }
        h.update(&[0xFF]);
        for (name, slot) in &self.layers {
            if slot.layer.role() == LayerRole::Authoritative && !slot.layer.is_empty() {
                h.update(&(name.len() as u64).to_le_bytes());
                h.update(name.as_bytes());
                h.update(&slot.hash().0);
            }
        }
        h.finish()
    }

    /// Key for a derived-cache entry: hash of the cache `kind`, the *exact* (unquantized) content
    /// hash of each named input layer, and extra parameters. Equal inputs give equal keys on any
    /// replay, and states differing by less than the identity quantum get different keys, so a
    /// hit never changes op output.
    /// Fails with [`OpError::MissingLayer`] on an unknown input name.
    pub fn cache_key(&self, kind: &str, inputs: &[&str], params: &Value) -> Result<Hash256, OpError> {
        let mut h = Hasher::new("smart-mesh/cache-key/v1");
        h.update(&(kind.len() as u64).to_le_bytes());
        h.update(kind.as_bytes());
        h.update(&(inputs.len() as u64).to_le_bytes());
        for name in inputs {
            h.update(&(name.len() as u64).to_le_bytes());
            h.update(name.as_bytes());
            let slot = self.layers.get(name).ok_or_else(|| OpError::MissingLayer((*name).to_owned()))?;
            h.update(&slot.exact_hash().0);
        }
        h.update(&canonical_bytes(params));
        Ok(h.finish())
    }

    /// Whether [`snapshot`](Self::snapshot) can succeed: every non-empty authoritative layer
    /// reports [`LayerType::supports_snapshot`].
    pub fn can_snapshot(&self) -> bool {
        self.layers
            .values()
            .all(|slot| slot.layer.role() != LayerRole::Authoritative || slot.layer.is_empty() || slot.layer.supports_snapshot())
    }

    /// Persistable copy of this state. Fails if a non-empty authoritative layer does not
    /// implement the persisted-snapshot hook ([`LayerType::snapshot`]).
    pub fn snapshot(&self) -> Result<StateSnapshot, CodecError> {
        let kinds = self
            .entities
            .kinds
            .iter()
            .filter(|(_, t)| t.next != 0)
            .map(|(k, t)| KindSnapshot { kind: *k, next: t.next, retired: t.retired.iter().copied().collect() })
            .collect();
        let mut layers = BTreeMap::new();
        for (name, slot) in &self.layers {
            if slot.layer.role() != LayerRole::Authoritative || slot.layer.is_empty() {
                continue;
            }
            let bytes = slot.layer.snapshot()?.ok_or_else(|| CodecError(format!("layer '{name}' has no persisted snapshot support")))?;
            layers.insert((*name).to_owned(), bytes);
        }
        Ok(StateSnapshot { kinds, layers })
    }

    /// Install allocation state from a snapshot (layers are restored by the registry).
    pub(crate) fn restore_entities(&mut self, kinds: &[KindSnapshot]) -> Result<(), CodecError> {
        let mut e = Entities::default();
        for k in kinds {
            let mut t = KindTable { next: k.next, ..KindTable::default() };
            if k.next == 0 || k.next - 1 > EntityId::MAX_SERIAL {
                return Err(CodecError::new("snapshot: bad next serial"));
            }
            for &s in &k.retired {
                if s == 0 || s >= k.next || !t.retired.insert(s) {
                    return Err(CodecError::new("snapshot: bad retired serial"));
                }
                t.retired_acc.add(&s.to_le_bytes());
            }
            if e.kinds.insert(k.kind, Arc::new(t)).is_some() {
                return Err(CodecError::new("snapshot: duplicate kind"));
            }
        }
        self.entities = Arc::new(e);
        Ok(())
    }
}

impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State")
            .field("layers", &self.layers.keys().collect::<Vec<_>>())
            .field("entities", &self.entity_count())
            .field("hash", &self.hash())
            .finish()
    }
}
