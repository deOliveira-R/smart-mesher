//! Two writers on one live mesh (docs/design/w6/two-writers.md, section 7.2): the context a
//! writer sends with each request, what the reply tells it, and the error kinds of the writer
//! rules. Everything here is additive: an envelope without `writer` serializes and dispatches
//! as before.

use serde::{Deserialize, Serialize};
use sm_core::{EntityId, EntityKind};
use sm_op_api::{Hash256, Rev};
use std::collections::BTreeMap;

/// Error kinds of the writer rules ([`RpcError::kind`](crate::RpcError::kind)); `data` carries the details.
pub mod kinds {
    /// A writer's undo of a step someone built on top of: `{step, above: [MovedStep]}`.
    pub const UNDO_BUILT_ON: &str = "undo-built-on";
    /// A writer's redo whose parent is no longer the tip: `{step, above: [MovedStep]}`.
    pub const REDO_BUILT_ON: &str = "redo-built-on";
    /// The writer's newest step on the line it saw is no longer on the branch: `{step, by}`.
    pub const TAKEN_BACK: &str = "taken-back";
    /// The writer has no step of its own on this line to undo.
    pub const NOTHING_OF_YOURS: &str = "nothing-of-yours";
    /// The writer's branch is gone (deleted, adopted); nothing ran: `{was, now, why}`.
    pub const HEAD_LOST: &str = "head-lost";
    /// The writer's `seen` is not in the timeline; nothing ran.
    pub const SEEN_UNKNOWN: &str = "seen-unknown";
    /// The endpoint cannot act for a named writer.
    pub const WRITER_UNSUPPORTED: &str = "writer-unsupported";
    /// Invalid writer name or head.
    pub const BAD_WRITER: &str = "bad-writer";
    /// A named writer's delete, rename or reset of the branch the shared HEAD stands on.
    pub const BRANCH_IN_USE: &str = "branch-in-use";
}

/// Envelope field `writer`: where a writer stands, sent with each request. A writer name is
/// `[A-Za-z0-9_-]{1,32}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct WriterContext {
    /// The granted writer name.
    pub name: String,
    /// Where the writer stands: a branch, a node (detached) or `"empty"`. Absent: the shared HEAD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<Rev>,
    /// The position in the reply the writer last received (a node or `"empty"`). Absent: no check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<Rev>,
    /// The writer's own redo stack, bottom first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub redo: Vec<Hash256>,
}

impl WriterContext {
    /// A context with only a name: acts on the shared HEAD, with no check.
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), head: None, seen: None, redo: Vec::new() }
    }
}

/// Serials `first..end` of one entity kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdRange {
    /// Entity kind.
    pub kind: EntityKind,
    /// First serial.
    pub first: u64,
    /// One past the last serial.
    pub end: u64,
}

/// A node on the way between two positions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovedStep {
    /// The node.
    pub node: Hash256,
    /// Its op name.
    pub op: String,
    /// The named writer that made it, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writer: Option<String>,
}

/// What changed between the position a writer last saw and where it stands now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Moved {
    /// The position the writer had seen.
    pub from: Rev,
    /// Where it stands now.
    pub to: Rev,
    /// Nodes from the common ancestor to `to`, oldest first.
    pub steps: Vec<MovedStep>,
    /// Nodes from the common ancestor to `from`, oldest first: taken back.
    pub taken_back: Vec<MovedStep>,
    /// Layer name to ids whose rows differ, complete, as runs.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub changed: BTreeMap<String, Vec<IdRange>>,
    /// Layers whose global rows (defaults, budgets) changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<String>,
    /// Ids born in between, complete.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub born: Vec<IdRange>,
    /// Ids gone in between, complete.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gone: Vec<IdRange>,
    /// Ids live on both sides that were allocated separately: the same number names another entity.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reborn: Vec<IdRange>,
    /// Layers that cannot tell which rows changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unknown: Vec<String>,
    /// False: the state at `from` was not in memory and the reply gave only the steps; the
    /// writer's `seen` did not advance.
    pub listed: bool,
}

/// A command that used what changed: it ran on the mesh the writer saw.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Conflict {
    /// What the command uses that changed (capped).
    pub uses: Vec<EntityId>,
    /// Layers whose global rows the command uses and that changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<String>,
    /// The command uses everything.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub everything: bool,
    /// The side branch that keeps the result; absent when the command failed on the mesh the
    /// writer saw (nothing is kept).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The branch the writer was on, which is untouched.
    pub shared: String,
    /// The position the command ran at.
    pub at: Rev,
    /// For scripts: `file:line:col` of the statement that conflicted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub statement: Option<String>,
}

/// Response field `writer`: the writer's new values, sent back with its next request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct WriterReply {
    /// The writer's name.
    pub name: String,
    /// Where the writer stands now.
    pub head: Rev,
    /// The position the writer has now seen.
    pub seen: Rev,
    /// The writer's redo stack, bottom first.
    #[serde(default)]
    pub redo: Vec<Hash256>,
    /// What changed in between; absent when nothing did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<Moved>,
    /// Present when the command was diverted or failed on the mesh the writer saw.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<Conflict>,
}

impl WriterReply {
    /// A reply with no `moved` and no `conflict`.
    pub fn new(name: impl Into<String>, head: Rev, seen: Rev, redo: Vec<Hash256>) -> Self {
        Self { name: name.into(), head, seen, redo, moved: None, conflict: None }
    }
}

impl Moved {
    /// A report between two positions with nothing listed yet.
    pub fn new(from: Rev, to: Rev, listed: bool) -> Self {
        Self {
            from,
            to,
            steps: Vec::new(),
            taken_back: Vec::new(),
            changed: BTreeMap::new(),
            settings: Vec::new(),
            born: Vec::new(),
            gone: Vec::new(),
            reborn: Vec::new(),
            unknown: Vec::new(),
            listed,
        }
    }
}

impl Conflict {
    /// A conflict on `shared` at `at`, with nothing named yet and no branch kept.
    pub fn new(uses: Vec<EntityId>, shared: String, at: Rev) -> Self {
        Self { uses, settings: Vec::new(), everything: false, branch: None, shared, at, statement: None }
    }
}
