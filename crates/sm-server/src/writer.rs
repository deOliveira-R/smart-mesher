//! The server's side of two writers on one live mesh (docs/design/w6/two-writers.md): a request
//! that carries a [`WriterContext`] runs inside that writer's own head, is checked against what
//! the writer last saw, and answers with the writer's new context.
//!
//! The engine does the work ([`Workspace::enter_writer`], [`admit`](Workspace::admit),
//! [`divert`](Workspace::divert), [`mark`](Workspace::mark)); this module only routes protocol
//! requests to it and makes a script on a shared mesh all or nothing.

use std::collections::BTreeMap;

use serde_json::Value;
use sm_engine::{Admit, ApplyOptions, EngineError, Turn, Workspace, WriterError};
use sm_op_api::{Meeting, OpRecord, QuietControl};
use sm_protocol::{ApplyResult, Request, RpcError, WriterContext, WriterReply};

use crate::error::SessionError;
use crate::host::{Gate, status_result, to_json};
use crate::server::{Server, run_script_on};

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

fn to_session(e: RpcError) -> SessionError {
    let mut s = SessionError::new(e.kind, e.message);
    s.data = e.data;
    s
}

/// The check of a script on a shared mesh, statement by statement.
struct TurnGate<'t> {
    turn: &'t mut Turn,
}

impl Gate for TurnGate<'_> {
    fn admit(&mut self, ws: &mut Workspace, rec: &OpRecord) -> Result<Option<Meeting>, SessionError> {
        if self.turn.needs_check() {
            // A literal id of the script can mean one entity at the mesh the writer saw and
            // another here. The interpreter does not tell a literal from an id bound to an
            // earlier statement's result, so any id in the ambiguous range conflicts: safe, and
            // coarse only for a script that creates and then names entities while the mesh moved.
            let mut ids = Vec::new();
            ids_in(&rec.params, &mut ids);
            for id in ids {
                if ws.literal_id_ambiguous(self.turn, id)? {
                    let mut m = Meeting::default();
                    m.ids.push(id);
                    return Ok(Some(m));
                }
            }
        }
        Ok(match ws.admit(self.turn, rec)? {
            Admit::Conflict(m) => Some(m),
            _ => None,
        })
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
                    if let Value::Object(m) = &mut e.data {
                        m.insert("rolled_back".into(), Value::Bool(true));
                    }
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
            Some(r) => r.map_err(to_session),
            None => Err(diverted.err().map_or_else(|| SessionError::internal("divert ran nothing"), SessionError::from)),
        }
    }
}
