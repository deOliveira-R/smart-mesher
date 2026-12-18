//! Ops that edit the `intent` layer: `mesh.size`, `mesh.intervals`, `mesh.scheme`,
//! `mesh.default_size`. None of them touches the model or the meshes.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sm_core::{EntityId, EntityKind};
use sm_layer_api::ModelLayer;
use sm_op_api::{ApplyCtx, OpError, State, TypedOp, Uses};
use sm_scheme_api::{
    Firm, Firmness, IntervalConstraint, IntervalRequest, Params, Rel, RequestCascade, SchemeChoice, SchemeDim, SizingSpec,
};
use sm_topo_api::{CellFlags, TopologyView};

use crate::config::MesherConfig;
use crate::intent_layer::IntentLayer;
use crate::mesh_ops::uses;

/// Firmness as spelled in op parameters (`"default" | "soft" | "hard"`).
///
/// Cubit's ladder is `default < soft < hard`: a request never overwrites a firmer one on the
/// same entity (the op keeps the firmer request and emits a `mesh.firmness_kept` warning).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum FirmnessArg {
    /// Set automatically; the solver treats a size as a real-valued goal.
    Default,
    /// A preference, kept unless it conflicts with a hard request.
    Soft,
    /// A requirement, never changed.
    Hard,
}

impl From<FirmnessArg> for Firmness {
    fn from(f: FirmnessArg) -> Self {
        match f {
            FirmnessArg::Default => Firmness::Default,
            FirmnessArg::Soft => Firmness::Soft,
            FirmnessArg::Hard => Firmness::Hard,
        }
    }
}

const SIZE_KINDS: [EntityKind; 3] = [EntityKind::TopoVolume, EntityKind::TopoFace, EntityKind::TopoEdge];

/// Live targets of one of `kinds`, sorted and de-duplicated (so parameter order never matters).
pub(crate) fn live_targets(ctx: &ApplyCtx<'_>, ids: &[EntityId], kinds: &[EntityKind]) -> Result<Vec<EntityId>, OpError> {
    if ids.is_empty() {
        return Err(OpError::Invalid("`targets` is empty".into()));
    }
    for &id in ids {
        ctx.require(id)?;
        if !kinds.contains(&id.kind()) {
            return Err(OpError::Invalid(format!("{id} is a {:?}; expected one of {kinds:?}", id.kind())));
        }
    }
    let mut v = ids.to_vec();
    v.sort_unstable();
    v.dedup();
    Ok(v)
}

fn dim_of(kind: EntityKind) -> SchemeDim {
    match kind {
        EntityKind::TopoEdge => SchemeDim::Curve,
        EntityKind::TopoFace => SchemeDim::Surface,
        _ => SchemeDim::Volume,
    }
}

fn scheme_err(e: sm_scheme_api::SchemeError) -> OpError {
    OpError::Invalid(e.to_string())
}

/// Install `req` on `id` unless a firmer request is already there. Returns whether it applied.
///
/// `level` is the firmness the request is compared at (normally `req.firmness`). A `mesh.size`
/// of `default` firmness (implicit or explicit) is stored as `default` but compared at `soft`, so it replaces a
/// `soft` count (the most recent command wins at the same level).
fn set_intervals(layer: &mut IntentLayer, id: EntityId, req: Firm<IntervalRequest>, level: Firmness) -> bool {
    let i = layer.intent_mut();
    if i.entities.get(&id).and_then(|e| e.intervals).is_some_and(|old| old.firmness > level) {
        return false;
    }
    i.set_intervals(id, req);
    true
}

/// Edges a request on `id` reaches (an edge, the edges of a face, the edges of a volume's
/// faces), ascending, without degenerate ones: what the planner puts the request on.
fn edges_of(topo: &dyn TopologyView, id: EntityId) -> Vec<EntityId> {
    let mut v: Vec<EntityId> = match id.kind() {
        EntityKind::TopoEdge => vec![id],
        EntityKind::TopoFace => topo.face_edges(id).to_vec(),
        EntityKind::TopoVolume => topo.volume_faces(id).iter().flat_map(|&f| topo.face_edges(f).iter().copied()).collect(),
        _ => Vec::new(),
    };
    v.retain(|e| !topo.flags(*e).contains(CellFlags::DEGENERATE));
    v.sort_unstable();
    v.dedup();
    v
}

/// Cascade level of an entity: edge beats face beats volume.
fn level_of(id: EntityId) -> u8 {
    match id.kind() {
        EntityKind::TopoEdge => 2,
        EntityKind::TopoFace => 1,
        _ => 0,
    }
}

/// Command-time half of [`RequestCascade::Firmness`] (decision 9, ruling P1).
///
/// The planner resolves a firmness cascade as "firmer wins; a tie goes to the edge, then the
/// face, then the volume, then the lowest id" and needs no command order. Cubit lets the latest
/// command win a tie. So when `req` has just been stored on face or volume `t`, every edge it
/// reaches on which an equally firm request from another entity would beat it by that tie rule
/// gets `req` written on it directly (unless a firmer request also reaches the edge, which wins
/// anyway). An identical request (same value and firmness) is no conflict and writes nothing, so
/// one `mesh.size` over volumes that share edges stays one row per volume. The stored intent
/// then gives the same plan whatever the history, and after a round trip through serde. Firmness is compared as stored (`default < soft < hard`).
fn resolve_latest_wins(layer: &mut IntentLayer, topo: &dyn TopologyView, t: EntityId, req: Firm<IntervalRequest>) {
    if t.kind() == EntityKind::TopoEdge {
        return; // the highest level: the plain edge request already wins every tie
    }
    let mine = edges_of(topo, t);
    let i = layer.intent_mut();
    let others: Vec<(EntityId, Firm<IntervalRequest>, Vec<EntityId>)> = i
        .entities
        .iter()
        .filter(|(k, _)| **k != t)
        .filter_map(|(k, e)| {
            let r = e.intervals?;
            (r.firmness >= req.firmness).then(|| (*k, r, edges_of(topo, *k)))
        })
        .collect();
    for e in mine {
        let (mut tie_lost, mut firmer) = (false, false);
        for (x, other, reach) in &others {
            if reach.binary_search(&e).is_err() {
                continue;
            }
            if other.firmness > req.firmness {
                firmer = true;
            } else if *other != req && (level_of(*x) > level_of(t) || (level_of(*x) == level_of(t) && *x < t)) {
                tie_lost = true;
            }
        }
        if tie_lost && !firmer {
            i.set_intervals(e, req);
        }
    }
}

/// The model (a cheap clone), when the configured cascade needs command-time resolution.
fn firmness_topo(ctx: &ApplyCtx<'_>) -> Result<Option<ModelLayer>, OpError> {
    if ctx.service::<MesherConfig>()?.cascade() != RequestCascade::Firmness {
        return Ok(None);
    }
    Ok(Some(ctx.layer::<ModelLayer>()?.clone()))
}

pub(crate) fn finish(layer: &mut IntentLayer) -> Result<(), OpError> {
    let i = layer.intent_mut();
    i.canonicalize();
    i.check().map_err(scheme_err)
}

pub(crate) fn warn_kept(ctx: &mut ApplyCtx<'_>, op: &str, kept: &[EntityId]) {
    if !kept.is_empty() {
        ctx.warn("mesh.firmness_kept", format!("{op}: a firmer request is already set; kept it"), kept);
    }
}

/// `mesh.size`: ask for an element size on volumes, faces or curves.
///
/// Recorded as `IntervalRequest::Size` on each target. On a volume or face it applies to every
/// edge of it; an edge's own request wins over a face's, a face's over a volume's. Default
/// firmness is `default` (compared with existing requests at the `soft` level, whether or not the firmness is spelled out, so a later size
/// replaces an earlier soft count): the size is a real goal `length / size` that the interval solver
/// approaches while matching opposite sides. `soft` and `hard` fix the count
/// `max(1, round(length / size))` instead. `auto` (1 fine .. 10 coarse) is resolved *now* through
/// the configured auto-size hook and recorded as a plain size, so replay never re-runs it.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MeshSize {
    /// Volumes, faces or curves to size.
    #[schemars(extend("x-entity-kind" = ["TopoVolume", "TopoFace", "TopoEdge"]))]
    pub targets: Vec<EntityId>,
    /// Element size (> 0). Exactly one of `size` and `auto`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    /// Automatic size factor, 1 (fine) to 10 (coarse). Exactly one of `size` and `auto`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto: Option<u32>,
    /// Firmness (default `default`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmness: Option<FirmnessArg>,
}

impl TypedOp for MeshSize {
    const NAME: &'static str = "mesh.size";
    const IMPL_VERSION: u32 = 2;
    const NO_OUTPUTS: bool = true;

    fn reads(&self, state: &State) -> Uses {
        uses::size_uses(state, &self.targets, self.auto.is_some())
    }

    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let targets = live_targets(ctx, &self.targets, &SIZE_KINDS)?;
        let size = match (self.size, self.auto) {
            (Some(s), None) => s,
            (None, Some(k)) => {
                if !(1..=10).contains(&k) {
                    return Err(OpError::Invalid("`auto` must be in 1..=10".into()));
                }
                let hook = ctx
                    .service::<MesherConfig>()?
                    .auto_size()
                    .cloned()
                    .ok_or_else(|| OpError::Invalid("no auto-size hook is configured".into()))?;
                hook(ctx.layer::<ModelLayer>()?.topo(), &targets, k).map_err(OpError::Invalid)?
            }
            _ => {
                return Err(OpError::Invalid("give exactly one of `size` and `auto`".into()));
            }
        };
        if !(size.is_normal() && size > 0.0) {
            return Err(OpError::Invalid(format!("size {size} must be a positive, normal (not subnormal) finite number")));
        }
        let firmness = self.firmness.map_or(Firmness::Default, Firmness::from);
        // Stored as given, but any `default`-firmness size (implicit or explicit) competes at
        // `soft`: in Cubit any interval command raises the curve to at least soft.
        let level = firmness.max(Firmness::Soft);
        let topo = firmness_topo(ctx)?;
        let layer = ctx.layer_mut::<IntentLayer>()?;
        let mut kept = Vec::new();
        for &t in &targets {
            let req = Firm { value: IntervalRequest::Size(size), firmness };
            if !set_intervals(layer, t, req, level) {
                kept.push(t);
            } else if let Some(m) = &topo {
                resolve_latest_wins(layer, m.topo(), t, req);
            }
        }
        finish(layer)?;
        warn_kept(ctx, Self::NAME, &kept);
        Ok(())
    }
}

/// `mesh.intervals`: ask for an interval count on volumes, faces or curves.
///
/// On a curve the default firmness is `hard`; on a face or volume the count applies to the owned
/// curves and defaults to `soft` (Cubit: a count on a curve is hard, on a surface or volume soft).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MeshIntervals {
    /// Volumes, faces or curves.
    #[schemars(extend("x-entity-kind" = ["TopoVolume", "TopoFace", "TopoEdge"]))]
    pub targets: Vec<EntityId>,
    /// Number of intervals (>= 1).
    pub count: u32,
    /// Firmness (default: `hard` on curves, `soft` otherwise).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmness: Option<FirmnessArg>,
}

impl TypedOp for MeshIntervals {
    const NAME: &'static str = "mesh.intervals";
    const IMPL_VERSION: u32 = 2;
    const NO_OUTPUTS: bool = true;

    fn reads(&self, state: &State) -> Uses {
        uses::size_uses(state, &self.targets, false)
    }

    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let targets = live_targets(ctx, &self.targets, &SIZE_KINDS)?;
        if self.count == 0 {
            return Err(OpError::Invalid("`count` must be >= 1".into()));
        }
        let topo = firmness_topo(ctx)?;
        let layer = ctx.layer_mut::<IntentLayer>()?;
        let mut kept = Vec::new();
        for &t in &targets {
            let firmness = self.firmness.map_or_else(
                || {
                    if t.kind() == EntityKind::TopoEdge { Firmness::Hard } else { Firmness::Soft }
                },
                Firmness::from,
            );
            let req = Firm { value: IntervalRequest::Count(self.count), firmness };
            if !set_intervals(layer, t, req, firmness) {
                kept.push(t);
            } else if let Some(m) = &topo {
                resolve_latest_wins(layer, m.topo(), t, req);
            }
        }
        finish(layer)?;
        warn_kept(ctx, Self::NAME, &kept);
        Ok(())
    }
}

/// Relation of a [`MeshIntervalRelation`] row (`"eq" | "le" | "ge"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RelationArg {
    /// `sum(a) == ratio * sum(b)`.
    Eq,
    /// `sum(a) <= ratio * sum(b)`.
    Le,
    /// `sum(a) >= ratio * sum(b)`.
    Ge,
}

impl From<RelationArg> for Rel {
    fn from(r: RelationArg) -> Self {
        match r {
            RelationArg::Eq => Rel::Eq,
            RelationArg::Le => Rel::Le,
            RelationArg::Ge => Rel::Ge,
        }
    }
}

/// `mesh.interval_relation`: a relative interval between curves, `sum(a) rel ratio * sum(b)`.
///
/// Adds one linear row to the IIA system (origin `intent`), so `ratio 2` with one curve on each
/// side gives `n_a = 2 n_b` exactly, whatever else fixes `n_b`. Coefficients add: an edge listed
/// on both sides has coefficient `1 - ratio`, so it cancels only at `ratio` 1 (and the op is
/// refused when every term cancels); repeated edges add. The row is dropped when one of its
/// curves is retired.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MeshIntervalRelation {
    /// Curves on the left side.
    #[schemars(extend("x-entity-kind" = ["TopoEdge"]))]
    pub a: Vec<EntityId>,
    /// Curves on the right side.
    #[schemars(extend("x-entity-kind" = ["TopoEdge"]))]
    pub b: Vec<EntityId>,
    /// Integer factor on the right side (default 1, >= 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<u32>,
    /// Relation (default `eq`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relation: Option<RelationArg>,
}

impl TypedOp for MeshIntervalRelation {
    const NAME: &'static str = "mesh.interval_relation";
    const NO_OUTPUTS: bool = true;

    fn reads(&self, state: &State) -> Uses {
        let edges: Vec<EntityId> = self.a.iter().chain(&self.b).copied().collect();
        uses::relation_uses(state, &edges)
    }

    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let kinds = [EntityKind::TopoEdge];
        let ratio = self.ratio.unwrap_or(1);
        if ratio == 0 || ratio > i32::MAX as u32 {
            return Err(OpError::Invalid("`ratio` must be in 1..=2^31-1".into()));
        }
        if self.a.is_empty() || self.b.is_empty() {
            return Err(OpError::Invalid("`a` and `b` must both name curves".into()));
        }
        for &e in self.a.iter().chain(&self.b) {
            ctx.require(e)?;
            if !kinds.contains(&e.kind()) {
                return Err(OpError::Invalid(format!("{e} is not a curve")));
            }
        }
        // Coefficients add; a pair that cancels leaves no term.
        let mut acc: std::collections::BTreeMap<EntityId, i64> = Default::default();
        for &e in &self.a {
            *acc.entry(e).or_insert(0) += 1;
        }
        for &e in &self.b {
            *acc.entry(e).or_insert(0) -= i64::from(ratio);
        }
        let mut terms = Vec::new();
        for (e, c) in acc {
            if c == 0 {
                continue;
            }
            let c = i32::try_from(c).map_err(|_| OpError::Invalid("coefficient overflow".into()))?;
            terms.push((e, c));
        }
        if terms.is_empty() {
            return Err(OpError::Invalid("the relation cancels: every curve is on both sides with equal weight".into()));
        }
        let row = IntervalConstraint::Linear { terms, rel: self.relation.map_or(Rel::Eq, Rel::from), rhs: 0 };
        let layer = ctx.layer_mut::<IntentLayer>()?;
        if !layer.intent().intervals.contains(&row) {
            layer.intent_mut().intervals.push(row);
        }
        finish(layer)
    }
}

/// Store `choice` (and `fallbacks`) on `t` unless a firmer scheme is already there. Returns
/// whether it applied.
pub(crate) fn store_scheme(
    layer: &mut IntentLayer,
    t: EntityId,
    choice: &SchemeChoice,
    fallbacks: &[SchemeChoice],
    firmness: Firmness,
) -> bool {
    let i = layer.intent_mut();
    if i.entities.get(&t).and_then(|e| e.scheme.as_ref()).is_some_and(|old| old.firmness > firmness) {
        return false;
    }
    let e = i.entity_mut(t);
    e.scheme = Some(choice.clone());
    e.fallbacks = fallbacks.to_vec();
    true
}

/// `mesh.scheme`: choose the meshing scheme of volumes, faces or curves.
///
/// The scheme must be registered for the target's dimension (or be the reserved `copy`). The
/// choice defaults to `hard`: the user named it, so a conflicting imposition is an error rather
/// than a silent override. `fallbacks` are tried in order, as `soft` choices without parameters,
/// when the scheme fails to apply or to generate.
///
/// `polyhedron` (volumes, needs `tetmesh`) is reserved: `mesh.run` then makes tets and dualizes
/// them in one step, giving one polyhedral mesh equal to `tetmesh` followed by
/// `mesh.to_poly(keep_source: false)`. Its param `dual` is `"barycentric"` (default) or
/// `"circumcentric"` (strict); other params go to `tetmesh`. It cannot be a fallback, and the
/// volumes of one run must all use it with the same `dual`, or none.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MeshScheme {
    /// Volumes, faces or curves.
    #[schemars(extend("x-entity-kind" = ["TopoVolume", "TopoFace", "TopoEdge"]))]
    pub targets: Vec<EntityId>,
    /// Registered scheme name (`"map"`, `"equal"`, `"sweep"`, ...).
    pub scheme: String,
    /// Scheme parameters, an object owned by the scheme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Params>,
    /// Scheme names tried in order after `scheme` fails.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fallbacks: Vec<String>,
    /// Firmness of `scheme` (default `hard`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmness: Option<FirmnessArg>,
}

impl TypedOp for MeshScheme {
    const NAME: &'static str = "mesh.scheme";
    const NO_OUTPUTS: bool = true;

    fn reads(&self, state: &State) -> Uses {
        uses::scheme_uses(state, &self.targets)
    }

    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let targets = live_targets(ctx, &self.targets, &SIZE_KINDS)?;
        let cfg = ctx.service::<MesherConfig>()?.clone();
        let known = |dim: SchemeDim, name: &str| {
            name == sm_scheme_api::SchemeName::COPY
                || cfg.registry().get(dim, name).is_some()
                || (name == crate::polyscheme::POLYHEDRON
                    && dim == SchemeDim::Volume
                    && cfg.registry().get(dim, crate::polyscheme::TET).is_some())
        };
        if self.fallbacks.iter().any(|f| f == crate::polyscheme::POLYHEDRON) {
            return Err(OpError::Invalid(format!("{} cannot be a fallback; it changes the cell type", crate::polyscheme::POLYHEDRON)));
        }
        if self.scheme == crate::polyscheme::POLYHEDRON
            && let Some(p) = &self.params
        {
            crate::polyscheme::split_params(p)?;
        }
        for &t in &targets {
            let dim = dim_of(t.kind());
            for name in std::iter::once(&self.scheme).chain(&self.fallbacks) {
                if !known(dim, name) {
                    return Err(OpError::Invalid(format!("no {dim:?} scheme named `{name}` (target {t})")));
                }
            }
        }
        let firmness = self.firmness.map_or(Firmness::Hard, Firmness::from);
        let choice = match &self.params {
            Some(p) if !p.is_empty() => {
                p.check().map_err(scheme_err)?;
                SchemeChoice::with_params(&self.scheme, p.0.clone(), firmness)
            }
            _ => SchemeChoice::new(&self.scheme, firmness),
        };
        let fallbacks: Vec<SchemeChoice> = self.fallbacks.iter().map(|n| SchemeChoice::new(n, Firmness::Soft)).collect();
        let layer = ctx.layer_mut::<IntentLayer>()?;
        let mut kept = Vec::new();
        for &t in &targets {
            if !store_scheme(layer, t, &choice, &fallbacks, firmness) {
                kept.push(t);
            }
        }
        finish(layer)?;
        warn_kept(ctx, Self::NAME, &kept);
        Ok(())
    }
}

/// `mesh.default_size`: the model-wide default sizing, used where no request reaches an edge.
///
/// Either a constant `size`, or a named sizing `function` with `params` that the configured
/// size-field builder ([`MesherConfig::with_size_fields`]) understands. Replaces any earlier
/// default.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MeshDefaultSize {
    /// A constant element size (> 0). Exactly one of `size` and `function`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    /// A named sizing function. Exactly one of `size` and `function`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function: Option<String>,
    /// Parameters of `function`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Params>,
}

impl TypedOp for MeshDefaultSize {
    const NAME: &'static str = "mesh.default_size";
    const NO_OUTPUTS: bool = true;

    fn reads(&self, state: &State) -> Uses {
        uses::default_size_uses(state, self.function.is_some())
    }

    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let spec = match (self.size, &self.function) {
            (Some(size), None) => {
                if !(size.is_normal() && size > 0.0) {
                    return Err(OpError::Invalid(format!("size {size} must be a positive, normal (not subnormal) finite number")));
                }
                SizingSpec::Constant { size }
            }
            (None, Some(name)) => SizingSpec::Function { name: name.clone(), params: self.params.clone().unwrap_or_default() },
            _ => {
                return Err(OpError::Invalid("give exactly one of `size` and `function`".into()));
            }
        };
        if matches!(spec, SizingSpec::Function { .. }) {
            // Build it once to validate the name and parameters now, not at `mesh.run`.
            let cfg = ctx.service::<MesherConfig>()?;
            if !cfg.has_size_fields() {
                return Err(OpError::Invalid("no size-field builder is configured".into()));
            }
            // The field is cached with the model it was built on: the `mesh.auto` and `mesh.run`
            // that follow on this model share this build instead of making their own.
            let topo = ctx.layer::<ModelLayer>()?.topo();
            let fcx = crate::mesh_ops::FieldCx { state: ctx.state(), derived: ctx.derived() };
            let _t = crate::timing::timer("mesh.default_size", "validate");
            let built = crate::mesh_ops::cached_field(cfg, &spec, topo, &[], Some(fcx)).map_err(|e| match e {
                crate::mesh_ops::FieldError::Scheme(e) => scheme_err(e),
                crate::mesh_ops::FieldError::Op(e) => e,
            })?;
            if built.is_none() {
                return Err(OpError::Invalid("the sizing function builds no field".into()));
            }
        }
        let layer = ctx.layer_mut::<IntentLayer>()?;
        layer.intent_mut().defaults.sizing = Some(spec);
        finish(layer)
    }
}

/// The mode of `mesh.default_layers`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum LayersArg {
    /// No leveling (the default): the plan is what it was before the option existed.
    Off,
    /// Level layers: every swept piece gets one set of layer heights over all its columns, closed over the
    /// vertical edges that pieces share (`docs/design/w6/beavrs-quality.md` section 12).
    Level,
}

/// `mesh.default_layers`: switch level layers on or off for the whole model (off by default).
///
/// With `mode: "level"` the planner asks every swept piece for its columns and gives all columns of a piece
/// the same layer boundaries, so that the cells of the piece are horizontal where the imprints of the
/// neighbours put vertices at different heights on its vertical edges. The heights travel to the pieces that
/// share those edges (the water or the cladding next to a pellet column); `mesh.level_report` shows how far,
/// before a run. A model that never calls this op plans, hashes and replays exactly as before. The weight
/// floor of the limiter that refines a slab next to a much thinner one is the `openfoam`
/// profile's interpolation-weight fail limit (0.05) and is stored as a number, so that a replay does not depend on
/// the profile; give `weight_floor` to set it.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MeshDefaultLayers {
    /// `"level"` or `"off"`.
    pub mode: LayersArg,
    /// The interpolation-weight floor of the limiter, in (0, 0.5]; absent: the `openfoam` fail limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight_floor: Option<f64>,
}

/// The default floor of the limiter: the `openfoam` fail limit of the interpolation weight. `sm-mesher` does not
/// depend on `sm-quality`, so the number is the one `Defaults` carries; the test `beavrs_quality` holds the two equal.
pub(crate) const WEIGHT_FLOOR: f64 = sm_scheme_api::intent::DEFAULT_LAYERS_WEIGHT_FLOOR;

impl TypedOp for MeshDefaultLayers {
    const NAME: &'static str = "mesh.default_layers";
    const NO_OUTPUTS: bool = true;

    fn reads(&self, state: &State) -> Uses {
        uses::default_layers_uses(state)
    }

    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let (mode, floor) = match self.mode {
            LayersArg::Off => {
                if self.weight_floor.is_some() {
                    return Err(OpError::Invalid("`weight_floor` has no meaning with mode `off`".into()));
                }
                (sm_scheme_api::LayerMode::Off, None)
            }
            LayersArg::Level => {
                let f = self.weight_floor.unwrap_or(WEIGHT_FLOOR);
                if !(f.is_finite() && f > 0.0 && f <= 0.5) {
                    return Err(OpError::Invalid(format!("weight_floor {f} must be in (0, 0.5]")));
                }
                // Stored as a number, and not at all when it is the built-in default.
                (sm_scheme_api::LayerMode::Level, (f != WEIGHT_FLOOR).then_some(f))
            }
        };
        let layer = ctx.layer_mut::<IntentLayer>()?;
        let d = &mut layer.intent_mut().defaults;
        d.layers = mode;
        d.layers_weight_floor = floor;
        finish(layer)
    }
}

/// `mesh.budget`: set the most cells a plan may need, for `mesh.auto`, `mesh.run` and `mesh.plan`.
///
/// Without it the budget is the server's default ([`MesherConfig::max_cells`], 20 million). The
/// value is part of the session state (it is hashed with the intent, and replays), so a script
/// that raises it gives the same mesh on every replay. The server fixes a **ceiling**
/// ([`MesherConfig::max_cells_ceiling`]) that no script can pass: a larger `max_cells` is the
/// refusal `mesh.budget_above_ceiling` and changes nothing. A plan above the budget is refused by
/// `mesh.run` and `mesh.auto` with `mesh.over_budget`, whose message names this op.
///
/// `max_cells` absent resets the budget to the server's default. The estimate it is compared with
/// is the planner's (`Driver::estimate_cells`): an upper-leaning estimate that is at least the
/// cells the mesh has (see `mesh.plan`), so the budget refuses on the estimate.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MeshBudget {
    /// The most cells (at least 1, at most the server's ceiling); absent resets to the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_cells: Option<u64>,
}

/// Machine code of the refusal of a budget above the server's ceiling.
pub(crate) const ABOVE_CEILING_CODE: &str = "mesh.budget_above_ceiling";

impl TypedOp for MeshBudget {
    const NAME: &'static str = "mesh.budget";
    const NO_OUTPUTS: bool = true;

    fn reads(&self, state: &State) -> Uses {
        uses::budget_uses(state)
    }

    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let ceiling = ctx.service::<MesherConfig>()?.max_cells_ceiling();
        if let Some(n) = self.max_cells {
            if n == 0 {
                return Err(OpError::Invalid("max_cells must be at least 1".into()));
            }
            if n > ceiling {
                return Err(OpError::invalid_code(
                    ABOVE_CEILING_CODE,
                    format!(
                        "max_cells {n} is above the server's ceiling of {ceiling} cells; the ceiling is set by the \
                         server configuration (`MesherConfig::with_max_cells_ceiling`), not by a script"
                    ),
                ));
            }
        }
        ctx.layer_mut::<IntentLayer>()?.set_max_cells(self.max_cells);
        Ok(())
    }
}
