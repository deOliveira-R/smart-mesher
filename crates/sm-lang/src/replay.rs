//! A fresh [`Session`] as a [`Host`]: the replay target for checking a script against a timeline.
//!
//! [`verify_recording`](crate::verify_recording) and the engine's journal export both run a script
//! in one of these and compare what it built.

use serde_json::Value as Json;
use sm_op_api::{Engine, Hash256, Head, Meta, OpRecord, QuietControl, Registry, Rev, Session, State, TimelineError};

use crate::host::{Host, HostError, SessionCommand, TimelineCommand, TimelineHead};

fn tl_err(e: &TimelineError) -> HostError {
    HostError::new(e.code(), e.to_string()).with_refusal(e.refusal().map(|r| r.code.as_ref()))
}

/// A fresh [`Session`] over an engine, driven as a [`Host`].
///
/// Ops are applied with [`Meta::default`] unless [`with_meta`](Self::with_meta) gives every node one
/// author and time (as `smesh run` does; the message is the op name). It supports every timeline
/// command and `session.hash()`; other session commands are refused.
pub struct ReplayHost {
    session: Session,
    meta: Option<(String, String)>,
    track: bool,
    states: Vec<Hash256>,
}

impl ReplayHost {
    /// An empty session over `engine`.
    pub fn new(engine: Engine) -> Self {
        Self { session: Session::new(engine), meta: None, track: false, states: Vec::new() }
    }

    /// Give every applied node this author and time (the message is the op name).
    #[must_use]
    pub fn with_meta(mut self, author: impl Into<String>, time: impl Into<String>) -> Self {
        self.meta = Some((author.into(), time.into()));
        self
    }

    /// Record the state hash after every op applied ([`states`](Self::states)).
    #[must_use]
    pub fn tracking_states(mut self) -> Self {
        self.track = true;
        self
    }

    /// The replay's session.
    pub fn replayed(&self) -> &Session {
        &self.session
    }

    /// The state hash after each op the replay applied (empty unless [`tracking_states`](Self::tracking_states)).
    pub fn states(&self) -> &[Hash256] {
        &self.states
    }
}

impl Host for ReplayHost {
    fn registry(&self) -> &Registry {
        self.session.engine().registry()
    }

    fn state(&self) -> &State {
        self.session.state()
    }

    fn apply(&mut self, rec: &OpRecord) -> Result<sm_op_api::Delta, HostError> {
        let q = QuietControl::new();
        let meta = match &self.meta {
            Some((a, t)) => Meta::new(a.clone(), t.clone(), rec.name.clone()),
            None => Meta::default(),
        };
        let r = self.session.apply_record(rec.clone(), meta, &q.control()).map(|(_, d)| d).map_err(|e| tl_err(&e));
        if r.is_ok() && self.track {
            self.states.push(self.session.state().hash());
        }
        r
    }

    fn query(&mut self, name: &str, params: &Json) -> Result<Json, HostError> {
        let q = QuietControl::new();
        self.session
            .engine()
            .run_query(self.session.state(), name, params, &q.control())
            .map_err(|e| HostError::new(e.code(), e.to_string()).with_refusal(e.refusal().map(|r| r.code.as_ref())))
    }

    fn timeline(&mut self, cmd: &TimelineCommand) -> Result<(), HostError> {
        let q = QuietControl::new();
        let r = match cmd {
            TimelineCommand::Branch { name, at: None } => self.session.branch(name),
            TimelineCommand::Branch { name, at: Some(h) } => {
                self.session.create_branch_at(name, *h).and_then(|()| self.session.checkout(Rev::Ref(name.clone()), &q.control()))
            }
            TimelineCommand::Checkout(rev) => self.session.checkout(rev.clone(), &q.control()),
            TimelineCommand::Undo => self.session.undo(),
            TimelineCommand::Redo => self.session.redo(),
            TimelineCommand::Create { name, at } => match at.or(self.session.position()) {
                Some(h) => self.session.create_branch_at(name, h),
                None => Err(TimelineError::EmptyPosition),
            },
            TimelineCommand::Reset { name, to } => self.session.reset_branch(name, *to, &q.control()),
            TimelineCommand::DeleteBranch(name) => self.session.delete_branch(name),
            TimelineCommand::RenameBranch { from, to } => self.session.rename_branch(from, to),
        };
        r.map_err(|e| tl_err(&e))
    }

    fn timeline_head(&mut self) -> Result<TimelineHead, HostError> {
        let branch = match self.session.head() {
            Head::Ref(r) => Some(r.clone()),
            Head::Detached(_) => None,
        };
        Ok(TimelineHead::new(branch, self.session.position().map(|h| h.to_hex())))
    }

    fn session(&mut self, cmd: &SessionCommand) -> Result<Json, HostError> {
        match cmd {
            SessionCommand::Hash => Ok(Json::String(self.session.state().hash().to_hex())),
            _ => Err(HostError::new("session-unsupported", format!("`session.{}` is not supported by the replay host", cmd.verb()))),
        }
    }
}
