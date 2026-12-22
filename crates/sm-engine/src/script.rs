//! Script export (ruling F13): a session returns the script that produces its result from cold.
//!
//! Two views, selectable:
//!
//! * `path` (default): the lean script, the ops on the chain from the root to a branch tip, as
//!   [`sm_lang::record_script`] writes them. Undone and abandoned work is not in it.
//! * `journal`: the full process in order. Every op as applied, and `timeline.undo()`,
//!   `timeline.redo()`, `timeline.checkout(..)`, `timeline.branch(..)`, `timeline.reset(..)`,
//!   `timeline.delete_branch(..)` and `timeline.rename_branch(..)` as statements, so running it
//!   on a fresh project reproduces the timeline nodes, the refs and the tip. The steps come
//!   from the durable journal (`history = "process"`), else from the checkout's cache log. A
//!   step the language cannot say would be written as a comment and the export marked
//!   incomplete; every step of today's journals has a statement.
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
use sm_lang::{Interpreter, Options, ReplayHost, Style};
use sm_op_api::{Engine, Hash256, Head, OpRecord, Registry, Timeline, TimelineError};

use crate::error::{EngineError, Result};
use crate::journal::JournalEntry;
use crate::project::{History, Validity};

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
    pub validity: Validity,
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
    // Always written, `flat` too: a replay on a project set to `sound` must judge as the source did.
    header.push_str(&format!(
        "// project setting: validity \"{}\" (`smesh run` sets it in the project it runs on; mesh.validate without a criterion judges by it)\n",
        cx.validity.name()
    ));
    header.push_str("// replay on an empty project\n");
    Prelude { header, checks, inputs, statements }
}

/// What a script's header says about the validity setting (`// project setting: validity "sound"`), read from the
/// leading comment lines only; the first such line decides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeaderValidity {
    /// The header has no such line (a script written by hand).
    Absent,
    /// The line names this criterion.
    Named(Validity),
    /// The line names a value that is not a criterion (`"bogus"`, `"Sound"`): the text between the quotes.
    Unknown(String),
}

/// Read the validity line of a script's header. An export always names it (`flat` too). `smesh run` applies a named
/// setting for the run, so a replay judges as the source did; it leaves the project's setting as it is for the other
/// two cases, and says so for [`HeaderValidity::Unknown`].
///
/// The script language has no statement for a project setting (an op is not one, and the history setting is likewise
/// only a comment, `// history switched to ...`); the header line is the carrier.
pub fn header_validity(text: &str) -> HeaderValidity {
    const KEY: &str = "// project setting: validity \"";
    let value = text
        .lines()
        .map(str::trim_start)
        .take_while(|l| l.is_empty() || l.starts_with("//"))
        .find_map(|l| l.strip_prefix(KEY))
        .and_then(|rest| rest.split('"').next());
    match value {
        None => HeaderValidity::Absent,
        Some("flat") => HeaderValidity::Named(Validity::Flat),
        Some("sound") => HeaderValidity::Named(Validity::Sound),
        Some(other) => HeaderValidity::Unknown(other.to_owned()),
    }
}

/// The validity setting a script's header names; `None` when [`header_validity`] finds no line or an unknown value.
pub fn script_validity(text: &str) -> Option<Validity> {
    match header_validity(text) {
        HeaderValidity::Named(v) => Some(v),
        HeaderValidity::Absent | HeaderValidity::Unknown(_) => None,
    }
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
    /// The log was written by this checkout (cache or memory): every step must start where the
    /// steps before it ended. A durable log may come from other checkouts (a clone's HEAD is its
    /// own), so there a step that starts elsewhere gets the checkout it implies.
    strict: bool,
    /// Nodes the script addresses by hash: bound to a variable when the replay is on them, so
    /// the script does not carry hashes of nodes (which cover author and time).
    wanted: BTreeSet<Hash256>,
    vars: BTreeMap<Hash256, String>,
    /// Hashes a first pass had to write as literals.
    literal: BTreeSet<Hash256>,
    /// Strict mode with several writers (two-writers design section 4): the shared HEAD as the
    /// default writer last left it, while the model follows a named writer's steps.
    away: Option<Head>,
    /// A named writer made a step of this log.
    saw_writer: bool,
}

const IMPLIED: &str = "implied checkout: this step was recorded by a checkout that stood here";
const WRITER_STEP: &str = "implied checkout: another writer stood here and made this step";
const SHARED_BACK: &str = "back to the shared HEAD after another writer's steps";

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
        if let Some(p) = self.pos
            && self.wanted.contains(&p)
            && !self.vars.contains_key(&p)
        {
            let name = format!("jn{}", self.vars.len());
            self.line(&format!("let {name} = timeline.head().node"));
            self.vars.insert(p, name);
        }
    }

    /// How the script names node `h`: its variable when the replay was on it, else the literal
    /// hash (noted, so a second pass can bind it).
    fn node_ref(&mut self, h: Hash256) -> String {
        match self.vars.get(&h) {
            Some(v) => v.clone(),
            None => {
                self.literal.insert(h);
                format!("\"{}\"", h.to_hex())
            }
        }
    }

    /// Make the model stand at `head`, `pos`, writing the checkout that gets there when it does
    /// not already (a durable log recorded by another checkout).
    fn sync_to(&mut self, i: usize, e: &JournalEntry, head: Head, pos: Option<Hash256>) -> Result<()> {
        let why = if self.strict && e.writer.is_some() { WRITER_STEP } else { IMPLIED };
        if self.go_to(head, pos, why) { Ok(()) } else { Err(self.bad(i, e, "the branch it names is not where it started")) }
    }

    /// Write the checkout that makes the model stand at `head`, `pos`, after the comment `why`.
    /// `false` when a branch is not at `pos` (nothing is written then).
    fn go_to(&mut self, head: Head, pos: Option<Hash256>, why: &str) -> bool {
        if self.head == head && self.pos == pos {
            return true;
        }
        match &head {
            Head::Ref(r) if self.refs.get(r).copied() == pos && pos.is_some() => {
                self.comment(why);
                self.line(&format!("timeline.checkout({})", lit(r)));
            }
            Head::Ref(r) if !self.refs.contains_key(r) && pos.is_none() => self.comment(why),
            Head::Ref(_) => return false,
            Head::Detached(Some(h)) => {
                self.comment(why);
                let n = self.node_ref(*h);
                self.line(&format!("timeline.checkout(node: {n})"));
            }
            Head::Detached(None) => {
                self.comment(why);
                self.line("timeline.checkout(empty: true)");
            }
        }
        self.head = head;
        self.pos = pos;
        true
    }

    /// Where `head` stands now: a branch at its tip, a detached HEAD where it is.
    fn pos_of(&self, head: &Head) -> Option<Hash256> {
        match head {
            Head::Ref(r) => self.refs.get(r).copied(),
            Head::Detached(p) => *p,
        }
    }

    /// Before a step that continues from `e.from` on `e.ref_name` (or detached).
    fn arrive(&mut self, strict: bool, i: usize, e: &JournalEntry) -> Result<()> {
        if strict {
            return Ok(());
        }
        let head = match &e.ref_name {
            Some(r) => Head::Ref(r.clone()),
            None => Head::Detached(e.from),
        };
        self.sync_to(i, e, head, e.from)
    }

    /// Strict mode with several writers: a named writer's steps are followed from where each
    /// starts (each writer has its own HEAD); before the default writer's next step the model
    /// goes back to the shared HEAD, which moves with its branch. Returns whether this step is
    /// checked strictly.
    fn turn(&mut self, i: usize, e: &JournalEntry) -> Result<bool> {
        if !self.strict {
            return Ok(false);
        }
        if e.writer.is_some() {
            self.saw_writer = true;
            if self.away.is_none() {
                self.away = Some(self.head.clone());
            }
            return Ok(false);
        }
        if let Some(head) = self.away.take() {
            let pos = self.pos_of(&head);
            if !self.go_to(head, pos, SHARED_BACK) {
                return Err(self.bad(i, e, "the shared HEAD's branch is not where it was"));
            }
        }
        Ok(true)
    }

    fn step(&mut self, steps: &[JournalEntry], i: &mut usize) -> Result<()> {
        let e = &steps[*i];
        let strict = self.turn(*i, e)?;
        let reg = self.cx.engine.registry();
        match e.action.as_str() {
            "apply" => {
                let to = e.to.ok_or_else(|| self.bad(*i, e, "an apply names no node"))?;
                self.arrive(strict, *i, e)?;
                if e.from != self.pos {
                    return Err(self.bad(*i, e, "it starts from a different position than the steps before it ended at"));
                }
                let node = self.cx.tl.get(to).ok_or_else(|| self.bad(*i, e, "the node is not in the timeline"))?;
                let rec = current(reg, &node.body.op)?;
                let text = sm_lang::print_op(reg, &rec, Style::Readable).map_err(|er| script_err(er.at_node(to)))?;
                self.line(text.trim_end());
                self.nodes.push(to);
                self.pos = Some(to);
                match &self.head {
                    Head::Ref(r) => {
                        self.refs.insert(r.clone(), to);
                    }
                    Head::Detached(_) => self.head = Head::Detached(Some(to)),
                }
                self.landed();
            }
            "checkout" => {
                if strict && e.from != self.pos {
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
                        let n = self.node_ref(to);
                        self.line(&format!("timeline.checkout(node: {n})"));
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
                    if !strict && self.pos != Some(at) {
                        let head = Head::Detached(Some(at));
                        self.sync_to(*i, e, head, Some(at))?;
                    }
                    if e.from != self.pos || self.pos != Some(at) {
                        return Err(self.bad(*i, e, "it starts from a different position than the steps before it ended at"));
                    }
                    self.line(&format!("timeline.branch({q})"));
                    self.refs.insert(name.clone(), at);
                    self.head = Head::Ref(name);
                    return Ok(());
                }
                // `Workspace::fork`: the branch is created, then checked out (a failed fork deletes it
                // again, which reads as a create and a delete).
                let next = steps.get(*i + 1);
                match next {
                    Some(n) if n.action == "checkout" && n.ref_name.as_deref() == Some(name.as_str()) && n.to == Some(at) => {
                        if strict && n.from != self.pos {
                            return Err(self.bad(*i + 1, n, "it starts from a different position than the steps before it ended at"));
                        }
                        if self.pos == Some(at) && strict {
                            self.line(&format!("timeline.branch({q})"));
                        } else {
                            let r = self.node_ref(at);
                            self.line(&format!("timeline.branch({q}, at: {r})"));
                        }
                        self.refs.insert(name.clone(), at);
                        self.head = Head::Ref(name);
                        self.pos = Some(at);
                        self.landed();
                        *i += 1;
                    }
                    _ => {
                        // A branch created where it was, with HEAD left alone (`create_branch_at`).
                        let r = self.node_ref(at);
                        self.line(&format!("timeline.branch({q}, at: {r}, switch: false)"));
                        self.refs.insert(name, at);
                    }
                }
            }
            "undo" => {
                self.arrive(strict, *i, e)?;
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
                self.arrive(strict, *i, e)?;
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
                if self.refs.get(&name).copied() != e.from || e.from.is_none() {
                    return Err(self.bad(*i, e, "the branch is not where the reset says it was"));
                }
                if self.cx.tl.get(to).is_none() {
                    return Err(self.bad(*i, e, "the node is not in the timeline"));
                }
                let target = self.node_ref(to);
                self.line(&format!("timeline.reset({}, to: {target})", lit(&name)));
                let attached = self.head == Head::Ref(name.clone());
                self.refs.insert(name, to);
                if attached {
                    self.pos = Some(to);
                    self.landed();
                }
            }
            "delete-branch" => {
                let name = e.ref_name.clone().ok_or_else(|| self.bad(*i, e, "it names no branch"))?;
                if self.refs.get(&name).copied() != e.from || e.from.is_none() {
                    return Err(self.bad(*i, e, "the branch is not where the delete says it was"));
                }
                if self.head == Head::Ref(name.clone()) {
                    if strict {
                        return Err(self.bad(*i, e, "a delete of the branch HEAD is attached to"));
                    }
                    // A durable log written by several checkouts: the one that deleted it stood elsewhere.
                    self.sync_to(*i, e, Head::Detached(e.from), e.from)?;
                }
                self.line(&format!("timeline.delete_branch({})", lit(&name)));
                self.refs.remove(&name);
            }
            "rename-branch" => {
                // A rename is two entries: the old name goes (`from`), the new one appears (`to`).
                let old = e.ref_name.clone().ok_or_else(|| self.bad(*i, e, "it names no branch"))?;
                let (Some(h), None) = (e.from, e.to) else {
                    return Err(self.bad(*i, e, "a rename starts with the old name going away"));
                };
                let Some(next) = steps.get(*i + 1).filter(|n| n.action == "rename-branch" && n.from.is_none() && n.to == Some(h)) else {
                    return Err(self.bad(*i, e, "a rename is not followed by the new name appearing"));
                };
                let new = next.ref_name.clone().ok_or_else(|| self.bad(*i + 1, next, "it names no branch"))?;
                if self.refs.get(&old).copied() != Some(h) || self.refs.contains_key(&new) {
                    return Err(self.bad(*i, e, "the branch is not where the rename says it was, or the new name is taken"));
                }
                self.line(&format!("timeline.rename_branch({}, to: {})", lit(&old), lit(&new)));
                self.refs.remove(&old);
                self.refs.insert(new.clone(), h);
                if self.away.as_ref() == Some(&Head::Ref(old.clone())) {
                    self.away = Some(Head::Ref(new.clone()));
                }
                if self.head == Head::Ref(old) {
                    self.head = Head::Ref(new);
                }
                *i += 1;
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

fn walk<'a>(
    cx: &'a Source<'a>,
    o: &ScriptOptions,
    steps: &[JournalEntry],
    strict: bool,
    wanted: BTreeSet<Hash256>,
) -> (Walk<'a>, Option<EngineError>) {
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
        strict,
        wanted,
        vars: BTreeMap::new(),
        literal: BTreeSet::new(),
        away: None,
        saw_writer: false,
    };
    let mut i = 0;
    while i < steps.len() {
        if let Err(e) = w.step(steps, &mut i) {
            return (w, Some(e));
        }
        i += 1;
    }
    if w.saw_writer {
        // Several writers, each with its own HEAD: the script ends where the asker stands (the
        // shared HEAD, or a named writer's own inside its turn). A branch not at the asker's
        // position writes nothing and fails the end check.
        let _ = w.go_to(cx.head.clone(), cx.position, "where the session that exports stands");
    }
    (w, None)
}

pub(crate) fn export_journal(cx: &Source<'_>, o: &ScriptOptions, steps: &[JournalEntry], source: ProcessSource) -> Result<ScriptExport> {
    let strict = source != ProcessSource::Durable;
    let (mut w, mut outcome) = walk(cx, o, steps, strict, BTreeSet::new());
    if outcome.is_none() && !w.literal.is_empty() {
        // Nodes addressed by hash get a variable bound where the replay stands on them.
        (w, outcome) = walk(cx, o, steps, strict, w.literal.clone());
    }
    let mismatch = outcome.or_else(|| {
        // A durable log describes the project, not one checkout: HEAD is per checkout, so only
        // the refs must agree.
        let same = w.refs == *cx.tl.refs() && (!strict || (w.head == *cx.head && w.pos == cx.position));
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
    let verified = if o.verify { Some(verify_journal(cx, &w.body, &w.nodes, strict)?) } else { None };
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

/// Replay a journal body in a scratch session the way `smesh run` would (one author and time for
/// every node) and compare what a replay promises: the state after every op, every ref's tip
/// state, the node count, and, for a log of this checkout, HEAD and the position's state. Node
/// hashes are not compared: they cover author and time, which a replay chooses.
fn verify_journal(cx: &Source<'_>, body: &str, applied: &[Hash256], strict: bool) -> Result<bool> {
    let first = applied.first().and_then(|h| cx.tl.get(*h)).map(|n| (n.body.meta.author.clone(), n.body.meta.time.clone()));
    let (author, time) = first.unwrap_or_default();
    let mut host = ReplayHost::new(cx.engine.clone()).with_meta(author, time).tracking_states();
    let report = {
        let mut it = Interpreter::new(&mut host, Options::default());
        it.run_source("journal.smesh", body)
    };
    if let Some(d) = report.diagnostics.iter().find(|d| d.is_error()) {
        return Err(script_err(format!("replaying the journal failed: [{}] {}", d.code, d.message)));
    }
    let replay = host.replayed().timeline();
    let state_of = |t: &Timeline, h: Hash256| t.get(h).map(|n| n.check.state);
    let ops_equal = host.states().len() == applied.len() && host.states().iter().zip(applied).all(|(s, h)| state_of(cx.tl, *h) == Some(*s));
    let refs_equal = replay.refs().len() == cx.tl.refs().len()
        && cx.tl.refs().iter().all(|(name, tip)| {
            let want = state_of(cx.tl, *tip);
            want.is_some() && want == replay.refs().get(name).and_then(|h| state_of(replay, *h))
        });
    let here_equal = !strict
        || (match (host.replayed().head(), cx.head) {
            (Head::Ref(a), Head::Ref(b)) => a == b,
            (Head::Detached(a), Head::Detached(b)) => a.is_some() == b.is_some(),
            _ => false,
        } && cx.position.and_then(|p| state_of(cx.tl, p)) == host.replayed().position().and_then(|p| state_of(replay, p)));
    Ok(ops_equal && refs_equal && here_equal)
}
