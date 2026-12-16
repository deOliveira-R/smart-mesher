//! What the mesh and intent ops read or overwrite: their [`TypedOp::reads`] declarations
//! (two-writers design, sections 2.1 and 2.2).
//!
//! `reads` sees the state and the op's params, **not the services**: it cannot know the
//! configured cascade, the auto-size hook, the strategy registry, the copy mode or the size-field
//! builder. Every declaration therefore holds for any configuration (the widest case), and
//! branches only on what the state shows (for example a default sizing spec).
//!
//! # Footprints
//! * `closure(ids)`: the cells in the boundary of `ids`, down to the vertices.
//! * `star(K)`: `K` and every cell of rank at most volume whose closure meets `K` (its
//!   transitive coboundary).
//!
//! # What each declaration names
//! * `live`: the targets (their existence and kind are checked).
//! * `model`: the cell rows the op reads. A cell whose coboundary changed counts as changed (the
//!   model layer's hook), so naming a cell also names who is attached to it.
//! * `intent`: rows of the entities the op reads or overwrites.
//! * `meshes`: the `Mesh` ids of the entries whose selection meets the cells a guard looks at,
//!   and those cells (an entry is about its `Mesh` id and its selection, see
//!   `MeshLayer::changes`).
//!
//! No `unwrap` and no panic: a target that is not alive is only named in `live` (the op fails
//! on it), whatever else it would have read.

use std::collections::BTreeSet;

use sm_core::{EntityId, EntityKind};
use sm_layer_api::{MeshLayer, ModelLayer};
use sm_op_api::{State, UseSet, Uses, names};
use sm_topo_api::{CellFlags, Dim, TopologyView};

use crate::intent_layer::{IntentLayer, named_ids};
use crate::polyscheme::POLYHEDRON;

/// The topology and the intent of `state`; `None` (the op then declares `Everything`) when a
/// layer is not registered.
fn layers(state: &State) -> Option<(&dyn TopologyView, &IntentLayer)> {
    Some((state.layer::<ModelLayer>()?.topo(), state.layer::<IntentLayer>()?))
}

fn alive(view: &dyn TopologyView, id: EntityId) -> bool {
    view.dim_of(id).is_some() && view.is_alive(id)
}

/// `ids` and the cells of their boundaries, down to the vertices.
pub(crate) fn closure(view: &dyn TopologyView, ids: impl IntoIterator<Item = EntityId>) -> BTreeSet<EntityId> {
    let mut out = BTreeSet::new();
    let mut work: Vec<EntityId> = ids.into_iter().collect();
    while let Some(c) = work.pop() {
        if !alive(view, c) || !out.insert(c) {
            continue;
        }
        work.extend(view.boundary(c).iter().map(|i| i.cell));
    }
    out
}

/// `k` and every cell of rank at most volume that has a cell of `k` in its closure.
pub(crate) fn star(view: &dyn TopologyView, k: &BTreeSet<EntityId>) -> BTreeSet<EntityId> {
    let mut out = k.clone();
    let mut work: Vec<EntityId> = k.iter().copied().collect();
    while let Some(c) = work.pop() {
        for inc in view.coboundary(c) {
            let up = inc.cell;
            if view.dim_of(up).is_some_and(|d| d <= Dim::Volume) && out.insert(up) {
                work.push(up);
            }
        }
    }
    out
}

/// The non-degenerate edges a request on `id` reaches (see `intent_ops::edges_of`).
fn reach(view: &dyn TopologyView, id: EntityId) -> BTreeSet<EntityId> {
    if !alive(view, id) {
        return BTreeSet::new();
    }
    let edges: Vec<EntityId> = match id.kind() {
        EntityKind::TopoEdge => vec![id],
        EntityKind::TopoFace => view.face_edges(id).to_vec(),
        EntityKind::TopoVolume => view.volume_faces(id).iter().flat_map(|&f| view.face_edges(f).iter().copied()).collect(),
        _ => Vec::new(),
    };
    edges.into_iter().filter(|e| !view.flags(*e).contains(CellFlags::DEGENERATE)).collect()
}

/// A set that only names `targets` (they must exist) in `live` and in the `intent` layer.
fn dead_targets(targets: &[EntityId]) -> Uses {
    UseSet::new().live(targets.iter().copied()).rows(names::INTENT, targets.iter().copied()).into()
}

/// `mesh.size` and `mesh.intervals` (and `mesh.size {auto}`): what `resolve_latest_wins` reads
/// and writes.
///
/// With the default cascade (`Firmness`; the service cannot be seen here, so it is assumed) a
/// request on a face or volume `t` writes the request on every edge of `t` where another equally
/// firm request would beat it, and decides that by the reach of **every** entity that has an
/// interval request. So the op reads and may write:
/// * the rows of the targets and of the edges they reach (`mine`: written, possibly new rows),
/// * the rows of every edge, face and volume whose reach meets `mine` (the coboundary closure
///   of `mine`), with or without a request now, and the model rows that decide the reach of
///   those with an interval request (their closure). A far entity whose reach starts to meet
///   `mine` must change the coboundary of a cell of `mine`, which the model rows of `mine` carry
///   (self-certifying),
/// * with `auto`, the closure of the targets (the size is computed from it) and the model's
///   global rows (tolerance).
pub(crate) fn size_uses(state: &State, targets: &[EntityId], auto: bool) -> Uses {
    let Some((view, intent)) = layers(state) else { return Uses::Everything };
    if targets.iter().any(|t| !alive(view, *t)) {
        return dead_targets(targets);
    }
    let k = closure(view, targets.iter().copied());
    let mut mine: BTreeSet<EntityId> = BTreeSet::new();
    for &t in targets {
        mine.extend(reach(view, t));
    }
    // Every edge, face and volume whose reach meets `mine` is a coboundary-closure cell of
    // `mine` (model rows of `mine`, declared): its intent row is declared whether or not it
    // has a request now, so a request that appears or goes there is seen (self-certifying).
    let around = star(view, &mine);
    let near: BTreeSet<EntityId> = around
        .iter()
        .copied()
        .filter(|e| !targets.contains(e) && intent.intent().entities.get(e).is_some_and(|r| r.intervals.is_some()))
        .collect();
    let mut model = k;
    model.extend(closure(view, near.iter().copied()));
    let mut u = UseSet::new()
        .live(targets.iter().copied())
        .rows(names::INTENT, targets.iter().copied().chain(around))
        .rows(names::MODEL, model);
    if auto {
        u = u.global(names::MODEL);
    }
    u.into()
}

/// `mesh.scheme`: the rows of the targets (the firmness check reads, the choice overwrites).
pub(crate) fn scheme_uses(state: &State, targets: &[EntityId]) -> Uses {
    if state.layer::<IntentLayer>().is_none() {
        return Uses::Everything;
    }
    UseSet::new().live(targets.iter().copied()).rows(names::INTENT, targets.iter().copied()).into()
}

/// `mesh.interval_relation`: the curves are alive, and the rows about them (the row is added only
/// if no equal row is there). A relation is read by every run, so the intent layer reports its
/// change as a global row (`IntentLayer::changes`): the op writes it and so declares it.
pub(crate) fn relation_uses(state: &State, edges: &[EntityId]) -> Uses {
    if state.layer::<IntentLayer>().is_none() {
        return Uses::Everything;
    }
    UseSet::new().live(edges.iter().copied()).rows(names::INTENT, edges.iter().copied()).global(names::INTENT).into()
}

/// `mesh.default_size`: the global rows of the intent; a named function is built on the whole
/// model to validate it, so then every model row is read.
pub(crate) fn default_size_uses(state: &State, function: bool) -> Uses {
    if state.layer::<IntentLayer>().is_none() {
        return Uses::Everything;
    }
    let u = UseSet::new().global(names::INTENT);
    if function { u.all(names::MODEL).global(names::MODEL) } else { u }.into()
}

/// `mesh.budget`: the global rows of the intent.
pub(crate) fn budget_uses(state: &State) -> Uses {
    if state.layer::<IntentLayer>().is_none() {
        return Uses::Everything;
    }
    UseSet::new().global(names::INTENT).into()
}

/// The intent ids a run over `seed` reads.
///
/// * The rows of the entities of `seed` (the planner reads the rows of the volumes, faces and
///   edges of its region, `planner.rs` `sizing_constraints`; `seed` is the wide star, so this is
///   conservative), and while an entity row names an id of the set, the ids that row names
///   (scheme parameters that name faces).
/// * **Every group, transform and interval relation of the intent**, whatever they name: the
///   planner refuses the whole run when a group has a member that is not selected, a transform
///   a target outside the region, or a relation an edge outside the region (`planner.rs`
///   `Region::new`, `plan_transforms`, `sizing_constraints`), so a row anywhere decides whether
///   the run succeeds. The table of two-writers.md 2.2 names only the rows that touch the star;
///   the conformance test finds the difference.
///
/// Returns `None` when a row of the set picks the `polyhedron` scheme (the dual is built by
/// `sm-poly`, whose mixed-mesh path takes a model id from the highest serial present, see the
/// audit in the OPS1 report; such a run keeps `Everything`).
fn planned_ids(intent: &IntentLayer, seed: BTreeSet<EntityId>) -> Option<BTreeSet<EntityId>> {
    let i = intent.intent();
    let poly = |c: &sm_scheme_api::SchemeChoice| c.name.as_str() == POLYHEDRON;
    let mut set = seed;
    for g in &i.groups {
        if g.scheme.iter().chain(g.fallbacks.iter()).chain(g.conversion.iter()).any(poly) {
            return None;
        }
        named_ids(g, &mut set);
    }
    for t in &i.transforms {
        named_ids(t, &mut set);
    }
    for r in &i.intervals {
        set.extend(r.edges());
    }
    loop {
        let before = set.len();
        for (k, row) in &i.entities {
            if set.contains(k) {
                if row.scheme.iter().chain(row.fallbacks.iter()).any(poly) {
                    return None;
                }
                named_ids(row, &mut set);
            }
        }
        if set.len() == before {
            return Some(set);
        }
    }
}

/// `mesh.run` and the scratch run of `mesh.auto`'s default strategy.
///
/// The run plans and generates only `targets`, but reads, through the planner, the rows of every
/// entity of their star (a size on a neighbour reaches a shared edge) and the global rows
/// (default sizing, budget); through the guards, the meshes about the cells next to the targets
/// (`volume_guards`, `face_guards`: a meshed face neighbour, a surface mesh on a face, a face
/// meshed across an edge). With a default sizing spec set the builder may read geometry beyond
/// the targets (not established, so wide): then every model row is read.
pub(crate) fn run_uses(state: &State, targets: &[EntityId], guards: bool) -> Uses {
    let Some((view, intent)) = layers(state) else { return Uses::Everything };
    let Some(meshes) = state.layer::<MeshLayer>() else { return Uses::Everything };
    if targets.iter().any(|t| !alive(view, *t)) {
        return dead_targets(targets);
    }
    let k = closure(view, targets.iter().copied());
    let near = star(view, &k);
    let Some(planned) = planned_ids(intent, near.clone()) else { return Uses::Everything };
    let mut model = near.clone();
    model.extend(closure(view, planned.iter().copied().filter(|p| alive(view, *p))));
    let mut u = UseSet::new()
        .live(targets.iter().copied())
        .rows(names::INTENT, planned)
        .global(names::INTENT)
        .rows(names::MODEL, model)
        .global(names::MODEL);
    if intent.intent().defaults.sizing.is_some() {
        u = u.all(names::MODEL);
    }
    if guards {
        let cells: BTreeSet<EntityId> =
            near.iter().copied().filter(|c| matches!(c.kind(), EntityKind::TopoFace | EntityKind::TopoVolume)).collect();
        let entries: Vec<EntityId> =
            meshes.meshes().filter(|(_, e)| e.selection.iter().any(|s| cells.contains(s))).map(|(m, _)| m).collect();
        u = u.rows(names::MESHES, entries.into_iter().chain(cells));
    }
    u.into()
}

/// `mesh.delete`: the named meshes (or the entries about the targets) are removed, with the
/// level-map links that name them; every id of a deleted mesh is retired.
pub(crate) fn delete_uses(state: &State, meshes: Option<&[EntityId]>, targets: Option<&[EntityId]>) -> Uses {
    let Some(layer) = state.layer::<MeshLayer>() else { return Uses::Everything };
    let mut ms: BTreeSet<EntityId> = BTreeSet::new();
    let mut u = UseSet::new();
    match (meshes, targets) {
        (Some(m), None) => ms.extend(m.iter().copied()),
        (None, Some(t)) => {
            // `mesh_of`: every entry whose selection holds a target is read.
            ms.extend(layer.meshes().filter(|(_, e)| e.selection.iter().any(|s| t.contains(s))).map(|(m, _)| m));
            u = u.rows(names::MESHES, t.iter().copied());
        }
        _ => return Uses::Everything,
    }
    let mut partners: BTreeSet<EntityId> = BTreeSet::new();
    for &m in &ms {
        use sm_mesh_api::MeshCatalog;
        partners.extend(layer.maps_from(m).into_iter().map(|(c, _)| c));
        partners.extend(layer.maps_to(m).into_iter().map(|(f, _)| f));
        if let Some(e) = layer.get(m) {
            partners.extend(e.selection.iter().copied());
        }
    }
    u.live(ms.iter().copied()).rows(names::MESHES, ms.into_iter().chain(partners)).into()
}
