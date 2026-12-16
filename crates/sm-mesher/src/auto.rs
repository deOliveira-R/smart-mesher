//! Pluggable automatic scheme selection: [`AutoStrategy`], [`DefaultStrategy`], the
//! `mesh.auto` op and the `mesh.auto_strategies` query.
//!
//! `mesh.auto` runs a named strategy **once**, at apply, and stores its answer as explicit
//! assignments (`mesh.auto {strategy, assignments}`) through the canonical-record hook. Replay
//! applies the stored assignments and never calls a strategy, so changing or removing a strategy
//! cannot move the hash of a recorded timeline.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sm_core::{EntityId, EntityKind};
use sm_layer_api::{MeshLayer, ModelLayer};
use sm_mesh::MeshBuilder;
use sm_mesh_api::SerialAlloc;
use sm_op_api::{ApplyCtx, ApplyCtxScope, OpError, OpRecord, QueryCtx, RefusalKind, State, TypedOp, TypedQuery, Uses};
use sm_scheme_api::{
    Attempt, AutoPolicy, Driver, FailureKind, Firmness, MeshInput, MeshIntent, Params, Phase, Plan, Rejections, SchemeChoice, SchemeDim,
    SchemeError, SchemeName, Selection, Target, WholeFaces,
};
use sm_topo_api::{Dim, TopologyView};

use crate::config::MesherConfig;
use crate::decompose_query::{DecomposeStatus, volume_cuts};
use crate::exec::RayonExec;
use crate::intent_layer::IntentLayer;
use crate::intent_ops::{finish, live_targets, store_scheme, warn_kept};
use crate::mesh_ops::{FieldCx, SharedField, budget_of, estimate_face_cells, faces_mode, failed_in, make_driver, size_field};

/// Name of the strategy `mesh.auto` uses when none is given.
pub const DEFAULT_STRATEGY: &str = "default";

const DEFAULT_DESCRIPTION: &str = "planner scores over surface [map, ogrid, submap, pave, trimesh] \
     and volume [map, sweep, tetmesh]; list order breaks ties; failed candidates fall back \
     through the replan loop";

/// Name of the hex-only strategy: no tet candidate, `mesh.auto` fails instead of falling back.
pub const HEX_ONLY_STRATEGY: &str = "hex_only";

/// Name of the all-tet strategy: tetmesh volumes and trimesh faces, no `mesh.auto_tet` warning.
///
/// The recorded face assignments say `trimesh`, but the generated faces follow tetmesh's boundary
/// scheme (`tridelaunay`), not the surface list.
pub const TET_STRATEGY: &str = "tet";

/// Replan budget for a run over `n_targets` targets: `16 + 2 * n_targets`.
///
/// Each target that has to fall back costs one replan (the driver reports the first failed
/// job per replan), so a fixed 16 would make a 40-volume model fail.
pub const fn replan_budget(n_targets: usize) -> usize {
    16 + 2 * n_targets
}

/// One explicit scheme choice for one target, as stored in a `mesh.auto` record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SchemeAssignment {
    /// The face or volume.
    #[schemars(extend("x-entity-kind" = ["TopoVolume", "TopoFace"]))]
    pub target: EntityId,
    /// Registered scheme name.
    pub scheme: String,
    /// Scheme parameters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Params>,
    /// Set by a strategy that placed a tet mesher after passing over earlier candidates: why
    /// each was passed over. Never stored; it only feeds the `mesh.auto_tet` warning.
    #[serde(skip)]
    #[schemars(skip)]
    pub tet_reasons: Option<Vec<String>>,
    /// Set by a strategy that wants a diagnostic about this target: `(code, message)`, reported
    /// by `mesh.auto` as a warning on the target. Never stored.
    #[serde(skip)]
    #[schemars(skip)]
    pub note: Option<(&'static str, String)>,
}

impl SchemeAssignment {
    /// An assignment with no parameters.
    pub fn new(target: EntityId, scheme: &str) -> Self {
        Self { target, scheme: scheme.to_owned(), params: None, tet_reasons: None, note: None }
    }
}

/// What a strategy sees: the model, the recorded intent, the targets and the mesher service.
pub struct AutoInput<'a> {
    pub(crate) cfg: &'a MesherConfig,
    pub(crate) model: &'a ModelLayer,
    pub(crate) intent: &'a MeshIntent,
    pub(crate) targets: &'a [EntityId],
    pub(crate) faces: bool,
    alloc: SerialAlloc,
    cancel: Option<ApplyCtxScope<'a>>,
    pub(crate) budget: u64,
    fcx: Option<FieldCx<'a>>,
    scratch: Mutex<Option<Scratch>>,
}

/// The finished scratch mesh of a strategy's plan, offered to `crate::reuse`.
pub(crate) struct Scratch {
    /// Whether the plan equals what a fresh `Driver::plan` of the stored assignments gives (so a
    /// `mesh.plan` query may be served from it): no rejection named a target that is not assigned.
    pub plan_servable: bool,
    pub meshed: sm_scheme_api::Meshed<sm_mesh::Mesh>,
    pub alloc: SerialAlloc,
}

impl<'a> AutoInput<'a> {
    pub(crate) fn new(
        cfg: &'a MesherConfig,
        model: &'a ModelLayer,
        intent: &'a MeshIntent,
        targets: &'a [EntityId],
        faces: bool,
        alloc: SerialAlloc,
    ) -> Self {
        Self { cfg, model, intent, targets, faces, alloc, cancel: None, budget: cfg.max_cells(), fcx: None, scratch: Mutex::new(None) }
    }

    /// The cell budget in force and the state and cache that share the size field between ops.
    #[must_use]
    pub(crate) fn with_run_env(mut self, budget: u64, fcx: FieldCx<'a>) -> Self {
        self.budget = budget;
        self.fcx = Some(fcx);
        self
    }

    /// The finished scratch mesh a strategy left (see [`AutoInput::keep_scratch`]).
    pub(crate) fn take_scratch(&self) -> Option<Scratch> {
        self.scratch.lock().unwrap_or_else(|p| p.into_inner()).take()
    }

    /// A strategy that planned and meshed all of `targets` into a scratch mesh under exactly
    /// the intent it will answer for may leave that mesh here; `mesh.auto` hands it to the
    /// `mesh.run` that follows if nothing changes in between (see `reuse`).
    pub(crate) fn keep_scratch(&self, s: Scratch) {
        *self.scratch.lock().unwrap_or_else(|p| p.into_inner()) = Some(s);
    }

    /// Give the input the op's cancel handle ([`AutoInput::cancel`]).
    #[must_use]
    pub(crate) fn with_cancel(mut self, cancel: ApplyCtxScope<'a>) -> Self {
        self.cancel = Some(cancel);
        self
    }
}

impl AutoInput<'_> {
    /// The cancel handle of the op running the strategy (none for a query such as the census):
    /// a strategy that meshes should pass it to its driver (`Driver::with_cancel`).
    pub fn cancel(&self) -> Option<ApplyCtxScope<'_>> {
        self.cancel
    }
    /// The mesher service (scheme registry, solver, picker, hooks).
    pub fn config(&self) -> &MesherConfig {
        self.cfg
    }
    /// The topology.
    pub fn topo(&self) -> &dyn TopologyView {
        self.model.topo()
    }
    /// The recorded intent (schemes already chosen win over any strategy).
    pub fn intent(&self) -> &MeshIntent {
        self.intent
    }
    /// The volumes, or the faces, to assign (sorted, de-duplicated, one kind).
    pub fn targets(&self) -> &[EntityId] {
        self.targets
    }
    /// The targets are faces.
    pub fn is_faces(&self) -> bool {
        self.faces
    }
    /// [`replan_budget`] for these targets.
    pub fn replan_budget(&self) -> usize {
        replan_budget(self.targets.len())
    }
}

/// A policy that picks the schemes of targets that have none.
///
/// A strategy is consulted only by `mesh.auto` at apply time; its answer is stored, so it may
/// change between releases without moving the hash of an existing timeline. It must be
/// deterministic in its input.
pub trait AutoStrategy: Send + Sync {
    /// Registry name (`mesh.auto {strategy}`).
    fn name(&self) -> &'static str;
    /// One line for `mesh.auto_strategies`.
    fn description(&self) -> &'static str {
        ""
    }
    /// One assignment per target (face or volume) that had no intent scheme.
    fn choose(&self, input: &AutoInput<'_>) -> Result<Vec<SchemeAssignment>, SchemeError>;
}

/// Candidate lists of a list-driven strategy: the list is the candidate set and its order the
/// tie-break between equal scores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoLists {
    /// Curve candidates.
    pub curve: Vec<String>,
    /// Surface candidates.
    pub surface: Vec<String>,
    /// Volume candidates.
    pub volume: Vec<String>,
}

impl AutoLists {
    /// The hex-only lists: surface `[map, ogrid, submap, pave]`, volume `[map, sweep]`, curve `[equal]`.
    /// No tet candidate, so a volume that cannot be meshed with hexes makes `mesh.auto` fail.
    pub fn hex_only() -> Self {
        let v = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect();
        Self { curve: v(&["equal"]), surface: v(&["map", "ogrid", "submap", "pave"]), volume: v(&["map", "sweep"]) }
    }
    /// The all-tet lists: surface `[trimesh]`, volume `[tetmesh]`, curve `[equal]`.
    pub fn tet() -> Self {
        let v = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect();
        Self { curve: v(&["equal"]), surface: v(&["trimesh"]), volume: v(&["tetmesh"]) }
    }
    /// The standard lists: surface `[map, ogrid, submap, pave, trimesh]`, volume `[map, sweep,
    /// tetmesh]`, curve `[equal]`.
    pub fn standard() -> Self {
        let v = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect();
        Self { curve: v(&["equal"]), surface: v(&["map", "ogrid", "submap", "pave", "trimesh"]), volume: v(&["map", "sweep", "tetmesh"]) }
    }
}

/// Plan with the replan loop applied at plan time. Returns the plan and the number of
/// rejections tried (they share `max_replans` with generation-time ones).
///
/// `Driver::plan` fails with `NoApplicableScheme` when the imposition of a neighbour cannot be
/// met (a tri face next to a `map` volume that imposes quad). The error lists the imposing
/// parents that can be re-planned, in sorted order; each is tried in turn: its rejection is
/// kept if the replan gets past this target, and dropped if the same target fails again (or
/// the rejected scheme's own target runs out of candidates), so the culprit need not be the
/// first entry. Every try counts against the budget. With a
/// budget of 0 the planner's own error is returned unchanged.
pub(crate) fn plan_with_blame(driver: &Driver<'_>, input: &MeshInput<'_>, intent: &MeshIntent) -> Result<(Plan, usize), SchemeError> {
    let budget = driver.options.max_replans;
    let mut rej = Rejections::default();
    let mut used = 0usize;
    let mut history: Vec<Attempt> = Vec::new();
    // The error of the last kept trial: planning with `rej` is already known to fail with it.
    // This reuse is sound only because `Driver::plan_with` is pure (a function of its input,
    // the intent and the rejections; it keeps no state between calls), so re-running it with
    // the same `rej` would return the same error.
    let mut known: Option<SchemeError> = None;
    loop {
        let err = match known.take() {
            Some(e) => e,
            None => match driver.plan_with(input, intent, &rej) {
                Ok(plan) => return Ok((plan, used)),
                Err(e) => e,
            },
        };
        let SchemeError::NoApplicableScheme { target, imposed_by, .. } = &err else {
            return Err(err);
        };
        let cands: Vec<&(Target, SchemeName)> =
            imposed_by.iter().filter(|(t, s)| s.as_str() != SchemeName::COPY && !rej.contains(*t, s)).collect();
        let mut next: Option<(Rejections, SchemeError)> = None;
        for (i, (t, s)) in cands.iter().map(|c| (&c.0, &c.1)).enumerate() {
            if used >= budget {
                return Err(if used == 0 { err } else { SchemeError::ReplanLimit { attempts: history } });
            }
            used += 1;
            let a = Attempt::new(*t, s.clone(), Phase::Resolve, FailureKind::NotApplicable, err.to_string());
            let mut trial = rej.clone();
            trial.insert(a.clone());
            match driver.plan_with(input, intent, &trial) {
                Ok(plan) => return Ok((plan, used)),
                Err(SchemeError::NoApplicableScheme { target: t2, .. }) if (t2 == *target || t2 == *t) && i + 1 < cands.len() => {
                    history.push(a);
                }
                Err(e2) => {
                    history.push(a);
                    next = Some((trial, e2));
                    break;
                }
            }
        }
        match next {
            Some((n, e2)) => {
                rej = n;
                known = Some(e2);
            }
            None => return Err(err),
        }
    }
}

/// Plan and mesh `targets` into a scratch mesh (nothing is stored) and return the final plan and
/// every attempt passed over or rejected on the way. This is what finds fallbacks that only
/// show at generation time.
#[allow(clippy::too_many_arguments)]
pub(crate) fn scratch_plan(
    cfg: &MesherConfig,
    model: &ModelLayer,
    intent: &MeshIntent,
    targets: &[EntityId],
    faces: bool,
    alloc: &SerialAlloc,
    fixed_budget: Option<usize>,
    cancel: Option<ApplyCtxScope<'_>>,
) -> Result<(Plan, Vec<Attempt>), SchemeError> {
    let (m, _) = scratch_mesh(cfg, model, intent, targets, faces, alloc, fixed_budget, cancel, cfg.max_cells(), None)?;
    Ok((m.plan, m.attempts))
}

/// [`scratch_plan`] that returns the whole scratch result and its allocator, under the cell
/// budget `budget`, building the size field through `fcx` when given.
#[allow(clippy::too_many_arguments)]
pub(crate) fn scratch_mesh(
    cfg: &MesherConfig,
    model: &ModelLayer,
    intent: &MeshIntent,
    targets: &[EntityId],
    faces: bool,
    alloc: &SerialAlloc,
    fixed_budget: Option<usize>,
    cancel: Option<ApplyCtxScope<'_>>,
    budget: u64,
    fcx: Option<FieldCx<'_>>,
) -> Result<(sm_scheme_api::Meshed<sm_mesh::Mesh>, SerialAlloc), SchemeError> {
    let field: SharedField = {
        let _t = crate::timing::timer("mesh.auto", "size_field");
        size_field(cfg, intent, model.topo(), targets, fcx).map_err(|e| SchemeError::Input(e.to_string()))?
    };
    let mut driver = make_driver(cfg, (*field).as_deref(), faces, targets.len(), budget);
    // The strategy stores one scheme per volume: a copied member has none of its own to store.
    driver.options.instances = sm_scheme_api::InstanceMode::Off;
    driver.cancel = cancel;
    if let Some(n) = fixed_budget {
        driver.options.max_replans = n;
    }
    let mi = MeshInput::new(model.topo(), model.model(), &WholeFaces, targets);
    let (plan, used) = {
        let _t = crate::timing::timer("mesh.auto", "plan");
        plan_with_blame(&driver, &mi, intent)?
    };
    driver.options.max_replans = driver.options.max_replans.saturating_sub(used);
    if faces {
        let cells = estimate_face_cells(&plan, model.topo(), targets);
        if cells > budget as f64 {
            return Err(SchemeError::OverBudget { cells, max: budget });
        }
    }
    let builder = if faces { MeshBuilder::surface() } else { MeshBuilder::new() };
    let mut alloc = alloc.clone();
    let _t = crate::timing::timer("mesh.auto", "generate");
    let meshed = driver.mesh_from_plan(&mi, intent, plan, &RayonExec, builder, &mut alloc)?;
    Ok((meshed, alloc))
}

/// The `"default"` strategy: scores the candidate lists with the planner and falls back through
/// its replan loop.
///
/// It plans and meshes into a scratch mesh with the lists installed as the auto policy: the
/// planner scores every candidate (ties go to the earlier list entry), a candidate that fails to
/// apply or generate is rejected and the problem re-planned, up to [`replan_budget`]. The
/// winners are read from the final plan. Only rows chosen by auto-selection
/// (`Selection::Auto`) become assignments: targets with an intent scheme, faces that a parent
/// imposes or claims, copies and curves are left alone. Names not registered are dropped from
/// the lists.
#[derive(Debug, Clone)]
pub struct DefaultStrategy {
    name: &'static str,
    description: &'static str,
    warn_tet: bool,
    lists: AutoLists,
    tet: &'static str,
    fixed_budget: Option<usize>,
}

impl Default for DefaultStrategy {
    fn default() -> Self {
        Self::with_lists(AutoLists::standard())
    }
}

impl DefaultStrategy {
    /// A strategy over `lists`; a volume given the scheme `tetmesh` is reported as a tet
    /// fallback.
    pub fn with_lists(lists: AutoLists) -> Self {
        Self { name: DEFAULT_STRATEGY, description: DEFAULT_DESCRIPTION, warn_tet: true, lists, tet: "tetmesh", fixed_budget: None }
    }
    /// Register under `name` with a one-line `description` (for `mesh.auto_strategies`).
    #[must_use]
    pub fn named(mut self, name: &'static str, description: &'static str) -> Self {
        self.name = name;
        self.description = description;
        self
    }
    /// Do not report tet volumes with `mesh.auto_tet`: tets are what this strategy asks for.
    #[must_use]
    pub fn without_tet_warning(mut self) -> Self {
        self.warn_tet = false;
        self
    }
    /// Name the scheme that counts as the tet fallback (for `mesh.auto_tet`).
    #[must_use]
    pub fn with_tet_scheme(mut self, name: &'static str) -> Self {
        self.tet = name;
        self
    }
    /// Use a fixed replan budget instead of [`replan_budget`] (negative controls).
    #[must_use]
    pub fn with_fixed_budget(mut self, n: usize) -> Self {
        self.fixed_budget = Some(n);
        self
    }
    /// The candidate lists.
    pub fn lists(&self) -> &AutoLists {
        &self.lists
    }

    fn policy(&self, cfg: &MesherConfig) -> AutoPolicy {
        let reg = cfg.registry();
        let keep = |dim: SchemeDim, names: &[String]| -> Vec<SchemeName> {
            names.iter().filter(|n| reg.get(dim, n).is_some()).map(|n| SchemeName::new(n)).collect()
        };
        AutoPolicy::new(
            keep(SchemeDim::Curve, &self.lists.curve),
            keep(SchemeDim::Surface, &self.lists.surface),
            keep(SchemeDim::Volume, &self.lists.volume),
        )
    }
}

impl AutoStrategy for DefaultStrategy {
    fn name(&self) -> &'static str {
        self.name
    }

    fn description(&self) -> &'static str {
        self.description
    }

    fn choose(&self, input: &AutoInput<'_>) -> Result<Vec<SchemeAssignment>, SchemeError> {
        self.choose_in(input, input.intent)
    }
}

impl DefaultStrategy {
    /// [`AutoStrategy::choose`] over `base` instead of the recorded intent: `base` is the
    /// intent plus choices the caller makes hard before the scratch plan (the `prism` strategy's
    /// wedge volumes). Rows chosen by the lists are the answer; the scratch mesh is kept for
    /// `mesh.run` only if `base` adds nothing the answer would not store.
    pub(crate) fn choose_in(&self, input: &AutoInput<'_>, base: &MeshIntent) -> Result<Vec<SchemeAssignment>, SchemeError> {
        let cfg = input.cfg;
        let mut intent = base.clone();
        intent.defaults.auto = self.policy(cfg);
        let (meshed, alloc_after) = scratch_mesh(
            cfg,
            input.model,
            &intent,
            input.targets,
            input.faces,
            &input.alloc,
            self.fixed_budget,
            input.cancel,
            input.budget,
            input.fcx,
        )?;
        let (plan, attempts) = (&meshed.plan, &meshed.attempts);
        let mut out = Vec::new();
        for row in &plan.problem.targets {
            if !matches!(row.selection, Selection::Auto { .. }) {
                continue;
            }
            let (id, want) = match row.target {
                Target::Surface(f) => (f, EntityKind::TopoFace),
                Target::Volume(v) => (v, EntityKind::TopoVolume),
                _ => continue,
            };
            if id.kind() != want {
                continue;
            }
            let mut a = SchemeAssignment::new(id, row.scheme.as_str());
            if !row.params.is_empty() {
                a.params = Some(row.params.clone());
            }
            if self.warn_tet && want == EntityKind::TopoVolume && row.scheme.as_str() == self.tet {
                let mut why: Vec<String> = Vec::new();
                for at in attempts {
                    if at.target == row.target && at.scheme != row.scheme {
                        let s = format!("{}: {}", at.scheme, at.message);
                        if !why.contains(&s) {
                            why.push(s);
                        }
                    }
                }
                a.tet_reasons = Some(why);
            }
            out.push(a);
        }
        out.sort_by_key(|a| a.target);
        // The scratch mesh was made for exactly the rows `out` stores (a fixed replan budget is a
        // negative control: its runs are not the ones `mesh.run` makes). A tetmesh volume keeps
        // nothing: its boundary faces are `tridelaunay` in the run's plan and the scratch plan's
        // rows for them differ (sm-server `b4_tetrahedron_falls_to_tetmesh_with_a_warning`).
        // With the volume copy on, `mesh.run` plans again (its plan has the copies, the scratch one does not).
        if self.fixed_budget.is_none() && out.iter().all(|a| a.scheme != "tetmesh") && cfg.instances() == sm_scheme_api::InstanceMode::Off {
            let mut meshed = meshed;
            let plan_servable =
                as_run_plan(&mut meshed.plan, &out) && same_candidates(cfg, &base.defaults.auto, &intent.defaults.auto, &meshed.plan, &out);
            input.keep_scratch(Scratch { plan_servable, meshed, alloc: alloc_after });
        }
        Ok(out)
    }
}

/// Rewrite a scratch plan into the plan `mesh.run` makes from the stored assignments: the rows
/// the strategy chose are intent rows there (rank 0), their candidate log and the failures that
/// led the strategy to them are not in that plan (a hard choice evaluates nothing else), and its
/// replans are the strategy's, not the run's. The mesh does not depend on any of this; it is
/// what `mesh.plan` and `mesh.info` show of the stored mesh, so reuse leaves them as they were.
///
/// Returns false when a rejection named a target that is not assigned (a fallback on an imposed,
/// claimed or registry row, or a curve): a fresh plan of the assignments would show the first choice
/// there, so this plan is not what a `mesh.plan` query makes and must not answer one.
fn as_run_plan(plan: &mut Plan, assigned: &[SchemeAssignment]) -> bool {
    let ids: std::collections::BTreeSet<EntityId> = assigned.iter().map(|a| a.target).collect();
    let is_assigned = |t: &Target| t.entity().is_some_and(|e| ids.contains(&e));
    for row in &mut plan.problem.targets {
        if is_assigned(&row.target) && matches!(row.selection, Selection::Auto { .. }) {
            row.selection = Selection::Intent { rank: 0 };
        }
    }
    let servable = plan.rejections.attempts().all(|a| is_assigned(&a.target));
    plan.attempts.retain(|a| !is_assigned(&a.target));
    plan.rejections = Rejections::default();
    servable
}

/// The candidate names a planner tries, in order, for a target of `dim` that no intent row names: the
/// auto policy, else the registry's auto list, else every registered scheme; with impositions the
/// rest of the registered schemes follow. (The planner's own rule, `Planner::resolve_pass`.)
fn candidate_order(cfg: &MesherConfig, policy: &AutoPolicy, dim: SchemeDim, imposed: bool) -> Vec<SchemeName> {
    let reg = cfg.registry();
    let mut v: Vec<SchemeName> = match dim {
        SchemeDim::Curve => policy.curve.clone(),
        SchemeDim::Surface => policy.surface.clone(),
        SchemeDim::Volume => policy.volume.clone(),
    };
    if v.is_empty() {
        v = reg.auto(dim).to_vec();
    }
    if v.is_empty() {
        v = reg.of_dim(dim).map(|s| SchemeName::new(s.name())).collect();
    }
    if imposed {
        let rest: Vec<SchemeName> = reg.of_dim(dim).map(|s| SchemeName::new(s.name())).filter(|n| !v.contains(n)).collect();
        v.extend(rest);
    }
    v
}

/// Whether a fresh plan of the stored assignments lists the same alternatives in the same order as
/// the scratch plan did. A target the plan chose from a list and the strategy did not assign (an
/// imposed face) tries the same schemes in both plans (the impositions are the same, so are the
/// registered schemes after the list) but in the order of the auto policy, and the scratch plan used
/// the strategy's lists. The planner logs the failures in that order, then the outscored ones in
/// that order, and the first of equal scores wins. So the log of each such target must be in the
/// fresh order within each of its two groups, and a winner must precede the schemes it tied; if
/// not, a `mesh.plan` query is not served from the scratch plan.
fn same_candidates(cfg: &MesherConfig, fresh: &AutoPolicy, scratch: &AutoPolicy, plan: &Plan, assigned: &[SchemeAssignment]) -> bool {
    let ids: std::collections::BTreeSet<EntityId> = assigned.iter().map(|a| a.target).collect();
    plan.problem.targets.iter().all(|r| {
        let chosen_from_list = matches!(r.selection, Selection::Auto { .. } | Selection::Imposed { .. });
        if !chosen_from_list || r.target.entity().is_some_and(|e| ids.contains(&e)) {
            return true;
        }
        // An imposed target tries every registered scheme under both policies; a list-only one
        // tries the list, which must then hold the same schemes.
        let imposed = matches!(r.selection, Selection::Imposed { .. });
        let order = candidate_order(cfg, fresh, r.target.dim(), imposed);
        if !imposed {
            let mut a = order.clone();
            let mut b = candidate_order(cfg, scratch, r.target.dim(), false);
            a.sort();
            b.sort();
            if a != b {
                return false;
            }
        }
        let pos = |n: &SchemeName| order.iter().position(|x| x == n);
        let log: Vec<&sm_scheme_api::Attempt> = plan.attempts.iter().filter(|a| a.target == r.target).collect();
        let outscored = |a: &sm_scheme_api::Attempt| a.message.starts_with("outscored by");
        let increasing = |group: Vec<&sm_scheme_api::Attempt>| {
            let ps: Option<Vec<usize>> = group.iter().map(|a| pos(&a.scheme)).collect();
            ps.is_some_and(|p| p.windows(2).all(|w| w[0] < w[1]))
        };
        // "(sc < score)" is logged for every scored loser; a tie reads "(n < n)" or "(n <= n)".
        let tie_ok = log.iter().filter(|a| outscored(a)).all(|a| {
            let nums: Vec<u32> = a.message.split(|c: char| !c.is_ascii_digit()).filter_map(|t| t.parse().ok()).collect();
            let tied = nums.len() >= 2 && nums[nums.len() - 2] == nums[nums.len() - 1];
            !tied || matches!((pos(&r.scheme), pos(&a.scheme)), (Some(w), Some(l)) if w < l)
        });
        tie_ok
            && increasing(log.iter().copied().filter(|a| !outscored(a)).collect())
            && increasing(log.iter().copied().filter(|a| outscored(a)).collect())
    })
}

/// The strategies a [`MesherConfig`] offers, by name.
#[derive(Clone)]
pub struct StrategyRegistry {
    by_name: BTreeMap<&'static str, Arc<dyn AutoStrategy>>,
}

impl Default for StrategyRegistry {
    /// Holds `default`, `hex_only` and `tet`.
    fn default() -> Self {
        let mut r = Self { by_name: BTreeMap::new() };
        r.insert(Arc::new(DefaultStrategy::default()));
        r.insert(Arc::new(DefaultStrategy::with_lists(AutoLists::hex_only()).named(
            HEX_ONLY_STRATEGY,
            "hexes only: surface [map, ogrid, submap, pave], volume [map, sweep]; a volume with no \
                 hex scheme fails instead of getting tets",
        )));
        r.insert(Arc::new(
            DefaultStrategy::with_lists(AutoLists::tet())
                .named(
                    TET_STRATEGY,
                    "tets only: surface [trimesh], volume [tetmesh]; no mesh.auto_tet warning; faces \
                     follow tetmesh's boundary scheme (tridelaunay), not the surface list",
                )
                .without_tet_warning(),
        ));
        r
    }
}

impl StrategyRegistry {
    /// Register `s`, replacing any strategy of the same name.
    pub fn insert(&mut self, s: Arc<dyn AutoStrategy>) {
        self.by_name.insert(s.name(), s);
    }
    /// The strategy called `name`.
    pub fn get(&self, name: &str) -> Option<&Arc<dyn AutoStrategy>> {
        self.by_name.get(name)
    }
    /// Names and descriptions, ascending by name.
    pub fn list(&self) -> Vec<(&'static str, &'static str)> {
        self.by_name.iter().map(|(n, s)| (*n, s.description())).collect()
    }
}

/// `mesh.auto`: let a strategy choose schemes for targets that have none, and store its choices.
///
/// Give `strategy` (default `"default"`) and optionally `targets` (volumes or faces, not both;
/// default every unmeshed volume). The strategy runs now and the op is stored as
/// `{strategy, assignments: [{target, scheme, params}]}`; the effect equals one `mesh.scheme`
/// per assignment. A record that already holds `assignments` (replay, or a hand-written one)
/// applies them as given and calls no strategy. Targets that already have an intent scheme keep
/// it. Emits `mesh.auto_tet` for each volume given a tet mesher, with the reasons the earlier
/// candidates were passed over.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MeshAuto {
    /// Strategy name (default `"default"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strategy: Option<String>,
    /// Volumes or faces to assign (default: every unmeshed volume). Not allowed with
    /// `assignments`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-entity-kind" = ["TopoVolume", "TopoFace"]))]
    pub targets: Option<Vec<EntityId>>,
    /// Explicit assignments to apply without consulting a strategy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignments: Option<Vec<SchemeAssignment>>,
}

/// What `mesh.auto` offers `mesh.run` ([`crate::reuse`]): the scratch mesh and what it was made for.
struct Offer {
    scratch: Scratch,
    targets: Vec<EntityId>,
    faces: bool,
    alloc: SerialAlloc,
    budget: u64,
}

/// Append `hint` to a `Failed` error (plain or coded), keeping the code and the kind.
fn with_hint(e: OpError, hint: Option<String>) -> OpError {
    match (e, hint) {
        (OpError::Failed(m), Some(h)) => OpError::Failed(format!("{m}. {h}")),
        (OpError::Refused(r), Some(h)) if r.kind == RefusalKind::Failed => OpError::failed_code(r.code, format!("{}. {h}", r.message)),
        (e, _) => e,
    }
}

/// For a failed `hex_only` run: the cuts `mesh.decompose_plan` suggests for the target volumes, as text.
fn cut_hint(model: &ModelLayer, targets: &[EntityId]) -> Option<String> {
    let mut parts = Vec::new();
    for &v in targets.iter().filter(|t| t.kind() == EntityKind::TopoVolume) {
        let Ok(c) = volume_cuts(model.topo(), v) else { continue };
        if c.status == DecomposeStatus::Cuts {
            let lines: Vec<&str> = c.script.lines().collect();
            parts.push(format!("{v} cannot be swept; suggested cuts: {}", lines.join("; ")));
        }
    }
    if parts.is_empty() {
        return None;
    }
    parts.push("(query `mesh.decompose_plan`; apply the cuts, then `model.imprint` and `model.merge`)".into());
    Some(parts.join(" "))
}

fn dim_of(id: EntityId) -> SchemeDim {
    if id.kind() == EntityKind::TopoFace { SchemeDim::Surface } else { SchemeDim::Volume }
}

impl TypedOp for MeshAuto {
    const NAME: &'static str = "mesh.auto";
    const NO_OUTPUTS: bool = true;

    /// Three shapes. Stored `assignments` are one `mesh.scheme` per target. `targets` with the
    /// `default` strategy plan and mesh the targets in a scratch mesh, which is what `mesh.run`
    /// reads (without its guards: a strategy sees no mesh) and then store schemes on the targets.
    /// No targets (every unmeshed volume) and any other strategy (not audited, it may read
    /// anything) are `Everything`.
    fn reads(&self, state: &State) -> Uses {
        match (&self.assignments, &self.targets) {
            (Some(a), None) => {
                let targets: Vec<EntityId> = a.iter().map(|x| x.target).collect();
                crate::mesh_ops::uses::scheme_uses(state, &targets)
            }
            (None, Some(t)) if self.strategy.as_deref().unwrap_or(DEFAULT_STRATEGY) == DEFAULT_STRATEGY => {
                crate::mesh_ops::uses::run_uses(state, t, false)
            }
            _ => Uses::Everything,
        }
    }

    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let cfg = ctx.service::<MesherConfig>()?.clone();
        let strategy_name = self.strategy.as_deref().unwrap_or(DEFAULT_STRATEGY);
        let replay = self.assignments.is_some();
        let _total = crate::timing::timer("mesh.auto", "total");
        let mut offer: Option<Offer> = None;
        let mut assignments = match &self.assignments {
            Some(a) => {
                if self.targets.is_some() {
                    return Err(OpError::Invalid("give `targets` or `assignments`, not both".into()));
                }
                a.clone()
            }
            None => {
                let strategy = cfg.strategies().get(strategy_name).cloned().ok_or_else(|| {
                    let names: Vec<_> = cfg.strategies().list().into_iter().map(|(n, _)| n).collect();
                    OpError::Invalid(format!("unknown strategy `{strategy_name}`; known: {}", names.join(", ")))
                })?;
                let model = ctx.layer::<ModelLayer>()?.clone();
                let (intent, budget) = {
                    let layer = ctx.layer::<IntentLayer>()?;
                    (layer.intent().clone(), budget_of(&cfg, layer))
                };
                let alloc = ctx.layer::<MeshLayer>()?.alloc().clone();
                let targets = match &self.targets {
                    Some(t) => live_targets(ctx, t, &[EntityKind::TopoVolume, EntityKind::TopoFace])?,
                    None => {
                        let meshes = ctx.layer::<MeshLayer>()?;
                        let mut v: Vec<EntityId> =
                            model.topo().cells(Dim::Volume).iter().copied().filter(|&v| meshes.mesh_of(v).is_none()).collect();
                        v.sort_unstable();
                        v
                    }
                };
                if targets.is_empty() {
                    return Err(OpError::Invalid("no unmeshed volumes to assign".into()));
                }
                let faces = faces_mode(&targets)?;
                let input = AutoInput::new(&cfg, &model, &intent, &targets, faces, alloc.clone())
                    .with_cancel(ctx.scope())
                    .with_run_env(budget, FieldCx { state: ctx.state(), derived: ctx.derived() });
                let chosen = strategy.choose(&input).map_err(|e| {
                    let hint = if strategy_name == HEX_ONLY_STRATEGY { cut_hint(&model, &targets) } else { None };
                    with_hint(failed_in(e, &cfg), hint)
                })?;
                if let Some(scratch) = input.take_scratch() {
                    offer = Some(Offer { scratch, targets: targets.clone(), faces, alloc, budget });
                }
                chosen
            }
        };
        assignments.sort_by_key(|a| a.target);
        if assignments.windows(2).any(|w| w[0].target == w[1].target) {
            return Err(OpError::Invalid("two assignments for one target".into()));
        }
        // Validate everything before writing anything.
        let kinds = [EntityKind::TopoVolume, EntityKind::TopoFace];
        let mut items = Vec::with_capacity(assignments.len());
        for a in &assignments {
            let t = live_targets(ctx, &[a.target], &kinds)?[0];
            let dim = dim_of(t);
            if a.scheme != SchemeName::COPY && cfg.registry().get(dim, &a.scheme).is_none() {
                return Err(OpError::Invalid(format!("no {dim:?} scheme named `{}` (target {t})", a.scheme)));
            }
            let choice = match &a.params {
                Some(p) if !p.is_empty() => {
                    p.check().map_err(|e| OpError::Invalid(e.to_string()))?;
                    SchemeChoice::with_params(&a.scheme, p.0.clone(), Firmness::Hard)
                }
                _ => SchemeChoice::new(&a.scheme, Firmness::Hard),
            };
            items.push((t, choice));
        }
        let layer = ctx.layer_mut::<IntentLayer>()?;
        let mut kept = Vec::new();
        for (t, choice) in &items {
            if !store_scheme(layer, *t, choice, &[], Firmness::Hard) {
                kept.push(*t);
            }
        }
        finish(layer)?;
        warn_kept(ctx, Self::NAME, &kept);
        let ungraded = {
            let intent = ctx.layer::<IntentLayer>()?.intent();
            cfg.ungraded_simplex_warning(intent.defaults.sizing.as_ref(), assignments.iter().map(|a| a.scheme.as_str()))
        };
        if let Some(msg) = ungraded {
            let ids: Vec<EntityId> =
                assignments.iter().filter(|a| matches!(a.scheme.as_str(), "tetmesh" | "trimesh")).map(|a| a.target).collect();
            ctx.warn("mesh.ungraded_simplex", msg, &ids);
        }
        for a in &assignments {
            if let Some((code, message)) = &a.note {
                ctx.warn(code, message.clone(), &[a.target]);
            }
            if let Some(why) = &a.tet_reasons {
                let mut msg = format!("{} was given a tet mesh by strategy `{strategy_name}`", a.target);
                if why.is_empty() {
                    msg.push_str(" (no earlier candidate applied)");
                } else {
                    msg.push_str(&format!("; passed over: {}", why.join("; ")));
                }
                msg.push_str(&format!(". To keep hexes: `mesh.scheme {} sweep` or use strategy `hex_only`", a.target));
                ctx.warn("mesh.auto_tet", msg, &[a.target]);
            }
        }
        if let Some(o) = offer
            && kept.is_empty()
        {
            // The assignments are in; the scratch mesh is the one `mesh.run` would make now.
            crate::reuse::offer(&cfg, ctx.state(), &o.targets, o.faces, &o.alloc, o.budget, o.scratch)?;
        }
        if !replay {
            let stored = MeshAuto { strategy: Some(strategy_name.to_owned()), targets: None, assignments: Some(assignments) };
            let rec = OpRecord::of(&stored).map_err(|e| OpError::Invalid(e.to_string()))?;
            ctx.set_canonical_record(rec);
        }
        Ok(())
    }
}

/// `mesh.auto_strategies`: the registered strategies.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MeshAutoStrategiesQuery {}

/// One row of [`StrategiesInfo`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StrategyInfo {
    /// Name for `mesh.auto {strategy}`.
    pub name: String,
    /// One line.
    pub description: String,
}

/// The reply of [`MeshAutoStrategiesQuery`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StrategiesInfo {
    /// Strategies, ascending by name.
    pub strategies: Vec<StrategyInfo>,
}

impl TypedQuery for MeshAutoStrategiesQuery {
    const NAME: &'static str = "mesh.auto_strategies";
    type Output = StrategiesInfo;

    fn run(&self, _state: &State, cx: &QueryCtx<'_>) -> Result<StrategiesInfo, OpError> {
        let cfg = cx.service::<MesherConfig>()?;
        Ok(StrategiesInfo {
            strategies: cfg
                .strategies()
                .list()
                .into_iter()
                .map(|(n, d)| StrategyInfo { name: n.to_owned(), description: d.to_owned() })
                .collect(),
        })
    }
}

#[cfg(test)]
mod hint_tests {
    use super::*;

    #[test]
    fn a_hint_keeps_the_code_of_a_coded_failure() {
        let hint = || Some("cut the volume".to_owned());
        let coded = with_hint(OpError::failed_code("mesh.non_manifold_surface", "face F"), hint());
        assert_eq!(coded.code(), "failed");
        assert_eq!(coded.refusal().map(|r| r.code.as_ref()), Some("mesh.non_manifold_surface"));
        assert_eq!(coded.to_string(), "mesh.non_manifold_surface: face F. cut the volume");
        let plain = with_hint(OpError::Failed("boom".into()), hint());
        assert!(plain.refusal().is_none());
        assert_eq!(plain.to_string(), "boom. cut the volume");
        let unhinted = with_hint(OpError::failed_code("mesh.non_manifold_surface", "face F"), None);
        assert_eq!(unhinted.to_string(), "mesh.non_manifold_surface: face F");
        let other = with_hint(OpError::unsupported_code("x.y", "no"), hint());
        assert_eq!(other.to_string(), "x.y: no");
    }
}
