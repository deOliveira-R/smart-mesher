//! Error type of the engine.

use std::path::PathBuf;

use sm_op_api::{Diagnostic, Hash256, RegistryError, TimelineError};
use sm_protocol::{MovedStep, Rev};

/// Everything the engine can fail with.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum EngineError {
    /// A file-system operation failed.
    #[error("i/o error at {path}: {source}")]
    Io {
        /// The path involved.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: std::io::Error,
    },
    /// Timeline, replay or node-format error from `sm-op-api`.
    #[error(transparent)]
    Timeline(#[from] TimelineError),
    /// Registry, plugin or query error from `sm-op-api`.
    #[error(transparent)]
    Registry(#[from] RegistryError),
    /// A project file is malformed.
    #[error("project format: {0}")]
    Format(String),
    /// The project was written by a newer, incompatible version.
    #[error("project format version {found} is newer than the supported version {supported}")]
    UnsupportedFormat {
        /// Version found in `project.toml`.
        found: u32,
        /// Highest version this build reads.
        supported: u32,
    },
    /// The directory has no `project.toml`.
    #[error("not a smart-mesh project: {0}")]
    NotAProject(PathBuf),
    /// `create` found an existing project or a non-empty directory.
    #[error("{0} already exists and is not an empty directory")]
    AlreadyExists(PathBuf),
    /// Another engine holds the project's write lock.
    #[error("project {0} is open in another engine")]
    Locked(PathBuf),
    /// The workspace was opened read-only.
    #[error("workspace is read-only")]
    ReadOnly,
    /// The operation needs a project directory but the workspace is in-memory.
    #[error("workspace has no project directory")]
    NoProject,
    /// The diagnostics policy refused to record the op because it warned. Nothing was recorded
    /// and the state is unchanged; repeat with `accept_warnings` to record it anyway.
    #[error("op stopped by policy: {} warning(s), first: {}", .diagnostics.len(), .diagnostics.first().map_or("", |d| d.code.as_str()))]
    StoppedOnWarning {
        /// The warnings that blocked the op (suppressed codes excluded).
        diagnostics: Vec<Diagnostic>,
    },
    /// The op is in the timeline but saving it to disk failed. State and timeline are advanced;
    /// [`Workspace::save`](crate::Workspace::save) retries.
    #[error("recorded in memory (node {}) but not saved: {source}", .node.map_or_else(|| "-".to_owned(), |h| h.to_string()))]
    NotPersisted {
        /// The recorded node (when the failing step recorded one).
        node: Option<Hash256>,
        /// Why saving failed.
        #[source]
        source: Box<EngineError>,
    },
    /// A script could not be written: a record has no source form, or the text is too long.
    #[error("script export: {0}")]
    Script(String),
    /// The journal view was asked of a project whose process was not recorded (`history =
    /// "path"`) and whose checkout log does not cover it.
    #[error(
        "the process of this project was not recorded (history = path) and this checkout's log does not cover it: {0}. Use the path view, or set `history = process` to record the process from now on"
    )]
    ProcessNotRecorded(String),
    /// The recorded process does not lead to the project's state (a trimmed or foreign log, or
    /// journals of clones that diverged).
    #[error("the journal is incomplete: {0}")]
    JournalIncomplete(String),
    /// A request (JSON from a front end) is malformed.
    #[error("bad request: {0}")]
    BadRequest(String),
    /// A rule of the two-writers design refused the request; nothing changed.
    #[error(transparent)]
    Writer(#[from] WriterError),
}

/// The refusals of the writer rules (two-writers design, sections 1.4, 5 and 7.2). Each has the
/// wire kind of the same name ([`code`](Self::code)) and structured details
/// ([`data`](Self::data)).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum WriterError {
    /// Someone built on top of the writer's newest step, so it cannot be undone from under them.
    #[error("{} built on top of your last step ({}): {}", by_whom(.above), .step.op, steps_text(.above))]
    UndoBuiltOn {
        /// The writer's step.
        step: Box<MovedStep>,
        /// The steps above it, oldest first.
        above: Vec<MovedStep>,
    },
    /// The writer's redo would land on a tip that moved.
    #[error("{} built on top of the branch since your undo: {}", by_whom(.above), steps_text(.above))]
    RedoBuiltOn {
        /// The step the redo would restore.
        step: Box<MovedStep>,
        /// The steps now on top, oldest first.
        above: Vec<MovedStep>,
    },
    /// The writer's newest step on the line it saw is no longer on the branch.
    #[error("your last step ({}) was already taken back{}", .step.op, .by.as_ref().map_or_else(String::new, |b| format!(" by {}", b.writer.as_deref().unwrap_or("user"))))]
    TakenBack {
        /// The writer's step.
        step: Box<MovedStep>,
        /// Who took it back, when the log says.
        by: Option<Box<MovedStep>>,
    },
    /// The writer has made no step on this line.
    #[error("you have no step of your own on this line to undo")]
    NothingOfYours,
    /// The writer's branch is gone; nothing ran.
    #[error("branch {was}, where you stood, is gone ({why}); you are now on {}", rev_text(.now))]
    HeadLost {
        /// The branch the writer stood on.
        was: String,
        /// Where it stands now.
        now: Box<Rev>,
        /// What happened to the branch.
        why: String,
    },
    /// The node the writer last saw is not in the timeline; nothing ran.
    #[error("the position you last saw ({0}) is not in the timeline: anything may have changed")]
    SeenUnknown(Hash256),
    /// A writer name or head that cannot be used.
    #[error("bad writer: {0}")]
    BadWriter(String),
    /// A named writer asked to delete, rename or reset the branch the shared HEAD stands on.
    #[error("branch {0} is where the shared HEAD stands")]
    BranchInUse(String),
    /// The default writer's redo stack is stale: someone moved the branch since its undo. The
    /// stack is kept. Its wire kind is `nothing-to-redo`, as for an empty stack.
    #[error("nothing to redo: the branch moved since the undo ({})", steps_text(.above))]
    RedoStale {
        /// The steps now on top, oldest first.
        above: Vec<MovedStep>,
    },
}

fn by_whom(above: &[MovedStep]) -> String {
    let mut who: Vec<&str> = above.iter().map(|s| s.writer.as_deref().unwrap_or("user")).collect();
    who.dedup();
    if who.is_empty() { "someone".to_owned() } else { who.join(" and ") }
}

fn steps_text(above: &[MovedStep]) -> String {
    above.iter().map(|s| s.op.as_str()).collect::<Vec<_>>().join(", ")
}

fn rev_text(r: &Rev) -> String {
    match r {
        Rev::Ref(n) => n.clone(),
        Rev::Node(h) => format!("node {h}"),
        _ => "the empty state".to_owned(),
    }
}

impl WriterError {
    /// The wire kind (see `sm_protocol::kinds`).
    pub fn code(&self) -> &'static str {
        use sm_protocol::kinds;
        match self {
            WriterError::UndoBuiltOn { .. } => kinds::UNDO_BUILT_ON,
            WriterError::RedoBuiltOn { .. } => kinds::REDO_BUILT_ON,
            WriterError::TakenBack { .. } => kinds::TAKEN_BACK,
            WriterError::NothingOfYours => kinds::NOTHING_OF_YOURS,
            WriterError::HeadLost { .. } => kinds::HEAD_LOST,
            WriterError::SeenUnknown(_) => kinds::SEEN_UNKNOWN,
            WriterError::BadWriter(_) => kinds::BAD_WRITER,
            WriterError::BranchInUse(_) => kinds::BRANCH_IN_USE,
            WriterError::RedoStale { .. } => "nothing-to-redo",
        }
    }

    /// Structured details for `RpcError::data`.
    pub fn data(&self) -> serde_json::Value {
        use serde_json::json;
        match self {
            WriterError::UndoBuiltOn { step, above } | WriterError::RedoBuiltOn { step, above } => json!({"step": step, "above": above}),
            WriterError::TakenBack { step, by } => json!({"step": step, "by": by}),
            WriterError::HeadLost { was, now, why } => json!({"was": was, "now": now, "why": why}),
            WriterError::RedoStale { above } => json!({"above": above}),
            _ => serde_json::Value::Null,
        }
    }
}

impl EngineError {
    /// Stable kebab-case code for protocols and front ends (inner codes for wrapped errors).
    pub fn code(&self) -> &'static str {
        match self {
            EngineError::Io { .. } => "io",
            EngineError::Timeline(e) => e.code(),
            EngineError::Registry(e) => e.code(),
            EngineError::Format(_) => "project-format",
            EngineError::UnsupportedFormat { .. } => "unsupported-format",
            EngineError::NotAProject(_) => "not-a-project",
            EngineError::AlreadyExists(_) => "already-exists",
            EngineError::Locked(_) => "locked",
            EngineError::ReadOnly => "read-only",
            EngineError::NoProject => "no-project",
            EngineError::StoppedOnWarning { .. } => "stopped-on-warning",
            EngineError::NotPersisted { .. } => "not-persisted",
            EngineError::Script(_) => "script-failed",
            EngineError::ProcessNotRecorded(_) => "process-not-recorded",
            EngineError::JournalIncomplete(_) => "journal-incomplete",
            EngineError::BadRequest(_) => "bad-request",
            EngineError::Writer(w) => w.code(),
        }
    }

    /// The machine code of a coded op refusal (`area.snake_case`, see the emitting crate's
    /// `ERRORS.md`) when this error wraps one; `None` for every other error, and for legacy
    /// uncoded op errors. Independent of [`code`](Self::code), which keeps the kind string.
    pub fn refusal(&self) -> Option<&str> {
        match self {
            EngineError::Timeline(e) => e.refusal().map(|r| r.code.as_ref()),
            EngineError::Registry(e) => e.refusal().map(|r| r.code.as_ref()),
            _ => None,
        }
    }

    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        EngineError::Io { path: path.into(), source }
    }
}

impl From<sm_op_api::ApplyError> for EngineError {
    fn from(e: sm_op_api::ApplyError) -> Self {
        EngineError::Timeline(TimelineError::Apply(e))
    }
}

/// Result alias.
pub type Result<T> = std::result::Result<T, EngineError>;
