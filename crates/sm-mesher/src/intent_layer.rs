//! The `intent` layer: what the user asked of the mesher, keyed by model entity.

use std::collections::BTreeSet;

use serde::Serialize;
use sm_core::EntityId;
use sm_op_api::{Digest, LayerType, RowChanges, names};
use sm_scheme_api::MeshIntent;

/// The `intent` layer ([`names::INTENT`], depends on `model`): sizes, interval counts and scheme
/// choices recorded by `mesh.size`, `mesh.intervals`, `mesh.scheme` and `mesh.default_size`.
///
/// It wraps [`MeshIntent`] (a `BTreeMap` keyed by entity id), so the state does not depend on the
/// order requests were made in for different entities; a second request on the same entity
/// replaces the first (subject to the firmness ladder, see [`MeshPlugin`](crate::MeshPlugin)).
///
/// # Digest (version 1)
/// `Digest::value(&intent)`, i.e. the canonical encoding of the whole intent. Its floats are user
/// input (sizes, or the value `auto` resolved to at apply time) and are hashed unquantized.
/// `mesh.size {auto}` therefore stores a computed float: it is bit-identical across runs of one
/// build, and can differ across platforms only if the configured auto-size hook does.
///
/// A cell budget set by `mesh.budget` is appended after the intent (`"max_cells"`, then the
/// number); with none set the digest is the one above, so recorded timelines keep their hashes.
///
/// # Retirement
/// [`on_retired`](LayerType::on_retired) drops every request on a retired entity: entity rows,
/// corner overrides on a retired face, retired group members and transform targets (a group or
/// transform left empty is dropped) and interval rows naming a retired edge.
///
/// # Known gap
/// Scheme parameters that name entities (for example sweep source and target faces) are opaque
/// JSON owned by the scheme and are **not** pruned. A scheme choice on a live volume whose params
/// name faces of a deleted volume survives, and `mesh.run` then fails with "not applicable"
/// until `mesh.scheme` is issued again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IntentLayer {
    intent: MeshIntent,
    /// The cell budget a script set with `mesh.budget` (none: the server's default).
    max_cells: Option<u64>,
}

impl IntentLayer {
    /// The recorded intent.
    pub fn intent(&self) -> &MeshIntent {
        &self.intent
    }

    /// The cell budget a script set with `mesh.budget`, if any (the budget in force is this,
    /// capped by the server's ceiling, else the server's default).
    pub fn max_cells(&self) -> Option<u64> {
        self.max_cells
    }

    /// Set or clear the script's cell budget (`mesh.budget`).
    pub(crate) fn set_max_cells(&mut self, n: Option<u64>) {
        self.max_cells = n;
    }

    /// Mutable intent for the ops of this crate (they re-canonicalize and check afterwards).
    pub(crate) fn intent_mut(&mut self) -> &mut MeshIntent {
        &mut self.intent
    }

    /// True when retiring `ids` would change the layer. Mirrors [`prune`](Self::prune).
    fn affected(&self, ids: &Ids) -> bool {
        let i = &self.intent;
        i.entities.keys().any(|k| ids.has(*k))
            || i.corners.iter().any(|c| ids.has(c.corner.face))
            || i.groups.iter().any(|g| g.members.iter().any(|m| ids.has(*m)))
            || i.transforms.iter().any(|t| t.targets.iter().any(|m| ids.has(*m)))
            || i.intervals.iter().any(|r| r.edges().into_iter().any(|e| ids.has(e)))
    }

    /// Remove every request that names a retired entity.
    fn prune(&mut self, ids: &Ids) {
        let i = &mut self.intent;
        i.entities.retain(|k, _| !ids.has(*k));
        i.corners.retain(|c| !ids.has(c.corner.face));
        for g in &mut i.groups {
            g.members.retain(|m| !ids.has(*m));
        }
        i.groups.retain(|g| !g.members.is_empty());
        for t in &mut i.transforms {
            t.targets.retain(|m| !ids.has(*m));
        }
        i.transforms.retain(|t| !t.targets.is_empty());
        i.intervals.retain(|r| !r.edges().into_iter().any(|e| ids.has(e)));
    }
}

/// A sorted id set (borrowed when the input is already ascending, as `Delta.removed` is).
struct Ids<'a>(std::borrow::Cow<'a, [EntityId]>);

impl<'a> Ids<'a> {
    fn new(ids: &'a [EntityId]) -> Self {
        if ids.is_sorted() {
            return Self(std::borrow::Cow::Borrowed(ids));
        }
        let mut v = ids.to_vec();
        v.sort_unstable();
        v.dedup();
        Self(std::borrow::Cow::Owned(v))
    }

    fn has(&self, id: EntityId) -> bool {
        self.0.binary_search(&id).is_ok()
    }
}

/// Every entity id a row names, found in its serialized form (ids are `Kind#serial` strings,
/// scheme parameters included), added to `out`.
pub(crate) fn named_ids<T: Serialize>(row: &T, out: &mut BTreeSet<EntityId>) {
    fn walk(v: &serde_json::Value, out: &mut BTreeSet<EntityId>) {
        match v {
            serde_json::Value::String(s) => out.extend(s.parse::<EntityId>().ok()),
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            serde_json::Value::Object(m) => m.values().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    if let Ok(v) = serde_json::to_value(row) {
        walk(&v, out);
    }
}

/// The ids named by the rows of `new` that `old` lacks and by the rows of `old` that `new`
/// lacks (equal rows cancel, repeats count).
fn row_diff<T: PartialEq + Serialize>(new: &[T], old: &[T], out: &mut BTreeSet<EntityId>) {
    let mut taken = vec![false; old.len()];
    for (i, n) in new.iter().enumerate() {
        let hit = if old.get(i).is_some_and(|o| !taken[i] && o == n) {
            Some(i)
        } else {
            old.iter().enumerate().position(|(j, o)| !taken[j] && o == n)
        };
        match hit {
            Some(j) => taken[j] = true,
            None => named_ids(n, out),
        }
    }
    for (o, t) in old.iter().zip(&taken) {
        if !t {
            named_ids(o, out);
        }
    }
}

impl LayerType for IntentLayer {
    const NAME: &'static str = names::INTENT;
    const DEPENDS_ON: &'static [&'static str] = &[names::MODEL];

    fn digest(&self, d: &mut Digest) {
        d.value(&self.intent);
        if let Some(n) = self.max_cells {
            d.str("max_cells");
            d.u64(n);
        }
    }

    fn is_empty(&self) -> bool {
        self.intent == MeshIntent::default() && self.max_cells.is_none()
    }

    fn on_retired(&mut self, ids: &[EntityId]) {
        self.prune(&Ids::new(ids));
    }

    fn references_any(&self, ids: &[EntityId]) -> bool {
        self.affected(&Ids::new(ids))
    }

    /// Rows: an entity row (keyed and named ids), a corner override, a group, a transform and
    /// an interval relation, each about every id it names (members, targets, curves, the faces
    /// in scheme parameters), before and after. Global rows: the defaults (sizing, auto lists),
    /// the cell budget, and any difference in the groups, transforms or interval relations
    /// (a run reads every one of them, see `uses.rs`; the rows are listed too). The command sequence numbers rows carry are not compared (rows
    /// compare equal whatever their sequence number).
    ///
    /// If the layers differ in a way this walk does not see (a field added to the intent), the
    /// answer is `None`, never an empty set.
    fn changes(&self, before: &Self) -> Option<RowChanges> {
        let (a, b) = (&self.intent, &before.intent);
        let mut ids = BTreeSet::new();
        for (k, e) in &a.entities {
            if b.entities.get(k) != Some(e) {
                ids.insert(*k);
                named_ids(e, &mut ids);
                if let Some(o) = b.entities.get(k) {
                    named_ids(o, &mut ids);
                }
            }
        }
        for (k, o) in &b.entities {
            if !a.entities.contains_key(k) {
                ids.insert(*k);
                named_ids(o, &mut ids);
            }
        }
        row_diff(&a.corners, &b.corners, &mut ids);
        row_diff(&a.groups, &b.groups, &mut ids);
        row_diff(&a.transforms, &b.transforms, &mut ids);
        row_diff(&a.intervals, &b.intervals, &mut ids);
        // The planner refuses a whole run on any group, transform or interval relation that
        // names something outside its region, so a difference in these is read by every run,
        // wherever it points: reported as a global row (over-reporting is allowed).
        let global = a.defaults != b.defaults
            || self.max_cells != before.max_cells
            || a.groups != b.groups
            || a.transforms != b.transforms
            || a.intervals != b.intervals;
        if ids.is_empty() && !global && self != before {
            return None;
        }
        Some(RowChanges::Rows { ids, global })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_core::EntityKind;
    use sm_scheme_api::{
        Firm, Firmness, GroupId, IntervalConstraint, IntervalRequest, MeshGroup, SchemeChoice, TransformId, TransformIntent,
    };

    fn id(kind: EntityKind, n: u64) -> EntityId {
        EntityId::new(kind, n).expect("id")
    }

    fn sample() -> IntentLayer {
        let mut l = IntentLayer::default();
        let i = l.intent_mut();
        for n in 1..=4 {
            i.set_intervals(id(EntityKind::TopoEdge, n), Firm::hard(IntervalRequest::Count(3)));
        }
        i.set_scheme(id(EntityKind::TopoVolume, 1), SchemeChoice::new("map", Firmness::Hard));
        i.groups.push(MeshGroup::new(GroupId(1), vec![id(EntityKind::TopoVolume, 1), id(EntityKind::TopoVolume, 2)]));
        i.groups.push(MeshGroup::new(GroupId(2), vec![id(EntityKind::TopoVolume, 3)]));
        i.transforms.push(TransformIntent::new(
            TransformId(1),
            vec![id(EntityKind::TopoFace, 1)],
            SchemeChoice::new("noop", Firmness::Soft),
        ));
        i.intervals.push(IntervalConstraint::Linear {
            terms: vec![(id(EntityKind::TopoEdge, 1), 1), (id(EntityKind::TopoEdge, 2), -1)],
            rel: sm_scheme_api::Rel::Eq,
            rhs: 0,
        });
        i.canonicalize();
        l
    }

    /// `references_any` must hold exactly when `on_retired` changes the layer.
    #[test]
    fn references_any_matches_on_retired() {
        let all: Vec<EntityId> = (1..=4)
            .map(|n| id(EntityKind::TopoEdge, n))
            .chain((1..=3).map(|n| id(EntityKind::TopoVolume, n)))
            .chain([id(EntityKind::TopoFace, 1), id(EntityKind::TopoFace, 9)])
            .collect();
        // Every subset of the candidate ids (2^9 of them), in a scrambled order.
        for mask in 0u32..(1 << all.len()) {
            let mut ids: Vec<EntityId> = (0..all.len()).filter(|b| mask >> b & 1 == 1).map(|b| all[b]).collect();
            ids.reverse();
            let base = sample();
            let mut after = base.clone();
            LayerType::on_retired(&mut after, &ids);
            assert_eq!(LayerType::references_any(&base, &ids), after != base, "mask {mask:#b}");
        }
    }

    #[test]
    fn retirement_prunes_every_kind_of_reference() {
        let mut l = sample();
        LayerType::on_retired(
            &mut l,
            &[id(EntityKind::TopoVolume, 1), id(EntityKind::TopoVolume, 3), id(EntityKind::TopoFace, 1), id(EntityKind::TopoEdge, 2)],
        );
        let i = l.intent();
        assert_eq!(i.entities.len(), 3, "edges 1, 3, 4 remain; volume 1 is gone");
        assert_eq!(i.groups.len(), 1);
        assert_eq!(i.groups[0].members, vec![id(EntityKind::TopoVolume, 2)]);
        assert!(i.transforms.is_empty(), "its only target was retired");
        assert!(i.intervals.is_empty(), "the row named edge 2");
        assert!(!LayerType::is_empty(&l));
        LayerType::on_retired(
            &mut l,
            &(1..=4).map(|n| id(EntityKind::TopoEdge, n)).chain([id(EntityKind::TopoVolume, 2)]).collect::<Vec<_>>(),
        );
        assert!(LayerType::is_empty(&l));
    }

    #[test]
    fn digest_depends_on_content_only() {
        use sm_op_api::Layer;
        let (a, b) = (sample(), sample());
        assert_eq!(a.content_hash(), b.content_hash());
        assert_eq!(a.exact_hash(), b.exact_hash());
        let mut c = sample();
        c.intent_mut().set_intervals(id(EntityKind::TopoEdge, 1), Firm::hard(IntervalRequest::Count(4)));
        assert_ne!(a.content_hash(), c.content_hash());
        assert_ne!(IntentLayer::default().content_hash(), a.content_hash());
    }

    fn rows(after: &IntentLayer, before: &IntentLayer) -> (BTreeSet<EntityId>, bool) {
        match LayerType::changes(after, before) {
            Some(RowChanges::Rows { ids, global }) => (ids, global),
            other => panic!("expected rows, got {other:?}"),
        }
    }

    #[test]
    fn changes_names_every_single_row_mutation_and_ignores_counters() {
        let base = sample();
        let e = |n| id(EntityKind::TopoEdge, n);
        let v = |n| id(EntityKind::TopoVolume, n);
        assert_eq!(rows(&base, &base.clone()), (BTreeSet::new(), false));
        // The same request again: only the command sequence number moves.
        let mut again = base.clone();
        again.intent_mut().set_intervals(e(1), Firm::hard(IntervalRequest::Count(3)));
        assert_eq!(again.intent().entities, base.intent().entities, "rows compare equal");
        assert_eq!(rows(&again, &base), (BTreeSet::new(), false), "a counter is not a row");
        // An entity row: changed, born, removed.
        let mut c = base.clone();
        c.intent_mut().set_intervals(e(1), Firm::hard(IntervalRequest::Count(4)));
        assert_eq!(rows(&c, &base), ([e(1)].into(), false));
        let mut c = base.clone();
        c.intent_mut().set_scheme(v(9), SchemeChoice::new("map", Firmness::Hard));
        assert_eq!(rows(&c, &base), ([v(9)].into(), false));
        assert_eq!(rows(&base, &c), ([v(9)].into(), false), "removed");
        // A scheme parameter naming a face is about the face, before and after.
        let mut p = base.clone();
        let mut q = base.clone();
        let choice = |f: u64| SchemeChoice::with_params("sweep", serde_json::json!({"source": [format!("TopoFace#{f}")]}), Firmness::Hard);
        p.intent_mut().set_scheme(v(2), choice(5));
        q.intent_mut().set_scheme(v(2), choice(6));
        assert_eq!(rows(&q, &p), ([v(2), id(EntityKind::TopoFace, 5), id(EntityKind::TopoFace, 6)].into(), false));
        // A group, before and after membership.
        let mut g = base.clone();
        g.intent_mut().groups[1].members.push(v(4));
        assert_eq!(rows(&g, &base), ([v(3), v(4)].into(), true), "a group is read by every run: global too");
        // A transform, an interval relation.
        let mut t = base.clone();
        t.intent_mut().transforms[0].targets.push(id(EntityKind::TopoFace, 2));
        assert_eq!(rows(&t, &base), ([id(EntityKind::TopoFace, 1), id(EntityKind::TopoFace, 2)].into(), true));
        let mut r = base.clone();
        r.intent_mut().intervals.push(IntervalConstraint::EvenSum { edges: vec![e(3), e(4)] });
        assert_eq!(rows(&r, &base), ([e(3), e(4)].into(), true));
        // A corner override is about its face.
        // (the sample has none; removing nothing leaves the answer empty)
        // Global rows.
        let mut d = base.clone();
        d.intent_mut().defaults.sizing = Some(sm_scheme_api::SizingSpec::Constant { size: 0.5 });
        assert_eq!(rows(&d, &base), (BTreeSet::new(), true));
        let mut m = base.clone();
        m.set_max_cells(Some(10));
        assert_eq!(rows(&m, &base), (BTreeSet::new(), true));
        assert_eq!(rows(&base, &m), (BTreeSet::new(), true));
    }

    /// Whatever the hook says never hides a difference: from a set of edits, a layer that is
    /// not equal always has a row, a global row or says `None`.
    #[test]
    fn changes_never_reports_nothing_for_layers_that_differ() {
        let base = sample();
        let mut variants = Vec::new();
        for n in 1..=4 {
            let mut c = base.clone();
            c.intent_mut().set_intervals(id(EntityKind::TopoEdge, n), Firm::soft(IntervalRequest::Size(0.3)));
            variants.push(c);
        }
        let mut c = base.clone();
        LayerType::on_retired(&mut c, &[id(EntityKind::TopoVolume, 1)]);
        variants.push(c);
        for v in variants {
            assert_ne!(v, base);
            let (ids, global) = rows(&v, &base);
            assert!(!ids.is_empty() || global);
        }
    }
}
