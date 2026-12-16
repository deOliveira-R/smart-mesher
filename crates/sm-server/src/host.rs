//! [`SessionHost`]: the command-language [`Host`] over a [`Workspace`], and the session
//! operations (export, save, status, timeline control) that both the language and the protocol
//! [`Server`](crate::Server) use, so each exists exactly once.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use sm_cadio::InputRef;
use sm_core::{EntityId, EntityKind};
use sm_engine::{ApplyOptions, Workspace};
use sm_fem::{ExportFormat as FemFormat, ExportRequest, FemError};
use sm_lang::{Host, HostError, QueryRelations, Relations, SessionCommand, TimelineCommand, TimelineHead};
use sm_layer_api::MeshLayer;
use sm_mesh_api::MeshEntityKind;
use sm_op_api::TypedOp;
use sm_op_api::{Delta, Engine, Hash256, Head, Meeting, OpRecord, Registry, Rev, State};
use sm_poly::{SweepDirectionTable, SweepOrder};
use sm_protocol::{ExportFormat, ExportNote, ExportResult, ExportSource, ExportedFile, StatusResult};

use crate::b64;
use crate::error::{ServerError, SessionError};
use crate::standard::InputsHandle;
use crate::{mesh_export, model_export};

/// Name of the adjacency query the language's `kind in X` filters call.
pub const RELATIONS_QUERY: &str = "topo.related";

/// Largest include file the host loads, in bytes.
const MAX_INCLUDE_BYTES: u64 = 16 << 20;

/// The export formats of `session.export`, in the order help lists them.
const EXPORT_FORMATS: [&str; 7] = ["smsh", "vtu", "exodus", "openfoam", "dagmc", "gmsh", "smrt"];

/// What `session.export` asks for, in protocol terms.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExportParams {
    /// Output path (see [`SessionHost::resolve_path`]); none means inline-only.
    pub path: Option<String>,
    /// Format; inferred from the path extension when absent.
    pub format: Option<ExportFormat>,
    /// Mesh to export; the only mesh when absent.
    pub mesh: Option<EntityId>,
    /// Embed the current timeline node as provenance.
    pub provenance: bool,
    /// Return the bytes base64-encoded in the result.
    pub inline: bool,
    /// Per-format options (an object); the exporter validates them.
    pub options: Option<Value>,
    /// OpenFOAM only: split cells that fail checkMesh's determinant check (on when `None`).
    pub split_small_determinant: Option<bool>,
    /// OpenFOAM only: face (side) sets written as `empty` patches.
    pub empty_patches: Vec<String>,
    /// OpenFOAM only: face (side) sets written as `wedge` patches.
    pub wedge_patches: Vec<String>,
    /// OpenFOAM only: split warped faces into planar triangles (off by default).
    pub split_warped_faces: bool,
    /// `Model`: facets from the B-rep, no volume mesh (DAGMC only; `mesh` must be absent).
    pub source: ExportSource,
}

/// Adjacency from the registered `topo.related` query, owning a handle to the engine so the host
/// needs no self-reference.
struct EngineRelations {
    engine: Engine,
}

impl Relations for EngineRelations {
    fn related(&self, state: &State, target: EntityKind, within: &[EntityId]) -> Result<Vec<EntityId>, String> {
        QueryRelations::new(&self.engine, RELATIONS_QUERY).related(state, target, within)
    }
}

/// A [`Host`] over `&mut Workspace`: one timeline node per applied record, timeline control on
/// the workspace, session commands (export, save, hash, status) and include loading.
///
/// * `apply` is [`Workspace::apply_json`]: params are re-encoded canonically, so a script, an
///   MCP call and an `apply` request that mean the same op make the same node.
/// * `timeline(Branch)` is [`Workspace::fork`] (creates the branch **and** attaches HEAD).
/// * `load` reads the include map first, then files below the project root (never outside it).
pub struct SessionHost<'w> {
    ws: &'w mut Workspace,
    relations: Option<EngineRelations>,
    includes: BTreeMap<String, String>,
    gate: Option<&'w mut dyn Gate>,
    stopped: Option<Meeting>,
}

/// What a script that runs for a writer on a shared mesh asks before each statement: the
/// two-writers check ([`Workspace::admit`]) and the writer's own undo and redo. The host stops
/// the script at the first statement the gate turns down and keeps the [`Meeting`].
pub(crate) trait Gate {
    /// Whether `rec` still means what the writer saw; `Some` is the conflict.
    /// `literals` are the ids of `rec` the interpreter did not take from an earlier result.
    fn admit(&mut self, ws: &mut Workspace, rec: &OpRecord, literals: &[EntityId]) -> Result<Option<Meeting>, SessionError>;
    /// A literal id of the script is not live: `Some` when it is ambiguous or was deleted since the writer looked, which is a conflict.
    fn literal_not_live(&mut self, _ws: &mut Workspace, _id: EntityId) -> Result<Option<Meeting>, SessionError> {
        Ok(None)
    }
    /// The writer's own undo.
    fn undo(&mut self, ws: &mut Workspace) -> Result<(), SessionError>;
    /// The writer's own redo.
    fn redo(&mut self, ws: &mut Workspace) -> Result<(), SessionError>;
}

/// Code of the host error that stops a script at a statement that conflicts.
pub(crate) const CONFLICT_CODE: &str = "conflict";

impl<'w> SessionHost<'w> {
    /// A host over `ws`. Adjacency is available when the registry has the `topo.related` query.
    pub fn new(ws: &'w mut Workspace) -> Self {
        let relations =
            ws.registry().query_names().contains(&RELATIONS_QUERY).then(|| EngineRelations { engine: ws.session().engine().clone() });
        Self { ws, relations, includes: BTreeMap::new(), gate: None, stopped: None }
    }

    /// A host for the session operations only (hash, export, save): no adjacency lookup, so no
    /// registry scan per request.
    pub(crate) fn plain(ws: &'w mut Workspace) -> Self {
        Self { ws, relations: None, includes: BTreeMap::new(), gate: None, stopped: None }
    }

    /// In-memory include files, by the name a script gives to `include`.
    #[must_use]
    pub fn with_includes(mut self, includes: BTreeMap<String, String>) -> Self {
        self.includes = includes;
        self
    }

    /// Check every statement with `gate` before it runs (a writer on a shared mesh).
    #[must_use]
    pub(crate) fn with_gate(mut self, gate: &'w mut dyn Gate) -> Self {
        self.gate = Some(gate);
        self
    }

    /// The conflict that stopped the script, if one did.
    pub(crate) fn take_stopped(&mut self) -> Option<Meeting> {
        self.stopped.take()
    }

    /// The workspace.
    pub fn workspace(&self) -> &Workspace {
        self.ws
    }

    /// Resolve a user path: absolute as is; relative against the project root when a project is
    /// attached, else against the process working directory.
    pub fn resolve_path(&self, path: &str) -> Result<PathBuf, SessionError> {
        resolve_path(self.ws.root(), path)
    }

    /// `timeline.status` as the protocol's [`StatusResult`].
    pub fn status_result(&self) -> StatusResult {
        status_result(self.ws)
    }

    /// Execute a timeline command on the workspace.
    pub fn timeline_command(&mut self, cmd: &TimelineCommand) -> Result<(), SessionError> {
        if let Some(g) = self.gate.as_deref_mut() {
            match cmd {
                TimelineCommand::Undo => return g.undo(self.ws),
                TimelineCommand::Redo => return g.redo(self.ws),
                _ => {}
            }
        }
        match cmd {
            TimelineCommand::Branch { name, at } => self.ws.fork(name, *at)?,
            TimelineCommand::Checkout(rev) => self.ws.checkout(rev.clone())?,
            TimelineCommand::Undo => self.ws.undo()?,
            TimelineCommand::Redo => self.ws.redo()?,
            TimelineCommand::Create { name, at } => self.ws.create_branch(name, *at)?,
            TimelineCommand::Reset { name, to } => self.ws.reset_branch(name, *to)?,
            TimelineCommand::DeleteBranch(name) => self.ws.delete_branch(name)?,
            TimelineCommand::RenameBranch { from, to } => self.ws.rename_branch(from, to)?,
            other => {
                return Err(SessionError::new(
                    "timeline-unsupported",
                    format!("`timeline.{}` is not supported by this server", other.verb()),
                ));
            }
        }
        Ok(())
    }

    /// Persist pending state (needs a project).
    pub fn save(&mut self) -> Result<(), SessionError> {
        Ok(self.ws.save()?)
    }

    /// The state hash at `at` (the current state when absent), with its per-layer hashes.
    pub fn hash_at(&mut self, at: Option<&Rev>) -> Result<(Hash256, BTreeMap<String, Hash256>), SessionError> {
        let state = match at {
            None => self.ws.state().clone(),
            Some(rev) => self.ws.state_at(rev)?,
        };
        Ok((state.hash(), state.layer_hashes()))
    }

    /// Export a mesh of the current state: build the bytes with [`sm_fem::export`], then write
    /// them atomically (temp file and rename) when a path is given.
    ///
    /// With no mesh named, [`sm_fem::export`] picks the only mesh; none is `no-mesh`, several is
    /// `ambiguous-mesh` (with `data.meshes`), a named id that is not in the state is
    /// `unknown-mesh`. Other failures carry [`FemError::code`]. An explicit `format` that
    /// disagrees with a `.smsh`/`.vtu` path extension, and `provenance` with a format that cannot
    /// record it (VTU), are `bad-request`. The bytes are a pure function of the state and the
    /// request.
    pub fn export(&mut self, p: &ExportParams) -> Result<ExportResult, SessionError> {
        let path = p.path.as_deref().map(|s| self.resolve_path(s)).transpose()?;
        if path.is_none() && !p.inline {
            return Err(SessionError::bad_request("export needs a `path`, or `inline: true`"));
        }
        let format = match (p.format, &path) {
            (Some(f), Some(path)) => {
                // An OpenFOAM path is a case directory: its name says nothing about the format, but a
                // single-file extension (`.vtu`, `.exo`, ...) is almost surely a mistake.
                // Fluent's `.msh` is the one extension shared with another format (Gmsh); an explicit
                // `fluent` on a `.msh` path is the only way to write it.
                if let Some(by_ext) = known_format_of(path)
                    && by_ext != f
                    && !(f == ExportFormat::Fluent && by_ext == ExportFormat::Gmsh)
                {
                    return Err(SessionError::bad_request(format!(
                        "format `{}` disagrees with the extension of {}",
                        format_name(f),
                        path.display()
                    )));
                }
                f
            }
            (Some(f), None) => f,
            (None, Some(path)) => format_of(path)?,
            (None, None) => return Err(SessionError::bad_request("inline export needs an explicit `format`")),
        };
        if awaiting_exporter(format) {
            return Err(not_implemented(format));
        }
        if p.source == ExportSource::Model {
            if format != ExportFormat::Dagmc {
                return Err(SessionError::new(
                    "unsupported-source",
                    format!("`source: model` is only available for `dagmc`, not `{}`", format_name(format)),
                ));
            }
            if p.mesh.is_some() {
                return Err(SessionError::bad_request("`mesh` does not apply to `source: model` (no volume mesh is used)"));
            }
        }
        let own = mesh_export::handles(format);
        let fem_format = match format {
            ExportFormat::Smsh => FemFormat::Smsh,
            ExportFormat::Vtu => FemFormat::Vtu,
            ExportFormat::Exodus => FemFormat::Exodus,
            ExportFormat::Openfoam => FemFormat::OpenFoam,
            // Written by `mesh_export`; the fem format only keeps the shared checks below simple.
            _ if own => FemFormat::Smsh,
            other => {
                return Err(SessionError::new("unsupported-format", format!("export format `{}` is not available", format_name(other))));
            }
        };
        let takes_select = matches!(format, ExportFormat::Smsh | ExportFormat::Vtu | ExportFormat::Exodus);
        if !own && !takes_select && !p.options.as_ref().is_none_or(Value::is_null) {
            return Err(SessionError::bad_request(format!("`{}` takes no `options`", format_name(format))));
        }
        let foam_only =
            p.split_small_determinant.is_some() || !p.empty_patches.is_empty() || !p.wedge_patches.is_empty() || p.split_warped_faces;
        if foam_only && format != ExportFormat::Openfoam {
            return Err(SessionError::bad_request(format!(
                "`split_small_determinant`, `split_warped_faces`, `empty_patches` and `wedge_patches` only apply to `openfoam`, not `{}`",
                format_name(format)
            )));
        }
        if let Some(n) = p.empty_patches.iter().find(|n| p.wedge_patches.contains(n)) {
            return Err(SessionError::bad_request(format!("set `{n}` is named in both `empty_patches` and `wedge_patches`")));
        }
        if p.provenance && format != ExportFormat::Smsh {
            return Err(SessionError::bad_request(format!(
                "`provenance` is only recorded in `smsh` exports, not `{}`",
                format_name(format)
            )));
        }
        if !own && fem_format.is_multi_file() && p.inline {
            return Err(SessionError::bad_request(format!(
                "`{}` writes several files and cannot be returned inline: pass a `path` (the case directory) without `inline`",
                format_name(format)
            )));
        }
        // `select`: the shape is checked before any state is read; the set names later, against
        // the lowered mesh. `overwrite: false` refuses to replace a file that is there.
        let select = match format {
            ExportFormat::Smsh => mesh_export::smsh_select(p.options.as_ref())?,
            ExportFormat::Vtu | ExportFormat::Exodus => mesh_export::select_only(format_name(format), p.options.as_ref())?,
            _ => None,
        };
        if let Some(path) = &path
            && !mesh_export::overwrite_option(p.options.as_ref())
            && path.exists()
        {
            return Err(SessionError::new("file-exists", format!("{} exists and `select.overwrite` is false", path.display())));
        }
        // A mesh with `mesh.sweep_order` tags carries the op's directions (`.smsh` 1.2).
        let found = if format == ExportFormat::Smsh && p.source != ExportSource::Model { self.sweep_table(p.mesh) } else { None };
        // `Some(None)`: sweep tags but no table found; exported without directions, with a note.
        let unknown = matches!(found, Some(None));
        let sweep = found.flatten();
        let state = self.ws.state();
        if p.source == ExportSource::Model {
            let w = model_export::write_dagmc(state, p.options.as_ref())?;
            return finish_file(path.as_deref(), format, &w.bytes, &w.notes, p.inline);
        }
        if format == ExportFormat::Smsh {
            // `smsh` takes one option, `regions` (checked here); no split is the plain export below.
            let split = mesh_export::smsh_split(p.options.as_ref())?;
            if !split.is_empty() {
                let prov = if p.provenance { provenance_of(self.ws.status().position) } else { None };
                let mut w = mesh_export::write_smsh_split(state, p.mesh, prov, &split, select.as_ref().map(|s| &s.select), sweep.as_ref())?;
                w.notes.extend(unknown.then(sweep_unknown_note));
                return finish_file(path.as_deref(), format, &w.bytes, &w.notes, p.inline);
            }
        }
        if let Some(t) = &sweep {
            let prov = if p.provenance { provenance_of(self.ws.status().position) } else { None };
            let w = mesh_export::write_smsh_sweep(state, p.mesh, prov, select.as_ref(), t)?;
            return finish_file(path.as_deref(), format, &w.bytes, &w.notes, p.inline);
        }
        if own {
            let mut w = mesh_export::write(state, format, p.mesh, p.options.as_ref())?;
            w.notes.extend(unknown.then(sweep_unknown_note));
            return finish_file(path.as_deref(), format, &w.bytes, &w.notes, p.inline);
        }
        let mut req = ExportRequest::new(fem_format);
        req.mesh = p.mesh;
        req.split_small_determinant = p.split_small_determinant.unwrap_or(true);
        req.empty_patches = p.empty_patches.clone();
        req.wedge_patches = p.wedge_patches.clone();
        req.split_warped_faces = p.split_warped_faces;
        req.select = select.map(|s| s.select);
        if p.provenance {
            req.provenance = provenance_of(self.ws.status().position);
        }
        if fem_format.is_multi_file() {
            let Some(dir) = &path else {
                return Err(SessionError::bad_request(format!("`{}` needs a `path` (the case directory)", format_name(format))));
            };
            let bundle = sm_fem::export_files(state, &req).map_err(|e| export_error(&e, state, p.mesh))?;
            let files: Vec<(&str, &[u8])> = bundle.files.iter().map(|f| (f.name.as_str(), f.bytes.as_slice())).collect();
            return Ok(write_dir(dir, format, &files)?.with_notes(notes_of(&bundle.notes)));
        }
        let mut bytes = Vec::new();
        let report = sm_fem::export(state, &req, &mut bytes).map_err(|e| export_error(&e, state, p.mesh))?;
        let mut notes = notes_of(&report.notes);
        notes.extend(unknown.then(sweep_unknown_note));
        finish_file(path.as_deref(), format, &bytes, &notes, p.inline)
    }

    /// The sweep directions of the mesh to export, when it carries `sweep.level.<k>` tags: the
    /// table of the `mesh.sweep_order` node that made it (found through the `derived_from` chain
    /// of the mesh and the timeline path to the current node). `None` for a mesh without sweep
    /// tags (`None`: it exports as before); `Some(None)` for one with tags whose op is not found
    /// (an imported mesh, or no candidate that made this mesh).
    fn sweep_table(&mut self, named: Option<EntityId>) -> Option<Option<SweepDirectionTable>> {
        let state = self.ws.state();
        let entry = mesh_export::select(state, named).ok()?;
        let mesh = entry.mesh();
        let ks = mesh.tags().iter().filter(|t| t.target == MeshEntityKind::Cell && t.name.starts_with("sweep.level.")).count();
        if ks == 0 {
            return None;
        }
        let id = mesh.mesh_id();
        let layer = state.layer::<MeshLayer>()?;
        let mut chain = Vec::new();
        let mut cur = entry.derived_from;
        while let Some(s) = cur {
            if chain.contains(&s) {
                break;
            }
            chain.push(s);
            cur = layer.get(s).and_then(|e| e.derived_from);
        }
        let tl = self.ws.timeline();
        let Some(path) = self.ws.status().position.and_then(|p| tl.path_to_root(p).ok()) else { return Some(None) };
        // (chain distance, newest first): the nearest source wins, then the latest call on it.
        let mut cands: Vec<(usize, usize, Hash256, SweepOrder)> = Vec::new();
        for (depth, h) in path.iter().enumerate() {
            let Some(node) = tl.get(*h) else { return Some(None) };
            let op = &node.body.op;
            if op.name != SweepOrder::NAME {
                continue;
            }
            let Ok(so) = serde_json::from_value::<SweepOrder>(op.params.clone()) else { continue };
            let Some(dist) = chain.iter().position(|c| *c == so.mesh) else { continue };
            if so.direction_table().is_ok_and(|t| t.directions.len() == ks) {
                cands.push((dist, usize::MAX - depth, *h, so));
            }
        }
        cands.sort_by_key(|c| (c.0, c.1));
        // Each candidate must have made its own target: `id` at distance 0, else the chain mesh one
        // step nearer (a later sweep on a parent, or one that did not make it, is rejected).
        let steps: Vec<(Hash256, Option<Hash256>, EntityId, SweepOrder)> = cands
            .into_iter()
            .map(|(dist, _, h, so)| {
                let target = if dist == 0 { id } else { chain[dist - 1] };
                (h, tl.get(h).and_then(|n| n.body.parent), target, so)
            })
            .collect();
        for (h, parent, target, so) in steps {
            let made = self.ws.state_at(&Rev::Node(h)).ok().is_some_and(|s| has_mesh(&s, target));
            let before = match parent {
                Some(p) => self.ws.state_at(&Rev::Node(p)).ok().is_some_and(|s| has_mesh(&s, target)),
                None => false,
            };
            if made && !before {
                return Some(so.direction_table().ok());
            }
        }
        Some(None)
    }

    fn session_value(&mut self, cmd: &SessionCommand) -> Result<Value, SessionError> {
        match cmd {
            SessionCommand::Export { path, format, mesh, provenance, options } => {
                let format = format.as_deref().map(parse_format).transpose()?;
                let r = self.export(&ExportParams {
                    path: Some(path.clone()),
                    format,
                    mesh: *mesh,
                    provenance: *provenance,
                    options: options.clone(),
                    inline: false,
                    ..ExportParams::default()
                })?;
                to_json(&r)
            }
            SessionCommand::Save => {
                // Inside a script run for a writer on a shared mesh the save waits for the end of
                // the request: a rollback must find nothing on disk.
                if self.gate.is_none() {
                    self.save()?;
                }
                Ok(strip_nulls(to_json(&self.status_result())?))
            }
            SessionCommand::Hash => Ok(Value::String(self.ws.state_hash().to_hex())),
            SessionCommand::Status => Ok(strip_nulls(to_json(&self.status_result())?)),
            SessionCommand::Stage { path } => {
                let full = self.resolve_path(path)?;
                let bytes = std::fs::read(&full).map_err(|e| SessionError::new("io", format!("reading {}: {e}", full.display())))?;
                let r = stage_bytes(self.ws, &bytes).map_err(|e| SessionError::new("input-store", e.to_string()))?;
                to_json(&r)
            }
            other => Err(SessionError::new("session-unsupported", format!("`session.{}` is not supported by this server", other.verb()))),
        }
    }

    fn load_include(&self, path: &str) -> Result<String, String> {
        if let Some(text) = self.includes.get(path) {
            return Ok(text.clone());
        }
        let Some(root) = self.ws.root() else {
            return Err(format!("include {path:?} is not in the request and there is no project to read it from"));
        };
        let rel = Path::new(path);
        if rel.is_absolute() || rel.components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
            return Err(format!("include {path:?} must be a relative path below the project root"));
        }
        let root = root.canonicalize().map_err(|e| format!("project root: {e}"))?;
        let full = root.join(rel).canonicalize().map_err(|e| format!("include {path:?}: {e}"))?;
        if !full.starts_with(&root) {
            return Err(format!("include {path:?} resolves outside the project root"));
        }
        let meta = std::fs::metadata(&full).map_err(|e| format!("include {path:?}: {e}"))?;
        if !meta.is_file() || meta.len() > MAX_INCLUDE_BYTES {
            return Err(format!("include {path:?} is not a regular file of at most {MAX_INCLUDE_BYTES} bytes"));
        }
        std::fs::read_to_string(&full).map_err(|e| format!("include {path:?}: {e}"))
    }
}

impl SessionHost<'_> {
    /// Ask the gate (if any) about `rec`; a conflict stops the script.
    fn admit(&mut self, rec: &OpRecord, literals: &[EntityId]) -> Result<(), HostError> {
        let Some(g) = self.gate.as_deref_mut() else { return Ok(()) };
        match g.admit(self.ws, rec, literals)? {
            None => Ok(()),
            Some(m) => {
                self.stopped = Some(m);
                Err(HostError::new(CONFLICT_CODE, "the mesh changed since you last saw it and this statement uses what changed"))
            }
        }
    }
}

impl Host for SessionHost<'_> {
    fn registry(&self) -> &Registry {
        self.ws.registry()
    }

    fn state(&self) -> &State {
        self.ws.state()
    }

    fn relations(&self) -> Option<&dyn Relations> {
        self.relations.as_ref().map(|r| r as &dyn Relations)
    }

    fn apply(&mut self, rec: &OpRecord) -> Result<Delta, HostError> {
        self.apply_checked(rec, &[])
    }

    fn apply_checked(&mut self, rec: &OpRecord, literals: &[EntityId]) -> Result<Delta, HostError> {
        self.admit(rec, literals)?;
        let opts = ApplyOptions { version: Some(rec.version), ..ApplyOptions::default() };
        match self.ws.apply_json(&rec.name, rec.params.clone(), &opts) {
            Ok(report) => Ok(report.delta),
            Err(e) => Err(SessionError::from(e).into()),
        }
    }

    fn literal_not_live(&mut self, id: EntityId) -> Result<(), HostError> {
        let Some(g) = self.gate.as_deref_mut() else { return Ok(()) };
        match g.literal_not_live(self.ws, id)? {
            None => Ok(()),
            Some(m) => {
                self.stopped = Some(m);
                Err(HostError::new(CONFLICT_CODE, "the mesh changed since you last saw it and this statement uses what changed"))
            }
        }
    }

    fn query(&mut self, name: &str, params: &Value) -> Result<Value, HostError> {
        // A query's result can steer the rest of the script: it uses everything.
        if self.gate.is_some() {
            let probe =
                OpRecord::new("script.query", 0, serde_json::json!({ "name": name })).map_err(|e| SessionError::internal(e.to_string()))?;
            self.admit(&probe, &[])?;
        }
        let out = self.ws.query(name, params).map_err(SessionError::from)?;
        write_query_file(self.ws.root(), name, params, &out)?;
        Ok(out)
    }

    fn export_formats(&self) -> Vec<String> {
        EXPORT_FORMATS.iter().map(|s| (*s).to_owned()).collect()
    }

    fn timeline(&mut self, cmd: &TimelineCommand) -> Result<(), HostError> {
        self.timeline_command(cmd).map_err(Into::into)
    }

    fn timeline_head(&mut self) -> Result<TimelineHead, HostError> {
        let st = self.ws.status();
        let branch = match st.head {
            Head::Ref(name) => Some(name),
            _ => None,
        };
        Ok(TimelineHead::new(branch, st.position.map(|h| h.to_hex())))
    }

    fn session(&mut self, cmd: &SessionCommand) -> Result<Value, HostError> {
        self.session_value(cmd).map_err(Into::into)
    }

    fn load(&mut self, path: &str) -> Result<String, String> {
        self.load_include(path)
    }
}

/// `model.export {path}`: the query library ignores `path`, so the host writes the returned STEP
/// bytes there (atomically, outside history, like `session.export`). Any other query, or one
/// without a `path`, is left alone.
pub(crate) fn write_query_file(root: Option<&Path>, name: &str, input: &Value, out: &Value) -> Result<(), SessionError> {
    if name != "model.export" {
        return Ok(());
    }
    let Some(path) = input.get("path").and_then(Value::as_str) else {
        return Ok(());
    };
    let path = resolve_path(root, path)?;
    let bytes = out
        .get("step")
        .and_then(Value::as_str)
        .and_then(b64::decode)
        .ok_or_else(|| SessionError::internal("`model.export` returned no STEP bytes"))?;
    write_atomic(&path, &bytes)
}

/// The protocol's status of `ws`.
pub(crate) fn status_result(ws: &Workspace) -> StatusResult {
    let st = ws.status();
    StatusResult::new(st.head, st.state)
        .with_position(st.position, st.depth)
        .with_branches(st.nodes, st.branches)
        .with_redo(st.redo)
        .with_dirty(st.dirty)
        .with_project(st.project)
}

pub(crate) fn resolve_path(root: Option<&Path>, path: &str) -> Result<PathBuf, SessionError> {
    if path.is_empty() {
        return Err(SessionError::bad_request("empty path"));
    }
    let p = Path::new(path);
    if p.is_absolute() {
        return Ok(p.to_owned());
    }
    match root {
        Some(root) => Ok(root.join(p)),
        None => std::env::current_dir().map(|cwd| cwd.join(p)).map_err(|e| SessionError::new("io", format!("working directory: {e}"))),
    }
}

fn format_of(path: &Path) -> Result<ExportFormat, SessionError> {
    known_format_of(path).ok_or_else(|| {
        SessionError::bad_request(format!(
            "cannot infer the export format from {}: use `.smsh`, `.vtu`, `.exo`, `.e`, `.g`, `.exodus`, `.h5m`, `.msh` (Gmsh), `.smrt`, `.cgns` or `.inp`, or pass `format` (`openfoam` and `fluent` always need it)",
            path.display()
        ))
    })
}

fn parse_format(s: &str) -> Result<ExportFormat, SessionError> {
    ExportFormat::from_name(s).ok_or_else(|| {
        let names: Vec<&str> = ExportFormat::ALL.iter().map(|f| f.name()).collect();
        SessionError::bad_request(unknown_format_text(s, &names))
    })
}

/// The unknown-format message listing `names` (total: an empty list reads "no format").
fn unknown_format_text(s: &str, names: &[&str]) -> String {
    let q: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
    let expected = match q.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => "no format".to_string(),
    };
    format!("unknown export format `{s}` (expected {expected})")
}

/// The format a known extension names, case-insensitive (the table is
/// [`ExportFormat::from_extension`]); none for any other extension. `.msh` is Gmsh. OpenFOAM
/// (a directory) and Fluent are never inferred.
fn known_format_of(path: &Path) -> Option<ExportFormat> {
    path.extension().and_then(|e| e.to_str()).and_then(ExportFormat::from_extension)
}

fn format_name(f: ExportFormat) -> &'static str {
    f.name()
}

/// Whether `format` is one of the three that were once named in the protocol before their
/// exporters existed (`fluent`, `cgns`, `abaqus`) and has no exporter. All three are written now
/// (`mesh_export::handles`), so this is false for each; the refusal that remains is
/// `mesh_export::write`'s, for `smsh`, `vtu`, `exodus`, `openfoam`.
fn awaiting_exporter(f: ExportFormat) -> bool {
    matches!(f, ExportFormat::Fluent | ExportFormat::Cgns | ExportFormat::Abaqus) && !mesh_export::handles(f)
}

/// The refusal for a format that is in the protocol but has no exporter: code
/// `format-not-implemented`, never a fallback to another format.
fn not_implemented(f: ExportFormat) -> SessionError {
    SessionError::new("format-not-implemented", format!("export format `{}` is not implemented yet", format_name(f)))
}

/// The note of a `.smsh` export whose mesh has sweep tags but no found direction table.
fn sweep_unknown_note() -> ExportNote {
    ExportNote::warning(
        "export.sweep_directions_unknown",
        1,
        "the mesh has sweep tags but the mesh.sweep_order call that made it was not found: exported without directions",
    )
}

/// Whether `state` holds the mesh `id`.
fn has_mesh(state: &State, id: EntityId) -> bool {
    state.layer::<MeshLayer>().is_some_and(|l| l.get(id).is_some())
}

/// The provenance string of an export: the current node hash, none in the empty state.
fn provenance_of(position: Option<Hash256>) -> Option<String> {
    position.map(Hash256::to_hex)
}

/// A failed [`sm_fem::export`] as a session error, with [`FemError::code`] as the code. A state
/// without a `meshes` layer holds no mesh (`no-mesh`), or, when `named` asks for one,
/// does not hold that one (`unknown-mesh`); an ambiguous pick lists the meshes in `data.meshes`.
pub(crate) fn export_error(e: &FemError, state: &State, named: Option<EntityId>) -> SessionError {
    match e {
        FemError::NoMeshLayer if named.is_some() => SessionError::new("unknown-mesh", e.to_string()),
        FemError::NoMeshLayer => SessionError::new("no-mesh", e.to_string()),
        FemError::AmbiguousMesh(_) => {
            let meshes: Vec<String> =
                state.layer::<MeshLayer>().map(|l| l.meshes().map(|(id, _)| id.to_string()).collect()).unwrap_or_default();
            SessionError::new(e.code(), e.to_string()).with_data(serde_json::json!({ "meshes": meshes }))
        }
        other => SessionError::from(other),
    }
}

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A sibling temp path that no concurrent writer shares: `.<name>.<pid>.<counter>.part`.
fn unique_tmp(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?;
    let mut tmp = std::ffi::OsString::from(".");
    tmp.push(name);
    tmp.push(format!(".{}.{}.part", std::process::id(), TMP_COUNTER.fetch_add(1, Ordering::Relaxed)));
    Some(path.with_file_name(tmp))
}

/// Write `bytes` to `path` through a unique sibling temp file and a rename, so a reader never
/// sees a half-written export.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), SessionError> {
    let io = |what: &str, e: std::io::Error| SessionError::new("io", format!("{what} {}: {e}", path.display()));
    let Some(tmp) = unique_tmp(path) else {
        return Err(SessionError::bad_request(format!("{} has no file name", path.display())));
    };
    std::fs::write(&tmp, bytes).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io("writing", e)
    })?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io("renaming into", e)
    })
}

/// Write `bytes` atomically when there is a `path`, and describe the export (with the bytes
/// base64-encoded when `inline`).
fn finish_file(
    path: Option<&Path>,
    format: ExportFormat,
    bytes: &[u8],
    notes: &[ExportNote],
    inline: bool,
) -> Result<ExportResult, SessionError> {
    if let Some(path) = path {
        write_atomic(path, bytes)?;
    }
    let mut out = ExportResult::new(path.map(|p| p.to_string_lossy().into_owned()), format, bytes.len() as u64, Hash256::of(bytes))
        .with_notes(notes.to_vec());
    if inline {
        out = out.with_base64(b64::encode(bytes));
    }
    Ok(out)
}

fn notes_of(lines: &[String]) -> Vec<ExportNote> {
    lines.iter().map(|l| mesh_export::note_of(l)).collect()
}

/// Write the files of a multi-file export below `root` (each through a unique temp name and a
/// rename; parent directories are created) and describe them. `files` are `(relative name, bytes)`.
/// `sha256` of the result is the SHA-256 of the manifest lines `name\tsha256hex\n`, sorted by name.
fn write_dir(root: &Path, format: ExportFormat, files: &[(&str, &[u8])]) -> Result<ExportResult, SessionError> {
    let mut sorted: Vec<&(&str, &[u8])> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    let mut listing = Vec::with_capacity(sorted.len());
    let mut manifest = String::new();
    let mut total = 0u64;
    let mut tmps: Vec<(PathBuf, PathBuf)> = Vec::with_capacity(sorted.len());
    let cleanup = |tmps: &[(PathBuf, PathBuf)]| tmps.iter().for_each(|(t, _)| drop(std::fs::remove_file(t)));
    for (name, bytes) in sorted {
        let rel = Path::new(name);
        if rel.is_absolute() || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
            cleanup(&tmps);
            return Err(SessionError::internal(format!("export file name {name:?} is not a plain relative path")));
        }
        let full = root.join(rel);
        let mut step = || -> Result<(), SessionError> {
            let io = |what: &str, e: std::io::Error| SessionError::new("io", format!("{what} {}: {e}", full.display()));
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).map_err(|e| io("creating directory for", e))?;
            }
            let tmp = unique_tmp(&full).ok_or_else(|| SessionError::internal("export file without a name"))?;
            tmps.push((tmp.clone(), full.clone()));
            std::fs::write(&tmp, bytes).map_err(|e| io("writing", e))
        };
        if let Err(e) = step() {
            cleanup(&tmps);
            return Err(e);
        }
        let h = Hash256::of(bytes);
        manifest.push_str(&format!("{name}\t{}\n", h.to_hex()));
        total += bytes.len() as u64;
        listing.push(ExportedFile::new(*name, bytes.len() as u64, h));
    }
    for (i, (tmp, full)) in tmps.iter().enumerate() {
        if let Err(e) = std::fs::rename(tmp, full) {
            cleanup(&tmps[i..]);
            return Err(SessionError::new("io", format!("renaming into {}: {e}", full.display())));
        }
    }
    Ok(ExportResult::new(Some(root.to_string_lossy().into_owned()), format, total, Hash256::of(manifest.as_bytes())).with_files(listing))
}

/// The input-store handle of the workspace's distribution, bound to `<root>/inputs` when the
/// workspace has a project, unbound (memory) when it has none, so staged blobs only ever land
/// in the attached project.
pub(crate) fn project_inputs(ws: &Workspace) -> Option<&InputsHandle> {
    let handle = ws.session().engine().services().get::<InputsHandle>()?;
    if let Some(root) = ws.root() {
        let want = root.join("inputs");
        if handle.0.bound_dir().as_deref() != Some(want.as_path()) {
            handle.0.bind(root);
        }
    } else if handle.0.bound_dir().is_some() {
        handle.0.unbind();
    }
    Some(handle)
}

/// Stage `bytes` in the workspace's input store.
pub(crate) fn stage_bytes(ws: &Workspace, bytes: &[u8]) -> Result<InputRef, ServerError> {
    let handle = project_inputs(ws).ok_or_else(|| ServerError::Input("this distribution has no input store".into()))?;
    handle.0.stage(bytes).map_err(|e| ServerError::Input(e.to_string()))
}

/// `v` as JSON; a serialization failure is an `internal` error, never a null success.
pub(crate) fn to_json<T: serde::Serialize>(v: &T) -> Result<Value, SessionError> {
    serde_json::to_value(v).map_err(|e| SessionError::internal(e.to_string()))
}

/// The command language has no null: an absent field is simply missing.
fn strip_nulls(v: Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(m.into_iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k, strip_nulls(v))).collect()),
        Value::Array(a) => Value::Array(a.into_iter().map(strip_nulls).collect()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_protocol::RpcError;

    struct Unserializable;

    impl serde::Serialize for Unserializable {
        fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("boom"))
        }
    }

    #[test]
    fn no_format_awaits_an_exporter_and_the_unknown_format_text_lists_all() {
        for f in [ExportFormat::Fluent, ExportFormat::Cgns, ExportFormat::Abaqus] {
            assert!(!awaiting_exporter(f), "{f:?}");
        }
        assert_eq!(unknown_format_text("x", &[]), "unknown export format `x` (expected no format)");
        assert_eq!(unknown_format_text("x", &["a"]), "unknown export format `x` (expected `a`)");
        assert_eq!(unknown_format_text("x", &["a", "b"]), "unknown export format `x` (expected `a` or `b`)");
        let e = parse_format("nope").expect_err("unknown");
        assert!(
            e.message.ends_with("(expected `smsh`, `vtu`, `exodus`, `openfoam`, `dagmc`, `gmsh`, `smrt`, `fluent`, `cgns` or `abaqus`)"),
            "{}",
            e.message
        );
    }

    #[test]
    fn a_serialization_failure_is_an_internal_error_not_a_null_result() {
        let e = to_json(&Unserializable).expect_err("must fail");
        assert_eq!(e.code, "internal");
        let rpc = RpcError::from(e);
        assert_eq!(rpc.code, sm_protocol::INTERNAL_ERROR);
        assert_eq!(rpc.kind, "internal");
        assert!(rpc.message.contains("boom"), "{rpc}");
    }

    #[test]
    fn provenance_is_the_node_hash_and_absent_in_the_empty_state() {
        let h = Hash256::of(b"node");
        assert_eq!(provenance_of(Some(h)), Some(h.to_hex()));
        assert_eq!(provenance_of(None), None);
    }

    #[test]
    fn one_extension_table_case_insensitive() {
        use std::path::Path;
        for (name, f) in [
            ("a.cgns", ExportFormat::Cgns),
            ("a.CGNS", ExportFormat::Cgns),
            ("a.Msh", ExportFormat::Gmsh),
            ("a.INP", ExportFormat::Abaqus),
            ("a.E", ExportFormat::Exodus),
            ("a.h5m", ExportFormat::Dagmc),
        ] {
            assert_eq!(known_format_of(Path::new(name)), Some(f), "{name}");
        }
        assert_eq!(known_format_of(Path::new("a.cas")), None);
        for f in [ExportFormat::Smsh, ExportFormat::Openfoam, ExportFormat::Fluent, ExportFormat::Cgns, ExportFormat::Abaqus] {
            assert_eq!(parse_format(format_name(f)).expect("round trip"), f);
        }
        assert!(parse_format("nope").is_err());
    }
}
