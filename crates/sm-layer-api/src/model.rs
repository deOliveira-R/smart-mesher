//! The `model` layer: topology, shape and model-semantics tables, plus the transaction helpers
//! every op that edits them goes through.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use sm_core::{EntityId, EntityKind};
use sm_geom_api::ModelTolerance;
use sm_mesh_api::HashQuanta;
use sm_model_api::{IdAlloc, Model};
use sm_op_api::{ApplyCtx, Digest, LayerType, OpError, RowChanges, State, names};
use sm_topo_api::{CellComplex, Dim, HashWord, OpId, OpSummary, Overlay, TopologyView, TopologyViewExt, VirtualOverlay};

use crate::error::{LayerError, LayerResultExt};
use crate::host::TopoHost;

/// The shared `model` layer (`names::MODEL`).
///
/// Holds the topology store behind [`TopoHost`] (the production `sm_topo::TopoStore`, or the
/// reference `CellComplex` in tests), the model-semantics tables ([`Model`]) and the count of
/// topology operations run. Cloning copies two `Arc`s. Ops never mutate it directly: they go
/// through [`topo_txn`] + [`commit_topology`] (topology edits) or [`model_txn`] (model-table
/// edits), which keep the entity table, the lineage and the model tables in step.
///
/// # Digest (version 1)
/// In order: the stream tag `1` (`Digest::u64`), the [`TopologyView::canonical_visit`] stream
/// (`HashWord::Int` as `Digest::u64`, `HashWord::Float { raw, q }` as
/// `Digest::f64_with(raw, q)`), the stream tag `2`, [`Model::canonical_visit`] under the
/// topology tolerance with the same word mapping, then `next_op` (`Digest::u64`). While a
/// [`topo_txn`] has not been committed (the `pending` flag) one more `Digest::u64(u64::MAX)`
/// marker follows, so a forgotten [`commit_topology`] changes the hash; committed states never
/// carry it. The identity hash is therefore quantized (W0c Q2) and the exact hash bit-for-bit.
/// Two hosts that emit the same word stream (the reference and the production store) give the
/// same layer hash.
///
/// **Overlay section (ACR-V1):** only when an overlay is set (`Some`), after `next_op` and before
/// the pending marker: the stream tag `3`, then the bytes of
/// `OverlayData::write_canonical(.., tolerance)` (`Digest::bytes`), which cover the host
/// revision, every recorded virtual op and the id counters. A layer that never had an overlay
/// digests exactly as before. An overlay with no ops still differs from none (its counters
/// are state), so `clear_overlay` restores the view but a timeline undo restores the hash.
///
/// # Virtual topology (ACR-V1)
/// The layer may hold one shared [`Overlay`] (`Option<Arc<Overlay>>`): the virtual topology
/// (composites, partitions) of the model, recorded and replayable. [`topo`](Self::topo) returns
/// the overlay's view when one is set, so meshing and querying code sees composites and
/// partitions without change; [`host`](Self::host) is the bare host that editing and exporting
/// code needs. With no overlay the two are the same object. [`topo_txn`] re-applies the
/// overlay to the edited host (`Overlay::rebase`) and refuses, rolling back, an edit that
/// breaks it ([`LayerError::OverlayRebase`]). The decomposition's realized splits
/// (`Model::split_realized`/`unsplit_realized`) take **this** overlay through
/// [`model_overlay_txn`] / [`ModelLayer::model_and_overlay_mut`], so their persisted cell ids
/// always resolve.
///
/// ## `topo()` call-site audit (ACR-V1)
/// *Editing / exporting* (switched to `host()`): `sm-boolean` (`guard_volumes`,
/// `volumes_of_bodies`, merge, merge_check, `WebcutPlane`, `WebcutSurface`, `subdivide`
/// guard and pin planning), `sm-model` (`xform::select`, `copy`, `xform2` anchor and rotation
/// frame), `sm-cadio` (`export_step`, the export query's alive check), `sm-csgbrep`
/// (`live_bodies`, `csg.copy` record), `sm-server` (`facets_of_model`, `source: model`
/// export of real geometry). *Meshing / querying* (keep `topo()`): `sm-mesher` (plan, auto,
/// census, intent, volfit, decompose queries), `sm-fem` lowering, `sm-smooth`, `sm-poly`,
/// `sm-tess` query, `sm-view`, `sm-rt` overlaps, `sm-diag` volume report, `sm-model` queries
/// (`topo.related`, entity listing, measure). `model_txn`'s closure gets the host view
/// (model tables are keyed on real cells); use [`model_overlay_txn`] for overlay access.
///
/// # Known deviations
/// - Curve and surface store handles (`shapes_mut`) are shape handles, not entities: they are
///   never adopted into the entity table and never appear in a `Delta`.
/// - The topology operation id is `OpId(ops_run + 1)`: it counts committed topology
///   transactions of this layer, not entity-table serials.
/// - [`topo_txn`] and [`model_txn`] deep-clone the topology host / [`Model`] when the state is
///   shared with another state (copy-on-write at whole-store granularity); a persistent
///   structure is a known W3 item.
#[derive(Clone)]
pub struct ModelLayer {
    topo: Arc<dyn TopoHost>,
    model: Arc<Model>,
    /// Topology operations committed so far; the next one is `OpId(next_op + 1)`.
    next_op: u64,
    /// A `topo_txn` ran and `commit_topology` has not: ids are not adopted yet.
    pending: bool,
    /// The virtual topology over `topo` (ACR-V1), shared with the decomposition.
    overlay: Option<Arc<Overlay>>,
}

impl Default for ModelLayer {
    /// An empty layer over the reference [`CellComplex`]. Distributions that use another store
    /// build it with [`ModelLayer::new`] (see [`CoreLayers`](crate::CoreLayers)).
    fn default() -> Self {
        Self::new(Box::new(CellComplex::new()))
    }
}

impl ModelLayer {
    /// An empty layer over `topo`, which should hold no cells yet.
    pub fn new(topo: Box<dyn TopoHost>) -> Self {
        Self { topo: Arc::from(topo), model: Arc::new(Model::new()), next_op: 0, pending: false, overlay: None }
    }

    /// A layer over an existing shared topology host and model tables, with no committed
    /// topology operation (`ops_run() == 0`). Neither store is cloned.
    pub fn from_parts(topo: Arc<dyn TopoHost>, model: Arc<Model>) -> Self {
        Self { topo, model, next_op: 0, pending: false, overlay: None }
    }

    /// Read-only topology as meshing and querying code sees it: the overlay's view when an
    /// overlay is set (virtual composites and partitions included), else the host.
    pub fn topo(&self) -> &dyn TopologyView {
        match &self.overlay {
            Some(o) => &**o,
            None => (*self.topo).as_view(),
        }
    }

    /// The bare host topology, without the overlay: what ops that edit or export real geometry
    /// must read. Same object as [`topo`](Self::topo) when no overlay is set. (A new method
    /// rather than [`topo_host`](Self::topo_host): that one returns the editable `Arc` for
    /// readers that keep the host alive, not a view.)
    pub fn host(&self) -> &dyn TopologyView {
        (*self.topo).as_view()
    }

    /// The virtual-topology overlay, if one was set.
    pub fn overlay(&self) -> Option<&Arc<Overlay>> {
        self.overlay.as_ref()
    }

    /// Set the overlay, replacing any previous one. Not transactional and it does not touch the
    /// entity table (virtual ids are neither adopted nor retired): ops go through
    /// [`model_overlay_txn`]. It must have been built on this layer's
    /// current host: same revision and content hash, else [`LayerError::Overlay`].
    pub fn set_overlay(&mut self, overlay: Overlay) -> Result<(), LayerError> {
        let host = (*self.topo).as_view();
        if overlay.is_stale_against(host) || overlay.host_hash() != host.canonical_hash() {
            return Err(LayerError::Overlay(format!(
                "built on host revision {} (hash {:#x}), the layer's host is at revision {} (hash {:#x})",
                overlay.host().revision().0,
                overlay.host_hash(),
                host.revision().0,
                host.canonical_hash()
            )));
        }
        self.overlay = Some(Arc::new(overlay));
        Ok(())
    }

    /// Drop the overlay (and its id counters), returning it. Not transactional, and the entity
    /// table keeps the dropped virtual ids. The counters reset, so a later overlay re-mints the
    /// same ids: ops must use `Overlay::clear` / `Overlay::remove` inside [`model_overlay_txn`]
    /// instead. The view returns to the host's;
    /// the digest returns to the no-overlay value.
    pub fn clear_overlay(&mut self) -> Option<Arc<Overlay>> {
        self.overlay.take()
    }

    fn overlay_or_new(&mut self) -> &mut Overlay {
        let host: Arc<dyn TopologyView> = self.topo.clone();
        Arc::make_mut(self.overlay.get_or_insert_with(|| Arc::new(Overlay::new(host))))
    }

    /// Run `f` on the layer's overlay, creating an empty one over the current host on first
    /// use. A shared overlay (cloned state) is copied first. Not transactional on its own:
    /// use [`model_overlay_txn`] from an op. A caller that mints virtual ids through it must
    /// adopt them itself (`ApplyCtx::adopt`, ascending `(kind, serial)`): they are the
    /// `Overlay::data().next_serial` diff, ranks 0/1/2 = `PartitionVertex/Edge/Face`. It must
    /// also retire (`ApplyCtx::retire`) the virtual ids its edit removes (for example through
    /// `Overlay::remove`), or the entity table keeps dead ids.
    pub fn overlay_mut<R>(&mut self, f: impl FnOnce(&mut Overlay) -> R) -> R {
        f(self.overlay_or_new())
    }

    /// Like [`overlay_mut`](Self::overlay_mut), with the model tables as well: the shape
    /// `Model::split_realized(piece, plane, overlay)` and `unsplit_realized` need.
    pub fn model_and_overlay_mut<R>(&mut self, f: impl FnOnce(&mut Model, &mut Overlay) -> R) -> R {
        let host: Arc<dyn TopologyView> = self.topo.clone();
        let (model, slot) = (&mut self.model, &mut self.overlay);
        let overlay = Arc::make_mut(slot.get_or_insert_with(|| Arc::new(Overlay::new(host))));
        f(Arc::make_mut(model), overlay)
    }

    /// The shared topology host, for readers that keep it alive beyond the borrow of the layer
    /// (the host is immutable while shared).
    pub fn topo_host(&self) -> &Arc<dyn TopoHost> {
        &self.topo
    }

    /// The model-semantics tables.
    pub fn model(&self) -> &Model {
        &self.model
    }

    /// The topology tolerance policy.
    pub fn tolerance(&self) -> ModelTolerance {
        *self.topo.tolerance()
    }

    /// The quantization steps for hashing derived data of this model: `linear * 2^-10` for
    /// lengths and `parametric * 2^-10` for parameters (W0c Q2).
    pub fn hash_quanta(&self) -> HashQuanta {
        let t = self.tolerance();
        HashQuanta::new(t.quantum(), t.param_quantum())
    }

    /// Topology operations committed so far.
    pub fn ops_run(&self) -> u64 {
        self.next_op
    }
}

/// Unique mutable access to a shared host: clones it first when other states still share it.
fn host_mut(a: &mut Arc<dyn TopoHost>) -> Result<&mut dyn TopoHost, LayerError> {
    if Arc::get_mut(a).is_none() {
        *a = Arc::from(a.clone_host());
    }
    match Arc::get_mut(a) {
        Some(h) => Ok(h),
        None => Err(LayerError::Txn("topology host could not be made unique".into())),
    }
}

impl LayerType for ModelLayer {
    const NAME: &'static str = names::MODEL;

    fn digest(&self, d: &mut Digest) {
        fn fold(d: &mut Digest, w: HashWord) {
            match w {
                HashWord::Int(v) => {
                    d.u64(v);
                }
                HashWord::Float { raw, q } => {
                    d.f64_with(raw, q);
                }
            }
        }
        d.u64(1);
        self.topo.canonical_visit(&mut |w| fold(d, w));
        d.u64(2);
        let tol = *self.topo.tolerance();
        self.model.canonical_visit(&tol, &mut |w| fold(d, w));
        d.u64(self.next_op);
        if let Some(o) = &self.overlay {
            let mut buf = Vec::new();
            o.data().write_canonical(&mut buf, &tol);
            d.u64(3);
            d.bytes(&buf);
        }
        if self.pending {
            // An uncommitted topo_txn is a bug in the op; make its state visibly different.
            d.u64(u64::MAX);
        }
    }

    fn is_empty(&self) -> bool {
        let shapes = self.topo.shapes();
        self.next_op == 0
            && !self.pending
            && self.overlay.is_none()
            && Dim::ALL.iter().all(|&dim| self.topo.cells(dim).is_empty())
            && shapes.curve_count() == 0
            && shapes.surface_count() == 0
            && *self.model == Model::new()
    }

    /// The layer reacts to retirement through [`commit_topology`] (lineage), never through
    /// `on_retired`, so it is never copied for it.
    fn references_any(&self, _ids: &[EntityId]) -> bool {
        false
    }

    /// The rows of the layer are the cells of the topology (one row per cell: its flags, its
    /// tolerance override, its carrier, its boundary, **its coboundary**, the pcurves of a face
    /// and the shell kinds of a volume), the shape definitions behind the carriers, the
    /// coincident face pairs, the lineage records, and the model tables keyed on ids (colors,
    /// groups, boundaries, face boundaries, coloring, region tags).
    ///
    /// * A cell whose coboundary differs counts as changed: a reader that consults a cell also
    ///   consults who is attached to it (`mesh.run`'s guards), so a new neighbour must show.
    /// * A row is about its own id and the shape handles its carrier names (a handle shared by
    ///   two cells is read by both), before and after. A cell present on one side only is a row.
    /// * Global rows: the tolerance policy. Lineage records are about their entity and the ids
    ///   they name.
    /// * **Counters are not rows**: `next_op`, the topology revision, the operation that
    ///   created a cell (`born`), the operation of a lineage record and the model's id
    ///   allocator are all ignored.
    /// * Equality of a carrier is exact (finer than the quantized hash words, so it never
    ///   under-reports; two states that differ below the quantum report a change).
    /// * `None` ("cannot tell") when the virtual-topology overlay differs, or a model table
    ///   this walk does not attribute to ids (symmetry, provenance, recorded cuts, instancing,
    ///   decomposition, lattice frames) differs.
    ///
    /// Cost: pointer equality of the two `Arc`s short-circuits an untouched layer; otherwise one
    /// pass over the cells of both topologies.
    fn changes(&self, before: &Self) -> Option<RowChanges> {
        let mut ids = BTreeSet::new();
        let mut global = false;
        let same_topo = std::ptr::eq(Arc::as_ptr(&self.topo).cast::<()>(), Arc::as_ptr(&before.topo).cast::<()>());
        if !same_topo {
            global |= topo_rows((*self.topo).as_view(), (*before.topo).as_view(), &mut ids);
        }
        let same_overlay = match (&self.overlay, &before.overlay) {
            (None, None) => true,
            // Equal content counts as the same: the same host and the same recorded ops and counters
            // give the same view. The hash is stored, so unequal overlays rule out cheaply.
            (Some(a), Some(b)) => {
                // The op lists compare as slices and the counters through the accessor: no clone. The
                // counters must stay in the compare: `clear`, `remove` and `rebase` keep the serial, so
                // equal ops can carry different serials and allocate differently later.
                Arc::ptr_eq(a, b)
                    || (a.host_hash() == b.host_hash()
                        && a.ops() == b.ops()
                        && a.host_revision() == b.host_revision()
                        && a.next_serial() == b.next_serial())
            }
            _ => false,
        };
        if !same_overlay {
            return None;
        }
        if !Arc::ptr_eq(&self.model, &before.model) && *self.model != *before.model {
            model_rows(&self.model, &before.model, &mut ids)?;
        }
        Some(RowChanges::Rows { ids, global })
    }
}

/// Add the ids of the rows of two topologies that differ to `out`; whether a global row differs.
fn topo_rows(a: &dyn TopologyView, b: &dyn TopologyView, out: &mut BTreeSet<EntityId>) -> bool {
    let global = a.tolerance() != b.tolerance();
    // Shape definitions, per handle. A changed handle makes every cell that names it changed.
    let mut changed_handles: BTreeSet<EntityId> = BTreeSet::new();
    let (sa, sb) = (a.shapes(), b.shapes());
    for (kind, n) in
        [(EntityKind::Curve, sa.curve_count().max(sb.curve_count())), (EntityKind::Surface, sa.surface_count().max(sb.surface_count()))]
    {
        for k in 0..n {
            let Some(h) = EntityId::new(kind, k as u64) else { continue };
            let differ =
                if kind == EntityKind::Curve { sa.curve_def(h) != sb.curve_def(h) } else { sa.surface_def(h) != sb.surface_def(h) };
            if differ {
                changed_handles.insert(h);
            }
        }
    }
    out.extend(changed_handles.iter().copied());
    for dim in Dim::ALL {
        let (ca, cb) = (a.cells(dim), b.cells(dim));
        let (mut i, mut j) = (0, 0);
        while i < ca.len() || j < cb.len() {
            let (x, y) = (ca.get(i).copied(), cb.get(j).copied());
            match (x, y) {
                (Some(x), Some(y)) if x == y => {
                    i += 1;
                    j += 1;
                    if row_differs(a, b, x) {
                        out.insert(x);
                        out.extend(handles_of(a, x));
                        out.extend(handles_of(b, x));
                    } else if !changed_handles.is_empty() && handles_of(a, x).chain(handles_of(b, x)).any(|h| changed_handles.contains(&h))
                    {
                        out.insert(x);
                    }
                }
                (Some(x), Some(y)) if x < y => {
                    i += 1;
                    out.insert(x);
                    out.extend(handles_of(a, x));
                }
                (Some(_), Some(y)) => {
                    j += 1;
                    out.insert(y);
                    out.extend(handles_of(b, y));
                }
                (Some(x), None) => {
                    i += 1;
                    out.insert(x);
                    out.extend(handles_of(a, x));
                }
                (None, Some(y)) => {
                    j += 1;
                    out.insert(y);
                    out.extend(handles_of(b, y));
                }
                (None, None) => break,
            }
        }
    }
    // Coincident face pairs are rows about their two faces.
    let (pa, pb) = (a.coincidences(), b.coincidences());
    if pa != pb {
        for p in pa.iter().chain(pb) {
            if !(pa.contains(p) && pb.contains(p)) {
                out.extend([p.a, p.b]);
            }
        }
    }
    // Lineage is append-only along a path: what differs is the tail after the common prefix.
    let (la, lb) = (a.lineage().records(), b.lineage().records());
    let common = la.iter().zip(lb).take_while(|(x, y)| x == y).count();
    for r in la[common..].iter().chain(&lb[common..]) {
        out.insert(r.entity);
        use sm_topo_api::LineageKind as K;
        match &r.kind {
            K::Split { children } => out.extend(children.iter().copied()),
            K::Merged { into, .. } => {
                out.insert(*into);
            }
            K::Generated { from_surface } => {
                out.insert(*from_surface);
            }
            _ => {}
        }
    }
    global
}

/// The shape handles the carrier of `id` names (no allocation).
fn handles_of(v: &dyn TopologyView, id: EntityId) -> impl Iterator<Item = EntityId> {
    use sm_topo_api::Carrier;
    let (one, many) = match v.carrier(id) {
        Carrier::Curve(c) => (Some(c.curve), &[][..]),
        Carrier::Surface(s) => (Some(s.surface), &[][..]),
        Carrier::Csg(cell) => (None, &cell.halfspaces[..]),
        _ => (None, &[][..]),
    };
    one.into_iter().chain(many.iter().map(|h| h.surface))
}

/// Whether the row of the live cell `id` differs between two topologies (the revision and the
/// operation that created the cell are counters, not row content).
fn row_differs(a: &dyn TopologyView, b: &dyn TopologyView, id: EntityId) -> bool {
    if a.flags(id) != b.flags(id)
        || a.tolerance_override(id) != b.tolerance_override(id)
        || a.carrier(id) != b.carrier(id)
        || a.boundary(id) != b.boundary(id)
        || a.coboundary(id) != b.coboundary(id)
    {
        return true;
    }
    match id.kind() {
        EntityKind::TopoFace => {
            let (ea, eb) = (a.coedges(id), b.coedges(id));
            ea.zip(eb).any(|(x, y)| a.pcurve(x.key) != b.pcurve(y.key))
        }
        EntityKind::TopoVolume => {
            let mut last = u16::MAX;
            for e in a.boundary(id) {
                if e.ring != last {
                    last = e.ring;
                    if a.shell_kind(id, e.ring) != b.shell_kind(id, e.ring) {
                        return true;
                    }
                }
            }
            false
        }
        _ => false,
    }
}

/// Add the ids of the model-table rows that differ; `None` when a table this walk does not
/// attribute to ids differs.
fn model_rows(a: &Model, b: &Model, out: &mut BTreeSet<EntityId>) -> Option<()> {
    if a.symmetry() != b.symmetry()
        || a.provenance() != b.provenance()
        || a.cut_lineage() != b.cut_lineage()
        || a.instancing() != b.instancing()
        || a.decomposition() != b.decomposition()
        || a.lattice_frames() != b.lattice_frames()
    {
        return None;
    }
    fn diff<K: Ord + Copy, V: PartialEq>(
        x: &BTreeMap<K, V>,
        y: &BTreeMap<K, V>,
        out: &mut BTreeSet<EntityId>,
        key: impl Fn(K) -> EntityId,
        named: impl Fn(&V, &mut BTreeSet<EntityId>),
    ) {
        for (k, v) in x {
            if y.get(k) != Some(v) {
                out.insert(key(*k));
                named(v, out);
                if let Some(o) = y.get(k) {
                    named(o, out);
                }
            }
        }
        for (k, v) in y {
            if !x.contains_key(k) {
                out.insert(key(*k));
                named(v, out);
            }
        }
    }
    let map = |it: Vec<(EntityId, EntityId)>| it.into_iter().collect::<BTreeMap<_, _>>();
    let (va, vb) = (map(a.volume_coloring().collect()), map(b.volume_coloring().collect()));
    let (fa, fb) = (map(a.face_coloring().collect()), map(b.face_coloring().collect()));
    for (x, y) in [(&va, &vb), (&fa, &fb)] {
        diff(
            x,
            y,
            out,
            |k| k,
            |c, o| {
                o.insert(*c);
            },
        );
    }
    let colors = |m: &Model| m.colors().map(|r| (r.id, r.clone())).collect::<BTreeMap<_, _>>();
    diff(&colors(a), &colors(b), out, |k| k, |_, _| {});
    let groups = |m: &Model| m.groups().map(|r| (r.id, r.clone())).collect::<BTreeMap<_, _>>();
    diff(&groups(a), &groups(b), out, |k| k, |g, o| o.extend(g.members.iter().copied()));
    let bounds = |m: &Model| m.boundaries().map(|r| (r.id, r.clone())).collect::<BTreeMap<_, _>>();
    diff(&bounds(a), &bounds(b), out, |k| k, |_, _| {});
    let fbs = |m: &Model| {
        m.boundaries().flat_map(|r| m.boundary_faces(r.id).map(|(f, fb)| (f, *fb)).collect::<Vec<_>>()).collect::<BTreeMap<_, _>>()
    };
    diff(
        &fbs(a),
        &fbs(b),
        out,
        |k| k,
        |fb, o| {
            o.insert(fb.boundary);
            if let sm_model_api::FaceRole::Deck { mate: Some(m), .. } = fb.role {
                o.insert(m);
            }
        },
    );
    let (ta, tb) = (a.region_tags(), b.region_tags());
    diff(ta, tb, out, |k| k, |_, _| {});
    Some(())
}

/// The result of a successful [`topo_txn`], consumed by [`commit_topology`].
///
/// Must be passed to [`commit_topology`] exactly once; until then the entity table does not know
/// the new ids and further transactions are refused.
#[derive(Clone, Debug)]
#[non_exhaustive]
#[must_use = "pass the transaction to commit_topology"]
pub struct TopoTxn {
    /// What the topology store reports: cells created (every id allocated, including cells
    /// that were created and killed again inside the operation) and retired, lineage range.
    pub summary: OpSummary,
    /// Ids minted by the model tables inside the transaction (colors, groups, boundaries, ...),
    /// ascending by `(kind, serial)`.
    pub model_created: Vec<EntityId>,
    /// Ids of model-table records (colors, groups, boundaries, ...) that `f` removed, ascending.
    /// [`commit_topology`] retires them like the cells in `summary.retired`.
    pub model_removed: Vec<EntityId>,
}

/// Every id of the records the model tables hold (colors, groups, boundaries, prototypes,
/// lattices, instances, clusters, partition cells), ascending and distinct.
///
/// O(records log records) per call, and `model_txn`/`topo_txn` call it twice per transaction even
/// when nothing is removed; acceptable next to the copy-on-write clone (W3 persistence item).
fn live_model_ids(m: &Model) -> Vec<EntityId> {
    let ins = m.instancing();
    let mut v: Vec<EntityId> = m
        .colors()
        .map(|r| r.id)
        .chain(m.groups().map(|r| r.id))
        .chain(m.boundaries().map(|r| r.id))
        .chain(ins.prototypes.keys().copied())
        .chain(ins.lattices.keys().copied())
        .chain(ins.instances.keys().copied())
        .chain(ins.clusters.keys().copied())
        .chain(m.decomposition().cells().map(|p| p.id))
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Ids that existed before (`before`, sorted) or were minted (`minted`) and are no longer in
/// the model, ascending.
fn removed_ids(before: &[EntityId], minted: &[EntityId], after: &Model) -> Vec<EntityId> {
    let now = live_model_ids(after);
    let mut out: Vec<EntityId> = before.iter().chain(minted).copied().filter(|id| now.binary_search(id).is_err()).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Ids minted between two allocator states, ascending by `(kind, serial)`.
fn minted(before: &IdAlloc, after: &IdAlloc) -> Vec<EntityId> {
    let mut out = Vec::new();
    for byte in 0..=u8::MAX {
        let Some(kind) = EntityKind::from_u8(byte) else {
            continue;
        };
        let (lo, hi) = (before.peek(kind), after.peek(kind));
        out.extend((lo..hi).filter_map(|s| EntityId::new(kind, s)));
    }
    out
}

/// Live virtual (partition) vertices, edges and faces of an overlay, in dim then cell order.
fn live_virtual(o: &Overlay) -> Vec<EntityId> {
    [Dim::Vertex, Dim::Edge, Dim::Face]
        .into_iter()
        .flat_map(|d| o.cells(d).iter().copied())
        .filter(|id| matches!(id.kind(), EntityKind::PartitionVertex | EntityKind::PartitionEdge | EntityKind::PartitionFace))
        .collect()
}

/// Ids the overlay minted between two `next_serial` states (rank 0, 1, 2 = vertex, edge, face),
/// ascending by `(kind, serial)`, whether or not they are still live.
fn minted_virtual(before: [u64; 3], after: [u64; 3]) -> Vec<EntityId> {
    const KINDS: [EntityKind; 3] = [EntityKind::PartitionVertex, EntityKind::PartitionEdge, EntityKind::PartitionFace];
    let mut out = Vec::new();
    for (r, kind) in KINDS.into_iter().enumerate() {
        out.extend((before[r]..after[r]).filter_map(|s| EntityId::new(kind, s)));
    }
    out
}

fn pending_error() -> OpError {
    LayerError::Txn("a previous topo_txn was not passed to commit_topology".into()).into()
}

/// Run a topology transaction on the `model` layer.
///
/// Opens an operation on the topology store (`begin_op(OpId(ops_run + 1))`), runs `f` with the
/// store and the model tables, and closes it (`end_op`). On `Err` from `f` or from `end_op`
/// the store is rolled back (`abort_op`), the model tables are restored and the layer is
/// unchanged. Ids minted by `f` in the model tables are found by diffing the model's id
/// allocator.
///
/// The ids are **not** adopted into the state's entity table yet: call [`commit_topology`] with
/// the returned [`TopoTxn`] before doing anything else with the layer.
///
/// Curve and surface handles minted through `shapes_mut` are shape handles, not entities: they
/// are not adopted and do not appear in the [`Delta`](sm_op_api::Delta).
///
/// Copy-on-write cost: when the topology host or the model tables are shared with another state
/// (every state that was cloned from this one), the whole store is deep-cloned before `f` runs.
/// That is O(model size) per transaction on a shared state, a known W3 item.
pub fn topo_txn<R>(
    ctx: &mut ApplyCtx<'_>,
    f: impl FnOnce(&mut dyn TopoHost, &mut Model) -> Result<R, OpError>,
) -> Result<(R, TopoTxn), OpError> {
    let layer = ctx.layer_mut::<ModelLayer>()?;
    if layer.pending {
        return Err(pending_error());
    }
    let op = OpId(layer.next_op + 1);
    let saved = Arc::clone(&layer.model);
    let ids_before = saved.ids().clone();
    let live_before = live_model_ids(&saved);
    // With an overlay the host Arc is shared with it, so `host_mut` clones; keep the old one to
    // roll back to if the edit breaks the overlay.
    let saved_topo = layer.overlay.is_some().then(|| Arc::clone(&layer.topo));
    let ran = (|| {
        let host = host_mut(&mut layer.topo).or_op()?;
        host.begin_op(op).or_op()?;
        let model = Arc::make_mut(&mut layer.model);
        let r = match f(&mut *host, model) {
            Ok(r) => r,
            Err(e) => {
                host.abort_op();
                return Err(e);
            }
        };
        match host.end_op() {
            Ok(summary) => Ok((r, summary)),
            Err(e) => {
                host.abort_op();
                Err(LayerError::from(e).into())
            }
        }
    })();
    let ran = ran.and_then(|(r, summary)| {
        if let Some(o) = &layer.overlay {
            // Follow the edited host: re-apply the recorded virtual ops, or refuse the edit.
            let host: Arc<dyn TopologyView> = layer.topo.clone();
            let mut next = (**o).clone();
            next.rebase(host).map_err(|e| OpError::from(LayerError::OverlayRebase(e)))?;
            layer.overlay = Some(Arc::new(next));
        }
        Ok((r, summary))
    });
    match ran {
        Ok((r, summary)) => {
            layer.next_op += 1;
            layer.pending = true;
            let model_created = minted(&ids_before, layer.model.ids());
            let model_removed = removed_ids(&live_before, &model_created, &layer.model);
            Ok((r, TopoTxn { summary, model_created, model_removed }))
        }
        Err(e) => {
            layer.model = saved;
            if let Some(t) = saved_topo {
                // The edit was applied and then refused (overlay rebase): put the host back.
                layer.topo = t;
            }
            Err(e)
        }
    }
}

/// Every id of `ids` (ascending, distinct kinds are consecutive per kind) must be what the
/// entity table would allocate next, in order; roles must name ids of `ids` or live ids, once,
/// and never an id in `retiring` (sorted: what the same transaction retires).
fn check_adoption(state: &State, ids: &[EntityId], retiring: &[EntityId], roles: &[(&str, &[EntityId])]) -> Result<(), OpError> {
    let mut next: std::collections::BTreeMap<EntityKind, u64> = std::collections::BTreeMap::new();
    for &id in ids {
        let want = match next.get(&id.kind()) {
            Some(&n) => n,
            None => state.peek_next(id.kind()).ok_or(OpError::IdExhausted)?.serial(),
        };
        if id.serial() != want {
            let expected = EntityId::new(id.kind(), want).ok_or(OpError::IdExhausted)?;
            return Err(OpError::IdMismatch { expected, got: id });
        }
        next.insert(id.kind(), want + 1);
    }
    let mut seen = std::collections::BTreeSet::new();
    for (role, members) in roles {
        if role.is_empty() {
            return Err(LayerError::Txn("empty role name".into()).into());
        }
        for m in *members {
            if retiring.binary_search(m).is_ok() {
                return Err(LayerError::Txn(format!("role '{role}' lists {m}, which this transaction retires")).into());
            }
            // An id this transaction did not create must already be live (a surviving id).
            if ids.binary_search(m).is_err() && !state.contains(*m) {
                return Err(
                    LayerError::Txn(format!("role '{role}' lists {m}, which is neither created by this transaction nor live")).into()
                );
            }
            if !seen.insert(*m) {
                return Err(LayerError::Txn(format!("{m} is listed in more than one role (or twice)")).into());
            }
        }
    }
    Ok(())
}

/// Adopt `ids` (ascending), recording each listed id under its role. Created ids and surviving
/// role members are merged in ascending `(kind, serial)` order, and runs of the same kind of
/// item and role are issued as one call, so every role stays ascending overall. The caller has
/// run [`check_adoption`].
fn adopt_all(ctx: &mut ApplyCtx<'_>, ids: &[EntityId], roles: &[(&str, &[EntityId])]) -> Result<(), OpError> {
    let role_of: std::collections::BTreeMap<EntityId, &str> = roles.iter().flat_map(|(r, ms)| ms.iter().map(move |m| (*m, *r))).collect();
    // (id, created, role), ascending by id; created ids without a role are included.
    let mut items: Vec<(EntityId, bool, Option<&str>)> = Vec::with_capacity(ids.len() + role_of.len());
    items.extend(ids.iter().map(|&i| (i, true, role_of.get(&i).copied())));
    items.extend(role_of.iter().filter(|(m, _)| ids.binary_search(m).is_err()).map(|(&m, &r)| (m, false, Some(r))));
    items.sort_unstable_by_key(|it| it.0);
    let mut buf: Vec<EntityId> = Vec::new();
    let mut start = 0;
    while start < items.len() {
        let (_, created, role) = items[start];
        let mut end = start + 1;
        while end < items.len() && items[end].1 == created && items[end].2 == role {
            end += 1;
        }
        buf.clear();
        buf.extend(items[start..end].iter().map(|it| it.0));
        match (created, role) {
            (true, Some(r)) => ctx.adopt_as(r, &buf)?,
            (true, None) => ctx.adopt(&buf)?,
            (false, Some(r)) => ctx.record_role(r, &buf)?,
            (false, None) => {}
        }
        start = end;
    }
    Ok(())
}

/// Finish a [`topo_txn`]: adopt its ids, retire the cells it retired, tell the model tables.
///
/// In order:
/// 1. every created id (`summary.created` plus `model_created`) is adopted in ascending
///    `(kind, serial)` order, so [`Delta::created`](sm_op_api::Delta::created) lists exactly
///    the new cells and model ids;
/// 2. ids listed in `roles` are recorded under their role in [`Delta::outputs`](sm_op_api::Delta::outputs)
///    (in adoption order, which is ascending id order, not the order of the slices; an id may
///    appear in at most one role). A listed id that this transaction did not create must be
///    live (a surviving id, e.g. a moved volume); it is recorded with
///    [`ApplyCtx::record_role`]; created and surviving members are merged, so each role is
///    ascending overall;
/// 3. successors from the operation's split and merge lineage are recorded
///    ([`ApplyCtx::record_successors`]), skipping successors retired again in the same
///    transaction;
/// 4. `summary.retired` and `model_removed` are retired in ascending `(kind, serial)` order
///    (`on_retired` reactions of other layers run when the op body returns). A `model_removed`
///    id the entity table never adopted is skipped, as in [`model_txn`].
///
/// A role may not list an id that this same transaction retires (`summary.retired` or
/// `model_removed`): that is a [`LayerError::Txn`].
///
/// The model tables are re-keyed through the operation's lineage ([`Model::apply_lineage`])
/// before any id is adopted. The adoption and role checks run before anything is changed; a
/// failing `apply_lineage` (a decomposed volume was edited) leaves the tables unchanged. On any
/// `Err` the op should fail as a whole (the engine then discards the scratch state).
pub fn commit_topology(ctx: &mut ApplyCtx<'_>, txn: &TopoTxn, roles: &[(&str, &[EntityId])]) -> Result<(), OpError> {
    let mut ids: Vec<EntityId> = txn.summary.created.iter().chain(&txn.model_created).copied().collect();
    ids.sort_unstable();
    let mut gone: Vec<EntityId> = txn.summary.retired.iter().chain(&txn.model_removed).copied().collect();
    gone.sort_unstable();
    gone.dedup();
    check_adoption(ctx.state(), &ids, &gone, roles)?;
    let lineage = {
        let layer = ctx.layer_mut::<ModelLayer>()?;
        if !layer.pending {
            return Err(LayerError::Txn("commit_topology without a pending topo_txn".into()).into());
        }
        let lineage = layer.topo.lineage().cut_outcome(txn.summary.op).lineage;
        // `apply_lineage` is transactional: on error the model is unchanged.
        Arc::make_mut(&mut layer.model).apply_lineage(&lineage, (*layer.topo).as_view()).map_err(LayerError::from)?;
        layer.pending = false;
        lineage
    };
    adopt_all(ctx, &ids, roles)?;
    for row in &lineage {
        let live: Vec<EntityId> = row.new.iter().copied().filter(|n| txn.summary.retired.binary_search(n).is_err()).collect();
        if !live.is_empty() {
            ctx.record_successors(row.old, &live)?;
        }
    }
    for id in gone {
        // Model records the entity table never adopted are skipped (as in `model_txn`); cells
        // the topology store retired must be live.
        if txn.model_removed.binary_search(&id).is_ok() && txn.summary.retired.binary_search(&id).is_err() && !ctx.state().contains(id) {
            continue;
        }
        ctx.retire(id)?;
    }
    Ok(())
}

/// A model-only transaction (coloring, groups, blocks, side sets): edits the model tables with
/// read access to the topology. No topology operation is opened and `ops_run` is unchanged.
///
/// Every id `f` mints in the model tables is adopted in ascending `(kind, serial)` order;
/// `roles(&result, &new_ids)` names the roles (an id in at most one role, recorded in
/// adoption order). Atomic: on `Err` from `f`, or from an invalid role list or adoption
/// mismatch, the model tables are restored and nothing is adopted.
///
/// Records `f` removed (colors, groups, boundaries, ...) are retired in ascending
/// `(kind, serial)` order after the adoption, like [`commit_topology`] does for cells; an id that
/// `f` both minted and removed is adopted and retired again. Roles may name surviving live ids
/// (see [`commit_topology`]).
///
/// Copy-on-write cost: a model shared with another state is deep-cloned before `f` runs (a known
/// W3 item).
pub fn model_txn<R>(
    ctx: &mut ApplyCtx<'_>,
    f: impl FnOnce(&mut Model, &dyn TopologyView) -> Result<R, OpError>,
    roles: impl FnOnce(&R, &[EntityId]) -> Vec<(&'static str, Vec<EntityId>)>,
) -> Result<R, OpError> {
    model_txn_with(ctx, |layer| f(Arc::make_mut(&mut layer.model), (*layer.topo).as_view()), roles)
}

/// [`model_txn`] for edits that also write the layer's [`Overlay`]: `f` gets the model tables
/// and the overlay (created empty over the host on first use). This is how
/// `Model::split_realized` / `unsplit_realized` are called, so that the cell ids they persist
/// resolve in THE layer's overlay (ACR-V1, vtopo finding 3). Same adoption, roles and
/// atomicity as [`model_txn`], and the virtual ids `f` drops from the overlay (live before or
/// minted here, dead after) are retired like removed records; on `Err` the overlay is restored too (to "none" if it did not
/// exist). No topology operation is opened and the host is untouched. It always creates an
/// overlay if none exists, which moves the state hash even if `f` edits nothing: read-only
/// callers use `layer.topo()` instead.
pub fn model_overlay_txn<R>(
    ctx: &mut ApplyCtx<'_>,
    f: impl FnOnce(&mut Model, &mut Overlay) -> Result<R, OpError>,
    roles: impl FnOnce(&R, &[EntityId]) -> Vec<(&'static str, Vec<EntityId>)>,
) -> Result<R, OpError> {
    model_txn_with(ctx, |layer| layer.model_and_overlay_mut(f), roles)
}

fn model_txn_with<R>(
    ctx: &mut ApplyCtx<'_>,
    f: impl FnOnce(&mut ModelLayer) -> Result<R, OpError>,
    roles: impl FnOnce(&R, &[EntityId]) -> Vec<(&'static str, Vec<EntityId>)>,
) -> Result<R, OpError> {
    let (saved, saved_overlay, ran) = {
        let layer = ctx.layer_mut::<ModelLayer>()?;
        if layer.pending {
            return Err(pending_error());
        }
        let saved = Arc::clone(&layer.model);
        let saved_overlay = layer.overlay.clone();
        let ids_before = saved.ids().clone();
        let live_before = live_model_ids(&saved);
        let serial_before = layer.overlay.as_ref().map_or([1; 3], |o| o.next_serial());
        let virtual_before = layer.overlay.as_deref().map(live_virtual).unwrap_or_default();
        let ran = f(layer).map(|r| {
            let mut new_ids = minted(&ids_before, layer.model.ids());
            // Only model-table ids can be "removed" (virtual ids live in the overlay).
            let mut removed = removed_ids(&live_before, &new_ids, &layer.model);
            // Virtual ids the overlay minted (cut face, loop cells, halves) are adopted too, so
            // the entity table stays in step with the overlay counters.
            let serial_after = layer.overlay.as_ref().map_or(serial_before, |o| o.next_serial());
            let minted_virt = minted_virtual(serial_before, serial_after);
            // Virtual ids that were live (or minted here) and are gone from the overlay are
            // retired, so the entity table and the Delta agree with the overlay.
            let alive = |id: &EntityId| layer.overlay.as_deref().is_some_and(|o| o.is_alive(*id));
            removed.extend(virtual_before.iter().chain(&minted_virt).filter(|id| !alive(id)));
            removed.sort_unstable();
            removed.dedup();
            new_ids.extend(minted_virt);
            new_ids.sort_unstable();
            (r, new_ids, removed)
        });
        if ran.is_err() {
            layer.model = Arc::clone(&saved);
            layer.overlay = saved_overlay.clone();
        }
        (saved, saved_overlay, ran)
    };
    let (r, new_ids, removed) = ran?;
    let role_list = roles(&r, &new_ids);
    let role_refs: Vec<(&str, &[EntityId])> = role_list.iter().map(|(n, v)| (*n, v.as_slice())).collect();
    let adopted =
        check_adoption(ctx.state(), &new_ids, &removed, &role_refs).and_then(|()| adopt_all(ctx, &new_ids, &role_refs)).and_then(|()| {
            for &id in &removed {
                // Ids the entity table never adopted are skipped (same policy as `commit_topology`).
                if ctx.state().contains(id) {
                    ctx.retire(id)?;
                }
            }
            Ok(())
        });
    match adopted {
        Ok(()) => Ok(r),
        Err(e) => {
            let layer = ctx.layer_mut::<ModelLayer>()?;
            layer.model = saved;
            layer.overlay = saved_overlay;
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_core::{Point3, Vector3};
    use sm_geom_api::{CurveDef, Frame, Interval, Line, Plane as GPlane, SurfaceDef};
    use sm_topo_api::fixtures::with_op;
    use sm_topo_api::{CoedgeSpec, CurveCarrier, Sense, SurfaceCarrier, TopologyEdit};
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;
    use std::sync::atomic::{AtomicUsize, Ordering};

    thread_local! {
        // Const-init, no destructor: reading it inside the allocator never allocates.
        static COUNTING: Cell<bool> = const { Cell::new(false) };
    }
    static ALLOCS: AtomicUsize = AtomicUsize::new(0);

    /// Counts the allocations of the measuring thread only, while `COUNTING` is set.
    struct Counting;

    fn note() {
        if COUNTING.try_with(Cell::get).unwrap_or(false) {
            ALLOCS.fetch_add(1, Ordering::SeqCst);
        }
    }

    // SAFETY: every method forwards to `System` unchanged; the counter is side data only.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            note();
            // SAFETY: same layout contract as the caller's.
            unsafe { System.alloc(l) }
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            // SAFETY: `p` came from this allocator with layout `l`.
            unsafe { System.dealloc(p, l) }
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
            note();
            // SAFETY: `p` came from this allocator with layout `l`.
            unsafe { System.realloc(p, l, n) }
        }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            note();
            // SAFETY: same layout contract as the caller's.
            unsafe { System.alloc_zeroed(l) }
        }
    }

    #[global_allocator]
    static GLOBAL: Counting = Counting;

    /// Two coplanar unit squares sharing the edge `e12`; with `second` false only the first face
    /// is made (all edges and the surface exist either way, so handles and ids are the same).
    /// Returns the complex and the edges `[e01, e12]`.
    fn strip(second: bool) -> (CellComplex, [EntityId; 2]) {
        let mut t = CellComplex::new();
        let edges = with_op(&mut t, OpId(1), |t| {
            let pt = |x: f64, y: f64| Point3::new(x, y, 0.0);
            let p = [pt(0.0, 0.0), pt(1.0, 0.0), pt(1.0, 1.0), pt(0.0, 1.0), pt(2.0, 0.0), pt(2.0, 1.0)];
            let v: Vec<EntityId> = p.iter().map(|q| t.make_vertex(*q).unwrap()).collect();
            let edge = |t: &mut dyn TopologyEdit, a: usize, b: usize| {
                let d = p[b] - p[a];
                let curve = t.shapes_mut().unwrap().add_curve(CurveDef::Line(Line::new(p[a], d).unwrap())).unwrap();
                t.make_edge(v[a], v[b], Some(CurveCarrier { curve, range: Interval::new(0.0, d.norm()), sense: Sense::Forward })).unwrap()
            };
            let (e01, e12, e23, e30) = (edge(t, 0, 1), edge(t, 1, 2), edge(t, 2, 3), edge(t, 3, 0));
            let (e14, e45, e52) = (edge(t, 1, 4), edge(t, 4, 5), edge(t, 5, 2));
            let c = |e: EntityId, fwd: bool| CoedgeSpec { edge: e, sense: if fwd { Sense::Forward } else { Sense::Reversed } };
            let plane = SurfaceDef::Plane(GPlane { frame: Frame::from_z(pt(0.0, 0.0), Vector3::new(0.0, 0.0, 1.0)).unwrap() });
            let surf = t.shapes_mut().unwrap().add_surface(plane).unwrap();
            let sc = Some(SurfaceCarrier { surface: surf, sense: Sense::Forward });
            t.make_face(&[&[c(e01, true), c(e12, true), c(e23, true), c(e30, true)]], sc).unwrap();
            if second {
                t.make_face(&[&[c(e14, true), c(e45, true), c(e52, true), c(e12, false)]], sc).unwrap();
            }
            Ok([e01, e12])
        })
        .unwrap();
        (t, edges)
    }

    fn layer(t: CellComplex) -> ModelLayer {
        ModelLayer::from_parts(Arc::new(t) as Arc<dyn TopoHost>, Arc::new(Model::new()))
    }

    /// The coboundary clause: an edge whose own row (flags, carrier, boundary) is the same on both
    /// sides, but which gained a face, is a changed row; an edge whose coboundary is the same is not.
    #[test]
    fn a_cell_whose_coboundary_differs_is_a_changed_row() {
        let (before, [e01, e12]) = strip(false);
        let (after, _) = strip(true);
        let (before, after) = (layer(before), layer(after));
        let Some(RowChanges::Rows { ids, global }) = LayerType::changes(&after, &before) else { panic!("rows expected") };
        assert!(ids.contains(&e12), "the shared edge gained a neighbour: {ids:?}");
        assert!(!ids.contains(&e01), "an edge with the same coboundary is no row: {ids:?}");
        assert!(!global);
        // The other direction reports the same cells.
        let Some(RowChanges::Rows { ids: back, .. }) = LayerType::changes(&before, &after) else { panic!("rows expected") };
        assert_eq!(ids, back);
    }

    /// Overlays that differ by pointer but not by content are the same; a different content is "cannot tell".
    #[test]
    fn overlays_equal_in_content_are_no_change() {
        let (t, _) = strip(true);
        let mut a = layer(t);
        let faces: Vec<EntityId> = a.topo().cells(Dim::Face).to_vec();
        a.overlay_mut(|ov| ov.composite_faces(&faces)).unwrap();
        let mut b = a.clone();
        // Rebuild b's overlay from its data: equal content, another allocation.
        let ov = Overlay::from_data(a.topo_host().clone() as Arc<dyn TopologyView>, a.overlay().unwrap().data()).unwrap();
        b.clear_overlay();
        b.set_overlay(ov).unwrap();
        assert!(!Arc::ptr_eq(a.overlay().unwrap(), b.overlay().unwrap()));
        assert!(matches!(LayerType::changes(&b, &a), Some(RowChanges::Rows { ids, global: false }) if ids.is_empty()));
        // One side without an overlay cannot tell.
        let mut c = a.clone();
        c.clear_overlay();
        assert!(LayerType::changes(&c, &a).is_none());
    }

    /// Comparing two equal overlays that are not pointer-equal clones no op vector: the compare
    /// reads the ops as slices and the serials through `next_serial`. The measured region makes
    /// no allocation at all (the id set stays empty, the model and topology are shared).
    #[test]
    fn comparing_equal_overlays_allocates_nothing() {
        let (t, _) = strip(true);
        let mut a = layer(t);
        let faces: Vec<EntityId> = a.topo().cells(Dim::Face).to_vec();
        a.overlay_mut(|ov| ov.composite_faces(&faces)).unwrap();
        assert!(!a.overlay().unwrap().ops().is_empty());
        let mut b = a.clone();
        let ov = Overlay::from_data(a.topo_host().clone() as Arc<dyn TopologyView>, a.overlay().unwrap().data()).unwrap();
        b.clear_overlay();
        b.set_overlay(ov).unwrap();
        assert!(!Arc::ptr_eq(a.overlay().unwrap(), b.overlay().unwrap()));
        assert_eq!(a.overlay().unwrap().next_serial(), b.overlay().unwrap().next_serial());
        ALLOCS.store(0, Ordering::SeqCst);
        COUNTING.with(|c| c.set(true));
        let r = LayerType::changes(&b, &a);
        COUNTING.with(|c| c.set(false));
        assert!(matches!(r, Some(RowChanges::Rows { ids, global: false }) if ids.is_empty()));
        assert_eq!(ALLOCS.load(Ordering::SeqCst), 0, "the equal-overlay compare must not allocate");
    }
}
