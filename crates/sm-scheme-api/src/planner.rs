//! Planning: assemble the [`MeshingProblem`] from intent, model and schemes, resolve schemes
//! (claims, copy classes, intent chain, registry fallbacks, piece hints, impositions, auto
//! scoring), solve corners and intervals, and schedule the jobs.
//!
//! Planning order (see `DESIGN.md`):
//! 1. region, deck constraints, boundary-layer requests;
//! 2. volumes, then groups (their requirements constrain faces and curves);
//! 3. user copies, copy closure and classes;
//! 4. faces (closure and classes again after each requirement that adds copies);
//! 5. curves (likewise);
//! 6. final classes, copy-member caps check;
//! 7. corners, sizing and scheme intervals, solve;
//! 8. footprints and waves.

use crate::caps::Caps;
use crate::classes::{ClassInput, build_classes, fill_vertex_maps};
use crate::copy;
use crate::driver::{Driver, Rejections};
use crate::error::{Attempt, FailureKind, Infeasible, Phase, Result, SchemeError};
use crate::firm::{Firm, Firmness};
use crate::geom;
use crate::instances::{self, InstanceMode, InstanceStats};
use crate::intent::{IntervalRequest, MeshIntent, Params, RequestCascade, SchemeChoice, SchemeName};
use crate::levels::{self, EdgeSlabs, LayerMode, LevelConfig};
use crate::plan::{CopyClass, CopyMode, Plan, TransformPlan};
use crate::problem::{
    ConstraintId, CopyConstraint, CopyFit, CopyReason, Imposition, IntervalConstraint, IntervalSink, MeshConstraint, MeshingProblem, Need,
    Origin, Requirements, Role, Scope, Selection, TargetPlan,
};
use crate::schedule::{ScheduleInput, schedule};
use crate::scheme::{Applicability, IntervalCtx, MeshInput, PlanCtx};
use crate::sizing::{SizeField, field_for};
use crate::target::{GroupId, Job, SchemeDim, Target, TransformId, piece_of};
use crate::vertex::{FaceLayout, VertexRule, VertexType};
use sm_core::{EntityId, EntityKind, Transform};
use sm_model_api::{Deck, FaceKindView, PieceRef, PieceShape};
use sm_topo_api::{CornerKey, Dim, TopologyViewExt};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

pub(crate) struct Region {
    pub volumes: Vec<EntityId>,
    pub groups: Vec<(GroupId, Vec<EntityId>)>,
    pub grouped: BTreeMap<EntityId, GroupId>,
    pub vol_faces: BTreeMap<EntityId, Vec<EntityId>>,
    pub faces: Vec<EntityId>,
    pub edges: Vec<EntityId>,
    pub vertices: Vec<EntityId>,
}

impl Region {
    /// Is `t` a target of the region (sorted tables, binary search)?
    pub(crate) fn contains(&self, t: Target) -> bool {
        match t {
            Target::Curve(e) => self.edges.binary_search(&e).is_ok(),
            Target::Surface(f) => self.faces.binary_search(&f).is_ok(),
            Target::Volume(v) => self.volumes.binary_search(&v).is_ok(),
            Target::Group(g) => self.groups.iter().any(|(id, _)| *id == g),
        }
    }
}

/// The strict sub-entity targets of `t` inside the region: edges (boundary and embedded) of a
/// face; faces, their edges and embedded edges of a piece or of every member of a group.
fn children_in(input: &MeshInput<'_>, region: &Region, t: Target) -> Result<BTreeSet<Target>> {
    let mut out = BTreeSet::new();
    // Boundary edges and embedded (wire) edges of a face are its curve children.
    let add_face = |f: EntityId, out: &mut BTreeSet<Target>| {
        out.insert(Target::Surface(f));
        for e in input.face_edges(f).into_iter().chain(input.embedded_edges(f)) {
            out.insert(Target::Curve(e));
        }
    };
    let add_embedded = |v: EntityId, out: &mut BTreeSet<Target>| {
        for e in input.embedded_edges(v) {
            out.insert(Target::Curve(e));
        }
    };
    let add_piece = |v: EntityId, out: &mut BTreeSet<Target>| {
        add_embedded(v, out);
        for f in region.vol_faces.get(&v).map(Vec::as_slice).unwrap_or(&[]) {
            add_face(*f, out);
        }
    };
    match t {
        Target::Curve(_) => {}
        Target::Surface(f) => {
            for e in input.face_edges(f).into_iter().chain(input.embedded_edges(f)) {
                out.insert(Target::Curve(e));
            }
        }
        Target::Volume(v) => add_piece(v, &mut out),
        Target::Group(g) => {
            for (id, members) in &region.groups {
                if *id == g {
                    for m in members {
                        add_piece(*m, &mut out);
                    }
                }
            }
        }
    }
    Ok(out)
}

fn sorted<T: Ord>(mut v: Vec<T>) -> Vec<T> {
    v.sort();
    v.dedup();
    v
}

/// A requirement a candidate scheme must satisfy.
#[derive(Clone, Debug)]
struct NeedRef {
    child: Target,
    need: Need,
    firmness: Firmness,
    by: Target,
    id: ConstraintId,
    from_intent: bool,
}

fn violates(n: &Need, name: &SchemeName, caps: Caps) -> bool {
    match n {
        Need::Schemes(names) => !names.contains(name),
        Need::Caps(c) => !caps.contains(*c),
        Need::Forbid(c) => caps.intersects(*c),
    }
}

/// Caps a claimed child shows to impositions: what its claimer produces on surfaces.
/// The placeholder row of a copy member (the class index and caps are set by `fix_copy_rows`).
fn copy_row(t: Target, root: Target) -> TargetPlan {
    TargetPlan {
        target: t,
        scheme: SchemeName::new(SchemeName::COPY),
        params: Params::empty(),
        data: Params::empty(),
        caps: Caps::INHERIT,
        selection: Selection::Copy { class: 0 },
        reason: format!("copy of {root:?}"),
    }
}

fn child_caps(claimer: Caps) -> Caps {
    claimer & (Caps::TRI | Caps::QUAD | Caps::STRUCTURED | Caps::BLOCK_STRUCTURED | Caps::POLY)
}

enum Cand {
    Chain(SchemeChoice, Selection),
}

impl<'r> Driver<'r> {
    pub(crate) fn region(&self, input: &MeshInput<'_>, intent: &MeshIntent) -> Result<Region> {
        let selected = sorted(input.selection.to_vec());
        let is_face = |id: &EntityId| matches!(id.kind(), EntityKind::TopoFace | EntityKind::PartitionFace);
        // Surface-only selection: faces of the view, no pieces.
        let surface_only = !selected.is_empty() && selected.iter().all(is_face);
        let (volumes, picked_faces) = if surface_only {
            for f in &selected {
                if input.topo.dim_of(*f) != Some(Dim::Face) || !input.topo.is_alive(*f) {
                    return Err(SchemeError::Input(format!("{f} is not a live face of the view")));
                }
            }
            (Vec::new(), selected)
        } else {
            if let Some(v) = selected.iter().find(|v| piece_of(**v).is_none()) {
                return Err(SchemeError::Input(format!(
                    "{v} is not a TopoVolume or PartitionCell (a selection is all pieces or all faces)"
                )));
            }
            (selected, Vec::new())
        };
        let mut grouped = BTreeMap::new();
        let mut groups = Vec::new();
        for g in &intent.groups {
            if g.id.0 >= TransformId::GROUP_BASE {
                return Err(SchemeError::Input(format!("group id {:?} is reserved", g.id)));
            }
            let members = sorted(g.members.clone());
            for m in &members {
                if volumes.binary_search(m).is_err() {
                    return Err(SchemeError::Input(format!("group {:?}: member {m} is not selected", g.id)));
                }
                if grouped.insert(*m, g.id).is_some() {
                    return Err(SchemeError::Input(format!("{m} is in two groups")));
                }
            }
            groups.push((g.id, members));
        }
        groups.sort();
        let mut faces: BTreeSet<EntityId> = picked_faces.into_iter().collect();
        let mut vol_faces = BTreeMap::new();
        for v in &volumes {
            let f = input.piece_faces(Target::Volume(*v))?;
            faces.extend(f.iter().copied());
            vol_faces.insert(*v, f);
        }
        let faces: Vec<EntityId> = faces.into_iter().collect();
        // Embedded members (W0f gaps 2): the wire edges and points of every selected face and
        // piece get curve targets and vertex nodes, so the parent's mesh can conform to them.
        let parents = || faces.iter().chain(volumes.iter());
        let edges =
            sorted(faces.iter().flat_map(|f| input.face_edges(*f)).chain(parents().flat_map(|p| input.embedded_edges(*p))).collect());
        let vertices = sorted(
            edges
                .iter()
                .filter_map(|e| input.topo.edge_ends(*e))
                .flat_map(|(a, b)| [a, b])
                .chain(parents().flat_map(|p| input.embedded_vertices(*p)))
                .collect(),
        );
        Ok(Region { volumes, groups, grouped, vol_faces, faces, edges, vertices })
    }

    /// Assemble and solve the problem.
    pub fn plan(&self, input: &MeshInput<'_>, intent: &MeshIntent) -> Result<Plan> {
        self.plan_with(input, intent, &Rejections::default())
    }

    /// Assemble and solve the problem, skipping rejected `(target, scheme)` pairs. The same
    /// `(intent, rejections)` always gives the same plan.
    pub fn plan_with(&self, input: &MeshInput<'_>, intent: &MeshIntent, rej: &Rejections) -> Result<Plan> {
        intent.check()?;
        let region = self.region(input, intent)?;
        Planner::new(self, input, intent, rej, region).run().map(|(plan, _)| plan)
    }

    /// [`Driver::plan_with`] that also returns what the volume copy detector saw
    /// ([`InstanceStats`]; `None` with [`InstanceMode::Off`]). The plan is the same.
    pub fn plan_with_stats(&self, input: &MeshInput<'_>, intent: &MeshIntent, rej: &Rejections) -> Result<(Plan, Option<InstanceStats>)> {
        intent.check()?;
        let region = self.region(input, intent)?;
        Planner::new(self, input, intent, rej, region).run()
    }
}

struct Planner<'a, 'r> {
    drv: &'a Driver<'r>,
    input: &'a MeshInput<'a>,
    intent: &'a MeshIntent,
    rej: &'a Rejections,
    cx: PlanCtx<'a>,
    region: Region,
    p: MeshingProblem,
    plans: BTreeMap<Target, TargetPlan>,
    /// Targets whose chosen scheme is a hard intent.
    hard: BTreeSet<Target>,
    /// Targets whose intent is a hard non-copy scheme (known before they are planned).
    intent_hard: BTreeSet<Target>,
    copy_intent: BTreeSet<Target>,
    claimed: BTreeMap<Target, Target>,
    attempts: Vec<Attempt>,
    classes: Vec<CopyClass>,
    /// Faces written by a set copy, with its constraint id.
    assembled: BTreeMap<Target, ConstraintId>,
    /// Set copies before this index were vetted and closed.
    set_checked: usize,
    class_ix: BTreeMap<Target, (usize, Option<usize>)>,
    closed: BTreeSet<ConstraintId>,
    checked: usize,
    tol: f64,
    /// Impositions by constrained child (append-only, synced before each resolve).
    imp_ix: BTreeMap<Target, Vec<usize>>,
    imp_seen: usize,
    /// The slabs of the edges that level layers marked.
    levels: Vec<EdgeSlabs>,
    /// The pieces that level layers fixed the counts of (ascending).
    leveled: Vec<Target>,
}

impl<'a, 'r> Planner<'a, 'r> {
    fn new(drv: &'a Driver<'r>, input: &'a MeshInput<'a>, intent: &'a MeshIntent, rej: &'a Rejections, region: Region) -> Self {
        let mut intent_hard = BTreeSet::new();
        let mut copy_intent = BTreeSet::new();
        for (id, ei) in &intent.entities {
            let t = match id.kind() {
                EntityKind::TopoEdge | EntityKind::PartitionEdge => Target::Curve(*id),
                EntityKind::TopoFace | EntityKind::PartitionFace => Target::Surface(*id),
                EntityKind::TopoVolume | EntityKind::PartitionCell => Target::Volume(*id),
                _ => continue,
            };
            if let Some(ch) = &ei.scheme {
                if ch.name.as_str() == SchemeName::COPY {
                    copy_intent.insert(t);
                } else if ch.firmness == Firmness::Hard {
                    intent_hard.insert(t);
                }
            }
        }
        for g in &intent.groups {
            if g.scheme.as_ref().is_some_and(|c| c.firmness == Firmness::Hard) {
                intent_hard.insert(Target::Group(g.id));
            }
        }
        let tol = drv.options.copy_tolerance.unwrap_or(input.topo.tolerance().linear);
        Self {
            drv,
            input,
            intent,
            rej,
            cx: PlanCtx { input, intent },
            region,
            p: MeshingProblem::default(),
            plans: BTreeMap::new(),
            hard: BTreeSet::new(),
            intent_hard,
            copy_intent,
            claimed: BTreeMap::new(),
            attempts: Vec::new(),
            classes: Vec::new(),
            assembled: BTreeMap::new(),
            set_checked: 0,
            class_ix: BTreeMap::new(),
            closed: BTreeSet::new(),
            checked: 0,
            tol,
            imp_ix: BTreeMap::new(),
            imp_seen: 0,
            levels: Vec::new(),
            leveled: Vec::new(),
        }
    }

    fn run(mut self) -> Result<(Plan, Option<InstanceStats>)> {
        if self.intent.defaults.layers == LayerMode::Level && self.drv.options.instances != InstanceMode::Off {
            return Err(SchemeError::Input(
                "level layers are not combined with volume instancing (set the layer mode off or the instance mode off)".into(),
            ));
        }
        self.p.vertices = self.region.vertices.clone();
        self.deck()?;
        self.boundary_layers()?;
        self.plan_volumes()?;
        self.user_copies()?;
        self.refresh_copies()?;
        let faces: Vec<Target> = self.region.faces.iter().map(|f| Target::Surface(*f)).collect();
        self.plan_all(&faces)?;
        let edges: Vec<Target> = self.region.edges.iter().map(|e| Target::Curve(*e)).collect();
        self.plan_all(&edges)?;
        self.finish_copies()?;

        // Corner requests from intent, then corner picking per face with a rule.
        for c in &self.intent.corners {
            if self.region.faces.binary_search(&c.corner.face).is_ok() {
                self.p.push_vertex_type(Origin::Intent, c.corner, c.vertex_type);
            }
        }
        let layouts = self.pick_corners().map_err(|e| self.blame(e))?;

        // Intervals: intent and sizing goals, curve-copy equalities, then scheme equations.
        self.sizing_constraints()?;
        let eqs: Vec<(EntityId, EntityId)> = self
            .p
            .copies
            .iter()
            .filter_map(|r| match (r.item.source, r.item.target) {
                (Target::Curve(a), Target::Curve(b)) => Some((a, b)),
                _ => None,
            })
            .collect();
        for (a, b) in eqs {
            self.p.push_interval(Origin::Driver, IntervalConstraint::sum_equal(&[a], &[b]));
        }
        // The real slits at one position of a class have as many intervals as each other: the faces that carry
        // the position take that many nodes (face-sets design 2).
        let slit_rows: Vec<(EntityId, EntityId)> = self
            .classes
            .iter()
            .flat_map(|c| c.slits.iter())
            .flat_map(|p| p.edges().windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>())
            .collect();
        for (a, b) in slit_rows {
            self.p.push_interval(Origin::Driver, IntervalConstraint::sum_equal(&[a], &[b]));
        }
        // An assembled edge has as many intervals as its chain's edges together (face-sets design 1.2).
        let rows: Vec<(ConstraintId, EntityId, Vec<EntityId>)> = self
            .assembled
            .iter()
            .filter_map(|(t, set)| {
                let Target::Curve(e) = t else { return None };
                let chain = self.p.set_copy(*set)?.item.chains.iter().find(|c| c.target == *e)?;
                Some((*set, *e, chain.sources.iter().map(|x| x.0).collect()))
            })
            .collect();
        for (set, e, chain) in rows {
            let origin = self.p.record_origin(set).cloned().unwrap_or(Origin::Driver);
            self.p.push_interval(origin, IntervalConstraint::sum_equal(&[e], &chain));
        }
        let floors = self.keep_fine_edges();
        let roles: Vec<(Target, Role)> = self.p.roles.iter().map(|r| r.item).collect();
        let mut tps: Vec<TargetPlan> = self.plans.values().cloned().collect();
        if self.intent.defaults.layers == LayerMode::Level {
            let icx = IntervalCtx { input: self.input, layouts: &layouts, roles: &roles, targets: &tps, leveled: &[] };
            self.levels = self.level_pass(&icx)?;
            // An edge may have been given another scheme: the scheme rows below read the new plan.
            tps = self.plans.values().cloned().collect();
        }
        let leveled = self.leveled.clone();
        let icx = IntervalCtx { input: self.input, layouts: &layouts, roles: &roles, targets: &tps, leveled: &leveled };
        for tp in &tps {
            if tp.scheme.as_str() == SchemeName::COPY || matches!(tp.selection, Selection::Claimed { .. }) {
                continue;
            }
            let s = self
                .drv
                .registry
                .get(tp.target.dim(), tp.scheme.as_str())
                .ok_or_else(|| SchemeError::UnknownScheme { name: tp.scheme.clone(), target: tp.target })?;
            s.interval_constraints(&icx, tp.target, &tp.params, &mut IntervalSink::new(&mut self.p, &tp.scheme, tp.target))?;
        }
        let mut solved = self.drv.solver.solve(&self.region.edges, &self.p.intervals);
        // The floors are a preference: a hard count or bound that reaches a source edge through the
        // copy equalities and chain rows can make them unsatisfiable. Retry only on a proven
        // infeasibility whose conflict names a floor, and drop only the floors it names (a refusal
        // that carries a code, such as the effort or node-budget ones, proves nothing and is not
        // retried). Each round drops at least one floor, so the loop ends.
        let mut live: BTreeSet<ConstraintId> = floors.iter().copied().collect();
        while let Err(inf) = &solved {
            let named: Vec<ConstraintId> = inf.constraints.iter().copied().filter(|c| live.contains(c)).collect();
            if named.is_empty() || refusal_code(&inf.reason).is_some() {
                break;
            }
            for id in &named {
                live.remove(id);
                let edge = self.p.intervals.iter().find(|r| r.id == *id).and_then(|r| match r.item {
                    IntervalConstraint::Range { edge, .. } => Some(edge),
                    _ => None,
                });
                if let Some(edge) = edge {
                    self.attempts.push(Attempt {
                        target: Target::Curve(edge),
                        scheme: SchemeName::new("set-chain-floor"),
                        phase: Phase::Intervals,
                        kind: FailureKind::Constraint,
                        message: format!("the floor {id:?} on the source edge {edge} is dropped: {}", inf.reason),
                        code: None,
                    });
                }
            }
            self.p.intervals.retain(|r| !named.contains(&r.id));
            solved = self.drv.solver.solve(&self.region.edges, &self.p.intervals);
        }
        let intervals = match solved {
            Ok(v) => v,
            Err(e) => return Err(self.blame(self.levels_conflict(e).into())),
        };

        let stats = self.apply_instances(&intervals, &layouts)?;
        let transforms = self.plan_transforms()?;
        self.p.targets = std::mem::take(&mut self.plans).into_values().collect();
        self.p.invalidate();
        let groups: BTreeMap<GroupId, Vec<EntityId>> = self.region.groups.iter().cloned().collect();
        let plans: BTreeMap<Target, TargetPlan> = self.p.targets.iter().map(|t| (t.target, t.clone())).collect();
        let scheduled = schedule(&ScheduleInput {
            input: self.input,
            plans: &plans,
            problem: &self.p,
            classes: &self.classes,
            transforms: &transforms,
            groups: &groups,
            grouped: &self.region.grouped,
        });
        let (footprints, waves) = match scheduled {
            Err(SchemeError::Schedule { jobs, constraints, reason }) => return Err(self.blame_cycle(jobs, constraints, reason)),
            other => other?,
        };
        Ok((
            Plan {
                instances: stats.clone(),
                levels: self.levels,
                problem: self.p,
                intervals,
                layouts,
                copies: self.classes,
                transforms,
                footprints,
                waves,
                rejections: self.rej.clone(),
                attempts: self.attempts,
                sizing: self.intent.defaults.sizing.clone(),
                index: Default::default(),
            },
            stats,
        ))
    }

    // ------------------------------------------------------------------ level layers

    /// Level layers (W6-11): ask the volume schemes for their columns, close the layer heights over the vertical
    /// edges the pieces share, and fix the interval count of every edge of a leveled piece (hard rows with
    /// [`Origin::Levels`]). Returns the slabs of the marked edges. Only called with [`LayerMode::Level`].
    fn level_pass(&mut self, icx: &IntervalCtx<'_>) -> Result<Vec<EdgeSlabs>> {
        let mut pieces = Vec::new();
        for tp in &self.plans {
            let tp = tp.1;
            if tp.target.dim() != SchemeDim::Volume
                || tp.scheme.as_str() == SchemeName::COPY
                || matches!(tp.selection, Selection::Claimed { .. })
            {
                continue;
            }
            let s = self
                .drv
                .registry
                .get(tp.target.dim(), tp.scheme.as_str())
                .ok_or_else(|| SchemeError::UnknownScheme { name: tp.scheme.clone(), target: tp.target })?;
            if let Some(lc) = s.level_columns(icx, tp.target, &tp.params)? {
                pieces.push((tp.target, lc));
            }
        }
        if pieces.is_empty() {
            return Ok(Vec::new());
        }
        // The goal of an edge in intervals: the finest of its goal and count rows.
        let mut goals: BTreeMap<EntityId, f64> = BTreeMap::new();
        for r in &self.p.intervals {
            match &r.item {
                IntervalConstraint::Goal { edge, goal } => {
                    let g = goals.entry(*edge).or_insert(0.0);
                    *g = g.max(*goal);
                }
                IntervalConstraint::Fixed { edge, count, .. } => {
                    let g = goals.entry(*edge).or_insert(0.0);
                    *g = g.max(f64::from(*count));
                }
                _ => {}
            }
        }
        let goal_of = |e: EntityId| goals.get(&e).copied().unwrap_or(1.0);
        let cfg = LevelConfig { tolerance: self.input.topo.tolerance().linear, weight_floor: self.intent.defaults.layers_floor() };
        let closure = levels::close_levels(&pieces, &goal_of, &cfg).map_err(|e| SchemeError::Input(format!("level layers: {e}")))?;
        let edge_name = |t: crate::Target| t.entity().map_or_else(|| format!("{t:?}"), |e| e.to_string());
        let slab_text = |e: EntityId| match closure.slabs.binary_search_by(|s| s.edge.cmp(&e)) {
            Ok(i) => format!("slabs {:?} at the cuts {:?}", closure.slabs[i].counts, closure.slabs[i].cuts),
            Err(_) => "one slab".to_owned(),
        };
        // A hard count on an edge that differs from the closure's is refused, naming the volume that asked.
        for t in &closure.totals {
            for r in &self.p.intervals {
                if let IntervalConstraint::Fixed { edge, count, firmness: Firmness::Hard } = &r.item
                    && *edge == t.edge
                    && *count != t.count
                {
                    return Err(SchemeError::Input(format!(
                        "edge {}: level layers need {} intervals ({}), asked by {}; {:?} fixed {}",
                        t.edge,
                        t.count,
                        slab_text(t.edge),
                        edge_name(t.asked_by),
                        r.origin,
                        count
                    )));
                }
            }
        }
        // The edges with slabs need a curve scheme that puts nodes at the cuts.
        for s in &closure.slabs {
            let t = Target::Curve(s.edge);
            let Some(tp) = self.plans.get(&t) else { continue };
            let asker = edge_name(s.asked_by[0]);
            if tp.scheme.as_str() == SchemeName::COPY
                || !matches!(
                    tp.selection,
                    Selection::Auto { .. }
                        | Selection::Imposed { .. }
                        | Selection::Intent { .. }
                        | Selection::Registry { .. }
                        | Selection::PieceShape
                )
            {
                return Err(SchemeError::Input(format!(
                    "edge {}: level layers need nodes at given heights (asked by {asker}), but the edge is not meshed by a scheme of its own ({:?})",
                    s.edge, tp.selection
                )));
            }
            let sch = self
                .drv
                .registry
                .get(SchemeDim::Curve, tp.scheme.as_str())
                .ok_or_else(|| SchemeError::UnknownScheme { name: tp.scheme.clone(), target: t })?;
            if sch.honours_slabs(&tp.params) {
                continue;
            }
            let refusal = || {
                SchemeError::Input(format!(
                    "edge {}: has layer slabs asked by {asker}; the scheme `{}` cannot place a node at a given fraction; give the edge a scheme that can (`equal`) or switch level layers off",
                    s.edge, tp.scheme
                ))
            };
            if self.hard.contains(&t)
                || self.intent_hard.contains(&t)
                || matches!(tp.selection, Selection::Intent { .. } | Selection::Registry { .. })
            {
                return Err(refusal());
            }
            // Chosen automatically: take the first candidate that honours slabs.
            let names: Vec<SchemeName> = if !self.intent.defaults.auto.curve.is_empty() {
                self.intent.defaults.auto.curve.clone()
            } else if !self.drv.registry.auto(SchemeDim::Curve).is_empty() {
                self.drv.registry.auto(SchemeDim::Curve).to_vec()
            } else {
                self.drv.registry.of_dim(SchemeDim::Curve).map(|s| SchemeName::new(s.name())).collect()
            };
            let mut found = None;
            for n in names {
                let Some(c) = self.drv.registry.get(SchemeDim::Curve, n.as_str()) else { continue };
                if !c.honours_slabs(&Params::empty()) {
                    continue;
                }
                if let Applicability::Applicable { score, reason } = c.applicability(&self.cx, t, &Params::empty()) {
                    found = Some((n, score, reason));
                    break;
                }
            }
            let Some((n, score, reason)) = found else { return Err(refusal()) };
            let old = tp.scheme.clone();
            let new = self.tp(t, SchemeChoice::new(n.as_str(), Firmness::Default), Selection::Auto { score }, reason);
            self.plans.insert(t, new);
            self.attempts.push(Attempt {
                target: t,
                scheme: old,
                phase: Phase::Intervals,
                kind: FailureKind::Rejected,
                message: format!("level layers: the edge has slabs asked by {asker} and `{n}` places its nodes at them"),
                code: None,
            });
        }
        for t in &closure.totals {
            if self.region.edges.binary_search(&t.edge).is_err() {
                continue;
            }
            self.p.push_interval(
                Origin::Levels { asked_by: t.asked_by },
                IntervalConstraint::Fixed { edge: t.edge, count: t.count, firmness: Firmness::Hard },
            );
        }
        self.leveled = closure.leveled.clone();
        Ok(closure.slabs)
    }

    /// A conflict that involves a level-layer row says so, naming the edge and the volume that asked.
    fn levels_conflict(&self, mut inf: Infeasible) -> Infeasible {
        let row = inf.constraints.iter().find_map(|id| {
            let r = self.p.intervals.iter().find(|r| r.id == *id)?;
            match (&r.origin, &r.item) {
                (Origin::Levels { asked_by }, IntervalConstraint::Fixed { edge, count, .. }) => Some((*edge, *count, *asked_by)),
                _ => None,
            }
        });
        if let Some((edge, count, by)) = row {
            let slabs = self
                .levels
                .binary_search_by(|s| s.edge.cmp(&edge))
                .ok()
                .map(|i| format!(" (slabs {:?})", self.levels[i].counts))
                .unwrap_or_default();
            let who = by.entity().map_or_else(|| format!("{by:?}"), |e| e.to_string());
            inf.reason = format!(
                "edge {edge}: level layers need {count} intervals{slabs}, asked by {who}; another row of the plan disagrees: {}",
                inf.reason
            );
        }
        inf
    }

    // ------------------------------------------------------------------ blame

    fn blame(&self, mut e: SchemeError) -> SchemeError {
        if let SchemeError::Infeasible(inf) = &mut e
            && inf.blame.is_none()
        {
            inf.blame = self.pick_blame(&inf.constraints);
        }
        e
    }

    /// A schedule error stays a schedule error unless it is a dependency cycle through a
    /// scheme-origin `Precedes` (a scheme's [`Requirements::reads`]): that becomes an
    /// [`Infeasible`] blaming the reading `(target, scheme)` (the later such constraint, if the
    /// scheme is blameable), so the driver rejects it and re-plans.
    fn blame_cycle(&self, jobs: Vec<Job>, constraints: Vec<ConstraintId>, reason: String) -> SchemeError {
        // A cycle through an assembled face (the set copy's id is listed) is the refusal of the
        // volume of the latest set copy involved.
        if reason == "dependency cycle"
            && let Some(set) = constraints.iter().rev().copied().find(|id| self.p.set_copy(*id).is_some())
        {
            return self.refuse_set(set, format!("dependency cycle through the set copy {set:?}"));
        }
        let blame = (reason == "dependency cycle")
            .then(|| {
                constraints.iter().rev().find_map(|id| {
                    let is_read = self.p.constraints.iter().any(|r| r.id == *id && matches!(r.item, MeshConstraint::Precedes { .. }));
                    match self.p.record_origin(*id)? {
                        Origin::Scheme { scheme, target }
                            if is_read
                                && scheme.as_str() != SchemeName::COPY
                                && !self.hard.contains(target)
                                && !self.rej.0.contains_key(&(*target, scheme.clone())) =>
                        {
                            Some((*target, scheme.clone()))
                        }
                        _ => None,
                    }
                })
            })
            .flatten();
        match blame {
            Some(b) => {
                let mut entities: Vec<EntityId> = jobs
                    .iter()
                    .filter_map(|j| match j {
                        Job::Generate(t) => t.entity(),
                        Job::Transform(_) => None,
                    })
                    .collect();
                entities.sort_unstable();
                entities.dedup();
                Infeasible { reason: "dependency cycle through a scheme read".into(), constraints, entities, blame: Some(b) }.into()
            }
            None => SchemeError::Schedule { jobs, constraints, reason },
        }
    }

    /// Among the involved scheme-origin constraints whose selection is not a hard intent, the
    /// lowest-dimension one; ties go to the larger (later) constraint id.
    fn pick_blame(&self, cids: &[ConstraintId]) -> Option<(Target, SchemeName)> {
        cids.iter()
            .filter_map(|id| match self.p.record_origin(*id)? {
                Origin::Scheme { scheme, target }
                    if scheme.as_str() != SchemeName::COPY
                        && !self.hard.contains(target)
                        && !self.rej.0.contains_key(&(*target, scheme.clone())) =>
                {
                    Some((*id, *target, scheme.clone()))
                }
                _ => None,
            })
            .min_by_key(|(id, t, _)| (t.dim().rank(), Reverse(*id)))
            .map(|(_, t, s)| (t, s))
    }

    // ------------------------------------------------------------------ model-level constraints

    fn deck(&mut self) -> Result<()> {
        let topo = self.input.topo;
        for f in self.region.faces.clone() {
            let Some(FaceKindView::Deck { boundary, deck, side, mate }) = self.input.model.face_kind(f, topo) else {
                continue;
            };
            if self.intent.entities.get(&f).is_some_and(|e| e.boundary_layer.is_some()) {
                return Err(SchemeError::BoundaryLayerOnDeck { face: f, boundary });
            }
            let origin = Origin::Deck { boundary };
            self.p.push_imposition(
                origin.clone(),
                Imposition {
                    child: Target::Surface(f),
                    need: Need::Forbid(Caps::BOUNDARY_LAYER),
                    firmness: Firmness::Hard,
                    by: Target::Surface(f),
                },
            );
            match (deck, side, mate) {
                (Deck::Mirror { plane }, _, _) => {
                    self.p.push_constraint(origin, MeshConstraint::PlaneLock { face: f, normal: plane.normal, offset: plane.offset });
                }
                (_, sm_model_api::DeckSide::A, Some(m)) if self.region.faces.binary_search(&m).is_ok() => {
                    let c = CopyConstraint::new(Target::Surface(f), Target::Surface(m), deck.transform(), CopyReason::Deck { boundary });
                    self.p.push_copy(origin, c);
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Boundary-layer requests: a constraint per adjacent volume target, plus a soft need for
    /// a volume scheme with the boundary-layer capability.
    fn boundary_layers(&mut self) -> Result<()> {
        // A request on anything but a region face would be silently dropped: refuse it (curve
        // boundary layers do not exist yet; `MeshIntent::check` refuses non-face kinds too).
        for (id, e) in &self.intent.entities {
            if e.boundary_layer.is_some()
                && self.region.faces.binary_search(id).is_err()
                && !matches!(id.kind(), EntityKind::TopoFace | EntityKind::PartitionFace)
            {
                return Err(SchemeError::Input(format!("{id}: boundary layers are only supported on faces")));
            }
        }
        for f in self.region.faces.clone() {
            let Some(spec) = self.intent.entities.get(&f).and_then(|e| e.boundary_layer.clone()) else {
                continue;
            };
            let mut targets: Vec<Target> = Vec::new();
            let mut adjacent: Vec<EntityId> = Vec::new();
            for (v, faces) in &self.region.vol_faces {
                if faces.binary_search(&f).is_err() {
                    continue;
                }
                adjacent.push(*v);
                if !spec.into.is_empty() && !spec.into.contains(v) {
                    continue;
                }
                targets.push(match self.region.grouped.get(v) {
                    Some(g) => Target::Group(*g),
                    None => Target::Volume(*v),
                });
            }
            if let Some(v) = spec.into.iter().find(|v| !adjacent.contains(v)) {
                return Err(SchemeError::Input(format!("{f}: boundary layer `into` volume {v} is not adjacent to the face")));
            }
            for vt in sorted(targets) {
                self.p.push_constraint(Origin::Intent, MeshConstraint::BoundaryLayer { face: f, volume: vt, spec: spec.clone() });
                self.p.push_imposition(
                    Origin::Intent,
                    Imposition { child: vt, need: Need::Caps(Caps::BOUNDARY_LAYER), firmness: Firmness::Hard, by: Target::Surface(f) },
                );
            }
        }
        Ok(())
    }

    fn plan_volumes(&mut self) -> Result<()> {
        for v in self.region.volumes.clone() {
            if self.region.grouped.contains_key(&v) {
                continue;
            }
            self.plan_target(Target::Volume(v))?;
        }
        for (id, members) in self.region.groups.clone() {
            let mt: Vec<Target> = members.iter().map(|m| Target::Volume(*m)).collect();
            self.p.push_constraint(Origin::Intent, MeshConstraint::Atomic { group: id, members: mt });
            self.plan_target(Target::Group(id))?;
        }
        Ok(())
    }

    /// The refusal of the volume that contributed set copy `set` (face-sets design 4.6): it
    /// reaches the caller as `NoApplicableScheme` on that volume, with the rejected pair in
    /// `imposed_by`, so the driver re-plans without that volume's scheme and `prism` drops the
    /// volume. Any other error, or a set copy with no scheme origin, passes unchanged.
    fn refuse_set(&self, set: ConstraintId, why: String) -> SchemeError {
        match self.p.record_origin(set) {
            Some(Origin::Scheme { scheme, target }) => SchemeError::NoApplicableScheme {
                target: *target,
                tried: vec![Attempt::new(*target, scheme.clone(), Phase::Resolve, FailureKind::NotApplicable, why)],
                imposed_by: vec![(*target, scheme.clone())],
            },
            _ => SchemeError::Input(why),
        }
    }

    /// Turn a conflict between producers into the refusal of the later set copy's volume.
    fn producer_refusal(&self, e: SchemeError) -> SchemeError {
        match e {
            SchemeError::CopyConflict { first, second, reason, .. }
                if self.p.set_copy(first).is_some() && self.p.set_copy(second).is_some() =>
            {
                self.refuse_set(second.max(first), reason)
            }
            // A class whose carried slits do not fit is the refusal of the volume that carried them.
            SchemeError::CopyConflict { second, reason, .. }
                if self.p.copies.iter().any(|c| c.id == second && !c.item.fit.carried().is_empty()) =>
            {
                self.refuse_set(second, reason)
            }
            other => other,
        }
    }

    /// True if set copy `b`'s chain `c` onto an edge is the chain that set copy `a` already has onto
    /// it: the same source edges with the same senses, placed within the copy tolerance by both
    /// transforms (the source vertices of the chain land on the same points).
    fn same_chain(&self, a: ConstraintId, b: ConstraintId, c: &crate::problem::EdgeChain) -> Result<bool> {
        let (Some(ra), Some(rb)) = (self.p.set_copy(a), self.p.set_copy(b)) else { return Ok(false) };
        let Some(ca) = ra.item.chains.iter().find(|x| x.target == c.target) else { return Ok(false) };
        if ca.sources != c.sources {
            return Ok(false);
        }
        let topo = self.input.topo;
        for (e, _) in &c.sources {
            let Some((p, q)) = topo.edge_ends(*e) else { return Ok(false) };
            for v in [p, q] {
                let pt = geom::vertex_point(topo, v)?;
                if (ra.item.transform.apply_point(pt) - rb.item.transform.apply_point(pt)).norm() > self.tol {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    /// The coarse edge of a set copy follows the fine side. The solve keeps the largest relative
    /// deviation from the goals as small as it can, so a fine edge that must have as many intervals
    /// as its coarse edge (a copy, or the sum of a chain) would be coarsened to the count that the
    /// coarse edge's goal allows, and a thin fine face (a strap strip 0.02 cm wide) would fail its
    /// quality gate. A source edge of a chain therefore keeps at least the count of its own goal
    /// (rounded), unless a count was asked for it. One row per edge, charged to its set copy.
    /// Returns the ids of the rows: they are a preference, and the caller drops them when the
    /// intervals are infeasible with them (a hard count on the coarse edge).
    fn keep_fine_edges(&mut self) -> Vec<ConstraintId> {
        let mut seen: BTreeSet<EntityId> = BTreeSet::new();
        let mut rows: Vec<(Origin, EntityId, u32)> = Vec::new();
        for rec in &self.p.set_copies {
            let origin = self.p.record_origin(rec.id).cloned().unwrap_or(Origin::Driver);
            for (x, _) in rec.item.chains.iter().flat_map(|c| c.sources.iter()) {
                if !seen.insert(*x) {
                    continue;
                }
                let (mut goal, mut fixed) = (0.0f64, false);
                for r in &self.p.intervals {
                    match r.item {
                        IntervalConstraint::Goal { edge, goal: g } if edge == *x && g.is_finite() => goal = goal.max(g),
                        IntervalConstraint::Fixed { edge, .. } if edge == *x => fixed = true,
                        _ => {}
                    }
                }
                let min = goal.round();
                if !fixed && min >= 2.0 && min < f64::from(u32::MAX) {
                    rows.push((origin.clone(), *x, min as u32));
                }
            }
        }
        rows.into_iter()
            .map(|(origin, edge, min)| self.p.push_interval(origin, IntervalConstraint::Range { edge, min, max: None }))
            .collect()
    }

    /// Vet the set copies added since the last call (face-sets design 4.2 and 4.1) and close
    /// them: each chain of length 1 is a curve copy of its source edge onto the target edge,
    /// which the classes then carry. A set copy that cannot be kept is the refusal of its volume.
    fn close_set_copies(&mut self) -> Result<()> {
        let topo = self.input.topo;
        while self.set_checked < self.p.set_copies.len() {
            let rec = self.p.set_copies[self.set_checked].clone();
            self.set_checked += 1;
            let (id, s) = (rec.id, &rec.item);
            let refuse = |this: &Self, why: String| this.refuse_set(id, format!("set copy to {}: {why}", s.target));
            let inside = |f: &EntityId| self.region.faces.binary_search(f).is_ok();
            if !inside(&s.target) || !s.sources.iter().all(inside) {
                return Err(refuse(self, "the target and its sources must be faces of the meshed region".into()));
            }
            match crate::set_check::check_set_copy(topo, id, s, self.tol) {
                Ok(()) => {}
                Err(SchemeError::CopyMismatch { reason, .. }) => return Err(self.refuse_set(id, reason)),
                Err(e) => return Err(e),
            }
            let target = Target::Surface(s.target);
            if let Some(&other) = self.assembled.get(&target) {
                return Err(self.producer_refusal(SchemeError::CopyConflict {
                    target,
                    first: other,
                    second: id,
                    reason: format!("two set copies write the face {}", s.target),
                }));
            }
            // A chain of two or more edges makes its target edge an assembled curve. Two set copies
            // that chain the same edge from the same edges are one producer; any other pair conflicts.
            let mut curves: Vec<Target> = Vec::new();
            for c in s.chains.iter().filter(|c| c.sources.len() > 1) {
                let ct = Target::Curve(c.target);
                if self.region.edges.binary_search(&c.target).is_err() {
                    return Err(refuse(self, format!("the chained edge {} is not an edge of the meshed region", c.target)));
                }
                match self.assembled.get(&ct) {
                    Some(&other) => {
                        if !self.same_chain(other, id, c)? {
                            return Err(self.producer_refusal(SchemeError::CopyConflict {
                                target: ct,
                                first: other,
                                second: id,
                                reason: format!("two set copies chain the edge {} differently", c.target),
                            }));
                        }
                    }
                    None => curves.push(ct),
                }
            }
            let vm: BTreeMap<EntityId, EntityId> = s.vertex_map.iter().copied().collect();
            let mut pairs: Vec<CopyConstraint> = Vec::with_capacity(s.chains.len());
            for c in s.chains.iter().filter(|c| c.sources.len() == 1) {
                let (e, _) = c.sources[0];
                let Some((a, b)) = topo.edge_ends(e) else {
                    return Err(refuse(self, format!("source edge {e} has no ends")));
                };
                let mut evm: Vec<(EntityId, EntityId)> = Vec::with_capacity(2);
                for v in [a, b] {
                    match vm.get(&v) {
                        Some(w) => evm.push((v, *w)),
                        None => return Err(refuse(self, format!("the end {v} of source edge {e} is not in the vertex map"))),
                    }
                }
                evm.sort_unstable();
                evm.dedup();
                pairs.push(
                    CopyConstraint::new(Target::Curve(e), Target::Curve(c.target), s.transform, CopyReason::Closure { parent: id })
                        .with_vertex_map(evm),
                );
            }
            self.assembled.insert(target, id);
            for ct in curves {
                self.assembled.insert(ct, id);
            }
            for c in pairs {
                self.p.push_copy(Origin::Driver, c);
            }
        }
        Ok(())
    }

    /// `copy` schemes in the intent become copy constraints.
    fn user_copies(&mut self) -> Result<()> {
        let topo = self.input.topo;
        for (id, ei) in &self.intent.entities {
            let Some(ch) = ei.scheme.as_ref().filter(|c| c.name.as_str() == SchemeName::COPY) else {
                continue;
            };
            let t = match topo.dim_of(*id) {
                Some(Dim::Face) if self.region.faces.binary_search(id).is_ok() => Target::Surface(*id),
                Some(Dim::Edge) if self.region.edges.binary_search(id).is_ok() => Target::Curve(*id),
                _ => continue,
            };
            let source: EntityId = ch
                .params
                .get(SchemeName::COPY, "source")?
                .ok_or_else(|| SchemeError::BadParams { scheme: ch.name.clone(), reason: "missing `source`".into() })?;
            let transform: Transform = ch.params.get(SchemeName::COPY, "transform")?.unwrap_or(Transform::IDENTITY);
            let vertex_map: Vec<(EntityId, EntityId)> = sorted(ch.params.get(SchemeName::COPY, "vertex_map")?.unwrap_or_default());
            let st = match t {
                Target::Surface(_) => Target::Surface(source),
                _ => Target::Curve(source),
            };
            self.p.push_copy(Origin::Intent, CopyConstraint::new(st, t, transform, CopyReason::User).with_vertex_map(vertex_map));
        }
        Ok(())
    }

    // ------------------------------------------------------------------ copy closure and classes

    /// The largest distance between the image of a vertex under `transform` and its match in `vm`.
    fn vertex_shift(&self, transform: &Transform, vm: &[(EntityId, EntityId)]) -> Result<f64> {
        let mut worst = 0.0f64;
        for (a, b) in vm {
            let (pa, pb) = (geom::vertex_point(self.input.topo, *a)?, geom::vertex_point(self.input.topo, *b)?);
            worst = worst.max((transform.apply_point(pa) - pb).norm());
        }
        Ok(worst)
    }

    /// The fit of a curve copy derived from a morphed face copy: morphed (by the shift of its own
    /// ends) when an end moves more than the tolerance, exact otherwise.
    fn edge_fit(&self, transform: &Transform, vm: &[(EntityId, EntityId)]) -> Result<CopyFit> {
        let shift = self.vertex_shift(transform, vm)?;
        Ok(if shift > self.tol { CopyFit::morph(shift) } else { CopyFit::Exact })
    }

    /// A morphed copy must say how far it moves its vertices, and no vertex may move farther (a
    /// copy that is exact up to a small error is not a morph: it fails its verification). Nor may
    /// it declare more than it moves: the declaration loosens `verify_copy` along the path, so a
    /// generous one would hide a real mismatch.
    fn check_fit(&self, i: usize) -> Result<()> {
        let c = &self.p.copies[i].item;
        let CopyFit::Morph { max_shift, .. } = &c.fit else { return Ok(()) };
        let bad = |reason: String| SchemeError::Correspondence { source_target: c.source, target: c.target, reason };
        let max_shift = *max_shift;
        if !(max_shift.is_finite() && max_shift > 0.0) {
            return Err(bad(format!("a morph needs a positive max_shift, got {max_shift}")));
        }
        let worst = self.vertex_shift(&c.transform, &c.vertex_map)?;
        if worst > max_shift + self.tol {
            return Err(bad(format!("a vertex moves {worst:.3e} under the morph, more than its max_shift {max_shift:.3e}")));
        }
        if max_shift > worst + self.tol {
            return Err(bad(format!(
                "the morph declares a max_shift of {max_shift:.3e} but its vertices move {worst:.3e} at most; a declaration above the measured shift would loosen the verification of the class"
            )));
        }
        self.check_carried(i)
    }

    /// The slits a morph carries (face-sets design 2): each is a slit of one of the two faces, carried into the
    /// other, and no edge of the other face joins the images of its ends (else it would be an ordinary edge
    /// pair). A failure is the refusal of the volume that made the copy.
    fn check_carried(&self, i: usize) -> Result<()> {
        let rec = &self.p.copies[i];
        let c = &rec.item;
        if c.fit.carried().is_empty() {
            return Ok(());
        }
        let topo = self.input.topo;
        let refuse = |why: String| self.refuse_set(rec.id, format!("carried slits of {:?} -> {:?}: {why}", c.source, c.target));
        let (Target::Surface(sf), Target::Surface(tf)) = (c.source, c.target) else {
            return Err(refuse("a slit is carried between two faces".into()));
        };
        let fwd: BTreeMap<EntityId, EntityId> = c.vertex_map.iter().copied().collect();
        let back: BTreeMap<EntityId, EntityId> = c.vertex_map.iter().map(|(a, b)| (*b, *a)).collect();
        let mut seen: BTreeSet<EntityId> = BTreeSet::new();
        for &(e, into) in c.fit.carried() {
            let (from, map) = if into == tf {
                (sf, &fwd)
            } else if into == sf {
                (tf, &back)
            } else {
                return Err(refuse(format!("the face {into} that carries slit {e} is not one of the two faces")));
            };
            if !seen.insert(e) {
                return Err(refuse(format!("the slit {e} is listed twice")));
            }
            if !crate::slits::face_slits(topo, from).contains(&e) {
                return Err(refuse(format!("edge {e} is not a slit (an edge walked both ways) of face {from}")));
            }
            let Some((a, b)) = topo.edge_ends(e) else { return Err(refuse(format!("slit {e} has no ends"))) };
            let (Some(&ma), Some(&mb)) = (map.get(&a), map.get(&b)) else {
                return Err(refuse(format!("an end of slit {e} is not matched to a vertex of face {into}")));
            };
            if let Some(g) =
                topo.face_edges(into).iter().find(|g| topo.edge_ends(**g).is_some_and(|(x, y)| (x, y) == (ma, mb) || (x, y) == (mb, ma)))
            {
                return Err(refuse(format!(
                    "face {into} has the edge {g} between the images of the ends of slit {e}: it is no carried slit"
                )));
            }
        }
        Ok(())
    }

    /// Validate and complete the new copy constraints (vertex maps, implied edge copies), then
    /// rebuild the classes. Runs again after every requirement that adds copies (defect D4).
    fn refresh_copies(&mut self) -> Result<()> {
        let topo = self.input.topo;
        loop {
            self.close_set_copies()?;
            let n0 = self.p.copies.len();
            let first = self.checked;
            for i in self.checked..n0 {
                let c = &self.p.copies[i].item;
                let inside = |t: Target| match t {
                    Target::Surface(f) => self.region.faces.binary_search(&f).is_ok(),
                    Target::Curve(e) => self.region.edges.binary_search(&e).is_ok(),
                    Target::Volume(v) => self.region.volumes.binary_search(&v).is_ok(),
                    _ => false,
                };
                if !inside(c.source) || !inside(c.target) || c.source == c.target || c.source.dim() != c.target.dim() {
                    return Err(SchemeError::Correspondence {
                        source_target: c.source,
                        target: c.target,
                        reason: "source and target must be distinct entities of one dimension inside the meshed region".into(),
                    });
                }
            }
            self.checked = n0;
            fill_vertex_maps(topo, &mut self.p.copies)?;
            for i in first..n0 {
                self.check_fit(i)?;
            }
            let mut pairs: BTreeSet<(Target, Target)> = self.p.copies.iter().map(|r| (r.item.source, r.item.target)).collect();
            // Edge copies implied by face copies.
            for i in 0..n0 {
                if !matches!(self.p.copies[i].item.target, Target::Surface(_)) || !self.closed.insert(self.p.copies[i].id) {
                    continue;
                }
                let parent = self.p.copies[i].id;
                let c = self.p.copies[i].item.clone();
                let vm: BTreeMap<EntityId, EntityId> = c.vertex_map.iter().copied().collect();
                for (e, f, _) in copy::edge_map(topo, &c)? {
                    if e == f {
                        continue;
                    }
                    if pairs.contains(&(Target::Curve(e), Target::Curve(f))) || pairs.contains(&(Target::Curve(f), Target::Curve(e))) {
                        continue;
                    }
                    pairs.insert((Target::Curve(e), Target::Curve(f)));
                    let Some((a, b)) = topo.edge_ends(e) else {
                        continue;
                    };
                    let mut evm: Vec<(EntityId, EntityId)> = [a, b].iter().filter_map(|v| vm.get(v).map(|w| (*v, *w))).collect();
                    evm.sort_unstable();
                    evm.dedup();
                    // The curve copies of a morphed face copy are morphed where their own ends move.
                    let fit = if c.fit.is_exact() { CopyFit::Exact } else { self.edge_fit(&c.transform, &evm)? };
                    self.p.push_copy(
                        Origin::Driver,
                        CopyConstraint::new(Target::Curve(e), Target::Curve(f), c.transform, CopyReason::Closure { parent })
                            .with_vertex_map(evm)
                            .with_fit(fit),
                    );
                }
            }
            if self.p.copies.len() == n0 {
                break;
            }
        }
        self.p.invalidate();
        self.rebuild_classes()
    }

    // ------------------------------------------------------------------ volume copy classes

    /// `InstanceMode::Detect`: find the strong volume classes (see [`crate::instances`]) and make
    /// each member a copy of its root. A class whose application fails is dropped whole and its
    /// volumes are meshed as before.
    fn apply_instances(&mut self, intervals: &[(EntityId, u32)], layouts: &[crate::vertex::FaceLayout]) -> Result<Option<InstanceStats>> {
        match self.drv.options.instances {
            InstanceMode::Off => return Ok(None),
            InstanceMode::ImposeByShape => {
                return Err(SchemeError::Input(
                    "instances: `impose_by_shape` (equal counts by shape, ruling F11 item 5) is deferred; use `detect` or `off`".into(),
                ));
            }
            InstanceMode::Detect => {}
        }
        let owned = if self.drv.size.is_none() { field_for(self.intent.defaults.sizing.as_ref())? } else { None };
        let field: Option<&dyn SizeField> = self.drv.size.or(owned.as_deref());
        let rejected: BTreeSet<EntityId> = self
            .rej
            .0
            .keys()
            .filter(|(_, s)| s.as_str() == SchemeName::COPY)
            .filter_map(|(t, _)| match t {
                Target::Volume(v) => Some(*v),
                _ => None,
            })
            .collect();
        let face_sets = self.face_set_volumes();
        let det = instances::detect(&instances::Facts {
            input: self.input,
            plans: &self.plans,
            problem: &self.p,
            intervals,
            layouts,
            field,
            tol: self.tol,
            field_tol: self.drv.options.instance_field_tol,
            rejected: &rejected,
            face_sets: &face_sets,
        })?;
        // All classes, then one refresh (a refresh per class is quadratic in the classes). A class
        // that fails to apply is undone alone; if the refresh then fails, start over class by class.
        let saved =
            (self.plans.clone(), self.classes.clone(), self.class_ix.clone(), self.closed.clone(), self.checked, self.p.copies_mark());
        for (ci, class) in det.classes.iter().enumerate() {
            let mark = self.p.copies_mark();
            let mut undo: Vec<(Target, Option<TargetPlan>)> = Vec::new();
            if self.apply_class(ci as u32, class, &mut undo).is_err() {
                for (t, old) in undo.into_iter().rev() {
                    match old {
                        Some(o) => {
                            self.plans.insert(t, o);
                        }
                        None => {
                            self.plans.remove(&t);
                        }
                    }
                }
                self.p.rewind_copies(mark);
                self.closed.retain(|id| id.0 < mark.2);
            }
        }
        if self.refresh_copies().is_err() {
            (self.plans, self.classes, self.class_ix, self.closed, self.checked, _) =
                (saved.0, saved.1, saved.2, saved.3, saved.4, saved.5);
            self.p.rewind_copies(saved.5);
            self.p.invalidate();
            for (ci, class) in det.classes.iter().enumerate() {
                let one = (
                    self.plans.clone(),
                    self.classes.clone(),
                    self.class_ix.clone(),
                    self.closed.clone(),
                    self.checked,
                    self.p.copies_mark(),
                );
                let mut undo = Vec::new();
                if self.apply_class(ci as u32, class, &mut undo).and_then(|()| self.refresh_copies()).is_err() {
                    (self.plans, self.classes, self.class_ix, self.closed, self.checked, _) = (one.0, one.1, one.2, one.3, one.4, one.5);
                    self.p.rewind_copies(one.5);
                    self.p.invalidate();
                }
            }
        }
        self.fix_copy_rows()?;
        let mut stats = det.stats;
        stats.copied_classes = self.classes.iter().filter(|c| matches!(c.root, Target::Volume(_))).count();
        stats.copied_volumes = self.classes.iter().filter(|c| matches!(c.root, Target::Volume(_))).map(|c| c.members.len()).sum();
        Ok(Some(stats))
    }

    /// The volumes a set copy touches (design 4.3): the one that contributed it, those with a face
    /// among its sources and its target, and those with a face of the class its target roots. They
    /// are left out of instancing: an instance map would have to carry the sources.
    fn face_set_volumes(&self) -> BTreeSet<EntityId> {
        let mut faces: BTreeSet<EntityId> = BTreeSet::new();
        let mut out: BTreeSet<EntityId> = BTreeSet::new();
        for r in &self.p.set_copies {
            faces.extend(r.item.sources.iter().copied());
            faces.insert(r.item.target);
            if let Some(&(ci, None)) = self.class_ix.get(&Target::Surface(r.item.target)) {
                faces.extend(self.classes[ci].members.iter().filter_map(|m| m.target.entity()));
            }
            if let Origin::Scheme { target: Target::Volume(v), .. } = r.origin {
                out.insert(v);
            }
        }
        if !faces.is_empty() {
            out.extend(self.region.vol_faces.iter().filter(|(_, fs)| fs.iter().any(|f| faces.contains(f))).map(|(v, _)| *v));
        }
        out
    }

    /// The copy constraints of one class: root volume to each member, and for every free face
    /// and edge of the member the copy of its image in the root (already a member: left alone;
    /// a source that is itself a member is replaced by its class root).
    fn apply_class(&mut self, ci: u32, class: &instances::Detected, undo: &mut Vec<(Target, Option<TargetPlan>)>) -> Result<()> {
        let topo = self.input.topo;
        let root = Target::Volume(class.root);
        for m in &class.members {
            let vt = Target::Volume(m.volume);
            self.p.push_copy(
                Origin::Driver,
                CopyConstraint::new(root, vt, m.from_root, CopyReason::Instance { class: ci }).with_vertex_map(m.maps.vertices.clone()),
            );
            undo.push((vt, self.plans.insert(vt, copy_row(vt, root))));
            let vm: BTreeMap<EntityId, EntityId> = m.maps.vertices.iter().copied().collect();
            let mut pairs: Vec<(Target, Target)> = Vec::new();
            for &(f, g) in &m.maps.faces {
                pairs.push((Target::Surface(f), Target::Surface(g)));
            }
            for pair in pairs {
                self.instance_pair(ci, pair.0, pair.1, &m.from_root, &vm, undo)?;
                // The edges of the face pair.
                let c = CopyConstraint::new(pair.0, pair.1, m.from_root, CopyReason::Instance { class: ci });
                let sub: Vec<(EntityId, EntityId)> =
                    copy::target_vertices(topo, pair.0).into_iter().filter_map(|v| vm.get(&v).map(|w| (v, *w))).collect();
                let c = c.with_vertex_map(sub);
                for (e, h, _) in copy::edge_map(topo, &c)? {
                    if e != h {
                        self.instance_pair(ci, Target::Curve(e), Target::Curve(h), &m.from_root, &vm, undo)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// One face or edge pair of a member: `src` is the root's, `dst` the member's.
    fn instance_pair(
        &mut self,
        ci: u32,
        src: Target,
        dst: Target,
        t: &Transform,
        vm: &BTreeMap<EntityId, EntityId>,
        undo: &mut Vec<(Target, Option<TargetPlan>)>,
    ) -> Result<()> {
        let (Some(sp), Some(dp)) = (self.plans.get(&src), self.plans.get(&dst)) else {
            return Err(SchemeError::Input(format!("{src:?} or {dst:?} is not planned")));
        };
        // Written by someone else, or already a member: nothing to add.
        if matches!(dp.selection, Selection::Claimed { .. } | Selection::Copy { .. }) || matches!(sp.selection, Selection::Claimed { .. }) {
            return Ok(());
        }
        if dp.caps.contains(Caps::MESHES_CHILDREN) || sp.caps.contains(Caps::MESHES_CHILDREN) || src == dst {
            return Ok(());
        }
        let topo = self.input.topo;
        let sub: Vec<(EntityId, EntityId)> =
            copy::target_vertices(topo, src).into_iter().filter_map(|v| vm.get(&v).map(|w| (v, *w))).collect();
        // A source that is a member goes through its root.
        let (src, tr, sub) = match self.class_ix.get(&src).map(|&(c, m)| (c, m)) {
            Some((c, Some(mi))) => {
                let cls = &self.classes[c];
                let mem = &cls.members[mi];
                (cls.root, t.compose(&mem.from_root), copy::compose_maps(&mem.vertex_map, &sub))
            }
            _ => (src, *t, sub),
        };
        let _ = sp;
        undo.push((dst, self.plans.insert(dst, copy_row(dst, src))));
        let id =
            self.p.push_copy(Origin::Driver, CopyConstraint::new(src, dst, tr, CopyReason::Instance { class: ci }).with_vertex_map(sub));
        // The edges of a face pair are added by the caller; mark the closure done.
        self.closed.insert(id);
        Ok(())
    }

    /// Set the class index and caps of every copy row after the classes were rebuilt.
    fn fix_copy_rows(&mut self) -> Result<()> {
        for (ci, class) in self.classes.iter().enumerate() {
            let root_plan =
                self.plans.get(&class.root).ok_or_else(|| SchemeError::Input(format!("copy root {:?} was not planned", class.root)))?;
            if matches!(root_plan.selection, Selection::Copy { .. }) {
                return Err(SchemeError::Input(format!("copy root {:?} was planned as a copy", class.root)));
            }
            let rcaps = self.root_caps(class.root);
            for m in &class.members {
                if let Some(tp) = self.plans.get_mut(&m.target)
                    && let Selection::Copy { .. } = tp.selection
                {
                    tp.selection = Selection::Copy { class: ci as u32 };
                    tp.caps = rcaps;
                }
            }
        }
        Ok(())
    }

    fn rebuild_classes(&mut self) -> Result<()> {
        let claimed: BTreeSet<Target> = self.claimed.keys().copied().collect();
        let resolved: BTreeSet<Target> = self
            .plans
            .values()
            .filter(|t| !matches!(t.selection, Selection::Claimed { .. } | Selection::Copy { .. } | Selection::Assembled { .. }))
            .map(|t| t.target)
            .filter(|t| matches!(t, Target::Surface(_) | Target::Curve(_)))
            .collect();
        let sweep_sources: BTreeSet<Target> =
            self.p.roles.iter().filter(|r| matches!(r.item.1, Role::SweepSource { .. })).map(|r| r.item.0).collect();
        let hard: BTreeSet<Target> = self.intent_hard.union(&self.hard).copied().collect();
        self.classes = build_classes(&ClassInput {
            topo: self.input.topo,
            copies: &self.p.copies,
            claimed: &claimed,
            assembled: &self.assembled,
            resolved: &resolved,
            sweep_sources: &sweep_sources,
            hard: &hard,
            copy_intent: &self.copy_intent,
            tol: self.tol,
        })
        .map_err(|e| self.producer_refusal(e))?;
        self.class_ix.clear();
        for (ci, c) in self.classes.iter().enumerate() {
            self.class_ix.insert(c.root, (ci, None));
            for (mi, m) in c.members.iter().enumerate() {
                self.class_ix.insert(m.target, (ci, Some(mi)));
            }
        }
        Ok(())
    }

    fn plan_all(&mut self, targets: &[Target]) -> Result<()> {
        for &t in targets {
            let before = (self.p.copies.len(), self.p.set_copies.len());
            self.plan_target(t)?;
            if (self.p.copies.len(), self.p.set_copies.len()) != before {
                self.refresh_copies()?;
            }
        }
        self.refresh_copies()
    }

    /// Final class checks: every planned copy is still a member, copy members get the class
    /// index and the caps of their root, and impositions on members hold (defect D3).
    fn finish_copies(&mut self) -> Result<()> {
        for (ci, class) in self.classes.iter().enumerate() {
            let root_plan =
                self.plans.get(&class.root).ok_or_else(|| SchemeError::Input(format!("copy root {:?} was not planned", class.root)))?;
            if matches!(root_plan.selection, Selection::Copy { .. }) {
                return Err(SchemeError::Input(format!("copy root {:?} was planned as a copy", class.root)));
            }
            for m in &class.members {
                let tp = self
                    .plans
                    .get_mut(&m.target)
                    .ok_or_else(|| SchemeError::Input(format!("copy member {:?} was not planned", m.target)))?;
                match tp.selection {
                    Selection::Copy { .. } => tp.selection = Selection::Copy { class: ci as u32 },
                    Selection::Claimed { .. } => {}
                    _ => {
                        return Err(SchemeError::Input(format!("copy member {:?} was planned with its own scheme", m.target)));
                    }
                }
            }
        }
        // Caps, once every class index is set: faces written by a set copy from their sources, members from their root.
        let asm: Vec<Target> = self.assembled.keys().copied().collect();
        for t in asm {
            let c = self.assembled_caps(t, 0);
            if let Some(tp) = self.plans.get_mut(&t) {
                tp.caps = c;
            }
        }
        for class in &self.classes {
            let rcaps = self.root_caps(class.root);
            for m in &class.members {
                if let Some(tp) = self.plans.get_mut(&m.target)
                    && matches!(tp.selection, Selection::Copy { .. })
                {
                    tp.caps = rcaps;
                }
            }
        }
        // An imposition on a face written by a set copy holds against what its sources give.
        let mut soft: Vec<Attempt> = Vec::new();
        for imp in &self.p.impositions {
            let Some(&set) = self.assembled.get(&imp.item.child) else { continue };
            let caps = self.plans.get(&imp.item.child).map_or(Caps::NONE, |p| p.caps);
            if !violates(&imp.item.need, &SchemeName::new(SchemeName::COPY), caps) {
                continue;
            }
            let src = self.p.set_copy(set).map(|r| r.item.sources.clone()).unwrap_or_default();
            let why = format!(
                "face {:?} is assembled from {src:?}; {:?} (imposed by {:?}) cannot be met",
                imp.item.child, imp.item.need, imp.item.by
            );
            if imp.item.firmness == Firmness::Hard {
                return Err(self.refuse_set(set, why));
            }
            soft.push(Attempt {
                target: imp.item.child,
                scheme: SchemeName::new(SchemeName::COPY),
                phase: Phase::Resolve,
                kind: FailureKind::Rejected,
                message: format!("soft imposition not met: {why}"),
                code: None,
            });
        }
        // Impositions on members are checked against what actually meshes them.
        for imp in &self.p.impositions {
            let Some(&(ci, Some(mi))) = self.class_ix.get(&imp.item.child) else {
                continue;
            };
            let class = &self.classes[ci];
            let m = &class.members[mi];
            let root =
                self.plans.get(&class.root).ok_or_else(|| SchemeError::Input(format!("copy root {:?} was not planned", class.root)))?;
            let (name, caps) = match self.plans.get(&m.target).map(|t| &t.selection) {
                Some(Selection::Claimed { by }) => {
                    let bp = self.plans.get(by).ok_or_else(|| SchemeError::Input(format!("claimer {by:?} was not planned")))?;
                    (bp.scheme.clone(), child_caps(bp.caps))
                }
                _ => (root.scheme.clone(), self.root_caps(class.root)),
            };
            if violates(&imp.item.need, &name, caps) {
                if imp.item.firmness == Firmness::Hard
                    && let Selection::Assembled { set } = root.selection
                {
                    return Err(self.refuse_set(
                        set,
                        format!("{:?} is a copy of the assembled face {:?}: {:?} cannot be met", m.target, class.root, imp.item.need),
                    ));
                }
                if imp.item.firmness != Firmness::Hard {
                    soft.push(Attempt {
                        target: m.target,
                        scheme: name.clone(),
                        phase: Phase::Resolve,
                        kind: FailureKind::Rejected,
                        message: format!("soft imposition from {:?} not met: meshed as a copy of {:?}", imp.item.by, class.root),
                        code: None,
                    });
                    continue;
                }
                return Err(SchemeError::ImpositionConflict {
                    child: m.target,
                    imposed_by: imp.item.by,
                    required: imp.item.need.clone(),
                    conflict: format!("it is meshed as a copy of {:?} by `{name}`", class.root),
                });
            }
        }
        // Impositions on claimed children (not class members) hold against what the claimer
        // writes there. The claimer's own impositions are its business.
        for imp in &self.p.impositions {
            if matches!(self.class_ix.get(&imp.item.child), Some(&(_, Some(_)))) {
                continue;
            }
            let Some(Selection::Claimed { by }) = self.plans.get(&imp.item.child).map(|p| &p.selection) else {
                continue;
            };
            if imp.item.by == *by {
                continue;
            }
            let bp = self.plans.get(by).ok_or_else(|| SchemeError::Input(format!("claimer {by:?} was not planned")))?;
            let (name, caps) = (bp.scheme.clone(), child_caps(bp.caps));
            if violates(&imp.item.need, &name, caps) {
                if imp.item.firmness != Firmness::Hard {
                    soft.push(Attempt {
                        target: imp.item.child,
                        scheme: name.clone(),
                        phase: Phase::Resolve,
                        kind: FailureKind::Rejected,
                        message: format!("soft imposition from {:?} not met: written by {by:?}", imp.item.by),
                        code: None,
                    });
                    continue;
                }
                return Err(SchemeError::ImpositionConflict {
                    child: imp.item.child,
                    imposed_by: imp.item.by,
                    required: imp.item.need.clone(),
                    conflict: format!("it is written by {by:?} with `{name}`"),
                });
            }
        }
        self.attempts.extend(soft);
        // A copy plan must belong to a class.
        for tp in self.plans.values() {
            if matches!(tp.selection, Selection::Copy { .. }) && !self.class_ix.contains_key(&tp.target) {
                return Err(SchemeError::Input(format!("{:?} was planned as a copy but no copy constraint remains", tp.target)));
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------ scheme resolution

    fn plan_target(&mut self, t: Target) -> Result<()> {
        let tp = if let Some(&set) = self.assembled.get(&t) {
            self.assembled_plan(t, set)?
        } else if let Some(by) = self.claimed.get(&t).copied() {
            self.claimed_plan(t, by)?
        } else if let Some(&(ci, Some(mi))) = self.class_ix.get(&t) {
            self.copy_plan(t, ci, mi)?
        } else {
            let (mut tp, hard) = self.resolve(t)?;
            if hard {
                self.hard.insert(t);
            }
            self.require(&mut tp)?;
            tp
        };
        self.plans.insert(t, tp);
        Ok(())
    }

    fn intent_choice(&self, t: Target) -> Option<(&SchemeChoice, &[SchemeChoice])> {
        match t {
            Target::Group(g) => {
                self.intent.groups.iter().find(|x| x.id == g).and_then(|x| x.scheme.as_ref().map(|s| (s, x.fallbacks.as_slice())))
            }
            _ => t
                .entity()
                .and_then(|e| self.intent.entities.get(&e))
                .and_then(|ei| ei.scheme.as_ref().map(|s| (s, ei.fallbacks.as_slice()))),
        }
    }

    /// The plan of a claimed child: written by the claimer, so the claimer's scheme and caps.
    fn claimed_plan(&mut self, t: Target, by: Target) -> Result<TargetPlan> {
        let bp = self.plans.get(&by).ok_or_else(|| SchemeError::Input(format!("{t:?} is claimed by {by:?}, which is not planned")))?;
        let (scheme, caps) = (bp.scheme.clone(), child_caps(bp.caps));
        if let Some((ch, _)) = self.intent_choice(t).filter(|(c, _)| c.name != scheme) {
            if ch.firmness == Firmness::Hard {
                return Err(SchemeError::ImpositionConflict {
                    child: t,
                    imposed_by: by,
                    required: Need::Schemes(vec![scheme]),
                    conflict: format!("the intent requires `{}` (hard)", ch.name),
                });
            }
            self.attempts.push(Attempt {
                target: t,
                scheme: ch.name.clone(),
                phase: Phase::Resolve,
                kind: FailureKind::Rejected,
                message: format!("overridden: {t:?} is written by {by:?}"),
                code: None,
            });
        }
        Ok(TargetPlan {
            target: t,
            scheme,
            params: Params::empty(),
            data: Params::empty(),
            caps,
            selection: Selection::Claimed { by },
            reason: format!("written by {by:?}"),
        })
    }

    /// The plan of a face written by set copy `set`. It never gets a scheme of its own: a hard
    /// intent, a `copy` intent or a claim on it is the refusal of the set copy's volume (design 4.5
    /// and 4.6), a soft or auto choice yields. Its caps are filled in after planning, from its
    /// sources ([`Planner::assembled_caps`]).
    fn assembled_plan(&mut self, t: Target, set: ConstraintId) -> Result<TargetPlan> {
        let why = if let Some(by) = self.claimed.get(&t) {
            Some(format!("{t:?} is claimed by {by:?} and assembled by a set copy"))
        } else if self.intent_hard.contains(&t) || self.copy_intent.contains(&t) {
            Some(format!("{t:?} is assembled from a finer partition; the intent asks for a scheme of its own"))
        } else {
            None
        };
        if let Some(w) = why {
            return Err(self.refuse_set(set, w));
        }
        if let Some((ch, _)) = self.intent_choice(t) {
            let a = Attempt {
                target: t,
                scheme: ch.name.clone(),
                phase: Phase::Resolve,
                kind: FailureKind::Rejected,
                message: format!("overridden: {t:?} is assembled by set copy {set:?}"),
                code: None,
            };
            self.attempts.push(a);
        }
        Ok(TargetPlan {
            target: t,
            scheme: SchemeName::new(SchemeName::COPY),
            params: Params::empty(),
            data: Params::empty(),
            caps: Caps::NONE,
            selection: Selection::Assembled { set },
            reason: format!("assembled by set copy {set:?}"),
        })
    }

    /// What the mesh of `t` provides to impositions, with a face written by a set copy resolved
    /// through its sources: what they all produce, less the structured caps (two grids side by
    /// side are not one grid, design 4.5). `depth` stops a cycle (which the schedule refuses).
    fn assembled_caps(&self, t: Target, depth: usize) -> Caps {
        let Some(tp) = self.plans.get(&t) else { return Caps::NONE };
        match &tp.selection {
            Selection::Assembled { set } if depth < 64 => {
                let Some(r) = self.p.set_copy(*set) else { return Caps::NONE };
                let mut caps: Option<Caps> = None;
                if let Target::Curve(e) = t {
                    // An assembled edge shows what the edges of its chain give.
                    for c in r.item.chains.iter().filter(|c| c.target == e) {
                        for (x, _) in &c.sources {
                            let c = self.assembled_caps(Target::Curve(*x), depth + 1);
                            caps = Some(caps.map_or(c, |y| y & c));
                        }
                    }
                    return caps.unwrap_or(Caps::NONE);
                }
                for s in &r.item.sources {
                    let c = self.assembled_caps(Target::Surface(*s), depth + 1);
                    caps = Some(caps.map_or(c, |x| x & c));
                }
                caps.unwrap_or(Caps::NONE).without(Caps::STRUCTURED | Caps::BLOCK_STRUCTURED | Caps::INHERIT)
            }
            Selection::Assembled { .. } => Caps::NONE,
            Selection::Copy { class } => self.classes.get(*class as usize).map_or(Caps::NONE, |c| self.assembled_caps(c.root, depth + 1)),
            Selection::Claimed { .. } => tp.caps,
            _ => tp.caps.without(Caps::INHERIT),
        }
    }

    /// The caps a class root shows to its members.
    fn root_caps(&self, root: Target) -> Caps {
        match self.plans.get(&root).map(|p| &p.selection) {
            Some(Selection::Assembled { .. }) => self.assembled_caps(root, 0),
            Some(Selection::Claimed { .. }) => self.plans.get(&root).map_or(Caps::NONE, |p| p.caps),
            _ => self.plans.get(&root).map_or(Caps::NONE, |p| p.caps.without(Caps::INHERIT)),
        }
    }

    /// The plan of a non-root class member. A hard intent for another scheme is an
    /// `ImpositionConflict` (the root imposes `copy`); a soft one is recorded as overridden.
    fn copy_plan(&mut self, t: Target, ci: usize, mi: usize) -> Result<TargetPlan> {
        let class = &self.classes[ci];
        let m = &class.members[mi];
        if m.mode == CopyMode::Verify {
            return Err(SchemeError::Input(format!("{t:?} is a verify member but not claimed")));
        }
        let root = class.root;
        let ch = self.intent_choice(t).map(|(c, _)| c.clone()).filter(|c| c.name.as_str() != SchemeName::COPY);
        if let Some(ch) = ch {
            if ch.firmness == Firmness::Hard {
                return Err(SchemeError::ImpositionConflict {
                    child: t,
                    imposed_by: root,
                    required: Need::Schemes(vec![SchemeName::new(SchemeName::COPY)]),
                    conflict: format!("the intent requires `{}` (hard)", ch.name),
                });
            }
            self.attempts.push(Attempt {
                target: t,
                scheme: ch.name.clone(),
                phase: Phase::Resolve,
                kind: FailureKind::Rejected,
                message: format!("overridden: {t:?} is a copy of {root:?}"),
                code: None,
            });
        }
        Ok(TargetPlan {
            target: t,
            scheme: SchemeName::new(SchemeName::COPY),
            params: Params::empty(),
            data: Params::empty(),
            caps: Caps::INHERIT,
            selection: Selection::Copy { class: ci as u32 },
            reason: format!("copy of {root:?}"),
        })
    }

    /// Impositions on `t`, and, when `t` is a class root, on the members it generates.
    fn needs_for(&self, t: Target) -> Vec<NeedRef> {
        let mut subjects = vec![t];
        if let Some(&(ci, None)) = self.class_ix.get(&t) {
            subjects.extend(self.classes[ci].members.iter().filter(|m| m.mode == CopyMode::Generate).map(|m| m.target));
        }
        subjects
            .iter()
            .flat_map(|s| self.imp_ix.get(s).into_iter().flatten().copied())
            .collect::<BTreeSet<usize>>()
            .into_iter()
            .map(|i| {
                let r = &self.p.impositions[i];
                NeedRef {
                    child: r.item.child,
                    need: r.item.need.clone(),
                    firmness: r.item.firmness,
                    by: r.item.by,
                    id: r.id,
                    from_intent: r.origin == Origin::Intent,
                }
            })
            .collect()
    }

    fn sync_impositions(&mut self) {
        for i in self.imp_seen..self.p.impositions.len() {
            self.imp_ix.entry(self.p.impositions[i].item.child).or_default().push(i);
        }
        self.imp_seen = self.p.impositions.len();
    }

    /// True if `t` is the root of a copy class and carries a slit position (a chain of mesh edges that the
    /// scheme meshing it must conform to).
    fn carries_slits(&self, t: Target) -> bool {
        let (Target::Surface(f), Some(&(ci, None))) = (t, self.class_ix.get(&t)) else { return false };
        self.classes[ci].slits.iter().any(|p| p.hold(f).is_some_and(|h| h.edge.is_none()))
    }

    fn att(&self, t: Target, name: &SchemeName, kind: FailureKind, msg: impl Into<String>) -> Attempt {
        Attempt { target: t, scheme: name.clone(), phase: Phase::Resolve, kind, message: msg.into(), code: None }
    }

    /// Evaluate one candidate. `Some((score, reason))` if it can win; `None` if it was passed
    /// over (the reason is recorded in `local`).
    fn try_candidate(
        &self,
        t: Target,
        choice: &SchemeChoice,
        needs: &[NeedRef],
        from_intent: bool,
        honour_soft: bool,
        local: &mut Vec<Attempt>,
    ) -> Result<Option<(u32, String)>> {
        let name = &choice.name;
        let Some(s) = self.drv.registry.get(t.dim(), name.as_str()) else {
            if from_intent {
                return Err(SchemeError::UnknownScheme { name: name.clone(), target: t });
            }
            local.push(self.att(t, name, FailureKind::NotApplicable, "not registered"));
            return Ok(None);
        };
        if self.carries_slits(t) && !s.takes_carried_cuts() {
            local.push(self.att(
                t,
                name,
                FailureKind::NotApplicable,
                format!("{t:?} carries the slits of its copy class (face-sets design 2); `{name}` cannot take carried cuts"),
            ));
            return Ok(None);
        }
        if matches!(t, Target::Group(_)) && !s.supports_groups() {
            local.push(self.att(t, name, FailureKind::NotApplicable, "does not mesh groups"));
            return Ok(None);
        }
        if let Some(prev) = self.rej.0.get(&(t, name.clone())) {
            let mut a = self.att(
                t,
                name,
                FailureKind::Rejected,
                format!("rejected after a {:?} failure in {:?}: {}", prev.kind, prev.phase, prev.message),
            );
            a.code = prev.code.clone();
            local.push(a);
            return Ok(None);
        }
        let caps = s.caps(&choice.params).without(Caps::INHERIT);
        // A hard intent beats soft impositions; soft ones are preferences, dropped in the
        // fallback pass (`honour_soft == false`).
        let hard_intent = choice.firmness == Firmness::Hard && from_intent;
        for n in needs.iter().filter(|n| n.firmness != Firmness::Hard && violates(&n.need, name, caps)) {
            if hard_intent {
                local.push(self.att(
                    t,
                    name,
                    FailureKind::Rejected,
                    format!("soft imposition from {:?} ignored: the intent requires `{name}` (hard)", n.by),
                ));
            }
        }
        if let Some(n) =
            needs.iter().find(|n| violates(&n.need, name, caps) && (n.firmness == Firmness::Hard || (honour_soft && !hard_intent)))
        {
            if hard_intent {
                return Err(if n.from_intent {
                    SchemeError::NotApplicable {
                        target: t,
                        scheme: name.clone(),
                        reason: format!("requested {:?} is not provided by the scheme", n.need),
                    }
                } else {
                    SchemeError::ImpositionConflict {
                        child: n.child,
                        imposed_by: n.by,
                        required: n.need.clone(),
                        conflict: format!("the intent requires `{name}` (hard)"),
                    }
                });
            }
            local.push(self.att(t, name, FailureKind::Rejected, format!("overridden by imposition from {:?}: {:?}", n.by, n.need)));
            return Ok(None);
        }
        match s.applicability(&self.cx, t, &choice.params) {
            Applicability::Applicable { score, reason } => Ok(Some((score, reason))),
            Applicability::NotApplicable { reason } => {
                local.push(self.att(t, name, FailureKind::NotApplicable, reason));
                Ok(None)
            }
        }
    }

    fn tp(&self, t: Target, choice: SchemeChoice, selection: Selection, reason: String) -> TargetPlan {
        let caps = self.drv.registry.get(t.dim(), choice.name.as_str()).map_or(Caps::NONE, |s| s.caps(&choice.params));
        TargetPlan { target: t, scheme: choice.name, params: choice.params, data: Params::empty(), caps, selection, reason }
    }

    /// Choose the scheme of `t`. Order: the intent chain, the registry fallbacks of its last
    /// choice, else the piece-shape hint, else the best applicable candidate among the imposed
    /// set or the auto list. Returns the plan and whether the winner is a hard intent.
    fn resolve(&mut self, t: Target) -> Result<(TargetPlan, bool)> {
        self.sync_impositions();
        match self.resolve_pass(t, true) {
            // Soft impositions are preferences: when nothing satisfies them, plan without.
            Err(SchemeError::NoApplicableScheme { .. } | SchemeError::ImpositionConflict { .. })
                if self.needs_for(t).iter().any(|n| n.firmness != Firmness::Hard) =>
            {
                self.resolve_pass(t, false)
            }
            r => r,
        }
    }

    fn resolve_pass(&mut self, t: Target, honour_soft: bool) -> Result<(TargetPlan, bool)> {
        let dim = t.dim();
        let needs: Vec<NeedRef> = self.needs_for(t).into_iter().filter(|n| honour_soft || n.firmness == Firmness::Hard).collect();
        // Impositions by name intersect; an empty intersection is a conflict between parents.
        let mut allowed: Option<(Vec<SchemeName>, Target)> = None;
        for n in &needs {
            if let Need::Schemes(names) = &n.need {
                allowed = Some(match allowed.take() {
                    None => (names.clone(), n.by),
                    Some((a, by)) => {
                        let both: Vec<SchemeName> = a.iter().filter(|x| names.contains(x)).cloned().collect();
                        if both.is_empty() {
                            return Err(SchemeError::ImpositionConflict {
                                child: n.child,
                                imposed_by: n.by,
                                required: n.need.clone(),
                                conflict: format!("{by:?} requires one of {a:?}"),
                            });
                        }
                        (both, by)
                    }
                });
            }
        }
        // Explicit chain, registry fallbacks of its last choice, else the piece hint.
        let mut chain: Vec<Cand> = Vec::new();
        if let Some((s, fb)) = self.intent_choice(t) {
            chain.push(Cand::Chain(s.clone(), Selection::Intent { rank: 0 }));
            for (i, f) in fb.iter().enumerate() {
                chain.push(Cand::Chain(f.clone(), Selection::Intent { rank: i as u32 + 1 }));
            }
        }
        let n_intent = chain.len();
        let any_hard = chain.iter().any(|Cand::Chain(c, _)| c.firmness == Firmness::Hard);
        if let Some(Cand::Chain(last, _)) = chain.last() {
            let names: Vec<SchemeName> = self.drv.registry.fallbacks(dim, last.name.as_str()).to_vec();
            for (i, n) in names.into_iter().enumerate() {
                chain.push(Cand::Chain(SchemeChoice::new(n.as_str(), Firmness::Default), Selection::Registry { rank: i as u32 }));
            }
        }
        // Then the piece-shape hint (never past a hard intent, which must not be replaced).
        if !any_hard
            && let Some(PieceRef::Cell(c)) = t.piece()
            && let Some(piece) = self.input.model.decomposition().piece(c)
        {
            match &piece.shape {
                PieceShape::Sweep { source, target: tg, .. } => {
                    let map = |v: &[sm_model_api::PieceFace]| -> Vec<EntityId> {
                        v.iter().filter_map(|pf| self.input.pieces.face_of(self.input.topo, self.input.model, pf)).collect()
                    };
                    let params = serde_json::json!({ "source": map(source), "target": map(tg) });
                    chain.push(Cand::Chain(SchemeChoice::with_params("sweep", params, Firmness::Default), Selection::PieceShape));
                }
                PieceShape::Map => chain.push(Cand::Chain(SchemeChoice::new("map", Firmness::Default), Selection::PieceShape)),
                // `PieceShape` is non-exhaustive: an unknown hint adds no candidate.
                _ => {}
            }
        }
        let mut local: Vec<Attempt> = Vec::new();
        let mut tried: BTreeSet<SchemeName> = BTreeSet::new();
        for (i, Cand::Chain(choice, sel)) in chain.into_iter().enumerate() {
            if !tried.insert(choice.name.clone()) {
                continue;
            }
            if let Some((_, reason)) = self.try_candidate(t, &choice, &needs, i < n_intent, honour_soft, &mut local)? {
                let hard = i < n_intent && choice.firmness == Firmness::Hard;
                self.attempts.extend(local);
                return Ok((self.tp(t, choice, sel, reason), hard));
            }
        }
        if any_hard {
            let tried_n = local.clone();
            self.attempts.extend(local);
            if let [only] = tried_n.as_slice()
                && n_intent == 1
                && only.kind == FailureKind::NotApplicable
            {
                return Err(SchemeError::NotApplicable { target: t, scheme: only.scheme.clone(), reason: only.message.clone() });
            }
            return Err(SchemeError::NoApplicableScheme { target: t, tried: tried_n, imposed_by: self.blameable_imposers(t, &needs) });
        }
        // Imposed set or auto list.
        let policy = match dim {
            SchemeDim::Curve => &self.intent.defaults.auto.curve,
            SchemeDim::Surface => &self.intent.defaults.auto.surface,
            SchemeDim::Volume => &self.intent.defaults.auto.volume,
        };
        let names: Vec<SchemeName> = if !policy.is_empty() {
            policy.clone()
        } else if !self.drv.registry.auto(dim).is_empty() {
            self.drv.registry.auto(dim).to_vec()
        } else {
            self.drv.registry.of_dim(dim).map(|s| SchemeName::new(s.name())).collect()
        };
        // A parent's requirement must stay satisfiable under a narrow auto list: with
        // impositions, the remaining registered schemes follow the list (name order).
        let names: Vec<SchemeName> = if needs.is_empty() {
            names
        } else {
            let mut v = names;
            let rest: Vec<SchemeName> =
                self.drv.registry.of_dim(dim).map(|s| SchemeName::new(s.name())).filter(|n| !v.contains(n)).collect();
            v.extend(rest);
            v
        };
        let names: Vec<SchemeName> = match &allowed {
            Some((a, _)) => {
                let mut v: Vec<SchemeName> = names.iter().filter(|n| a.contains(n)).cloned().collect();
                v.extend(a.iter().filter(|n| !names.contains(n)).cloned());
                v
            }
            None => names,
        };
        let mut scored: Vec<(u32, SchemeName, String)> = Vec::new();
        for n in names {
            if !tried.insert(n.clone()) {
                continue;
            }
            let choice = SchemeChoice::new(n.as_str(), Firmness::Default);
            if let Some((score, reason)) = self.try_candidate(t, &choice, &needs, false, honour_soft, &mut local)? {
                scored.push((score, n, reason));
            }
        }
        let best = scored.iter().enumerate().fold(None::<usize>, |b, (i, s)| match b {
            Some(j) if scored[j].0 >= s.0 => Some(j),
            _ => Some(i),
        });
        match best {
            Some(w) => {
                let (score, name, reason) = scored[w].clone();
                for (i, (sc, n, _)) in scored.iter().enumerate() {
                    if i != w {
                        local.push(self.att(t, n, FailureKind::Rejected, format!("outscored by `{name}` ({sc} < {score})")));
                    }
                }
                self.attempts.extend(local);
                let selection = if needs.is_empty() { Selection::Auto { score } } else { Selection::Imposed { score } };
                Ok((self.tp(t, SchemeChoice::new(name.as_str(), Firmness::Default), selection, reason), false))
            }
            None => {
                let tried_n = local.clone();
                self.attempts.extend(local);
                Err(SchemeError::NoApplicableScheme { target: t, tried: tried_n, imposed_by: self.blameable_imposers(t, &needs) })
            }
        }
    }

    /// Imposing parents that a re-plan could change: planned, not hard, not copies, not `t` itself.
    fn blameable_imposers(&self, t: Target, needs: &[NeedRef]) -> Vec<(Target, SchemeName)> {
        let mut out: Vec<(Target, SchemeName)> = Vec::new();
        for n in needs {
            if n.by == t || n.firmness == Firmness::Hard && self.p.record_origin(n.id).is_some_and(|o| !matches!(o, Origin::Scheme { .. }))
            {
                continue;
            }
            if let Some(bp) = self.plans.get(&n.by)
                && !self.hard.contains(&n.by)
                && bp.scheme.as_str() != SchemeName::COPY
                && !matches!(bp.selection, Selection::Claimed { .. })
                && !self.rej.0.contains_key(&(n.by, bp.scheme.clone()))
                && !out.iter().any(|x| x.0 == n.by)
            {
                out.push((n.by, bp.scheme.clone()));
            }
        }
        out.sort();
        out
    }

    /// The strict sub-entities of `t` a requirement may be about.
    fn children_of(&self, t: Target) -> Result<BTreeSet<Target>> {
        children_in(self.input, &self.region, t)
    }

    fn require(&mut self, tp: &mut TargetPlan) -> Result<()> {
        let s = self
            .drv
            .registry
            .get(tp.target.dim(), tp.scheme.as_str())
            .ok_or_else(|| SchemeError::UnknownScheme { name: tp.scheme.clone(), target: tp.target })?;
        let (input, region) = (self.input, &self.region);
        let in_region = |t: Target| region.contains(t);
        let within = |parent: Target, child: Target| children_in(input, region, parent).is_ok_and(|c| c.contains(&child));
        let scope = Scope { children: self.children_of(tp.target)?, resolved: &self.plans, in_region: &in_region, within: &within };
        let n_claims = self.p.claims.len();
        let mut req = Requirements::new(&mut self.p, &tp.scheme, tp.target, &scope);
        let r = s.requirements(&self.cx, tp.target, &tp.params, &mut req);
        let f = req.finish();
        r?;
        if let Some(d) = f? {
            tp.data = d;
        }
        for c in &self.p.claims[n_claims..] {
            self.claimed.entry(c.item.child).or_insert(c.item.by);
        }
        self.p.invalidate();
        Ok(())
    }

    // ------------------------------------------------------------------ corners and intervals

    fn pick_corners(&self) -> Result<Vec<FaceLayout>> {
        let p = &self.p;
        let mut rules: BTreeMap<EntityId, (VertexRule, Vec<ConstraintId>)> = BTreeMap::new();
        for r in &p.vertex_rules {
            let (face, rule) = r.item;
            match rules.get_mut(&face) {
                None => {
                    rules.insert(face, (rule, vec![r.id]));
                }
                Some((have, ids)) => {
                    ids.push(r.id);
                    if *have != rule {
                        return Err(Infeasible {
                            reason: format!("conflicting corner rules {have:?} and {rule:?}"),
                            constraints: ids.clone(),
                            entities: vec![face],
                            blame: None,
                        }
                        .into());
                    }
                }
            }
        }
        let mut out = Vec::with_capacity(rules.len());
        for (face, (rule, mut ids)) in rules {
            let reqs: Vec<(CornerKey, Firm<VertexType>)> =
                p.vertex_types.iter().filter(|r| r.item.0.face == face).map(|r| r.item).collect();
            ids.extend(p.vertex_types.iter().filter(|r| r.item.0.face == face).map(|r| r.id));
            out.push(self.drv.picker.pick(self.input.topo, face, rule, &reqs, &ids)?);
        }
        Ok(out)
    }

    fn sizing_constraints(&mut self) -> Result<()> {
        let topo = self.input.topo;
        let intent = self.intent;
        // Requests cascade volume -> face -> edge; the lowest id wins within a level.
        // `Level`: a later level overwrites. `Firmness`: the candidate with the greater
        // (firmness, command order) wins and a tie keeps the later level, so unordered
        // requests resolve as in `Level`.
        let by_firmness = self.drv.options.cascade == RequestCascade::Firmness;
        let mut req: BTreeMap<EntityId, (Firm<IntervalRequest>, u64)> = BTreeMap::new();
        let mut put = |e: EntityId, r: Firm<IntervalRequest>, seq: u64| match req.get(&e) {
            Some((old, old_seq)) if by_firmness && (old.firmness, *old_seq) > (r.firmness, seq) => {}
            _ => {
                req.insert(e, (r, seq));
            }
        };
        for v in self.region.volumes.iter().rev() {
            if let Some(ent) = intent.entities.get(v)
                && let Some(r) = ent.intervals
            {
                for f in self.region.vol_faces.get(v).map(Vec::as_slice).unwrap_or(&[]) {
                    for e in self.input.face_edges(*f) {
                        put(e, r, ent.intervals_seq.0);
                    }
                }
            }
        }
        for f in self.region.faces.iter().rev() {
            if let Some(ent) = intent.entities.get(f)
                && let Some(r) = ent.intervals
            {
                for e in self.input.face_edges(*f) {
                    put(e, r, ent.intervals_seq.0);
                }
            }
        }
        for e in &self.region.edges {
            if let Some(ent) = intent.entities.get(e)
                && let Some(r) = ent.intervals
            {
                put(*e, r, ent.intervals_seq.0);
            }
        }
        let owned = if self.drv.size.is_none() { field_for(intent.defaults.sizing.as_ref())? } else { None };
        let field: Option<&dyn SizeField> = self.drv.size.or(owned.as_deref());
        // The interval goal of an edge is a pure function of the edge and the field, so the
        // goals of the edges without a request are computed concurrently into one slot per
        // edge and read back in edge order below. A failure surfaces at the first edge (in
        // order) that has one, exactly as in a serial run.
        let goals: Vec<Mutex<Option<Result<f64>>>> = match field {
            Some(f) => {
                let todo: Vec<EntityId> = self.region.edges.iter().copied().filter(|e| !req.contains_key(e)).collect();
                let slots: Vec<Mutex<Option<Result<f64>>>> = todo.iter().map(|_| Mutex::new(None)).collect();
                let run = |i: usize| {
                    let g = geom::edge_size_goal(topo, todo[i], f);
                    *slots[i].lock().unwrap_or_else(PoisonError::into_inner) = Some(g);
                };
                match self.drv.exec {
                    Some(x) => x.run(todo.len(), &run),
                    None => (0..todo.len()).for_each(run),
                }
                slots
            }
            None => Vec::new(),
        };
        let mut goals = goals.into_iter();
        for &e in &self.region.edges {
            let c = match req.get(&e).map(|x| &x.0) {
                Some(Firm { value: IntervalRequest::Count(n), firmness }) => {
                    (Origin::Intent, IntervalConstraint::Fixed { edge: e, count: *n, firmness: *firmness })
                }
                Some(Firm { value: IntervalRequest::Size(h), firmness }) => {
                    let goal = geom::edge_length(topo, e)? / h;
                    match firmness {
                        // A firm size is a firm count: keep its firmness (it used to be dropped).
                        Firmness::Hard | Firmness::Soft => {
                            (Origin::Intent, IntervalConstraint::Fixed { edge: e, count: size_count(goal), firmness: *firmness })
                        }
                        Firmness::Default => (Origin::Intent, IntervalConstraint::Goal { edge: e, goal }),
                    }
                }
                None => match field {
                    Some(_) => {
                        let g = goals.next().and_then(|m| m.into_inner().unwrap_or_else(PoisonError::into_inner));
                        let goal = g.ok_or_else(|| SchemeError::Input("goal slot unfilled".into()))??;
                        (Origin::Sizing, IntervalConstraint::Goal { edge: e, goal })
                    }
                    None => (Origin::Sizing, IntervalConstraint::Goal { edge: e, goal: 1.0 }),
                },
            };
            self.p.push_interval(c.0, c.1);
        }
        // User relations between edges, in intent order.
        for r in &intent.intervals {
            if let Some(e) = r.edges().into_iter().find(|e| self.region.edges.binary_search(e).is_err()) {
                return Err(SchemeError::Input(format!("interval row names {e}, which is not an edge of the region")));
            }
            let mut r = r.clone();
            r.canonicalize();
            self.p.push_interval(Origin::Intent, r);
        }
        Ok(())
    }

    // ------------------------------------------------------------------ transforms

    fn plan_transforms(&self) -> Result<Vec<TransformPlan>> {
        let mut out: Vec<TransformPlan> = Vec::new();
        for t in &self.intent.transforms {
            let mut targets: Vec<Target> = Vec::new();
            for e in &t.targets {
                // Pieces (their group's patch for a grouped one), and faces and curves inside
                // the region (W0f gaps 2: smoothing a surface before a sweep, surface meshes).
                let target = if self.region.volumes.binary_search(e).is_ok() {
                    match self.region.grouped.get(e) {
                        Some(g) => Target::Group(*g),
                        None => Target::Volume(*e),
                    }
                } else if self.region.faces.binary_search(e).is_ok() {
                    Target::Surface(*e)
                } else if self.region.edges.binary_search(e).is_ok() {
                    Target::Curve(*e)
                } else {
                    return Err(SchemeError::Input(format!(
                        "transform {:?}: {e} is not a selected piece, nor a face or curve of the region",
                        t.id
                    )));
                };
                targets.push(target);
            }
            out.push(TransformPlan { id: t.id, targets: sorted(targets), transform: t.transform.clone() });
        }
        for g in &self.intent.groups {
            if let Some(conv) = &g.conversion {
                out.push(TransformPlan {
                    id: TransformId(TransformId::GROUP_BASE | g.id.0),
                    targets: vec![Target::Group(g.id)],
                    transform: conv.clone(),
                });
            }
        }
        out.sort_by_key(|t| t.id);
        for t in &out {
            if self.drv.registry.transform(t.transform.name.as_str()).is_none() {
                return Err(SchemeError::UnknownScheme { name: t.transform.name.clone(), target: t.targets[0] });
            }
        }
        Ok(out)
    }
}

/// The machine code a solver refusal starts with (`mesh.iia_effort: ...`), if any: a refusal with
/// a code is not a proof of infeasibility.
fn refusal_code(reason: &str) -> Option<&str> {
    let (code, _) = reason.split_once(':')?;
    (code.starts_with("mesh.") && !code.contains(char::is_whitespace)).then_some(code)
}

/// Interval count of a firm size request: `round(length / size)`, at least 1.
fn size_count(goal: f64) -> u32 {
    if goal.is_finite() { goal.round().clamp(1.0, f64::from(u32::MAX)) as u32 } else { 1 }
}
