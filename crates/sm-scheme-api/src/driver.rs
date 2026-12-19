//! The driver: plan (see `planner`), generate patches wave by wave (concurrently inside a
//! wave), verify copies, and commit in a fixed order into a [`MeshBuild`]; `mesh` re-plans
//! around failures.

use crate::caps::Caps;
use crate::copy;
use crate::error::{Attempt, FailureKind, Phase, Result, SchemeError};
use crate::exec::Executor;
use crate::geom;
use crate::instances::InstanceMode;
use crate::intent::{MeshIntent, RequestCascade, SchemeName};
use crate::patch::{ElemShape, Patch, PatchBuilder, PatchSet, SchemeNote};
use crate::plan::{CopyMode, Plan};
use crate::problem::{MeshConstraint, Role, Selection};
use crate::scheme::{GenCtx, MeshInput, SchemeRegistry};
use crate::sizing::{SizeField, field_for};
use crate::solve::{CornerPicker, IntervalSolver};
use crate::target::{Job, NodeKey, SchemeDim, Target};
use crate::vertex::VertexRule;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sm_core::{EntityId, Point3, Vector3};
use sm_fmath::FMath;
use sm_mesh_api::{CellShape, Classification, Finished, MeshBuild, MeshDim, MeshEntityRef, SerialAlloc, VertexIx};
use sm_op_api::ApplyCtxScope;
use sm_topo_api::{Side, TopologyView, TopologyViewExt};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

/// Driver options.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct DriverOptions {
    /// Maximum number of re-plans after failures a different scheme could avoid.
    pub max_replans: usize,
    /// Also classify mesh edges on curves (creates the mesh edge table).
    pub classify_edges: bool,
    /// Tolerance of copy redundancy checks and verification (default: the model's linear
    /// tolerance).
    pub copy_tolerance: Option<f64>,
    /// Refuse a plan whose [`Driver::estimate_cells`] exceeds this, before generating
    /// anything (`SchemeError::OverBudget`). `None`: no budget.
    pub max_cells: Option<u64>,
    /// How interval requests from edges, faces and volumes are resolved on one edge.
    pub cascade: RequestCascade,
    /// Volume copy classes (instancing, default [`InstanceMode::Off`]).
    pub instances: InstanceMode,
    /// Relative tolerance of the size-field equality that makes a volume class strong
    /// (default [`crate::instances::DEFAULT_FIELD_TOL`]).
    pub instance_field_tol: f64,
}

impl DriverOptions {
    /// The defaults (16 re-plans, no edge classification, model tolerance for copies).
    pub fn new() -> Self {
        Self::default()
    }
    /// Set the maximum number of re-plans.
    pub fn with_max_replans(mut self, n: usize) -> Self {
        self.max_replans = n;
        self
    }
    /// Classify mesh edges on curves (or not).
    pub fn with_classify_edges(mut self, on: bool) -> Self {
        self.classify_edges = on;
        self
    }
    /// Choose the request cascade.
    pub fn with_cascade(mut self, cascade: RequestCascade) -> Self {
        self.cascade = cascade;
        self
    }
    /// Set the cell budget checked on every plan.
    pub fn with_max_cells(mut self, n: u64) -> Self {
        self.max_cells = Some(n);
        self
    }
    /// Set the copy tolerance.
    pub fn with_copy_tolerance(mut self, tol: f64) -> Self {
        self.copy_tolerance = Some(tol);
        self
    }
    /// Choose the volume copy mode (default off).
    pub fn with_instances(mut self, mode: InstanceMode) -> Self {
        self.instances = mode;
        self
    }
    /// Set the relative size-field tolerance of strong volume classes.
    pub fn with_instance_field_tol(mut self, tol: f64) -> Self {
        self.instance_field_tol = tol;
        self
    }
}

impl Default for DriverOptions {
    fn default() -> Self {
        Self {
            max_replans: 16,
            classify_edges: false,
            copy_tolerance: None,
            max_cells: None,
            cascade: RequestCascade::default(),
            instances: InstanceMode::Off,
            instance_field_tol: crate::instances::DEFAULT_FIELD_TOL,
        }
    }
}

/// `(target, scheme)` pairs rejected after a failure, with the attempt that caused each.
///
/// Serializes as the list of attempts (JSON cannot key a map by a pair). Stored in
/// [`Plan::rejections`], not in the intent: replaying `(intent, rejections)` through
/// [`Driver::plan_with`] reproduces a plan, and the user's Op payload never holds solver state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rejections(pub BTreeMap<(Target, SchemeName), Attempt>);

impl Rejections {
    /// Reject the attempt's `(target, scheme)`.
    pub fn insert(&mut self, a: Attempt) {
        self.0.insert((a.target, a.scheme.clone()), a);
    }
    /// True if `(target, scheme)` is rejected.
    pub fn contains(&self, t: Target, scheme: &SchemeName) -> bool {
        self.0.contains_key(&(t, scheme.clone()))
    }
    /// True if nothing is rejected.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// Number of rejected pairs.
    pub fn len(&self) -> usize {
        self.0.len()
    }
    /// The attempts, in `(target, scheme)` order.
    pub fn attempts(&self) -> impl Iterator<Item = &Attempt> {
        self.0.values()
    }
}

impl Serialize for Rejections {
    fn serialize<S: Serializer>(&self, s: S) -> core::result::Result<S::Ok, S::Error> {
        s.collect_seq(self.0.values())
    }
}

impl<'de> Deserialize<'de> for Rejections {
    fn deserialize<D: Deserializer<'de>>(d: D) -> core::result::Result<Self, D::Error> {
        let v = Vec::<Attempt>::deserialize(d)?;
        let mut r = Rejections::default();
        for a in v {
            r.insert(a);
        }
        Ok(r)
    }
}

/// The result of [`Driver::mesh`].
pub struct Meshed<M> {
    /// The plan that succeeded.
    pub plan: Plan,
    /// Its patches.
    pub patches: PatchSet,
    /// The finished mesh.
    pub finished: Finished<M>,
    /// Every attempt that was rejected or failed on the way, in order: failures that caused a
    /// re-plan first, then the passed-over candidates of the final plan.
    pub attempts: Vec<Attempt>,
}

impl<M> Meshed<M> {
    /// The located diagnostics of every patch ([`PatchSet::notes`]), in deterministic order.
    pub fn notes(&self) -> Vec<SchemeNote> {
        self.patches.notes()
    }

    /// The mesh vertex of a node: by the commit correspondence ([`Driver::commit`]) it is
    /// `VertexIx(patches.index_of(key))`. `None` for a key the patch set does not hold.
    pub fn vertex_of(&self, key: NodeKey) -> Option<VertexIx> {
        self.patches.index_of(key).map(VertexIx)
    }
}

/// The meshing driver. Holds the registry and the solvers; stateless otherwise, so one driver
/// can mesh many models (and the same input always gives the same output).
#[non_exhaustive]
pub struct Driver<'r> {
    /// Schemes.
    pub registry: &'r SchemeRegistry,
    /// Interval solver.
    pub solver: &'r dyn IntervalSolver,
    /// Corner picker.
    pub picker: &'r dyn CornerPicker,
    /// Size field override (else built from `intent.defaults.sizing`).
    pub size: Option<&'r dyn SizeField>,
    /// Options.
    pub options: DriverOptions,
    /// Cancellation handle. When it fires the driver returns [`SchemeError::Cancelled`]
    /// between waves and after a job error, before blame and re-plan.
    pub cancel: Option<ApplyCtxScope<'r>>,
    /// Runs the independent per-edge size goals of the planner. `None`: one after the other on
    /// the calling thread. The plan is bit-identical for every executor.
    pub exec: Option<&'r dyn Executor>,
}

/// What one job produced.
enum JobOut {
    Patch(Box<Patch>),
    /// A volume copy: the children it writes first, the volume patch last.
    Many(Vec<Patch>),
    Transformed(Vec<Patch>),
}

impl<'r> Driver<'r> {
    /// A driver with default options and no size override.
    pub fn new(registry: &'r SchemeRegistry, solver: &'r dyn IntervalSolver, picker: &'r dyn CornerPicker) -> Self {
        Self { registry, solver, picker, size: None, options: DriverOptions::default(), cancel: None, exec: None }
    }

    /// Give the driver a cancellation handle ([`Driver::cancel`]).
    #[must_use]
    pub fn with_cancel(mut self, cancel: ApplyCtxScope<'r>) -> Self {
        self.cancel = Some(cancel);
        self
    }

    /// Run the planner's per-edge size goals on `exec` ([`Driver::exec`]).
    #[must_use]
    pub fn with_executor(mut self, exec: &'r dyn Executor) -> Self {
        self.exec = Some(exec);
        self
    }

    fn is_cancelled(&self) -> bool {
        self.cancel.as_ref().is_some_and(ApplyCtxScope::is_cancelled)
    }

    /// Generate every patch of the plan, wave by wave. Inside a wave the executor may run jobs
    /// concurrently; results are merged in job order, so the output is identical for every
    /// executor. The size field is `self.size`, else rebuilt from `plan.sizing`.
    pub fn generate(&self, input: &MeshInput<'_>, plan: &Plan, exec: &dyn Executor) -> Result<PatchSet> {
        let owned = if self.size.is_none() { field_for(plan.sizing.as_ref())? } else { None };
        let field: Option<&dyn SizeField> = self.size.or(owned.as_deref());
        self.generate_with(input, plan, field, exec)
    }

    fn generate_with(&self, input: &MeshInput<'_>, plan: &Plan, size: Option<&dyn SizeField>, exec: &dyn Executor) -> Result<PatchSet> {
        let mut ps = PatchSet::new();
        self.generate_into(input, plan, size, exec, &mut ps, &Reuse::default())?;
        Ok(ps)
    }

    /// [`Driver::generate_with`] into a caller-owned set, so a failed attempt leaves the patches
    /// of the jobs that did merge. A job whose key is in `reuse` is not run: its stored patches
    /// are merged in its place, at the same point of the same wave.
    fn generate_into(
        &self,
        input: &MeshInput<'_>,
        plan: &Plan,
        size: Option<&dyn SizeField>,
        exec: &dyn Executor,
        ps: &mut PatchSet,
        reuse: &Reuse<'_>,
    ) -> Result<()> {
        *ps = PatchSet::new();
        for &v in &plan.problem.vertices {
            if !ps.add_vertex_node(NodeKey::vertex(v), geom::vertex_point(input.topo, v)?) {
                return Err(SchemeError::Input(format!("vertex {v} listed twice")));
            }
        }
        let ctx = CheckCtx::new(plan, input);
        for wave in &plan.waves {
            if self.is_cancelled() {
                return Err(SchemeError::Cancelled);
            }
            let slots: Vec<Mutex<Option<Result<JobOut>>>> = wave.iter().map(|_| Mutex::new(None)).collect();
            let kept: Vec<Option<&Vec<Patch>>> = wave.iter().map(|j| reuse.get(*j)).collect();
            {
                let ps_ref = &*ps;
                exec.run(wave.len(), &|i| {
                    if kept[i].is_some() {
                        return;
                    }
                    let r = self.run_job(input, plan, ps_ref, size, wave[i]);
                    *slots[i].lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(r);
                });
            }
            // Merge in job order. The first error in job order is the one reported.
            let mut replaced: Vec<Patch> = Vec::new();
            for ((job, slot), kept) in wave.iter().zip(slots).zip(kept) {
                if let Some(patches) = kept {
                    for p in patches {
                        let target = p.target;
                        ps.insert(p.clone()).map_err(|k| SchemeError::InvalidPatch { target, reason: format!("duplicate node {k:?}") })?;
                    }
                    continue;
                }
                let out = slot
                    .into_inner()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .ok_or_else(|| SchemeError::Input(format!("{job:?} did not run")))??;
                match (job, out) {
                    (Job::Generate(t), JobOut::Patch(patch)) => {
                        ctx.check_patch(ps, *t, &patch)?;
                        let (main, children) = ctx.split_claims(*t, *patch)?;
                        for c in children {
                            let target = c.target;
                            ps.insert(c).map_err(|k| SchemeError::InvalidPatch { target, reason: format!("duplicate node {k:?}") })?;
                        }
                        ps.insert(main).map_err(|k| SchemeError::InvalidPatch { target: *t, reason: format!("duplicate node {k:?}") })?;
                    }
                    (Job::Generate(t), JobOut::Many(mut all)) => {
                        let main = all.pop().ok_or_else(|| SchemeError::Input(format!("{t:?}: a volume copy made no patch")))?;
                        for c in all {
                            let target = c.target;
                            ps.insert(c).map_err(|k| SchemeError::InvalidPatch { target, reason: format!("duplicate node {k:?}") })?;
                        }
                        ctx.check_patch(ps, *t, &main)?;
                        ps.insert(main).map_err(|k| SchemeError::InvalidPatch { target: *t, reason: format!("duplicate node {k:?}") })?;
                    }
                    (Job::Transform(_), JobOut::Transformed(ps2)) => replaced.extend(ps2),
                    _ => {
                        return Err(SchemeError::Input(format!("{job:?} returned the wrong kind of result")));
                    }
                }
            }
            if !replaced.is_empty() {
                let targets: Vec<Target> = replaced.iter().map(|p| p.target).collect();
                let mut next = std::mem::take(ps).without(&targets);
                for patch in replaced {
                    ctx.check_patch(&next, patch.target, &patch)?;
                    let target = patch.target;
                    next.insert(patch).map_err(|k| SchemeError::InvalidPatch { target, reason: format!("duplicate node {k:?}") })?;
                }
                *ps = next;
            }
        }
        // Members that a parent writes must equal the image of their root.
        let tol = self.options.copy_tolerance.unwrap_or(input.topo.tolerance().linear);
        for class in &plan.copies {
            for m in class.members.iter().filter(|m| m.mode == CopyMode::Verify) {
                copy::verify_copy(input.topo, ps, class, m, tol)?;
            }
        }
        Ok(())
    }

    fn run_job(&self, input: &MeshInput<'_>, plan: &Plan, ps: &PatchSet, size: Option<&dyn SizeField>, job: Job) -> Result<JobOut> {
        match job {
            Job::Generate(t) => {
                let tp = plan.target(t).ok_or_else(|| SchemeError::Input(format!("{t:?} is not in the plan")))?;
                if let Selection::Assembled { set } = tp.selection {
                    let rec = plan
                        .problem
                        .set_copy(set)
                        .ok_or_else(|| SchemeError::Input(format!("{t:?}: set copy {set:?} is not in the plan")))?;
                    let p = match t {
                        Target::Curve(e) => crate::assemble::assemble_curve(input.topo, ps, set, &rec.item, e, &|x| plan.intervals(x))?,
                        _ => crate::assemble::assemble_face(input.topo, ps, set, &rec.item, &|e| plan.intervals(e))?,
                    };
                    return Ok(JobOut::Patch(Box::new(p)));
                }
                if let Selection::Copy { .. } = tp.selection {
                    let (class, m) = plan.copy_of(t).ok_or_else(|| SchemeError::Input(format!("{t:?}: copy without a class")))?;
                    if let Target::Volume(_) = t {
                        let claims = |by: Target| -> Vec<Target> {
                            plan.problem.claims.iter().filter(|c| c.item.by == by).map(|c| c.item.child).collect()
                        };
                        let tol = self.options.copy_tolerance.unwrap_or(input.topo.tolerance().linear);
                        let all = copy::copy_volume_patches(
                            input.topo,
                            ps,
                            class,
                            m,
                            &claims(class.root),
                            &claims(t),
                            &|e| plan.intervals(e),
                            tol,
                        )?;
                        return Ok(JobOut::Many(all));
                    }
                    let keep =
                        plan.problem.copy_into(t).is_some_and(|r| matches!(r.item.reason, crate::problem::CopyReason::Instance { .. }));
                    let p = copy::copy_patch_fit(
                        input.topo,
                        ps,
                        class.root,
                        t,
                        &m.from_root,
                        &m.vertex_map,
                        &|e| plan.intervals(e),
                        keep,
                        m.max_shift,
                        &class.slits,
                    )?;
                    return Ok(JobOut::Patch(Box::new(p)));
                }
                let s = self
                    .registry
                    .get(t.dim(), tp.scheme.as_str())
                    .ok_or_else(|| SchemeError::UnknownScheme { name: tp.scheme.clone(), target: t })?;
                let cx = GenCtx { input, plan, patches: ps, size, cancel: self.cancel };
                Ok(JobOut::Patch(Box::new(s.generate(&cx, t, &tp.params)?)))
            }
            Job::Transform(id) => {
                let tp = plan
                    .transforms
                    .iter()
                    .find(|x| x.id == id)
                    .ok_or_else(|| SchemeError::Input(format!("transform {id:?} is not planned")))?;
                let first = *tp.targets.first().ok_or_else(|| SchemeError::Input(format!("transform {id:?} has no targets")))?;
                let tr = self
                    .registry
                    .transform(tp.transform.name.as_str())
                    .ok_or_else(|| SchemeError::UnknownScheme { name: tp.transform.name.clone(), target: first })?;
                let mut patches: Vec<Patch> = Vec::with_capacity(tp.targets.len());
                for t in &tp.targets {
                    patches.push(ps.get(*t).cloned().ok_or_else(|| SchemeError::Input(format!("transform {id:?}: {t:?} has no patch")))?);
                }
                let cx = GenCtx { input, plan, patches: ps, size, cancel: self.cancel };
                tr.apply(&cx, &tp.targets, &tp.transform.params, &mut patches)?;
                if patches.len() != tp.targets.len() || patches.iter().zip(&tp.targets).any(|(p, t)| p.target != *t) {
                    return Err(SchemeError::InvalidPatch {
                        target: first,
                        reason: "a transform must keep one patch per target, in order".into(),
                    });
                }
                Ok(JobOut::Transformed(patches))
            }
        }
    }

    /// Write every patch into `b` in a fixed order (nodes in patch-set order, then volume
    /// cells, then surface classifications, then optionally curve segments) and finish.
    /// All-or-nothing: on error nothing was finished and `alloc` is unchanged
    /// (`MeshBuild::finish` contract).
    ///
    /// **Surface-only meshes.** With a dimension-2 builder (`MeshBuild::dim() == Two`) the
    /// patch set must hold no volume patches: every surface element becomes a polygon cell
    /// classified on its face, oriented along the face normal (each face patch is reversed as a
    /// whole when its elements run against the normal at their first element), and every curve
    /// segment classifies its facet on its edge. Faces whose normals disagree across a shared
    /// edge cannot form one oriented surface: `finish` reports the inconsistent facet.
    ///
    /// **Node correspondence (contract, W0f gaps 2).** Nodes become mesh vertices in
    /// [`PatchSet::nodes`] order, so `VertexIx(i) == PatchSet::index_of(key) == i` for the
    /// `i`-th node, in the builder and in the finished mesh (finishing does not renumber
    /// vertices); [`Meshed::vertex_of`] reads it. `b` must therefore be an empty builder
    /// (`SchemeError::Input` otherwise). There is no separate commit map: the target a cell or
    /// face came from is its classification.
    pub fn commit<B: MeshBuild>(
        &self,
        input: &MeshInput<'_>,
        ps: &PatchSet,
        mut b: B,
        alloc: &mut SerialAlloc,
    ) -> Result<Finished<B::Output>> {
        let classify = |owner: EntityId| input.pieces.classify(owner).ok_or(SchemeError::Unclassifiable { owner });
        let mut verts: Vec<VertexIx> = Vec::with_capacity(ps.node_count());
        for (i, (k, pt, param)) in ps.nodes().enumerate() {
            let v = b.add_vertex(pt)?;
            if v.get() != i {
                return Err(SchemeError::Input("commit needs an empty builder: node i must become VertexIx(i)".into()));
            }
            let ent = classify(k.owner)?;
            let param = if ent == k.owner && param.fits(ent.kind()) { param } else { sm_mesh_api::Param::None };
            b.set_class(MeshEntityRef::Vertex(v), Classification { entity: ent, param })?;
            verts.push(v);
        }
        // Local index -> mesh vertex, one lookup per node or reference of a patch.
        let table = |patch: &Patch| -> Result<Vec<VertexIx>> {
            let mut t = Vec::with_capacity(patch.local_len());
            for n in &patch.nodes {
                t.push(
                    *ps.index_of(n.key)
                        .and_then(|i| verts.get(i as usize))
                        .ok_or_else(|| SchemeError::InvalidPatch { target: patch.target, reason: format!("node {:?} missing", n.key) })?,
                );
            }
            for k in &patch.refs {
                t.push(
                    *ps.index_of(*k)
                        .and_then(|i| verts.get(i as usize))
                        .ok_or_else(|| SchemeError::InvalidPatch { target: patch.target, reason: format!("node {k:?} missing") })?,
                );
            }
            Ok(t)
        };
        let bad = |t: Target, reason: String| SchemeError::InvalidPatch { target: t, reason };
        let mut vs: Vec<VertexIx> = Vec::with_capacity(8);
        if b.dim() == MeshDim::Two {
            return self.commit_surface(input, ps, b, alloc, &table);
        }
        let mut faces: Vec<Vec<VertexIx>> = Vec::new();
        for patch in ps.patches().filter(|p| p.target.dim() == SchemeDim::Volume) {
            let t = patch.target;
            let tab = table(patch)?;
            for (i, (shape, nodes)) in patch.elements.iter().enumerate() {
                let map = |l: u32| tab.get(l as usize).copied().ok_or_else(|| bad(t, format!("local index {l} out of range")));
                let added = match shape {
                    ElemShape::Cell(cs) => {
                        if cs == CellShape::Polyhedron {
                            return Err(bad(t, "use ElemShape::Polyhedron for polyhedral cells".into()));
                        }
                        vs.clear();
                        for &l in nodes {
                            vs.push(map(l)?);
                        }
                        b.add_cell_from_vertices(cs, &vs)?
                    }
                    ElemShape::Polyhedron => {
                        faces.clear();
                        for f in patch.elements.polyhedron_faces(i).into_iter().flatten() {
                            faces.push(f.iter().map(|&l| map(l)).collect::<Result<Vec<_>>>()?);
                        }
                        let refs: Vec<&[VertexIx]> = faces.iter().map(Vec::as_slice).collect();
                        b.add_polyhedron(&refs)?
                    }
                    other => return Err(bad(t, format!("volume patch element {other:?}"))),
                };
                let owner = match (t.entity(), patch.owners.get(i)) {
                    (_, Some(o)) => *o,
                    (Some(e), None) => e,
                    (None, None) => return Err(bad(t, "group cell without owner".into())),
                };
                b.set_class(MeshEntityRef::Cell(added.cell), Classification::on(classify(owner)?))?;
            }
        }
        for patch in ps.patches().filter(|p| p.target.dim() == SchemeDim::Surface) {
            let t = patch.target;
            let Some(face) = t.entity() else { continue };
            let class = Classification::on(classify(face)?);
            let tab = table(patch)?;
            for (_, nodes) in patch.elements.iter() {
                vs.clear();
                for &l in nodes {
                    vs.push(tab.get(l as usize).copied().ok_or_else(|| bad(t, format!("local index {l} out of range")))?);
                }
                let (f, _) = b.find_face(&vs).ok_or_else(|| {
                    bad(t, "surface element bounds no cell (mesh a surface-only selection into a dimension-2 builder)".into())
                })?;
                b.set_class(MeshEntityRef::Face(f), class)?;
            }
        }
        if self.options.classify_edges {
            for patch in ps.patches().filter(|p| p.target.dim() == SchemeDim::Curve) {
                let t = patch.target;
                let Some(edge) = t.entity() else { continue };
                let class = Classification::on(classify(edge)?);
                let tab = table(patch)?;
                for (_, nodes) in patch.elements.iter() {
                    if let [x, y] = nodes {
                        let (x, y) = (tab.get(*x as usize).copied(), tab.get(*y as usize).copied());
                        let (Some(x), Some(y)) = (x, y) else {
                            return Err(bad(t, "segment index out of range".into()));
                        };
                        b.set_class(MeshEntityRef::Edge(x, y), class)?;
                    }
                }
            }
        }
        Ok(b.finish(alloc)?)
    }

    /// The dimension-2 part of [`Driver::commit`]: polygons from surface patches, facet classes
    /// from curve patches.
    fn commit_surface<B: MeshBuild>(
        &self,
        input: &MeshInput<'_>,
        ps: &PatchSet,
        mut b: B,
        alloc: &mut SerialAlloc,
        table: &dyn Fn(&Patch) -> Result<Vec<VertexIx>>,
    ) -> Result<Finished<B::Output>> {
        let classify = |owner: EntityId| input.pieces.classify(owner).ok_or(SchemeError::Unclassifiable { owner });
        let bad = |t: Target, reason: String| SchemeError::InvalidPatch { target: t, reason };
        if let Some(p) = ps.patches().find(|p| p.target.dim() == SchemeDim::Volume) {
            return Err(bad(p.target, "a dimension-2 (surface-only) mesh cannot hold volume elements".into()));
        }
        let mut vs: Vec<VertexIx> = Vec::with_capacity(8);
        for patch in ps.patches().filter(|p| p.target.dim() == SchemeDim::Surface) {
            let t = patch.target;
            let Some(face) = t.entity() else { continue };
            let class = Classification::on(classify(face)?);
            let tab = table(patch)?;
            // Orientation of the patch against the face normal, from its first element.
            let mut flip = false;
            if let Some((_, nodes)) = patch.elements.iter().next()
                && nodes.len() >= 3
            {
                let p = |l: u32| -> Result<sm_core::Point3> {
                    let v = tab.get(l as usize).copied().ok_or_else(|| bad(t, format!("local index {l} out of range")))?;
                    Ok(b.vertex_point(v))
                };
                let a = p(nodes[0])?;
                let mut area = sm_core::Vector3::default();
                let mut centre = sm_core::Vector3::default();
                for w in 0..nodes.len() {
                    let (x, y) = (p(nodes[w])?, p(nodes[(w + 1) % nodes.len()])?);
                    area = area + (x - a).cross(y - a);
                    centre = centre + (x - sm_core::Point3::default()) * (1.0 / nodes.len() as f64);
                }
                let n = geom::face_normal(input.topo, face, sm_core::Point3::default() + centre)?;
                flip = area.dot(n) < 0.0;
            }
            for (shape, nodes) in patch.elements.iter() {
                if !matches!(shape, ElemShape::Tri | ElemShape::Quad | ElemShape::Polygon) {
                    continue; // segments of claimed edges are classified below
                }
                vs.clear();
                for &l in nodes {
                    vs.push(tab.get(l as usize).copied().ok_or_else(|| bad(t, format!("local index {l} out of range")))?);
                }
                if flip {
                    vs[1..].reverse();
                }
                let added = b.add_polygon(&vs)?;
                b.set_class(MeshEntityRef::Cell(added.cell), class)?;
            }
        }
        for patch in ps.patches().filter(|p| p.target.dim() == SchemeDim::Curve) {
            let t = patch.target;
            let Some(edge) = t.entity() else { continue };
            let class = Classification::on(classify(edge)?);
            let tab = table(patch)?;
            for (_, nodes) in patch.elements.iter() {
                if let [x, y] = nodes {
                    let (Some(x), Some(y)) = (tab.get(*x as usize).copied(), tab.get(*y as usize).copied()) else {
                        return Err(bad(t, "segment index out of range".into()));
                    };
                    // A curve outside every selected face has no facet; skip it.
                    if let Some((f, _)) = b.find_face(&[x, y]) {
                        b.set_class(MeshEntityRef::Face(f), class)?;
                    }
                }
            }
        }
        Ok(b.finish(alloc)?)
    }

    /// Plan, generate and commit, re-planning around failures a different scheme could avoid:
    /// the error's [`SchemeError::blame`] (an infeasible interval system blames the cheapest
    /// scheme-origin constraint, a child with no applicable scheme blames its imposing parent,
    /// a fallback-eligible generation failure blames its scheme) is rejected and the whole
    /// problem is re-planned, up to `options.max_replans` times.
    pub fn mesh<B: MeshBuild>(
        &self,
        input: &MeshInput<'_>,
        intent: &MeshIntent,
        exec: &dyn Executor,
        builder: B,
        alloc: &mut SerialAlloc,
    ) -> Result<Meshed<B::Output>> {
        self.mesh_with(input, intent, &Rejections::default(), exec, builder, alloc)
    }

    /// [`Driver::mesh`] starting from known rejections (replaying a stored plan).
    pub fn mesh_with<B: MeshBuild>(
        &self,
        input: &MeshInput<'_>,
        intent: &MeshIntent,
        rej: &Rejections,
        exec: &dyn Executor,
        builder: B,
        alloc: &mut SerialAlloc,
    ) -> Result<Meshed<B::Output>> {
        self.mesh_loop(input, intent, rej, None, exec, builder, alloc)
    }

    /// [`Driver::mesh`] from a plan the caller already made with [`Driver::plan`] for the same
    /// `input` and `intent` (plan once). The plan is checked against `options.max_cells` and
    /// generated; a failure a different scheme could avoid re-plans as in [`Driver::mesh`].
    /// The result equals `Driver::mesh`'s.
    pub fn mesh_from_plan<B: MeshBuild>(
        &self,
        input: &MeshInput<'_>,
        intent: &MeshIntent,
        plan: Plan,
        exec: &dyn Executor,
        builder: B,
        alloc: &mut SerialAlloc,
    ) -> Result<Meshed<B::Output>> {
        let rej = plan.rejections.clone();
        self.mesh_loop(input, intent, &rej, Some(plan), exec, builder, alloc)
    }

    /// Upper-leaning cell count estimate of `plan` for the volumes in `targets`, summed per
    /// volume. The budget refuses on this figure, so it errs high. It is [`Driver::estimate_cells_sized`]
    /// without a size field: the interior of a face is taken at the planned boundary spacing.
    ///
    /// Measured against the mesh (`sm-mesher` `estimate_table`): at least the cells the mesh has,
    /// and at most 2.5 times them on the structured in-repo shapes with a uniform size (2.0 on
    /// tets); the largest ratio of the table is 2.91, the corpus `openmc-pin` on hex at size 0.05.
    /// It has no upper bound when the size field coarsens inward: only the planned boundary
    /// spacing is seen (the sized form sees the field).
    ///
    /// - **swept** (the plan gives a face the role [`Role::SweepSource`] for the volume): per
    ///   source face, its planned cell count times the planned axial count (the sum of interval
    ///   counts along one column of the linking faces; every column of a sweep has the same
    ///   count). The cells of a source face:
    ///   - a face meshed by `map` is exact (`i * j` from its solved layout);
    ///   - a copy has the cells of its class root; a face assembled by a set copy has the sum of
    ///     the cells of its source faces (the faces of its finer partition, meshed on their own);
    ///   - triangles only: `TRI_FILL * 4/sqrt(3) * area * mean(h^-2)`, at least the Euler floor
    ///     `nodes + 2 * loops - 4` of a triangulation with no interior node (exact, since the
    ///     boundary nodes are planned);
    ///   - quads: `area / h^2` plus half a cell per boundary interval, times a density factor for
    ///     the scheme (o-grid, paved quads, paved quads around holes);
    ///
    ///   with the area of the polygon through the planned boundary nodes, `h` the mean planned
    ///   boundary spacing of the face and `mean(h^-2)` that spacing to the minus two (or, with a
    ///   size field, its mean over the face);
    /// - **tetrahedral** (a scheme with [`Caps::TET`], not hex or wedge): `12 V w + T`, with `V`
    ///   the volume, `w` the area-weighted mean of `h^-3` over its boundary faces, and `T` the
    ///   equilateral boundary triangles `4/sqrt(3) area / h^2`;
    /// - **every other volume** (mapped, polyhedral, unresolved): the cube of the geometric mean
    ///   of the solved interval counts of its edges, exact for a structured hex brick
    ///   (`a*b*c`). Edges not in the plan are skipped; a volume with none falls back to the mean
    ///   over the whole plan.
    ///
    /// A swept or tetrahedral volume whose faces or axial count cannot be measured takes the last
    /// rule. See DESIGN.md, W6-5 and W6-11, for the factors and the tables they come from.
    pub fn estimate_cells(plan: &Plan, view: &dyn TopologyView, targets: &[EntityId]) -> f64 {
        Self::estimate_cells_sized(plan, view, targets, None)
    }

    /// [`Driver::estimate_cells`] with the size field the plan was made with. A face meshed by
    /// triangles or quads has its interior density taken from the field: the mean of `h(p)^-2`
    /// over the face, with `h(p)` the field limited by the growth from the planned boundary
    /// (`h_b + 0.5 d` at distance `d` from a boundary node), and never denser than the planned
    /// boundary spacing alone. That is what a field that coarsens inward needs (the thickness
    /// field of the BEAVRS decks: the estimate was 2.2 to 2.5 times the cells with the boundary
    /// spacing only, and is 1.14 to 1.17 times with the field).
    ///
    /// What the estimate knows at plan time: the boundary nodes of every face (exact), the
    /// layer count of every sweep (exact), which faces are copies or assemblies of which (exact).
    /// What it does not: the interior nodes a triangulation adds, which depend on the field and on
    /// the mesher's refinement: they are the term the field and the triangle density factor `TRI_FILL` estimate.
    pub fn estimate_cells_sized(plan: &Plan, view: &dyn TopologyView, targets: &[EntityId], size: Option<&dyn SizeField>) -> f64 {
        let mut memo: BTreeMap<EntityId, f64> = BTreeMap::new();
        let geo = |counts: &mut dyn Iterator<Item = u32>| -> Option<f64> {
            let (mut sum, mut n) = (0.0_f64, 0usize);
            for c in counts {
                sum += f64::from(c.max(1)).fm_ln();
                n += 1;
            }
            (n > 0).then(|| (sum / n as f64).fm_exp().powi(3))
        };
        let mut total = 0.0;
        for &t in targets {
            if let Some(n) = swept_cells(plan, view, t, size, &mut memo).or_else(|| tet_cells(plan, view, t)) {
                total += n;
                continue;
            }
            let mut edges: Vec<EntityId> = view.volume_faces(t).iter().flat_map(|&f| view.coedges(f).map(|c| c.key.edge)).collect();
            edges.sort_unstable();
            edges.dedup();
            let est = geo(&mut edges.iter().filter_map(|&e| plan.intervals(e))).or_else(|| geo(&mut plan.intervals.iter().map(|p| p.1)));
            total += est.unwrap_or(0.0);
        }
        total
    }

    fn check_budget(&self, input: &MeshInput<'_>, plan: &Plan) -> Result<()> {
        let Some(max) = self.options.max_cells else {
            return Ok(());
        };
        // The field of the planning run (the override, else the built-in one of the plan's sizing).
        let owned = if self.size.is_none() { field_for(plan.sizing.as_ref()).ok().flatten() } else { None };
        let field: Option<&dyn SizeField> = self.size.or(owned.as_deref());
        let cells = Self::estimate_cells_sized(plan, input.topo, input.selection, field);
        if cells > max as f64 {
            return Err(SchemeError::OverBudget { cells, max });
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn mesh_loop<B: MeshBuild>(
        &self,
        input: &MeshInput<'_>,
        intent: &MeshIntent,
        rej: &Rejections,
        mut first: Option<Plan>,
        exec: &dyn Executor,
        builder: B,
        alloc: &mut SerialAlloc,
    ) -> Result<Meshed<B::Output>> {
        let owned = if self.size.is_none() { field_for(intent.defaults.sizing.as_ref())? } else { None };
        let field: Option<&dyn SizeField> = self.size.or(owned.as_deref());
        let mut rej = rej.clone();
        let mut history: Vec<Attempt> = Vec::new();
        // Patches of the jobs that merged in a failed attempt, by job, with the key of their plan
        // inputs: a re-plan reuses a job whose key did not change (see `job_keys`).
        let mut cache: JobCache = BTreeMap::new();
        for _ in 0..=self.options.max_replans {
            if self.is_cancelled() {
                return Err(SchemeError::Cancelled);
            }
            let planned = match first.take() {
                Some(p) => Ok(p),
                None => self.plan_with(input, intent, &rej),
            }
            .and_then(|p| self.check_budget(input, &p).map(|()| p));
            let step = match planned {
                Err(e) => {
                    let blame = e.blame();
                    Err((e, blame))
                }
                Ok(plan) => {
                    let keys = job_keys(&plan, input);
                    let mut ps = PatchSet::new();
                    let r = self.generate_into(input, &plan, field, exec, &mut ps, &Reuse::new(&keys, &cache));
                    match r {
                        Ok(()) => Ok((plan, ps)),
                        Err(e) => {
                            keep_merged(&mut cache, &plan, &keys, &ps);
                            Err(self.annotate(&plan, e))
                        }
                    }
                }
            };
            match step {
                Ok((plan, patches)) => {
                    let finished = self.commit(input, &patches, builder, alloc)?;
                    let mut attempts = history;
                    for a in &plan.attempts {
                        if !attempts.contains(a) {
                            attempts.push(a.clone());
                        }
                    }
                    return Ok(Meshed { plan, patches, finished, attempts });
                }
                Err((e, blame)) => match blame {
                    _ if self.is_cancelled() => return Err(SchemeError::Cancelled),
                    Some((t, s)) if (s.as_str() != SchemeName::COPY || matches!(t, Target::Volume(_))) && !rej.contains(t, &s) => {
                        let a = Attempt {
                            target: t,
                            scheme: s,
                            phase: phase_of(&e),
                            kind: kind_of(&e),
                            message: e.to_string(),
                            code: code_of(&e),
                        };
                        history.push(a.clone());
                        rej.insert(a);
                    }
                    _ => return Err(e),
                },
            }
        }
        Err(SchemeError::ReplanLimit { attempts: history })
    }

    /// Attach the blame of a generation-time error that needs the plan to be found.
    fn annotate(&self, plan: &Plan, e: SchemeError) -> (SchemeError, Option<(Target, SchemeName)>) {
        let blame = match &e {
            SchemeError::CopyMismatch { constraint, .. } => {
                // The scheme that wrote the member (its claimer), else the one that asked for the copy.
                let member =
                    plan.copies.iter().flat_map(|c| c.members.iter()).find(|m| m.constraints.last() == Some(constraint)).map(|m| m.target);
                // A volume copy that fails its closure check is split: reject the copy of that member.
                let instance = member.filter(|m| matches!(m, Target::Volume(_)));
                let writer = member.and_then(|m| plan.claimed_by(m));
                instance
                    .map(|m| (m, SchemeName::new(SchemeName::COPY)))
                    .or_else(|| writer.and_then(|w| plan.target(w).map(|tp| (w, tp.scheme.clone()))))
                    .or_else(|| match plan.problem.record_origin(*constraint) {
                        Some(crate::problem::Origin::Scheme { scheme, target }) => Some((*target, scheme.clone())),
                        _ => None,
                    })
            }
            other => other.blame(),
        };
        (e, blame)
    }
}

/// Patches a failed attempt left, per job, with the key of the job's plan inputs.
type JobCache = BTreeMap<Job, (u128, Vec<Patch>)>;

/// The stored results a generation may reuse.
#[derive(Default)]
struct Reuse<'a> {
    keys: Option<&'a BTreeMap<Job, u128>>,
    old: Option<&'a JobCache>,
}

impl<'a> Reuse<'a> {
    fn new(keys: &'a BTreeMap<Job, u128>, old: &'a JobCache) -> Self {
        Self { keys: Some(keys), old: Some(old) }
    }

    /// The stored patches of `job` if its key is unchanged.
    fn get(&self, job: Job) -> Option<&'a Vec<Patch>> {
        let key = self.keys?.get(&job)?;
        let (k, patches) = self.old?.get(&job)?;
        (k == key).then_some(patches)
    }
}

/// Store the patches of every keyed job whose writes are all in `ps`, in merge order.
fn keep_merged(cache: &mut JobCache, plan: &Plan, keys: &BTreeMap<Job, u128>, ps: &PatchSet) {
    let pos: BTreeMap<Target, usize> = ps.merge_order().iter().enumerate().map(|(i, t)| (*t, i)).collect();
    for fp in &plan.footprints {
        let Some(&key) = keys.get(&fp.job) else { continue };
        if cache.get(&fp.job).is_some_and(|(k, _)| *k == key) {
            continue;
        }
        let mut writes: Vec<(usize, Target)> = Vec::with_capacity(fp.writes.len());
        for w in &fp.writes {
            match pos.get(w) {
                Some(&i) => writes.push((i, *w)),
                None => {
                    writes.clear();
                    break;
                }
            }
        }
        if writes.is_empty() {
            continue;
        }
        writes.sort_unstable();
        let patches: Vec<Patch> = writes.iter().filter_map(|(_, t)| ps.get(*t).cloned()).collect();
        cache.insert(fp.job, (key, patches));
    }
}

/// 128-bit FNV-1a over `bytes` (two lanes with different offsets; deterministic, no seed).
fn fnv128(bytes: &[u8]) -> u128 {
    let (mut a, mut b) = (0xcbf2_9ce4_8422_2325_u64, 0x6c62_272e_07bb_0142_u64);
    for &x in bytes {
        a = (a ^ u64::from(x)).wrapping_mul(0x0000_0100_0000_01b3);
        b = (b ^ u64::from(x)).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(5);
    }
    (u128::from(a) << 64) | u128::from(b)
}

/// A key per generation job that determines the job's patches: the job's plan row, layout, copy
/// row and footprint, the rows of every target it reads or writes, the interval counts of its
/// own edges, and the keys of the jobs that write what it reads. Generation is a pure function
/// of the plan and the inputs, so two plans that give a job the same key give it the same
/// patches, and a re-plan after a rejection can keep every job the rejection did not touch.
/// No key (the job always runs) for a transform, a group, a piece the resolver cannot give, and
/// anything that reads or writes a target a transform rewrites.
fn job_keys(plan: &Plan, input: &MeshInput<'_>) -> BTreeMap<Job, u128> {
    let foot: BTreeMap<Job, &crate::plan::Footprint> = plan.footprints.iter().map(|f| (f.job, f)).collect();
    let mut writers: BTreeMap<Target, Vec<Job>> = BTreeMap::new();
    for f in &plan.footprints {
        for w in &f.writes {
            writers.entry(*w).or_default().push(f.job);
        }
    }
    let rewritten: BTreeSet<Target> = plan.transforms.iter().flat_map(|t| t.targets.iter().copied()).collect();
    let mut keys: BTreeMap<Job, u128> = BTreeMap::new();
    for job in plan.waves.iter().flatten().copied() {
        let Job::Generate(t) = job else { continue };
        let Some(fp) = foot.get(&job) else { continue };
        if matches!(t, Target::Group(_)) || fp.reads.iter().chain(&fp.writes).any(|x| rewritten.contains(x)) {
            continue;
        }
        let edges: Option<Vec<EntityId>> = match t {
            Target::Curve(e) => Some(vec![e]),
            Target::Surface(f) => Some(input.face_edges(f)),
            Target::Volume(_) => input.piece_faces(t).ok().map(|fs| {
                let mut v: Vec<EntityId> = fs.iter().flat_map(|&f| input.face_edges(f)).collect();
                v.sort_unstable();
                v.dedup();
                v
            }),
            Target::Group(_) => None,
        };
        let Some(edges) = edges else { continue };
        let mut rows: BTreeSet<Target> = fp.reads.iter().chain(&fp.writes).copied().collect();
        rows.insert(t);
        let mut dep_keys: Vec<u128> = Vec::new();
        let mut ok = true;
        for r in &fp.reads {
            for w in writers.get(r).map(Vec::as_slice).unwrap_or(&[]) {
                match keys.get(w) {
                    Some(k) => dep_keys.push(*k),
                    None if *w == job => {}
                    None => ok = false,
                }
            }
        }
        if !ok {
            continue;
        }
        dep_keys.sort_unstable();
        let what = (
            t,
            rows.iter().map(|x| plan.target(*x)).collect::<Vec<_>>(),
            t.entity().and_then(|e| plan.layout(e)),
            plan.copy_of(t).map(|(c, m)| (c.root, m)),
            assembled_by(plan, t),
            *fp,
            edges.iter().map(|&e| (e, plan.intervals(e))).collect::<Vec<_>>(),
            dep_keys,
        );
        if let Ok(bytes) = serde_json::to_vec(&what) {
            keys.insert(job, fnv128(&bytes));
        }
    }
    keys
}

/// The set copy that writes `t`, if any (part of the key of its job).
fn assembled_by(plan: &Plan, t: Target) -> Option<&crate::problem::Record<crate::problem::SetCopy>> {
    match plan.target(t)?.selection {
        Selection::Assembled { set } => plan.problem.set_copy(set),
        _ => None,
    }
}

/// Samples per edge when the area of a face is taken from its planned boundary.
const AREA_SAMPLES_MAX: u32 = 64;
/// Density factors of the surface estimate (see [`Driver::estimate_cells`]): the cells a scheme
/// puts on a face over what the planned boundary spacing `h` alone gives. Measured on the table
/// of `tests/it/estimate_table.rs`; each is the upper end of what that table measured, so the
/// estimate errs high.
const QUAD_FILL: f64 = 1.4;
/// O-grid faces: the central block and the collar are finer than the circle spacing.
const OGRID_FILL: f64 = 2.0;
/// Tetrahedra per `volume / h^3`: 6 sqrt(2) = 8.49 for a regular tetrahedron of edge `h`.
const TET_PER_VOLUME: f64 = 12.0;
/// Equilateral triangles per `area / h^2`: 4 / sqrt(3).
const TRI_PER_AREA: f64 = 2.309_401_076_758_503;
/// Quad faces with holes that the o-grid does not take (paved): `pave` puts several times the
/// cells of `area / h^2` around a hole when the gap to the outer loop is under `h`.
const HOLE_FILL: f64 = 3.6;
/// Triangle faces: the cells of the triangle mesher over `4/sqrt(3) * area * mean(h^-2)`. The largest
/// ratio measured on the faces of the three BEAVRS decks (the 3x3 fixture, the 17x17 assembly, the
/// full deck) is 1.46 (thin rings of two loops, whose Euler floor is itself 0.5 to 0.7 of the cells);
/// a 1.4 held before on uniform sizes. Triangle faces of the decks lie between 1.0 and 1.46.
const TRI_FILL: f64 = 1.5;

/// Estimated cells of the volume `vol` when the plan sweeps it (see [`Driver::estimate_cells`]).
fn swept_cells(
    plan: &Plan,
    view: &dyn TopologyView,
    vol: EntityId,
    size: Option<&dyn SizeField>,
    memo: &mut BTreeMap<EntityId, f64>,
) -> Option<f64> {
    let me = Target::Volume(vol);
    let (mut sources, mut targets_f, mut linking) = (Vec::new(), Vec::new(), Vec::new());
    for &f in view.volume_faces(vol) {
        for r in plan.roles_of(Target::Surface(f)) {
            match r {
                Role::SweepSource { volume } if volume == me => sources.push(f),
                Role::SweepTarget { volume } if volume == me => targets_f.push(f),
                Role::SweepLinking { volume } if volume == me => linking.push(f),
                _ => {}
            }
        }
    }
    if sources.is_empty() || targets_f.is_empty() {
        return None;
    }
    let face_edges = |fs: &[EntityId]| -> BTreeSet<EntityId> { fs.iter().flat_map(|&f| view.coedges(f).map(|c| c.key.edge)).collect() };
    let face_verts = |fs: &[EntityId]| -> BTreeSet<EntityId> {
        fs.iter().flat_map(|&f| view.coedges(f).filter_map(|c| view.edge_ends(c.key.edge)).flat_map(|(a, b)| [a, b])).collect()
    };
    let cap_edges: BTreeSet<EntityId> = face_edges(&sources).union(&face_edges(&targets_f)).copied().collect();
    let mut adj: BTreeMap<EntityId, Vec<(EntityId, EntityId)>> = BTreeMap::new();
    for e in face_edges(&linking).difference(&cap_edges) {
        let (a, b) = view.edge_ends(*e)?;
        adj.entry(a).or_default().push((*e, b));
        adj.entry(b).or_default().push((*e, a));
    }
    let target_verts = face_verts(&targets_f);
    let mut total = 0.0;
    let column_of = |fs: &[EntityId]| -> Option<f64> {
        face_verts(fs)
            .into_iter()
            .filter(|v| adj.contains_key(v))
            .find_map(|v| column_count(plan, &adj, &target_verts, v, &mut BTreeSet::new()))
            .map(f64::from)
    };
    // Every column of a sweep has the same count: a source whose own vertices carry no linking
    // edge (a ring face inside a cap of several faces) takes the count of another source.
    let axial_any = column_of(&sources);
    let mut axial_last: Option<f64> = None;
    for &s in &sources {
        let axial = column_of(&[s]).or(axial_last).or(axial_any)?;
        axial_last = Some(axial);
        total += face_cells(plan, view, s, size, memo)? * axial;
    }
    Some(total)
}

/// Sum of planned counts along the first path of unclaimed linking edges from `v` to a vertex of
/// `goal` (depth first, edges in ascending order).
fn column_count(
    plan: &Plan,
    adj: &BTreeMap<EntityId, Vec<(EntityId, EntityId)>>,
    goal: &BTreeSet<EntityId>,
    v: EntityId,
    seen: &mut BTreeSet<EntityId>,
) -> Option<u32> {
    if !seen.insert(v) {
        return None;
    }
    let mut next = adj.get(&v)?.clone();
    next.sort_unstable();
    for (e, w) in next {
        let Some(n) = plan.intervals(e) else { continue };
        if goal.contains(&w) {
            return Some(n);
        }
        if let Some(rest) = column_count(plan, adj, goal, w, seen) {
            return Some(n + rest);
        }
    }
    None
}

/// Estimated tetrahedra of `vol`: [`TET_PER_VOLUME`] per unit of `volume / h^3`, with `h^-3` the
/// area-weighted mean over the boundary faces of the planned spacing to the minus three. `None`
/// when the plan gives the volume no tetrahedral scheme, or a boundary or volume cannot be measured.
fn tet_cells(plan: &Plan, view: &dyn TopologyView, vol: EntityId) -> Option<f64> {
    let caps = plan.target(Target::Volume(vol))?.caps;
    if !caps.contains(Caps::TET) || caps.contains(Caps::HEX) || caps.contains(Caps::WEDGE) {
        return None;
    }
    let volume = view.volume_moments(vol).ok()?.volume.abs();
    let (mut weight, mut density, mut tris) = (0.0_f64, 0.0_f64, 0.0_f64);
    for &f in view.volume_faces(vol) {
        let Some(st) = face_stat(plan, view, f) else { continue };
        let area = view.face_moments(f).map_or(st.area, |m| m.area.abs());
        let h = st.h();
        weight += area;
        density += area / (h * h * h);
        tris += TRI_PER_AREA * area / (h * h);
    }
    (volume > 0.0 && weight > 0.0).then(|| TET_PER_VOLUME * volume * density / weight + tris)
}

/// Planned boundary of a face: the area of the polygon through its planned boundary nodes, the
/// perimeter of that polygon, and the node count.
struct FaceStat {
    /// Boundary loops (more than one: the face has holes).
    loops: usize,
    area: f64,
    perimeter: f64,
    nodes: f64,
    /// The sampled boundary points of each loop.
    pts: Vec<Vec<Point3>>,
}

impl FaceStat {
    /// Mean planned boundary spacing.
    fn h(&self) -> f64 {
        self.perimeter / self.nodes
    }
}

/// [`FaceStat`] of `face`, or `None` when an edge has no planned count or no geometry.
fn face_stat(plan: &Plan, view: &dyn TopologyView, face: EntityId) -> Option<FaceStat> {
    let (mut vec_area, mut perimeter, mut nodes) = (Vector3::default(), 0.0_f64, 0.0_f64);
    let mut loops = 0;
    let mut all: Vec<Vec<Point3>> = Vec::new();
    for lp in geom::face_loops(view, face) {
        loops += 1;
        let mut pts: Vec<Point3> = Vec::new();
        for k in &lp {
            let n = plan.intervals(k.edge)?.max(1);
            nodes += f64::from(n);
            let m = n.clamp(2, AREA_SAMPLES_MAX);
            for i in 0..m {
                let s = f64::from(i) / f64::from(m);
                pts.push(geom::edge_point(view, k.edge, if k.side == Side::Right { 1.0 - s } else { s }).ok()?);
            }
        }
        let o = *pts.first()?;
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            perimeter += (b - a).norm();
            vec_area = vec_area + (a - o).cross(b - o);
        }
        all.push(pts);
    }
    if nodes <= 0.0 || perimeter <= 0.0 {
        return None;
    }
    Some(FaceStat { loops, area: 0.5 * vec_area.norm(), perimeter, nodes, pts: all })
}

/// Grid points per axis of [`mean_inverse_square`].
const FIELD_GRID: usize = 16;
/// Growth of the size away from the planned boundary that the estimate assumes at most: a point
/// at distance `d` from a boundary node of spacing `h` is not sized above `h + FIELD_GROWTH * d`.
const FIELD_GROWTH: f64 = 0.5;

/// Mean of `size^-2` over the (planar) face, `size` being the field limited by the growth from
/// the planned boundary spacing. A grid of [`FIELD_GRID`] squared points of the bounding box of
/// the planned polygon, the points inside it by the even-odd rule. `None` when the face is not
/// planar, or no grid point falls inside it.
fn mean_inverse_square(st: &FaceStat, size: &dyn SizeField) -> Option<f64> {
    let first = *st.pts.first()?.first()?;
    // The plane: the normal of the loops' area vector (the holes subtract from it), through `first`.
    let mut nv = Vector3::default();
    for lp in &st.pts {
        let o = *lp.first()?;
        for i in 0..lp.len() {
            nv = nv + (lp[i] - o).cross(lp[(i + 1) % lp.len()] - o);
        }
    }
    let nl = nv.norm();
    if nl <= 0.0 || !nl.is_finite() {
        return None;
    }
    let n = nv * (1.0 / nl);
    let ref_axis = if n.x.abs() < 0.9 { Vector3::new(1.0, 0.0, 0.0) } else { Vector3::new(0.0, 1.0, 0.0) };
    let u = n.cross(ref_axis);
    let u = u * (1.0 / u.norm());
    let v = n.cross(u);
    let uv = |p: Point3| -> [f64; 2] {
        let d = p - first;
        [d.dot(u), d.dot(v)]
    };
    let mut ext = 0.0_f64;
    let polys: Vec<Vec<[f64; 2]>> = st
        .pts
        .iter()
        .map(|lp| {
            lp.iter()
                .map(|&p| {
                    ext = ext.max(((p - first).dot(n)).abs());
                    uv(p)
                })
                .collect()
        })
        .collect();
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in polys.iter().flatten() {
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    let span = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    // A face that is not flat to a thousandth of its extent is not sampled in a plane.
    if span.is_nan() || span <= 0.0 || ext > 1e-3 * span {
        return None;
    }
    let (dx, dy) = ((hi[0] - lo[0]) / FIELD_GRID as f64, (hi[1] - lo[1]) / FIELD_GRID as f64);
    let (mut sum, mut cnt) = (0.0_f64, 0usize);
    let mut xs: Vec<f64> = Vec::new();
    for j in 0..FIELD_GRID {
        let y = lo[1] + (j as f64 + 0.5) * dy;
        // Crossings of the row with every loop edge, sorted: inside between pairs.
        xs.clear();
        for poly in &polys {
            for i in 0..poly.len() {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                if (a[1] <= y) != (b[1] <= y) {
                    xs.push(a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        for pair in xs.as_chunks::<2>().0 {
            let (i0, i1) = (((pair[0] - lo[0]) / dx - 0.5).ceil().max(0.0) as usize, ((pair[1] - lo[0]) / dx - 0.5).floor());
            if i1 < 0.0 {
                continue;
            }
            for i in i0..=(i1 as usize).min(FIELD_GRID - 1) {
                let x = lo[0] + (i as f64 + 0.5) * dx;
                let p = first + u * x + v * y;
                let mut h = size.size(p);
                if !h.is_finite() || h <= 0.0 {
                    return None;
                }
                h = h.min(boundary_limit(&polys, st, [x, y]));
                sum += 1.0 / (h * h);
                cnt += 1;
            }
        }
    }
    (cnt > 0).then(|| sum / cnt as f64)
}

/// The size the growth from the boundary allows at `q` (plane coordinates): `h_b + FIELD_GROWTH *
/// d` from the nearest boundary point, `h_b` the mean planned spacing of the face.
fn boundary_limit(polys: &[Vec<[f64; 2]>], st: &FaceStat, q: [f64; 2]) -> f64 {
    let mut d2 = f64::INFINITY;
    for poly in polys {
        for p in poly {
            d2 = d2.min((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2));
        }
    }
    st.h() + FIELD_GROWTH * d2.sqrt()
}

/// Planned cells of the surface mesh of `face`: `i * j` from the layout of a `map` face; the sum
/// of its sources' cells for a face assembled by a set copy; else the bulk and boundary terms of
/// [`FaceStat`] times the density factor of its scheme ([`QUAD_FILL`], [`OGRID_FILL`],
/// [`TRI_FILL`]). A copy has the cells of its class root. `memo` keeps each face once per estimate.
fn face_cells(
    plan: &Plan,
    view: &dyn TopologyView,
    face: EntityId,
    size: Option<&dyn SizeField>,
    memo: &mut BTreeMap<EntityId, f64>,
) -> Option<f64> {
    face_cells_at(plan, view, face, size, memo, 0)
}

/// Depth bound of the set-copy recursion (a source of a set copy is a face with its own mesh;
/// the plan makes the relation a forest, the bound only guards a malformed plan).
const ASSEMBLY_DEPTH: u32 = 8;

fn face_cells_at(
    plan: &Plan,
    view: &dyn TopologyView,
    face: EntityId,
    size: Option<&dyn SizeField>,
    memo: &mut BTreeMap<EntityId, f64>,
    depth: u32,
) -> Option<f64> {
    let me = Target::Surface(face);
    if let Some(root) = plan.copy_of(me).and_then(|(c, _)| c.root.entity())
        && root != face
    {
        return face_cells_at(plan, view, root, size, memo, depth);
    }
    if let Some(&n) = memo.get(&face) {
        return Some(n);
    }
    let n = face_cells_own(plan, view, face, size, memo, depth)?;
    memo.insert(face, n);
    Some(n)
}

fn face_cells_own(
    plan: &Plan,
    view: &dyn TopologyView,
    face: EntityId,
    size: Option<&dyn SizeField>,
    memo: &mut BTreeMap<EntityId, f64>,
    depth: u32,
) -> Option<f64> {
    let me = Target::Surface(face);
    if let Some(l) = plan.layout(face)
        && l.rule == VertexRule::Map
        && l.sides.len() == 4
    {
        let side_count = |along_i: bool| -> Option<u32> {
            let s = l.sides.iter().find(|s| s.dir.along_i() == along_i)?;
            s.coedges.iter().map(|k| plan.intervals(k.edge)).sum::<Option<u32>>()
        };
        return Some(f64::from(side_count(true)?) * f64::from(side_count(false)?));
    }
    // Assembled: the faces of the finer partition are meshed on their own, and the face is their union.
    if let Some(rec) = assembled_by(plan, me)
        && depth < ASSEMBLY_DEPTH
    {
        let mut sum = 0.0;
        for &src in &rec.item.sources {
            sum += face_cells_at(plan, view, src, size, memo, depth + 1)?;
        }
        return Some(sum);
    }
    let st = face_stat(plan, view, face)?;
    let h = st.h();
    let target = plan.target(me)?;
    // The planned boundary spacing is the densest the interior is taken to be: a field coarser inside
    // lowers the density, a field finer than the planned boundary does not raise it.
    let inv_h2 = size.and_then(|f| mean_inverse_square(&st, f)).map_or(1.0 / (h * h), |m| m.min(1.0 / (h * h)));
    let n = if target.caps.contains(Caps::TRI) && !target.caps.contains(Caps::QUAD) {
        // Equilateral triangles: 4 / sqrt(3) per h^2; and the Euler floor of a triangulation of a
        // polygon with `loops - 1` holes and no interior node: boundary nodes + 2 * holes - 2
        // (the boundary nodes are planned, so the floor is exact).
        let floor = st.nodes + 2.0 * (st.loops as f64) - 4.0;
        let bulk = TRI_FILL * TRI_PER_AREA * st.area * inv_h2;
        bulk.max(floor)
    } else {
        // Quads: the bulk plus half a cell per boundary interval (a strip thinner than `h` still
        // carries one cell per two boundary intervals; Euler gives `cells >= nodes / 2 - 1`).
        let fill = match (target.scheme.as_str() == "ogrid", st.loops > 1) {
            (true, _) => OGRID_FILL,
            (false, true) => HOLE_FILL,
            (false, false) => QUAD_FILL,
        };
        fill * (st.area * inv_h2 + 0.5 * st.nodes)
    };
    Some(n)
}

fn phase_of(e: &SchemeError) -> Phase {
    match e {
        SchemeError::Infeasible(_) => Phase::Intervals,
        SchemeError::NoApplicableScheme { .. } | SchemeError::NotApplicable { .. } | SchemeError::ImpositionConflict { .. } => {
            Phase::Resolve
        }
        SchemeError::CopyMismatch { .. } => Phase::Verify,
        SchemeError::Generate(_) => Phase::Generate,
        _ => Phase::Generate,
    }
}

fn code_of(e: &SchemeError) -> Option<std::borrow::Cow<'static, str>> {
    match e {
        SchemeError::Generate(g) => g.code.clone(),
        _ => None,
    }
}

fn kind_of(e: &SchemeError) -> FailureKind {
    match e {
        SchemeError::Generate(g) => g.kind,
        SchemeError::NoApplicableScheme { .. } | SchemeError::NotApplicable { .. } => FailureKind::NotApplicable,
        _ => FailureKind::Constraint,
    }
}

/// Patch-contract checks that need the plan: owners and claims.
struct CheckCtx<'p> {
    plan: &'p Plan,
    input: &'p MeshInput<'p>,
    members: BTreeMap<Target, Vec<EntityId>>,
    claimed: BTreeMap<Target, Vec<Target>>,
}

impl<'p> CheckCtx<'p> {
    fn new(plan: &'p Plan, input: &'p MeshInput<'p>) -> Self {
        let mut members: BTreeMap<Target, Vec<EntityId>> = BTreeMap::new();
        for r in &plan.problem.constraints {
            if let MeshConstraint::Atomic { group, members: ms } = &r.item {
                members.insert(Target::Group(*group), ms.iter().filter_map(Target::entity).collect());
            }
        }
        let mut claimed: BTreeMap<Target, Vec<Target>> = BTreeMap::new();
        for c in &plan.problem.claims {
            claimed.entry(c.item.by).or_default().push(c.item.child);
        }
        Self { plan, input, members, claimed }
    }

    /// Node keys of the embedded members of `parent` that its mesh must reference (the chains
    /// of `GenCtx::embedded`).
    fn embedded_keys(&self, parent: EntityId, out: &mut BTreeSet<NodeKey>) {
        for e in self.input.embedded_edges(parent) {
            if let (Some((a, b)), Some(n)) = (sm_topo_api::TopologyViewExt::edge_ends(self.input.topo, e), self.plan.intervals(e)) {
                out.insert(NodeKey::vertex(a));
                out.insert(NodeKey::vertex(b));
                out.extend((1..n).map(|i| NodeKey::new(e, i)));
            }
        }
        out.extend(self.input.embedded_vertices(parent).into_iter().map(NodeKey::vertex));
    }

    /// The patch contract: right target; nodes owned by the target, a group member or a
    /// claimed child (curves: exactly the indices `1..=n-1`); unique keys; parameters that fit;
    /// element shapes with the right node counts; every reference already known; owners empty
    /// or one per element; surface elements in a volume patch only for claimed faces.
    fn check_patch(&self, ps: &PatchSet, t: Target, patch: &Patch) -> Result<()> {
        let bad = |reason: String| SchemeError::InvalidPatch { target: t, reason };
        if patch.target != t {
            return Err(bad(format!("patch is for {:?}", patch.target)));
        }
        let mut owners: Vec<EntityId> = match t {
            Target::Group(_) => self.members.get(&t).cloned().unwrap_or_default(),
            _ => t.entity().into_iter().collect(),
        };
        let claimed: Vec<EntityId> = self.claimed.get(&t).into_iter().flatten().filter_map(Target::entity).collect();
        owners.extend(claimed.iter().copied());
        let mut keys: BTreeSet<NodeKey> = BTreeSet::new();
        for n in &patch.nodes {
            if !owners.contains(&n.key.owner) {
                return Err(bad(format!("node {:?} is not owned by the target", n.key)));
            }
            if !keys.insert(n.key) || ps.index_of(n.key).is_some() {
                return Err(bad(format!("duplicate node {:?}", n.key)));
            }
            if !n.param.fits(n.key.owner.kind()) {
                return Err(bad(format!("node {:?}: parameter does not fit its owner", n.key)));
            }
        }
        let mut ref_set: BTreeSet<NodeKey> = BTreeSet::new();
        for r in &patch.refs {
            if ps.index_of(*r).is_none() {
                return Err(bad(format!("element references unknown node {r:?}")));
            }
            if !ref_set.insert(*r) {
                return Err(bad(format!("reference {r:?} listed twice")));
            }
        }
        // Embedded conformity (W0f gaps 2): a face or piece mesh references every node of its
        // embedded members (and of those of the faces it claims).
        if !matches!(t, Target::Curve(_)) {
            let mut need: BTreeSet<NodeKey> = BTreeSet::new();
            let parents: Vec<EntityId> = match t {
                Target::Group(_) => self.members.get(&t).cloned().unwrap_or_default(),
                _ => t.entity().into_iter().collect(),
            };
            for p in parents.iter().chain(claimed.iter().filter(|c| self.claimed[&t].contains(&Target::Surface(**c)))) {
                self.embedded_keys(*p, &mut need);
            }
            if let Some(k) = need.iter().find(|k| !ref_set.contains(k)) {
                return Err(bad(format!(
                    "does not conform to its embedded members: node {k:?} is not referenced (a scheme must conform or report NotApplicable)"
                )));
            }
        }
        // The curve rule, for a curve target and for every curve the target claims (a claimed
        // edge is split out of this patch and committed as a curve of its own).
        let mut curves: Vec<EntityId> = claimed.iter().copied().filter(|c| self.claimed[&t].contains(&Target::Curve(*c))).collect();
        if let Target::Curve(e) = t {
            curves.push(e);
        }
        for e in curves {
            let n = self.plan.intervals(e).ok_or_else(|| bad(format!("edge {e} has no interval count")))?;
            let got: BTreeSet<NodeKey> = keys.iter().copied().filter(|k| k.owner == e).collect();
            let want: BTreeSet<NodeKey> = (1..n).map(|i| NodeKey::new(e, i)).collect();
            if got != want {
                return Err(bad(format!("curve {e} with {n} intervals needs nodes 1..={} in its own direction", n.saturating_sub(1))));
            }
        }
        let locals = patch.local_len();
        if let Some(&l) = patch.elements.indices().iter().find(|&&l| l as usize >= locals) {
            return Err(bad(format!("element index {l} out of range ({locals} locals)")));
        }
        if !patch.owners.is_empty() && patch.owners.len() != patch.elements.len() {
            return Err(bad("owners must be empty or one per element".into()));
        }
        for (i, (shape, nodes)) in patch.elements.iter().enumerate() {
            let n = nodes.len();
            let owner = patch.owners.get(i).copied();
            let ok = match shape {
                ElemShape::Segment => n == 2,
                ElemShape::Tri => n == 3,
                ElemShape::Quad => n == 4,
                ElemShape::Polygon => n >= 3,
                ElemShape::Cell(cs) => cs != CellShape::Polyhedron && cs.vertex_count() == Some(n),
                ElemShape::Polyhedron => patch.elements.polyhedron_faces(i).is_some_and(|mut f| f.all(|l| l.len() >= 3)),
            };
            if !ok {
                return Err(bad(format!("element {i}: {shape:?} with {n} nodes")));
            }
            let want_dim = match shape {
                ElemShape::Segment => SchemeDim::Curve,
                ElemShape::Tri | ElemShape::Quad | ElemShape::Polygon => SchemeDim::Surface,
                ElemShape::Cell(_) | ElemShape::Polyhedron => SchemeDim::Volume,
            };
            match (t.dim(), want_dim) {
                (a, b) if a == b => {}
                (SchemeDim::Volume, SchemeDim::Surface) => {
                    // Surface elements of a volume patch belong to claimed faces.
                    if !owner.is_some_and(|o| claimed.contains(&o)) {
                        return Err(bad(format!("element {i}: a surface element in a volume patch needs a claimed face as owner")));
                    }
                }
                (SchemeDim::Volume, SchemeDim::Curve) => {
                    if !owner.is_some_and(|o| claimed.contains(&o)) {
                        return Err(bad(format!("element {i}: a segment in a volume patch needs a claimed edge as owner")));
                    }
                }
                (SchemeDim::Surface, SchemeDim::Curve) => {
                    if !owner.is_some_and(|o| claimed.contains(&o)) {
                        return Err(bad(format!("element {i}: a segment in a surface patch needs a claimed edge as owner")));
                    }
                }
                (a, b) => return Err(bad(format!("element {i}: {b:?} element in a {a:?} patch"))),
            }
            if let Some(o) = owner
                && !owners.contains(&o)
            {
                return Err(bad(format!("element {i}: owner {o} is neither a member nor a claimed child")));
            }
        }
        if let Some(g) = &patch.grid
            && g.nodes.len() != g.ni as usize * g.nj as usize
        {
            return Err(bad("grid size does not match ni * nj".into()));
        }
        Ok(())
    }

    /// Move the nodes and elements owned by claimed children out of a claimer's patch into
    /// patches of their own (target = child), so claimed faces and curves are classified and
    /// read like any other. Returns the remainder and the child patches (child patches merge
    /// first: the remainder may reference their nodes).
    fn split_claims(&self, t: Target, patch: Patch) -> Result<(Patch, Vec<Patch>)> {
        let Some(children) = self.claimed.get(&t) else {
            return Ok((patch, Vec::new()));
        };
        let child_of = |o: EntityId| children.iter().position(|c| c.entity() == Some(o));
        let touched = patch.nodes.iter().any(|n| child_of(n.key.owner).is_some()) || patch.owners.iter().any(|o| child_of(*o).is_some());
        if !touched {
            return Ok((patch, Vec::new()));
        }
        // Builder 0 is the remainder, builder 1 + i the claimed child `children[i]`.
        let mut builders: Vec<PatchBuilder> =
            std::iter::once(PatchBuilder::new(t)).chain(children.iter().map(|c| PatchBuilder::new(*c))).collect();
        // Nodes first, in order, so numbering follows the original. `slot[l]` is the builder
        // and the local index of own node `l` (a dense table: nodes are already in order).
        let mut slot: Vec<(usize, u32)> = Vec::with_capacity(patch.nodes.len());
        for n in &patch.nodes {
            let b = child_of(n.key.owner).map_or(0, |i| i + 1);
            slot.push((b, builders[b].node(n.key, n.point, n.param)));
        }
        let bad_index = |l: u32| SchemeError::InvalidPatch { target: t, reason: format!("local index {l} out of range") };
        // Local index of patch-local `l` inside builder `b`: its own node if `b` owns it,
        // otherwise a reference by key.
        let local = |builders: &mut [PatchBuilder], b: usize, l: u32| -> Result<u32> {
            match slot.get(l as usize) {
                Some(&(owner, i)) if owner == b => Ok(i),
                _ => {
                    let k = patch.key(l).ok_or_else(|| bad_index(l))?;
                    Ok(builders[b].refer(k))
                }
            }
        };
        let mut ls: Vec<u32> = Vec::with_capacity(8);
        for (i, (shape, nodes)) in patch.elements.iter().enumerate() {
            let owner = patch.owners.get(i).copied();
            let kid = owner.and_then(child_of).filter(|_| !matches!(shape, ElemShape::Cell(_) | ElemShape::Polyhedron));
            match kid {
                Some(c) => {
                    ls.clear();
                    for &l in nodes {
                        ls.push(local(&mut builders, c + 1, l)?);
                    }
                    builders[c + 1].push(shape, &ls);
                }
                None => {
                    if let Some(o) = owner {
                        builders[0].owner(o);
                    }
                    if shape == ElemShape::Polyhedron {
                        let mut fs: Vec<Vec<u32>> = Vec::new();
                        for f in patch.elements.polyhedron_faces(i).into_iter().flatten() {
                            let mut fl = Vec::with_capacity(f.len());
                            for &l in f {
                                fl.push(local(&mut builders, 0, l)?);
                            }
                            fs.push(fl);
                        }
                        let refs: Vec<&[u32]> = fs.iter().map(Vec::as_slice).collect();
                        builders[0].push_polyhedron(&refs);
                    } else {
                        ls.clear();
                        for &l in nodes {
                            ls.push(local(&mut builders, 0, l)?);
                        }
                        builders[0].push(shape, &ls);
                    }
                }
            }
        }
        let mut it = builders.into_iter();
        let mut main = it.next().ok_or_else(|| bad_index(0))?;
        if let Some(g) = patch.grid {
            main.grid(g);
        }
        let mut out: Vec<Patch> = it.map(PatchBuilder::finish).filter(|p| !p.nodes.is_empty() || !p.elements.is_empty()).collect();
        out.sort_by_key(|p| p.target);
        Ok((main.finish(), out))
    }
}
