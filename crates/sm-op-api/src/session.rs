//! [`Session`]: engine + timeline + HEAD + current state + caches. The reference implementation
//! of "apply an op, record it, check out any node, branch, undo".

use std::collections::{BTreeMap, VecDeque};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::cache::DerivedCache;
use crate::engine::Engine;
use crate::error::{ApplyError, TimelineError};
use crate::hash::Hash256;
use crate::op::{Delta, Op, OpRecord};
use crate::progress::{Control, QuietControl, Scaled};
use crate::state::State;
use crate::timeline::{Check, Head, Meta, Node, NodeBody, Timeline};
use std::sync::Arc;

/// A revision to check out. Externally tagged: `{"ref": "main"}`, `{"node": "<hash>"}` or
/// `"empty"`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Rev {
    /// The empty state, before any op (detached).
    Empty,
    /// A node by hash (detached).
    Node(Hash256),
    /// A branch (attached).
    Ref(String),
}

/// What replay does when a node's recorded result hash differs from the recomputed one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReplayPolicy {
    /// Fail with [`TimelineError::Diverged`]. Determinism is a binding rule, so this is the default.
    #[default]
    Strict,
    /// Keep going and collect the divergence in [`Session::take_warnings`].
    Warn,
    /// Re-record the node's check in place ([`Timeline::replace_check`]) with the replayed
    /// result and keep going: re-baselining a timeline after an implementation upgrade. Every
    /// re-recorded mismatch is still reported in [`Session::take_warnings`] and its node in
    /// [`Session::take_rebaselined`] (so a storage backend rewrites those node files). Node
    /// hashes never change. [`Session::state_at_from_root`] cannot mutate and acts as `Warn`.
    Rebaseline,
}

/// One movement of a ref or of HEAD, for the local reflog persisted by `sm-engine` in `.cache/`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReflogEntry {
    /// The branch that moved, or `None` when HEAD itself moved while detached.
    pub ref_name: Option<String>,
    /// Position before.
    pub from: Option<Hash256>,
    /// Position after.
    pub to: Option<Hash256>,
    /// What happened: `apply`, `checkout`, `branch`, `reset`, `undo`, `redo`,
    /// `delete-branch`, `rename-branch`.
    pub action: String,
    /// The named writer that made the step (see [`Session::set_writer`]); absent for the
    /// default writer and for entries written before writers existed. Never part of a node or
    /// of the journal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writer: Option<String>,
}

/// The shared HEAD while a writer is entered (see [`Session::enter`]).
struct Parked {
    head: Head,
    at: Option<Hash256>,
    state: State,
    redo: Vec<Hash256>,
}

/// A point to roll back to, taken with [`Session::mark`]. Pass it to
/// [`Session::rollback`] or [`Session::release`]; a mark that is dropped leaves the session
/// recording new nodes until then.
pub struct Mark {
    head: Head,
    at: Option<Hash256>,
    state: State,
    redo: Vec<Hash256>,
    refs: BTreeMap<String, Hash256>,
    reflog_len: usize,
    new_from: usize,
    entered: bool,
    parked: Option<(Head, Option<Hash256>, State, Vec<Hash256>)>,
    writer: Option<String>,
}

/// What a writer leaves behind in [`Session::leave`].
#[derive(Debug)]
#[non_exhaustive]
pub struct WriterEnd {
    /// The writer's HEAD.
    pub head: Head,
    /// The writer's position.
    pub at: Option<Hash256>,
    /// The state at the writer's position.
    pub state: State,
    /// The writer's redo stack.
    pub redo: Vec<Hash256>,
}

/// An op applied to a cloned state but not yet recorded; produced off-thread by
/// [`PrepareBase::prepare`] and recorded with [`Session::commit`].
pub struct Prepared {
    engine: Engine,
    base: Option<Hash256>,
    record: OpRecord,
    state: State,
    delta: Delta,
}

impl Prepared {
    /// The position this op was prepared against.
    pub fn base(&self) -> Option<Hash256> {
        self.base
    }
    /// The stored form of the op.
    pub fn record(&self) -> &OpRecord {
        &self.record
    }
    /// What the op changed.
    pub fn delta(&self) -> &Delta {
        &self.delta
    }
    /// The resulting state.
    pub fn state(&self) -> &State {
        &self.state
    }
}

/// An owned copy of what is needed to run an op off-thread: the engine, the state and the
/// position. Take it with [`Session::prepare_base`], run [`prepare`](Self::prepare) on a worker
/// while the session stays usable, then [`Session::commit`] (which fails with
/// [`TimelineError::StaleBase`] if the session moved meanwhile).
#[derive(Clone)]
pub struct PrepareBase {
    engine: Engine,
    state: State,
    at: Option<Hash256>,
}

impl PrepareBase {
    /// Apply `op` (encoded and decoded first, so the live path is the replay path).
    pub fn prepare(&self, op: &dyn Op, ctl: &Control<'_>) -> Result<Prepared, TimelineError> {
        let record = OpRecord::of(op).map_err(|source| ApplyError::Encode { name: op.name().to_owned(), source })?;
        // Apply the decoded record, so the live path is the replay path. An op such as
        // `core.batch` may hand back a more canonical stored form.
        let mut state = self.state.clone();
        let (delta, canonical) = self.engine.apply_record_canonical(&mut state, &record, ctl)?;
        let record = canonical.unwrap_or(record);
        Ok(Prepared { engine: self.engine.clone(), base: self.at, record, state, delta })
    }

    /// Apply a stored-form op (remote clients, scripts). The record is decoded (migrated if
    /// older) and re-encoded canonically, so the same op is the same node whichever client
    /// produced it; fields the op does not know are dropped.
    pub fn prepare_record(&self, record: OpRecord, ctl: &Control<'_>) -> Result<Prepared, TimelineError> {
        let op = self.engine.registry().decode(&record).map_err(ApplyError::from)?;
        self.prepare(op.as_ref(), ctl)
    }
}

/// A working session over one timeline.
pub struct Session {
    engine: Engine,
    timeline: Timeline,
    head: Head,
    state: State,
    at: Option<Hash256>,
    snapshots: BTreeMap<Hash256, State>,
    snapshot_order: VecDeque<Hash256>,
    recent: VecDeque<(Hash256, State)>,
    snapshot_every: usize,
    max_snapshots: usize,
    recent_cap: usize,
    redo: Vec<Hash256>,
    reflog: Vec<ReflogEntry>,
    policy: ReplayPolicy,
    warnings: Vec<TimelineError>,
    rebaselined: Vec<Hash256>,
    writer: Option<String>,
    parked: Option<Parked>,
    marks: usize,
    new_nodes: Vec<Hash256>,
}

struct Replayed {
    state: State,
    snaps: Vec<(Hash256, State)>,
    rebase: Vec<(Hash256, Check)>,
}

impl Session {
    /// New session on an empty timeline, HEAD on an unborn `main`.
    pub fn new(engine: Engine) -> Self {
        let state = engine.registry().new_state();
        Self {
            engine,
            timeline: Timeline::new(),
            head: Head::Ref("main".to_owned()),
            state,
            at: None,
            snapshots: BTreeMap::new(),
            snapshot_order: VecDeque::new(),
            recent: VecDeque::new(),
            snapshot_every: 16,
            max_snapshots: 64,
            recent_cap: 8,
            redo: Vec::new(),
            reflog: Vec::new(),
            policy: ReplayPolicy::Strict,
            warnings: Vec::new(),
            rebaselined: Vec::new(),
            writer: None,
            parked: None,
            marks: 0,
            new_nodes: Vec::new(),
        }
    }

    /// Resume over an existing timeline (e.g. loaded by `sm-engine`) with the HEAD recorded for
    /// this checkout, replaying to the head's node.
    pub fn open(engine: Engine, timeline: Timeline, head: Head, ctl: &Control<'_>) -> Result<Self, TimelineError> {
        Self::open_with(engine, timeline, head, std::iter::empty(), Vec::new(), ctl)
    }

    /// Like [`open`](Self::open), first seeding the snapshot cache with persisted states (the
    /// W0a decision-8 snapshot hook: `Registry::restore` of stored `StateSnapshot`s) and
    /// restoring the persisted reflog. Every seed is checked with [`seed_state`](Self::seed_state),
    /// so a stale or foreign snapshot is an error, never a silent wrong state. Replay to HEAD
    /// then starts from the nearest seed.
    pub fn open_with(
        engine: Engine,
        timeline: Timeline,
        head: Head,
        seeds: impl IntoIterator<Item = (Hash256, State)>,
        reflog: Vec<ReflogEntry>,
        ctl: &Control<'_>,
    ) -> Result<Self, TimelineError> {
        Self::open_with_policy(engine, timeline, head, seeds, reflog, ReplayPolicy::Strict, ctl)
    }

    /// Like [`open_with`](Self::open_with), with the replay `policy` set before seeding and
    /// replay. Under [`ReplayPolicy::Strict`] a mismatching seed is an error; under `Warn` and
    /// `Rebaseline` it is skipped (the state is replayed instead) and reported in
    /// [`take_warnings`](Self::take_warnings). The policy stays set on the session.
    pub fn open_with_policy(
        engine: Engine,
        timeline: Timeline,
        head: Head,
        seeds: impl IntoIterator<Item = (Hash256, State)>,
        reflog: Vec<ReflogEntry>,
        policy: ReplayPolicy,
        ctl: &Control<'_>,
    ) -> Result<Self, TimelineError> {
        let target = Self::resolve_head(&timeline, &head)?;
        let mut s = Self::new(engine);
        s.timeline = timeline;
        s.policy = policy;
        for (h, st) in seeds {
            match s.seed_state(h, st) {
                Ok(()) => {}
                Err(e) if policy == ReplayPolicy::Strict => return Err(e),
                Err(e @ (TimelineError::Diverged { .. } | TimelineError::Upgraded { .. })) => {
                    s.warnings.push(e);
                }
                Err(e) => return Err(e),
            }
        }
        s.reflog = reflog;
        s.state = s.state_at(target, ctl)?;
        s.at = target;
        s.head = head;
        Ok(s)
    }

    /// Put a known state for node `h` into the snapshot cache (e.g. restored from a persisted
    /// snapshot). Accepted only if `state.hash()` equals the node's recorded `check.state`;
    /// otherwise [`TimelineError::Diverged`] (or [`TimelineError::Upgraded`], see
    /// [`Check::mismatch`]).
    pub fn seed_state(&mut self, h: Hash256, state: State) -> Result<(), TimelineError> {
        let node = self.timeline.get(h).ok_or(TimelineError::UnknownNode(h))?;
        if state.hash() != node.check.state {
            let actual = Check::of_with(self.engine.registry(), self.engine.services(), &state, &node.body.op);
            return Err(node.check.mismatch(h, &actual));
        }
        self.store_snapshot(h, state);
        Ok(())
    }

    fn resolve_head(t: &Timeline, head: &Head) -> Result<Option<Hash256>, TimelineError> {
        match head {
            Head::Ref(n) => {
                t.check_ref_name(n)?;
                Ok(t.refs().get(n).copied())
            }
            Head::Detached(Some(h)) => t.get(*h).map(|_| Some(*h)).ok_or(TimelineError::UnknownNode(*h)),
            Head::Detached(None) => Ok(None),
        }
    }

    /// Tune the caches: keep a state every `snapshot_every` levels of depth (at most 64 are
    /// retained, oldest dropped first) and the last `recent_states` positions left behind.
    pub fn set_cache_policy(&mut self, snapshot_every: usize, recent_states: usize) {
        self.snapshot_every = snapshot_every.max(1);
        self.recent_cap = recent_states;
        self.recent.truncate(recent_states);
    }

    /// Choose what replay does on a result-hash mismatch (default: strict).
    pub fn set_replay_policy(&mut self, p: ReplayPolicy) {
        self.policy = p;
    }

    /// Divergences tolerated under [`ReplayPolicy::Warn`] or re-recorded under
    /// [`ReplayPolicy::Rebaseline`] since the last call.
    pub fn take_warnings(&mut self) -> Vec<TimelineError> {
        std::mem::take(&mut self.warnings)
    }

    /// Nodes whose check was re-recorded under [`ReplayPolicy::Rebaseline`] since the last
    /// call, in the order they were replayed (each once). Their node files need rewriting.
    pub fn take_rebaselined(&mut self) -> Vec<Hash256> {
        std::mem::take(&mut self.rebaselined)
    }

    /// Keep only the newest `keep` reflog entries, in order.
    pub fn trim_reflog(&mut self, keep: usize) {
        let n = self.reflog.len();
        if n > keep {
            self.reflog.drain(..n - keep);
        }
    }

    /// The engine.
    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// The derived cache shared by every state of this session.
    pub fn derived(&self) -> &Arc<DerivedCache> {
        self.engine.cache()
    }

    /// The timeline.
    pub fn timeline(&self) -> &Timeline {
        &self.timeline
    }

    /// HEAD (per-checkout state; `sm-engine` stores it in `.cache/HEAD`).
    pub fn head(&self) -> &Head {
        &self.head
    }

    /// The current state.
    pub fn state(&self) -> &State {
        &self.state
    }

    /// The node the state corresponds to (`None` = empty state).
    pub fn position(&self) -> Option<Hash256> {
        self.at
    }

    /// Movements of refs and HEAD in this session, oldest first.
    pub fn reflog(&self) -> &[ReflogEntry] {
        &self.reflog
    }

    /// The redo stack, bottom first: the last entry is the node [`redo`](Self::redo) moves to
    /// next, and each entry is the parent of the one below it. `sm-engine` persists it next to
    /// the reflog in `.cache/` and restores it with [`set_redo_stack`](Self::set_redo_stack);
    /// it is not derived from reflog entries, because the engine owns the reflog and may
    /// truncate it.
    pub fn redo_stack(&self) -> &[Hash256] {
        &self.redo
    }

    /// Restore a persisted redo stack (see [`redo_stack`](Self::redo_stack)). Requires HEAD
    /// attached ([`TimelineError::NothingToRedo`] otherwise), every entry a known node
    /// ([`TimelineError::UnknownNode`]), and a chain: the top's parent is the current position
    /// and each lower entry's parent is the entry above it ([`TimelineError::NothingToRedo`]).
    /// An empty `v` clears the stack. On error the stack is unchanged.
    pub fn set_redo_stack(&mut self, v: Vec<Hash256>) -> Result<(), TimelineError> {
        if v.is_empty() {
            self.redo.clear();
            return Ok(());
        }
        if !matches!(self.head, Head::Ref(_)) {
            return Err(TimelineError::NothingToRedo);
        }
        let mut above = self.at;
        for h in v.iter().rev() {
            let node = self.timeline.get(*h).ok_or(TimelineError::UnknownNode(*h))?;
            if node.body.parent != above {
                return Err(TimelineError::NothingToRedo);
            }
            above = Some(*h);
        }
        self.redo = v;
        Ok(())
    }

    /// Number of cached depth-interval states.
    pub fn snapshot_count(&self) -> usize {
        self.snapshots.len()
    }

    fn log(&mut self, action: &str, from: Option<Hash256>) {
        let ref_name = match &self.head {
            Head::Ref(n) => Some(n.clone()),
            Head::Detached(_) => None,
        };
        self.reflog.push(ReflogEntry { ref_name, from, to: self.at, action: action.to_owned(), writer: self.writer.clone() });
    }

    /// Copy what is needed to prepare an op on another thread.
    pub fn prepare_base(&self) -> PrepareBase {
        PrepareBase { engine: self.engine.clone(), state: self.state.clone(), at: self.at }
    }

    /// Apply `op` to a clone of the current state without recording it.
    pub fn prepare(&self, op: &dyn Op, ctl: &Control<'_>) -> Result<Prepared, TimelineError> {
        self.prepare_base().prepare(op, ctl)
    }

    /// Record a prepared op as a new node and advance the attached branch (or detached HEAD).
    /// Fails with [`TimelineError::StaleBase`] if the position moved since it was prepared.
    /// Nothing is recorded on failure.
    pub fn commit(&mut self, p: Prepared, meta: Meta) -> Result<(Hash256, Delta), TimelineError> {
        if !p.engine.same_context(&self.engine) {
            return Err(TimelineError::ForeignPrepared);
        }
        if p.base != self.at {
            return Err(TimelineError::StaleBase { expected: p.base, found: self.at });
        }
        if let Head::Ref(name) = &self.head {
            self.timeline.check_ref_name(name)?;
        }
        let check = Check::of_with(self.engine.registry(), self.engine.services(), &p.state, &p.record);
        let known = self.timeline.len();
        let h = self.timeline.insert(Node { body: NodeBody { parent: self.at, op: p.record, meta }, check })?;
        if self.marks > 0 && self.timeline.len() > known {
            self.new_nodes.push(h);
        }
        let from = self.at;
        match self.head.clone() {
            Head::Ref(name) => self.timeline.set_ref(&name, h)?,
            Head::Detached(_) => self.head = Head::Detached(Some(h)),
        }
        let prev = std::mem::replace(&mut self.state, p.state);
        if let Some(f) = from {
            self.remember(f, prev);
        }
        self.at = Some(h);
        self.redo.clear();
        self.log("apply", from);
        self.sync_parked();
        self.maybe_snapshot(h);
        Ok((h, p.delta))
    }

    /// Apply an op at the current position and record it (prepare + commit).
    pub fn apply(&mut self, op: &dyn Op, meta: Meta, ctl: &Control<'_>) -> Result<(Hash256, Delta), TimelineError> {
        let p = self.prepare(op, ctl)?;
        self.commit(p, meta)
    }

    /// Apply a stored-form op (remote clients, scripts) and record it.
    pub fn apply_record(&mut self, rec: OpRecord, meta: Meta, ctl: &Control<'_>) -> Result<(Hash256, Delta), TimelineError> {
        let p = self.prepare_base().prepare_record(rec, ctl)?;
        self.commit(p, meta)
    }

    /// Install `new` as the current state, remembering the one left behind under `left`.
    fn swap_state(&mut self, left: Option<Hash256>, new: State) {
        let old = std::mem::replace(&mut self.state, new);
        if let Some(h) = left {
            self.remember(h, old);
        }
    }

    fn remember(&mut self, h: Hash256, s: State) {
        if self.recent_cap == 0 {
            return;
        }
        self.recent.retain(|(k, _)| *k != h);
        self.recent.push_back((h, s));
        while self.recent.len() > self.recent_cap {
            self.recent.pop_front();
        }
    }

    fn maybe_snapshot(&mut self, h: Hash256) {
        let depth = self.timeline.depth(h).unwrap_or(0);
        if depth > 0 && depth.is_multiple_of(self.snapshot_every) {
            self.store_snapshot(h, self.state.clone());
        }
    }

    fn store_snapshot(&mut self, h: Hash256, s: State) {
        if self.snapshots.insert(h, s).is_none() {
            self.snapshot_order.push_back(h);
            while self.snapshot_order.len() > self.max_snapshots {
                if let Some(old) = self.snapshot_order.pop_front() {
                    self.snapshots.remove(&old);
                }
            }
        }
    }

    fn cached_state(&self, h: Hash256) -> Option<&State> {
        if self.at == Some(h) {
            return Some(&self.state);
        }
        self.recent.iter().find(|(k, _)| *k == h).map(|(_, s)| s).or_else(|| self.snapshots.get(&h))
    }

    /// Replay `nodes` (a chain, each the child of the previous) onto `state`, verifying every
    /// recorded result hash.
    fn replay(
        &self,
        mut state: State,
        nodes: &[Hash256],
        base_depth: usize,
        ctl: &Control<'_>,
        keep_snaps: bool,
        warnings: &mut Vec<TimelineError>,
    ) -> Result<Replayed, TimelineError> {
        let n = nodes.len();
        let mut snaps = Vec::new();
        let mut rebase = Vec::new();
        for (i, h) in nodes.iter().enumerate() {
            if ctl.cancel.is_cancelled() {
                return Err(TimelineError::Cancelled);
            }
            let node = self.timeline.get(*h).ok_or(TimelineError::UnknownNode(*h))?;
            ctl.progress.report(i as f32 / n.max(1) as f32, "replay");
            let scaled = Scaled { inner: ctl.progress, lo: i as f32 / n as f32, hi: (i + 1) as f32 / n as f32 };
            let sub = Control::new(&scaled, ctl.cancel);
            self.engine
                .apply_record(&mut state, &node.body.op, &sub)
                .map_err(|e| if e.is_cancelled() { TimelineError::Cancelled } else { TimelineError::Apply(e) })?;
            if state.hash() != node.check.state {
                let actual = Check::of_with(self.engine.registry(), self.engine.services(), &state, &node.body.op);
                let err = node.check.mismatch(*h, &actual);
                match self.policy {
                    ReplayPolicy::Strict => return Err(err),
                    ReplayPolicy::Warn => warnings.push(err),
                    ReplayPolicy::Rebaseline => {
                        warnings.push(err);
                        rebase.push((*h, actual));
                    }
                }
            }
            if keep_snaps && (base_depth + i + 1).is_multiple_of(self.snapshot_every) {
                snaps.push((*h, state.clone()));
            }
        }
        ctl.progress.report(1.0, "replay");
        Ok(Replayed { state, snaps, rebase })
    }

    /// Reconstruct the state at `target`, replaying from the nearest cached state (current
    /// position, recent positions, depth snapshots) or the root, verifying each node's recorded
    /// result hash. Reports progress and honours cancellation.
    pub fn state_at(&mut self, target: Option<Hash256>, ctl: &Control<'_>) -> Result<State, TimelineError> {
        let Some(target) = target else {
            return Ok(self.engine.registry().new_state());
        };
        if let Some(s) = self.cached_state(target) {
            return Ok(s.clone());
        }
        let path = self.timeline.path_to_root(target)?;
        let start = path.iter().enumerate().rev().find_map(|(i, h)| self.cached_state(*h).map(|s| (i, s.clone())));
        let (state, from) = match start {
            Some((i, s)) => (s, i + 1),
            None => (self.engine.registry().new_state(), 0),
        };
        let mut warnings = Vec::new();
        let r = self.replay(state, &path[from..], from, ctl, true, &mut warnings)?;
        self.warnings.extend(warnings);
        for (h, c) in r.rebase {
            self.timeline.replace_check(h, c)?;
            if !self.rebaselined.contains(&h) {
                self.rebaselined.push(h);
            }
        }
        for (h, s) in r.snaps {
            self.store_snapshot(h, s);
        }
        Ok(r.state)
    }

    /// Reconstruct the state at `h` by replaying every node from the root, using no *state*
    /// cache (no snapshots, no recent states). Ops still use the engine's derived cache; for a
    /// fully cold replay build the engine on [`DerivedCache::disabled`]. For validating
    /// snapshots and for determinism tests.
    pub fn state_at_from_root(&self, h: Hash256, ctl: &Control<'_>) -> Result<State, TimelineError> {
        let path = self.timeline.path_to_root(h)?;
        let mut warnings = Vec::new();
        Ok(self.replay(self.engine.registry().new_state(), &path, 0, ctl, false, &mut warnings)?.state)
    }

    /// Check out a revision. On error the session is unchanged.
    pub fn checkout(&mut self, rev: Rev, ctl: &Control<'_>) -> Result<(), TimelineError> {
        let (head, node) = match rev {
            Rev::Empty => (Head::Detached(None), None),
            Rev::Node(h) => {
                self.timeline.get(h).ok_or(TimelineError::UnknownNode(h))?;
                (Head::Detached(Some(h)), Some(h))
            }
            Rev::Ref(name) => {
                let h = *self.timeline.refs().get(&name).ok_or_else(|| TimelineError::UnknownRef(name.clone()))?;
                (Head::Ref(name), Some(h))
            }
        };
        let state = self.state_at(node, ctl)?;
        let from = self.at;
        self.swap_state(from, state);
        self.head = head;
        self.at = node;
        self.redo.clear();
        self.log("checkout", from);
        Ok(())
    }

    /// Create a branch at the current position and attach HEAD to it.
    pub fn branch(&mut self, name: &str) -> Result<(), TimelineError> {
        let at = self.at.ok_or(TimelineError::EmptyPosition)?;
        self.timeline.create_ref(name, at)?;
        self.head = Head::Ref(name.to_owned());
        self.redo.clear();
        self.log("branch", Some(at));
        Ok(())
    }

    /// Create a branch at node `h` without moving HEAD.
    /// Fails with [`TimelineError::HeadOnBranch`] if HEAD is attached to an unborn branch of
    /// that name (creating it would move HEAD's position without updating the state).
    pub fn create_branch_at(&mut self, name: &str, h: Hash256) -> Result<(), TimelineError> {
        self.check_unborn_head(name)?;
        self.timeline.create_ref(name, h)?;
        let writer = self.writer.clone();
        self.reflog.push(ReflogEntry { ref_name: Some(name.to_owned()), from: None, to: Some(h), action: "branch".to_owned(), writer });
        Ok(())
    }

    /// Reject `name` when HEAD is attached to it but the branch does not exist (unborn).
    fn check_unborn_head(&self, name: &str) -> Result<(), TimelineError> {
        for h in std::iter::once(&self.head).chain(self.parked.as_ref().map(|p| &p.head)) {
            match h {
                Head::Ref(n) if n == name && !self.timeline.refs().contains_key(n) => return Err(TimelineError::HeadOnBranch(n.clone())),
                _ => {}
            }
        }
        Ok(())
    }

    /// While a writer is entered, the branch of the shared HEAD may not be deleted, renamed or
    /// reset from elsewhere: the parked HEAD would name a branch that is gone or moved.
    fn check_parked(&self, name: &str) -> Result<(), TimelineError> {
        match self.parked.as_ref().map(|p| &p.head) {
            Some(Head::Ref(n)) if n == name && self.head != Head::Ref(name.to_owned()) => Err(TimelineError::HeadOnBranch(n.clone())),
            _ => Ok(()),
        }
    }

    /// The parked HEAD stands on the branch the writer just moved: it follows (the shared HEAD
    /// is attached, so it always stands at the tip).
    fn sync_parked(&mut self) {
        if let Some(p) = self.parked.as_mut()
            && matches!(p.head, Head::Ref(_))
            && p.head == self.head
        {
            p.at = self.at;
            p.state = self.state.clone();
        }
    }

    /// Delete a branch. Fails with [`TimelineError::HeadOnBranch`] if HEAD is attached to it.
    /// Its nodes stay in the timeline (checkout-able by hash).
    pub fn delete_branch(&mut self, name: &str) -> Result<(), TimelineError> {
        if self.head == Head::Ref(name.to_owned()) || matches!(self.parked.as_ref().map(|p| &p.head), Some(Head::Ref(n)) if n == name) {
            return Err(TimelineError::HeadOnBranch(name.to_owned()));
        }
        let was = self.timeline.delete_ref(name)?;
        let writer = self.writer.clone();
        self.reflog.push(ReflogEntry {
            ref_name: Some(name.to_owned()),
            from: Some(was),
            to: None,
            action: "delete-branch".to_owned(),
            writer,
        });
        Ok(())
    }

    /// Rename a branch. If HEAD is attached to it, HEAD follows. `to` must be a valid, unused
    /// name (the file/directory rule ignores `from`, which goes away); it may not be the
    /// unborn branch HEAD is attached to ([`TimelineError::HeadOnBranch`]). On error nothing
    /// changes.
    pub fn rename_branch(&mut self, from: &str, to: &str) -> Result<(), TimelineError> {
        let h = *self.timeline.refs().get(from).ok_or_else(|| TimelineError::UnknownRef(from.to_owned()))?;
        if from == to {
            return Ok(());
        }
        if matches!(self.parked.as_ref().map(|p| &p.head), Some(Head::Ref(n)) if n == from || n == to) {
            return Err(TimelineError::HeadOnBranch(from.to_owned()));
        }
        if self.timeline.refs().contains_key(to) {
            return Err(TimelineError::RefExists(to.to_owned()));
        }
        self.check_unborn_head(to)?;
        self.timeline.delete_ref(from)?;
        if let Err(e) = self.timeline.create_ref(to, h) {
            self.timeline.set_ref(from, h)?;
            return Err(e);
        }
        if self.head == Head::Ref(from.to_owned()) {
            self.head = Head::Ref(to.to_owned());
        }
        for (name, f, t) in [(from, Some(h), None), (to, None, Some(h))] {
            let writer = self.writer.clone();
            self.reflog.push(ReflogEntry { ref_name: Some(name.to_owned()), from: f, to: t, action: "rename-branch".to_owned(), writer });
        }
        Ok(())
    }

    /// Move an existing branch to `to` (git reset). If HEAD is attached to it, the session
    /// moves too. Nodes the branch no longer reaches stay in the timeline and remain
    /// checkout-able by hash.
    pub fn reset_branch(&mut self, name: &str, to: Hash256, ctl: &Control<'_>) -> Result<(), TimelineError> {
        if !self.timeline.refs().contains_key(name) {
            return Err(TimelineError::UnknownRef(name.to_owned()));
        }
        self.timeline.get(to).ok_or(TimelineError::UnknownNode(to))?;
        self.check_parked(name)?;
        let attached = self.head == Head::Ref(name.to_owned());
        let state = if attached { Some(self.state_at(Some(to), ctl)?) } else { None };
        let prev_tip = self.timeline.refs().get(name).copied();
        let at = self.at;
        self.timeline.set_ref(name, to)?;
        if let Some(s) = state {
            self.swap_state(at, s);
            self.at = Some(to);
        }
        self.redo.clear();
        let entry = ReflogEntry {
            ref_name: Some(name.to_owned()),
            from: prev_tip,
            to: Some(to),
            action: "reset".to_owned(),
            writer: self.writer.clone(),
        };
        self.reflog.push(entry);
        self.sync_parked();
        Ok(())
    }

    /// Undo the last op by moving the attached branch to the current node's parent (git reset).
    /// The undone node stays in the timeline, so it can still be checked out or branched from;
    /// [`redo`](Self::redo) moves the branch back. Undoing a root deletes the ref (the branch
    /// becomes unborn). Needs HEAD attached.
    ///
    /// Parent states come from the recent-state cache when possible; otherwise they are
    /// replayed without progress reporting (use [`checkout`](Self::checkout) for cancellable
    /// navigation).
    pub fn undo(&mut self) -> Result<(), TimelineError> {
        let Head::Ref(name) = self.head.clone() else {
            return Err(TimelineError::NotAttached);
        };
        let tip = self.at.ok_or(TimelineError::NothingToUndo)?;
        let parent = self.timeline.get(tip).ok_or(TimelineError::UnknownNode(tip))?.body.parent;
        let q = QuietControl::new();
        let state = self.state_at(parent, &q.control())?;
        match parent {
            Some(p) => self.timeline.set_ref(&name, p)?,
            None => {
                self.timeline.delete_ref(&name)?;
            }
        }
        self.swap_state(Some(tip), state);
        self.at = parent;
        self.redo.push(tip);
        self.log("undo", Some(tip));
        self.sync_parked();
        Ok(())
    }

    /// Re-apply the most recently undone node by moving the branch back to it.
    pub fn redo(&mut self) -> Result<(), TimelineError> {
        let Head::Ref(name) = self.head.clone() else {
            return Err(TimelineError::NotAttached);
        };
        let target = *self.redo.last().ok_or(TimelineError::NothingToRedo)?;
        let node = self.timeline.get(target).ok_or(TimelineError::UnknownNode(target))?;
        if node.body.parent != self.at {
            self.redo.clear();
            return Err(TimelineError::NothingToRedo);
        }
        let q = QuietControl::new();
        let state = self.state_at(Some(target), &q.control())?;
        self.timeline.set_ref(&name, target)?;
        let from = self.at;
        self.swap_state(from, state);
        self.at = Some(target);
        self.redo.pop();
        self.log("redo", from);
        self.sync_parked();
        Ok(())
    }

    // ------------------------------------------------------------------ writers

    /// Label new reflog entries with the named writer (`None` for the default writer). Set by
    /// `sm-engine` for the length of a writer's request.
    pub fn set_writer(&mut self, w: Option<String>) {
        self.writer = w;
    }

    /// Whether a writer is entered (see [`enter`](Self::enter)).
    pub fn is_entered(&self) -> bool {
        self.parked.is_some()
    }

    /// The parked shared HEAD while a writer is entered.
    pub fn parked_head(&self) -> Option<&Head> {
        self.parked.as_ref().map(|p| &p.head)
    }

    /// The parked redo stack (the shared one) while a writer is entered.
    pub fn parked_redo(&self) -> Option<&[Hash256]> {
        self.parked.as_ref().map(|p| p.redo.as_slice())
    }

    /// A state this session already holds for node `h` (the current position, the recent
    /// positions or a depth snapshot), without replaying anything.
    pub fn known_state(&self, h: Hash256) -> Option<&State> {
        self.cached_state(h)
    }

    /// The parked shared position while a writer is entered.
    pub fn parked_position(&self) -> Option<Option<Hash256>> {
        self.parked.as_ref().map(|p| p.at)
    }

    /// Park the shared HEAD (head, position, state, redo stack) inside the session and swap a
    /// writer in: its `head`, its `redo` stack, and the state at its position. No reflog entry
    /// is written and `redo` is not validated ([`redo`](Self::redo) checks its own
    /// preconditions). `known` is a state the caller holds for a node; it is used when that
    /// node is the writer's position, else the state comes from the current one, the caches or
    /// replay ([`state_at`](Self::state_at)).
    ///
    /// A `Head::Ref` that does not exist is accepted only when it is the shared HEAD's own
    /// unborn branch ([`TimelineError::UnknownRef`] otherwise). Fails with
    /// [`TimelineError::WriterSpan`] when a writer is already entered. On any error nothing
    /// changed.
    ///
    /// Until [`leave`](Self::leave), the calls of this session act for the writer. Whenever the
    /// writer moves the branch the parked HEAD stands on (apply, undo, redo, a reset while
    /// attached to it) the parked position and state follow, so `leave` can only put them back.
    /// While entered, deleting, renaming or resetting the parked branch from another HEAD fails
    /// with [`TimelineError::HeadOnBranch`].
    pub fn enter(
        &mut self,
        head: Head,
        redo: Vec<Hash256>,
        known: Option<(Hash256, State)>,
        ctl: &Control<'_>,
    ) -> Result<(), TimelineError> {
        if self.parked.is_some() {
            return Err(TimelineError::WriterSpan("a writer is already entered"));
        }
        let target = match &head {
            Head::Ref(n) if !self.timeline.refs().contains_key(n) && self.head == head => {
                self.timeline.check_ref_name(n)?;
                self.at
            }
            _ => Self::resolve_head(&self.timeline, &head)?,
        };
        let state = if target == self.at {
            self.state.clone()
        } else {
            match known {
                Some((h, s)) if Some(h) == target => s,
                _ => self.state_at(target, ctl)?,
            }
        };
        self.parked = Some(Parked {
            head: std::mem::replace(&mut self.head, head),
            at: std::mem::replace(&mut self.at, target),
            state: std::mem::replace(&mut self.state, state),
            redo: std::mem::replace(&mut self.redo, redo),
        });
        Ok(())
    }

    /// Put the parked HEAD back and return where the writer stands. Infallible: the parked
    /// position is kept current at every move of its branch (see [`enter`](Self::enter)).
    /// `None` and no change when no writer is entered. Clears the writer label.
    pub fn leave(&mut self) -> Option<WriterEnd> {
        let p = self.parked.take()?;
        self.writer = None;
        Some(WriterEnd {
            head: std::mem::replace(&mut self.head, p.head),
            at: std::mem::replace(&mut self.at, p.at),
            state: std::mem::replace(&mut self.state, p.state),
            redo: std::mem::replace(&mut self.redo, p.redo),
        })
    }

    /// Record where the session stands (HEAD, position, state, redo, every ref, the reflog
    /// length, the parked HEAD) and start recording which nodes are new, so
    /// [`rollback`](Self::rollback) can put everything back, or [`release`](Self::release)
    /// can keep it. Marks nest last-in first-out.
    pub fn mark(&mut self) -> Mark {
        self.marks += 1;
        Mark {
            head: self.head.clone(),
            at: self.at,
            state: self.state.clone(),
            redo: self.redo.clone(),
            refs: self.timeline.refs().clone(),
            reflog_len: self.reflog.len(),
            new_from: self.new_nodes.len(),
            entered: self.parked.is_some(),
            parked: self.parked.as_ref().map(|p| (p.head.clone(), p.at, p.state.clone(), p.redo.clone())),
            writer: self.writer.clone(),
        }
    }

    /// Keep what happened since `m`.
    pub fn release(&mut self, m: Mark) {
        let _ = m;
        self.marks = self.marks.saturating_sub(1);
        if self.marks == 0 {
            self.new_nodes.clear();
        }
    }

    /// Put the session back where it was at `m`: HEAD, position, state, redo, refs, the parked
    /// HEAD and the reflog; nodes recorded since are removed from the timeline (they are leaves
    /// once the refs are back) and from the caches. Returns the removed nodes, newest first.
    /// Fails, changing nothing, with [`TimelineError::WriterSpan`] when a writer was entered or
    /// left since the mark.
    pub fn rollback(&mut self, m: Mark) -> Result<Vec<Hash256>, TimelineError> {
        if m.entered != self.parked.is_some() {
            return Err(TimelineError::WriterSpan("a writer was entered or left since the mark"));
        }
        self.timeline.restore_refs(m.refs)?;
        let removed: Vec<Hash256> = self.new_nodes.drain(m.new_from.min(self.new_nodes.len())..).rev().collect();
        for h in &removed {
            self.timeline.remove_leaf(*h)?;
        }
        self.recent.retain(|(k, _)| !removed.contains(k));
        self.snapshot_order.retain(|k| !removed.contains(k));
        self.snapshots.retain(|k, _| !removed.contains(k));
        self.head = m.head;
        self.at = m.at;
        self.state = m.state;
        self.redo = m.redo;
        self.reflog.truncate(m.reflog_len);
        self.writer = m.writer;
        if let (Some(p), Some((head, at, state, redo))) = (self.parked.as_mut(), m.parked) {
            *p = Parked { head, at, state, redo };
        }
        self.marks = self.marks.saturating_sub(1);
        if self.marks == 0 {
            self.new_nodes.clear();
        }
        Ok(removed)
    }
}
