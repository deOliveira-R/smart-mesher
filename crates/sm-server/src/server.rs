//! [`Server`]: the single-writer protocol endpoint over one [`Workspace`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use sm_cadio::InputRef;
use sm_engine::{ApplyOptions, EngineError, ProjectConfig, Workspace, WorkspaceBuilder};
use sm_lang::diag::render_all;
use sm_lang::{Event, Interpreter, Options, SourceMap};
use sm_op_api::{Meeting, OpInfoOwned, QueryInfoOwned, Rev};
use sm_protocol::{
    ApplyResult, CatalogResult, Endpoint, HashResult, PROTOCOL_VERSION, RecordCheck, RecordForks, Request, RpcError, ScriptInput,
    ScriptRecordResult, ScriptResult, ScriptView, SessionScriptResult, WriterContext, WriterReply,
};

use crate::error::{ServerError, SessionError};
use crate::host::{ExportParams, Gate, SessionHost, project_inputs, resolve_path, stage_bytes, status_result, to_json, write_query_file};
use crate::standard::with_opening;

/// Rebuilds the distribution (plugins and services) for `session.open`.
type Opener = Arc<dyn Fn() -> WorkspaceBuilder + Send + Sync>;

/// A single-writer protocol server over one workspace.
///
/// `call` takes `&mut self`, so requests run one at a time in arrival order; a project has
/// exactly one writer because it has exactly one [`Workspace`]. Transports (see
/// [`transport`](crate::transport)) only move text; every method is dispatched here.
pub struct Server {
    pub(crate) ws: Workspace,
    opener: Option<Opener>,
    /// Names of the writers that sent a request since this server started (two-writers design 6.1).
    pub(crate) writers: std::collections::BTreeSet<String>,
}

impl Server {
    /// A server over an in-memory workspace built from `builder`. `session.open` is not
    /// available (the builder is consumed); use [`from_factory`](Self::from_factory) for that.
    pub fn new(builder: WorkspaceBuilder) -> Result<Self, ServerError> {
        let ws = builder.memory()?;
        Ok(Self { ws, opener: None, writers: Default::default() })
    }

    /// A server over an in-memory workspace from `factory`, which `session.open` calls again to
    /// build the workspace of the opened project (same plugins, services, clock and author).
    pub fn from_factory(factory: impl Fn() -> WorkspaceBuilder + Send + Sync + 'static) -> Result<Self, ServerError> {
        let ws = factory().memory()?;
        Ok(Self { ws, opener: Some(Arc::new(factory)), writers: Default::default() })
    }

    /// A server over an existing workspace (for example one opened with `smesh -p dir`).
    pub fn from_workspace(ws: Workspace) -> Self {
        Self { ws, opener: None, writers: Default::default() }
    }

    /// A server over the project at `dir`, opened (and replayed strictly) with `builder`.
    ///
    /// The builder's own input store is bound to `<dir>/inputs/` while the engine installs its
    /// plugins, before the project replays, so the replay finds staged STEP files. The binding
    /// belongs to this builder alone: no other builder or server, on this or any thread, is
    /// affected. A builder not made by this crate has no store and gets none.
    pub fn open(builder: WorkspaceBuilder, dir: impl AsRef<Path>) -> Result<Self, ServerError> {
        let dir = dir.as_ref();
        Ok(Self::from_workspace(with_opening(dir, || builder.open(dir))?))
    }

    /// A server over a new project at `dir` (absent or empty directory) named `name`.
    pub fn create(builder: WorkspaceBuilder, dir: impl AsRef<Path>, name: &str) -> Result<Self, ServerError> {
        let ws = builder.create(dir, ProjectConfig::new(name))?;
        let _ = project_inputs(&ws);
        Ok(Self::from_workspace(ws))
    }

    /// Let `session.open` rebuild the distribution with `factory`.
    #[must_use]
    pub fn with_opener(mut self, factory: impl Fn() -> WorkspaceBuilder + Send + Sync + 'static) -> Self {
        self.opener = Some(Arc::new(factory));
        self
    }

    /// The workspace (read-only: all mutation goes through [`Endpoint::call`]).
    pub fn workspace(&self) -> &Workspace {
        &self.ws
    }

    /// Give the workspace back (to close it, for example).
    pub fn into_workspace(self) -> Workspace {
        self.ws
    }

    /// Stage `bytes` in the content-addressed input store (`<project>/inputs/` when a project is
    /// attached, memory otherwise) and return their `{sha256, bytes}`. Ops such as
    /// `model.import_step` record the sha256, never a path.
    pub fn stage_input(&self, bytes: &[u8]) -> Result<InputRef, ServerError> {
        stage_bytes(&self.ws, bytes)
    }

    fn host(&mut self) -> SessionHost<'_> {
        SessionHost::plain(&mut self.ws)
    }

    fn catalog(&self) -> Result<Value, RpcError> {
        let reg = self.ws.registry();
        let ops = reg.catalog().into_iter().collect::<Result<Vec<_>, _>>().map_err(internal)?;
        let queries = reg.query_catalog().into_iter().collect::<Result<Vec<_>, _>>().map_err(internal)?;
        let batch_schema = to_value(&reg.batch_schema().map_err(internal)?)?;
        let result = CatalogResult {
            protocol: PROTOCOL_VERSION,
            ops: ops.iter().map(OpInfoOwned::from).collect(),
            queries: queries.iter().map(QueryInfoOwned::from).collect(),
            batch_schema,
        };
        to_value(&result)
    }

    fn run_script(
        &mut self,
        text: &str,
        path: Option<&str>,
        includes: std::collections::BTreeMap<String, String>,
    ) -> Result<Value, RpcError> {
        run_script_on(&mut self.ws, text, path, includes, None).0
    }

    /// `script.record`: the timeline as command-language text ([`sm_lang::record_script`]), optionally replayed in a
    /// scratch session to check that the hashes agree.
    fn record_script(&self, forks: RecordForks, check: RecordCheck, verify: bool, raw: bool) -> Result<Value, SessionError> {
        let failed = |e: sm_lang::RecordError| SessionError::new("record-failed", e.to_string());
        let o = sm_lang::RecordOptions::default()
            .with_forks(match forks {
                RecordForks::Refs => sm_lang::Forks::Refs,
                _ => sm_lang::Forks::Head,
            })
            .with_check(match check {
                RecordCheck::None => sm_lang::Check::None,
                RecordCheck::Every => sm_lang::Check::Every,
                _ => sm_lang::Check::Tips,
            })
            .with_style(if raw { sm_lang::Style::Raw } else { sm_lang::Style::Readable });
        let (tl, head) = (self.ws.timeline(), self.ws.session().head());
        let rec = sm_lang::record_script(self.ws.registry(), tl, head, &o).map_err(failed)?;
        let verified = if verify {
            let report = sm_lang::verify_recording(self.ws.session().engine(), tl, head, &rec).map_err(failed)?;
            Some(report.all_equal() && report.clean)
        } else {
            None
        };
        let requires = rec
            .requires
            .iter()
            .map(|r| match r {
                sm_lang::Requirement::Input { sha256 } => format!("input sha256:{sha256}"),
                other => format!("{other:?}"),
            })
            .collect();
        let notes = rec.notes.iter().map(ToString::to_string).collect();
        let refs = rec.refs.iter().map(|(k, v)| (k.clone(), *v)).collect();
        to_json(&ScriptRecordResult::new(rec.text, rec.nodes as u64, rec.statements as u64, refs, requires, notes, verified))
    }

    fn open_project(&mut self, path: &str, create: bool) -> Result<Value, SessionError> {
        let Some(opener) = self.opener.clone() else {
            return Err(SessionError::new(
                "open-unsupported",
                "this server was built without a distribution factory, so it cannot open projects",
            ));
        };
        let dir = resolve_path(self.ws.root(), path)?;
        if let Some(root) = self.ws.root()
            && same_dir(root, &dir)
        {
            return to_json(&status_result(&self.ws));
        }
        if self.ws.root().is_some() {
            self.ws.save()?;
        } else if !self.ws.timeline().is_empty() {
            return Err(SessionError::new(
                "workspace-not-empty",
                format!(
                    "opening a project would discard the in-memory session ({} nodes); `session.save` it elsewhere first",
                    self.ws.timeline().len()
                ),
            ));
        }
        // Only a replay binds up front; a create binds afterwards via `project_inputs`.
        let new = match with_opening(&dir, || opener().open(&dir)) {
            Err(EngineError::NotAProject(_)) if create => {
                let name = dir.file_name().map_or_else(|| "project".to_owned(), |n| n.to_string_lossy().into_owned());
                opener().create(&dir, ProjectConfig::new(name))?
            }
            other => other?,
        };
        let _ = project_inputs(&new);
        self.ws = new;
        to_json(&status_result(&self.ws))
    }

    pub(crate) fn dispatch(&mut self, req: Request) -> Result<Value, SessionError> {
        match req {
            Request::Apply { op, params, version } => {
                let opts = ApplyOptions { version, ..ApplyOptions::default() };
                let r = self.ws.apply_json(&op, params, &opts)?;
                to_json(&ApplyResult::new(r.node, r.state, r.delta))
            }
            Request::Query { name, input, at } => {
                // An omitted input is `null` on the wire; queries take an object.
                let input = if input.is_null() { Value::Object(Default::default()) } else { input };
                let out = match at {
                    None => self.ws.query(&name, &input)?,
                    Some(rev) => self.ws.query_at(&rev, &name, &input)?,
                };
                write_query_file(self.ws.root(), &name, &input, &out)?;
                Ok(out)
            }
            Request::Log { from, limit } => to_json(&self.ws.log(from, limit)?),
            Request::Status => to_json(&status_result(&self.ws)),
            Request::Checkout { rev } => {
                self.ws.checkout(rev)?;
                to_json(&status_result(&self.ws))
            }
            Request::Branch { name, at } => {
                self.ws.fork(&name, at)?;
                to_json(&status_result(&self.ws))
            }
            Request::Adopt { branch, into } => {
                self.ws.adopt(&branch, &into)?;
                to_json(&status_result(&self.ws))
            }
            Request::Delete { name } => {
                self.ws.delete_branch(&name)?;
                to_json(&status_result(&self.ws))
            }
            Request::Undo => {
                // The step taken back may be another writer's: say whose it was.
                let taken = self.tip_step_of_another_writer();
                self.ws.undo()?;
                let mut v = to_json(&status_result(&self.ws))?;
                if let (Some(u), Some(m)) = (taken, v.as_object_mut()) {
                    m.insert("undid".into(), u);
                }
                Ok(v)
            }
            Request::Redo => {
                self.ws.redo()?;
                to_json(&status_result(&self.ws))
            }
            Request::Hash { at } => {
                let (state, layers) = self.host().hash_at(at.as_ref())?;
                to_json(&HashResult::new(state, layers))
            }
            Request::Export {
                path,
                format,
                mesh,
                provenance,
                inline,
                options,
                split_small_determinant,
                empty_patches,
                wedge_patches,
                split_warped_faces,
                source,
            } => {
                let r = self.host().export(&ExportParams {
                    path,
                    format,
                    mesh,
                    provenance,
                    inline,
                    options,
                    split_small_determinant,
                    empty_patches,
                    wedge_patches,
                    split_warped_faces,
                    source,
                })?;
                to_json(&r)
            }
            Request::ScriptRecord { forks, check, verify, raw } => self.record_script(forks, check, verify, raw),
            Request::Script { view, branch, check, verify } => script_export(&self.ws, view, branch, check, verify),
            Request::Save => {
                self.host().save()?;
                to_json(&status_result(&self.ws))
            }
            Request::Open { path, create } => self.open_project(&path, create),
            other => Err(SessionError::new("method-not-implemented", format!("`{}` is not implemented", other.method()))),
        }
    }
}

impl Endpoint for Server {
    fn call_as(&mut self, req: Request, writer: Option<&WriterContext>) -> (Result<Value, RpcError>, Option<WriterReply>) {
        match writer {
            None => (self.call(req), None),
            Some(ctx) => self.writer_call(req, ctx),
        }
    }

    fn call(&mut self, req: Request) -> Result<Value, RpcError> {
        match req {
            Request::Catalog => self.catalog(),
            Request::ScriptRun { text, path, includes } => self.run_script(&text, path.as_deref(), includes),
            other => self.dispatch(other).map_err(RpcError::from),
        }
    }
}

/// `session.script`: the session as a script that reproduces it from cold (`Workspace::export_script`).
/// Read-only: it only looks at the workspace.
fn script_export(
    ws: &sm_engine::Workspace,
    view: ScriptView,
    branch: Option<String>,
    check: RecordCheck,
    verify: bool,
) -> Result<Value, SessionError> {
    use sm_engine::{ScriptCheck, ScriptOptions};
    let o = ScriptOptions {
        view: match view {
            ScriptView::Journal => sm_engine::ScriptView::Journal,
            _ => sm_engine::ScriptView::Path,
        },
        branch,
        check: match check {
            RecordCheck::None => ScriptCheck::None,
            RecordCheck::Every => ScriptCheck::Every,
            _ => ScriptCheck::Tips,
        },
        verify,
    };
    let x = ws.export_script(&o)?;
    let inputs = x.inputs.into_iter().map(|i| ScriptInput::new(i.sha256, i.path)).collect();
    to_json(&SessionScriptResult::new(
        x.text,
        view.name().to_owned(),
        x.nodes as u64,
        x.statements as u64,
        x.refs,
        inputs,
        x.notes,
        x.complete,
        x.source.map(|s| s.name().to_owned()),
        x.verified,
    ))
}

fn internal(e: impl std::fmt::Display) -> RpcError {
    RpcError::internal(e.to_string())
}

fn to_value<T: serde::Serialize>(v: &T) -> Result<Value, RpcError> {
    serde_json::to_value(v).map_err(internal)
}

fn same_dir(a: &Path, b: &Path) -> bool {
    let canon = |p: &Path| -> PathBuf { p.canonicalize().unwrap_or_else(|_| p.to_owned()) };
    canon(a) == canon(b)
}

/// The JSON of one script event. Shape (owned by this crate): `event` is `op`, `batch`, `query`,
/// `timeline`, `session`, `print`, `help` or `other` (an event this server does not know); `at` is `file:line:col` of the statement.
fn event_json(e: &Event, map: &SourceMap) -> Value {
    let at = |span: sm_lang::Span| -> String {
        match map.get(span.file) {
            Some(src) => {
                let (l, c) = src.line_col(span.lo);
                format!("{}:{l}:{c}", src.name)
            }
            None => String::new(),
        }
    };
    match e {
        Event::Op { span, record, delta } => json!({
            "event": "op", "at": at(*span), "op": record.name, "version": record.version,
            "params": record.params, "delta": delta,
        }),
        Event::Batch { span, record, members, delta } => json!({
            "event": "batch", "at": at(*span), "op": record.name, "version": record.version,
            "params": record.params, "members": members, "delta": delta,
        }),
        Event::Query { span, name, params, result } => json!({
            "event": "query", "at": at(*span), "name": name, "params": params, "result": result,
        }),
        Event::Timeline { span, command, applied } => json!({
            "event": "timeline", "at": at(*span), "command": command.verb(), "applied": applied,
            "detail": timeline_detail(command),
        }),
        Event::Print { span, text } => json!({ "event": "print", "at": at(*span), "text": text }),
        Event::Help { span, text } => json!({ "event": "help", "at": at(*span), "text": text }),
        Event::Session { span, command, applied, result } => json!({
            "event": "session", "at": at(*span), "command": command.verb(), "applied": applied, "result": result,
        }),
        // Events added by newer sm-lang versions: map them explicitly when they appear (no
        // span accessor, so no position).
        _ => json!({ "event": "other", "at": "" }),
    }
}

fn timeline_detail(c: &sm_lang::TimelineCommand) -> Value {
    use sm_lang::TimelineCommand as T;
    match c {
        T::Branch { name, at } => json!({ "name": name, "at": at }),
        T::Checkout(rev) => json!({ "rev": rev as &Rev }),
        _ => Value::Null,
    }
}

/// Run `text` on `ws`. With a `gate` (a writer on a shared mesh) every statement is checked first,
/// and the first one the gate turns down stops the script: the [`Meeting`] comes back with the
/// (failed) result. Ops applied before a failing statement stay applied (one timeline node per
/// statement; a `batch { }` block is one `core.batch` node): rolling them back is the caller's.
pub(crate) fn run_script_on(
    ws: &mut sm_engine::Workspace,
    text: &str,
    path: Option<&str>,
    includes: std::collections::BTreeMap<String, String>,
    gate: Option<&mut dyn Gate>,
) -> (Result<Value, RpcError>, Option<Meeting>) {
    let name = path.unwrap_or("<script>");
    let mut host = SessionHost::new(ws).with_includes(includes);
    if let Some(g) = gate {
        host = host.with_gate(g);
    }
    let (events, diagnostics, rendered, output, failed) = {
        let mut interp = Interpreter::new(&mut host, Options::default());
        let report = interp.run_source(name, text);
        let map = interp.sources();
        let events: Vec<Value> = report.events.iter().map(|e| event_json(e, map)).collect();
        let output = report
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Print { text, .. } | Event::Help { text, .. } => Some(format!("{text}\n")),
                _ => None,
            })
            .collect::<String>();
        let rendered = render_all(&report.diagnostics, map);
        (
            events,
            report.diagnostics_json(map),
            rendered,
            output,
            report.diagnostics.iter().find(|d| d.is_error()).map(|d| (d.code.to_string(), d.message.clone(), d.refusal.clone())),
        )
    };
    let stopped = host.take_stopped();
    drop(host);
    let state = ws.state_hash();
    let result = ScriptResult::new(state, output, events, diagnostics);
    let out = match failed {
        None => to_value(&result),
        Some((code, message, refusal)) => {
            let mut data = match to_value(&result) {
                Ok(d) => d,
                Err(e) => return (Err(e), stopped),
            };
            data["rendered"] = Value::String(rendered);
            data["error_code"] = Value::String(code);
            if let Some(r) = refusal {
                data["refusal"] = Value::String(r);
            }
            Err(RpcError::application("script-error", message).with_data(data))
        }
    };
    (out, stopped)
}
