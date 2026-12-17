//! The execution backend of the interpreter: where ops are applied, queries run and includes are loaded.

use serde_json::Value as Json;
use sm_core::{EntityId, EntityKind};
use sm_op_api::{Delta, Engine, Hash256, OpRecord, QuietControl, Registry, Rev, State};

use crate::entity::Relations;

/// A failure reported by the host: the contract's stable error code plus its message.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("[{code}] {message}")]
pub struct HostError {
    /// Stable kebab-case code (`ApplyError::code`, `RegistryError::code`, ...).
    pub code: String,
    /// Human message.
    pub message: String,
    /// The machine code of a coded op refusal (`area.snake_case`), when the failure is one. It
    /// is not part of the display text.
    pub refusal: Option<String>,
}

impl HostError {
    /// A failure without a refusal code.
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self { code: code.into(), message: message.into(), refusal: None }
    }

    /// Attach the machine code of a coded refusal.
    #[must_use]
    pub fn with_refusal(mut self, refusal: Option<&str>) -> Self {
        self.refusal = refusal.map(str::to_owned);
        self
    }
}

/// A timeline-control command (`timeline.branch(...)`, `timeline.checkout(...)`, `timeline.undo()`, `timeline.redo()`).
///
/// These are statements of the language but **not** registry ops: a fork or an undo is not itself a timeline node,
/// so it cannot be recorded as one. A host handles them outside [`Host::apply`] (a session maps them to
/// `Session::branch`, `checkout`, `undo`, `redo`). See `LANGUAGE.md` section 4.6.
///
/// The enum is `#[non_exhaustive]`: new verbs (`tag`, `log`, ...) may be added, so hosts need a wildcard arm.
/// The revision type is the contract's [`Rev`]; the interpreter parses a node hash before the host sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TimelineCommand {
    /// Create a branch and attach to it (fork), at the current position or at an earlier node.
    Branch {
        /// The new branch name.
        name: String,
        /// Fork at this node instead of the current position (`Workspace::fork(.., at)`).
        at: Option<Hash256>,
    },
    /// Move to a revision.
    Checkout(Rev),
    /// Step back one node.
    Undo,
    /// Step forward again after an undo.
    Redo,
    /// Create a branch at a node (default: the current position) and stay where you are
    /// (`timeline.branch(name, switch: false)`).
    Create {
        /// The new branch name.
        name: String,
        /// The node it points at instead of the current position.
        at: Option<Hash256>,
    },
    /// Move an existing branch to a node (`timeline.reset(name, to: node)`); the session follows when HEAD is on it.
    Reset {
        /// The branch to move.
        name: String,
        /// The node it moves to.
        to: Hash256,
    },
    /// Delete a branch other than the one HEAD is on (`timeline.delete_branch(name)`); its nodes stay.
    DeleteBranch(String),
    /// Rename a branch; HEAD follows (`timeline.rename_branch(name, to: new)`).
    RenameBranch {
        /// The current name.
        from: String,
        /// The new name.
        to: String,
    },
}

impl TimelineCommand {
    /// The statement verb: `branch`, `checkout`, `undo`, `redo`, `reset`, `delete_branch` or `rename_branch`.
    pub fn verb(&self) -> &'static str {
        match self {
            Self::Branch { .. } | Self::Create { .. } => "branch",
            Self::Reset { .. } => "reset",
            Self::DeleteBranch(_) => "delete_branch",
            Self::RenameBranch { .. } => "rename_branch",
            Self::Checkout(_) => "checkout",
            Self::Undo => "undo",
            Self::Redo => "redo",
        }
    }
}

/// A session command (`session.export(...)`, `session.save()`, ...): file output and session queries.
///
/// Like [`TimelineCommand`] these are statements, not registry ops. A host handles them in [`Host::session`].
/// Parsing is not implemented yet (W2 T9); this is the stable shape hosts code against.
/// The enum is `#[non_exhaustive]`, so hosts need a wildcard arm.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SessionCommand {
    /// Export a mesh to a file.
    Export {
        /// Destination path (relative paths are resolved by the host).
        path: String,
        /// A format name from [`Host::export_formats`] (for example `"smsh"`, `"vtu"`, `"exodus"`, `"openfoam"` (a case directory), `"cgns"`);
        /// the host infers it from the extension when absent.
        format: Option<String>,
        /// The mesh to export; the host picks one when absent.
        mesh: Option<EntityId>,
        /// Embed the timeline hash as provenance.
        provenance: bool,
        /// Per-format options (a JSON object, for example `{regions: {split: ["lattice"]}}`); the host's exporter validates them.
        options: Option<Json>,
    },
    /// Save the project.
    Save,
    /// Report the state hash.
    Hash,
    /// Report the session status.
    Status,
    /// Stage a file's bytes in the project's content-addressed input store; the value is `{sha256, bytes}`.
    Stage {
        /// Source file (relative paths are resolved by the host; the language does no I/O).
        path: String,
    },
}

impl SessionCommand {
    /// The statement verb: `export`, `save`, `hash`, `status` or `stage`.
    pub fn verb(&self) -> &'static str {
        match self {
            Self::Export { .. } => "export",
            Self::Save => "save",
            Self::Hash => "hash",
            Self::Status => "status",
            Self::Stage { .. } => "stage",
        }
    }
}

/// Where the timeline currently is, as `timeline.head()` reports it.
///
/// Both fields are optional because the language has no null: a detached head has no `branch`, the empty state has no `node`
/// (an absent field is simply missing from the script's object).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct TimelineHead {
    /// The attached branch, if any.
    pub branch: Option<String>,
    /// The current node as 64 lowercase hex characters, if any.
    pub node: Option<String>,
}

impl TimelineHead {
    /// A head at `node`, attached to `branch` when given.
    pub fn new(branch: Option<String>, node: Option<String>) -> Self {
        Self { branch, node }
    }
}

/// The export formats a host accepts unless it says otherwise (see [`Host::export_formats`]).
pub const DEFAULT_EXPORT_FORMATS: [&str; 4] = ["smsh", "vtu", "exodus", "openfoam"];

/// What the interpreter needs from its environment.
///
/// Production hosts adapt a timeline `Session` (one node per applied record). The interpreter never
/// builds a `Meta` (author/time are not its business), so [`EngineHost`] applies through
/// `Engine::apply_record_canonical`, the documented replay path, and [`PlanHost`] applies nothing.
/// Only `verify_recording` builds one (`Meta::default()`), for its private replay session.
pub trait Host {
    /// The op/query registry.
    fn registry(&self) -> &Registry;
    /// The current state (entity lists resolve against it).
    fn state(&self) -> &State;
    /// Adjacency for `kind in X` filters, if the host has any.
    fn relations(&self) -> Option<&dyn Relations> {
        None
    }
    /// False for a host that does not execute (plan mode): op outputs are unknown and existence of explicit ids is not checked.
    fn executes(&self) -> bool {
        true
    }
    /// Apply one record (an op or a `core.batch`) and return its delta.
    fn apply(&mut self, rec: &OpRecord) -> Result<Delta, HostError>;
    /// Like [`apply`](Self::apply), and says which ids of the record are *literal*: written in the script,
    /// built from a string, arithmetic or a query, not taken from an earlier op's delta or outputs. A host
    /// that must tell the two apart (the two-writer check of the server) overrides this; the default ignores it.
    /// Ids in a batch member that come from `$i.role` are bound and are not listed.
    fn apply_checked(&mut self, rec: &OpRecord, literals: &[EntityId]) -> Result<Delta, HostError> {
        let _ = literals;
        self.apply(rec)
    }
    /// A literal id the script wrote is not live. A host that tells literal ids from bound ones may refuse it
    /// here (its error code and message are shown) when the id is ambiguous or was deleted by another writer, so the script conflicts instead of
    /// failing with `entity-not-found`. The default accepts: the interpreter then reports the missing entity.
    fn literal_not_live(&mut self, id: EntityId) -> Result<(), HostError> {
        let _ = id;
        Ok(())
    }
    /// Run a registered query.
    fn query(&mut self, name: &str, params: &Json) -> Result<Json, HostError>;
    /// Execute a timeline-control command. Hosts without a timeline keep the default, which reports `timeline-unsupported`.
    /// Never called when [`executes`](Self::executes) is false.
    fn timeline(&mut self, cmd: &TimelineCommand) -> Result<(), HostError> {
        Err(HostError::new("timeline-unsupported", format!("this host has no timeline: `timeline.{}` is unavailable", cmd.verb())))
    }
    /// Where the timeline is now (`timeline.head()`). Hosts without a timeline keep the default, which reports
    /// `timeline-unsupported`. Never called when [`executes`](Self::executes) is false.
    fn timeline_head(&mut self) -> Result<TimelineHead, HostError> {
        Err(HostError::new("timeline-unsupported", "this host has no timeline: `timeline.head` is unavailable"))
    }
    /// Execute a session command (`session.export`, `session.save`, ...) and return its result.
    /// Hosts without a session keep the default, which reports `session-unsupported`.
    /// Never called when [`executes`](Self::executes) is false.
    fn session(&mut self, cmd: &SessionCommand) -> Result<Json, HostError> {
        Err(HostError::new("session-unsupported", format!("this host has no session: `session.{}` is unavailable", cmd.verb())))
    }
    /// The format names `session.export(format: ...)` accepts, in the order help and completion list them.
    /// The default is the four formats the language shipped with, so a host that adds a format (`step`, `msh4`, `h5m`)
    /// overrides this and needs no change in this crate.
    fn export_formats(&self) -> Vec<String> {
        DEFAULT_EXPORT_FORMATS.iter().map(|s| (*s).to_owned()).collect()
    }
    /// Text of an included file. The language performs no I/O itself.
    fn load(&mut self, path: &str) -> Result<String, String> {
        Err(format!("this host cannot load {path:?}: includes are not available"))
    }
}

type Loader<'a> = Box<dyn Fn(&str) -> Result<String, String> + 'a>;

/// A plain `Engine` + `State` host: applies records with `Engine::apply_record_canonical` and logs the canonical stored forms.
pub struct EngineHost<'a> {
    engine: &'a Engine,
    state: State,
    relations: Option<Box<dyn Relations + 'a>>,
    loader: Option<Loader<'a>>,
    applied: Vec<OpRecord>,
}

impl<'a> EngineHost<'a> {
    /// Start from `state`.
    pub fn new(engine: &'a Engine, state: State) -> Self {
        Self { engine, state, relations: None, loader: None, applied: Vec::new() }
    }

    /// Provide adjacency for `kind in X`.
    #[must_use]
    pub fn with_relations(mut self, r: impl Relations + 'a) -> Self {
        self.relations = Some(Box::new(r));
        self
    }

    /// Provide include-file loading.
    #[must_use]
    pub fn with_loader(mut self, f: impl Fn(&str) -> Result<String, String> + 'a) -> Self {
        self.loader = Some(Box::new(f));
        self
    }

    /// The current state.
    pub fn current(&self) -> &State {
        &self.state
    }

    /// Take the final state.
    pub fn into_state(self) -> State {
        self.state
    }

    /// Every record applied so far, in order.
    pub fn applied(&self) -> &[OpRecord] {
        &self.applied
    }
}

impl Host for EngineHost<'_> {
    fn registry(&self) -> &Registry {
        self.engine.registry()
    }

    fn state(&self) -> &State {
        &self.state
    }

    fn relations(&self) -> Option<&dyn Relations> {
        self.relations.as_deref()
    }

    fn apply(&mut self, rec: &OpRecord) -> Result<Delta, HostError> {
        let q = QuietControl::new();
        match self.engine.apply_record_canonical(&mut self.state, rec, &q.control()) {
            Ok((d, canonical)) => {
                self.applied.push(canonical.unwrap_or_else(|| rec.clone()));
                Ok(d)
            }
            Err(e) => Err(HostError::new(e.code(), e.to_string()).with_refusal(e.refusal().map(|r| r.code.as_ref()))),
        }
    }

    fn query(&mut self, name: &str, params: &Json) -> Result<Json, HostError> {
        let q = QuietControl::new();
        self.engine
            .run_query(&self.state, name, params, &q.control())
            .map_err(|e| HostError::new(e.code(), e.to_string()).with_refusal(e.refusal().map(|r| r.code.as_ref())))
    }

    fn load(&mut self, path: &str) -> Result<String, String> {
        match &self.loader {
            Some(f) => f(path),
            None => Err(format!("no loader configured for include {path:?}")),
        }
    }
}

/// A host that applies nothing: scripts are parsed, resolved and schema-checked, op records are collected in the report,
/// and results that depend on execution stay unknown (`LANGUAGE.md` §4.3).
pub struct PlanHost<'a> {
    registry: &'a Registry,
    state: State,
    relations: Option<&'a dyn Relations>,
}

impl<'a> PlanHost<'a> {
    /// Plan against `state` (entity lists resolve against it).
    pub fn new(registry: &'a Registry, state: State) -> Self {
        Self { registry, state, relations: None }
    }

    /// Provide adjacency for `kind in X`.
    #[must_use]
    pub fn with_relations(mut self, r: &'a dyn Relations) -> Self {
        self.relations = Some(r);
        self
    }
}

impl Host for PlanHost<'_> {
    fn registry(&self) -> &Registry {
        self.registry
    }

    fn state(&self) -> &State {
        &self.state
    }

    fn relations(&self) -> Option<&dyn Relations> {
        self.relations
    }

    fn executes(&self) -> bool {
        false
    }

    fn apply(&mut self, _: &OpRecord) -> Result<Delta, HostError> {
        Err(HostError::new("plan-host", "a plan host does not apply records"))
    }

    fn query(&mut self, _: &str, _: &Json) -> Result<Json, HostError> {
        Err(HostError::new("plan-host", "a plan host does not run queries"))
    }
}

/// Adapts a registered query to [`Relations`]: input `{ "kind": "<Kind>", "within": ["<id>", ...] }`, output `["<id>", ...]`.
/// The production topology plugin is expected to register such a query (see `W1_REPORT.md`).
pub struct QueryRelations<'a> {
    engine: &'a Engine,
    query: String,
}

impl<'a> QueryRelations<'a> {
    /// Use the registered query `query` as the adjacency source.
    pub fn new(engine: &'a Engine, query: impl Into<String>) -> Self {
        Self { engine, query: query.into() }
    }
}

impl Relations for QueryRelations<'_> {
    fn related(&self, state: &State, target: EntityKind, within: &[EntityId]) -> Result<Vec<EntityId>, String> {
        let input = serde_json::json!({
            "kind": target.name(),
            "within": within.iter().map(|i| Json::String(i.to_string())).collect::<Vec<_>>(),
        });
        let q = QuietControl::new();
        let out = self.engine.run_query(state, &self.query, &input, &q.control()).map_err(|e| e.to_string())?;
        let arr = out.as_array().ok_or_else(|| format!("query `{}` must return an array of ids", self.query))?;
        arr.iter()
            .map(|v| {
                v.as_str()
                    .ok_or_else(|| "non-string id in query result".to_owned())
                    .and_then(|s| s.parse::<EntityId>().map_err(|e| e.to_string()))
            })
            .collect()
    }
}

#[cfg(test)]
mod session_stub_tests {
    use super::*;

    #[test]
    fn default_session_is_unsupported() {
        let reg = Registry::new();
        let mut h = PlanHost::new(&reg, State::default());
        let e = h.session(&SessionCommand::Hash).expect_err("unsupported");
        assert_eq!(e.code, "session-unsupported");
    }
}
