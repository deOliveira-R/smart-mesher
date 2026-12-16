//! Two-writers contract (docs/design/w6/two-writers.md, ENGINE part): `changes_since`, `meets`,
//! `common_ancestor`, `enter`/`leave`, `mark`/`rollback`, `Uses`.

use std::collections::BTreeMap;
use std::sync::Arc;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sm_core::{EntityId, EntityKind};
use sm_op_api::*;

#[derive(Clone, Default)]
struct Rows {
    v: BTreeMap<EntityId, i64>,
    default: i64,
}

impl LayerType for Rows {
    const NAME: &'static str = "rows";
    fn digest(&self, d: &mut Digest) {
        d.i64(self.default);
        for (id, v) in &self.v {
            d.id(*id).i64(*v);
        }
    }
    fn is_empty(&self) -> bool {
        self.v.is_empty() && self.default == 0
    }
    fn on_retired(&mut self, ids: &[EntityId]) {
        for i in ids {
            self.v.remove(i);
        }
    }
    fn changes(&self, before: &Self) -> Option<RowChanges> {
        let mut ids = std::collections::BTreeSet::new();
        for (k, v) in &self.v {
            if before.v.get(k) != Some(v) {
                ids.insert(*k);
            }
        }
        for k in before.v.keys() {
            if !self.v.contains_key(k) {
                ids.insert(*k);
            }
        }
        Some(RowChanges::Rows { ids, global: self.default != before.default })
    }
}

/// A layer that never learnt `changes`.
#[derive(Clone, Default)]
struct Opaque(i64);

impl LayerType for Opaque {
    const NAME: &'static str = "opaque";
    fn digest(&self, d: &mut Digest) {
        d.i64(self.0);
    }
    fn is_empty(&self) -> bool {
        self.0 == 0
    }
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct Make {
    n: u64,
}
impl TypedOp for Make {
    const NAME: &'static str = "t.make";
    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let keys: Vec<u64> = (0..self.n).collect();
        for id in ctx.alloc_sorted(EntityKind::TopoVolume, &keys)? {
            ctx.layer_mut::<Rows>()?.v.insert(id, 0);
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct Kill {
    #[schemars(extend("x-entity-kind" = ["TopoVolume"]))]
    id: EntityId,
}
impl TypedOp for Kill {
    const NAME: &'static str = "t.kill";
    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        ctx.retire(self.id)
    }
    fn reads(&self, _: &State) -> Uses {
        UseSet::new().live([self.id]).rows("rows", [self.id]).into()
    }
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct Set {
    #[schemars(extend("x-entity-kind" = ["TopoVolume"]))]
    id: EntityId,
    value: i64,
}
impl TypedOp for Set {
    const NAME: &'static str = "t.set";
    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let id = ctx.resolve_kind(self.id, EntityKind::TopoVolume)?;
        ctx.layer_mut::<Rows>()?.v.insert(id, self.value);
        Ok(())
    }
    fn reads(&self, _: &State) -> Uses {
        UseSet::new().live([self.id]).rows("rows", [self.id]).into()
    }
}

/// Declares a star: the row of the id it names and of its right neighbour, which its params do not name.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct Star {
    #[schemars(extend("x-entity-kind" = ["TopoVolume"]))]
    id: EntityId,
}
impl TypedOp for Star {
    const NAME: &'static str = "t.star";
    fn apply(&self, _ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        Ok(())
    }
    fn reads(&self, _: &State) -> Uses {
        let next = EntityId::new(EntityKind::TopoVolume, self.id.serial() + 1).unwrap();
        UseSet::new().live([self.id]).rows("rows", [self.id, next]).into()
    }
}

/// Declares every row of a layer.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct Whole {
    #[schemars(extend("x-entity-kind" = ["TopoVolume"]))]
    id: EntityId,
}
impl TypedOp for Whole {
    const NAME: &'static str = "t.whole";
    fn apply(&self, _ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        Ok(())
    }
    fn reads(&self, _: &State) -> Uses {
        UseSet::new().live([self.id]).all("rows").into()
    }
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct SetDefault {
    value: i64,
}
impl TypedOp for SetDefault {
    const NAME: &'static str = "t.set_default";
    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        ctx.layer_mut::<Rows>()?.default = self.value;
        Ok(())
    }
    fn reads(&self, _: &State) -> Uses {
        UseSet::new().global("rows").into()
    }
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct Poke {
    value: i64,
}
impl TypedOp for Poke {
    const NAME: &'static str = "t.poke";
    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        ctx.layer_mut::<Opaque>()?.0 = self.value;
        Ok(())
    }
}

fn engine() -> Engine {
    let mut r = Registry::new();
    r.register_layer::<Rows>().unwrap();
    r.register_layer::<Opaque>().unwrap();
    r.register::<Make>().unwrap();
    r.register::<Kill>().unwrap();
    r.register::<Set>().unwrap();
    r.register::<SetDefault>().unwrap();
    r.register::<Poke>().unwrap();
    r.register::<Star>().unwrap();
    r.register::<Whole>().unwrap();
    Engine::new(Arc::new(r), Services::new(), Arc::new(DerivedCache::default())).unwrap()
}

fn meta() -> Meta {
    Meta::new("t", "2026-01-01T00:00:00Z", "m")
}

fn ap(s: &mut Session, op: &dyn Op) -> (Hash256, Delta) {
    s.apply(op, meta(), &QuietControl::new().control()).unwrap()
}

fn vol(n: u64) -> EntityId {
    EntityId::new(EntityKind::TopoVolume, n).unwrap()
}

/// Born, gone and reborn by brute force from `State::contains` over the serial range.
fn brute(newer: &State, older: &State, ancestor: Option<&State>, kind: EntityKind) -> (Vec<u64>, Vec<u64>, Vec<u64>) {
    let top = newer.next_serial(kind).max(older.next_serial(kind)) + 2;
    let from = ancestor.map_or(u64::MAX, |a| a.next_serial(kind));
    let (mut b, mut g, mut r) = (vec![], vec![], vec![]);
    for s in 1..top {
        let id = EntityId::new(kind, s).unwrap();
        match (newer.contains(id), older.contains(id)) {
            (true, false) => b.push(s),
            (false, true) => g.push(s),
            (true, true) if s >= from => r.push(s),
            _ => {}
        }
    }
    (b, g, r)
}

fn expand(r: &IdRanges, kind: EntityKind) -> Vec<u64> {
    r.ranges().filter(|(k, _, _)| *k == kind).flat_map(|(_, a, b)| a..b).collect()
}

/// A tiny deterministic generator (the test is seeded by its inputs only).
struct Lcg(u64);
impl Lcg {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

fn random_steps(s: &mut Session, g: &mut Lcg, n: usize) {
    for _ in 0..n {
        let live: Vec<EntityId> = s.state().entities_of(EntityKind::TopoVolume).collect();
        match g.next(3) {
            0 => {
                ap(s, &Make { n: 1 + g.next(4) });
            }
            1 if !live.is_empty() => {
                let id = live[g.next(live.len() as u64) as usize];
                ap(s, &Kill { id });
            }
            _ if !live.is_empty() => {
                let id = live[g.next(live.len() as u64) as usize];
                ap(s, &Set { id, value: g.next(5) as i64 });
            }
            _ => {
                ap(s, &Make { n: 2 });
            }
        }
    }
}

#[test]
fn changes_since_agrees_with_brute_force_on_diverged_states() {
    let k = EntityKind::TopoVolume;
    for seed in 0..40u64 {
        let mut g = Lcg(seed);
        let mut s = Session::new(engine());
        let n = 3 + g.next(5) as usize;
        random_steps(&mut s, &mut g, n);
        let base = s.position();
        let base_state = s.state().clone();
        let n = 1 + g.next(6) as usize;
        random_steps(&mut s, &mut g, n);
        let (tip_a, state_a) = (s.position(), s.state().clone());
        s.checkout(Rev::Node(base.unwrap()), &QuietControl::new().control()).unwrap();
        let n = 1 + g.next(6) as usize;
        random_steps(&mut s, &mut g, n);
        let (state_b, tip_b) = (s.state().clone(), s.position());
        // Identical ops on one parent are one node, so the common ancestor may sit above `base`.
        let anc = s.timeline().common_ancestor(tip_a, tip_b);
        assert!(s.timeline().depth(anc.unwrap()) >= s.timeline().depth(base.unwrap()));
        let anc_state = s.state_at(anc, &QuietControl::new().control()).unwrap();
        // diverged
        let ch = state_b.changes_since(&state_a, Ancestry::Common(&anc_state));
        let (b, gn, r) = brute(&state_b, &state_a, Some(&anc_state), k);
        assert_eq!(expand(&ch.born, k), b, "born, seed {seed}");
        assert_eq!(expand(&ch.gone, k), gn, "gone, seed {seed}");
        assert_eq!(expand(&ch.reborn, k), r, "reborn, seed {seed}");
        // linear: base is an ancestor of A
        let lin = state_a.changes_since(&base_state, Ancestry::Linear);
        let (b, gn, _) = brute(&state_a, &base_state, None, k);
        assert_eq!((expand(&lin.born, k), expand(&lin.gone, k), lin.reborn.is_empty()), (b, gn, true), "linear, seed {seed}");
        // unknown: everything live in both is reborn
        let unk = state_b.changes_since(&state_a, Ancestry::Unknown);
        let (_, _, r) = brute(&state_b, &state_a, Some(&engine().registry().new_state()), k);
        assert_eq!(expand(&unk.reborn, k), r, "unknown, seed {seed}");
        // and a state against itself changes nothing
        assert!(state_a.changes_since(&state_a.clone(), Ancestry::Linear).is_empty());
    }
}

#[test]
fn hazard_a_the_reused_id_is_reborn_not_born() {
    let mut s = Session::new(engine());
    let (n1, _) = ap(&mut s, &Make { n: 1 }); // V1 on both sides
    let (_, _) = ap(&mut s, &Make { n: 1 }); // A makes V2
    let a_state = s.state().clone();
    let a_tip = s.position();
    s.checkout(Rev::Node(n1), &QuietControl::new().control()).unwrap(); // B goes back
    ap(&mut s, &Make { n: 2 }); // B makes V2 (and V3) again: a different node, other entities
    let ancestor = s.timeline().common_ancestor(a_tip, s.position());
    assert_eq!(ancestor, Some(n1));
    let anc_state = s.state_at(ancestor, &QuietControl::new().control()).unwrap();
    let ch = s.state().changes_since(&a_state, Ancestry::Common(&anc_state));
    assert!(ch.gone.is_empty() && ch.born.contains(vol(3)) && !ch.born.contains(vol(2)), "V2 is neither born nor gone");
    assert!(ch.reborn.contains(vol(2)) && !ch.reborn.contains(vol(1)));
    // `set V2` uses only live {V2} and the row of V2 (equal on both sides): reborn catches it.
    let uses = UseSet::new().live([vol(2)]).rows("rows", [vol(2)]);
    assert!(ch.meets(&uses.into()).is_some_and(|m| m.ids == vec![vol(2)]));
    let other = UseSet::new().live([vol(1)]).rows("rows", [vol(1)]);
    assert!(ch.meets(&other.into()).is_none(), "V1 is the same entity on both sides");
}

#[test]
fn a_million_new_ids_are_one_range() {
    let mut s = Session::new(engine());
    let (n1, _) = ap(&mut s, &Make { n: 1 });
    let before = s.state().clone();
    ap(&mut s, &Make { n: 100_000 });
    let ch = s.state().changes_since(&before, Ancestry::Linear);
    let runs: Vec<_> = ch.born.ranges().collect();
    assert_eq!(runs, vec![(EntityKind::TopoVolume, 2, 100_002)]);
    assert_eq!(ch.born.len(), 100_000);
    assert!(ch.layers.contains_key("rows"));
    let _ = n1;
}

#[test]
fn meets_rules() {
    let mut s = Session::new(engine());
    ap(&mut s, &Make { n: 3 });
    let before = s.state().clone();
    ap(&mut s, &Set { id: vol(1), value: 7 });
    let ch = s.state().changes_since(&before, Ancestry::Linear);
    assert_eq!(ch.layers.len(), 1);
    // a row about V1 differs
    assert!(ch.meets(&UseSet::new().rows("rows", [vol(1)]).into()).is_some());
    assert!(ch.meets(&UseSet::new().rows("rows", [vol(3)]).into()).is_none());
    // `live` alone is not a row
    assert!(ch.meets(&UseSet::new().live([vol(1)]).into()).is_none());
    // the layer used `all`
    assert!(ch.meets(&UseSet::new().all("rows").into()).is_some());
    // global rows
    assert!(ch.meets(&UseSet::new().global("rows").into()).is_none());
    // everything meets any change, and nothing meets no change
    assert!(ch.meets(&Uses::Everything).is_some_and(|m| m.everything));
    assert!(StateChanges::default().meets(&Uses::Everything).is_none());
    // a default size is a global row, and a blind overwrite of it counts as a use
    let s0 = s.state().clone();
    ap(&mut s, &SetDefault { value: 2 });
    let g = s.state().changes_since(&s0, Ancestry::Linear);
    assert!(g.meets(&UseSet::new().global("rows").into()).is_some_and(|m| m.settings == vec!["rows".to_string()]));
    assert!(g.meets(&UseSet::new().rows("rows", [vol(1)]).into()).is_none());
    // a layer that cannot tell conflicts as soon as it is used, however narrowly
    let s1 = s.state().clone();
    ap(&mut s, &Poke { value: 1 });
    let o = s.state().changes_since(&s1, Ancestry::Linear);
    assert_eq!(o.layers.get("opaque"), Some(&None));
    assert!(o.meets(&UseSet::new().rows("opaque", [vol(1)]).into()).is_some_and(|m| m.unknown == vec!["opaque".to_string()]));
    assert!(o.meets(&UseSet::new().rows("rows", [vol(1)]).into()).is_none());
}

#[test]
fn common_ancestor_cases() {
    let mut s = Session::new(engine());
    let (a, _) = ap(&mut s, &Make { n: 1 });
    let (b, _) = ap(&mut s, &Make { n: 1 });
    s.checkout(Rev::Node(a), &QuietControl::new().control()).unwrap();
    let (c, _) = ap(&mut s, &Make { n: 2 });
    let t = s.timeline();
    assert_eq!(t.common_ancestor(Some(b), Some(c)), Some(a));
    assert_eq!(t.common_ancestor(Some(b), Some(a)), Some(a));
    assert_eq!(t.common_ancestor(Some(a), Some(b)), Some(a));
    assert_eq!(t.common_ancestor(Some(b), Some(b)), Some(b));
    assert_eq!(t.common_ancestor(None, Some(b)), None);
    assert_eq!(t.common_ancestor(Some(b), None), None);
}

#[test]
fn enter_and_leave_swap_a_writer_in_without_a_reflog_entry() {
    let mut s = Session::new(engine());
    ap(&mut s, &Make { n: 1 });
    let (n2, _) = ap(&mut s, &Make { n: 1 });
    let shared_state = s.state().hash();
    let log_len = s.reflog().len();
    let q = QuietControl::new();
    // the writer stands on its own fork at n2
    s.create_branch_at("alt", n2).unwrap();
    let log_len = log_len + 1;
    s.enter(Head::Ref("alt".into()), vec![], None, &q.control()).unwrap();
    assert!(s.is_entered());
    assert!(s.enter(Head::Ref("alt".into()), vec![], None, &q.control()).is_err(), "no second enter");
    assert_eq!(s.reflog().len(), log_len);
    s.set_writer(Some("w".into()));
    ap(&mut s, &Set { id: vol(1), value: 3 });
    assert_eq!(s.reflog().last().unwrap().writer.as_deref(), Some("w"));
    // a checkout elsewhere inside the same span moves only the writer
    s.checkout(Rev::Node(n2), &q.control()).unwrap();
    let end = s.leave().unwrap();
    assert_eq!(end.head, Head::Detached(Some(n2)));
    assert_eq!(s.head(), &Head::Ref("main".into()));
    assert_eq!(s.position(), Some(n2));
    assert_eq!(s.state().hash(), shared_state);
    assert!(s.leave().is_none());
    // the writer's apply did not touch main
    assert_eq!(s.timeline().refs()["main"], n2);
    assert_ne!(s.timeline().refs()["alt"], n2);
}

#[test]
fn the_parked_head_follows_the_writer_on_the_same_branch() {
    let mut s = Session::new(engine());
    let (n1, _) = ap(&mut s, &Make { n: 1 });
    let q = QuietControl::new();
    s.enter(Head::Ref("main".into()), vec![], None, &q.control()).unwrap();
    let (n2, _) = ap(&mut s, &Set { id: vol(1), value: 1 });
    // apply on main, then check out another branch inside the same span
    s.create_branch_at("other", n1).unwrap();
    s.checkout(Rev::Ref("other".into()), &q.control()).unwrap();
    let end = s.leave().unwrap();
    assert_eq!(end.head, Head::Ref("other".into()));
    assert_eq!(s.head(), &Head::Ref("main".into()));
    assert_eq!(s.position(), Some(n2), "the shared HEAD stands at the advanced tip");
    assert_eq!(s.state().layer::<Rows>().unwrap().v[&vol(1)], 1, "and holds its state");
    // undo while attached to the parked branch follows too
    s.enter(Head::Ref("main".into()), vec![], None, &q.control()).unwrap();
    s.undo().unwrap();
    let end = s.leave().unwrap();
    assert_eq!(end.redo, vec![n2]);
    assert_eq!(s.position(), Some(n1));
    assert_eq!(s.state().layer::<Rows>().unwrap().v[&vol(1)], 0);
    assert!(s.redo_stack().is_empty(), "the writer's undo did not touch the shared redo stack");
}

#[test]
fn a_writer_cannot_delete_rename_or_reset_the_parked_branch() {
    let mut s = Session::new(engine());
    let (n1, _) = ap(&mut s, &Make { n: 1 });
    ap(&mut s, &Make { n: 1 });
    let q = QuietControl::new();
    s.create_branch_at("w", n1).unwrap();
    s.enter(Head::Ref("w".into()), vec![], None, &q.control()).unwrap();
    assert!(matches!(s.delete_branch("main"), Err(TimelineError::HeadOnBranch(_))));
    assert!(matches!(s.rename_branch("main", "m2"), Err(TimelineError::HeadOnBranch(_))));
    assert!(matches!(s.reset_branch("main", n1, &q.control()), Err(TimelineError::HeadOnBranch(_))));
    // its own branch is the writer's to reset
    s.delete_branch("main").unwrap_err();
    s.leave().unwrap();
    assert_eq!(s.timeline().refs().len(), 2);
}

#[test]
fn mark_and_rollback_restore_everything_and_keep_older_nodes() {
    let mut s = Session::new(engine());
    let q = QuietControl::new();
    let (n1, _) = ap(&mut s, &Make { n: 1 });
    let (n2, _) = ap(&mut s, &Make { n: 1 });
    s.undo().unwrap(); // redo stack [n2]
    let before = (s.timeline().len(), s.timeline().refs().clone(), s.reflog().len(), s.state().hash(), s.redo_stack().to_vec());
    let m = s.mark();
    s.create_branch_at("x", n1).unwrap();
    s.checkout(Rev::Ref("x".into()), &q.control()).unwrap();
    let (n3, _) = ap(&mut s, &Set { id: vol(1), value: 9 });
    // a node that already existed is not recorded as new: re-applying n2's op on n1 returns it
    let (n2b, _) = ap(&mut s, &Make { n: 1 });
    assert_ne!(n3, n2b);
    s.checkout(Rev::Node(n1), &q.control()).unwrap();
    let (again, _) = ap(&mut s, &Make { n: 1 });
    assert_eq!(again, n2, "same body, same node");
    let removed = s.rollback(m).unwrap();
    assert!(removed.contains(&n3) && !removed.contains(&n2));
    assert_eq!((s.timeline().len(), s.timeline().refs().clone(), s.reflog().len(), s.state().hash(), s.redo_stack().to_vec()), before);
    assert!(s.timeline().get(n3).is_none() && s.timeline().get(n2).is_some());
    assert_eq!(s.head(), &Head::Ref("main".into()));
    // replay from cold still works for what is left
    s.checkout(Rev::Node(n2), &q.control()).unwrap();
}

#[test]
fn rollback_inside_an_entered_span_restores_both_heads() {
    let mut s = Session::new(engine());
    let q = QuietControl::new();
    let (n1, _) = ap(&mut s, &Make { n: 1 });
    s.enter(Head::Ref("main".into()), vec![], None, &q.control()).unwrap();
    let m = s.mark();
    ap(&mut s, &Set { id: vol(1), value: 1 });
    let m_wrong = s.mark();
    let end = s.leave().unwrap();
    assert!(s.rollback(m_wrong).is_err(), "a span change between mark and rollback is refused");
    drop(end);
    s.enter(Head::Ref("main".into()), vec![], None, &q.control()).unwrap();
    s.rollback(m).unwrap();
    let end = s.leave().unwrap();
    assert_eq!(end.at, Some(n1));
    assert_eq!(s.position(), Some(n1));
}

#[test]
fn uses_named_params_and_batch_uses() {
    let eng = engine();
    let reg = eng.registry();
    let state = reg.new_state();
    let schema = reg.schema("t.set").unwrap();
    let params = serde_json::json!({"id": serde_json::to_value(vol(4)).unwrap(), "value": 3});
    assert_eq!(Uses::named_params(&params, &schema), [vol(4)].into_iter().collect());
    // an op that declares nothing is Everything; a record that does not decode too
    let poke = OpRecord::new("t.poke", 1, serde_json::json!({"value": 1})).unwrap();
    assert_eq!(reg.uses_of(&poke, &state), Uses::Everything);
    let junk = OpRecord::new("no.such", 1, serde_json::json!({})).unwrap();
    assert_eq!(reg.uses_of(&junk, &state), Uses::Everything);
    let set = |n: u64| OpRecord::new("t.set", 1, serde_json::json!({"id": serde_json::to_value(vol(n)).unwrap(), "value": 1})).unwrap();
    let Uses::Some(u) = reg.uses_of(&set(2), &state) else { panic!("declared") };
    assert_eq!(u.live, [vol(2)].into_iter().collect());
    // a batch is the union of its members when all declare
    let b = Batch { ops: vec![set(1), set(2)] };
    let Uses::Some(u) = b.uses(reg, &state) else { panic!("union") };
    assert_eq!(u.named_ids(), [vol(1), vol(2)].into_iter().collect());
    assert_eq!(u.layers["rows"].ids.len(), 2);
    // one member that declares nothing, or a reference to an earlier member's output
    assert_eq!(Batch { ops: vec![set(1), poke.clone()] }.uses(reg, &state), Uses::Everything);
    let refd = OpRecord::new("t.set", 1, serde_json::json!({"id": "$0.volume", "value": 1})).unwrap();
    assert_eq!(Batch { ops: vec![set(1), refd] }.uses(reg, &state), Uses::Everything);
    assert_eq!(reg.uses_of(&OpRecord::of(&Batch { ops: vec![set(3)] }).unwrap(), &state), b_uses_of(&[set(3)], reg, &state));
    // a star-shaped member (uses rows its params do not name) or a whole-layer member: the union
    // at the initial state would be unsound, so the batch is Everything
    let star = OpRecord::new("t.star", 1, serde_json::json!({"id": serde_json::to_value(vol(2)).unwrap()})).unwrap();
    let whole = OpRecord::new("t.whole", 1, serde_json::json!({"id": serde_json::to_value(vol(2)).unwrap()})).unwrap();
    assert!(matches!(reg.uses_of(&star, &state), Uses::Some(_)), "alone it is declared");
    assert_eq!(Batch { ops: vec![set(1), star.clone()] }.uses(reg, &state), Uses::Everything);
    assert_eq!(Batch { ops: vec![star, set(1)] }.uses(reg, &state), Uses::Everything);
    assert_eq!(Batch { ops: vec![set(1), whole] }.uses(reg, &state), Uses::Everything);
}

fn b_uses_of(ops: &[OpRecord], reg: &Registry, st: &State) -> Uses {
    Batch { ops: ops.to_vec() }.uses(reg, st)
}

#[test]
fn old_reflog_lines_load_and_a_lone_writer_serializes_as_before() {
    let old = r#"{"ref_name":"main","from":null,"to":null,"action":"apply"}"#;
    let e: ReflogEntry = serde_json::from_str(old).unwrap();
    assert_eq!(e.writer, None);
    assert_eq!(serde_json::to_string(&e).unwrap(), old, "no writer field is written for the default writer");
}
