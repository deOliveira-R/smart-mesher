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
//! # The `mesh.plan` query
//! The kept plan also answers the script's `mesh.plan(targets: ...)` that follows `mesh.auto`
//! (profile-w.md, P1: a second plan with the same field repeated every edge goal, 16 % of the run
//! at 8 threads). The query's key has no mesh ids (it plans, it mints nothing); the same layers
//! hash and the same targets, mode and budget make the same plan. A `polyhedron` query, which
//! plans a lowered intent, never uses it.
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
pub(crate) fn key(
    cfg: &MesherConfig,
    state: &State,
    targets: &[EntityId],
    faces: bool,
    alloc: &SerialAlloc,
    budget: u64,
) -> Result<Hash256, OpError> {
    let counters: Vec<(String, u64)> = alloc.state().map(|(k, n)| (format!("{k:?}"), n)).collect();
    let mut params = serde_json::json!({"targets": targets, "faces": faces, "alloc": counters, "budget": budget});
    add_instances(cfg, &mut params);
    state.cache_key("mesher.reuse", &[names::MODEL, names::INTENT], &params)
}

/// The volume copy mode changes the plan: it is part of every key but only when on, so the keys of
/// a run without it are what they were.
fn add_instances(cfg: &MesherConfig, params: &mut serde_json::Value) {
    if cfg.instances() != sm_scheme_api::InstanceMode::Off {
        params["instances"] = serde_json::json!([format!("{:?}", cfg.instances()), cfg.instance_field_tol()]);
    }
}

/// The key of the `mesh.plan` query of `targets` (sorted): the plan is a function of the two layers,
/// the targets, the mode and the budget only (no mesh id enters it).
pub(crate) fn plan_key(cfg: &MesherConfig, state: &State, targets: &[EntityId], faces: bool, budget: u64) -> Result<Hash256, OpError> {
    let mut params = serde_json::json!({"targets": targets, "faces": faces, "budget": budget});
    add_instances(cfg, &mut params);
    state.cache_key("mesher.reuse.plan", &[names::MODEL, names::INTENT], &params)
}

/// `mesh.plan` (targets): the plan `mesh.auto` kept for exactly this state, if any. The kept plan is
/// the plan `mesh.run` makes from the stored assignments ([`crate::auto`] rewrites it so), which is
/// the plan the query would make; the slot is not emptied, `mesh.run` still wants the mesh.
pub(crate) fn peek_plan(
    cfg: &MesherConfig,
    state: &State,
    targets: &[EntityId],
    faces: bool,
    budget: u64,
) -> Result<Option<sm_scheme_api::Plan>, OpError> {
    let Some(slot) = cfg.reuse_slot() else {
        return Ok(None);
    };
    let found = slot.peek_plan(plan_key(cfg, state, targets, faces, budget)?);
    if found.is_some() {
        crate::timing::note("mesh.plan", "serving the plan mesh.auto kept");
    }
    Ok(found)
}

/// `mesh.auto`: leave the finished scratch mesh for the `mesh.run` that follows. `state` is the
/// state after the assignments are written. Meshes above [`REUSE_MAX_CELLS`] cells are dropped.
pub(crate) fn offer(
    cfg: &MesherConfig,
    state: &State,
    targets: &[EntityId],
    faces: bool,
    alloc_before: &SerialAlloc,
    budget: u64,
    scratch: crate::auto::Scratch,
) -> Result<(), OpError> {
    let crate::auto::Scratch { plan_servable, meshed, alloc: alloc_after } = scratch;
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
    let key = key(cfg, state, targets, faces, alloc_before, budget)?;
    let plan_key = if plan_servable { Some(plan_key(cfg, state, targets, faces, budget)?) } else { None };
    slot.put(Reusable { key, plan_key, meshed, alloc: alloc_after });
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
    if !allowed || kept.key != key(cfg, state, targets, faces, alloc0, budget)? {
        crate::timing::note("mesh.run", "kept scratch mesh does not match; planning again");
        return Ok(None);
    }
    crate::timing::note("mesh.run", "reusing the scratch mesh of mesh.auto");
    slot.hit();
    Ok(Some(kept))
}
