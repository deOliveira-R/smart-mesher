//! The `prism` strategy: the wedge route of `mesh.auto`.
//!
//! A volume that a sweep can fill is meshed as a stack of prisms over a **triangle-meshed
//! source face**: `sweep` on the volume, `trimesh` on its source cap, the target cap a copy of
//! the source and the walls `map`ped. Where the cross-section is a lattice of circles and
//! annuli this keeps the 12 degree gate on the caps only (a tet mesh needs it on every wall) and
//! gave the zero-fail OpenFOAM quality of the exit scouts (`docs/design/w6/exit-quality.md`
//! W row) at about twice the cells of the hex route. It is the route the scouts forced by hand
//! with two `mesh.scheme` lines.
//!
//! # What it does
//! 1. A volume of the targets that has no scheme in the intent is **probed**: is `sweep`
//!    applicable ([`Scheme::applicability`](sm_scheme_api::Scheme::applicability))? Volumes it is
//!    not applicable to are *fallbacks*, with the planner's reason.
//! 2. The sweepable volumes are planned on their own, with the sizing off and only `trimesh`
//!    and `sweep` as candidates (cheap: every edge goal is one interval). The plan's roles say
//!    which face each sweep takes as **source** and which as **target**: the choice is the
//!    sweep scheme's own, a function of the topology alone (the same one `mesh.scheme sweep`
//!    without parameters makes), so it is deterministic, and it is recorded in the assignment
//!    (`{source, target}`), so a replay does not depend on it. A volume the probe plan refuses
//!    (for example a source face `trimesh` cannot take) joins the fallbacks.
//! 3. One scratch plan and mesh of all targets, with `sweep` (and the recorded faces) and
//!    `trimesh` on the sources as hard intent and the standard candidate lists for everything
//!    else: the fallback volumes get what `default` gives them (hexes, then tets), and the plan
//!    finds the fallbacks that only show at generation time exactly as `default` does for
//!    them. A failure in a wedge volume itself (a gate failing on its source cap) is the run's
//!    error, since its choice is hard.
//! 4. The answer holds the wedge volumes' `sweep`, their source faces' `trimesh`, and the
//!    choices of the other rows. Each fallback volume that got an assignment carries a note,
//!    which `mesh.auto` reports as the diagnostic `mesh.auto_prism_fallback`.
//!
//! A volume or source face that already has a scheme in the intent keeps it.

use std::collections::BTreeSet;

use sm_core::EntityId;
use sm_scheme_api::{
    Applicability, AutoPolicy, Firmness, MeshInput, Params, PlanCtx, Rejections, Role, SchemeChoice, SchemeDim, SchemeError, SchemeName,
    SchemeRegistry, Target, WholeFaces,
};

use crate::auto::{AutoInput, AutoStrategy, DefaultStrategy, SchemeAssignment};
use crate::mesh_ops::make_driver;

/// Name of the wedge-route strategy.
pub const PRISM_STRATEGY: &str = "prism";

/// Code of the diagnostic for a volume the strategy did not sweep.
pub const PRISM_FALLBACK_CODE: &str = "mesh.auto_prism_fallback";

const DESCRIPTION: &str = "wedge route: a volume a sweep can fill is swept from a triangle-meshed source cap (trimesh on the \
     source, sweep on the volume, both recorded); a volume that is not sweepable gets the default lists' choice and a \
     mesh.auto_prism_fallback diagnostic with the reason";

/// The `prism` strategy: sweep over a triangle-meshed source cap, with a per-volume fallback
/// (see the module source for the steps).
#[derive(Debug, Clone, Default)]
pub struct PrismStrategy {
    rest: DefaultStrategy,
}

/// A volume the sweep fills, with its source and target faces and the faces that must be meshed
/// (the roots of the copy classes of the sources).
struct WedgeVolume {
    volume: EntityId,
    source: Vec<EntityId>,
    target: Vec<EntityId>,
    roots: Vec<EntityId>,
}

/// Whether `registry` has the two schemes the strategy needs (`sweep`, `trimesh`); the strategy
/// is registered by [`MesherConfig::new`] only then.
pub(crate) fn supported_by(registry: &SchemeRegistry) -> bool {
    registry.get(SchemeDim::Volume, "sweep").is_some() && registry.get(SchemeDim::Surface, "trimesh").is_some()
}

impl AutoStrategy for PrismStrategy {
    fn name(&self) -> &'static str {
        PRISM_STRATEGY
    }

    fn description(&self) -> &'static str {
        DESCRIPTION
    }

    fn choose(&self, input: &AutoInput<'_>) -> Result<Vec<SchemeAssignment>, SchemeError> {
        let cfg = input.cfg;
        if input.faces {
            return Err(SchemeError::Input("strategy `prism` assigns volumes, not faces".into()));
        }
        let Some(sweep) = cfg.registry().get(SchemeDim::Volume, "sweep") else {
            return Err(SchemeError::Input("strategy `prism` needs the `sweep` volume scheme".into()));
        };
        let topo = input.model.topo();
        let mi = MeshInput::new(topo, input.model.model(), &WholeFaces, input.targets);
        let has_scheme = |id: &EntityId| input.intent.entities.get(id).is_some_and(|e| e.scheme.is_some());

        // 1. Which volumes can a sweep fill?
        let mut sweepable: Vec<EntityId> = Vec::new();
        let mut fallback: Vec<(EntityId, String)> = Vec::new();
        let cx = PlanCtx::new(&mi, input.intent);
        for &v in input.targets.iter().filter(|v| !has_scheme(v)) {
            match sweep.applicability(&cx, Target::Volume(v), &Params::empty()) {
                Applicability::Applicable { .. } => sweepable.push(v),
                Applicability::NotApplicable { reason, .. } => fallback.push((v, reason)),
                _ => fallback.push((v, "sweep is not applicable".to_owned())),
            }
        }

        // 2. Plan the sweepable volumes alone to read their source and target faces.
        let mut wedge: Vec<WedgeVolume> = Vec::new();
        // Faces that a set copy assembles (the coarse cap of nested caps): written by the set copy, never by `trimesh`.
        let mut assembled: BTreeSet<EntityId> = BTreeSet::new();
        if !sweepable.is_empty() {
            let mut probe = input.intent.clone();
            probe.defaults.sizing = None;
            // The probe reads roles only: no size goals, so no level layers (W6-11).
            probe.defaults.layers = sm_scheme_api::LayerMode::Off;
            probe.defaults.layers_weight_floor = None;
            let names = |n: &[&str]| n.iter().map(|s| SchemeName::new(s)).collect::<Vec<_>>();
            probe.defaults.auto = AutoPolicy::new(names(&["equal"]), names(&["trimesh"]), names(&["sweep"]));
            let plan = loop {
                if sweepable.is_empty() {
                    break None;
                }
                let pmi = MeshInput::new(topo, input.model.model(), &WholeFaces, &sweepable);
                let mut driver = make_driver(cfg, None, false, sweepable.len(), input.budget);
                driver.options.max_cells = None;
                driver.options.instances = sm_scheme_api::InstanceMode::Off;
                match driver.plan_with(&pmi, &probe, &Rejections::default()) {
                    Ok(p) => break Some(p),
                    Err(SchemeError::NoApplicableScheme { target, tried, .. }) => {
                        let why = tried.last().map_or_else(|| "no applicable scheme".to_owned(), |a| a.message.clone());
                        let culprits: Vec<EntityId> = match target {
                            Target::Volume(v) if sweepable.contains(&v) => vec![v],
                            Target::Surface(f) => sweepable.iter().copied().filter(|&v| topo.volume_faces(v).contains(&f)).collect(),
                            _ => Vec::new(),
                        };
                        if culprits.is_empty() {
                            return Err(SchemeError::Input(format!("strategy `prism`: the probe plan failed on {target:?}: {why}")));
                        }
                        for v in culprits {
                            sweepable.retain(|&x| x != v);
                            fallback.push((v, format!("its faces cannot be meshed as a wedge stack: {target:?}: {why}")));
                        }
                    }
                    Err(e) => return Err(SchemeError::Input(format!("strategy `prism`: the probe plan failed: {e}"))),
                }
            };
            if let Some(plan) = plan.as_ref() {
                assembled.extend(plan.problem.set_copies.iter().map(|r| r.item.target));
                for &v in &sweepable {
                    let (mut src, mut tgt) = (Vec::new(), Vec::new());
                    for &f in topo.volume_faces(v) {
                        for role in plan.roles_of(Target::Surface(f)) {
                            match role {
                                Role::SweepSource { volume } if volume == Target::Volume(v) => src.push(f),
                                Role::SweepTarget { volume } if volume == Target::Volume(v) => tgt.push(f),
                                _ => {}
                            }
                        }
                    }
                    src.sort_unstable();
                    src.dedup();
                    tgt.sort_unstable();
                    tgt.dedup();
                    // A volume of nested caps has several fine source faces and one coarse target face,
                    // which the plan holds as a set copy (face-sets design 1.4).
                    let nested = tgt.iter().all(|g| plan.problem.set_copies.iter().any(|r| r.item.target == *g));
                    if src.is_empty() || tgt.is_empty() || (src.len() != tgt.len() && !nested) {
                        fallback.push((v, "the sweep plan names no source and target faces".to_owned()));
                    } else {
                        // The faces that must be meshed: the roots of the copy classes of the sources. A
                        // source can be a copy of another volume's source (sweeps that run in opposite
                        // directions through one stack); then only the root is meshed.
                        let mut roots: Vec<EntityId> = src
                            .iter()
                            .filter_map(|&s| match plan.copy_of(Target::Surface(s)) {
                                Some((class, _)) => class.root.entity(),
                                None => Some(s),
                            })
                            .collect();
                        roots.sort_unstable();
                        roots.dedup();
                        wedge.push(WedgeVolume { volume: v, source: src, target: tgt, roots });
                    }
                }
            }
        }
        fallback.sort_by_key(|f| f.0);

        // 3. The scratch plan with the wedge choices hard and the rest on the standard lists.
        let mut intent = input.intent.clone();
        let mut forced: Vec<SchemeAssignment> = Vec::new();
        let mut forced_faces: BTreeSet<EntityId> = BTreeSet::new();
        for WedgeVolume { volume: v, source: src, target: tgt, roots } in &wedge {
            let params = serde_json::json!({"source": src, "target": tgt});
            intent.set_scheme(*v, SchemeChoice::with_params("sweep", params.clone(), Firmness::Hard));
            let mut a = SchemeAssignment::new(*v, "sweep");
            a.params = Some(Params(params));
            forced.push(a);
            for &s in roots {
                // The root of a copy class is meshed once, whichever volume sweeps from or to it (a face that
                // one wedge sweeps to and another from can be the lowest-id source of its class), except
                // a face that a set copy assembles: that one is written by the set copy.
                if has_scheme(&s) || assembled.contains(&s) || !forced_faces.insert(s) {
                    continue;
                }
                intent.set_scheme(s, SchemeChoice::new("trimesh", Firmness::Hard));
                forced.push(SchemeAssignment::new(s, "trimesh"));
            }
        }
        let mut out = self.rest.choose_in(input, &intent)?;
        for a in &mut out {
            if let Some((_, why)) = fallback.iter().find(|(v, _)| *v == a.target) {
                a.note = Some((
                    PRISM_FALLBACK_CODE,
                    format!(
                        "{} is not meshed as wedges by strategy `prism` ({why}); it gets `{}` from the default lists",
                        a.target, a.scheme
                    ),
                ));
            }
        }
        out.extend(forced);
        out.sort_by_key(|a| a.target);
        Ok(out)
    }
}
