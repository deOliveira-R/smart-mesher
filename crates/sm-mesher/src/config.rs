//! The mesher service injected by the distribution.

use std::sync::{Arc, Mutex};

use sm_core::EntityId;
use sm_scheme_api::{
    CornerPicker, IntervalSolver, ReferenceCornerPicker, ReferenceIntervalSolver, RequestCascade, SchemeError, SchemeRegistry, SizeField,
    SizingSpec,
};
use sm_topo_api::TopologyView;

use crate::auto::{AutoStrategy, StrategyRegistry};

/// Builds a size field from a sizing spec (`None` for no field).
pub type SizeFieldFn = Arc<dyn Fn(&SizingSpec) -> Result<Option<Box<dyn SizeField>>, SchemeError> + Send + Sync>;

/// Builds a size field from a sizing spec with the model geometry in reach: the topology view and
/// the region's targets (volumes, faces or edges; empty means the whole model). Functions that
/// read the geometry (curvature) need it; the others ignore it.
pub type GeoSizeFieldFn =
    Arc<dyn Fn(&dyn TopologyView, &[EntityId], &SizingSpec) -> Result<Option<Box<dyn SizeField>>, SchemeError> + Send + Sync>;

/// Resolves `mesh.size {auto}` to a size for the targets at a factor (1..=10).
pub type AutoSizeFn = Arc<dyn Fn(&dyn TopologyView, &[EntityId], u32) -> Result<f64, String> + Send + Sync>;

/// Tells whether a sizing spec switches grading off (so a tet or tri mesh over it is at risk). The
/// predicate lives with the sizing functions; the mesher only asks.
pub type UngradedFn = Arc<dyn Fn(&SizingSpec) -> bool + Send + Sync>;

/// Schemes whose meshes are unstructured simplices, the ones an ungraded size field puts at risk.
const SIMPLEX_SCHEMES: [&str; 2] = ["tetmesh", "trimesh"];

/// The mesher service: scheme registry, solvers and sizing hooks, injected by the distribution.
#[derive(Clone)]
pub struct MesherConfig {
    registry: Arc<SchemeRegistry>,
    solver: Arc<dyn IntervalSolver>,
    picker: Arc<dyn CornerPicker>,
    size_fields: Option<SizeFieldFn>,
    geo_size_fields: Option<GeoSizeFieldFn>,
    auto_size: Option<AutoSizeFn>,
    ungraded: Option<UngradedFn>,
    max_cells: u64,
    max_cells_ceiling: u64,
    reuse: Option<Arc<ReuseSlot>>,
    instances: sm_scheme_api::InstanceMode,
    instance_field_tol: f64,
    max_refine_points: usize,
    cascade: RequestCascade,
    strategies: StrategyRegistry,
}

/// Default cell budget of [`MesherConfig::max_cells`].
pub const DEFAULT_MAX_CELLS: u64 = 20_000_000;

/// Default ceiling of the budget a script may set with `mesh.budget`
/// ([`MesherConfig::max_cells_ceiling`]).
pub const DEFAULT_MAX_CELLS_CEILING: u64 = 100_000_000;

/// The most cells of a scratch mesh `mesh.auto` keeps for the `mesh.run` that follows (larger
/// ones are dropped, and `mesh.run` meshes again, as it always did).
pub const REUSE_MAX_CELLS: usize = 8_000_000;

/// A scratch mesh `mesh.auto` made while choosing schemes, kept for the `mesh.run` that follows
/// it ([`MesherConfig::with_plan_reuse`]). `key` says which state and targets it was made for.
pub(crate) struct Reusable {
    pub key: sm_op_api::Hash256,
    /// The key of the `mesh.plan` query this scratch plan answers ([`crate::reuse::plan_key`]).
    pub plan_key: Option<sm_op_api::Hash256>,
    pub meshed: sm_scheme_api::Meshed<sm_mesh::Mesh>,
    pub alloc: sm_mesh_api::SerialAlloc,
}

/// One slot, shared by every clone of a [`MesherConfig`]; `mesh.run` always empties it.
#[derive(Default)]
pub(crate) struct ReuseSlot {
    kept: Mutex<Option<Reusable>>,
    hits: std::sync::atomic::AtomicU64,
    plan_hits: std::sync::atomic::AtomicU64,
}

impl ReuseSlot {
    /// A copy of the kept plan if it was made for the query with `plan_key`; the slot is left as it is.
    pub(crate) fn peek_plan(&self, plan_key: sm_op_api::Hash256) -> Option<sm_scheme_api::Plan> {
        let g = self.kept.lock().unwrap_or_else(|p| p.into_inner());
        let r = g.as_ref().filter(|r| r.plan_key == Some(plan_key))?;
        self.plan_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Some(r.meshed.plan.clone())
    }
    pub(crate) fn hit(&self) {
        self.hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    pub(crate) fn put(&self, r: Reusable) {
        *self.kept.lock().unwrap_or_else(|p| p.into_inner()) = Some(r);
    }
    pub(crate) fn take(&self) -> Option<Reusable> {
        self.kept.lock().unwrap_or_else(|p| p.into_inner()).take()
    }
}

impl MesherConfig {
    /// A config over `registry` with the reference solver and picker and no sizing hooks.
    pub fn new(registry: SchemeRegistry) -> Self {
        let mut strategies = StrategyRegistry::default();
        if crate::prism::supported_by(&registry) {
            strategies.insert(Arc::new(crate::prism::PrismStrategy::default()));
        }
        Self {
            registry: Arc::new(registry),
            solver: Arc::new(ReferenceIntervalSolver::default()),
            picker: Arc::new(ReferenceCornerPicker),
            size_fields: None,
            geo_size_fields: None,
            auto_size: None,
            ungraded: None,
            max_cells: DEFAULT_MAX_CELLS,
            max_cells_ceiling: DEFAULT_MAX_CELLS_CEILING,
            reuse: std::env::var("SM_MESHER_REUSE").map_or(true, |v| v != "0").then(Arc::default),
            instances: match std::env::var("SM_MESHER_INSTANCES").as_deref() {
                Ok("detect") => sm_scheme_api::InstanceMode::Detect,
                Ok("impose_by_shape") => sm_scheme_api::InstanceMode::ImposeByShape,
                _ => sm_scheme_api::InstanceMode::Off,
            },
            instance_field_tol: std::env::var("SM_MESHER_INSTANCE_FIELD_TOL")
                .ok()
                .and_then(|v| v.parse().ok())
                .filter(|t: &f64| t.is_finite() && *t >= 0.0)
                .unwrap_or(sm_scheme_api::instances::DEFAULT_FIELD_TOL),
            max_refine_points: crate::mesh_ops::MAX_REFINE_POINTS,
            cascade: RequestCascade::Firmness,
            strategies,
        }
    }

    /// Set the cell budget: `mesh.run` refuses a plan estimated above it (default
    /// [`DEFAULT_MAX_CELLS`]).
    #[must_use]
    pub fn with_max_cells(mut self, max_cells: u64) -> Self {
        self.max_cells = max_cells;
        self
    }

    /// Set the largest budget a script may ask for with `mesh.budget` (default
    /// [`DEFAULT_MAX_CELLS_CEILING`]). The budget in force is never above it. A ceiling below the
    /// default budget ([`max_cells`](Self::max_cells)) is raised to it.
    #[must_use]
    pub fn with_max_cells_ceiling(mut self, ceiling: u64) -> Self {
        self.max_cells_ceiling = ceiling;
        self
    }

    /// The largest budget `mesh.budget` accepts (at least [`max_cells`](Self::max_cells)).
    pub fn max_cells_ceiling(&self) -> u64 {
        self.max_cells_ceiling.max(self.max_cells)
    }

    /// Let `mesh.run` reuse the scratch mesh `mesh.auto` made, when nothing that feeds the plan
    /// changed in between (default on; the environment variable `SM_MESHER_REUSE=0` turns it off
    /// for configs built after it is set). The result is the same bytes either way: a hit skips
    /// work, nothing else. The kept mesh is one scratch mesh of at most [`REUSE_MAX_CELLS`]
    /// cells, held until the next `mesh.run` or `mesh.auto`.
    #[must_use]
    pub fn with_plan_reuse(mut self, on: bool) -> Self {
        self.reuse = on.then(Arc::default);
        self
    }

    /// Volume copy classes ([`sm_scheme_api::InstanceMode`]; default `Off`, or from the environment
    /// variable `SM_MESHER_INSTANCES` = `detect` for configs built after it is set). With `Detect`
    /// the planner finds the volumes that are translations of one another with equal plan rows and
    /// an equal size field, and the driver meshes each class from its root. The mesh a member gets
    /// equals a fresh generation (tests of `instances.rs`); `ImposeByShape` is deferred and a plan
    /// with it is a typed error.
    #[must_use]
    pub fn with_instances(mut self, mode: sm_scheme_api::InstanceMode) -> Self {
        self.instances = mode;
        self
    }

    /// Relative tolerance of the size-field equality of a strong volume class. Default 0: the sampled
    /// field values must be bit-equal (a larger tolerance copies members whose fresh mesh is not the
    /// translated root's on the wedge route, see `sm_scheme_api::instances::DEFAULT_FIELD_TOL`). The
    /// environment variable `SM_MESHER_INSTANCE_FIELD_TOL` sets it for a measurement.
    #[must_use]
    pub fn with_instance_field_tol(mut self, tol: f64) -> Self {
        self.instance_field_tol = tol;
        self
    }

    /// The volume copy mode in force.
    pub fn instances(&self) -> sm_scheme_api::InstanceMode {
        self.instances
    }

    /// The size-field tolerance of strong volume classes.
    pub fn instance_field_tol(&self) -> f64 {
        self.instance_field_tol
    }

    /// How many `mesh.run`s took a scratch mesh from `mesh.auto` instead of planning and meshing
    /// again (counted over every clone of this config; 0 when reuse is off).
    pub fn plan_reuse_hits(&self) -> u64 {
        self.reuse.as_ref().map_or(0, |r| r.hits.load(std::sync::atomic::Ordering::Relaxed))
    }

    /// How many `mesh.plan` queries were answered from the plan `mesh.auto` kept instead of planning
    /// again (counted over every clone of this config; 0 when reuse is off).
    pub fn plan_query_hits(&self) -> u64 {
        self.reuse.as_ref().map_or(0, |r| r.plan_hits.load(std::sync::atomic::Ordering::Relaxed))
    }

    pub(crate) fn reuse_slot(&self) -> Option<&Arc<ReuseSlot>> {
        self.reuse.as_ref()
    }

    /// Set the most refinement points `mesh.run` `conform` collects (default 20000). Past it
    /// the loop stops and its report says `point_cap_reached`.
    #[must_use]
    pub fn with_max_refine_points(mut self, n: usize) -> Self {
        self.max_refine_points = n;
        self
    }

    /// The most refinement points of the `conform` loop.
    pub fn max_refine_points(&self) -> usize {
        self.max_refine_points
    }

    /// Choose how interval requests from edges, faces and volumes cascade (default
    /// [`RequestCascade::Firmness`], Cubit's rule; [`RequestCascade::Level`] is the original
    /// edge-beats-face-beats-volume rule). With [`RequestCascade::Firmness`], `mesh.size` and
    /// `mesh.intervals` resolve "latest equally firm command wins" when they run, so the stored
    /// intent is order-free, and `mesh.run` plans with the same rule.
    #[must_use]
    pub fn with_cascade(mut self, cascade: RequestCascade) -> Self {
        self.cascade = cascade;
        self
    }

    /// The request cascade of `mesh.size`, `mesh.intervals` and `mesh.run`.
    pub fn cascade(&self) -> RequestCascade {
        self.cascade
    }

    /// Register an auto strategy (replacing one of the same name). `DefaultStrategy` is
    /// registered by [`MesherConfig::new`].
    #[must_use]
    pub fn with_strategy(mut self, s: Arc<dyn AutoStrategy>) -> Self {
        self.strategies.insert(s);
        self
    }

    /// The auto strategies `mesh.auto` can name.
    pub fn strategies(&self) -> &StrategyRegistry {
        &self.strategies
    }

    /// The cell budget of `mesh.run`.
    pub fn max_cells(&self) -> u64 {
        self.max_cells
    }

    /// Replace the interval solver.
    #[must_use]
    pub fn with_solver(mut self, solver: Box<dyn IntervalSolver>) -> Self {
        self.solver = Arc::from(solver);
        self
    }

    /// Replace the corner picker.
    #[must_use]
    pub fn with_picker(mut self, picker: Box<dyn CornerPicker>) -> Self {
        self.picker = Arc::from(picker);
        self
    }

    /// Set the size-field builder.
    #[must_use]
    pub fn with_size_fields(mut self, f: SizeFieldFn) -> Self {
        self.size_fields = Some(f);
        self
    }

    /// Set the geometry-aware size-field builder. It takes precedence over
    /// [`with_size_fields`](Self::with_size_fields) and must itself handle every spec the
    /// plain builder would (opt-in functions like `curvature` need the view).
    #[must_use]
    pub fn with_geo_size_fields(mut self, f: GeoSizeFieldFn) -> Self {
        self.geo_size_fields = Some(f);
        self
    }

    /// Set the automatic-size hook.
    #[must_use]
    pub fn with_auto_size(mut self, f: AutoSizeFn) -> Self {
        self.auto_size = Some(f);
        self
    }

    /// Set the ungraded-sizing check. With it, `mesh.auto` and `mesh.run` warn
    /// (`mesh.ungraded_simplex`) when a tet or tri scheme is used with a default sizing it flags.
    /// Without it nothing changes.
    #[must_use]
    pub fn with_ungraded_check(mut self, f: UngradedFn) -> Self {
        self.ungraded = Some(f);
        self
    }

    /// The warning text when `sizing` is flagged ungraded and `schemes` contains a tet or tri
    /// scheme; `None` otherwise (including when no check is configured). The text quotes no number.
    pub fn ungraded_simplex_warning<'a>(&self, sizing: Option<&SizingSpec>, schemes: impl IntoIterator<Item = &'a str>) -> Option<String> {
        let check = self.ungraded.as_ref()?;
        if !check(sizing?) || !schemes.into_iter().any(|s| SIMPLEX_SCHEMES.contains(&s)) {
            return None;
        }
        Some(
            "the default sizing has grading switched off (`grade: \"off\"`) and a tet or tri scheme is in use: \
             the size can jump between neighbouring regions, which risks poorly shaped or inverted simplices. \
             Leave `grade` at its default or set a grade factor to keep the size smooth"
                .into(),
        )
    }

    /// The scheme registry.
    pub fn registry(&self) -> &SchemeRegistry {
        &self.registry
    }

    /// The interval solver.
    pub fn solver(&self) -> &dyn IntervalSolver {
        &*self.solver
    }

    /// The corner picker.
    pub fn picker(&self) -> &dyn CornerPicker {
        &*self.picker
    }

    /// The plain size-field builder, if set.
    pub fn size_fields(&self) -> Option<&SizeFieldFn> {
        self.size_fields.as_ref()
    }

    /// The geometry-aware size-field builder, if set.
    pub fn geo_size_fields(&self) -> Option<&GeoSizeFieldFn> {
        self.geo_size_fields.as_ref()
    }

    /// Whether any size-field builder is configured.
    pub fn has_size_fields(&self) -> bool {
        self.size_fields.is_some() || self.geo_size_fields.is_some()
    }

    /// Build the field of `spec` over `targets` with the geometry-aware builder when set, else
    /// the plain one. `None` when no builder is configured or the spec builds no field.
    pub fn build_size_field(
        &self,
        view: &dyn TopologyView,
        targets: &[EntityId],
        spec: &SizingSpec,
    ) -> Result<Option<Box<dyn SizeField>>, SchemeError> {
        match (&self.geo_size_fields, &self.size_fields) {
            (Some(g), _) => g(view, targets, spec),
            (None, Some(f)) => f(spec),
            (None, None) => Ok(None),
        }
    }

    /// The automatic-size hook, if set.
    pub fn auto_size(&self) -> Option<&AutoSizeFn> {
        self.auto_size.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_cascade_is_firmness() {
        let cfg = MesherConfig::new(sm_scheme_api::stubs::registry());
        assert_eq!(cfg.cascade(), RequestCascade::Firmness);
    }

    #[test]
    fn config_builders_replace_the_defaults() {
        let cfg = MesherConfig::new(sm_scheme_api::stubs::registry());
        assert!(cfg.size_fields().is_none() && cfg.auto_size().is_none());
        let cfg = cfg
            .with_solver(Box::new(ReferenceIntervalSolver::default()))
            .with_picker(Box::new(ReferenceCornerPicker))
            .with_size_fields(Arc::new(|_| Ok(None)))
            .with_auto_size(Arc::new(|_, _, _| Ok(1.0)));
        assert!(cfg.size_fields().is_some() && cfg.auto_size().is_some());
        assert!(cfg.solver().solve(&[], &[]).is_ok());
        assert!(cfg.registry().auto(sm_scheme_api::SchemeDim::Volume).len() <= 16);
        // Cheap to clone and to share across threads.
        fn assert_service<T: Clone + Send + Sync + 'static>(_: &T) {}
        assert_service(&cfg);
    }
}
