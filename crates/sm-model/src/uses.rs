//! What the model ops read or overwrite: their [`TypedOp::reads`](sm_op_api::TypedOp::reads)
//! declarations (two-writers design, sections 2.1 and 2.2, task OPS2).
//!
//! # Footprints
//! * `closure(ids)`: the cells in the boundary of `ids`, down to the vertices.
//! * `star(K)`: `K` and every cell of rank at most volume whose closure meets `K`.
//!
//! # Creation ops
//! `model.create_*` read no existing row. They read the model's global rows (the linear
//! tolerance refuses a size at or below it) and allocate ids, which are counters.
//!
//! # Rewriting ops (the transforms and `model.delete`; `sm-boolean` has the same for the webcuts)
//! With `K` the closure of the targets:
//! * `model`: the star of `K` (the rewrite splits or moves cells of `K` and rewrites the rows of
//!   everything attached to them, such as the neighbour whose face is split), the shape handles
//!   the cells of `K` name (a transform refuses a handle that a cell outside `K` also uses), the
//!   colors and boundary rows of the cells of `K`, and the global rows. A cell whose coboundary
//!   changed counts as changed (the model layer's hook), so naming `K` also names who is
//!   attached to it (self-certifying).
//! * `intent`, `meshes`, `fem`: the rows about `K`, which the reactions of
//!   `on_succession` / `on_retired` rewrite, the entries whose selection meets `K` (the guards
//!   of `guard_volumes` and the transforms read them), and, for the intent, the global rows (a
//!   group, a transform or a relation that names a retired id is rewritten, and the layer
//!   reports those as a global row).
//!
//! `reads` sees the state and the params, not the services.

use std::collections::BTreeSet;

use sm_core::{EntityId, EntityKind};
use sm_layer_api::{MeshLayer, ModelLayer};
use sm_op_api::{State, UseSet, Uses, names};
use sm_topo_api::{Carrier, TopologyView};

/// The `fem` layer's name (`sm_fem::FEM_LAYER`; sm-model does not depend on sm-fem).
const FEM: &str = "fem";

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
    use sm_topo_api::Dim;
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

/// The shape handles the carriers of `cells` name.
fn handles(view: &dyn TopologyView, cells: &BTreeSet<EntityId>) -> BTreeSet<EntityId> {
    let mut out = BTreeSet::new();
    for &c in cells {
        match view.carrier(c) {
            Carrier::Curve(x) => {
                out.insert(x.curve);
            }
            Carrier::Surface(x) => {
                out.insert(x.surface);
            }
            Carrier::Csg(cell) => out.extend(cell.halfspaces.iter().map(|h| h.surface)),
            _ => {}
        }
    }
    out
}

/// The uses of an op that creates cells and reads nothing that exists: the global model rows.
pub(crate) fn create_uses(state: &State) -> Uses {
    if state.layer::<ModelLayer>().is_none() {
        return Uses::Everything;
    }
    UseSet::new().global(names::MODEL).into()
}

/// The uses of an op that rewrites the cells of `targets` (volumes or bodies), and reads the
/// closure of `extra` besides (the entities a transform measures against).
pub(crate) fn rewrite_uses(state: &State, targets: &[EntityId], extra: &[EntityId]) -> Uses {
    let Some(layer) = state.layer::<ModelLayer>() else { return Uses::Everything };
    let view = layer.host();
    if targets.iter().chain(extra).any(|t| !alive(view, *t)) {
        // The op fails on it; what it names is its only use.
        return UseSet::new().live(targets.iter().chain(extra).copied()).into();
    }
    let k = closure(view, targets.iter().copied());
    let around = star(view, &k);
    let read = closure(view, extra.iter().copied());
    let model = layer.model();
    // Colors and boundary records of the cells of `k` (the rows carried through a rewrite).
    let mut named: BTreeSet<EntityId> = BTreeSet::new();
    for &c in &k {
        match c.kind() {
            EntityKind::TopoVolume => named.extend(model.volume_color(c)),
            EntityKind::TopoFace => {
                named.extend(model.face_color(c));
                if let Some(fb) = model.face_boundary(c) {
                    named.insert(fb.boundary);
                    if let sm_model_api::FaceRole::Deck { mate: Some(m), .. } = fb.role {
                        named.insert(m);
                    }
                }
            }
            _ => {}
        }
    }
    // The bodies that own the volumes of `k`: their volume lists are rewritten too.
    let owners: BTreeSet<EntityId> = k
        .iter()
        .filter(|c| c.kind() == EntityKind::TopoVolume)
        .flat_map(|&v| view.coboundary(v).iter().map(|i| i.cell))
        .filter(|c| c.kind() == EntityKind::TopoBody)
        .collect();
    let mut cells: BTreeSet<EntityId> = around.clone();
    cells.extend(owners.iter().copied());
    cells.extend(read.iter().copied());
    cells.extend(handles(view, &k));
    cells.extend(handles(view, &read));
    cells.extend(named.iter().copied());
    let mut u = UseSet::new()
        .live(targets.iter().chain(extra).copied())
        .rows(names::MODEL, cells)
        .global(names::MODEL)
        .rows(names::INTENT, k.iter().copied().chain(named.iter().copied()).chain(owners.iter().copied()))
        .global(names::INTENT)
        .rows(FEM, k.iter().copied().chain(named.iter().copied()));
    if let Some(meshes) = state.layer::<MeshLayer>() {
        let entries: Vec<EntityId> = meshes.meshes().filter(|(_, e)| e.selection.iter().any(|s| k.contains(s))).map(|(m, _)| m).collect();
        u = u.rows(names::MESHES, entries.into_iter().chain(k.iter().copied()));
    }
    u.into()
}
