//! The writer turn of [`Workspace`] (two-writers design, docs/design/w6/two-writers.md): a
//! request runs inside the writer's own head, the check "does it matter" decides whether a
//! command still means what its writer saw, a conflict lands on a side branch, undo and redo
//! follow the writer, and a script can be made all or nothing.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use sm_op_api::{
    Ancestry, Control, Hash256, Head, Mark, Meeting, OpRecord, QuietControl, Rev as OpRev, RowChanges, State, StateChanges, TimelineError,
};
use sm_protocol::{Conflict, IdRange, Moved, MovedStep, Rev, WriterContext, WriterReply};

use super::{ApplyOptions, ApplyReport, Workspace};
use crate::error::{EngineError, Result, WriterError};

/// Seen pins kept: the state a writer last saw, for at most this many names.
const PINS: usize = 8;
/// Ids a [`Conflict`] names at most.
const CONFLICT_IDS: usize = 50;

pub(super) struct Pin {
    name: String,
    node: Option<Hash256>,
    state: State,
}

#[derive(Default)]
pub(super) struct WriterState {
    pins: VecDeque<Pin>,
    /// The default writer's redo stack when it is a valid chain that no longer fits the tip
    /// (another writer moved the branch since the undo). Kept, written back unchanged.
    pub(super) stale_redo: Option<Vec<Hash256>>,
    /// Open turns and marks: while non-zero nothing is saved, so `.cache/HEAD` and
    /// `.cache/redo.json` always belong to the default writer and a rollback is in memory only.
    pub(super) hold: usize,
    /// Persisted snapshots `commit` skipped while a turn or a mark was open, with the state at
    /// the node: taken by [`Workspace::flush`] once nothing is open and the save is done.
    pub(super) owed_snapshots: Vec<(Hash256, State)>,
}

impl WriterState {
    fn pin(&self, name: &str, node: Option<Hash256>) -> Option<&State> {
        self.pins.iter().find(|p| p.name == name && p.node == node).map(|p| &p.state)
    }
    fn put(&mut self, name: &str, node: Option<Hash256>, state: State) {
        self.pins.retain(|p| p.name != name);
        self.pins.push_back(Pin { name: name.to_owned(), node, state });
        while self.pins.len() > PINS {
            self.pins.pop_front();
        }
    }
}

/// One request of a named writer, between [`Workspace::enter_writer`] and
/// [`Workspace::leave_writer`].
pub struct Turn {
    name: String,
    /// What the writer last saw: `None` = no check.
    seen: Option<Option<Hash256>>,
    /// Where the writer stood when the request began (N).
    tip: Option<Hash256>,
    n_state: State,
    /// The branch the writer is attached to, if any.
    shared: Option<String>,
    s_state: Option<State>,
    changes: Option<StateChanges>,
    admitted: usize,
    conflict: Option<Conflict>,
    force_list: bool,
    diverted: bool,
    /// The default writer's turn ([`Workspace::enter_default`]): no swap, no label.
    default: bool,
}

impl Turn {
    /// The writer's name.
    pub fn name(&self) -> &str {
        &self.name
    }
    /// The position the request began at (N).
    pub fn tip(&self) -> Option<Hash256> {
        self.tip
    }
    /// The position the writer last saw (S): `None` when the request carried no `seen`.
    pub fn seen(&self) -> Option<Option<Hash256>> {
        self.seen
    }
    /// Whether the mesh moved since the writer last saw it and the writer is attached to a
    /// branch, so a command must be checked.
    pub fn needs_check(&self) -> bool {
        self.shared.is_some() && self.seen.is_some_and(|s| s != self.tip)
    }
    /// The conflict recorded by [`Workspace::divert`], if any.
    pub fn conflict(&self) -> Option<&Conflict> {
        self.conflict.as_ref()
    }
    /// Name the script statement (`file:line:col`) that conflicted, for the reply.
    pub fn set_statement(&mut self, at: impl Into<String>) {
        if let Some(c) = self.conflict.as_mut() {
            c.statement = Some(at.into());
        }
    }
    /// What the statement ran after a conflict at the first statement; see
    /// [`Workspace::admit`].
    pub fn statements_admitted(&self) -> usize {
        self.admitted
    }
}

/// The verdict of [`Workspace::admit`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Admit {
    /// The command does not use what changed (or nothing moved): apply it where the writer is.
    Clean,
    /// It uses what changed: run it on the mesh as the writer saw it ([`Workspace::divert`]).
    Conflict(Meeting),
}

/// Whether `name` is a writer name: `[A-Za-z0-9_-]{1,32}`.
pub fn valid_writer_name(name: &str) -> bool {
    (1..=32).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn head_of(rev: &Rev) -> Head {
    match rev {
        Rev::Ref(n) => Head::Ref(n.clone()),
        Rev::Node(h) => Head::Detached(Some(*h)),
        _ => Head::Detached(None),
    }
}

fn node_rev(n: Option<Hash256>) -> Rev {
    n.map_or(Rev::Empty, Rev::Node)
}

fn runs(ids: impl IntoIterator<Item = sm_core::EntityId>) -> Vec<IdRange> {
    let mut by: BTreeMap<sm_core::EntityKind, BTreeSet<u64>> = BTreeMap::new();
    for i in ids {
        by.entry(i.kind()).or_default().insert(i.serial());
    }
    let mut out = Vec::new();
    for (kind, serials) in by {
        let mut it = serials.into_iter();
        let Some(mut first) = it.next() else { continue };
        let mut end = first + 1;
        for s in it {
            if s == end {
                end += 1;
            } else {
                out.push(IdRange { kind, first, end });
                (first, end) = (s, s + 1);
            }
        }
        out.push(IdRange { kind, first, end });
    }
    out
}

fn ranges(r: &sm_op_api::IdRanges) -> Vec<IdRange> {
    r.ranges().map(|(kind, first, end)| IdRange { kind, first, end }).collect()
}

impl Workspace {
    /// Whether a writer turn or a mark is open (nothing is saved meanwhile).
    pub fn held(&self) -> bool {
        self.w.hold > 0
    }

    fn step(&self, node: Hash256, owners: &BTreeMap<Hash256, Option<String>>) -> MovedStep {
        let op = self.timeline().get(node).map(|n| n.body.op.name.clone()).unwrap_or_default();
        MovedStep { node, op, writer: owners.get(&node).cloned().flatten() }
    }

    /// For every node the session recorded, the writer of its newest `apply` entry in the
    /// reflog (`None` for the default writer or an unlabelled entry). Newest wins: the same op
    /// on the same parent by two writers is one node.
    fn owners(&self) -> BTreeMap<Hash256, Option<String>> {
        let mut m = BTreeMap::new();
        for e in self.session.reflog() {
            if e.action == "apply"
                && let Some(to) = e.to
            {
                m.insert(to, e.writer.clone());
            }
        }
        m
    }

    /// The named writer that made the step `node`, per the reflog; `None` for the default
    /// writer, an unowned step (trimmed log) or an unknown node.
    pub fn step_owner(&self, node: Hash256) -> Option<String> {
        self.owners().get(&node).cloned().flatten()
    }

    pub(super) fn owners_pub(&self) -> BTreeMap<Hash256, Option<String>> {
        self.owners()
    }

    pub(super) fn steps_above(&self, a: Option<Hash256>, b: Option<Hash256>) -> Vec<Hash256> {
        self.steps_between(a, b)
    }

    /// The nodes from the common ancestor of `a` and `b` (exclusive) down to `b`, oldest first.
    fn steps_between(&self, a: Option<Hash256>, b: Option<Hash256>) -> Vec<Hash256> {
        let tl = self.timeline();
        let anc = tl.common_ancestor(a, b);
        let mut out = Vec::new();
        let mut cur = b;
        while cur != anc {
            let Some(h) = cur else { break };
            out.push(h);
            cur = tl.get(h).and_then(|n| n.body.parent);
        }
        out.reverse();
        out
    }

    // ------------------------------------------------------------------ enter and leave

    /// Begin a named writer's request: park the shared HEAD and run the request in the
    /// writer's own head (`ctx.head`, else where the shared HEAD stands) with its own redo
    /// stack. Nothing is saved until [`leave_writer`](Self::leave_writer). Every refusal
    /// leaves the workspace as it was: `bad-writer` (name or head), `head-lost` (the writer's
    /// branch is gone), `seen-unknown` (the node it last saw is not in the timeline).
    pub fn enter_writer(&mut self, ctx: &WriterContext, ctl: &Control<'_>) -> Result<Turn> {
        if !valid_writer_name(&ctx.name) {
            return Err(WriterError::BadWriter(format!("`{}` is not [A-Za-z0-9_-]{{1,32}}", ctx.name)).into());
        }
        if self.session.is_entered() {
            return Err(WriterError::BadWriter("a writer turn is already open".into()).into());
        }
        let seen = self.parse_seen(ctx.seen.as_ref())?;
        let head = ctx.head.as_ref().map_or_else(|| self.session.head().clone(), head_of);
        match &head {
            Head::Ref(n) if !self.timeline().refs().contains_key(n) && self.session.head() != &head => {
                let (now, why) = self.head_lost(n);
                return Err(WriterError::HeadLost { was: n.clone(), now: Box::new(now), why }.into());
            }
            Head::Detached(Some(h)) if self.timeline().get(*h).is_none() => return Err(WriterError::SeenUnknown(*h).into()),
            _ => {}
        }
        // The state at the writer's position, if a pin holds it.
        let target = match &head {
            Head::Ref(n) => self.timeline().refs().get(n).copied(),
            Head::Detached(h) => *h,
        };
        let known = self.w.pin(&ctx.name, target).cloned().zip(target).map(|(s, h)| (h, s));
        self.session.enter(head.clone(), ctx.redo.clone(), known, ctl)?;
        self.session.set_writer(Some(ctx.name.clone()));
        self.w.hold += 1;
        Ok(Turn {
            name: ctx.name.clone(),
            seen,
            tip: self.session.position(),
            n_state: self.session.state().clone(),
            shared: match &head {
                Head::Ref(n) => Some(n.clone()),
                Head::Detached(_) => None,
            },
            s_state: None,
            changes: None,
            admitted: 0,
            conflict: None,
            force_list: false,
            diverted: false,
            default: false,
        })
    }

    /// `seen` of a request as a position: `None` = no check; `Some(None)` = the empty state.
    fn parse_seen(&self, seen: Option<&Rev>) -> Result<Option<Option<Hash256>>> {
        Ok(match seen {
            None => None,
            Some(Rev::Empty) => Some(None),
            Some(Rev::Node(h)) => {
                if self.timeline().get(*h).is_none() {
                    return Err(WriterError::SeenUnknown(*h).into());
                }
                Some(Some(*h))
            }
            Some(_) => return Err(WriterError::BadWriter("`seen` must be a node or \"empty\"".into()).into()),
        })
    }

    /// Begin a request of the **default writer** (the CLI, "the user") that opts in to the
    /// check with `--seen` (two-writers design 1.5). No swap: the request runs on the shared
    /// HEAD and the shared redo stack, as a plain call does; its steps carry no label; a
    /// conflict goes to a side branch `<shared>.user.<n>` and **moves the shared HEAD to it**.
    /// Autosave stays as it is outside a divert: after a divert call [`flush`](Self::flush).
    /// Refused with `seen-unknown` if the node is not in the timeline.
    pub fn enter_default(&mut self, seen: Option<&Rev>) -> Result<Turn> {
        if self.session.is_entered() {
            return Err(WriterError::BadWriter("a writer turn is already open".into()).into());
        }
        let seen = self.parse_seen(seen)?;
        let head = self.session.head().clone();
        Ok(Turn {
            name: "user".to_owned(),
            seen,
            tip: self.session.position(),
            n_state: self.session.state().clone(),
            shared: match &head {
                Head::Ref(n) => Some(n.clone()),
                Head::Detached(_) => None,
            },
            s_state: None,
            changes: None,
            admitted: 0,
            conflict: None,
            force_list: false,
            diverted: false,
            default: true,
        })
    }

    /// Where a writer whose branch `was` is gone goes: the `into` of the adopt that took it,
    /// else the `<shared>` of a side-branch name, else the shared HEAD.
    fn head_lost(&self, was: &str) -> (Rev, String) {
        let log = self.session.reflog();
        let tl = self.timeline();
        let deleted = log.iter().rev().find(|e| e.action == "delete-branch" && e.ref_name.as_deref() == Some(was));
        if let Some(d) = deleted
            && let Some(was_tip) = d.from
            && let Some(into) = log
                .iter()
                .rev()
                .find(|e| e.action == "reset" && e.to == Some(was_tip) && e.ref_name.as_deref().is_some_and(|n| tl.refs().contains_key(n)))
        {
            let into = into.ref_name.clone().unwrap_or_default();
            return (Rev::Ref(into.clone()), format!("it was adopted into {into}"));
        }
        let mut parts = was.rsplitn(3, '.');
        if let (Some(_n), Some(_w), Some(shared)) = (parts.next(), parts.next(), parts.next())
            && tl.refs().contains_key(shared)
        {
            return (Rev::Ref(shared.to_owned()), "it was deleted".to_owned());
        }
        let head = match self.session.parked_head().unwrap_or_else(|| self.session.head()) {
            Head::Ref(n) => Rev::Ref(n.clone()),
            Head::Detached(h) => node_rev(*h),
        };
        (head, "it was deleted".to_owned())
    }

    /// The state at the position the writer last saw, from the pin, the session's own caches,
    /// or (when `replay`) a replay. `None` when it is not in memory and `replay` is off.
    fn s_state(&mut self, turn: &mut Turn, replay: bool) -> Result<Option<State>> {
        if let Some(s) = &turn.s_state {
            return Ok(Some(s.clone()));
        }
        let Some(seen) = turn.seen else { return Ok(None) };
        let found = match seen {
            None => Some(self.session.engine().registry().new_state()),
            Some(h) => self
                .w
                .pin(&turn.name, Some(h))
                .cloned()
                .or_else(|| (turn.tip == Some(h)).then(|| turn.n_state.clone()))
                .or_else(|| self.session.known_state(h).cloned()),
        };
        let state = match found {
            Some(s) => Some(s),
            None if replay => {
                let q = QuietControl::new();
                let s = self.session.state_at(seen, &q.control());
                self.note_replay();
                Some(s?)
            }
            None => None,
        };
        turn.s_state = state.clone();
        Ok(state)
    }

    /// `changes(S, N)`, computed once per turn.
    fn ensure_changes(&mut self, turn: &mut Turn) -> Result<()> {
        if turn.changes.is_some() {
            return Ok(());
        }
        let Some(seen) = turn.seen else { return Ok(()) };
        let s = self.s_state(turn, true)?.ok_or_else(|| EngineError::BadRequest("state at seen unavailable".into()))?;
        let anc = self.timeline().common_ancestor(seen, turn.tip);
        let ch = if anc == seen || anc == turn.tip {
            turn.n_state.changes_since(&s, Ancestry::Linear)
        } else {
            let q = QuietControl::new();
            let a = self.session.state_at(anc, &q.control());
            self.note_replay();
            let a = a?;
            turn.n_state.changes_since(&s, Ancestry::Common(&a))
        };
        turn.changes = Some(ch);
        Ok(())
    }

    // ------------------------------------------------------------------ the check

    /// Decide whether the command `rec` still means what its writer saw. With `seen` equal to
    /// the tip, with no `seen`, or on a detached head, it is [`Admit::Clean`] and nothing is
    /// computed. Otherwise `changes(S, N)` is computed once, and the command's
    /// [`uses`](sm_op_api::Op::reads) are checked against it: for the first command of a turn
    /// in both S and the current state; for later statements of a script in the current state
    /// only (that suffices because `reads` is self-certifying).
    pub fn admit(&mut self, turn: &mut Turn, rec: &OpRecord) -> Result<Admit> {
        let first = turn.admitted == 0;
        turn.admitted += 1;
        if !turn.needs_check() {
            return Ok(Admit::Clean);
        }
        self.ensure_changes(turn)?;
        let reg = self.registry().clone();
        let mut all = vec![reg.uses_of(rec, self.session.state())];
        if first && let Some(s) = self.s_state(turn, false)? {
            all.push(reg.uses_of(rec, &s));
        }
        let ch = turn.changes.as_ref().ok_or_else(|| EngineError::BadRequest("no changes".into()))?;
        for u in &all {
            if let Some(mut m) = ch.meets(u) {
                // A later statement may use what an earlier one of this turn created. Those ids are at or
                // above N's counters: the turn's own new entities, which a reply bound (a literal one in that
                // range already conflicted at statement 0). Their number can equal a `gone` id of S (a take
                // back lowered N's counter), but they are not that entity, so they are not what changed.
                if !first {
                    m.ids.retain(|id| id.serial() < turn.n_state.next_serial(id.kind()));
                    if m.ids.is_empty() && m.settings.is_empty() && m.unknown.is_empty() && !m.everything {
                        continue;
                    }
                }
                return Ok(Admit::Conflict(m));
            }
        }
        Ok(Admit::Clean)
    }

    /// Whether a **literal** entity id of a script, with this serial and kind, can mean one
    /// entity at S and another at N: its serial is at or above the smaller of the two `next`
    /// counters while the counters differ (two-writers design, section 2.4). A script with such
    /// a literal conflicts at statement 0.
    pub fn literal_id_ambiguous(&mut self, turn: &mut Turn, id: sm_core::EntityId) -> Result<bool> {
        if !turn.needs_check() {
            return Ok(false);
        }
        let Some(s) = self.s_state(turn, true)? else { return Ok(false) };
        let (a, b) = (s.next_serial(id.kind()), turn.n_state.next_serial(id.kind()));
        Ok(a != b && id.serial() >= a.min(b))
    }

    /// Whether a literal id of a script that is not live now was live where its writer last looked
    /// and is gone since (another writer deleted it). The script meant that entity, so it conflicts
    /// and runs on S, like a command that names a `gone` id.
    pub fn literal_id_gone(&mut self, turn: &mut Turn, id: sm_core::EntityId) -> Result<bool> {
        if !turn.needs_check() {
            return Ok(false);
        }
        self.ensure_changes(turn)?;
        Ok(turn.changes.as_ref().is_some_and(|ch| ch.gone.contains(id)))
    }

    /// The smallest free name `<shared>.<writer>.<n>`.
    fn side_name(&self, shared: &str, writer: &str) -> String {
        (1u32..)
            .map(|n| format!("{shared}.{writer}.{n}"))
            .find(|c| self.timeline().check_ref_name(c).is_ok())
            .unwrap_or_else(|| format!("{shared}.{writer}.0"))
    }

    fn conflict_of(&self, turn: &Turn, m: &Meeting, branch: Option<String>) -> Conflict {
        let mut c = Conflict::new(
            m.ids.iter().copied().take(CONFLICT_IDS).collect(),
            turn.shared.clone().unwrap_or_default(),
            node_rev(turn.seen.unwrap_or(turn.tip)),
        );
        c.settings = m.settings.clone();
        c.everything = m.everything || !m.unknown.is_empty();
        c.branch = branch;
        c
    }

    /// Run `run` (an apply, or a whole script) on the mesh as the writer saw it, after
    /// [`admit`](Self::admit) answered [`Admit::Conflict`]: detach at S, run, and only if it
    /// succeeded create the branch `<shared>.<writer>.<n>` at the result and put the writer on
    /// it. The shared branch is untouched. If `run` fails, everything is rolled back (no ref,
    /// no node, no reflog entry), the error is returned and the turn's conflict has no branch.
    /// Either way the turn's reply carries the conflict.
    pub fn divert<T>(&mut self, turn: &mut Turn, why: Meeting, run: impl FnOnce(&mut Workspace) -> Result<T>) -> Result<T> {
        let shared = turn.shared.clone().ok_or_else(|| EngineError::BadRequest("a detached writer has no branch to divert from".into()))?;
        let seen = turn.seen.ok_or_else(|| EngineError::BadRequest("no seen: nothing to divert from".into()))?;
        let s_state = self.s_state(turn, true)?.ok_or_else(|| EngineError::BadRequest("state at seen unavailable".into()))?;
        let mark = self.session.mark();
        // A commit inside the run clears the default writer's kept stale redo stack: a failed run puts it back.
        let (kept_stale, owed) = (self.w.stale_redo.clone(), self.w.owed_snapshots.len());
        self.w.hold += 1;
        let result = (|| {
            let rev = match seen {
                None => OpRev::Empty,
                Some(h) => {
                    let _ = self.session.seed_state(h, s_state.clone());
                    OpRev::Node(h)
                }
            };
            self.session.checkout(rev, &QuietControl::new().control())?;
            let out = run(self)?;
            let name = self.side_name(&shared, &turn.name);
            self.session.branch(&name)?;
            Ok::<_, EngineError>((out, name))
        })();
        self.w.hold -= 1;
        match result {
            Ok((out, name)) => {
                self.session.release(mark);
                turn.conflict = Some(self.conflict_of(turn, &why, Some(name)));
                turn.diverted = true;
                Ok(out)
            }
            Err(e) => {
                let _ = self.session.rollback(mark);
                self.w.stale_redo = kept_stale;
                self.w.owed_snapshots.truncate(owed);
                self.forget_removed();
                turn.conflict = Some(self.conflict_of(turn, &why, None));
                Err(e)
            }
        }
    }

    /// Drop from `dirty` nodes a rollback removed from the timeline.
    fn forget_removed(&mut self) {
        let Workspace { session, project, .. } = self;
        if let Some(p) = project.as_mut() {
            p.dirty.retain(|h| session.timeline().get(*h).is_some());
        }
    }

    // ------------------------------------------------------------------ leave

    /// Give the writer's request its reply and put the shared HEAD back (it cannot fail). The
    /// reply carries the writer's head, the position it has now seen, its redo stack, and,
    /// when the mesh moved since it last looked, `moved` (what the others did: steps, taken
    /// back, born, gone and reborn ids and changed rows, complete) and, for a command that used
    /// what changed, `conflict`. `seen` advances only past what a **listed** `moved` told: if
    /// the state at the old `seen` is not in memory and the request moves nothing
    /// (a read), the reply lists the steps only (`listed: false`) and `seen` stays.
    ///
    /// Nothing is saved: call [`flush`](Self::flush) afterwards.
    pub fn leave_writer(&mut self, turn: Turn) -> WriterReply {
        let Some(end) = self.session.leave() else {
            return WriterReply::new(turn.name, Rev::Empty, Rev::Empty, vec![]);
        };
        self.w.hold = self.w.hold.saturating_sub(1);
        self.reply_of(turn, end.head, end.at, end.redo, end.state)
    }

    /// The reply of an **default writer's** request begun with [`enter_default`](Self::enter_default):
    /// as [`leave_writer`](Self::leave_writer), with the shared HEAD (it may have moved to a
    /// side branch) and the shared redo stack as the writer's own. Nothing is saved: call
    /// [`flush`](Self::flush).
    pub fn leave_default(&mut self, turn: Turn) -> WriterReply {
        let head = self.session.head().clone();
        let redo = self.shared_redo().to_vec();
        self.reply_of(turn, head, self.session.position(), redo, self.session.state().clone())
    }

    fn reply_of(&mut self, mut turn: Turn, end_head: Head, p: Option<Hash256>, end_redo: Vec<Hash256>, end_state: State) -> WriterReply {
        let head: Rev = end_head.into();
        let to = turn.tip;
        let mut reply = WriterReply::new(turn.name.clone(), head, node_rev(p), end_redo);
        reply.conflict = turn.conflict.take();
        let mut advanced = true;
        if let Some(seen) = turn.seen
            && seen != to
        {
            let to_state = turn.n_state.clone();
            let owners = self.owners();
            let mut moved = Moved::new(node_rev(seen), node_rev(to), false);
            moved.steps = self.steps_between(seen, to).into_iter().map(|h| self.step(h, &owners)).collect();
            moved.taken_back = self.steps_between(to, seen).into_iter().map(|h| self.step(h, &owners)).collect();
            let replay = turn.force_list;
            let s = self.s_state(&mut turn, replay).ok().flatten();
            match s {
                Some(s) => {
                    let anc = self.timeline().common_ancestor(seen, to);
                    let ch = if anc == seen || anc == to {
                        Some(to_state.changes_since(&s, Ancestry::Linear))
                    } else {
                        let q = QuietControl::new();
                        let a = self.session.state_at(anc, &q.control());
                        a.ok().map(|a| to_state.changes_since(&s, Ancestry::Common(&a)))
                    };
                    match ch {
                        Some(ch) => fill(&mut moved, &ch),
                        None => advanced = false,
                    }
                }
                None => advanced = false,
            }
            if !moved.steps.is_empty() || !moved.taken_back.is_empty() || moved.listed {
                reply.moved = Some(moved);
            }
        }
        if !advanced {
            if let Some(seen) = turn.seen {
                reply.seen = node_rev(seen);
            }
        } else {
            self.w.put(&turn.name, p, end_state);
        }
        reply
    }

    /// Save what a turn or a mark held back, if autosave is on and nothing else is open.
    pub fn flush(&mut self) -> Result<()> {
        if self.w.hold != 0 {
            return Ok(());
        }
        self.autosave(None)?;
        self.take_owed_snapshots(false);
        Ok(())
    }

    /// Take the persisted snapshots `commit` skipped under a hold, for the nodes a rollback did
    /// not remove and that are still on the path of a ref (a snapshot is read only on HEAD's
    /// path). With `saved_only`, a node not yet on disk stays owed for the next [`flush`](Self::flush).
    /// A snapshot is only an accelerator: a failure is a warning.
    fn take_owed_snapshots(&mut self, saved_only: bool) {
        if self.w.hold != 0 || self.w.owed_snapshots.is_empty() || self.s.read_only || self.project.is_none() {
            return;
        }
        let owed = std::mem::take(&mut self.w.owed_snapshots);
        for (node, state) in owed {
            let tl = self.session.timeline();
            let on_path = tl.refs().values().any(|t| tl.common_ancestor(Some(node), Some(*t)) == Some(node));
            if tl.get(node).is_none() || !on_path {
                continue;
            }
            if saved_only && self.project.as_ref().is_some_and(|p| p.dirty.contains(&node)) {
                self.w.owed_snapshots.push((node, state));
                continue;
            }
            if let Err(e) = self.snapshot_of(node, &state) {
                self.warnings.push(format!("snapshot at {node} failed: {e}"));
            }
        }
    }

    // ------------------------------------------------------------------ undo and redo

    /// A named writer's undo: the writer's own newest step **on the line it saw** (walk from its
    /// `seen` towards the root to the first step it made). If that step is the tip it is undone
    /// (and goes on the writer's redo stack); if someone built on top of it the undo is
    /// refused with `undo-built-on`; if it is no longer on the branch, with `taken-back`; if the
    /// writer made no step on the line, with `nothing-of-yours`. Nothing changes on a refusal.
    pub fn undo_in(&mut self, turn: &mut Turn) -> Result<()> {
        self.writable()?;
        turn.force_list = true;
        let tip = self.session.position();
        let owners = self.owners();
        let mut cur = turn.seen.unwrap_or(tip);
        let mut mine = None;
        while let Some(h) = cur {
            // The default writer owns the unlabelled steps and the unowned ones (a trimmed log).
            let owned = match owners.get(&h) {
                Some(w) if turn.default => w.is_none(),
                Some(w) => w.as_deref() == Some(turn.name.as_str()),
                None => turn.default,
            };
            if owned {
                mine = Some(h);
                break;
            }
            cur = self.timeline().get(h).and_then(|n| n.body.parent);
        }
        let Some(t) = mine else {
            return if matches!(self.session.head(), Head::Ref(_)) {
                Err(WriterError::NothingOfYours.into())
            } else {
                Err(TimelineError::NotAttached.into())
            };
        };
        if Some(t) == tip {
            let r = self.session.undo();
            self.note_replay();
            r?;
            self.touch_default_writer();
            return Ok(());
        }
        let step = self.step(t, &owners);
        let on_path = tip.is_some_and(|tp| self.timeline().path_to_root(tp).is_ok_and(|p| p.contains(&t)));
        if on_path {
            let above = self.steps_between(Some(t), tip).into_iter().map(|h| self.step(h, &owners)).collect();
            return Err(WriterError::UndoBuiltOn { step: Box::new(step), above }.into());
        }
        let by = self.session.reflog().iter().rev().find(|e| e.action == "undo" && e.from == Some(t)).map(|e| MovedStep {
            node: t,
            op: step.op.clone(),
            writer: e.writer.clone(),
        });
        Err(WriterError::TakenBack { step: Box::new(step), by: by.map(Box::new) }.into())
    }

    /// A named writer's redo: today's redo when the top of the writer's stack hangs on the
    /// tip; otherwise refused with `redo-built-on` naming the steps now on top, and **the stack
    /// is kept**.
    pub fn redo_in(&mut self, turn: &mut Turn) -> Result<()> {
        self.writable()?;
        turn.force_list = true;
        let Some(top) = self.session.redo_stack().last().copied() else {
            return self.session.redo().map_err(Into::into);
        };
        let tip = self.session.position();
        let parent = self.timeline().get(top).and_then(|n| n.body.parent);
        if parent != tip {
            let owners = self.owners();
            let above = self.steps_between(parent, tip).into_iter().map(|h| self.step(h, &owners)).collect();
            return Err(WriterError::RedoBuiltOn { step: Box::new(self.step(top, &owners)), above }.into());
        }
        let r = self.session.redo();
        self.note_replay();
        r.map_err(Into::into)
    }

    // ------------------------------------------------------------------ adopt, delete

    /// Make `into` point at the tip of `branch`, then delete `branch`. A fast-forward when
    /// `into`'s tip is an ancestor of `branch`'s; otherwise `into`'s old tip is first kept as
    /// `<into>.kept.<n>`. The requester ends attached to `into` (it is checked out first, so
    /// the branch it stood on can be deleted). All or nothing.
    pub fn adopt(&mut self, branch: &str, into: &str) -> Result<()> {
        self.writable()?;
        if branch == into {
            return Err(EngineError::BadRequest("adopt: `branch` and `into` are the same branch".into()));
        }
        let refs = self.timeline().refs();
        let tip_b = *refs.get(branch).ok_or_else(|| TimelineError::UnknownRef(branch.to_owned()))?;
        let tip_i = *refs.get(into).ok_or_else(|| TimelineError::UnknownRef(into.to_owned()))?;
        let ff = self.timeline().common_ancestor(Some(tip_i), Some(tip_b)) == Some(tip_i);
        if matches!(self.session.parked_head(), Some(Head::Ref(n)) if n == branch) {
            return Err(WriterError::BranchInUse(branch.to_owned()).into());
        }
        let mark = self.session.mark();
        self.w.hold += 1;
        let q = QuietControl::new();
        let r = (|| {
            if !ff {
                let kept = (1u32..)
                    .map(|n| format!("{into}.kept.{n}"))
                    .find(|c| self.timeline().check_ref_name(c).is_ok())
                    .unwrap_or_else(|| format!("{into}.kept.0"));
                self.session.create_branch_at(&kept, tip_i)?;
            }
            self.session.checkout(OpRev::Ref(into.to_owned()), &q.control())?;
            self.session.reset_branch(into, tip_b, &q.control())?;
            self.session.delete_branch(branch)
        })();
        self.w.hold -= 1;
        self.note_replay();
        match r {
            Ok(()) => {
                self.session.release(mark);
                self.touch_default_writer();
                self.autosave(None)
            }
            Err(e) => {
                let _ = self.session.rollback(mark);
                self.forget_removed();
                Err(e.into())
            }
        }
    }

    // ------------------------------------------------------------------ all or nothing

    /// Start recording so everything that follows can be taken back by
    /// [`rollback`](Self::rollback) (an all-or-nothing script on a shared mesh). Nothing is
    /// saved until the mark is released or rolled back, so a rollback is in memory only. Marks
    /// nest last-in first-out.
    pub fn mark(&mut self) -> WsMark {
        self.w.hold += 1;
        WsMark(self.session.mark(), self.w.stale_redo.clone(), self.w.owed_snapshots.len())
    }

    /// Keep what happened since the mark.
    pub fn release(&mut self, m: WsMark) {
        self.session.release(m.0);
        self.w.hold = self.w.hold.saturating_sub(1);
        self.take_owed_snapshots(true);
    }

    /// Put HEAD, position, redo stack, refs, reflog and the timeline back as they were at the
    /// mark. Returns the nodes removed. Files outside the timeline (exports) are not undone.
    pub fn rollback(&mut self, m: WsMark) -> Result<Vec<Hash256>> {
        self.w.hold = self.w.hold.saturating_sub(1);
        let removed = self.session.rollback(m.0)?;
        // The default writer's kept stale redo stack is put back: a commit inside the mark cleared it.
        self.w.stale_redo = m.1;
        self.w.owed_snapshots.truncate(m.2);
        self.forget_removed();
        Ok(removed)
    }

    /// The default writer's own redo state is superseded by its action.
    pub(super) fn touch_default_writer(&mut self) {
        if !self.session.is_entered() {
            self.w.stale_redo = None;
        }
    }

    // ------------------------------------------------------------------ whole requests

    fn run_turn<T>(
        &mut self,
        ctx: &WriterContext,
        f: impl FnOnce(&mut Workspace, &mut Turn) -> Result<T>,
    ) -> (Result<T>, Option<WriterReply>) {
        let ctl = QuietControl::new();
        let mut turn = match self.enter_writer(ctx, &ctl.control()) {
            Ok(t) => t,
            Err(e) => return self.refuse(ctx, e),
        };
        let mut r = f(self, &mut turn);
        let reply = self.leave_writer(turn);
        if let Err(e) = self.flush() {
            r = r.and(Err(e));
        }
        (r, Some(reply))
    }

    /// The reply of a request that was refused at entry: a `head-lost` writer is moved to where
    /// the log says, and a `seen-unknown` one gets the tip as `seen` (the one case where `seen`
    /// advances without a list: there is nothing to list against).
    fn refuse<T>(&mut self, ctx: &WriterContext, e: EngineError) -> (Result<T>, Option<WriterReply>) {
        let mut again = ctx.clone();
        match &e {
            EngineError::Writer(WriterError::HeadLost { now, .. }) => again.head = Some((**now).clone()),
            EngineError::Writer(WriterError::SeenUnknown(_)) => again.seen = None,
            _ => return (Err(e), None),
        }
        let ctl = QuietControl::new();
        let reply = self.enter_writer(&again, &ctl.control()).ok().map(|t| self.leave_writer(t));
        (Err(e), reply)
    }

    /// Apply an op for a named writer: enter, check, apply (or divert to a side branch on a
    /// conflict), leave. Returns the apply's own result (the node and delta it made) and the
    /// writer's reply.
    pub fn apply_json_as(
        &mut self,
        ctx: &WriterContext,
        op: &str,
        params: serde_json::Value,
        o: &ApplyOptions,
        ctl: &Control<'_>,
    ) -> (Result<ApplyReport>, Option<WriterReply>) {
        self.run_turn(ctx, |ws, turn| {
            ws.writable()?;
            let version = match o.version {
                Some(v) => v,
                None => ws.registry().op_version(op)?,
            };
            let rec = OpRecord::new(op, version, params.clone()).map_err(TimelineError::from)?;
            match ws.admit(turn, &rec)? {
                Admit::Clean => ws.apply_json_with(op, params, o, ctl),
                Admit::Conflict(m) => ws.divert(turn, m, |ws| ws.apply_json_with(op, params, o, ctl)),
            }
        })
    }

    fn run_default<T>(
        &mut self,
        seen: Option<&Rev>,
        f: impl FnOnce(&mut Workspace, &mut Turn) -> Result<T>,
    ) -> (Result<T>, Option<WriterReply>) {
        let mut turn = match self.enter_default(seen) {
            Ok(t) => t,
            Err(e) => {
                // `seen-unknown`: the reply gets the tip as `seen`, as for a named writer.
                let reply = matches!(e, EngineError::Writer(WriterError::SeenUnknown(_)))
                    .then(|| self.enter_default(None).ok().map(|t| self.leave_default(t)))
                    .flatten();
                return (Err(e), reply);
            }
        };
        let mut r = f(self, &mut turn);
        let reply = self.leave_default(turn);
        if let Err(e) = self.flush() {
            r = r.and(Err(e));
        }
        (r, Some(reply))
    }

    /// Apply an op for the default writer that gave `seen` (`smesh --seen`): checked like a
    /// named writer's, unlabelled, and on a conflict run on the mesh it saw on a side branch
    /// `<shared>.user.<n>` that the shared HEAD moves to (see [`enter_default`](Self::enter_default)).
    pub fn apply_json_seen(
        &mut self,
        seen: Option<&Rev>,
        op: &str,
        params: serde_json::Value,
        o: &ApplyOptions,
        ctl: &Control<'_>,
    ) -> (Result<ApplyReport>, Option<WriterReply>) {
        self.run_default(seen, |ws, turn| {
            ws.writable()?;
            let version = match o.version {
                Some(v) => v,
                None => ws.registry().op_version(op)?,
            };
            let rec = OpRecord::new(op, version, params.clone()).map_err(TimelineError::from)?;
            match ws.admit(turn, &rec)? {
                Admit::Clean => ws.apply_json_with(op, params, o, ctl),
                Admit::Conflict(m) => ws.divert(turn, m, |ws| ws.apply_json_with(op, params, o, ctl)),
            }
        })
    }

    /// The default writer's undo with `--seen`: its own newest step (labelled by nobody) on the
    /// line it saw, refused like a named writer's (`undo-built-on`, `taken-back`,
    /// `nothing-of-yours`). Without `--seen` call [`undo`](Self::undo): it undoes the tip.
    pub fn undo_seen(&mut self, seen: Option<&Rev>) -> (Result<()>, Option<WriterReply>) {
        self.run_default(seen, |ws, turn| ws.undo_in(turn))
    }

    /// The default writer's redo with `--seen`: [`redo`](Self::redo) and a reply.
    pub fn redo_seen(&mut self, seen: Option<&Rev>) -> (Result<()>, Option<WriterReply>) {
        self.run_default(seen, |ws, turn| {
            turn.force_list = true;
            ws.redo()
        })
    }

    /// A named writer's undo, see [`undo_in`](Self::undo_in).
    pub fn undo_as(&mut self, ctx: &WriterContext) -> (Result<()>, Option<WriterReply>) {
        self.run_turn(ctx, |ws, turn| ws.undo_in(turn))
    }

    /// A named writer's redo, see [`redo_in`](Self::redo_in).
    pub fn redo_as(&mut self, ctx: &WriterContext) -> (Result<()>, Option<WriterReply>) {
        self.run_turn(ctx, |ws, turn| ws.redo_in(turn))
    }

    /// Move only the writer: check out a revision.
    pub fn checkout_as(&mut self, ctx: &WriterContext, rev: OpRev) -> (Result<()>, Option<WriterReply>) {
        self.run_turn(ctx, |ws, turn| {
            turn.force_list = true;
            ws.checkout_with(rev, &QuietControl::new().control())
        })
    }

    /// Move only the writer: fork a branch at `at` (default: where the writer is) and attach to it.
    pub fn fork_as(&mut self, ctx: &WriterContext, name: &str, at: Option<Hash256>) -> (Result<()>, Option<WriterReply>) {
        self.run_turn(ctx, |ws, turn| {
            turn.force_list = true;
            ws.fork(name, at)
        })
    }

    /// Adopt `branch` into `into` for a named writer (see [`adopt`](Self::adopt)).
    pub fn adopt_as(&mut self, ctx: &WriterContext, branch: &str, into: &str) -> (Result<()>, Option<WriterReply>) {
        self.run_turn(ctx, |ws, turn| {
            turn.force_list = true;
            ws.adopt(branch, into)
        })
    }

    /// Delete a branch for a named writer: refused for the writer's own branch and for the one
    /// the shared HEAD stands on (`branch-in-use`).
    pub fn delete_branch_as(&mut self, ctx: &WriterContext, name: &str) -> (Result<()>, Option<WriterReply>) {
        self.run_turn(ctx, |ws, _| ws.delete_branch(name))
    }

    /// A read-only request of a named writer: runs `f` in the writer's head. The state at an
    /// old `seen` that is not in memory is not replayed: the reply lists the steps only and
    /// `seen` stays.
    pub fn read_as<T>(&mut self, ctx: &WriterContext, f: impl FnOnce(&Workspace) -> Result<T>) -> (Result<T>, Option<WriterReply>) {
        self.run_turn(ctx, |ws, _| f(ws))
    }
}

fn fill(m: &mut Moved, ch: &StateChanges) {
    m.born = ranges(&ch.born);
    m.gone = ranges(&ch.gone);
    m.reborn = ranges(&ch.reborn);
    m.listed = true;
    for (name, c) in &ch.layers {
        match c {
            Some(RowChanges::Rows { ids, global }) => {
                if !ids.is_empty() {
                    m.changed.insert(name.clone(), runs(ids.iter().copied()));
                }
                if *global {
                    m.settings.push(name.clone());
                }
            }
            _ => m.unknown.push(name.clone()),
        }
    }
}

/// A mark taken with [`Workspace::mark`].
pub struct WsMark(Mark, Option<Vec<Hash256>>, usize);
