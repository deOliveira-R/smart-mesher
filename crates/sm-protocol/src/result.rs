use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sm_op_api::{Delta, Hash256, Head, OpInfoOwned, QueryInfoOwned};

/// Result of `apply`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ApplyResult {
    /// The new timeline node.
    pub node: Hash256,
    /// State hash after the op.
    pub state: Hash256,
    /// What the op changed.
    pub delta: Delta,
}

impl ApplyResult {
    /// Build a result.
    pub fn new(node: Hash256, state: Hash256, delta: Delta) -> Self {
        Self { node, state, delta }
    }
}

/// Result of `script.record`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ScriptRecordResult {
    /// The recorded command-language text.
    pub text: String,
    /// Number of timeline nodes recorded.
    pub nodes: u64,
    /// Number of statements in `text`.
    pub statements: u64,
    /// Named refs (branches and tags) and the node hash each points at.
    pub refs: BTreeMap<String, Hash256>,
    /// Plugins and services the replaying server must provide.
    pub requires: Vec<String>,
    /// Things the text could not carry or had to approximate.
    pub notes: Vec<String>,
    /// Whether replaying `text` reproduced the hashes; present only when `verify` was asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified: Option<bool>,
}

impl ScriptRecordResult {
    /// Build a result.
    pub fn new(
        text: String,
        nodes: u64,
        statements: u64,
        refs: BTreeMap<String, Hash256>,
        requires: Vec<String>,
        notes: Vec<String>,
        verified: Option<bool>,
    ) -> Self {
        Self { text, nodes, statements, refs, requires, notes, verified }
    }
}

/// A staged input a script needs: its content hash and, when the source project holds the file,
/// its path relative to the project root.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ScriptInput {
    /// Lowercase hex SHA-256 of the file.
    pub sha256: String,
    /// Path relative to the project root (`inputs/<sha256>.stp`), absent when the source project
    /// does not hold the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

impl ScriptInput {
    /// Build an input reference.
    pub fn new(sha256: String, path: Option<String>) -> Self {
        Self { sha256, path }
    }
}

/// Result of `session.script`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SessionScriptResult {
    /// The script, as `smesh run` accepts it.
    pub text: String,
    /// The view the text is: `path` or `journal`.
    pub view: String,
    /// Timeline nodes the script creates.
    pub nodes: u64,
    /// Top-level statements in `text`.
    pub statements: u64,
    /// Named refs and the node each points at in the source.
    pub refs: BTreeMap<String, Hash256>,
    /// Staged inputs the script needs.
    pub inputs: Vec<ScriptInput>,
    /// Things the text could not carry or had to approximate.
    pub notes: Vec<String>,
    /// False when the text leaves out a step it cannot express (a journal with a `reset`).
    pub complete: bool,
    /// Where the process came from (`journal` view only): `durable` (the project's journal),
    /// `cache` (this checkout's log) or `memory`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Whether replaying `text` reproduced the states; present only when `verify` was asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified: Option<bool>,
}

impl SessionScriptResult {
    /// Build a result.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        text: String,
        view: String,
        nodes: u64,
        statements: u64,
        refs: BTreeMap<String, Hash256>,
        inputs: Vec<ScriptInput>,
        notes: Vec<String>,
        complete: bool,
        source: Option<String>,
        verified: Option<bool>,
    ) -> Self {
        Self { text, view, nodes, statements, refs, inputs, notes, complete, source, verified }
    }
}

/// Result of `session.hash`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HashResult {
    /// Quantized hash of the whole state.
    pub state: Hash256,
    /// Per-layer digests by layer name.
    pub layers: BTreeMap<String, Hash256>,
}

impl HashResult {
    /// Build a result.
    pub fn new(state: Hash256, layers: BTreeMap<String, Hash256>) -> Self {
        Self { state, layers }
    }
}

/// One file of a multi-file export (for example an OpenFOAM `polyMesh` directory).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ExportedFile {
    /// File name relative to the export path.
    pub name: String,
    /// Size in bytes.
    pub bytes: u64,
    /// SHA-256 of the file's bytes.
    pub sha256: Hash256,
}

impl ExportedFile {
    /// A file entry.
    pub fn new(name: impl Into<String>, bytes: u64, sha256: Hash256) -> Self {
        Self { name: name.into(), bytes, sha256 }
    }
}

/// How loudly an export note should be surfaced.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum NoteSeverity {
    /// Informational: what the format could not carry. The default, never serialised.
    #[default]
    Info,
    /// The export succeeded but the user should act on it (for example a fallback was taken).
    Warning,
}

impl NoteSeverity {
    /// True for [`NoteSeverity::Info`] (serde skip predicate).
    pub fn is_info(&self) -> bool {
        matches!(self, NoteSeverity::Info)
    }
}

/// One loss or format note of an export (what the format could not carry).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ExportNote {
    /// Stable machine code, for example `foam.small_det_split`.
    pub code: String,
    /// Number of entities affected.
    pub count: u64,
    /// Human-readable detail.
    pub detail: String,
    /// Severity; `Info` when absent on the wire and skipped when `Info`.
    #[serde(default, skip_serializing_if = "NoteSeverity::is_info")]
    pub severity: NoteSeverity,
}

impl ExportNote {
    /// An informational note.
    pub fn new(code: impl Into<String>, count: u64, detail: impl Into<String>) -> Self {
        Self { code: code.into(), count, detail: detail.into(), severity: NoteSeverity::Info }
    }

    /// A warning note.
    pub fn warning(code: impl Into<String>, count: u64, detail: impl Into<String>) -> Self {
        Self { severity: NoteSeverity::Warning, ..Self::new(code, count, detail) }
    }

    /// True when the severity is [`NoteSeverity::Warning`].
    pub fn is_warning(&self) -> bool {
        self.severity == NoteSeverity::Warning
    }

    /// Parse the `code: detail xcount` line an exporter reports. A `code: detail` line with a
    /// missing count keeps its code with count 1. A line of another shape becomes a note with
    /// code `note`, count 1 and the whole line as detail.
    pub fn parse(line: &str) -> Self {
        if let Some((code, rest)) = line.split_once(": ")
            && !code.is_empty()
            && !code.contains(' ')
        {
            if let Some((detail, n)) = rest.rsplit_once(" x")
                && let Ok(count) = n.parse::<u64>()
            {
                return Self::new(code, count, detail);
            }
            // A missing or malformed count keeps the code.
            return Self::new(code, 1, rest);
        }
        Self::new("note", 1, line)
    }
}

/// Result of `session.export`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ExportResult {
    /// File written, if any.
    pub path: Option<String>,
    /// Format produced.
    pub format: crate::ExportFormat,
    /// Size in bytes.
    pub bytes: u64,
    /// SHA-256 of the exported bytes.
    pub sha256: Hash256,
    /// The bytes, base64-encoded, when `inline` was requested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base64: Option<String>,
    /// The files written, for formats that produce several (empty for single-file formats,
    /// where `bytes` and `sha256` describe the one file).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<ExportedFile>,
    /// What the format could not carry (loss and format notes), in exporter order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<ExportNote>,
}

impl ExportResult {
    /// Build a result without inline bytes; add them with [`with_base64`](Self::with_base64).
    pub fn new(path: Option<String>, format: crate::ExportFormat, bytes: u64, sha256: Hash256) -> Self {
        Self { path, format, bytes, sha256, base64: None, files: Vec::new(), notes: Vec::new() }
    }

    /// Attach the exporter's loss and format notes.
    #[must_use]
    pub fn with_notes(mut self, notes: Vec<ExportNote>) -> Self {
        self.notes = notes;
        self
    }

    /// Attach the per-file listing of a multi-file export.
    #[must_use]
    pub fn with_files(mut self, files: Vec<ExportedFile>) -> Self {
        self.files = files;
        self
    }

    /// Attach the base64-encoded bytes (for `inline` exports).
    #[must_use]
    pub fn with_base64(mut self, base64: impl Into<String>) -> Self {
        self.base64 = Some(base64.into());
        self
    }
}

/// Result of `script.run` on success.
///
/// On failure the server answers with an error instead (`kind` `"script-error"`), whose `data`
/// has this same shape plus `rendered` and `error_code`; see
/// [`Request::ScriptRun`](crate::Request::ScriptRun) for the exact form and for what stays applied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ScriptResult {
    /// State hash after the script.
    pub state: Hash256,
    /// Text the script printed.
    pub output: String,
    /// One entry per executed command, in order (shape owned by the server).
    pub events: Vec<Value>,
    /// Warnings and notes (shape owned by the server).
    pub diagnostics: Value,
}

impl ScriptResult {
    /// Build a result.
    pub fn new(state: Hash256, output: impl Into<String>, events: Vec<Value>, diagnostics: Value) -> Self {
        Self { state, output: output.into(), events, diagnostics }
    }
}

/// Snapshot of where the workspace stands. Mirrors `sm_engine::Status` field for field, built
/// from contract types so this crate need not depend on `sm-engine`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct StatusResult {
    /// HEAD (serializes like a `Rev`).
    pub head: Head,
    /// Current node (`null` = empty state).
    pub position: Option<Hash256>,
    /// Depth of the current node (0 when empty).
    pub depth: usize,
    /// Quantized hash of the current state.
    pub state: Hash256,
    /// Nodes in the timeline.
    pub nodes: usize,
    /// Branches and their tips.
    pub branches: BTreeMap<String, Hash256>,
    /// Nodes `redo` can step through.
    pub redo: usize,
    /// True when something is not on disk yet.
    pub dirty: bool,
    /// Project name, if a project is attached.
    pub project: Option<String>,
}

impl StatusResult {
    /// A status at `head` with state hash `state`; every other field starts empty/zero/false and
    /// is set with the `with_*` methods.
    pub fn new(head: Head, state: Hash256) -> Self {
        Self { head, position: None, depth: 0, state, nodes: 0, branches: BTreeMap::new(), redo: 0, dirty: false, project: None }
    }
    /// Set the current node and its depth.
    #[must_use]
    pub fn with_position(mut self, position: Option<Hash256>, depth: usize) -> Self {
        self.position = position;
        self.depth = depth;
        self
    }
    /// Set the node count and the branch tips.
    #[must_use]
    pub fn with_branches(mut self, nodes: usize, branches: BTreeMap<String, Hash256>) -> Self {
        self.nodes = nodes;
        self.branches = branches;
        self
    }
    /// Set the number of nodes `redo` can step through.
    #[must_use]
    pub fn with_redo(mut self, redo: usize) -> Self {
        self.redo = redo;
        self
    }
    /// Set the dirty flag.
    #[must_use]
    pub fn with_dirty(mut self, dirty: bool) -> Self {
        self.dirty = dirty;
        self
    }
    /// Set the project name.
    #[must_use]
    pub fn with_project(mut self, project: Option<String>) -> Self {
        self.project = project;
        self
    }
}

/// Result of `catalog`. The op and query entries are the owned mirrors
/// ([`OpInfoOwned`], [`QueryInfoOwned`]) of `sm_op_api::OpInfo` / `QueryInfo`: they serialize to
/// exactly the same JSON (pinned by `golden/catalog.json`, `fixtures::CATALOG`) and also
/// deserialize, so remote clients (`sm-mcp`, `sm-cli`) read the reply typed. Entries carry
/// `tool_name`, the MCP-safe name; clients never recompute it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CatalogResult {
    /// [`PROTOCOL_VERSION`](crate::PROTOCOL_VERSION) of the endpoint.
    pub protocol: u32,
    /// Registered ops.
    pub ops: Vec<OpInfoOwned>,
    /// Registered queries.
    pub queries: Vec<QueryInfoOwned>,
    /// Schema of the `core.batch` op.
    pub batch_schema: Value,
}
