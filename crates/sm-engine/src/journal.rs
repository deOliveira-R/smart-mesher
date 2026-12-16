//! The durable process log (`history = "process"`, ruling F13): one small TOML file per step
//! under `timeline/journal/`.
//!
//! ```text
//! timeline/journal/<seq, 10 digits>-<12 hex of the entry hash>.toml
//!   seq = 7
//!   action = "undo"           # apply, checkout, branch, undo, redo, reset, delete-branch,
//!                             # rename-branch, history
//!   ref = "main"              # the branch that moved, if any
//!   from = "<hash>"           # position before
//!   to = "<hash>"             # position after
//!   value = "process"         # `history` entries only: the setting switched to
//! ```
//!
//! Entries are written once and never edited, so concurrent clones only ever add files and a git
//! merge cannot conflict. The log order is `(seq, file name)`. There is no time and no author:
//! the file text is a pure function of the step, so the same session writes the same bytes. The
//! `apply` entries name the node they created; the op itself stays in `timeline/ops/`.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use sm_op_api::{Hash256, ReflogEntry};

use crate::error::{EngineError, Result};
use crate::fs::{Layout, WriteCtx};
use crate::project::History;

/// One step of the process, as stored in `timeline/journal/`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalEntry {
    /// Position in the log (1-based; entries of clones that diverged may share one).
    pub seq: u64,
    /// What happened (see the module docs).
    pub action: String,
    /// The branch that moved, or `None` when HEAD itself moved while detached.
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub ref_name: Option<String>,
    /// Position before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Hash256>,
    /// Position after.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Hash256>,
    /// For a `history` entry, the setting switched to (`path` or `process`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// The named writer that made the step (from the cache log; `None` for the default writer).
    /// Never written to `timeline/journal/`: journal files carry no writer names by design.
    #[serde(skip)]
    pub writer: Option<String>,
}

impl JournalEntry {
    /// A step from a reflog entry (sequence number not assigned yet).
    pub fn of_reflog(e: &ReflogEntry) -> Self {
        Self {
            seq: 0,
            action: e.action.clone(),
            ref_name: e.ref_name.clone(),
            from: e.from,
            to: e.to,
            value: None,
            writer: e.writer.clone(),
        }
    }

    fn history_switch(to: History) -> Self {
        Self { seq: 0, action: "history".to_owned(), ref_name: None, from: None, to: None, value: Some(to.name().to_owned()), writer: None }
    }

    /// The same step with `seq` and `writer` cleared, for comparing steps across logs.
    fn bare(&self) -> Self {
        Self { seq: 0, writer: None, ..self.clone() }
    }

    fn file_name(&self) -> Result<String> {
        let text = self.text()?;
        Ok(format!("{:010}-{}.toml", self.seq, &Hash256::of(text.as_bytes()).to_hex()[..12]))
    }

    fn text(&self) -> Result<String> {
        toml::to_string(self).map_err(|e| EngineError::Format(format!("journal entry: {e}")))
    }
}

impl Layout {
    /// `timeline/journal/`.
    pub fn journal_dir(&self) -> PathBuf {
        self.timeline_dir().join("journal")
    }
}

/// The entries on disk in log order, and a note for each file that could not be read.
pub(crate) fn read_journal(layout: &Layout) -> (Vec<JournalEntry>, Vec<String>) {
    let dir = layout.journal_dir();
    let mut names: Vec<String> = match fs::read_dir(&dir) {
        Ok(rd) => rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect(),
        Err(_) => return (Vec::new(), Vec::new()),
    };
    names.sort();
    let mut out = Vec::new();
    let mut notes = Vec::new();
    for n in names {
        if !n.ends_with(".toml") {
            continue; // stray temp files and OS junk
        }
        let parsed = fs::read_to_string(dir.join(&n))
            .map_err(|e| e.to_string())
            .and_then(|t| toml::from_str::<JournalEntry>(&t).map_err(|e| e.to_string()));
        match parsed {
            Ok(e) if n.starts_with(&format!("{:010}-", e.seq)) => out.push(e),
            Ok(_) => notes.push(format!("journal file {n}: its name does not match its sequence number; ignored")),
            Err(e) => notes.push(format!("journal file {n} is unreadable ({e}); ignored")),
        }
    }
    (out, notes)
}

/// The sequence number the next entry gets: one past the highest on disk (from the file names).
pub(crate) fn next_seq(layout: &Layout) -> u64 {
    let Ok(rd) = fs::read_dir(layout.journal_dir()) else {
        return 1;
    };
    let top = rd.flatten().filter_map(|e| e.file_name().to_string_lossy().split('-').next().and_then(|s| s.parse::<u64>().ok())).max();
    top.map_or(1, |t| t + 1)
}

/// Write `steps` as new entries numbered from `*next`, advancing it past each one written (so a
/// failure part-way leaves the counter right for the retry of the rest).
pub(crate) fn append(layout: &Layout, next: &mut u64, steps: &[JournalEntry], ctx: WriteCtx<'_>) -> Result<()> {
    for s in steps {
        let mut e = s.clone();
        e.seq = *next;
        let path = layout.journal_dir().join(e.file_name()?);
        ctx.write(&path, e.text()?.as_bytes())?;
        *next += 1;
    }
    Ok(())
}

/// What switching to `to` writes: the steps the journal lacks (taken from the checkout's cache
/// log when it is complete and agrees with what the journal already has), then the switch itself.
///
/// The journal holds a prefix of the real process only if it was never off; after a stretch on
/// `path` it lacks that stretch, and the cache log (which records everything while it lasts)
/// fills it in when its first `d` steps equal the `d` real steps already in the journal.
pub(crate) fn switch_steps(durable: &[JournalEntry], cache: &[ReflogEntry], to: History) -> Vec<JournalEntry> {
    let mut out = Vec::new();
    if to == History::Process {
        let real: Vec<JournalEntry> = durable.iter().filter(|e| e.action != "history").map(JournalEntry::bare).collect();
        let cache: Vec<JournalEntry> = cache.iter().map(JournalEntry::of_reflog).collect();
        if cache.len() >= real.len() && cache[..real.len()].iter().map(JournalEntry::bare).eq(real.iter().cloned()) {
            out.extend(cache[real.len()..].iter().cloned());
        }
    }
    out.push(JournalEntry::history_switch(to));
    out
}
