//! The per-op conformance test of docs/design/w6/two-writers.md 2.5, with the real ops of the
//! standard distribution on a merged 3x3 lattice of bricks.
//!
//! For an op C with a declared `reads`: take a state X, a perturbation P that changes nothing C
//! declares it uses, and check that C means the same thing at P(X) as at X (the three
//! obligations of 2.1: self-certifying, covering, renaming-invariant):
//!
//! 1. the uses are unchanged (`uses(C, P(X)) == uses(C, X)`),
//! 2. C succeeds at one iff at the other (and says the same), and makes the same change
//!    (created per kind, removed, touched layers, outputs; mesh content by index; the rows it
//!    writes),
//! 3. `changes(C(X), C(P(X)))` holds nothing but what P changed and what C created,
//! 4. C overwrote nothing P changed.
//!
//! The model layer's own `changes` hook (OPS2) answers for the model rows. `Footprint::Own`
//! replaces it, for the narrowing tests, by a hook that sees a cell whose boundary changed and
//! not one whose coboundary changed (`footprint`).
//!
//! A declaration that is too narrow is a silent lost update, so the test is shown to fail for
//! five deliberately narrowed declarations (`narrowed_*`), each with a directed perturbation that
//! the full declaration reports as inside the uses.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::{Value, json};
use sm_core::{EntityId, EntityKind};
use sm_layer_api::{MeshLayer, ModelLayer};
use sm_mesh_api::{MeshEntityKind, MeshRead};
use sm_mesher::IntentLayer;
use sm_op_api::{Ancestry, Delta, OpRecord, PrepareBase, QuietControl, Registry, RowChanges, State, StateChanges, UseSet, Uses, names};
use sm_protocol::{Endpoint, Request};
use sm_server::{Server, standard_with};
use sm_topo_api::{Dim, TopologyView};

// ------------------------------------------------------------------ the lab

fn server() -> Server {
    Server::new(standard_with(Some("tester".into()), Some("2026-12-16T00:00:00Z".into()))).expect("server")
}

/// Nine bricks, merged: `TopoVolume#1..9` row by row (V5 in the centre; V1 and V9 are opposite
/// corners and share nothing).
pub(crate) fn lattice() -> Server {
    let mut text = String::new();
    for j in 0..3 {
        for i in 0..3 {
            text.push_str(&format!("model.create_brick(x: 1.0, y: 1.0, z: 1.0, center: [{}.5, {}.5, 0.5])\n", i, j));
        }
    }
    text.push_str("model.imprint(bodies: all bodies)\nmodel.merge()\n");
    let mut s = server();
    s.call(Request::ScriptRun { text, path: None, includes: Default::default() }).unwrap_or_else(|e| panic!("lattice: {e} {}", e.data));
    s
}

pub(crate) fn state(s: &Server) -> State {
    s.workspace().state().clone()
}

fn v(n: u64) -> EntityId {
    EntityId::new(EntityKind::TopoVolume, n).expect("id")
}

fn ids(e: &[EntityId]) -> Value {
    json!(e.iter().map(|i| i.to_string()).collect::<Vec<_>>())
}

/// One op by name and params.
#[derive(Clone, Debug)]
pub(crate) struct Step {
    pub(crate) op: String,
    pub(crate) params: Value,
}

fn step(op: &str, params: Value) -> Step {
    Step { op: op.into(), params }
}

fn size(t: &[EntityId], h: f64) -> Step {
    step("mesh.size", json!({"targets": ids(t), "size": h}))
}

fn run(t: &[EntityId]) -> Step {
    step("mesh.run", json!({"targets": ids(t)}))
}

pub(crate) fn record(reg: &Registry, s: &Step) -> OpRecord {
    let version = reg.op_version(&s.op).expect("op version");
    OpRecord::new(s.op.clone(), version, s.params.clone()).expect("record")
}

/// Apply through the server (a committed step). `Err` is the refusal text.
fn apply(s: &mut Server, st: &Step) -> Result<Value, String> {
    s.call(Request::Apply { op: st.op.clone(), params: st.params.clone(), version: None }).map_err(|e| format!("{e} {}", e.data))
}

/// What a probe sees of a state: an owned base to run ops on, and the state itself.
pub(crate) struct Probe {
    pub(crate) base: PrepareBase,
    pub(crate) state: State,
}

pub(crate) fn probe(s: &Server) -> Probe {
    Probe { base: s.workspace().prepare_base(), state: state(s) }
}

fn run_at(p: &Probe, rec: &OpRecord) -> Result<(State, Delta), String> {
    let q = QuietControl::new();
    p.base.prepare_record(rec.clone(), &q.control()).map(|r| (r.state().clone(), r.delta().clone())).map_err(|e| e.to_string())
}

pub(crate) fn view(s: &State) -> &dyn TopologyView {
    s.layer::<ModelLayer>().expect("model").topo()
}

fn volumes(s: &State) -> Vec<EntityId> {
    view(s).cells(Dim::Volume).to_vec()
}

fn body_of(s: &State, vol: EntityId) -> Option<EntityId> {
    view(s).coboundary(vol).iter().map(|i| i.cell).find(|c| c.kind() == EntityKind::TopoBody)
}

fn closure(s: &State, roots: &[EntityId]) -> BTreeSet<EntityId> {
    let t = view(s);
    let mut out = BTreeSet::new();
    let mut work = roots.to_vec();
    while let Some(c) = work.pop() {
        if t.dim_of(c).is_some() && out.insert(c) {
            work.extend(t.boundary(c).iter().map(|i| i.cell));
        }
    }
    out
}

fn edges_of_volume(s: &State, vol: EntityId) -> Vec<EntityId> {
    let t = view(s);
    let mut e: Vec<EntityId> = t.volume_faces(vol).iter().flat_map(|&f| t.face_edges(f).iter().copied()).collect();
    e.sort_unstable();
    e.dedup();
    e
}

// ------------------------------------------------------------------ the model footprint

/// Which model rows a perturbation counts as having changed: `Cobound` is the model layer's own
/// hook (a cell whose coboundary differs counts, so the cells a new neighbour is attached to);
/// `Own` is a deliberately weaker hook built from the two topologies: a cell whose boundary row
/// differs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Footprint {
    Own,
    Cobound,
}

fn footprint(x: &State, px: &State) -> BTreeSet<EntityId> {
    let (a, b) = (view(x), view(px));
    let mut out = BTreeSet::new();
    for d in [Dim::Vertex, Dim::Edge, Dim::Face, Dim::Volume, Dim::Body] {
        for &c in b.cells(d) {
            if a.dim_of(c).is_none() || !a.is_alive(c) {
                continue; // born: the entity table says so
            }
            let own = a.boundary(c) != b.boundary(c);
            if own {
                out.insert(c);
            }
        }
    }
    out
}

/// The changes from `x` to `px`, with the model layer's hook (or the weaker one of `Own`).
fn changes(x: &State, px: &State, anc: Ancestry<'_>, mode: Footprint) -> StateChanges {
    let mut ch = px.changes_since(x, anc);
    if mode == Footprint::Own && ch.layers.contains_key(names::MODEL) {
        ch.layers.insert(names::MODEL.to_owned(), Some(RowChanges::rows(footprint(x, px))));
    }
    ch
}

fn rows_of(ch: &StateChanges, layer: &str) -> (BTreeSet<EntityId>, bool) {
    match ch.layers.get(layer) {
        Some(Some(RowChanges::Rows { ids, global })) => (ids.clone(), *global),
        Some(_) => panic!("layer {layer} cannot tell"),
        None => (BTreeSet::new(), false),
    }
}

// ------------------------------------------------------------------ the check

#[derive(Debug)]
pub(crate) enum Verdict {
    /// P touches what C declares it uses: not a case of the guarantee.
    Inside(String),
    /// P is outside the uses and C means the same at both states. `ok` says C succeeded.
    Agrees { ok: bool },
    /// A check failed: which one, and what.
    Violation(&'static str, String),
}

fn kinds(d: &Delta) -> BTreeMap<EntityKind, usize> {
    let mut m = BTreeMap::new();
    for i in &d.created {
        *m.entry(i.kind()).or_insert(0) += 1;
    }
    m
}

/// Mesh entries by creation order: what the entry is, with ids left out.
fn mesh_summary(s: &State, d: &Delta) -> Vec<String> {
    let layer = s.layer::<MeshLayer>().expect("meshes");
    let mut out = Vec::new();
    for id in d.created.iter().filter(|i| i.kind() == EntityKind::Mesh) {
        let Some(e) = layer.get(*id) else { continue };
        let m: &dyn MeshRead = e.mesh();
        let co = m.coords();
        let mut bits = 0u64;
        for i in 0..co.len() {
            for x in [co.x[i], co.y[i], co.z[i]] {
                bits = bits.rotate_left(7) ^ x.to_bits();
            }
        }
        // The model entity every vertex, face and cell is classified on (never a mesh id).
        let mut class = 0u64;
        for k in [MeshEntityKind::Vertex, MeshEntityKind::Face, MeshEntityKind::Cell] {
            for i in 0..m.count(k) {
                class = class.rotate_left(5) ^ m.classification(k, i as u32).entity.to_raw();
            }
        }
        out.push(format!(
            "sel={:?} stale={} cells={} faces={} verts={} shape={:#x} class={class:#x} coords={:#x}",
            e.selection,
            e.stale,
            m.count(MeshEntityKind::Cell),
            m.count(MeshEntityKind::Face),
            m.count(MeshEntityKind::Vertex),
            shape_hash(m),
            bits
        ));
    }
    out
}

fn born_ids(ch: &StateChanges) -> BTreeSet<EntityId> {
    let mut out = BTreeSet::new();
    for set in [&ch.born, &ch.gone, &ch.reborn] {
        for (k, a, b) in set.ranges() {
            assert!(b - a < 1_000_000, "a perturbation of this test makes few entities");
            out.extend((a..b).filter_map(|n| EntityId::new(k, n)));
        }
    }
    out
}

/// The renaming from the ids C created at X to those it created at PX: in allocation order per
/// kind, shape handles included (they are numbered by count).
fn renaming(sx: &State, spx: &State, x: &State, px: &State, dx: &Delta, dpx: &Delta) -> BTreeMap<EntityId, EntityId> {
    let mut phi = BTreeMap::new();
    for kind in [EntityKind::TopoVertex, EntityKind::TopoEdge, EntityKind::TopoFace, EntityKind::TopoVolume, EntityKind::TopoBody] {
        let a = dx.created.iter().filter(|i| i.kind() == kind);
        let b = dpx.created.iter().filter(|i| i.kind() == kind);
        phi.extend(a.zip(b).map(|(a, b)| (*a, *b)));
    }
    for kind in [EntityKind::Curve, EntityKind::Surface] {
        let n = |st: &State| {
            let sh = view(st).shapes();
            if kind == EntityKind::Curve { sh.curve_count() } else { sh.surface_count() }
        };
        for (a, b) in (n(x)..n(sx)).zip(n(px)..n(spx)) {
            if let (Some(a), Some(b)) = (EntityId::new(kind, a as u64), EntityId::new(kind, b as u64)) {
                phi.insert(a, b);
            }
        }
    }
    phi
}

/// Whether the row of `id` at `a` is the row at `b` once the ids C created at `a` are renamed.
fn same_row_renamed(a: &dyn TopologyView, b: &dyn TopologyView, id: EntityId, phi: &BTreeMap<EntityId, EntityId>) -> bool {
    use sm_topo_api::Carrier;
    let m = |i: EntityId| phi.get(&i).copied().unwrap_or(i);
    let inc = |v: &dyn TopologyView, co: bool, rename: bool| -> Vec<(EntityId, String, u16)> {
        let row = if co { v.coboundary(id) } else { v.boundary(id) };
        row.iter().map(|i| (if rename { m(i.cell) } else { i.cell }, format!("{:?}", i.side), i.ring)).collect()
    };
    let carrier = match (a.carrier(id), b.carrier(id)) {
        (Carrier::Curve(x), Carrier::Curve(y)) => m(x.curve) == y.curve && x.range == y.range && x.sense == y.sense,
        (Carrier::Surface(x), Carrier::Surface(y)) => m(x.surface) == y.surface && x.sense == y.sense,
        (Carrier::Csg(x), Carrier::Csg(y)) => {
            x.halfspaces.len() == y.halfspaces.len()
                && x.halfspaces.iter().zip(&y.halfspaces).all(|(p, q)| m(p.surface) == q.surface && p.sign == q.sign)
        }
        (x, y) => x == y,
    };
    carrier
        && a.flags(id) == b.flags(id)
        && a.tolerance_override(id) == b.tolerance_override(id)
        && inc(a, false, true) == inc(b, false, false)
        && inc(a, true, true) == inc(b, true, false)
}

/// Whether C at `px` means what it meant at `x`, with `reads` the declaration under test.
pub(crate) fn judge(reads: &dyn Fn(&State) -> Uses, rec: &OpRecord, x: &Probe, px: &Probe, mode: Footprint) -> Verdict {
    let ch = changes(&x.state, &px.state, Ancestry::Linear, mode);
    let (ux, upx) = (reads(&x.state), reads(&px.state));
    // 2.5: P meets what C reads at X: out of scope. Otherwise the uses must not move at PX.
    if let Some(m) = ch.meets(&ux) {
        return Verdict::Inside(format!("{m:?}"));
    }
    if ux != upx {
        return Verdict::Violation("self-certifying", format!("uses differ:\n  at X : {ux:?}\n  at PX: {upx:?}"));
    }
    let (rx, rpx) = (run_at(x, rec), run_at(px, rec));
    let ((sx, dx), (spx, dpx)) = match (rx, rpx) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(a), Err(b)) if a == b => return Verdict::Agrees { ok: false },
        (Err(a), Err(b)) => return Verdict::Violation("outcome", format!("both fail, differently:\n  X : {a}\n  PX: {b}")),
        (Ok(_), Err(b)) => return Verdict::Violation("outcome", format!("succeeds at X, fails at PX: {b}")),
        (Err(a), Ok(_)) => return Verdict::Violation("outcome", format!("fails at X ({a}), succeeds at PX")),
    };
    if (kinds(&dx), &dx.removed, &dx.touched_layers, dx.outputs.keys().collect::<Vec<_>>(), dx.successors.len())
        != (kinds(&dpx), &dpx.removed, &dpx.touched_layers, dpx.outputs.keys().collect::<Vec<_>>(), dpx.successors.len())
    {
        return Verdict::Violation("delta", format!("X {dx:?}\nPX {dpx:?}"));
    }
    let mut created: BTreeSet<EntityId> = dx.created.iter().chain(&dpx.created).copied().collect();
    // The cells C retired have lineage rows naming their (renamed) successors: C's own rows.
    for d in [&dx, &dpx] {
        created.extend(d.removed.iter().copied());
        created.extend(d.successors.keys().copied());
    }
    // Shape handles are numbered by count and are not entities: those above the count of C's input
    // state are C's (renamed, like any allocated serial), as are the rows they make for the cells
    // that name them.
    let count = |st: &State, kind: EntityKind| {
        let sh = view(st).shapes();
        if kind == EntityKind::Curve { sh.curve_count() } else { sh.surface_count() }
    };
    for (before, after) in [(&x.state, &sx), (&px.state, &spx)] {
        for kind in [EntityKind::Curve, EntityKind::Surface] {
            created.extend((count(before, kind)..count(after, kind)).filter_map(|k| EntityId::new(kind, k as u64)));
        }
    }
    // A created mesh entry is a row about its selection too: renamed, not a difference.
    for (st, d) in [(&sx, &dx), (&spx, &dpx)] {
        let layer = st.layer::<MeshLayer>().expect("meshes");
        for id in d.created.iter().filter(|i| i.kind() == EntityKind::Mesh) {
            created.extend(layer.get(*id).into_iter().flat_map(|e| e.selection.iter().copied()));
        }
    }
    // 3. what differs between C(X) and C(PX) is what P changed and what C created.
    let d = changes(&sx, &spx, Ancestry::Common(&x.state), mode);
    let allowed = {
        let mut a = born_ids(&ch);
        a.extend(created.iter().copied());
        a
    };
    for id in born_ids(&d) {
        if !allowed.contains(&id) {
            return Verdict::Violation("added-difference", format!("{id} differs between C(X) and C(PX) and nobody made it"));
        }
    }
    let phi = renaming(&sx, &spx, &x.state, &px.state, &dx, &dpx);
    for layer in d.layers.keys() {
        let (rows, global) = rows_of(&d, layer);
        let (pr, pg) = rows_of(&ch, layer);
        let renamed_alike = |i: &EntityId| {
            // A shape handle is named by the cells that use it: it differs only if its definition does.
            let (ha, hb) = (view(&sx).shapes(), view(&spx).shapes());
            match i.kind() {
                EntityKind::Curve if layer.as_str() == names::MODEL => return ha.curve_def(*i) == hb.curve_def(*i),
                EntityKind::Surface if layer.as_str() == names::MODEL => return ha.surface_def(*i) == hb.surface_def(*i),
                _ => {}
            }
            layer.as_str() == names::MODEL
                && view(&sx).dim_of(*i).is_some()
                && view(&spx).dim_of(*i).is_some()
                && same_row_renamed(view(&sx), view(&spx), *i, &phi)
        };
        if let Some(bad) = rows.iter().find(|i| !created.contains(i) && !pr.contains(i) && !renamed_alike(i)) {
            let what = if layer.as_str() == names::MODEL {
                let (a, b) = (view(&sx), view(&spx));
                format!(
                    " [boundary {:?} / {:?}; coboundary {:?} / {:?}; carrier {:?} / {:?}; lineage {:?} / {:?}]",
                    a.boundary(*bad),
                    b.boundary(*bad),
                    a.coboundary(*bad),
                    b.coboundary(*bad),
                    a.carrier(*bad),
                    b.carrier(*bad),
                    a.lineage().of(*bad).collect::<Vec<_>>(),
                    b.lineage().of(*bad).collect::<Vec<_>>()
                )
            } else {
                String::new()
            };
            return Verdict::Violation("added-difference", format!("{layer}: the row of {bad} differs between C(X) and C(PX){what}"));
        }
        if global && !pg {
            return Verdict::Violation("added-difference", format!("{layer}: a global row differs between C(X) and C(PX)"));
        }
    }
    // 4. C overwrote nothing P changed.
    let c = changes(&px.state, &spx, Ancestry::Linear, mode);
    for layer in c.layers.keys() {
        let (rows, global) = rows_of(&c, layer);
        let (pr, pg) = rows_of(&ch, layer);
        if let Some(bad) = rows.iter().find(|i| !created.contains(i) && pr.contains(i)) {
            let what = if layer.as_str() == names::MODEL && matches!(bad.kind(), EntityKind::Curve | EntityKind::Surface) {
                let (a, b) = (view(&px.state).shapes(), view(&spx).shapes());
                format!(
                    " [PX {:?} / C(PX) {:?}; counts at X {}, PX {}, C(PX) {}]",
                    a.curve_def(*bad),
                    b.curve_def(*bad),
                    view(&x.state).shapes().curve_count(),
                    a.curve_count(),
                    b.curve_count()
                )
            } else {
                String::new()
            };
            return Verdict::Violation("overwrote", format!("{layer}: C rewrote the row of {bad}, which P changed{what}"));
        }
        if global && pg {
            return Verdict::Violation("overwrote", format!("{layer}: C wrote a global row that P changed"));
        }
    }
    // The rows C wrote read the same at both states.
    let cx = changes(&x.state, &sx, Ancestry::Linear, mode);
    let (wrote, wglobal) = rows_of(&cx, names::INTENT);
    let (ix, ipx) = (sx.layer::<IntentLayer>().expect("intent"), spx.layer::<IntentLayer>().expect("intent"));
    for id in wrote {
        if ix.intent().entities.get(&id) != ipx.intent().entities.get(&id) {
            return Verdict::Violation(
                "content",
                format!("the intent row of {id} differs: X {:?} PX {:?}", ix.intent().entities.get(&id), ipx.intent().entities.get(&id)),
            );
        }
    }
    if wglobal && (ix.intent().defaults != ipx.intent().defaults || ix.max_cells() != ipx.max_cells()) {
        return Verdict::Violation("content", "a global intent row differs".into());
    }
    let (mx, mpx) = (mesh_summary(&sx, &dx), mesh_summary(&spx, &dpx));
    if mx != mpx {
        return Verdict::Violation("content", format!("the meshes differ:\n  X : {mx:?}\n  PX: {mpx:?}"));
    }
    Verdict::Agrees { ok: true }
}

// ------------------------------------------------------------------ the directed cases

fn pert(s: &mut Server, steps: &[Step]) {
    for st in steps {
        apply(s, st).unwrap_or_else(|e| panic!("{}: {e}", st.op));
    }
}

/// X, then P on top of it; returns the probes at both.
fn pair(setup: &[Step], p: &[Step]) -> (Server, Probe, Probe) {
    pair_from(lattice(), setup, p)
}

/// [`pair`] on a state of its own.
fn pair_from(mut s: Server, setup: &[Step], p: &[Step]) -> (Server, Probe, Probe) {
    pert(&mut s, setup);
    let x = probe(&s);
    pert(&mut s, p);
    let px = probe(&s);
    (s, x, px)
}

pub(crate) fn registry(s: &Server) -> Arc<Registry> {
    s.workspace().registry().clone()
}

/// The declaration of the registered op: what the real `reads` says.
pub(crate) fn full(reg: &Arc<Registry>, rec: &OpRecord) -> Box<dyn Fn(&State) -> Uses> {
    let (reg, rec) = (Arc::clone(reg), rec.clone());
    Box::new(move |s: &State| reg.uses_of(&rec, s))
}

/// A declaration narrowed on purpose: the real one, then `cut` removes a part of it.
fn narrowed(reg: &Arc<Registry>, rec: &OpRecord, cut: impl Fn(&State, &mut UseSet) + 'static) -> Box<dyn Fn(&State) -> Uses> {
    let (reg, rec) = (Arc::clone(reg), rec.clone());
    Box::new(move |s: &State| match reg.uses_of(&rec, s) {
        Uses::Some(mut u) => {
            cut(s, &mut u);
            Uses::Some(u)
        }
        other => other,
    })
}

/// The directed case: the full declaration puts P inside the uses of C, the narrowed one does
/// not and the check named `expect` fires.
fn directed(setup: &[Step], p: &[Step], c: &Step, mode: Footprint, cut: impl Fn(&State, &mut UseSet) + 'static, expect: &str) {
    directed_from(lattice(), setup, p, c, mode, cut, expect);
}

fn directed_from(
    base: Server,
    setup: &[Step],
    p: &[Step],
    c: &Step,
    mode: Footprint,
    cut: impl Fn(&State, &mut UseSet) + 'static,
    expect: &str,
) {
    let (s, x, px) = pair_from(base, setup, p);
    let (reg, rec) = (registry(&s), record(&registry(&s), c));
    match judge(&*full(&reg, &rec), &rec, &x, &px, mode) {
        Verdict::Inside(why) => eprintln!("[{}] full declaration: inside ({why})", c.op),
        other => panic!("[{}] the full declaration must put the perturbation inside the uses of C, got {other:?}", c.op),
    }
    match judge(&*narrowed(&reg, &rec, cut), &rec, &x, &px, mode) {
        Verdict::Violation(which, why) => {
            eprintln!("[{}] narrowed declaration: {which}: {why}", c.op);
            assert_eq!(which, expect, "the check that fires: {why}");
        }
        other => panic!("[{}] the narrowed declaration was not caught: {other:?}", c.op),
    }
}

/// The unchanged control: a perturbation far from C is outside the uses and C agrees.
#[test]
fn a_far_perturbation_is_outside_the_uses_and_c_agrees() {
    let (s, x, px) = pair(&[size(&[v(9)], 0.5)], &[size(&[v(1)], 0.3)]);
    let (reg, c) = (registry(&s), run(&[v(9)]));
    let rec = record(&reg, &c);
    match judge(&*full(&reg, &rec), &rec, &x, &px, Footprint::Cobound) {
        Verdict::Agrees { ok: true } => {}
        other => panic!("{other:?}"),
    }
}

/// Narrowing 1: no star, and no rows beyond the closure of the target. The planner refuses a run
/// when an interval relation anywhere names an edge outside the region, so a relation that B adds
/// on V1's curves decides whether V9 can be meshed (the table of 2.2 names only the rows that
/// touch the star).
#[test]
fn narrowed_drop_the_star_of_mesh_run() {
    let edges = edges_of_volume(&state(&lattice()), v(1));
    directed(
        &[size(&[v(9)], 0.5)],
        &[step("mesh.interval_relation", json!({"a": ids(&edges[..1]), "b": ids(&edges[1..2])}))],
        &run(&[v(9)]),
        Footprint::Cobound,
        |s, u| {
            let own = closure(s, &[v(9)]);
            if let Some(l) = u.layers.get_mut(names::INTENT) {
                l.ids.retain(|i| own.contains(i));
                l.global = false;
            }
        },
        // The relation names edges, so the declared rows differ at PX: caught as self-certifying.
        "self-certifying",
    );
}

/// The relation case of the review: a relation added on far edges makes the planner refuse a
/// run that was fine (`interval row names TopoEdge#.., which is not an edge of the region`), and
/// the relation names edges that the run does not. `IntentLayer::changes` reports a global row
/// for it, and the run reads the global rows of the intent: P is inside the uses of C. (This
/// deviates from the table of 2.2, which names only the rows that touch the star.) The narrowed
/// declaration, without that global row and without the ids, is caught.
#[test]
fn a_relation_on_far_edges_changes_a_run_and_is_inside_its_uses() {
    let edges = edges_of_volume(&state(&lattice()), v(1));
    let p = [step("mesh.interval_relation", json!({"a": ids(&edges[..1]), "b": ids(&edges[1..2])}))];
    let (s, x, px) = pair(&[size(&[v(9)], 0.5)], &p);
    let (reg, c) = (registry(&s), run(&[v(9)]));
    let rec = record(&reg, &c);
    assert!(run_at(&x, &rec).is_ok(), "at X the run is fine");
    assert!(run_at(&px, &rec).is_err(), "at PX the planner refuses it");
    assert!(matches!(judge(&*full(&reg, &rec), &rec, &x, &px, Footprint::Cobound), Verdict::Inside(_)));
    // Only the global row: the declaration that names the ids alone is not enough either.
    let no_global = narrowed(&reg, &rec, |_, u| {
        if let Some(l) = u.layers.get_mut(names::INTENT) {
            l.global = false;
        }
    });
    assert!(matches!(judge(&*no_global, &rec, &x, &px, Footprint::Cobound), Verdict::Violation(..)));
}

/// The size case of the review: `mesh.size V2` resolves ties on the shared edges against the
/// request on V1 (`resolve_latest_wins`), so a request on V1 that appears or goes changes what
/// C writes. The declaration names the intent row of every cell whose reach meets the edges of
/// C, with or without a request now; without those rows the check fires.
#[test]
fn a_size_on_a_neighbour_is_inside_the_uses_of_mesh_size() {
    let c = size(&[v(2)], 0.5);
    for setup in [vec![], vec![size(&[v(1)], 0.2)]] {
        let (s, x, px) = pair(&setup, &[size(&[v(1)], 0.3)]);
        let (reg, rec) = (registry(&s), record(&registry(&s), &c));
        match judge(&*full(&reg, &rec), &rec, &x, &px, Footprint::Cobound) {
            Verdict::Inside(_) => {}
            other => panic!("the full declaration must see the neighbour, got {other:?}"),
        }
        let own = narrowed(&reg, &rec, |st, u| {
            let k = closure(st, &[v(2)]);
            if let Some(l) = u.layers.get_mut(names::INTENT) {
                l.ids.retain(|i| k.contains(i));
            }
        });
        // With a request on V1 already there, C resolves the same ties whatever its size: only
        // the empty setup (the request appears) is a difference the narrow set cannot see.
        let seen = matches!(judge(&*own, &rec, &x, &px, Footprint::Cobound), Verdict::Violation(..));
        assert_eq!(seen, setup.is_empty(), "setup {setup:?}");
    }
}

/// What the star is not needed for, and the test says so: the planner reads the intent rows of
/// the entities of its region only, so a hard count on the neighbour V5 does not change the run
/// of V9. The declaration keeps the star for entity rows (wide, per the table; row 4).
#[test]
fn a_neighbours_entity_row_cannot_change_a_run_the_star_is_conservative() {
    let (s, x, px) =
        pair(&[size(&[v(9)], 0.5)], &[step("mesh.intervals", json!({"targets": ids(&[v(5)]), "count": 6, "firmness": "hard"}))]);
    let (reg, c) = (registry(&s), run(&[v(9)]));
    let rec = record(&reg, &c);
    let own = |st: &State| closure(st, &[v(9)]);
    let narrow = narrowed(&reg, &rec, move |st, u| {
        let k = own(st);
        if let Some(l) = u.layers.get_mut(names::INTENT) {
            l.ids.retain(|i| k.contains(i));
        }
    });
    assert!(matches!(judge(&*full(&reg, &rec), &rec, &x, &px, Footprint::Cobound), Verdict::Inside(_)));
    assert!(matches!(judge(&*narrow, &rec, &x, &px, Footprint::Cobound), Verdict::Agrees { ok: true }));
}

/// Narrowing 2: no coboundary in the model rows. A neighbour merged onto a face of the target
/// turns the guard on. With the coboundary rule of the model layer the merge meets the model rows
/// of the target's faces (inside the uses); a hook without it (own rows only) does not, and the
/// uses differ at PX without P meeting them at X: caught as self-certifying.
#[test]
fn narrowed_drop_the_model_neighbourhood_of_mesh_run() {
    let setup = [
        step("model.create_brick", json!({"x": 1.0, "y": 1.0, "z": 1.0, "center": [3.5, 2.5, 0.5]})),
        run(&[EntityId::new(EntityKind::TopoVolume, 10).expect("id")]),
    ];
    let (s, x, px) = pair(&setup, &[step("model.merge", json!({}))]);
    let (reg, c) = (registry(&s), run(&[v(9)]));
    let rec = record(&reg, &c);
    assert!(matches!(judge(&*full(&reg, &rec), &rec, &x, &px, Footprint::Cobound), Verdict::Inside(_)));
    match judge(&*full(&reg, &rec), &rec, &x, &px, Footprint::Own) {
        Verdict::Violation(which, _) => assert_eq!(which, "self-certifying"),
        other => panic!("{other:?}"),
    }
}

/// Narrowing 3: no global rows. The budget is read by every run.
#[test]
fn narrowed_drop_the_global_rows_of_mesh_run() {
    directed(
        &[size(&[v(9)], 0.5)],
        &[step("mesh.budget", json!({"max_cells": 1}))],
        &run(&[v(9)]),
        Footprint::Cobound,
        |_, u| {
            for l in u.layers.values_mut() {
                l.global = false;
            }
        },
        "outcome",
    );
}

/// Narrowing 4: no mesh entries of a face neighbour. A neighbour meshed in between makes the
/// guard refuse.
#[test]
fn narrowed_drop_the_mesh_entries_of_a_face_neighbour() {
    directed(
        &[size(&[v(8), v(9)], 0.5)],
        &[run(&[v(8)])],
        &run(&[v(9)]),
        Footprint::Cobound,
        |_, u| {
            u.layers.remove(names::MESHES);
        },
        "outcome",
    );
}

/// Narrowing 5: no overwritten row. `mesh.size` replaces the row of its target, unless a firmer
/// request is there.
#[test]
fn narrowed_drop_the_overwritten_row_of_mesh_size() {
    directed(
        &[],
        &[step("mesh.size", json!({"targets": ids(&[v(1)]), "size": 0.3, "firmness": "hard"}))],
        &size(&[v(1)], 0.5),
        Footprint::Cobound,
        |_, u| {
            if let Some(l) = u.layers.get_mut(names::INTENT) {
                l.ids.remove(&v(1));
            }
        },
        "content",
    );
}

/// Narrowing 6 (a blind write): `mesh.default_size` without its global row loses B's update.
#[test]
fn narrowed_drop_the_global_row_of_mesh_default_size() {
    directed(
        &[],
        &[step("mesh.default_size", json!({"size": 0.2}))],
        &step("mesh.default_size", json!({"size": 0.3})),
        Footprint::Cobound,
        |_, u| {
            u.layers.clear();
        },
        "overwrote",
    );
}

/// Narrowing 7 (a blind write, W6-11): `mesh.default_layers` without its global row loses B's update. The
/// switch is one global row of the intent (`defaults`), read by every plan; a run that reads it reads the
/// whole `defaults` (`mesh.run` declares `global(INTENT)`), so the switch needs no widening of `mesh.run`.
#[test]
fn narrowed_drop_the_global_row_of_mesh_default_layers() {
    directed(
        &[],
        &[step("mesh.default_layers", json!({"mode": "level"}))],
        &step("mesh.default_layers", json!({"mode": "level", "weight_floor": 0.1})),
        Footprint::Cobound,
        |_, u| {
            u.layers.clear();
        },
        "overwrote",
    );
}

// ------------------------------------------------------------------ level layers (W6-11 LAYERS)

/// The lower and the upper z cap of the brick `vol` of the lattice.
fn z_caps(s: &State, vol: EntityId) -> (EntityId, EntityId) {
    let t = view(s);
    let (mut lo, mut hi) = (None, None);
    for &f in t.volume_faces(vol) {
        if let Ok(Some((n, d))) = t.face_plane(f, 1e-9)
            && n.z.abs() > 1.0 - 1e-9
        {
            if (d / n.z).abs() < 1e-9 {
                lo = Some(f);
            } else {
                hi = Some(f);
            }
        }
    }
    (lo.expect("lower cap"), hi.expect("upper cap"))
}

/// The lattice with level layers on and `V1`, `V2` (side by side, sharing a face and so its two vertical edges)
/// swept along z; `P` cuts `V3` (the neighbour of `V2` on its far side) at `z = 0.4`, which puts a vertex at that
/// height on the vertical edges that `V2` shares with `V3` and on no edge of `V1`.
fn levelled_lattice() -> (Server, Vec<Step>, Step) {
    lattice_with_option(true)
}

/// [`levelled_lattice`] with the option on or off (the twin control).
fn lattice_with_option(level: bool) -> (Server, Vec<Step>, Step) {
    let s = lattice();
    let st = state(&s);
    let mut setup = vec![size(&[v(1), v(2)], 0.25)];
    if level {
        setup.insert(0, step("mesh.default_layers", json!({"mode": "level"})));
    }
    for n in [1, 2] {
        let (lo, hi) = z_caps(&st, v(n));
        setup.push(step(
            "mesh.scheme",
            json!({"targets": ids(&[v(n)]), "scheme": "sweep", "params": {"source": ids(&[lo]), "target": ids(&[hi])}}),
        ));
    }
    let cut =
        step("model.webcut_plane", json!({"targets": ids(&[body_n(3)]), "plane": {"origin": [0.0, 0.0, 0.4], "normal": [0.0, 0.0, 1.0]}}));
    (s, setup, cut)
}

/// The design's positive case (12.6): the run of `V1` alone, option on, does not read the far column of its
/// neighbour `V2` (not a target), though the star holds `V2`. An empty declaration agrees after the cut of `V3`.
#[test]
fn a_levelled_run_of_one_target_does_not_carry_the_heights_of_a_neighbour_that_is_not_a_target() {
    let (s, setup, cut) = levelled_lattice();
    let (s, x, px) = pair_from(s, &setup, &[cut]);
    let (reg, c) = (registry(&s), run(&[v(1)]));
    let rec = record(&reg, &c);
    let empty: Box<dyn Fn(&State) -> Uses> = Box::new(|_: &State| Uses::Some(UseSet::new()));
    match judge(&*empty, &rec, &x, &px, Footprint::Cobound) {
        Verdict::Agrees { ok: true } => {}
        other => panic!("{other:?}"),
    }
}

/// A levelled run of `V1` and nothing farther: the cut that `P` makes on `V9`, two bricks away from `V1`'s star,
/// is outside the uses of the run and the run means the same. (The design's case, a cut on the far column of the
/// neighbour `V2`, is inside the uses by the star of `run_uses`, which reads the faces of every neighbour: the
/// declaration is wider than the closure, which reads only the columns of the targets, so that case proves nothing
/// beyond `narrowed_drop_the_model_neighbourhood_of_mesh_run`.)
#[test]
fn a_levelled_run_does_not_read_a_neighbour_outside_its_targets() {
    let (s, setup, _) = levelled_lattice();
    let cut =
        step("model.webcut_plane", json!({"targets": ids(&[body_n(9)]), "plane": {"origin": [0.0, 0.0, 0.4], "normal": [0.0, 0.0, 1.0]}}));
    let (s, x, px) = pair_from(s, &setup, &[cut]);
    let (reg, c) = (registry(&s), run(&[v(1)]));
    let rec = record(&reg, &c);
    match judge(&*full(&reg, &rec), &rec, &x, &px, Footprint::Cobound) {
        Verdict::Agrees { ok: true } => {}
        other => panic!("{other:?}"),
    }
}

/// The heights of the vertices of the mesh that `C` made about `vol` (one mesh holds all the targets), per column
/// `(x, y)` (millionths of cm) over the footprint of the unit brick at the origin, `V1`.
fn heights_of(s: &State, d: &Delta, vol: EntityId) -> Option<BTreeMap<(i64, i64), Vec<i64>>> {
    let layer = s.layer::<MeshLayer>().expect("meshes");
    let id =
        d.created.iter().filter(|i| i.kind() == EntityKind::Mesh).find(|i| layer.get(**i).is_some_and(|e| e.selection.contains(&vol)))?;
    let co = layer.get(*id)?.mesh().coords();
    let q = |t: f64| (t * 1e6).round() as i64;
    let mut cols: BTreeMap<(i64, i64), Vec<i64>> = BTreeMap::new();
    for i in (0..co.len()).filter(|i| co.x[*i] < 1.0 + 1e-9 && co.y[*i] < 1.0 + 1e-9) {
        cols.entry((q(co.x[i]), q(co.y[i]))).or_default().push(q(co.z[i]));
    }
    for z in cols.values_mut() {
        z.sort_unstable();
        z.dedup();
    }
    Some(cols)
}

/// The twin control of `a_levelled_run_reads_the_heights_of_all_the_columns_of_its_targets`: the cut of `V3` at
/// `z = 0.4` changes the layer heights of `V1` (which does not touch `V3`) with the option on and leaves them
/// alone with the option off; and a run of `V1` alone does not change, option on (its closure stops at the
/// targets). So the heights are read through the vertical edges `V1` shares with the other target.
#[test]
fn the_heights_of_a_neighbour_target_reach_a_piece_only_with_the_option() {
    let mut changed = BTreeMap::new();
    for level in [true, false] {
        let (s, setup, cut) = lattice_with_option(level);
        let (s, x, px) = pair_from(s, &setup, &[cut]);
        let reg = registry(&s);
        for targets in [vec![v(1), v(2)], vec![v(1)]] {
            let rec = record(&reg, &run(&targets));
            let ((sx, dx), (spx, dpx)) = (run_at(&x, &rec).expect("X"), run_at(&px, &rec).expect("PX"));
            let (a, b) = (heights_of(&sx, &dx, v(1)).expect("V1 meshed"), heights_of(&spx, &dpx, v(1)).expect("V1 meshed"));
            assert!(!a.is_empty(), "V1 has vertices");
            changed.insert((level, targets.len()), a != b);
        }
    }
    assert!(changed[&(true, 2)], "option on, V1 and V2: the heights of V1 change");
    assert!(!changed[&(false, 2)], "option off: V1 is unchanged by the cut of V3");
    assert!(!changed[&(true, 1)], "option on, V1 alone: the closure stops at the targets");
}

/// The narrowing that matters for the option: the rows of the run of `V1` and `V2` cut down to the closure of
/// `V1` (the vertices, edges and faces of the other target, which carry the heights it passes to `V1`, forgotten).
/// The cut of `V3` is then outside the declared uses and the run means something else. The twin control above shows
/// that `V1` itself moves only with the option on; `V2` moves with either, so this verdict alone does not isolate
/// the option, and the two tests together do.
#[test]
fn narrowed_forget_the_closure_of_a_neighbour_target_in_a_levelled_run() {
    let (s, setup, cut) = levelled_lattice();
    let own = closure(&state(&s), &[v(1)]);
    let (s, x, px) = pair_from(s, &setup, &[cut]);
    let (reg, c) = (registry(&s), run(&[v(1), v(2)]));
    let rec = record(&reg, &c);
    match judge(&*full(&reg, &rec), &rec, &x, &px, Footprint::Cobound) {
        Verdict::Inside(_) => {}
        other => panic!("the full declaration must put the cut inside the uses: {other:?}"),
    }
    let narrow = narrowed(&reg, &rec, move |_, u| {
        for name in [names::MODEL, names::INTENT, names::MESHES] {
            if let Some(l) = u.layers.get_mut(name) {
                l.ids.retain(|i| own.contains(i));
            }
        }
    });
    match judge(&*narrow, &rec, &x, &px, Footprint::Cobound) {
        Verdict::Violation(which, why) => assert_eq!(which, "content", "{why}"),
        other => panic!("the narrowed declaration was not caught: {other:?}"),
    }
}

/// With `V2` a target too, the cut of `V3` puts a vertex at `0.4` on `V2`'s far column, and the closure carries
/// the height to `V1` through the vertical edges the two share: `V1` gains a layer boundary, so `P` is inside the
/// uses of the run (the closure of the targets holds those vertices and edges). The narrowed declaration that
/// drops the model rows (the vertices and edges carry the heights) the intent rows and the mesh entries of the star is caught.
#[test]
fn a_levelled_run_reads_the_heights_of_all_the_columns_of_its_targets() {
    let (s, setup, cut) = levelled_lattice();
    directed_from(
        s,
        &setup,
        &[cut],
        &run(&[v(1), v(2)]),
        Footprint::Cobound,
        |_, u| {
            for name in [names::MODEL, names::INTENT, names::MESHES] {
                if let Some(l) = u.layers.get_mut(name) {
                    l.ids.clear();
                }
            }
        },
        "content",
    );
}

/// The narrowing that the design (12.6) names, `narrowed_drop_the_vertex_rows_of_a_levelled_run`, cannot be a
/// catch: the cut of `V3` that moves a vertex of `V2`'s far column also splits the edges and changes the faces and
/// volumes around it, and `run_uses` declares those rows for reasons that have nothing to do with the option (the
/// closure of the targets). So the cut stays inside the narrowed declaration, and it does so identically with
/// the option on and off. This test states exactly that: the rows the option reads are rows the declaration holds
/// already, with the vertex rows or without them, so `mesh.run` needs no wider declaration (12.6; F20 item 5).
/// The case that does isolate the option's reach is the twin control
/// `the_heights_of_a_neighbour_target_reach_a_piece_only_with_the_option`.
#[test]
fn the_option_reads_no_row_that_the_declaration_of_mesh_run_lacks_without_the_vertex_rows() {
    let mut meeting = Vec::new();
    for level in [true, false] {
        let (s, setup, cut) = lattice_with_option(level);
        let (s, x, px) = pair_from(s, &setup, &[cut]);
        let (reg, c) = (registry(&s), run(&[v(1), v(2)]));
        let rec = record(&reg, &c);
        let narrow = narrowed(&reg, &rec, |_, u| {
            if let Some(l) = u.layers.get_mut(names::MODEL) {
                l.ids.retain(|i| i.kind() != EntityKind::TopoVertex);
            }
        });
        for (name, reads) in [("full", full(&reg, &rec)), ("narrowed", narrow)] {
            match judge(&*reads, &rec, &x, &px, Footprint::Cobound) {
                Verdict::Inside(why) => meeting.push((level, name, why.replace("TopoVertex", "V"))),
                other => panic!("option {level}, {name}: the cut must stay inside the uses, got {other:?}"),
            }
        }
    }
    // The rows met by the narrowed declaration are the same with the option on and off.
    let met = |level: bool| meeting.iter().find(|(l, n, _)| *l == level && *n == "narrowed").map(|(_, _, w)| w.clone());
    assert_eq!(met(true), met(false), "the option adds nothing to what the narrowed declaration meets");
}

// ------------------------------------------------------------------ the model ops (OPS2)

/// The body of `TopoVolume#n` in the lattice.
fn body_n(n: u64) -> EntityId {
    body_of(&state(&lattice()), v(n)).expect("body")
}

fn webcut(n: u64) -> Step {
    step("model.webcut_plane", json!({"targets": ids(&[body_n(n)]), "plane": {"origin": [2.5, 0.0, 0.0], "normal": [1.0, 0.0, 0.0]}}))
}

fn delete_body(n: u64) -> Step {
    step("model.delete", json!({"bodies": ids(&[body_n(n)])}))
}

/// Narrowing 7: no coboundary. A brick merged onto a face of the target gives the faces a new
/// user. With the model layer's hook (a cell whose coboundary changed is changed) the merge
/// meets the declared rows of the target's faces. A hook that sees only boundary rows does not,
/// and the uses of the op differ at PX while P meets none of them at X: self-certifying.
#[test]
fn narrowed_drop_the_coboundary_of_the_model_rewrites() {
    let setup = [step("model.create_brick", json!({"x": 1.0, "y": 1.0, "z": 1.0, "center": [3.5, 2.5, 0.5]}))];
    for c in [webcut(9), delete_body(9)] {
        let (s, x, px) = pair(&setup, &[step("model.merge", json!({}))]);
        let (reg, rec) = (registry(&s), record(&registry(&s), &c));
        assert!(matches!(judge(&*full(&reg, &rec), &rec, &x, &px, Footprint::Cobound), Verdict::Inside(_)), "{}", c.op);
        match judge(&*full(&reg, &rec), &rec, &x, &px, Footprint::Own) {
            Verdict::Violation(which, _) => assert_eq!(which, "self-certifying", "{}", c.op),
            other => panic!("{}: {other:?}", c.op),
        }
    }
}

/// Narrowing 8: no intent rows. The retirement of the cut volume rewrites its intent row (the
/// size is carried to the pieces or dropped): a size that B set on the target is overwritten.
#[test]
fn narrowed_drop_the_intent_rows_the_reactions_rewrite() {
    // A cut carries the size to its pieces (the intent layer is touched at PX only: "delta");
    // a deletion drops the row, which is a touch of the layer at PX only as well.
    for (c, expect) in [(webcut(9), "delta"), (delete_body(9), "delta")] {
        directed(
            &[],
            &[size(&[v(9)], 0.3)],
            &c,
            Footprint::Cobound,
            |_, u| {
                u.layers.remove(names::INTENT);
            },
            expect,
        );
    }
}

/// Narrowing 9: no mesh rows. A volume that B meshed makes `guard_volumes` refuse the cut.
#[test]
fn narrowed_drop_the_mesh_rows_the_guards_read() {
    directed(
        &[size(&[v(9)], 0.5)],
        &[run(&[v(9)])],
        &webcut(9),
        Footprint::Cobound,
        |_, u| {
            u.layers.remove(names::MESHES);
        },
        "outcome",
    );
}

/// Narrowing 10: no model rows at all (the global row stays). A brick merged onto the target
/// gives it a neighbour the declaration no longer names: C rewrites rows that P changed.
#[test]
fn narrowed_drop_the_model_rows_of_a_cut() {
    let setup = [step("model.create_brick", json!({"x": 1.0, "y": 1.0, "z": 1.0, "center": [3.5, 2.5, 0.5]}))];
    for (c, expect) in [(webcut(9), "overwrote"), (delete_body(9), "delta")] {
        directed(
            &setup,
            &[step("model.merge", json!({}))],
            &c,
            Footprint::Cobound,
            |_, u| {
                if let Some(l) = u.layers.get_mut(names::MODEL) {
                    l.ids.clear();
                }
            },
            expect,
        );
    }
}

/// A creation reads no row: whatever B did, `model.create_brick` means the same.
#[test]
fn a_creation_agrees_after_any_perturbation() {
    let c = step("model.create_brick", json!({"x": 1.0, "y": 1.0, "z": 1.0, "center": [9.5, 9.5, 0.5]}));
    for p in [vec![webcut(5)], vec![delete_body(1)], vec![size(&[v(1)], 0.3), run(&[v(1)])]] {
        let (s, x, px) = pair(&[size(&[v(1)], 0.5)], &p);
        let (reg, rec) = (registry(&s), record(&registry(&s), &c));
        match judge(&*full(&reg, &rec), &rec, &x, &px, Footprint::Cobound) {
            Verdict::Agrees { ok: true } => {}
            other => panic!("{p:?}: {other:?}"),
        }
    }
}

// ------------------------------------------------------------------ random states and perturbations

pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub(crate) fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn pick<T: Copy>(&mut self, xs: &[T]) -> T {
        xs[self.below(xs.len())]
    }
}

fn distinct_pair(rng: &mut Rng, xs: &[EntityId]) -> (EntityId, EntityId) {
    let a = rng.pick(xs);
    let rest: Vec<EntityId> = xs.iter().copied().filter(|x| *x != a).collect();
    (a, if rest.is_empty() { a } else { rng.pick(&rest) })
}

fn some_volumes(rng: &mut Rng, s: &State, max: usize) -> Vec<EntityId> {
    let all = volumes(s);
    if all.is_empty() {
        return vec![v(1)];
    }
    let n = 1 + rng.below(max);
    let mut out: Vec<EntityId> = (0..n).map(|_| all[rng.below(all.len())]).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// A random op of the everyday set (the mesh and intent ops, and with `model` the model
/// perturbations: a far brick, a brick next to the lattice merged onto it, a deleted body, and
/// counters bumped by a brick made and deleted).
pub(crate) fn random_steps(rng: &mut Rng, s: &State, model: bool) -> Vec<Step> {
    let h = [0.5, 0.25, 0.4, 0.34];
    match rng.below(if model { 16 } else { 12 }) {
        0..=2 => {
            let mut p = json!({"targets": ids(&some_volumes(rng, s, 2)), "size": rng.pick(&h)});
            if rng.below(3) == 0 {
                p["firmness"] = json!(rng.pick(&["soft", "hard"]));
            }
            vec![step("mesh.size", p)]
        }
        3 => {
            let vols = some_volumes(rng, s, 1);
            let t = if rng.below(2) == 0 { vols[0] } else { rng.pick(&edges_of_volume(s, vols[0])) };
            vec![step("mesh.intervals", json!({"targets": ids(&[t]), "count": 2 + rng.below(3), "firmness": rng.pick(&["soft", "hard"])}))]
        }
        4 => vec![step("mesh.scheme", json!({"targets": ids(&some_volumes(rng, s, 2)), "scheme": "map"}))],
        5 => vec![step("mesh.default_size", json!({"size": rng.pick(&h)}))],
        6 => vec![step("mesh.budget", json!({"max_cells": rng.pick(&[100_000u64, 5_000_000, 1])}))],
        7..=8 => vec![run(&some_volumes(rng, s, 2))],
        9 => vec![step("mesh.delete", json!({"targets": ids(&some_volumes(rng, s, 1))}))],
        10 => {
            let vols = some_volumes(rng, s, 1);
            let e = edges_of_volume(s, vols[0]);
            let (a, b) = distinct_pair(rng, &e);
            vec![step("mesh.interval_relation", json!({"a": ids(&[a]), "b": ids(&[b])}))]
        }
        11 => vec![step("mesh.auto", json!({"targets": ids(&some_volumes(rng, s, 2))}))],
        12 => {
            let k = 10 + rng.below(5) as i64;
            vec![step("model.create_brick", json!({"x": 1.0, "y": 1.0, "z": 1.0, "center": [k as f64 + 0.5, 0.5, 0.5]}))]
        }
        13 => {
            // A brick on the +x side of a lattice volume, merged onto it.
            vec![
                step("model.create_brick", json!({"x": 1.0, "y": 1.0, "z": 1.0, "center": [3.5, rng.below(3) as f64 + 0.5, 0.5]})),
                step("model.merge", json!({})),
            ]
        }
        14 => {
            let all = volumes(s);
            let body = body_of(s, all[rng.below(all.len().max(1)).min(all.len().saturating_sub(1))]);
            body.map(|b| vec![step("model.delete", json!({"bodies": ids(&[b])}))]).unwrap_or_default()
        }
        _ => vec![
            step("model.create_brick", json!({"x": 1.0, "y": 1.0, "z": 1.0, "center": [20.5, 0.5, 0.5]})),
            step("mesh.size", json!({"targets": ids(&[v(1)]), "size": 0.5})),
        ],
    }
}

/// The ops under test, with random params at `s`.
fn random_c(rng: &mut Rng, s: &State, which: usize) -> Step {
    let h = [0.5, 0.25, 0.4];
    match which {
        0 => size(&some_volumes(rng, s, 2), rng.pick(&h)),
        1 => {
            let vols = some_volumes(rng, s, 1);
            let t = if rng.below(2) == 0 { vols[0] } else { rng.pick(&edges_of_volume(s, vols[0])) };
            step("mesh.intervals", json!({"targets": ids(&[t]), "count": 2 + rng.below(3)}))
        }
        2 => step("mesh.scheme", json!({"targets": ids(&some_volumes(rng, s, 2)), "scheme": "map"})),
        3 => {
            let vols = some_volumes(rng, s, 1);
            let e = edges_of_volume(s, vols[0]);
            let (a, b) = distinct_pair(rng, &e);
            step("mesh.interval_relation", json!({"a": ids(&[a]), "b": ids(&[b])}))
        }
        4 => step("mesh.default_size", json!({"size": rng.pick(&h)})),
        5 => step("mesh.budget", json!({"max_cells": 1_000_000u64})),
        6 => run(&some_volumes(rng, s, 2)),
        7 => step("mesh.auto", json!({"targets": ids(&some_volumes(rng, s, 2))})),
        8 => {
            let t = some_volumes(rng, s, 2);
            let a: Vec<Value> = t.iter().map(|x| json!({"target": x.to_string(), "scheme": "map"})).collect();
            step("mesh.auto", json!({"assignments": a}))
        }
        9 => step("mesh.delete", json!({"targets": ids(&some_volumes(rng, s, 1))})),
        10 => {
            let k = 30 + rng.below(4) as i64;
            step("model.create_brick", json!({"x": 1.0, "y": 1.0, "z": 1.0, "center": [k as f64 + 0.5, 0.5, 0.5]}))
        }
        11 => {
            let body = random_body(rng, s);
            let at = [0.5, 1.5, 2.5][rng.below(3)];
            let (origin, normal) = if rng.below(2) == 0 { ([at, 0.0, 0.0], [1.0, 0.0, 0.0]) } else { ([0.0, at, 0.0], [0.0, 1.0, 0.0]) };
            let mut p = json!({"targets": ids(&[body]), "plane": {"origin": origin, "normal": normal}});
            if rng.below(3) == 0 {
                p["keep"] = json!(rng.pick(&["positive", "negative"]));
            }
            step("model.webcut_plane", p)
        }
        12 => step("model.move", json!({"entities": ids(&[random_body(rng, s)]), "delta": [0.25, 0.0, 0.0]})),
        _ => step("model.delete", json!({"bodies": ids(&[random_body(rng, s)])})),
    }
}

/// A body of the state (the first brick when there is none: the op then fails the same way at
/// both states).
fn random_body(rng: &mut Rng, s: &State) -> EntityId {
    let bodies = view(s).cells(Dim::Body).to_vec();
    if bodies.is_empty() { EntityId::new(EntityKind::TopoBody, 1).expect("id") } else { rng.pick(&bodies) }
}

const OPS: [&str; 14] = [
    "mesh.size",
    "mesh.intervals",
    "mesh.scheme",
    "mesh.interval_relation",
    "mesh.default_size",
    "mesh.budget",
    "mesh.run",
    "mesh.auto (targets)",
    "mesh.auto (assignments)",
    "mesh.delete",
    "model.create_brick",
    "model.webcut_plane",
    "model.move",
    "model.delete",
];

/// Random states, random perturbations, counters bumped: no op of the table violates the
/// guarantee, and the test is not vacuous (it reaches both the inside and the outside of every
/// declaration, and C succeeds at both states in some cases).
#[test]
fn every_declared_op_means_the_same_after_a_perturbation_outside_its_uses() {
    // `SM_CONF_SEED` (a number) moves every case to other random states, and `SM_CONF_CASES` runs more
    // of them: the default is the fixed set CI runs; a declaration that is narrowed is tried on others.
    let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(d);
    let (seed, cases) = (env("SM_CONF_SEED", 0x5eed_0000), env("SM_CONF_CASES", 60) as usize);
    let mut stats = vec![(0usize, 0usize, 0usize); OPS.len()]; // (inside, agrees and ok, agrees and refused)
    for (which, name) in OPS.iter().enumerate() {
        for case in 0..cases {
            let mut rng = Rng(seed + (which * 1000 + case) as u64);
            let mut s = lattice();
            for _ in 0..rng.below(5) {
                let st = state(&s);
                for t in random_steps(&mut rng, &st, false) {
                    let _ = apply(&mut s, &t);
                }
            }
            // A delete needs a mesh: mesh a volume first, and delete that one.
            let doomed = some_volumes(&mut rng, &state(&s), 1);
            if *name == "mesh.delete" {
                let _ = apply(&mut s, &run(&doomed));
            }
            // A move needs a body no neighbour shares a face with: a far brick.
            if *name == "model.move" {
                let k = 40 + rng.below(4);
                let _ =
                    apply(&mut s, &step("model.create_brick", json!({"x": 1.0, "y": 1.0, "z": 1.0, "center": [k as f64 + 0.5, 0.5, 0.5]})));
            }
            let x = probe(&s);
            let c = if *name == "mesh.delete" {
                step("mesh.delete", json!({"targets": ids(&doomed)}))
            } else if *name == "model.move" {
                let last = view(&x.state).cells(Dim::Body).last().copied().expect("a body");
                step("model.move", json!({"entities": ids(&[last]), "delta": [0.25, 0.0, 0.0]}))
            } else {
                random_c(&mut rng, &x.state, which)
            };
            let mut applied = Vec::new();
            // Half the time the perturbation aims at what C uses: a hard count on an edge of C's
            // volume (a relation reads those rows), a run of a face neighbour (a delete reads the
            // link partners).
            if rng.below(2) == 0 {
                let aimed = match (which, c.params["a"].as_array()) {
                    (3, Some(a)) => a
                        .first()
                        .and_then(Value::as_str)
                        .map(|e| step("mesh.intervals", json!({"targets": [e], "count": 5, "firmness": "hard"}))),
                    (9, _) => Some(run(&[v(1 + doomed[0].serial() % 9)])),
                    // A size on a volume of the body: the intent row the reactions rewrite.
                    (11..=13, _) => c.params["targets"]
                        .as_array()
                        .or_else(|| c.params["entities"].as_array())
                        .or_else(|| c.params["bodies"].as_array())
                        .and_then(|b| b.first())
                        .and_then(Value::as_str)
                        .and_then(|b| b.parse::<EntityId>().ok())
                        .and_then(|b| view(&x.state).boundary(b).iter().map(|i| i.cell).find(|c| c.kind() == EntityKind::TopoVolume))
                        .map(|vol| size(&[vol], 0.3)),
                    _ => None,
                };
                if let Some(t) = aimed.filter(|t| apply(&mut s, t).is_ok()) {
                    applied.push(t.op.clone());
                }
            }
            for _ in 0..1 + rng.below(2) {
                let st = state(&s);
                for t in random_steps(&mut rng, &st, true) {
                    if apply(&mut s, &t).is_ok() {
                        applied.push(t.op.clone());
                    }
                }
            }
            let px = probe(&s);
            let reg = registry(&s);
            let rec = record(&reg, &c);
            if matches!(reg.uses_of(&rec, &x.state), Uses::Everything) {
                panic!("{name}: the declaration is Everything, the test would pass trivially");
            }
            match judge(&*full(&reg, &rec), &rec, &x, &px, Footprint::Cobound) {
                Verdict::Inside(_) => stats[which].0 += 1,
                Verdict::Agrees { ok: true } => stats[which].1 += 1,
                Verdict::Agrees { ok: false } => stats[which].2 += 1,
                Verdict::Violation(which_check, why) => {
                    panic!("{name} case {case}: {which_check}\n  C = {} {}\n  P = {applied:?}\n  {why}", c.op, c.params)
                }
            }
        }
    }
    for (name, (inside, ok, refused)) in OPS.iter().zip(&stats) {
        eprintln!("{name:26} inside {inside:3}  agrees (ok) {ok:3}  agrees (refused) {refused:3}");
    }
    for (name, (inside, ok, _)) in OPS.iter().zip(&stats) {
        assert!(*ok >= 3, "{name}: the test saw C succeed at both states only {ok} times");
        // A creation reads no row, only the model's global rows: nothing lands inside it.
        if *name != "model.create_brick" {
            assert!(*inside >= 1, "{name}: no perturbation ever landed inside the declared uses");
        }
    }
}

/// Hash of a mesh's connectivity without any allocated id (mesh id, entity ids): two meshes that
/// differ only by the serials they were given hash alike.
fn shape_hash(m: &dyn MeshRead) -> u64 {
    use sm_mesh_api::{CellIx, FaceIx};
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut put = |x: u64| h = (h ^ x).wrapping_mul(0x0100_0000_01b3).rotate_left(7);
    let nv = m.count(MeshEntityKind::Vertex);
    let (nf, nc) = (m.count(MeshEntityKind::Face), m.count(MeshEntityKind::Cell));
    for n in [nv, nf, nc] {
        put(n as u64);
    }
    for f in 0..nf {
        let fi = FaceIx::new(f);
        put(u64::from(m.face_left(fi).0));
        put(m.face_right(fi).map_or(u64::MAX, |c| u64::from(c.0)));
        put(u64::from(m.face_kind(fi).code()));
        for v in m.face_vertices(fi) {
            put(u64::from(v.0));
        }
    }
    for c in 0..nc {
        let ci = CellIx::new(c);
        put(u64::from(m.cell_shape(ci).code()));
        put(u64::from(m.cell_active(ci)));
        for v in m.cell_corners(ci).unwrap_or(&[]) {
            put(u64::from(v.0));
        }
    }
    h
}

// ------------------------------------------------------------------ a state with a set copy (W6-10)

/// The cylinder stack of nested_caps.rs along z: a wide brick `B`, a cylinder `S` on it and a wide
/// brick `C` on that, imprinted and merged, sized, with `mesh.auto(strategy: "prism")` run in the
/// setup. The top of `B` and the bottom of `C` are cut in two faces by the footprint of `S`, so `B`
/// and `C` get a sweep with a set copy (one cap a finer partition of the other). Returns the server
/// and the volumes `(B, S, C)` by height.
fn stack() -> (Server, [EntityId; 3]) {
    let text = "model.create_brick(x: 3.0, y: 3.0, z: 1.0, center: [0.0, 0.0, -1.0])\n\
                model.create_cylinder(height: 1.0, radius: 0.5)\n\
                model.create_brick(x: 3.0, y: 3.0, z: 1.0, center: [0.0, 0.0, 1.0])\n\
                model.imprint(bodies: all bodies)\nmodel.merge()\n\
                mesh.size(targets: all volumes, size: 0.5)\n\
                mesh.auto(strategy: \"prism\")\n";
    let mut s = server();
    s.call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() }).unwrap_or_else(|e| panic!("stack: {e}"));
    let st = state(&s);
    let t = view(&st);
    let mut by_z: Vec<(f64, EntityId)> = volumes(&st)
        .into_iter()
        .map(|vol| {
            let z = closure(&st, &[vol])
                .into_iter()
                .filter(|c| c.kind() == EntityKind::TopoVertex)
                .filter_map(|c| sm_scheme_api::geom::vertex_point(t, c).ok())
                .map(|p| p.z)
                .sum::<f64>();
            (z, vol)
        })
        .collect();
    by_z.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(by_z.len(), 3, "three volumes");
    (s, [by_z[0].1, by_z[1].1, by_z[2].1])
}

fn cut_body_of(s: &Server, vol: EntityId) -> Step {
    let body = body_of(&state(s), vol).expect("body");
    step("model.webcut_plane", json!({"targets": ids(&[body]), "plane": {"origin": [0.7, 0.0, 0.0], "normal": [1.0, 0.0, 0.0]}}))
}

/// What the run of `c` gives at a probe: the meshes it makes, or the refusal.
fn run_result(p: &Probe, c: &Step, reg: &Registry) -> Result<Vec<String>, String> {
    run_at(p, &record(reg, c)).map(|(st, d)| mesh_summary(&st, &d))
}

/// The declaration of a run of `b` cut back to what the plan of `b` reads: the star of its closure,
/// the declaration before W6-10 widened it by the stack.
fn star_only(reg: &Arc<Registry>, rec: &OpRecord, b: EntityId) -> Box<dyn Fn(&State) -> Uses> {
    narrowed(reg, rec, move |st, u| {
        let t = view(st);
        let mut keep = closure(st, &[b]);
        let mut work: Vec<EntityId> = keep.iter().copied().collect();
        while let Some(c) = work.pop() {
            for inc in t.coboundary(c) {
                if t.dim_of(inc.cell).is_some_and(|d| d <= Dim::Volume) && keep.insert(inc.cell) {
                    work.push(inc.cell);
                }
            }
        }
        for l in u.layers.values_mut() {
            l.ids.retain(|i| keep.contains(i));
        }
    })
}

/// The run of the nested volume `B` of the cylinder stack (prism assigned in the setup) succeeds and
/// holds a set copy: its sweep has two source faces and one target face.
#[test]
fn the_run_of_a_nested_volume_succeeds_and_its_plan_holds_a_set_copy() {
    let (s, [b, ..]) = stack();
    let st = state(&s);
    let sweep = st.layer::<IntentLayer>().expect("intent").intent().entities.get(&b).and_then(|e| e.scheme.clone()).expect("a scheme on B");
    assert_eq!(sweep.name.as_str(), "sweep");
    let n = |k: &str| sweep.params.0[k].as_array().map_or(0, Vec::len);
    assert_eq!((n("source"), n("target")), (2, 1), "nested caps: {:?}", sweep.params);
    let r = run_result(&probe(&s), &run(&[b]), &registry(&s)).expect("the run of B");
    assert_eq!(r.len(), 1, "{r:?}");
}

/// Far perturbations of the stack against `mesh.run` of the nested volume `B` (a set copy in its
/// plan): a size on `C`, a cut of `C`, the deletion of `C` and an interval count on an edge only `C`
/// has. The stack declaration puts every one inside the uses of the run; the declaration cut back to
/// the star of `B` (no stack) puts them outside and the run of `B` is then judged by running it at
/// both states: it gives the same mesh every time. The widening is conservative (the plan of a run
/// reads the faces of its targets; the stored sweep names its source and target faces), and the
/// premise of F18 item 6 (a set copy makes the run read farther) does not hold for a run of one
/// volume; see two-writers.md section 3.
#[test]
fn far_perturbations_of_a_stack_never_change_the_run_of_a_nested_volume() {
    let (s0, [b, mid, c]) = stack();
    let (reg, st0) = (registry(&s0), state(&s0));
    let rec = record(&reg, &run(&[b]));
    let near = closure(&st0, &[b, mid]);
    let far_edge =
        closure(&st0, &[c]).into_iter().find(|i| i.kind() == EntityKind::TopoEdge && !near.contains(i)).expect("an edge only C has");
    let body_c = body_of(&st0, c).expect("body");
    let perturbations = [
        ("a size on C", size(&[c], 0.3)),
        ("a cut of C", cut_body_of(&s0, c)),
        ("the deletion of C", step("model.delete", json!({"bodies": ids(&[body_c])}))),
        ("intervals on an edge of C", step("mesh.intervals", json!({"targets": ids(&[far_edge]), "count": 7}))),
    ];
    for (name, p) in perturbations {
        let (_, x, px) = pair_from(stack().0, &[], std::slice::from_ref(&p));
        assert!(
            matches!(judge(&*full(&reg, &rec), &rec, &x, &px, Footprint::Cobound), Verdict::Inside(_)),
            "{name}: inside the stack's uses"
        );
        match judge(&*star_only(&reg, &rec, b), &rec, &x, &px, Footprint::Cobound) {
            Verdict::Agrees { ok: true } => {}
            other => panic!("{name}: the run of B at X and PX: {other:?}"),
        }
        let (rx, rpx) = (run_result(&x, &run(&[b]), &reg), run_result(&px, &run(&[b]), &reg));
        assert!(rx.is_ok() && rx == rpx, "{name}: {rx:?} / {rpx:?}");
    }
}

/// A perturbation that does change the run of a nested volume is a neighbour's mesh: `mesh.run` of
/// the middle volume `S` first makes the run of `B` refuse (they share a meshed face). A declaration
/// without the mesh entries does not meet it, and the test sees the lost update through the
/// result of the run (succeeds at X, refused at PX), in a state whose plan holds a set copy.
#[test]
fn a_declaration_without_the_neighbour_of_a_set_copy_volume_is_caught_by_the_run() {
    let (s0, [b, mid, _]) = stack();
    let reg = registry(&s0);
    let rec = record(&reg, &run(&[b]));
    let (_, x, px) = pair_from(stack().0, &[], &[run(&[mid])]);
    assert!(matches!(judge(&*full(&reg, &rec), &rec, &x, &px, Footprint::Cobound), Verdict::Inside(_)));
    let narrow = narrowed(&reg, &rec, |_, u| {
        u.layers.remove(names::MESHES);
    });
    match judge(&*narrow, &rec, &x, &px, Footprint::Cobound) {
        Verdict::Violation(which, why) => assert_eq!(which, "outcome", "{why}"),
        other => panic!("the narrowed declaration was not caught: {other:?}"),
    }
}

/// A lattice volume has no nested pair, so the run keeps its narrow uses: a webcut far away is
/// outside the uses of `mesh.size` and `mesh.run` on Volume 1 (before W6-10 it met the vertex rows
/// of the neighbours' closures: V9 against `mesh.run` of V1, and V3, V6 as well).
#[test]
fn a_webcut_far_away_is_outside_the_uses_of_size_and_run_on_volume_1() {
    for n in [3u64, 6, 9] {
        let cx = ((n - 1) % 3) as f64 + 0.5;
        let wc = step(
            "model.webcut_plane",
            json!({"targets": ids(&[body_n(n)]), "plane": {"origin": [cx, 0.0, 0.0], "normal": [1.0, 0.0, 0.0]}}),
        );
        for c in [size(&[v(1)], 0.5), run(&[v(1)])] {
            let (s, x, px) = pair(&[], std::slice::from_ref(&wc));
            let (reg, rec) = (registry(&s), record(&registry(&s), &c));
            match judge(&*full(&reg, &rec), &rec, &x, &px, Footprint::Cobound) {
                Verdict::Agrees { ok: true } => {}
                other => panic!("a webcut of V{n} against {} of V1: {other:?}", c.op),
            }
        }
    }
}
