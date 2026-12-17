//! The mesh-driver node (`mesh.run`) and `mesh.delete`.

use std::sync::Arc;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sm_core::{EntityId, EntityKind};
use sm_fmath::FMath;
use sm_layer_api::{MeshEntry, MeshLayer, ModelLayer, insert_mesh, retire_mesh};
use sm_mesh::MeshBuilder;
use sm_mesh_api::{MeshEntityKind, MeshRead, SerialAlloc};
use sm_op_api::{ApplyCtx, ApplyCtxScope, Cardinality, DerivedCache, OpError, OutputRole, State, TypedOp, Uses};
use sm_poly::{DualPoints, PolyOptions, TopologyResolver};
use sm_scheme_api::{Attempt, Driver, DriverOptions, MeshInput, MeshIntent, Params, Plan, SchemeError, SizeField, SizingSpec, WholeFaces};
use sm_topo_api::{Dim, TopologyView};

use crate::config::MesherConfig;
use crate::exec::RayonExec;
use crate::intent_layer::IntentLayer;
use crate::intent_ops::live_targets;

pub(crate) mod uses;

/// `mesh.run`: mesh whole volumes, or faces only, with the driver and store the result as one
/// mesh.
///
/// `targets` are `TopoVolume` ids **or** `TopoFace` ids, never both (a mix is refused: run it
/// twice). Runs the driver (plan, solve, schedule, generate, commit) on them, with the recorded
/// intent and the schemes, solver and picker of the injected [`MesherConfig`]. A volume run
/// makes a 3D mesh; a face run (Cubit `mesh surface`) makes a surface mesh of dimension 2 whose
/// entry selection is the faces. The result is one `Mesh` entity; its vertex, face and cell ids
/// are minted by the layer's allocator and adopted in one range per kind. Output role `mesh`
/// holds the `Mesh` id.
///
/// Atomic: any failure (infeasible hard intervals, no applicable scheme, a failed generation
/// after the allowed re-plans) fails the op and leaves the state untouched. Guards: a volume
/// that is already meshed, that shares a face with a meshed volume not in `targets`, or that
/// has a face in a surface mesh is refused; a face that is already meshed (or bounds a meshed
/// volume), or that shares an edge with a face meshed in another entry, is refused. Each
/// refusal names the ids and the fix (`mesh.delete` first, or mesh them together).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MeshRun {
    /// The volumes, or the faces, to mesh (not both).
    #[schemars(extend("x-entity-kind" = ["TopoVolume", "TopoFace"]))]
    pub targets: Vec<EntityId>,
    /// Opt-in (W5 CONFORM-B): protect the walls from encroaching nodes, see [`Conform`]. Volume
    /// runs only. Absent from the canonical params when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conform: Option<Conform>,
}

fn yes() -> bool {
    true
}

fn six() -> u32 {
    6
}

/// `mesh.run conform`: after each tet mesh, find the wall triangles that a mesh node encroaches
/// (inside the diametral ball: the Gabriel test of `sm_poly::encroached_wall_triangles`, on the
/// assembled mesh), lower the size target around them with the `point` size function (combined
/// by `min` with the intent's own sizing), and mesh again. The cap is `max_rounds` re-meshes;
/// the round with the fewest encroached triangles is kept (the earliest on a tie). The report
/// (a `mesh.run.conform` info diagnostic, JSON) counts encroachers on wall nodes and on interior
/// nodes: refining the surface cannot remove the latter. Edges with a user interval count keep
/// that count, so refinement cannot reach them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Conform {
    /// Refine around encroached wall triangles (default true). False measures and reports only.
    #[serde(default = "yes")]
    pub protect: bool,
    /// Most re-meshes (default 6, at most 20).
    #[serde(default = "six")]
    pub max_rounds: u32,
}

/// One round of the CONFORM loop, for the report.
#[derive(Debug, Clone, Serialize)]
struct RoundReport {
    round: u32,
    cells: usize,
    nodes: usize,
    encroached: usize,
    encroached_by_wall_node: usize,
    encroached_by_interior_node: usize,
    refinement_points: usize,
}

/// `min(a, b)` of two size fields.
struct MinField<'a>(Option<&'a dyn SizeField>, &'a dyn SizeField);

impl SizeField for MinField<'_> {
    fn size(&self, p: sm_core::Point3) -> f64 {
        let b = self.1.size(p);
        self.0.map_or(b, |a| a.size(p).min(b))
    }
}

/// Default most refinement points (`MesherConfig::max_refine_points`); past it the loop stops
/// and the report says so (`stop: "refinement_point_cap"`, `point_cap_reached: true`).
pub(crate) const MAX_REFINE_POINTS: usize = 20_000;
/// Size target at an encroached triangle, as a fraction of its mean edge length.
const REFINE_FRACTION: f64 = 0.5;
/// Grade of the refinement field.
const REFINE_GRADE: f64 = 0.5;

/// A refinement sample: centroid of an encroached wall triangle and the size wanted there.
type Sample = ([f64; 3], f64);

/// Encroached wall triangles of `m`: counts of encroaching wall nodes and interior nodes, and
/// one sample per triangle.
fn encroachment(m: &dyn MeshRead) -> (usize, usize, Vec<Sample>) {
    let pairs = sm_poly::encroached_wall_triangles(m);
    let (mut wall, mut inner) = (0, 0);
    let mut samples = Vec::with_capacity(pairs.len());
    let c = m.coords();
    for (f, v) in &pairs {
        if m.vertex_class(*v).entity.kind() == EntityKind::TopoVolume {
            inner += 1;
        } else {
            wall += 1;
        }
        let vs = m.face_vertices(*f);
        let n = vs.len();
        let (mut mean, mut cen) = (0.0, [0.0; 3]);
        for i in 0..n {
            let (a, b) = (c.get(vs[i].get()), c.get(vs[(i + 1) % n].get()));
            mean += ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt() / n as f64;
            cen[0] += a.x / n as f64;
            cen[1] += a.y / n as f64;
            cen[2] += a.z / n as f64;
        }
        samples.push((cen, REFINE_FRACTION * mean));
    }
    (wall, inner, samples)
}

/// Largest boundary-face edge of `m`: the cap of the refinement field away from its samples.
fn longest_boundary_edge(m: &dyn MeshRead) -> f64 {
    let c = m.coords();
    let mut best = 0.0f64;
    for f in 0..m.face_count() {
        let f = sm_mesh_api::FaceIx::new(f);
        if m.is_boundary_face(f) {
            let vs = m.face_vertices(f);
            for i in 0..vs.len() {
                let (a, b) = (c.get(vs[i].get()), c.get(vs[(i + 1) % vs.len()].get()));
                best = best.max(((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt());
            }
        }
    }
    best
}

const RUN_OUTPUTS: &[OutputRole] = &[OutputRole::new("mesh", &[EntityKind::Mesh], Cardinality::One, "the new mesh")];

/// Machine code of the op-level refusal of a non-manifold surface (W5 OR-as, intake D1). The tet
/// scheme sets it on its `GenerateFailure`; the driver copies it onto the `Attempt`s.
pub(crate) const NON_MANIFOLD_CODE: &str = "mesh.non_manifold_surface";

/// The user-fixable codes of the tet scheme that become the op's typed refusal (W6-0b part 2,
/// F1 item 7), in order of precedence: a non-manifold shell first (as before), then a coordinate
/// outside the exact range, an exhausted Steiner budget, an unrecoverable boundary.
/// `mesh.pave_budget` stays on its attempt only: the driver falls back to another face scheme.
pub(crate) const TET_USER_CODES: [&str; 4] = [NON_MANIFOLD_CODE, "mesh.coordinate_range", "mesh.steiner_budget", "mesh.boundary_recovery"];

/// The tet scheme's typed refusal (one of [`TET_USER_CODES`]), whether it ended the run itself or
/// was passed over on the way to `NoApplicableScheme` / `ReplanLimit`: its code and message.
/// Decided by the typed code alone, never by the message text. Its message names the face or node.
fn coded_reason(e: &SchemeError) -> Option<(&'static str, &str)> {
    fn is_code(c: &Option<std::borrow::Cow<'static, str>>, code: &str) -> bool {
        c.as_deref() == Some(code)
    }
    fn find<'a>(tried: &'a [Attempt], code: &str) -> Option<&'a str> {
        tried.iter().find(|a| is_code(&a.code, code)).map(|a| a.message.as_str())
    }
    TET_USER_CODES.iter().find_map(|&code| {
        let m = match e {
            SchemeError::Generate(g) if is_code(&g.code, code) => Some(g.reason.as_str()),
            SchemeError::NoApplicableScheme { tried, .. } => find(tried, code),
            SchemeError::ReplanLimit { attempts } => find(attempts, code),
            _ => None,
        };
        m.map(|m| (code, m))
    })
}

pub(crate) fn failed(e: SchemeError) -> OpError {
    // W6-BL-8: a cancelled run is not a failure.
    if matches!(e, SchemeError::Cancelled) {
        return OpError::Cancelled;
    }
    if let Some((code, reason)) = coded_reason(&e) {
        return OpError::failed_code(code, reason);
    }
    match e {
        SchemeError::Input(_) | SchemeError::BadParams { .. } | SchemeError::OverBudget { .. } | SchemeError::UnknownScheme { .. } => {
            OpError::Invalid(e.to_string())
        }
        other => OpError::Failed(other.to_string()),
    }
}

/// The cell budget in force: what a script set with `mesh.budget`, else the server's default,
/// and never above the server's ceiling.
pub(crate) fn budget_of(cfg: &MesherConfig, layer: &IntentLayer) -> u64 {
    layer.max_cells().map_or(cfg.max_cells(), |n| n.min(cfg.max_cells_ceiling()))
}

/// Machine code of the refusal of a plan above the cell budget.
pub(crate) const OVER_BUDGET_CODE: &str = "mesh.over_budget";

/// [`failed`] that knows the server config: an over-budget plan is the coded refusal
/// `mesh.over_budget`, whose message says how to raise the budget (or that it cannot be raised).
pub(crate) fn failed_in(e: SchemeError, cfg: &MesherConfig) -> OpError {
    let SchemeError::OverBudget { cells, max } = e else {
        return failed(e);
    };
    let ceiling = cfg.max_cells_ceiling();
    let how = if max < ceiling {
        format!("raise the budget with `mesh.budget(max_cells: N)` (N up to {ceiling}, the server's ceiling)")
    } else {
        format!("the budget is at the server's ceiling of {ceiling} cells; it is set by the server configuration, not by a script")
    };
    OpError::invalid_code(
        OVER_BUDGET_CODE,
        format!(
            "the plan's cell estimate is about {cells:.3e} (an estimate, not a count of the cells the run would make), above the budget of {max}; \
             use a larger size, or {how}"
        ),
    )
}

/// Targets of one kind: `true` for faces. The caller has checked that every id is a volume or a
/// face; a mix is refused.
pub(crate) fn faces_mode(targets: &[EntityId]) -> Result<bool, OpError> {
    let faces = targets.iter().filter(|t| t.kind() == EntityKind::TopoFace).count();
    if faces != 0 && faces != targets.len() {
        return Err(OpError::Invalid("mesh.run takes volumes or faces, not both; run it twice".into()));
    }
    Ok(faces != 0)
}

/// Every reason `targets` (sorted, one kind) cannot be meshed now, in target order. `mesh.run`
/// fails with the first one; `mesh.plan` reports them all as `blockers`.
pub(crate) fn run_guards(meshes: &MeshLayer, view: &dyn TopologyView, targets: &[EntityId], faces: bool) -> Vec<String> {
    let mut out = Vec::new();
    for &t in targets {
        if faces {
            face_guards(meshes, view, targets, t, &mut out);
        } else {
            volume_guards(meshes, view, targets, t, &mut out);
        }
    }
    out
}

fn volume_guards(meshes: &MeshLayer, view: &dyn TopologyView, targets: &[EntityId], t: EntityId, out: &mut Vec<String>) {
    // INT-4: several entries on one volume (a source plus a derived mesh) are ambiguous;
    // refuse and name them all.
    let ids: Vec<EntityId> = meshes.meshes().filter(|(_, e)| e.selection.contains(&t)).map(|(m, _)| m).collect();
    if ids.len() > 1 {
        let list: Vec<String> = ids
            .iter()
            .map(|m| match meshes.get(*m).and_then(|e| e.derived_from) {
                Some(src) => format!("{m}, derived from {src}"),
                None => m.to_string(),
            })
            .collect();
        out.push(format!("{t} already has {} meshes ({}); mesh.delete the ones you do not want first", ids.len(), list.join(", ")));
    } else if let Some(m) = meshes.mesh_of(t) {
        out.push(format!("{t} is already meshed ({m}); mesh.delete first"));
    }
    for &f in view.volume_faces(t) {
        for inc in view.coboundary(f) {
            let other = inc.cell;
            if other != t
                && view.dim_of(other) == Some(Dim::Volume)
                && targets.binary_search(&other).is_err()
                && let Some(m) = meshes.mesh_of(other)
            {
                out.push(format!(
                    "{t} shares {f} with {other}, already meshed ({m}); \
                     mesh.delete first or mesh them together"
                ));
            }
        }
        // A face of this volume that a surface mesh owns would be meshed twice.
        if let Some(m) = meshes.mesh_of(f) {
            out.push(format!("{t} has a face in a surface mesh: {f} is in {m}; mesh.delete first"));
        }
    }
}

/// The mesh that covers face `g`: an entry that selects it, or one that selects a volume
/// bounded by it.
fn face_mesh(meshes: &MeshLayer, view: &dyn TopologyView, g: EntityId) -> Option<EntityId> {
    meshes
        .mesh_of(g)
        .or_else(|| view.coboundary(g).iter().filter(|i| view.dim_of(i.cell) == Some(Dim::Volume)).find_map(|i| meshes.mesh_of(i.cell)))
}

fn face_guards(meshes: &MeshLayer, view: &dyn TopologyView, targets: &[EntityId], f: EntityId, out: &mut Vec<String>) {
    if let Some(m) = meshes.mesh_of(f) {
        out.push(format!("{f} is already meshed ({m}); mesh.delete first"));
    }
    for inc in view.coboundary(f) {
        if view.dim_of(inc.cell) == Some(Dim::Volume)
            && let Some(m) = meshes.mesh_of(inc.cell)
        {
            out.push(format!("{f} bounds {}, already meshed ({m}); mesh.delete first", inc.cell));
        }
    }
    // Q13: a neighbour across an edge that is meshed elsewhere would leave two unrelated
    // node sets on the shared edge.
    let mut seen = std::collections::BTreeSet::new();
    let mut edges: Vec<EntityId> = view.face_edges(f).to_vec();
    edges.sort_unstable();
    edges.dedup();
    for e in edges {
        for inc in view.coboundary(e) {
            let g = inc.cell;
            if g == f || view.dim_of(g) != Some(Dim::Face) || targets.binary_search(&g).is_ok() || !seen.insert(g) {
                continue;
            }
            if let Some(m) = face_mesh(meshes, view, g) {
                out.push(format!(
                    "{f} shares {e} with {g}, meshed in {m}; mesh them together in one \
                     mesh.run, or mesh.delete {m} first"
                ));
            }
        }
    }
}

/// Rough cell count of a face run (not upper-leaning: W6-5 EST proposes `Driver::estimate_face_cells`,
/// see `sm-scheme-api` DESIGN.md): per face, the square of the geometric mean of the solved
/// counts of its edges (exact for a structured quad face). Edges not in the plan are skipped; a
/// face with none falls back to the mean over the whole plan. Like the volume estimate, it only
/// guards against runaway requests.
pub(crate) fn estimate_face_cells(plan: &Plan, view: &dyn TopologyView, faces: &[EntityId]) -> f64 {
    let geo = |counts: &mut dyn Iterator<Item = u32>| -> Option<f64> {
        let (mut sum, mut n) = (0.0_f64, 0usize);
        for c in counts {
            sum += f64::from(c.max(1)).fm_ln();
            n += 1;
        }
        (n > 0).then(|| (sum / n as f64).fm_exp().powi(2))
    };
    let mut total = 0.0;
    for &f in faces {
        let mut edges: Vec<EntityId> = view.face_edges(f).to_vec();
        edges.sort_unstable();
        edges.dedup();
        let est = geo(&mut edges.iter().filter_map(|&e| plan.intervals(e))).or_else(|| geo(&mut plan.intervals.iter().map(|p| p.1)));
        total += est.unwrap_or(0.0);
    }
    total
}

/// Volumes whose interval request cannot reach a face run: the planner puts a volume's request
/// on the edges of the volumes in the run, so for faces only it is ignored. Returns the volumes
/// bounding a target face that has no request of its own (on it or on its edges) but whose
/// volume has one.
pub(crate) fn ignored_volume_requests(view: &dyn TopologyView, intent: &MeshIntent, faces: &[EntityId]) -> Vec<EntityId> {
    let has = |id: &EntityId| intent.entities.get(id).is_some_and(|e| e.intervals.is_some());
    let mut out = Vec::new();
    for &f in faces {
        if has(&f) || view.face_edges(f).iter().any(has) {
            continue;
        }
        for inc in view.coboundary(f) {
            if view.dim_of(inc.cell) == Some(Dim::Volume) && has(&inc.cell) {
                out.push(inc.cell);
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// A built size field, shared between the ops of one session through the derived cache.
pub(crate) type SharedField = Arc<Option<Box<dyn SizeField>>>;

/// What [`size_field`] needs to share a built field between ops: the state (its model layer
/// keys the field) and the session's derived cache.
#[derive(Clone, Copy)]
pub(crate) struct FieldCx<'a> {
    pub state: &'a State,
    pub derived: &'a DerivedCache,
}

/// Rough size of a cached field in the derived cache's accounting (fields hold a feature index).
const FIELD_CACHE_BYTES: usize = 32 << 20;

/// `targets` as the builder should see them: empty (the whole model) when they are every volume
/// and every face and edge of the model belongs to one of them, which is the region an empty
/// target list gathers (`sm_sizing`'s `gather`). Two calls that mean the same region then share
/// one cache key (`mesh.default_size` validates with the whole model, `mesh.auto` and `mesh.run`
/// name its volumes).
fn region_of<'t>(view: &dyn TopologyView, targets: &'t [EntityId]) -> &'t [EntityId] {
    let vols = view.cells(Dim::Volume);
    if targets.is_empty() || targets.len() != vols.len() || targets.iter().any(|t| t.kind() != EntityKind::TopoVolume) {
        return targets;
    }
    let mut sorted = targets.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut all = vols.to_vec();
    all.sort_unstable();
    if sorted != all {
        return targets;
    }
    let mut faces: Vec<EntityId> = targets.iter().flat_map(|&v| view.volume_faces(v).iter().copied()).collect();
    faces.sort_unstable();
    faces.dedup();
    let mut edges: Vec<EntityId> = faces.iter().flat_map(|&f| view.face_edges(f).iter().copied()).collect();
    edges.sort_unstable();
    edges.dedup();
    if faces.len() == view.cells(Dim::Face).len() && edges.len() == view.cells(Dim::Edge).len() { &[] } else { targets }
}

/// The size field of the intent's default sizing, if any. With `cx` the field is built once per
/// (model state, sizing spec, region): a pure function of those, kept in the derived cache for
/// the next op that asks (`mesh.default_size`, `mesh.auto`, `mesh.run`, `mesh.plan`). The builder
/// gets `targets` as given; `region_of` only decides which calls share an entry.
pub(crate) fn size_field(
    cfg: &MesherConfig,
    intent: &MeshIntent,
    view: &dyn TopologyView,
    targets: &[EntityId],
    cx: Option<FieldCx<'_>>,
) -> Result<SharedField, OpError> {
    let Some(spec) = &intent.defaults.sizing else {
        return Ok(Arc::new(None));
    };
    cached_field(cfg, spec, view, targets, cx).map_err(|e| match e {
        FieldError::Scheme(e) => failed(e),
        FieldError::Op(e) => e,
    })
}

/// Why [`cached_field`] failed.
pub(crate) enum FieldError {
    Scheme(SchemeError),
    Op(OpError),
}

impl From<sm_op_api::CacheError> for FieldError {
    fn from(e: sm_op_api::CacheError) -> Self {
        FieldError::Op(e.into())
    }
}

/// [`size_field`] for a given spec; the error is not mapped.
pub(crate) fn cached_field(
    cfg: &MesherConfig,
    spec: &SizingSpec,
    view: &dyn TopologyView,
    targets: &[EntityId],
    cx: Option<FieldCx<'_>>,
) -> Result<SharedField, FieldError> {
    let region = region_of(view, targets);
    let _t = crate::timing::timer("size_field", "build");
    let build = || cfg.build_size_field(view, targets, spec).map_err(FieldError::Scheme);
    let Some(cx) = cx else {
        return build().map(Arc::new);
    };
    let params = serde_json::json!({"spec": spec, "region": region});
    let key = cx.state.cache_key("mesher.size_field", &[sm_op_api::names::MODEL], &params).map_err(FieldError::Op)?;
    if let Some(hit) = cx.derived.get::<Option<Box<dyn SizeField>>>("mesher.size_field", key) {
        crate::timing::note("size_field", "cache hit");
        return Ok(hit);
    }
    let built = Arc::new(build()?);
    cx.derived.insert_sized("mesher.size_field", key, Arc::clone(&built), FIELD_CACHE_BYTES)?;
    Ok(built)
}

/// The driver `mesh.run` and `mesh.plan` share (replan budget `16 + 2 * n_targets`). A face run checks its own budget (the driver's
/// estimate counts volumes), so the driver's is off for it. `max_cells` is the cell budget in
/// force ([`budget_of`]).
pub(crate) fn make_driver<'a>(
    cfg: &'a MesherConfig,
    field: Option<&'a dyn SizeField>,
    faces: bool,
    n_targets: usize,
    max_cells: u64,
) -> Driver<'a> {
    let mut driver = Driver::new(cfg.registry(), cfg.solver(), cfg.picker());
    driver.size = field;
    // The planner's per-edge goals run on the pool (W6-2 API item 2); the plan is bit-identical.
    driver.exec = Some(&RayonExec);
    driver.options = DriverOptions::new()
        .with_max_cells(max_cells)
        .with_max_replans(crate::auto::replan_budget(n_targets))
        .with_cascade(cfg.cascade())
        .with_instances(cfg.instances())
        .with_instance_field_tol(cfg.instance_field_tol());
    if faces {
        driver.options.max_cells = None;
    }
    driver
}

impl TypedOp for MeshRun {
    const NAME: &'static str = "mesh.run";
    const IMPL_VERSION: u32 = 2;
    const OUTPUTS: &'static [OutputRole] = RUN_OUTPUTS;

    fn reads(&self, state: &State) -> Uses {
        uses::run_uses(state, &self.targets, true)
    }

    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let targets = live_targets(ctx, &self.targets, &[EntityKind::TopoVolume, EntityKind::TopoFace])?;
        let faces = faces_mode(&targets)?;
        if faces && self.conform.is_some() {
            return Err(OpError::Invalid("mesh.run conform: volume runs only (it protects the walls of tet meshes)".into()));
        }
        if self.conform.as_ref().is_some_and(|c| c.max_rounds > 20) {
            return Err(OpError::Invalid("mesh.run conform: max_rounds must be at most 20".into()));
        }
        // Borrows of the ctx are exclusive: take Arc-cheap clones of what we read, then write.
        let cfg = ctx.service::<MesherConfig>()?.clone();
        let model = ctx.layer::<ModelLayer>()?.clone();
        let mut intent = ctx.layer::<IntentLayer>()?.intent().clone();
        // The `polyhedron` scheme: tets from `tetmesh`, then the dual (volumes only).
        let mut dual = None;
        if !faces && let Some((lowered, d)) = crate::polyscheme::lower(&intent, &targets)? {
            intent = lowered;
            dual = Some(d);
        }
        let alloc0 = ctx.layer::<MeshLayer>()?.alloc().clone();
        {
            let meshes = ctx.layer::<MeshLayer>()?;
            if let Some(first) = run_guards(meshes, model.topo(), &targets, faces).into_iter().next() {
                return Err(OpError::Invalid(first));
            }
        }
        ctx.step(0, 3, "planning")?;
        if faces {
            let ignored = ignored_volume_requests(model.topo(), &intent, &targets);
            if !ignored.is_empty() {
                ctx.warn(
                    "mesh.volume_request_ignored",
                    "mesh.run on faces: the size or interval count set on the volume does not \
                     apply to a face-only run; set it on the faces or their edges",
                    &ignored,
                );
            }
        }

        let budget = budget_of(&cfg, ctx.layer::<IntentLayer>()?);
        // `mesh.auto` may have left the finished scratch mesh of exactly this state and these
        // targets (see `reuse`); the slot is always emptied, so a stale mesh never lingers.
        let hit = crate::reuse::claim(&cfg, ctx.state(), &targets, faces, &alloc0, budget, dual.is_none() && self.conform.is_none())?;
        let (out, alloc) = if let Some(h) = hit {
            if let Some(msg) = cfg
                .ungraded_simplex_warning(intent.defaults.sizing.as_ref(), h.meshed.plan.problem.targets.iter().map(|t| t.scheme.as_str()))
            {
                ctx.warn("mesh.ungraded_simplex", msg, &targets);
            }
            (h.meshed, h.alloc)
        } else {
            let field = {
                let _t = crate::timing::timer("mesh.run", "size_field");
                size_field(&cfg, &intent, model.topo(), &targets, Some(FieldCx { state: ctx.state(), derived: ctx.derived() }))?
            };
            let driver = make_driver(&cfg, (*field).as_deref(), faces, targets.len(), budget).with_cancel(ctx.scope());
            let input = MeshInput::new(model.topo(), model.model(), &WholeFaces, &targets);
            // Plan once; the driver enforces the cell budget on this plan and every re-plan
            // (volumes), or we do for the first plan (faces).
            let plan = {
                let _t = crate::timing::timer("mesh.run", "plan");
                driver.plan(&input, &intent).map_err(|e| failed_in(e, &cfg))?
            };
            if faces {
                let cells = estimate_face_cells(&plan, model.topo(), &targets);
                if cells > budget as f64 {
                    return Err(failed_in(SchemeError::OverBudget { cells, max: budget }, &cfg));
                }
            }
            if let Some(msg) =
                cfg.ungraded_simplex_warning(intent.defaults.sizing.as_ref(), plan.problem.targets.iter().map(|t| t.scheme.as_str()))
            {
                ctx.warn("mesh.ungraded_simplex", msg, &targets);
            }
            let builder = if faces { MeshBuilder::surface() } else { MeshBuilder::new() };
            // Work on a copy of the allocator; the layer only advances on success.
            let mut alloc = alloc0.clone();
            let mut out = {
                let _t = crate::timing::timer("mesh.run", "generate");
                driver.mesh_from_plan(&input, &intent, plan, &RayonExec, builder, &mut alloc).map_err(|e| failed_in(e, &cfg))?
            };
            if let Some(c) = &self.conform {
                let kept = conform_loop(
                    &cfg,
                    model.topo(),
                    &input,
                    &intent,
                    &targets,
                    (*field).as_deref(),
                    c,
                    out,
                    alloc,
                    &alloc0,
                    ctx.scope(),
                    budget,
                )?;
                (out, alloc) = (kept.mesh, kept.alloc);
                let report = kept.report;
                if kept.residual {
                    ctx.warn("mesh.run.conform_residual", report.clone(), &targets);
                }
                if let Some((code, message)) = kept.remesh_error {
                    ctx.info(
                        "mesh.run.conform_remesh_failed",
                        format!("conform: a refinement re-mesh failed ({code}: {message}); the best earlier round is kept"),
                        &targets,
                    );
                }
                ctx.info("mesh.run.conform", report, &targets);
            }
            (out, alloc)
        };
        ctx.step(2, 3, "committing")?;

        // INT-7: the schemes' located diagnostics ride on the (unhashed) entry, not the plan:
        // the plan reproduces its mesh exactly and a derived mesh does not inherit the notes.
        let notes = out.patches.notes();
        let mut entry = MeshEntry::new(Box::new(out.finished.mesh), targets, Some(out.plan), model.hash_quanta());
        entry.notes = notes;
        match dual {
            None => insert_mesh(ctx, entry, &alloc0, alloc, "mesh"),
            Some(dual) => {
                let source = entry.mesh().mesh_id();
                insert_scratch(ctx, entry, &alloc0, alloc)?;
                dualize_in_place(ctx, &model, source, dual)
            }
        }
    }
}

type Meshed = sm_scheme_api::Meshed<sm_mesh::Mesh>;

/// What [`conform_loop`] keeps: the best mesh and its allocator, whether encroached wall
/// triangles remain, the JSON report and the `(code, message)` of a failed re-mesh, if any.
struct ConformKept {
    mesh: Meshed,
    alloc: SerialAlloc,
    residual: bool,
    report: String,
    remesh_error: Option<(String, String)>,
}

/// The CONFORM-B loop: measure, refine around the encroached wall triangles, mesh again; keep
/// the round with the fewest encroached triangles. Returns the kept mesh, its allocator and the
/// JSON report. A failed re-mesh ends the loop (the kept mesh stands) and is named in the report.
#[allow(clippy::too_many_arguments)]
fn conform_loop(
    cfg: &MesherConfig,
    view: &dyn TopologyView,
    input: &MeshInput<'_>,
    intent: &MeshIntent,
    targets: &[EntityId],
    user: Option<&dyn SizeField>,
    c: &Conform,
    first: Meshed,
    first_alloc: SerialAlloc,
    alloc0: &SerialAlloc,
    cancel: ApplyCtxScope<'_>,
    budget: u64,
) -> Result<ConformKept, OpError> {
    let measure = |m: &Meshed, round: u32, pts: usize| {
        let mesh: &dyn MeshRead = &m.finished.mesh;
        let (w, i, s) = encroachment(mesh);
        let rep = RoundReport {
            round,
            cells: mesh.count(MeshEntityKind::Cell),
            nodes: mesh.count(MeshEntityKind::Vertex),
            encroached: w + i,
            encroached_by_wall_node: w,
            encroached_by_interior_node: i,
            refinement_points: pts,
        };
        (rep, s)
    };
    let h_cap = longest_boundary_edge(&first.finished.mesh);
    let (rep0, mut samples) = measure(&first, 0, 0);
    let mut best = (first, first_alloc);
    let mut best_count = rep0.encroached;
    let (mut best_round, mut count) = (0u32, rep0.encroached);
    let mut rounds = vec![rep0];
    let mut points: Vec<Sample> = Vec::new();
    let max_points = cfg.max_refine_points();
    let mut cap_reached = false;
    let mut remesh_error: Option<(String, String)> = None;
    let mut stop = if count == 0 {
        "clean"
    } else if c.protect {
        "max_rounds"
    } else {
        "protect_off"
    };
    for r in 1..=if c.protect { c.max_rounds } else { 0 } {
        if count == 0 {
            break;
        }
        if points.len() + samples.len() > max_points {
            stop = "refinement_point_cap";
            cap_reached = true;
            break;
        }
        points.append(&mut samples);
        let arr: Vec<serde_json::Value> = points.iter().map(|(p, h)| serde_json::json!([[p[0], p[1], p[2]], h])).collect();
        let spec = SizingSpec::Function {
            name: "point".to_owned(),
            params: Params(serde_json::json!({"points": arr, "h_max": h_cap, "grade": REFINE_GRADE})),
        };
        let Some(pf) = cfg.build_size_field(view, targets, &spec).map_err(failed)? else {
            return Err(OpError::Invalid("mesh.run conform: the `point` size function is not available in this build".into()));
        };
        let combined = MinField(user, &*pf);
        let driver = make_driver(cfg, Some(&combined), false, targets.len(), budget).with_cancel(cancel);
        let mut alloc = alloc0.clone();
        let again =
            driver.plan(input, intent).and_then(|p| driver.mesh_from_plan(input, intent, p, &RayonExec, MeshBuilder::new(), &mut alloc));
        let m = match again {
            Ok(m) => m,
            Err(e) => {
                // The kept mesh stands; the error is named in the report and a diagnostic.
                let oe = failed(e);
                if matches!(oe, OpError::Cancelled) {
                    return Err(oe);
                }
                let code = oe.refusal().map_or_else(|| oe.code().to_owned(), |r| r.code.to_string());
                let message = oe.detail().map_or_else(|| oe.to_string(), str::to_owned);
                remesh_error = Some((code, message));
                stop = "remesh_failed";
                break;
            }
        };
        let (rep, s) = measure(&m, r, points.len());
        count = rep.encroached;
        samples = s;
        rounds.push(rep);
        if count < best_count {
            best_count = count;
            best_round = r;
            best = (m, alloc);
        }
    }
    if count == 0 {
        stop = "clean";
    }
    let report = serde_json::json!({
        "protect": c.protect,
        "max_rounds": c.max_rounds,
        "kept_round": best_round,
        "encroached_before": rounds[0].encroached,
        "encroached_after": best_count,
        "stop": stop,
        "refinement_points": points.len(),
        "point_cap": max_points,
        "point_cap_reached": cap_reached,
        "remesh_error": remesh_error.as_ref().map(|(c, m)| serde_json::json!({"code": c, "message": m})),
        "residual": best_count > 0 && c.protect,
        "rounds": rounds,
    });
    Ok(ConformKept { mesh: best.0, alloc: best.1, residual: best_count > 0 && c.protect, report: report.to_string(), remesh_error })
}

/// [`insert_mesh`] without an output role: the tet mesh of a `polyhedron` run is adopted (so
/// the ids and the allocator advance exactly as for a stand-alone `mesh.run`) and retired again
/// by [`dualize_in_place`]; the delta's `mesh` role holds the polyhedral mesh only.
fn insert_scratch(ctx: &mut ApplyCtx<'_>, entry: MeshEntry, before: &SerialAlloc, after: SerialAlloc) -> Result<(), OpError> {
    let id = entry.mesh().mesh_id();
    ctx.layer::<MeshLayer>()?.check_insert(id, &entry, &after)?;
    for (kind, next) in after.state() {
        let first = before.next_serial(kind);
        if next <= first {
            continue;
        }
        if kind == EntityKind::Mesh {
            let ids: Vec<EntityId> = (first..next).filter_map(|s| EntityId::new(kind, s)).collect();
            ctx.adopt(&ids)?;
        } else {
            ctx.adopt_range(EntityId::new(kind, first).ok_or(OpError::IdExhausted)?, next - first)?;
        }
    }
    ctx.layer_mut::<MeshLayer>()?.insert(id, entry, after)?;
    Ok(())
}

/// The second half of a `polyhedron` run: what `mesh.to_poly(keep_source: false)` does to the
/// tet mesh `source` just inserted (same allocator use, same entry fields, same succession), so
/// the layer ends byte-identical to `tetmesh` run, then that op.
fn dualize_in_place(ctx: &mut ApplyCtx<'_>, model: &ModelLayer, source: EntityId, dual: DualPoints) -> Result<(), OpError> {
    let (host, selection, plan, quanta, stale, alloc0) = {
        let layer = ctx.layer::<MeshLayer>()?;
        let e = layer.get(source).ok_or(OpError::UnknownEntity(source))?;
        (e.mesh.clone(), e.selection.clone(), e.plan.clone(), e.quanta, e.stale, layer.alloc().clone())
    };
    ctx.step(2, 4, "dualizing")?;
    let mut alloc = alloc0.clone();
    let (fin, _report) = sm_poly::dualize(
        host.as_read(),
        &PolyOptions::new().with_all_polyhedra(true).with_dual(dual),
        &TopologyResolver(model.topo()),
        MeshBuilder::new(),
        &mut alloc,
    )
    .map_err(sm_poly::poly_error_to_op)?;
    let new = fin.mesh.mesh_id();
    let mut entry = MeshEntry::new(Box::new(fin.mesh), selection, None, quanta);
    entry.plan = plan;
    entry.stale = stale;
    entry.derived_from = Some(source);
    insert_mesh(ctx, entry, &alloc0, alloc, "mesh")?;
    ctx.record_successors(source, &[new])?;
    retire_mesh(ctx, source)
}

/// `mesh.delete`: delete meshes and retire every id they own.
///
/// Name the meshes (`meshes`) or the volumes or faces they were generated for (`targets`);
/// exactly one of the two. Every `Mesh*` id of each mesh is retired, so the live entity counts return to what
/// they were before `mesh.run`. Fails, changing nothing, if a named mesh does not exist or a
/// target has no mesh.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MeshDelete {
    /// The meshes to delete.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-entity-kind" = ["Mesh"]))]
    pub meshes: Option<Vec<EntityId>>,
    /// Delete the meshes of these volumes or faces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-entity-kind" = ["TopoVolume", "TopoFace"]))]
    pub targets: Option<Vec<EntityId>>,
}

impl TypedOp for MeshDelete {
    const NAME: &'static str = "mesh.delete";
    const NO_OUTPUTS: bool = true;

    fn reads(&self, state: &State) -> Uses {
        uses::delete_uses(state, self.meshes.as_deref(), self.targets.as_deref())
    }

    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let mut meshes: Vec<EntityId> = match (&self.meshes, &self.targets) {
            (Some(ms), None) => {
                for &m in ms {
                    if m.kind() != EntityKind::Mesh {
                        return Err(OpError::Invalid(format!("{m} is not a Mesh")));
                    }
                }
                ms.clone()
            }
            (None, Some(ts)) => {
                let layer = ctx.layer::<MeshLayer>()?;
                let mut v = Vec::with_capacity(ts.len());
                for &t in ts {
                    v.push(layer.mesh_of(t).ok_or_else(|| OpError::Invalid(format!("{t} has no mesh")))?);
                }
                v
            }
            _ => {
                return Err(OpError::Invalid("give exactly one of `meshes` and `targets`".into()));
            }
        };
        if meshes.is_empty() {
            return Err(OpError::Invalid("nothing to delete".into()));
        }
        meshes.sort_unstable();
        meshes.dedup();
        for m in meshes {
            retire_mesh_bulk(ctx, m)?;
        }
        Ok(())
    }
}

/// Same contract as `sm_layer_api::retire_mesh` (retires the `Mesh` id and every vertex,
/// edge, face, cell and set id of the mesh), but retires consecutive id runs with
/// [`ApplyCtx::retire_range`]. State hash and `Delta::removed` are identical to the per-id path.
fn retire_mesh_bulk(ctx: &mut ApplyCtx<'_>, mesh: EntityId) -> Result<(), OpError> {
    let ids = {
        let entry = ctx.layer::<MeshLayer>()?.get(mesh).ok_or(OpError::UnknownEntity(mesh))?;
        let m: &dyn MeshRead = entry.mesh();
        let mut ids = vec![mesh];
        for kind in [MeshEntityKind::Vertex, MeshEntityKind::Edge, MeshEntityKind::Face, MeshEntityKind::Cell] {
            ids.extend((0..m.count(kind)).map(|i| m.id(kind, i as u32)));
        }
        ids.extend(m.sets().iter().map(|s| s.id));
        ids.sort_unstable();
        ids.dedup();
        ids
    };
    // Maximal consecutive runs of one kind.
    let mut runs: Vec<(EntityId, u64)> = Vec::new();
    for &id in &ids {
        match runs.last_mut() {
            Some((first, n)) if first.kind() == id.kind() && first.serial() + *n == id.serial() => {
                *n += 1;
            }
            _ => runs.push((id, 1)),
        }
    }
    // A dead id fails the op, and the engine then discards the whole scratch state.
    ctx.layer_mut::<MeshLayer>()?.remove(mesh);
    for (first, n) in runs {
        ctx.retire_range(first, n)?;
    }
    Ok(())
}

#[cfg(test)]
mod non_manifold_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use sm_core::{EntityId, EntityKind};
    use sm_scheme_api::{Attempt, FailureKind, GenerateFailure, Phase, SchemeName, Target};
    use sm_scheme_tet::TetError;

    fn face() -> EntityId {
        EntityId::new(EntityKind::TopoFace, 7).expect("id")
    }

    /// W6-BL-8: a cancelled driver is a cancelled op; the other errors keep their kinds.
    #[test]
    fn cancelled_maps_to_cancelled_and_nothing_else_does() {
        assert!(matches!(failed(SchemeError::Cancelled), OpError::Cancelled));
        assert!(matches!(failed(SchemeError::Input("x".into())), OpError::Invalid(_)));
        assert!(matches!(failed(SchemeError::OverBudget { cells: 2.0, max: 1 }), OpError::Invalid(_)));
    }

    fn msg() -> String {
        format!("{} on {}; suggested action: remesh", TetError::NonManifold { edge: [3, 9] }, face())
    }

    /// The refusal as the op reports it: kind `Failed` (legacy `code()`), typed code, same text.
    fn refused(e: OpError) -> (String, String) {
        assert_eq!(e.code(), "failed");
        let r = e.refusal().expect("typed refusal");
        assert_eq!(r.kind, sm_op_api::RefusalKind::Failed);
        assert_eq!(e.to_string(), format!("{}: {}", r.code, r.message));
        (r.code.to_string(), r.message.clone())
    }

    #[test]
    fn a_non_manifold_refusal_gets_the_geometry_code_and_names_the_face() {
        let g = GenerateFailure::new(Target::Volume(face()), "tetmesh", FailureKind::Geometry, msg()).with_code(NON_MANIFOLD_CODE);
        let a = Attempt::new(Target::Volume(face()), SchemeName::new("tetmesh"), Phase::Generate, FailureKind::Geometry, msg())
            .with_code(NON_MANIFOLD_CODE);
        let nas = SchemeError::NoApplicableScheme { target: Target::Volume(face()), tried: vec![a], imposed_by: vec![] };
        for e in [SchemeError::Generate(g), nas] {
            let (code, m) = refused(failed(e));
            assert_eq!(code, "mesh.non_manifold_surface");
            assert_eq!(m, msg());
            assert!(m.contains("TopoFace#7") && m.contains("[3, 9]"), "{m}");
        }
    }

    #[test]
    fn the_code_is_listed_in_errors_md() {
        assert!(include_str!("../ERRORS.md").contains("| `mesh.non_manifold_surface` |"));
    }

    #[test]
    fn the_code_alone_is_enough() {
        // Other scheme name, other kind and unrelated text: only the code decides.
        let g = GenerateFailure::new(Target::Volume(face()), "other", FailureKind::Internal, "boom").with_code(NON_MANIFOLD_CODE);
        let (code, m) = refused(failed(SchemeError::Generate(g)));
        assert_eq!((code.as_str(), m.as_str()), ("mesh.non_manifold_surface", "boom"));
        let a = Attempt::new(Target::Volume(face()), SchemeName::new("other"), Phase::Generate, FailureKind::Rejected, "x")
            .with_code(NON_MANIFOLD_CODE);
        let e = SchemeError::ReplanLimit { attempts: vec![a] };
        assert_eq!(refused(failed(e)).1, "x");
    }

    #[test]
    fn the_same_text_without_the_code_is_not_non_manifold() {
        let g = GenerateFailure::new(Target::Volume(face()), "tetmesh", FailureKind::Geometry, msg());
        let a = Attempt::new(Target::Volume(face()), SchemeName::new("tetmesh"), Phase::Generate, FailureKind::Geometry, msg());
        let nas = SchemeError::NoApplicableScheme { target: Target::Volume(face()), tried: vec![a], imposed_by: vec![] };
        for e in [SchemeError::Generate(g), nas] {
            let err = failed(e);
            assert!(err.refusal().is_none(), "{err}");
            assert!(matches!(err, OpError::Failed(_)), "{err}");
            assert!(!err.to_string().starts_with("mesh.non_manifold_surface"), "{err}");
        }
    }

    #[test]
    fn other_failures_keep_their_message() {
        let g = GenerateFailure::new(Target::Volume(face()), "tetmesh", FailureKind::Internal, "boom");
        let OpError::Failed(m) = failed(SchemeError::Generate(g)) else { panic!("expected Failed") };
        assert!(!m.contains("mesh.non_manifold_surface"), "{m}");
        let a = Attempt::new(Target::Volume(face()), SchemeName::new("tetmesh"), Phase::Generate, FailureKind::Quality, "no");
        let nas = SchemeError::NoApplicableScheme { target: Target::Volume(face()), tried: vec![a], imposed_by: vec![] };
        let OpError::Failed(m) = failed(nas) else { panic!("expected Failed") };
        assert!(!m.contains("mesh.non_manifold_surface"), "{m}");
    }

    /// W6-0b part 2: the tet scheme's other user-fixable codes reach `data.refusal` the same way,
    /// whether they end the run or sit on a passed-over attempt.
    #[test]
    fn the_tet_user_codes_reach_the_refusal() {
        for code in ["mesh.coordinate_range", "mesh.steiner_budget", "mesh.boundary_recovery"] {
            let g = GenerateFailure::new(Target::Volume(face()), "tetmesh", FailureKind::Geometry, "why").with_code(code);
            let a = Attempt::new(Target::Volume(face()), SchemeName::new("tetmesh"), Phase::Generate, FailureKind::Geometry, "why")
                .with_code(code);
            let nas = SchemeError::NoApplicableScheme { target: Target::Volume(face()), tried: vec![a], imposed_by: vec![] };
            for e in [SchemeError::Generate(g), nas] {
                assert_eq!(refused(failed(e)), (code.to_owned(), "why".to_owned()));
            }
            assert!(include_str!("../ERRORS.md").contains(&format!("| `{code}` |")), "{code} in ERRORS.md");
        }
    }

    /// A non-manifold shell wins over the other codes; a fallback code (`mesh.pave_budget`) and the
    /// internal `mesh.cancelled` stay on their attempts and the run keeps its uncoded `Failed`.
    #[test]
    fn non_manifold_wins_and_fallback_codes_stay_uncoded() {
        let at = |code: &'static str, m: &str| {
            Attempt::new(Target::Volume(face()), SchemeName::new("tetmesh"), Phase::Generate, FailureKind::Geometry, m).with_code(code)
        };
        let tried = vec![at("mesh.steiner_budget", "budget"), at(NON_MANIFOLD_CODE, "shell")];
        let nas = SchemeError::NoApplicableScheme { target: Target::Volume(face()), tried, imposed_by: vec![] };
        assert_eq!(refused(failed(nas)).0, NON_MANIFOLD_CODE);
        for code in ["mesh.pave_budget", "mesh.cancelled"] {
            let nas = SchemeError::NoApplicableScheme { target: Target::Volume(face()), tried: vec![at(code, "x")], imposed_by: vec![] };
            let err = failed(nas);
            assert!(err.refusal().is_none() && matches!(err, OpError::Failed(_)), "{code}: {err}");
        }
    }
}
