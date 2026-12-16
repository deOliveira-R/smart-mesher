//! The server's side of two writers on one live mesh (docs/design/w6/two-writers.md): a request
//! that carries a [`WriterContext`] runs inside that writer's own head, is checked against what
//! the writer last saw, and answers with the writer's new context.
//!
//! The engine does the work ([`Workspace::enter_writer`], [`admit`](Workspace::admit),
//! [`divert`](Workspace::divert), [`mark`](Workspace::mark)); this module only routes protocol
//! requests to it and makes a script on a shared mesh all or nothing.

use std::collections::BTreeMap;

use serde_json::Value;
use sm_core::EntityId;
use sm_engine::{Admit, ApplyOptions, EngineError, Turn, Workspace, WriterError};
use sm_op_api::{Meeting, OpRecord, QuietControl};
use sm_protocol::{ApplyResult, Request, RpcError, WriterContext, WriterReply};

use crate::error::SessionError;
use crate::host::{Gate, status_result, to_json};
use crate::server::{Server, run_script_on};

/// The line a rolled-back script's reply leads with (`data.rolled_back_note`).
pub const ROLLED_BACK_NOTE: &str = "rolled back: another writer works on this mesh, so nothing of this script was kept.";

/// The writer name of the command line: "the user". A request that carries it acts on the shared
/// HEAD (there is no swap), and opts in to the check with `seen`.
pub const DEFAULT_WRITER: &str = "user";

/// Every entity id that appears as a string in `v`.
fn ids_in(v: &Value, out: &mut Vec<sm_core::EntityId>) {
    match v {
        Value::String(s) => out.extend(s.parse::<sm_core::EntityId>().ok()),
        Value::Array(a) => a.iter().for_each(|x| ids_in(x, out)),
        Value::Object(m) => m.values().for_each(|x| ids_in(x, out)),
        _ => {}
    }
}

/// How many target ids the `undid` field names.
const TARGETS_SHOWN: usize = 3;

fn to_session(e: RpcError) -> SessionError {
    let mut s = SessionError::new(e.kind, e.message);
    s.data = e.data;
    s
}

/// An error of a script whose statements were rolled back: they are not shown as having happened
/// (`events` moves to `undone_events`) and `state` is the hash the mesh has now.
fn mark_undone(e: &mut RpcError, state: impl serde::Serialize) {
    if let Value::Object(m) = &mut e.data {
        m.insert("rolled_back".into(), Value::Bool(true));
        m.insert("rolled_back_note".into(), Value::String(ROLLED_BACK_NOTE.into()));
        if let Some(done) = m.insert("events".into(), Value::Array(Vec::new())) {
            m.insert("undone_events".into(), done);
        }
        if let Ok(h) = serde_json::to_value(state) {
            m.insert("state".into(), h);
        }
    }
}

/// The check of a script on a shared mesh, statement by statement.
struct TurnGate<'t> {
    turn: &'t mut Turn,
}

impl Gate for TurnGate<'_> {
    fn admit(&mut self, ws: &mut Workspace, rec: &OpRecord, literals: &[EntityId]) -> Result<Option<Meeting>, SessionError> {
        if self.turn.needs_check() {
            // A literal id of the script can mean one entity at the mesh the writer saw and
            // another here. The interpreter marks the ids it took from an earlier statement's
            // result as bound: those follow the numbering of this mesh and are fine. Only a
            // literal id in the ambiguous range conflicts.
            for id in literals {
                if ws.literal_id_ambiguous(self.turn, *id)? {
                    let mut m = Meeting::default();
                    m.ids.push(*id);
                    return Ok(Some(m));
                }
            }
        }
        Ok(match ws.admit(self.turn, rec)? {
            Admit::Conflict(m) => Some(m),
            _ => None,
        })
    }

    fn literal_not_live(&mut self, ws: &mut Workspace, id: EntityId) -> Result<Option<Meeting>, SessionError> {
        if self.turn.needs_check() && (ws.literal_id_ambiguous(self.turn, id)? || ws.literal_id_gone(self.turn, id)?) {
            let mut m = Meeting::default();
            m.ids.push(id);
            return Ok(Some(m));
        }
        Ok(None)
    }

    fn undo(&mut self, ws: &mut Workspace) -> Result<(), SessionError> {
        // The default writer without `--seen` takes back the tip, as a lone command line does.
        if self.turn.name() == DEFAULT_WRITER && self.turn.seen().is_none() { Ok(ws.undo()?) } else { Ok(ws.undo_in(self.turn)?) }
    }

    fn redo(&mut self, ws: &mut Workspace) -> Result<(), SessionError> {
        if self.turn.name() == DEFAULT_WRITER { Ok(ws.redo()?) } else { Ok(ws.redo_in(self.turn)?) }
    }
}

impl Server {
    /// Route one request of a writer.
    pub(crate) fn writer_call(&mut self, req: Request, ctx: &WriterContext) -> (Result<Value, RpcError>, Option<WriterReply>) {
        let default = ctx.name == DEFAULT_WRITER;
        // The typed command line carries the default writer only when other clients are attached.
        let others = default || self.writers.iter().any(|n| *n != ctx.name);
        self.writers.insert(ctx.name.clone());
        let (r, reply) = match req {
            // Not on the request line of a writer: the session around it.
            Request::Catalog | Request::Open { .. } | Request::Save => return (self.call_plain(req), None),
            Request::Apply { op, params, version } => {
                let opts = ApplyOptions { version, ..ApplyOptions::default() };
                let ctl = QuietControl::new();
                let (r, reply) = if default {
                    self.ws.apply_json_seen(ctx.seen.as_ref(), &op, params, &opts, &ctl.control())
                } else {
                    self.ws.apply_json_as(ctx, &op, params, &opts, &ctl.control())
                };
                (r.map_err(SessionError::from).and_then(|r| to_json(&ApplyResult::new(r.node, r.state, r.delta))), reply)
            }
            // A typed `smesh undo` takes back the tip, whoever made it (ruling F16 item 3).
            Request::Undo if default && ctx.seen.is_none() => self.turn(ctx, |srv, _| srv.dispatch(Request::Undo)),
            Request::Undo => {
                let (r, reply) = if default { self.ws.undo_seen(ctx.seen.as_ref()) } else { self.ws.undo_as(ctx) };
                self.then_status(ctx, r, reply)
            }
            Request::Redo => {
                let (r, reply) = if default { self.ws.redo_seen(ctx.seen.as_ref()) } else { self.ws.redo_as(ctx) };
                self.then_status(ctx, r, reply)
            }
            Request::Checkout { rev } if !default => {
                let (r, reply) = self.ws.checkout_as(ctx, rev);
                self.then_status(ctx, r, reply)
            }
            Request::Branch { name, at } if !default => {
                let (r, reply) = self.ws.fork_as(ctx, &name, at);
                self.then_status(ctx, r, reply)
            }
            Request::Adopt { branch, into } => {
                if default {
                    self.turn(ctx, |srv, _| {
                        srv.ws.adopt(&branch, &into).map_err(Into::into).and_then(|()| to_json(&status_result(&srv.ws)))
                    })
                } else {
                    let (r, reply) = self.ws.adopt_as(ctx, &branch, &into);
                    self.then_status(ctx, r, reply)
                }
            }
            Request::Delete { name } => {
                self.turn(ctx, |srv, _| srv.ws.delete_branch(&name).map_err(Into::into).and_then(|()| to_json(&status_result(&srv.ws))))
            }
            Request::ScriptRun { text, path, includes } => {
                self.turn(ctx, |srv, turn| srv.script_in_turn(turn, others, &text, path.as_deref(), includes))
            }
            // Reads, and the moves of the default writer: the ordinary dispatch, inside the turn.
            other => self.turn(ctx, |srv, _| srv.dispatch(other)),
        };
        (r.map_err(RpcError::from), reply)
    }

    /// The newest step of the shared branch when a named writer made it: `{node, op, writer,
    /// targets}`, the typed field of a `timeline.undo` result (`undid`). `None` for a step of
    /// the default writer and for an empty branch, so a lone writer's replies do not change.
    pub(crate) fn tip_step_of_another_writer(&self) -> Option<Value> {
        let node = self.ws.status().position?;
        let writer = self.ws.step_owner(node)?;
        let op = self.ws.timeline().get(node)?.body.op.clone();
        let mut ids = Vec::new();
        ids_in(&op.params, &mut ids);
        ids.sort();
        ids.dedup();
        let targets: Vec<String> = ids.iter().take(TARGETS_SHOWN).map(ToString::to_string).collect();
        Some(serde_json::json!({ "node": node.to_hex(), "op": op.name, "writer": writer, "targets": targets }))
    }

    fn call_plain(&mut self, req: Request) -> Result<Value, RpcError> {
        use sm_protocol::Endpoint;
        self.call(req)
    }

    /// After a move of the writer (undo, redo, checkout, fork, adopt): the status as the writer sees it.
    fn then_status(
        &mut self,
        ctx: &WriterContext,
        r: Result<(), EngineError>,
        reply: Option<WriterReply>,
    ) -> (Result<Value, SessionError>, Option<WriterReply>) {
        let out = match r {
            Err(e) => Err(SessionError::from(e)),
            Ok(()) if ctx.name == DEFAULT_WRITER => to_json(&status_result(&self.ws)),
            Ok(()) => {
                // The writer's own head is not the shared one: ask inside a turn that stands where
                // the reply left it.
                let mut again = ctx.clone();
                if let Some(r) = &reply {
                    again.head = Some(r.head.clone());
                    again.seen = Some(r.seen.clone());
                    again.redo.clone_from(&r.redo);
                }
                match self.ws.read_as(&again, |ws| Ok(status_result(ws))) {
                    (Ok(st), _) => to_json(&st),
                    (Err(e), _) => Err(e.into()),
                }
            }
        };
        (out, reply)
    }

    /// Run `f` inside the writer's turn: enter, run, leave, save what is owed. A refusal at entry
    /// (`head-lost`, `seen-unknown`) runs nothing and still tells the writer where it now stands.
    pub(crate) fn turn<T>(
        &mut self,
        ctx: &WriterContext,
        f: impl FnOnce(&mut Server, &mut Turn) -> Result<T, SessionError>,
    ) -> (Result<T, SessionError>, Option<WriterReply>) {
        let default = ctx.name == DEFAULT_WRITER;
        let q = QuietControl::new();
        let entered = if default { self.ws.enter_default(ctx.seen.as_ref()) } else { self.ws.enter_writer(ctx, &q.control()) };
        let mut turn = match entered {
            Ok(t) => t,
            Err(e) => return self.refused(ctx, e),
        };
        let mut r = f(self, &mut turn);
        let reply = if default { self.ws.leave_default(turn) } else { self.ws.leave_writer(turn) };
        if let Err(e) = self.ws.flush()
            && r.is_ok()
        {
            r = Err(e.into());
        }
        (r, Some(reply))
    }

    fn refused<T>(&mut self, ctx: &WriterContext, e: EngineError) -> (Result<T, SessionError>, Option<WriterReply>) {
        let mut again = ctx.clone();
        match &e {
            EngineError::Writer(WriterError::HeadLost { now, .. }) => again.head = Some((**now).clone()),
            EngineError::Writer(WriterError::SeenUnknown(_)) => again.seen = None,
            _ => return (Err(e.into()), None),
        }
        let q = QuietControl::new();
        let default = ctx.name == DEFAULT_WRITER;
        let entered = if default { self.ws.enter_default(again.seen.as_ref()) } else { self.ws.enter_writer(&again, &q.control()) };
        let reply = entered.ok().map(|t| if default { self.ws.leave_default(t) } else { self.ws.leave_writer(t) });
        let _ = self.ws.flush();
        (Err(e.into()), reply)
    }

    /// `script.run` for a writer. On a shared mesh (`shared`, or the mesh moved since the writer
    /// saw it) the script is all or nothing: a failure rolls every statement back, and a statement
    /// that uses what changed rolls back too and runs the whole script again on the mesh the
    /// writer saw, kept on a side branch if it succeeds. A lone writer keeps today's behaviour:
    /// the statements before a failure stay applied.
    fn script_in_turn(
        &mut self,
        turn: &mut Turn,
        shared: bool,
        text: &str,
        path: Option<&str>,
        includes: BTreeMap<String, String>,
    ) -> Result<Value, SessionError> {
        if !(shared || turn.needs_check()) {
            return run_script_on(&mut self.ws, text, path, includes, None).0.map_err(to_session);
        }
        let mark = self.ws.mark();
        let (res, stopped) = {
            let mut gate = TurnGate { turn: &mut *turn };
            run_script_on(&mut self.ws, text, path, includes.clone(), Some(&mut gate))
        };
        let Some(meeting) = stopped else {
            return match res {
                Ok(v) => {
                    self.ws.release(mark);
                    Ok(v)
                }
                Err(mut e) => {
                    self.ws.rollback(mark)?;
                    mark_undone(&mut e, self.ws.state_hash());
                    Err(to_session(e))
                }
            };
        };
        self.ws.rollback(mark)?;
        let mut out: Option<Result<Value, RpcError>> = None;
        let diverted = self.ws.divert(turn, meeting, |ws| {
            let (r, _) = run_script_on(ws, text, path, includes, None);
            let ok = r.is_ok();
            out = Some(r);
            if ok { Ok(()) } else { Err(EngineError::BadRequest("the script fails on the mesh as the writer saw it".into())) }
        });
        match out {
            // The retry failed too and was thrown away with the divert: what it did is not shown as done.
            Some(Err(mut e)) => {
                mark_undone(&mut e, self.ws.state_hash());
                Err(to_session(e))
            }
            Some(Ok(v)) => Ok(v),
            None => Err(diverted.err().map_or_else(|| SessionError::internal("divert ran nothing"), SessionError::from)),
        }
    }
}

#[cfg(test)]
mod tests {
    use sm_core::EntityId;

    use super::*;

    /// A gate that lets everything run and records the literal ids of every statement.
    struct Recorder(Vec<EntityId>);

    impl Gate for Recorder {
        fn admit(&mut self, _: &mut Workspace, _: &OpRecord, literals: &[EntityId]) -> Result<Option<Meeting>, SessionError> {
            self.0.extend_from_slice(literals);
            Ok(None)
        }
        fn undo(&mut self, _: &mut Workspace) -> Result<(), SessionError> {
            Ok(())
        }
        fn redo(&mut self, _: &mut Workspace) -> Result<(), SessionError> {
            Ok(())
        }
    }

    const MAKE: &str = "model.create_brick(x: 1.0, y: 1.0, z: 1.0)";

    fn literals_of(prefix_bricks: usize, script: &str) -> Vec<String> {
        let mut srv = Server::new(crate::standard_with(Some("tester".into()), Some("2026-12-16T00:00:00Z".into()))).expect("server");
        for _ in 0..prefix_bricks {
            run_script_on(&mut srv.ws, MAKE, None, BTreeMap::new(), None).0.expect("brick");
        }
        let mut rec = Recorder(Vec::new());
        let (r, stopped) = run_script_on(&mut srv.ws, script, None, BTreeMap::new(), Some(&mut rec));
        r.unwrap_or_else(|e| panic!("{script}: {e} {}", e.data));
        assert!(stopped.is_none());
        rec.0.iter().map(ToString::to_string).collect()
    }

    /// Rows 25 and 27: a literal id reaches the check in every spelling, an id the script bound does not.
    #[test]
    fn literal_ids_reach_the_gate_and_bound_ones_do_not() {
        // Row 25: V1 and V2 exist; the script makes a brick and names V2 by a literal.
        for sp in ["Volume#2", "\"Volume#2\"", "Volume#(1 + 1)", "ents(\"Volume#2\")"] {
            let got = literals_of(2, &format!("let b = {MAKE}\nmesh.size(targets: {sp}, size: 0.5)\n"));
            assert_eq!(got, ["TopoVolume#2"], "{sp}");
        }
        let got = literals_of(2, &format!("let b = {MAKE}\nmesh.size(targets: b.volume, size: 0.5)\n"));
        assert!(got.is_empty(), "a bound id is not a literal: {got:?}");
        // Row 27: three bricks made, the second named by its number (V3 with one brick before).
        for sp in ["Volume#3", "\"Volume#3\"", "Volume#(1 + 2)"] {
            let got = literals_of(1, &format!("let a = {MAKE}\nlet b = {MAKE}\nlet c = {MAKE}\nmesh.size(targets: {sp}, size: 0.5)\n"));
            assert_eq!(got, ["TopoVolume#3"], "{sp}");
        }
        let all = format!("let a = {MAKE}\nlet b = {MAKE}\nlet c = {MAKE}\n");
        for body in [
            "mesh.size(targets: b.volume, size: 0.5)",
            "mesh.size(targets: [a.volume[0], c.volume[0]], size: 0.5)",
            "mesh.size(targets: (a.volume | b.volume), size: 0.5)",
            "for v in c.volume { mesh.size(targets: v, size: 0.5) }",
        ] {
            let got = literals_of(1, &format!("{all}{body}\n"));
            assert!(got.is_empty(), "{body}: {got:?}");
        }
        // A bound id mixed with a literal one: only the literal is listed.
        let got = literals_of(1, &format!("let a = {MAKE}\nmesh.size(targets: [a.volume[0], Volume#1], size: 0.5)\n"));
        assert_eq!(got, ["TopoVolume#1"]);
        // A batch: the literal inside a member is listed, a `$i.role` reference is not.
        let got = literals_of(
            1,
            "batch {\n  let a = model.create_brick(x: 1.0, y: 1.0, z: 1.0)\n  mesh.size(targets: a.volume, size: 0.5)\n  mesh.size(targets: Volume#1, size: 0.4)\n}\n",
        );
        assert_eq!(got, ["TopoVolume#1"]);
    }
}
