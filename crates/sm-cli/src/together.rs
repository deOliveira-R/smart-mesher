//! What a client that shares a live mesh keeps between calls (docs/design/w6/two-writers.md,
//! section 1.2): its head, the node it last saw and its own redo stack. The warm session sends
//! them with every command and stores them in `.cache/writers/<name>.json` (gitignored), so a
//! restarted client still knows what its agent was last told. The file is written and read only
//! by the client, never by the server or a cold command.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sm_protocol::{Conflict, Endpoint, Hash256, Moved, Request, Rev, RpcError, WriterContext, WriterReply};

/// The position of a writer's last reply. It is a node hash, never the per-process `rev`, so it
/// survives a restart of the client or of the server.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Ctx {
    #[serde(default)]
    pub(crate) head: Option<Rev>,
    #[serde(default)]
    pub(crate) seen: Option<Rev>,
    #[serde(default)]
    pub(crate) redo: Vec<Hash256>,
}

impl Ctx {
    /// The envelope field for writer `name`.
    pub(crate) fn wire(&self, name: &str) -> WriterContext {
        let mut w = WriterContext::new(name);
        w.head.clone_from(&self.head);
        w.seen.clone_from(&self.seen);
        w.redo.clone_from(&self.redo);
        w
    }

    /// The context the server's reply hands back.
    pub(crate) fn of(reply: &WriterReply) -> Self {
        Self { head: Some(reply.head.clone()), seen: Some(reply.seen.clone()), redo: reply.redo.clone() }
    }
}

/// What the others did in between, and what became of the command, from the replies of one run.
#[derive(Debug, Default)]
pub(crate) struct Told {
    pub(crate) moved: Option<Moved>,
    pub(crate) conflict: Option<Conflict>,
}

/// The endpoint of a command that gave `--seen`: every request of the command goes with the
/// command line's writer context (the default writer, "the user") and the node it last saw, and
/// what comes back is kept in [`Told`] and merged into the result as `session`.
pub(crate) struct SeenEp<'a> {
    pub(crate) inner: &'a mut dyn Endpoint,
    pub(crate) ctx: WriterContext,
    pub(crate) told: &'a mut Told,
}

impl<'a> SeenEp<'a> {
    pub(crate) fn new(inner: &'a mut dyn Endpoint, seen: Rev, told: &'a mut Told) -> Self {
        let mut ctx = WriterContext::new(sm_server::DEFAULT_WRITER);
        ctx.seen = Some(seen);
        Self { inner, ctx, told }
    }
}

impl Endpoint for SeenEp<'_> {
    fn call(&mut self, req: Request) -> Result<Value, RpcError> {
        // The session around a command is not a request of the writer.
        if matches!(req, Request::Open { .. } | Request::Save | Request::Catalog) {
            return self.inner.call(req);
        }
        let (r, reply) = self.inner.call_as(req, Some(&self.ctx));
        let mut stamp = serde_json::Map::new();
        if let Some(w) = reply {
            if self.told.moved.is_none() && self.told.conflict.is_none() {
                self.told.moved.clone_from(&w.moved);
                self.told.conflict.clone_from(&w.conflict);
            }
            if let Some(m) = &w.moved {
                stamp.insert("moved".into(), serde_json::to_value(m).unwrap_or(Value::Null));
            }
            if let Some(c) = &w.conflict {
                stamp.insert("conflict".into(), serde_json::to_value(c).unwrap_or(Value::Null));
            }
        }
        match r {
            Ok(Value::Object(mut m)) if !stamp.is_empty() => {
                m.insert("session".into(), Value::Object(stamp));
                Ok(Value::Object(m))
            }
            other => other,
        }
    }
}

fn file(root: &Path, name: &str) -> PathBuf {
    root.join(".cache").join("writers").join(format!("{name}.json"))
}

/// The context stored for `name`, if any.
pub(crate) fn load(root: &Path, name: &str) -> Option<Ctx> {
    serde_json::from_slice(&std::fs::read(file(root, name)).ok()?).ok()
}

/// Store the context of `name` (written to a temporary file and renamed). A failure is not an
/// error: the file is a memory aid, and a client without it sends no `seen` and is not checked
/// once, which the server answers with the current position.
pub(crate) fn store(root: &Path, name: &str, ctx: &Ctx) {
    let path = file(root, name);
    let Some(dir) = path.parent() else { return };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let Ok(bytes) = serde_json::to_vec(ctx) else { return };
    if std::fs::write(&tmp, bytes).is_ok() && std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_context_survives_a_restart_as_node_hashes() {
        let dir = std::env::temp_dir().join(format!("smw-together-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(load(&dir, "agent"), None);
        let ctx = Ctx { head: Some(Rev::Ref("main".into())), seen: Some(Rev::Node(Hash256::of(b"n"))), redo: vec![Hash256::of(b"r")] };
        store(&dir, "agent", &ctx);
        assert_eq!(load(&dir, "agent"), Some(ctx.clone()));
        assert_eq!(load(&dir, "agent-2"), None, "names do not share a file");
        let w = ctx.wire("agent");
        assert_eq!((w.name.as_str(), w.seen.clone(), w.redo.len()), ("agent", ctx.seen.clone(), 1));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
