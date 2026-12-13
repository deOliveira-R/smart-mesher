//! `model.defeature`: virtual defeaturing of the findings `model.heal_check` reports.
//!
//! The op never edits the host geometry. Every change is a virtual operation of the model's
//! overlay (`sm_topo_api::Overlay`), so the geometry store and the host hash stay as they were
//! and `model.remove_virtual` undoes each step:
//!
//! 1. **Small and sliver faces** are merged with a neighbour by `Overlay::composite_faces`. A
//!    sliver joins the faces across its two long edges (so a step of width `w` becomes one
//!    face that is planar within `w`); a small face joins its largest neighbour. A composite
//!    on one periodic surface is refused with [`V2B_TEXT`] and counted in
//!    [`DefeatureReport::v2b_refusals`] (the data the V2b trigger asks for).
//! 2. **Short edges** are collapsed by `Overlay::collapse_edge` into the end vertex with the
//!    lower id, repeatedly (a collapse can leave a copy of another edge short) until a pass
//!    makes no progress. A collapse that would leave a face with two edges is refused: the
//!    overlay has no operation that removes such a face, so the faces must be composited first.
//!
//! The collapse gap (largest move of a curve end) is bounded by the model's `linear_max`; the
//! overlay refuses a larger one. [`DefeatureReport::feature_volume_bound`] bounds the volume
//! the virtual move can change: the sum, over collapses, of the gap times the area of the faces
//! around the collapsed edge and the dropped vertex.

use std::collections::BTreeSet;
use std::sync::Arc;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sm_core::{EntityId, EntityKind};
use sm_layer_api::{ModelLayer, model_overlay_txn};
use sm_op_api::{ApplyCtx, Cardinality, OpError, OutputRole, TypedOp};
use sm_topo_api::{Dim, Overlay, TopologyView, TopologyViewExt, VirtualOp};

use crate::error::BooleanError;
use crate::heal_check::{HealCode, HealOptions, edge_length, heal_check};

/// The text of a refusal that needs a composite on a periodic surface.
pub const V2B_TEXT: &str =
    "a composite face on one periodic surface is not supported yet (periodic composites, V2b); the face is left as it is";

/// Most passes of the edge phase (each pass rescans the overlay view).
const MAX_PASSES: usize = 16;

/// Options of [`defeature`]; every `None` takes the `model.heal_check` default.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DefeatureOptions {
    /// Scan only the closure of these entities (default: the whole model).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entities: Option<Vec<EntityId>>,
    /// Length at or below which an edge is collapsed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub small_edge: Option<f64>,
    /// Area at or below which a face is merged with a neighbour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub small_face_area: Option<f64>,
    /// Aspect ratio at or above which a thin planar face is a sliver.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sliver_aspect: Option<f64>,
    /// Width at or below which a thin planar face is a sliver.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sliver_width: Option<f64>,
}

impl DefeatureOptions {
    /// The scan options for the current view: a scoped cell that an earlier step hid (a face in
    /// a composite) is replaced by the live cells that stand for it.
    fn heal(&self, ov: &Overlay) -> HealOptions {
        let entities = self.entities.as_ref().map(|l| {
            let live: BTreeSet<EntityId> = l.iter().flat_map(|&e| ov.live_cover(e)).collect();
            live.into_iter().collect()
        });
        HealOptions {
            entities,
            small_edge: self.small_edge,
            small_face_area: self.small_face_area,
            sliver_aspect: self.sliver_aspect,
            sliver_width: self.sliver_width,
            ..HealOptions::default()
        }
    }
}

/// One virtual edge collapse.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EdgeCollapse {
    /// The collapsed edge (host or virtual copy of an earlier collapse).
    pub edge: EntityId,
    /// The surviving vertex.
    pub into: EntityId,
    /// The vertex that left the view.
    pub dropped: EntityId,
    /// The collapse gap.
    pub gap: f64,
    /// The virtual copies of the edges that ended at the dropped vertex, those still in the view
    /// when the run ends.
    pub copies: Vec<EntityId>,
}

/// One virtual composite face.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FaceComposite {
    /// The composite face.
    pub face: EntityId,
    /// The host faces it stands for, ascending.
    pub members: Vec<EntityId>,
}

/// A finding that was left as it is, with the reason.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DefeatureRefusal {
    /// The finding's code.
    pub code: HealCode,
    /// The finding's entity.
    pub entity: EntityId,
    /// Why nothing was done.
    pub reason: String,
}

/// What [`defeature`] did.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DefeatureReport {
    /// The face composites, in the order made.
    pub composites: Vec<FaceComposite>,
    /// The edge collapses, in the order made.
    pub collapsed: Vec<EdgeCollapse>,
    /// The findings left as they are.
    pub refused: Vec<DefeatureRefusal>,
    /// How many refusals needed a composite on a periodic surface (V2b).
    pub v2b_refusals: usize,
    /// Upper bound of the volume change of the virtual moves (see the module docs).
    pub feature_volume_bound: f64,
    /// One id per virtual operation, in the order made: pass them to `model.remove_virtual` in
    /// reverse order to undo everything.
    pub undo: Vec<EntityId>,
    /// The edge phase made progress in every one of its passes and stopped at the pass cap
    /// ([`MAX_PASSES`]): short edges may remain. The op warns `defeature.pass_cap`; run it again
    /// to continue.
    #[serde(default)]
    pub pass_cap_reached: bool,
}

impl DefeatureReport {
    /// True if nothing was changed.
    pub fn is_empty(&self) -> bool {
        self.composites.is_empty() && self.collapsed.is_empty()
    }
}

fn is_host_face(ov: &Overlay, f: EntityId) -> bool {
    f.kind() == EntityKind::TopoFace && ov.is_alive(f)
}

fn face_area(ov: &Overlay, f: EntityId) -> f64 {
    ov.face_moments(f).map(|m| m.area).unwrap_or(0.0)
}

/// The faces that use `edge`, ascending.
fn faces_of_edge(ov: &Overlay, edge: EntityId) -> BTreeSet<EntityId> {
    ov.coboundary(edge).iter().filter(|i| ov.dim_of(i.cell) == Some(Dim::Face)).map(|i| i.cell).collect()
}

/// The edges of `face`, in loop storage order, distinct.
fn edges_of_face(ov: &Overlay, face: EntityId) -> Vec<EntityId> {
    let mut out: Vec<EntityId> = Vec::new();
    for i in ov.boundary(face) {
        if !out.contains(&i.cell) {
            out.push(i.cell);
        }
    }
    out
}

/// The host faces to merge with `f`: across its long edges for a sliver, its largest
/// neighbour otherwise. Empty if there is none.
fn pick_members(ov: &Overlay, f: EntityId, sliver: bool, avoid: &BTreeSet<EntityId>) -> Vec<EntityId> {
    let edges = edges_of_face(ov, f);
    let host_neighbours =
        |e: EntityId| -> Vec<EntityId> { faces_of_edge(ov, e).into_iter().filter(|&n| n != f && is_host_face(ov, n)).collect() };
    // A sliver joins the neighbours across its long edges, preferring ones that are no finding.
    let has_clean = edges.iter().flat_map(|&e| host_neighbours(e)).any(|n| !avoid.contains(&n));
    let neighbours =
        |e: EntityId| -> Vec<EntityId> { host_neighbours(e).into_iter().filter(|n| !has_clean || !avoid.contains(n)).collect() };
    let mut picked: BTreeSet<EntityId> = BTreeSet::new();
    if sliver {
        let lens: Vec<(EntityId, f64)> = edges.iter().filter_map(|&e| edge_length(ov, e).map(|l| (e, l))).collect();
        let longest = lens.iter().map(|l| l.1).fold(0.0, f64::max);
        for (e, l) in lens {
            if l >= 0.5 * longest {
                picked.extend(neighbours(e));
            }
        }
    } else {
        // A small face joins the neighbour on its own surface if there is one (the merge then
        // keeps the geometry exact), else a neighbour that is not a finding itself, then the
        // largest; ties go to the lowest id.
        let own = ov.composite_shared_surface(f);
        let rank = |n: EntityId| (own.is_some() && ov.composite_shared_surface(n) == own, !avoid.contains(&n), face_area(ov, n));
        let best = edges.iter().flat_map(|&e| host_neighbours(e)).max_by(|&a, &b| {
            let (ra, rb) = (rank(a), rank(b));
            ra.0.cmp(&rb.0).then(ra.1.cmp(&rb.1)).then(ra.2.total_cmp(&rb.2)).then(b.cmp(&a))
        });
        picked.extend(best);
    }
    if picked.is_empty() {
        return Vec::new();
    }
    picked.insert(f);
    picked.into_iter().collect()
}

fn refuse(rep: &mut DefeatureReport, seen: &mut BTreeSet<(HealCode, EntityId)>, code: HealCode, entity: EntityId, reason: String) {
    if seen.insert((code, entity)) {
        rep.refused.push(DefeatureRefusal { code, entity, reason });
    }
}

/// Merge the small and sliver faces of the view with neighbours.
fn face_phase(
    ov: &mut Overlay,
    o: &DefeatureOptions,
    rep: &mut DefeatureReport,
    seen: &mut BTreeSet<(HealCode, EntityId)>,
) -> Result<(), BooleanError> {
    let found = heal_check(&*ov, &o.heal(ov))?;
    let faces: Vec<(EntityId, HealCode)> = found
        .findings
        .iter()
        .filter(|f| matches!(f.code, HealCode::SliverFace | HealCode::SmallFace))
        .map(|f| (f.entity, f.code))
        .collect();
    let flagged: BTreeSet<EntityId> = faces.iter().map(|f| f.0).collect();
    for (f, code) in faces {
        if !is_host_face(ov, f) {
            // Already a member of a composite made earlier in this pass, or not a host face.
            if !ov.is_alive(f) {
                continue;
            }
            refuse(rep, seen, code, f, "the face is virtual already (a composite or a partition child)".into());
            continue;
        }
        let members = pick_members(ov, f, code == HealCode::SliverFace, &flagged);
        if members.is_empty() {
            refuse(rep, seen, code, f, "no neighbouring host face to merge with".into());
            continue;
        }
        let id = match ov.composite_faces(&members) {
            Ok(id) => id,
            Err(e) => {
                refuse(rep, seen, code, f, format!("composite of {members:?} refused: {e}"));
                continue;
            }
        };
        if ov.composite_surface(id).is_none() && ov.composite_shared_surface(id).is_some() {
            // One periodic surface: the mesh layer cannot parametrize it, so undo it.
            ov.remove(id)?;
            rep.v2b_refusals += 1;
            refuse(rep, seen, code, f, V2B_TEXT.to_owned());
            continue;
        }
        rep.undo.push(id);
        rep.composites.push(FaceComposite { face: id, members });
    }
    Ok(())
}

/// One pass over the short edges; true if any edge was collapsed.
fn edge_pass(
    ov: &mut Overlay,
    o: &DefeatureOptions,
    rep: &mut DefeatureReport,
    seen: &mut BTreeSet<(HealCode, EntityId)>,
) -> Result<bool, BooleanError> {
    let found = heal_check(&*ov, &o.heal(ov))?;
    let edges: Vec<EntityId> = found.with_code(HealCode::SmallEdge).map(|f| f.entity).collect();
    let mut progress = false;
    for e in edges {
        if !ov.is_alive(e) || seen.contains(&(HealCode::SmallEdge, e)) {
            continue;
        }
        let Some((a, b)) = ov.edge_ends(e) else { continue };
        if a == b {
            refuse(rep, seen, HealCode::SmallEdge, e, "a closed edge cannot be collapsed".into());
            continue;
        }
        let into = a.min(b);
        let dropped = a.max(b);
        let faces = faces_of_edge(ov, e);
        let thin = faces.iter().copied().find(|&f| {
            ov.boundary(f)
                .iter()
                .find(|i| i.cell == e)
                .is_some_and(|use_| ov.boundary(f).iter().filter(|i| i.ring == use_.ring).count() <= 3)
        });
        if let Some(f) = thin {
            let why = format!("collapsing it would leave {f} with two edges; the overlay cannot remove such a face (composite it first)");
            refuse(rep, seen, HealCode::SmallEdge, e, why);
            continue;
        }
        let others = ov.coboundary(dropped).iter().filter(|i| i.cell != e && ov.dim_of(i.cell) == Some(Dim::Edge)).count();
        if others == 0 && e.kind() != EntityKind::TopoEdge {
            refuse(rep, seen, HealCode::SmallEdge, e, "collapsing this virtual edge could not be undone by id".into());
            continue;
        }
        // Faces whose loops change: those of the edge and those around the dropped vertex.
        let mut around = faces;
        for i in ov.coboundary(dropped) {
            if ov.dim_of(i.cell) == Some(Dim::Edge) {
                around.extend(faces_of_edge(ov, i.cell));
            }
        }
        let area: f64 = around.iter().map(|&f| face_area(ov, f)).sum();
        match ov.collapse_edge(e, into) {
            Ok(c) => {
                rep.feature_volume_bound += c.gap * area;
                // An id that names this collapse alone: a copy it minted, else the host edge.
                rep.undo.push(c.repointed.first().map_or(e, |r| r.1));
                rep.collapsed.push(EdgeCollapse {
                    edge: e,
                    into,
                    dropped: c.dropped_vertex,
                    gap: c.gap,
                    copies: c.repointed.iter().map(|r| r.1).collect(),
                });
                progress = true;
            }
            Err(err) => refuse(rep, seen, HealCode::SmallEdge, e, format!("collapse refused: {err}")),
        }
    }
    Ok(progress)
}

/// Defeature the overlay view in place: merge small and sliver faces, then collapse short
/// edges. Deterministic; running it again on its own result changes nothing.
///
/// # Errors
/// A failed `heal_check` scan or an overlay failure that is not a refusal of one finding.
pub fn defeature(ov: &mut Overlay, o: &DefeatureOptions) -> Result<DefeatureReport, BooleanError> {
    defeature_capped(ov, o, MAX_PASSES)
}

/// [`defeature`] with the edge phase limited to `max_passes` passes (the op uses 16). When every
/// pass made progress the report has `pass_cap_reached` set.
///
/// # Errors
/// As [`defeature`].
pub fn defeature_capped(ov: &mut Overlay, o: &DefeatureOptions, max_passes: usize) -> Result<DefeatureReport, BooleanError> {
    let mut rep = DefeatureReport::default();
    let mut seen: BTreeSet<(HealCode, EntityId)> = BTreeSet::new();
    face_phase(ov, o, &mut rep, &mut seen)?;
    let mut exhausted = max_passes > 0;
    for _ in 0..max_passes {
        if !edge_pass(ov, o, &mut rep, &mut seen)? {
            exhausted = false;
            break;
        }
    }
    rep.pass_cap_reached = exhausted;
    // A later collapse can retire the copy of an earlier one: report the copies still in the view.
    for c in &mut rep.collapsed {
        c.copies.retain(|&e| ov.is_alive(e));
    }
    Ok(rep)
}

/// `model.defeature {entities?, small_edge?, small_face_area?, sliver_aspect?, sliver_width?}`:
/// virtual defeaturing of what `model.heal_check` reports (see [`mod@crate::defeature`]).
///
/// Small and sliver faces are merged with a neighbour (`model.composite_faces`), then short
/// edges are collapsed (`model.collapse_edge`). Geometry is untouched; `model.remove_virtual`
/// undoes each step (the ids are in the `defeature.summary` note, in the order made; it is a
/// warning, so shown by default, when a finding was left as it is, else an info note). On a
/// model with nothing to do the op changes nothing, so the state hash stays equal. Findings
/// the overlay cannot express are left as they are, each with a `defeature.refused` warning;
/// a composite on a periodic surface is counted in `v2b_refusals`.
/// Outputs: the composite `faces` and the virtual `edges` that replace re-pointed edges.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Defeature {
    /// The cells to scan (default: everything).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-entity-kind" = ["TopoVertex", "TopoEdge", "TopoFace", "TopoVolume", "TopoBody"]))]
    pub entities: Option<Vec<EntityId>>,
    /// Length at or below which an edge is collapsed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub small_edge: Option<f64>,
    /// Area at or below which a face is merged with a neighbour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub small_face_area: Option<f64>,
    /// Aspect ratio at or above which a thin planar face is a sliver.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sliver_aspect: Option<f64>,
    /// Width at or below which a thin planar face is a sliver.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sliver_width: Option<f64>,
}

const DEFEATURE_OUTPUTS: &[OutputRole] = &[
    OutputRole::new("faces", &[EntityKind::PartitionFace], Cardinality::Many, "The composite faces."),
    OutputRole::new("edges", &[EntityKind::PartitionEdge], Cardinality::Many, "Virtual copies of the edges re-pointed by collapses."),
];

impl Defeature {
    fn options(&self) -> DefeatureOptions {
        DefeatureOptions {
            entities: self.entities.clone(),
            small_edge: self.small_edge,
            small_face_area: self.small_face_area,
            sliver_aspect: self.sliver_aspect,
            sliver_width: self.sliver_width,
        }
    }
}

impl TypedOp for Defeature {
    const NAME: &'static str = "model.defeature";
    const OUTPUTS: &'static [OutputRole] = DEFEATURE_OUTPUTS;

    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let o = self.options();
        let layer = ctx.layer::<ModelLayer>()?;
        for &e in o.entities.iter().flatten() {
            match Dim::of_real_kind(e.kind()) {
                Some(_) if layer.host().is_alive(e) => {}
                Some(_) => return Err(OpError::UnknownEntity(e)),
                None => return Err(OpError::Invalid(format!("{e} is not a topology cell"))),
            }
        }
        if layer.overlay().is_some_and(|ov| ov.ops().iter().any(|op| matches!(op, VirtualOp::PartitionVolume { .. }))) {
            return Err(OpError::Invalid(
                "the model has a realized split (a volume partition): undo the split with model.unsplit_realized first".into(),
            ));
        }
        // A dry run on a copy: an op that edits nothing must not create an overlay (that moves
        // the state hash).
        let mut scratch = match layer.overlay() {
            Some(ov) => (**ov).clone(),
            None => Overlay::new(Arc::clone(layer.topo_host()) as Arc<dyn TopologyView>),
        };
        let plan = defeature(&mut scratch, &o)?;
        let rep = if plan.is_empty() {
            plan
        } else {
            model_overlay_txn(
                ctx,
                |_, ov| defeature(ov, &o).map_err(OpError::from),
                |r, _| {
                    let faces: Vec<EntityId> = r.composites.iter().map(|c| c.face).collect();
                    let edges: Vec<EntityId> = r.collapsed.iter().flat_map(|c| c.copies.iter().copied()).collect();
                    let mut roles = Vec::new();
                    if !faces.is_empty() {
                        roles.push(("faces", faces));
                    }
                    if !edges.is_empty() {
                        roles.push(("edges", edges));
                    }
                    roles
                },
            )?
        };
        if rep.pass_cap_reached {
            ctx.warn(
                "defeature.pass_cap",
                format!("the edge phase stopped at its limit of {MAX_PASSES} passes while it was still collapsing edges: short edges may remain, run model.defeature again"),
                &[],
            );
        }
        for r in &rep.refused {
            ctx.warn("defeature.refused", format!("{} {}: {}", r.code.as_str(), r.entity, r.reason), &[r.entity]);
        }
        let undo: Vec<String> = rep.undo.iter().map(|u| u.to_string()).collect();
        // Visible at the default verbosity when something was left as it is.
        let say = if rep.refused.is_empty() && !rep.pass_cap_reached { ApplyCtx::info } else { ApplyCtx::warn };
        say(
            ctx,
            "defeature.summary",
            format!(
                "composites={} collapsed={} refused={} v2b_refusals={} feature_volume_bound={:e} undo=[{}]",
                rep.composites.len(),
                rep.collapsed.len(),
                rep.refused.len(),
                rep.v2b_refusals,
                rep.feature_volume_bound,
                undo.join(",")
            ),
            &[],
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_topo_api::{CellComplex, OpId, fixtures};

    /// A 1 x 1 x 1e-4 plate: its four thin edges are short.
    fn plate() -> Overlay {
        let mut t = CellComplex::new();
        fixtures::with_op(&mut t, OpId(1), |t| fixtures::brick(t, sm_core::Point3::new(0.0, 0.0, 0.0), [1.0, 1.0, 1e-4])).unwrap();
        Overlay::new(Arc::new(t))
    }

    fn opts() -> DefeatureOptions {
        DefeatureOptions { small_edge: Some(1e-3), ..DefeatureOptions::default() }
    }

    /// Reaching the pass cap while still collapsing is reported; finishing within it is not.
    #[test]
    fn the_pass_cap_is_reported() {
        let full = defeature(&mut plate(), &opts()).unwrap();
        assert!(!full.collapsed.is_empty(), "the plate has short edges to collapse");
        assert!(!full.pass_cap_reached, "{full:?}");
        let capped = defeature_capped(&mut plate(), &opts(), 1).unwrap();
        assert!(capped.pass_cap_reached, "{capped:?}");
        assert!(capped.collapsed.len() <= full.collapsed.len());
        // No passes allowed: nothing collapses and nothing is claimed.
        let none = defeature_capped(&mut plate(), &opts(), 0).unwrap();
        assert!(none.collapsed.is_empty() && !none.pass_cap_reached);
    }
}
