//! Plan once: `mesh.run` reuses the scratch mesh that `mesh.auto` already made.
//!
//! `mesh.auto` plans and meshes its targets into a scratch mesh to find the schemes that work
//! (fallbacks show only at generation time), stores the winners as explicit assignments, and
//! throws the scratch mesh away. `mesh.run` then plans and meshes the same targets again.
//! Measured on the mini 3x3 (`docs/design/w6/exit-quality.md`, section 3) the second pass
//! repeated the first.
//!
//! # What is kept, and for whom
//! `mesh.auto` (the default-list strategies only) offers its scratch mesh with the plan, its
//! patch notes and the allocator state after commit, under a **key**. `mesh.run` takes the slot
//! at its start, always (so a stale mesh never stays in memory), and uses the mesh only if its
//! own key is equal.
//!
//! # The key
//! The hash ([`State::cache_key`], exact content hashes) of
//! - the `model` layer (topology, geometry, the hash quanta the entry records),
//! - the `intent` layer **after** `mesh.auto` wrote its assignments (sizing, requests, schemes,
//!   the cell budget),
//!
//! and of the call: the sorted target list, whether it is a face run, the cell budget in force
//! and the allocator counters the mesh ids are minted from. The mesher service (schemes, solver,
//! picker, size-field builders, cascade) is fixed for an engine, and the derived cache and this
//! slot belong to that engine. Any op between the two that touches the model or the intent
//! (a `mesh.size`, a `mesh.scheme`, a cut, a delete) changes a layer hash; any op that mints
//! mesh ids changes the counters; a different target list changes the key. A `mesh.run` with
//! `conform`, or of a `polyhedron` scheme, never uses a kept mesh (they change the plan after
//! the first mesh).
//!
//! # Why the mesh is the same
//! The scratch plan was made with the strategy's candidate lists as the auto policy; the plan
//! `mesh.run` would make has the stored assignments as hard intent instead. The assignments are
//! exactly the scratch plan's auto-selected rows, so the schemes, their parameters, the solved
//! intervals and the generation waves are the same, and the mesh is a function of those. The
//! tests compare the mesh hashes (and the plans) with and without reuse.

use sm_core::EntityId;
use sm_mesh_api::SerialAlloc;
use sm_op_api::{Hash256, OpError, State, names};

use crate::config::{MesherConfig, REUSE_MAX_CELLS, Reusable};

/// The key of a run of `targets` (sorted) in `state`, minting ids from `alloc`, under `budget`.
pub(crate) fn key(state: &State, targets: &[EntityId], faces: bool, alloc: &SerialAlloc, budget: u64) -> Result<Hash256, OpError> {
    let counters: Vec<(String, u64)> = alloc.state().map(|(k, n)| (format!("{k:?}"), n)).collect();
    let params = serde_json::json!({"targets": targets, "faces": faces, "alloc": counters, "budget": budget});
    state.cache_key("mesher.reuse", &[names::MODEL, names::INTENT], &params)
}

/// `mesh.auto`: leave the finished scratch mesh for the `mesh.run` that follows. `state` is the
/// state after the assignments are written. Meshes above [`REUSE_MAX_CELLS`] cells are dropped.
#[allow(clippy::too_many_arguments)]
pub(crate) fn offer(
    cfg: &MesherConfig,
    state: &State,
    targets: &[EntityId],
    faces: bool,
    alloc_before: &SerialAlloc,
    budget: u64,
    meshed: sm_scheme_api::Meshed<sm_mesh::Mesh>,
    alloc_after: SerialAlloc,
) -> Result<(), OpError> {
    let Some(slot) = cfg.reuse_slot() else {
        return Ok(());
    };
    // Whatever was kept before is stale from here on.
    drop(slot.take());
    let cells = sm_mesh_api::MeshRead::count(&meshed.finished.mesh, sm_mesh_api::MeshEntityKind::Cell);
    if cells > REUSE_MAX_CELLS {
        crate::timing::note("mesh.auto", &format!("scratch mesh of {cells} cells not kept (above {REUSE_MAX_CELLS})"));
        return Ok(());
    }
    let key = key(state, targets, faces, alloc_before, budget)?;
    slot.put(Reusable { key, meshed, alloc: alloc_after });
    Ok(())
}

/// `mesh.run`: empty the slot and return what it held if it was made for exactly this run.
/// `allowed` is false for runs that must plan for themselves (`conform`, `polyhedron`).
pub(crate) fn claim(
    cfg: &MesherConfig,
    state: &State,
    targets: &[EntityId],
    faces: bool,
    alloc0: &SerialAlloc,
    budget: u64,
    allowed: bool,
) -> Result<Option<Reusable>, OpError> {
    let Some(slot) = cfg.reuse_slot() else {
        return Ok(None);
    };
    let Some(kept) = slot.take() else {
        return Ok(None);
    };
    if !allowed || kept.key != key(state, targets, faces, alloc0, budget)? {
        crate::timing::note("mesh.run", "kept scratch mesh does not match; planning again");
        return Ok(None);
    }
    crate::timing::note("mesh.run", "reusing the scratch mesh of mesh.auto");
    slot.hit();
    Ok(Some(kept))
}
