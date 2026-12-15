//! Script export (ruling F13): a session returns the script that produces its result from cold.
//!
//! Two views, selectable:
//!
//! * `path` (default): the lean script, the ops on the chain from the root to a branch tip, as
//!   [`sm_lang::record_script`] writes them. Undone and abandoned work is not in it.
//! * `journal`: the full process in order. Every op as applied, and `timeline.undo()`,
//!   `timeline.redo()`, `timeline.checkout(..)` and `timeline.branch(..)` as statements, so
//!   running it on a fresh project reproduces the timeline nodes, the refs and the tip. The
//!   steps come from the durable journal (`history = "process"`), else from the checkout's
//!   cache log. A step the language cannot say (`reset`, deleting or renaming a branch) is
//!   written as a comment and the export is marked incomplete.
//!
//! Staged inputs are named by relative path and content hash: before the first op the script
//! stages `inputs/<sha256>.stp` and asserts the hash, so a missing file is an `io` error and a
//! changed one fails the assert, never a different result.
//!
//! Node hashes cover author, time and message, so the journal's nodes reproduce when the replay
//! uses the same `--author` and `--fixed-time`; the header says which values the source used.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value as Json;
use sm_lang::host::{Host, HostError, SessionCommand, TimelineCommand, TimelineHead};
use sm_lang::{Interpreter, Options, Style};
use sm_op_api::{Engine, Hash256, Head, Meta, OpRecord, QuietControl, Registry, Rev, Session, State, Timeline, TimelineError};

use crate::error::{EngineError, Result};
use crate::journal::JournalEntry;
use crate::project::History;

/// Which script [`Workspace::export_script`](crate::Workspace::export_script) returns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScriptView {
    /// The lean chain of ops from the root to the tip.
    #[default]
    Path,
    /// The full process in order.
    Journal,
}

/// Where the hash checks go in an exported script.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScriptCheck {
    /// None.
    None,
    /// At the end (the `path` view: at the tip).
    #[default]
    Tips,
    /// After every step that lands on a node.
    Every,
}

/// What [`Workspace::export_script`](crate::Workspace::export_script) does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptOptions {
    /// Which script (default `path`).
    pub view: ScriptView,
    /// The branch whose tip ends the `path` view (default: HEAD).
    pub branch: Option<String>,
    /// Where the hash checks go (default `tips`).
    pub check: ScriptCheck,
    /// Replay the text in a scratch session and compare the states.
    pub verify: bool,
}

/// A staged input a script needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptInput {
    /// Lowercase hex SHA-256 of the file.
    pub sha256: String,
    /// Path relative to the project root, when the source project holds the file.
    pub path: Option<String>,
}

/// Where a journal came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessSource {
    /// The project's durable journal (`history = "process"`).
    Durable,
    /// This checkout's `.cache/reflog.jsonl`.
    Cache,
    /// The in-memory log of a session with no project.
    Memory,
}

impl ProcessSource {
    /// `durable`, `cache` or `memory`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Durable => "durable",
            Self::Cache => "cache",
            Self::Memory => "memory",
        }
    }
}

/// An exported script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptExport {
    /// The script text, as `smesh run` accepts it.
    pub text: String,
    /// The view it is.
    pub view: ScriptView,
    /// Timeline nodes the script creates.
    pub nodes: usize,
    /// Top-level statements in `text`.
    pub statements: usize,
    /// The source refs and their tips.
    pub refs: BTreeMap<String, Hash256>,
    /// Staged inputs the script needs.
    pub inputs: Vec<ScriptInput>,
    /// Things the text could not carry or had to approximate.
    pub notes: Vec<String>,
    /// False when a step could not be written (see the module docs).
    pub complete: bool,
    /// Where the process came from (`journal` view).
    pub source: Option<ProcessSource>,
    /// Whether a scratch replay agreed (only when asked).
    pub verified: Option<bool>,
}

/// What the export reads from the workspace.
pub(crate) struct Source<'a> {
    pub engine: &'a Engine,
    pub tl: &'a Timeline,
    pub head: &'a Head,
    pub position: Option<Hash256>,
    pub root: Option<&'a Path>,
    pub history: History,
}

fn script_err(e: impl std::fmt::Display) -> EngineError {
    EngineError::Script(e.to_string())
}

fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Every `sha256` a record's params name (a staged input is `{ "sha256": "<hex>" }` anywhere).
fn scan_inputs(j: &Json, out: &mut BTreeSet<String>) {
    match j {
        Json::Object(m) => {
            if let Some(Json::String(s)) = m.get("sha256")
                && is_sha256(s)
            {
                out.insert(s.clone());
            }
            m.values().for_each(|v| scan_inputs(v, out));
        }
        Json::Array(a) => a.iter().for_each(|v| scan_inputs(v, out)),
        _ => {}
    }
}

/// A record at the registry's current op version.
fn current(reg: &Registry, rec: &OpRecord) -> Result<OpRecord> {
    if reg.op_version(&rec.name)? == rec.version {
        return Ok(rec.clone());
    }
    let op = reg.decode(rec).map_err(script_err)?;
    OpRecord::of(op.as_ref()).map_err(script_err)
}

fn lit(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_owned())
}

fn assert_line(h: Hash256) -> String {
    format!("assert session.hash() == \"{}\"\n", h.to_hex())
}

/// The header lines and the input checks (`prelude`), the inputs, and the statements the checks
/// add.
struct Prelude {
    header: String,
    checks: String,
    inputs: Vec<ScriptInput>,
    statements: usize,
}

fn prelude(cx: &Source<'_>, what: &str, nodes: &[Hash256]) -> Prelude {
    let mut shas = BTreeSet::new();
    let mut metas: BTreeSet<(String, String)> = BTreeSet::new();
    let mut custom_message = false;
    for h in nodes {
        if let Some(n) = cx.tl.get(*h) {
            scan_inputs(&n.body.op.params, &mut shas);
            metas.insert((n.body.meta.author.clone(), n.body.meta.time.clone()));
            custom_message |= n.body.meta.message != n.body.op.name;
        }
    }
    let mut header = format!("// smart-mesh script, {what}\n");
    match metas.len() {
        0 => {}
        1 => {
            let (a, t) = metas.iter().next().cloned().unwrap_or_default();
            header.push_str(&format!(
                "// node meta: author \"{a}\", time \"{t}\": replay with --author and --fixed-time to reproduce node hashes\n"
            ));
        }
        n => header.push_str(&format!(
            "// node meta: {n} distinct author/time pairs: node hashes will differ in a replay, states and refs will not\n"
        )),
    }
    if custom_message {
        header
            .push_str("// node meta: some nodes carry a custom message the script cannot set: their node hashes will differ in a replay\n");
    }
    let mut inputs = Vec::new();
    let mut checks = String::new();
    let mut statements = 0;
    for (i, sha) in shas.iter().enumerate() {
        let rel = format!("inputs/{sha}.stp");
        let held = cx.root.is_some_and(|r| r.join(&rel).is_file());
        if held {
            header.push_str(&format!("// requires input sha256:{sha} at {rel} (copy it into the project before running)\n"));
            checks.push_str(&format!("let input{i} = session.stage(\"{rel}\")\nassert input{i}.sha256 == \"{sha}\"\n"));
            statements += 2;
            inputs.push(ScriptInput { sha256: sha.clone(), path: Some(rel) });
        } else {
            header.push_str(&format!("// requires input sha256:{sha} (the source project does not hold the file)\n"));
            inputs.push(ScriptInput { sha256: sha.clone(), path: None });
        }
    }
    header.push_str("// replay on an empty project\n");
    Prelude { header, checks, inputs, statements }
}

fn join(p: &Prelude, body: &str) -> String {
    let mut text = p.header.clone();
    if !p.checks.is_empty() || !body.is_empty() {
        text.push('\n');
    }
    text.push_str(&p.checks);
    text.push_str(body);
    text
}

// ------------------------------------------------------------------ path view

pub(crate) fn export_path(cx: &Source<'_>, o: &ScriptOptions) -> Result<ScriptExport> {
    let reg = cx.engine.registry();
    let (tip, head) = match &o.branch {
        Some(b) => {
            let tip = *cx.tl.refs().get(b).ok_or_else(|| TimelineError::UnknownRef(b.clone()))?;
            (Some(tip), Head::Ref(b.clone()))
        }
        None => {
            let tip = match cx.head {
                Head::Ref(r) => cx.tl.refs().get(r).copied(),
                Head::Detached(h) => *h,
            };
            (tip, cx.head.clone())
        }
    };
    let chain = match tip {
        Some(t) => cx.tl.path_to_root(t)?,
        None => Vec::new(),
    };
    let ro = sm_lang::RecordOptions::default()
        .with_forks(sm_lang::Forks::Head)
        .with_check(match o.check {
            ScriptCheck::None => sm_lang::Check::None,
            ScriptCheck::Tips => sm_lang::Check::Tips,
            ScriptCheck::Every => sm_lang::Check::Every,
        })
        .with_header(false);
    let rec = sm_lang::record_script(reg, cx.tl, &head, &ro).map_err(script_err)?;
    let verified = if o.verify {
        let r = sm_lang::verify_recording(cx.engine, cx.tl, &head, &rec).map_err(script_err)?;
        Some(r.all_equal() && r.clean)
    } else {
        None
    };
    let what = match (&o.branch, cx.head) {
        (Some(b), _) => format!("path view of branch {b}"),
        (None, Head::Ref(r)) => format!("path view of branch {r}"),
        (None, Head::Detached(_)) => "path view of a detached node".to_owned(),
    };
    let pre = prelude(cx, &what, &chain);
    let text = join(&pre, &rec.text);
    let limit = sm_lang::ParseLimits::default().max_source_bytes;
    if text.len() > limit {
        return Err(script_err(format!("the script is {} bytes, the parser accepts {limit}", text.len())));
    }
    Ok(ScriptExport {
        text,
        view: ScriptView::Path,
        nodes: rec.nodes,
        statements: rec.statements + pre.statements,
        refs: rec.refs,
        inputs: pre.inputs,
        notes: rec.notes.iter().map(ToString::to_string).collect(),
        complete: true,
        source: None,
        verified,
    })
}

// ------------------------------------------------------------------ journal view

/// Writes the journal while following the steps through a model of HEAD and the refs, so every
/// step is checked against where the process says it stood.
struct Walk<'a> {
    cx: &'a Source<'a>,
    refs: BTreeMap<String, Hash256>,
    head: Head,
    pos: Option<Hash256>,
    body: String,
    statements: usize,
    nodes: Vec<Hash256>,
    notes: Vec<String>,
    complete: bool,
    every: bool,
    renaming_head: bool,
}

impl<'a> Walk<'a> {
    fn bad(&self, i: usize, e: &JournalEntry, why: &str) -> EngineError {
        EngineError::JournalIncomplete(format!(
            "step {} ({} #{}): {why}; the recorded process does not lead to this project's state",
            i + 1,
            e.action,
            e.seq
        ))
    }

    fn line(&mut self, s: &str) {
        self.body.push_str(s);
        self.body.push('\n');
        self.statements += 1;
    }

    fn comment(&mut self, s: &str) {
        self.body.push_str("// ");
        self.body.push_str(s);
        self.body.push('\n');
    }

    fn landed(&mut self) {
        if self.every
            && let Some(h) = self.pos.and_then(|p| self.cx.tl.get(p)).map(|n| n.check.state)
        {
            self.body.push_str(&assert_line(h));
            self.statements += 1;
        }
    }

    fn unsupported(&mut self, e: &JournalEntry) {
        let what = format!(
            "{}{}{}",
            e.action,
            e.ref_name.as_ref().map_or(String::new(), |r| format!(" {r}")),
            match (e.from, e.to) {
                (Some(f), Some(t)) => format!(" {f} -> {t}"),
                (Some(f), None) => format!(" {f} -> -"),
                (None, Some(t)) => format!(" - -> {t}"),
                (None, None) => String::new(),
            }
        );
        self.comment(&format!("NOT REPRODUCED (the language has no statement for it): {what}"));
        self.notes.push(format!("step `{what}` has no script statement; the replay will differ here"));
        self.complete = false;
    }

    fn step(&mut self, steps: &[JournalEntry], i: &mut usize) -> Result<()> {
        let e = &steps[*i];
        let reg = self.cx.engine.registry();
        match e.action.as_str() {
            "apply" => {
                let to = e.to.ok_or_else(|| self.bad(*i, e, "an apply names no node"))?;
                if e.from != self.pos {
                    return Err(self.bad(*i, e, "it starts from a different position than the steps before it ended at"));
                }
                let node = self.cx.tl.get(to).ok_or_else(|| self.bad(*i, e, "the node is not in the timeline"))?;
                let rec = current(reg, &node.body.op)?;
                let text = sm_lang::print_op(reg, &rec, Style::Readable).map_err(|er| script_err(er.at_node(to)))?;
                self.line(text.trim_end());
                self.nodes.push(to);
                self.pos = Some(to);
                if let Head::Ref(r) = &self.head {
                    self.refs.insert(r.clone(), to);
                }
                self.landed();
            }
            "checkout" => {
                if e.from != self.pos {
                    return Err(self.bad(*i, e, "it starts from a different position than the steps before it ended at"));
                }
                match (&e.ref_name, e.to) {
                    (Some(r), Some(to)) => {
                        if self.refs.get(r) != Some(&to) {
                            return Err(self.bad(*i, e, "the branch is not at the node the checkout reports"));
                        }
                        self.line(&format!("timeline.checkout({})", lit(r)));
                        self.head = Head::Ref(r.clone());
                        self.pos = Some(to);
                    }
                    (None, Some(to)) => {
                        self.line(&format!("timeline.checkout(node: \"{}\")", to.to_hex()));
                        self.head = Head::Detached(Some(to));
                        self.pos = Some(to);
                    }
                    (None, None) => {
                        self.line("timeline.checkout(empty: true)");
                        self.head = Head::Detached(None);
                        self.pos = None;
                    }
                    (Some(_), None) => return Err(self.bad(*i, e, "a checkout of a branch names no node")),
                }
                self.landed();
            }
            "branch" => {
                let (Some(name), Some(at)) = (e.ref_name.clone(), e.to) else {
                    return Err(self.bad(*i, e, "a branch step names no branch or node"));
                };
                let q = lit(&name);
                if e.from.is_some() {
                    // `Session::branch`: a branch at the current position, HEAD attached to it.
                    if e.from != self.pos || self.pos != Some(at) {
                        return Err(self.bad(*i, e, "it starts from a different position than the steps before it ended at"));
                    }
                    self.line(&format!("timeline.branch({q})"));
                    self.refs.insert(name.clone(), at);
                    self.head = Head::Ref(name);
                    return Ok(());
                }
                // `Workspace::fork`: the branch is created, then checked out; a failed fork
                // deletes it again.
                let next = steps.get(*i + 1);
                match next {
                    Some(n) if n.action == "checkout" && n.ref_name.as_deref() == Some(name.as_str()) && n.to == Some(at) => {
                        if n.from != self.pos {
                            return Err(self.bad(*i + 1, n, "it starts from a different position than the steps before it ended at"));
                        }
                        if self.pos == Some(at) {
                            self.line(&format!("timeline.branch({q})"));
                        } else {
                            self.line(&format!("timeline.branch({q}, at: \"{}\")", at.to_hex()));
                        }
                        self.refs.insert(name.clone(), at);
                        self.head = Head::Ref(name);
                        self.pos = Some(at);
                        self.landed();
                        *i += 1;
                    }
                    Some(n) if n.action == "delete-branch" && n.ref_name.as_deref() == Some(name.as_str()) => {
                        self.notes.push(format!("a fork `{name}` that failed was created and deleted again; left out"));
                        *i += 1;
                    }
                    _ => {
                        self.unsupported(e);
                        self.refs.insert(name, at);
                    }
                }
            }
            "undo" => {
                let Head::Ref(r) = self.head.clone() else {
                    return Err(self.bad(*i, e, "an undo needs HEAD attached to a branch"));
                };
                let tip = self.pos.ok_or_else(|| self.bad(*i, e, "there is nothing to undo"))?;
                if e.from != Some(tip) {
                    return Err(self.bad(*i, e, "it starts from a different position than the steps before it ended at"));
                }
                let parent = self.cx.tl.get(tip).ok_or_else(|| self.bad(*i, e, "the node is not in the timeline"))?.body.parent;
                if e.to != parent {
                    return Err(self.bad(*i, e, "it does not move to the parent of the node"));
                }
                match parent {
                    Some(p) => {
                        self.refs.insert(r, p);
                    }
                    None => {
                        self.refs.remove(&r);
                    }
                }
                self.pos = parent;
                self.line("timeline.undo()");
                self.landed();
            }
            "redo" => {
                let Head::Ref(r) = self.head.clone() else {
                    return Err(self.bad(*i, e, "a redo needs HEAD attached to a branch"));
                };
                let to = e.to.ok_or_else(|| self.bad(*i, e, "a redo names no node"))?;
                if e.from != self.pos {
                    return Err(self.bad(*i, e, "it starts from a different position than the steps before it ended at"));
                }
                self.refs.insert(r, to);
                self.pos = Some(to);
                self.line("timeline.redo()");
                self.landed();
            }
            "reset" => {
                let (Some(name), Some(to)) = (e.ref_name.clone(), e.to) else {
                    return Err(self.bad(*i, e, "a reset names no branch or node"));
                };
                self.unsupported(e);
                if self.head == Head::Ref(name.clone()) {
                    self.pos = Some(to);
                }
                self.refs.insert(name, to);
            }
            "delete-branch" => {
                let name = e.ref_name.clone().ok_or_else(|| self.bad(*i, e, "it names no branch"))?;
                self.unsupported(e);
                self.refs.remove(&name);
            }
            "rename-branch" => {
                let name = e.ref_name.clone().ok_or_else(|| self.bad(*i, e, "it names no branch"))?;
                self.unsupported(e);
                match (e.from, e.to) {
                    (Some(_), None) => {
                        self.renaming_head = self.head == Head::Ref(name.clone());
                        self.refs.remove(&name);
                    }
                    (None, Some(h)) => {
                        self.refs.insert(name.clone(), h);
                        if std::mem::take(&mut self.renaming_head) {
                            self.head = Head::Ref(name);
                        }
                    }
                    _ => return Err(self.bad(*i, e, "a rename step has an unexpected shape")),
                }
            }
            "history" => {
                let v = e.value.clone().unwrap_or_default();
                self.comment(&format!("history switched to {v}"));
            }
            other => return Err(self.bad(*i, e, &format!("unknown step `{other}`"))),
        }
        Ok(())
    }
}

pub(crate) fn export_journal(cx: &Source<'_>, o: &ScriptOptions, steps: &[JournalEntry], source: ProcessSource) -> Result<ScriptExport> {
    let mut w = Walk {
        cx,
        refs: BTreeMap::new(),
        head: Head::Ref("main".to_owned()),
        pos: None,
        body: String::new(),
        statements: 0,
        nodes: Vec::new(),
        notes: Vec::new(),
        complete: true,
        every: o.check == ScriptCheck::Every,
        renaming_head: false,
    };
    let mut i = 0;
    let outcome = loop {
        if i >= steps.len() {
            break Ok(());
        }
        if let Err(e) = w.step(steps, &mut i) {
            break Err(e);
        }
        i += 1;
    };
    let mismatch = outcome.err().or_else(|| {
        let same = w.refs == *cx.tl.refs() && w.head == *cx.head && w.pos == cx.position;
        (!same).then(|| {
            EngineError::JournalIncomplete(format!(
                "the {} steps end at {} with {} branch(es), not at this project's position {} with {}",
                steps.len(),
                w.pos.map_or_else(|| "the empty state".to_owned(), |p| p.to_string()),
                w.refs.len(),
                cx.position.map_or_else(|| "the empty state".to_owned(), |p| p.to_string()),
                cx.tl.refs().len()
            ))
        })
    });
    if let Some(e) = mismatch {
        return Err(match (&e, cx.history) {
            (EngineError::JournalIncomplete(m), History::Path) => EngineError::ProcessNotRecorded(m.clone()),
            _ => e,
        });
    }
    if o.check == ScriptCheck::Tips
        && let Some(h) = w.pos.and_then(|p| cx.tl.get(p)).map(|n| n.check.state)
    {
        w.body.push_str(&assert_line(h));
        w.statements += 1;
    }
    let what = format!("journal view, {} step(s)", steps.len());
    let pre = prelude(cx, &what, &w.nodes);
    let text = join(&pre, &w.body);
    let limit = sm_lang::ParseLimits::default().max_source_bytes;
    if text.len() > limit {
        return Err(script_err(format!("the script is {} bytes, the parser accepts {limit}", text.len())));
    }
    let verified = if o.verify { Some(verify_journal(cx, &w.body, &w.nodes)?) } else { None };
    Ok(ScriptExport {
        text,
        view: ScriptView::Journal,
        nodes: w.nodes.len(),
        statements: w.statements + pre.statements,
        refs: cx.tl.refs().clone(),
        inputs: pre.inputs,
        notes: w.notes,
        complete: w.complete,
        source: Some(source),
        verified,
    })
}

// ------------------------------------------------------------------ verification

/// A fresh [`Session`] as a [`Host`]: where a journal is replayed to check it.
struct ReplayHost {
    session: Session,
    /// The metadata of the source nodes, in the order the journal applies them, so a replayed
    /// node is the source node itself (same parent, op and metadata give the same hash).
    metas: std::collections::VecDeque<Meta>,
}

fn tl_err(e: &TimelineError) -> HostError {
    HostError::new(e.code(), e.to_string()).with_refusal(e.refusal().map(|r| r.code.as_ref()))
}

impl Host for ReplayHost {
    fn registry(&self) -> &Registry {
        self.session.engine().registry()
    }

    fn state(&self) -> &State {
        self.session.state()
    }

    fn apply(&mut self, rec: &OpRecord) -> std::result::Result<sm_op_api::Delta, HostError> {
        let q = QuietControl::new();
        let meta = self.metas.pop_front().unwrap_or_default();
        self.session.apply_record(rec.clone(), meta, &q.control()).map(|(_, d)| d).map_err(|e| tl_err(&e))
    }

    fn query(&mut self, name: &str, params: &Json) -> std::result::Result<Json, HostError> {
        let q = QuietControl::new();
        self.session
            .engine()
            .run_query(self.session.state(), name, params, &q.control())
            .map_err(|e| HostError::new(e.code(), e.to_string()))
    }

    fn timeline(&mut self, cmd: &TimelineCommand) -> std::result::Result<(), HostError> {
        let q = QuietControl::new();
        let r = match cmd {
            TimelineCommand::Branch { name, at: None } => self.session.branch(name),
            TimelineCommand::Branch { name, at: Some(h) } => {
                self.session.create_branch_at(name, *h).and_then(|()| self.session.checkout(Rev::Ref(name.clone()), &q.control()))
            }
            TimelineCommand::Checkout(rev) => self.session.checkout(rev.clone(), &q.control()),
            TimelineCommand::Undo => self.session.undo(),
            TimelineCommand::Redo => self.session.redo(),
            other => return Err(HostError::new("timeline-unsupported", format!("`timeline.{}` is not supported here", other.verb()))),
        };
        r.map_err(|e| tl_err(&e))
    }

    fn timeline_head(&mut self) -> std::result::Result<TimelineHead, HostError> {
        let branch = match self.session.head() {
            Head::Ref(r) => Some(r.clone()),
            Head::Detached(_) => None,
        };
        Ok(TimelineHead::new(branch, self.session.position().map(|h| h.to_hex())))
    }

    fn session(&mut self, cmd: &SessionCommand) -> std::result::Result<Json, HostError> {
        match cmd {
            SessionCommand::Hash => Ok(Json::String(self.session.state().hash().to_hex())),
            _ => Err(HostError::new("session-unsupported", format!("`session.{}` is not supported by the replay host", cmd.verb()))),
        }
    }
}

/// Replay a journal body in a scratch session with the source nodes' metadata and compare what
/// the journal promises: every node the journal applies exists in the replay under the same
/// hash, every ref points at the same node, and HEAD and the position are the same.
fn verify_journal(cx: &Source<'_>, body: &str, applied: &[Hash256]) -> Result<bool> {
    let metas = applied.iter().filter_map(|h| cx.tl.get(*h)).map(|n| n.body.meta.clone()).collect();
    let mut host = ReplayHost { session: Session::new(cx.engine.clone()), metas };
    let report = {
        let mut it = Interpreter::new(&mut host, Options::default());
        it.run_source("journal.smesh", body)
    };
    if let Some(d) = report.diagnostics.iter().find(|d| d.is_error()) {
        return Err(script_err(format!("replaying the journal failed: [{}] {}", d.code, d.message)));
    }
    let replay = host.session.timeline();
    let nodes_equal = applied.iter().all(|h| replay.get(*h).is_some_and(|n| Some(n.check.state) == cx.tl.get(*h).map(|m| m.check.state)));
    let refs_equal = replay.refs() == cx.tl.refs();
    let head_equal = host.session.head() == cx.head;
    let state_equal = host.session.position() == cx.position;
    Ok(nodes_equal && refs_equal && head_equal && state_equal)
}
