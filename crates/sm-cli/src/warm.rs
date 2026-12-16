//! The warm per-project server (S21): one process per project that keeps the replayed workspace
//! between `smesh` calls. See `DESIGN.md`, "Warm per-project server", for the protocol, the
//! election by lock, the identity handshake, the disk fingerprint and the exit rules.
//!
//! Unix only (a Unix domain socket under the user's temp directory); on other platforms every
//! function is a no-op and every call is cold.

use std::path::Path;

use sm_protocol::Endpoint;

use crate::{Settings, together};

/// Whether a command may use or start a warm server.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Warm {
    /// Cold: build the workspace in this process.
    #[default]
    Never,
    /// Use a live server of the project if there is one; never start one.
    Attach,
    /// Use a live server, or start one (`--warm`, `SMESH_WARM=1`).
    Start,
    /// `smesh mcp` on a project: every tool call is one atomic connection to the project's warm
    /// server (started on demand), so the MCP client shares one live state with every other
    /// client, and every reply carries a `session` stamp that tells a client the state moved.
    Mcp,
    /// `smesh serve` (stdio, WebSocket and the viewer) on a project: the same, without stamps.
    Serve,
}

/// Seconds without a connection after which a server exits (`SMESH_WARM_IDLE_SECS` overrides).
pub const DEFAULT_IDLE_SECS: u64 = 600;

/// A client endpoint of the live warm server of the project in `settings`, started on demand when
/// `settings.warm` is [`Warm::Start`]. `None` means "go cold": no usable server, the
/// platform has none, or the identity of the running server differed (it has been retired).
/// `Err` means a server is alive but does not answer within the bound (`project busy: warm
/// server pid N`): going cold would only hit its project lock, so the caller stops there.
pub fn attach(settings: &Settings) -> Result<Option<Box<dyn Endpoint>>, String> {
    imp::attach(settings)
}

/// Ask the warm server of `project`, if one is running, to exit, and wait until it has released
/// the project. Called before any cold command opens the project, so a server is never a surprise
/// `Locked` error. Every wait is bounded; a server that does not answer or release in time is a
/// `project busy: warm server pid N` error (it keeps the project lock, so a cold open could not
/// succeed anyway, and nothing is touched).
pub fn retire(project: &Path) -> Result<(), String> {
    imp::retire(project)
}

/// What `smesh warm status` reports for `project`.
pub fn status(project: &Path) -> String {
    imp::status(project)
}

/// Run the server for `settings.project` in this process until it exits (idle, project gone,
/// retired). `smesh warm serve`; started by [`attach`].
pub fn serve(settings: &Settings) -> Result<(), String> {
    imp::serve(settings)
}

#[cfg(not(unix))]
mod imp {
    use super::*;

    pub(super) fn attach(_: &Settings) -> Result<Option<Box<dyn Endpoint>>, String> {
        Ok(None)
    }
    pub(super) fn retire(_: &Path) -> Result<(), String> {
        Ok(())
    }
    pub(super) fn status(_: &Path) -> String {
        "no warm server on this platform".to_owned()
    }
    pub(super) fn serve(_: &Settings) -> Result<(), String> {
        Err("the warm server needs a Unix domain socket; this platform has none".to_owned())
    }
}

#[cfg(unix)]
mod imp {
    use std::collections::BTreeMap;
    use std::fs::{self, OpenOptions};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::os::unix::process::CommandExt;
    use std::path::PathBuf;
    use std::process::Stdio;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
    use std::time::{Duration, Instant, UNIX_EPOCH};

    use serde_json::{Value, json};
    use sm_protocol::{Envelope, Hash256, Request, Response, RpcError, WriterContext, WriterReply};

    use super::*;

    /// How long a client waits for a server to bind its socket, or to release the project.
    const STARTUP_WAIT: Duration = Duration::from_secs(60);
    const RETIRE_WAIT: Duration = Duration::from_secs(30);
    /// How long a client waits for an answer of the server (hello, retire, ping): the server
    /// serves one connection at a time, so this is also how long a call may queue behind another
    /// client's command (`SMESH_WARM_WAIT_SECS` overrides).
    const DEFAULT_WAIT_SECS: u64 = 60;
    /// How long the server waits for the next line of a connection, or for a write to be taken,
    /// before it drops the connection (`SMESH_WARM_READ_SECS` overrides). Time spent inside a
    /// request does not count.
    const DEFAULT_READ_SECS: u64 = 30;

    fn env_secs(var: &str, default: u64) -> Duration {
        Duration::from_secs(std::env::var(var).ok().and_then(|s| s.parse().ok()).filter(|&n| n > 0).unwrap_or(default))
    }

    fn client_wait() -> Duration {
        env_secs("SMESH_WARM_WAIT_SECS", DEFAULT_WAIT_SECS)
    }
    const POLL: Duration = Duration::from_millis(20);
    /// How often a server tells a client that waits for it that it is alive and what it does.
    const BEAT: Duration = Duration::from_millis(250);
    /// How often a waiting client tells its user (stderr) what the server is doing.
    const NOTE_EVERY: Duration = Duration::from_secs(10);
    /// Longest path `sun_path` can hold on the platforms we know (macOS 104, Linux 108).
    const MAX_SOCK_PATH: usize = 100;

    struct Paths {
        sock: PathBuf,
        lock: PathBuf,
    }

    /// The caller's uid, read from a file this process creates.
    fn my_uid(dir: &Path) -> Option<u32> {
        let probe = dir.join(format!("smesh-uid-probe-{}", std::process::id()));
        let f = OpenOptions::new().write(true).create(true).truncate(true).open(&probe).ok()?;
        let uid = f.metadata().ok()?.uid();
        let _ = fs::remove_file(&probe);
        Some(uid)
    }

    /// Where the socket directories are looked for, in order: the caller's temporary directory,
    /// then `/tmp`. A Unix socket path holds about 100 bytes, and a temporary directory deep in
    /// a sandbox or a CI runner can use most of them, so the first base whose socket path fits
    /// is used. The choice depends only on the environment (`TMPDIR`) and the uid, never on the
    /// project, so every client and the server of one environment agree on it.
    fn socket_bases() -> Vec<PathBuf> {
        let mut v = vec![std::env::temp_dir()];
        let fallback = PathBuf::from("/tmp");
        if !v.contains(&fallback) {
            v.push(fallback);
        }
        v
    }

    /// Socket and lock of the project at the canonical path `root`. The directory is private to
    /// the caller (0700, owned by them) or there are no paths. `create` makes it. The error
    /// says why there are none.
    fn paths_checked(root: &Path, create: bool) -> Result<Paths, String> {
        let key = Hash256::of(root.as_os_str().as_encoded_bytes()).to_hex();
        let mut why = Vec::new();
        for tmp in socket_bases() {
            let Some(uid) = my_uid(&tmp) else {
                why.push(format!("{} is not writable", tmp.display()));
                continue;
            };
            let dir = tmp.join(format!("smesh-warm-{uid}"));
            let sock = dir.join(format!("{}.sock", &key[..16]));
            if sock.as_os_str().len() >= MAX_SOCK_PATH {
                why.push(format!(
                    "a socket under {} would need {} characters (limit {})",
                    tmp.display(),
                    sock.as_os_str().len(),
                    MAX_SOCK_PATH - 1
                ));
                continue;
            }
            if create {
                match fs::DirBuilder::new().mode(0o700).create(&dir) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(format!("cannot create {}: {e}", dir.display())),
                }
            }
            let meta = fs::symlink_metadata(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            if !meta.is_dir() || meta.uid() != uid || meta.permissions().mode() & 0o077 != 0 {
                return Err(format!("{} is not a private directory of yours (it must be a directory with mode 0700)", dir.display()));
            }
            return Ok(Paths { lock: dir.join(format!("{}.lock", &key[..16])), sock });
        }
        Err(why.join("; "))
    }

    fn paths(root: &Path, create: bool) -> Option<Paths> {
        paths_checked(root, create).ok()
    }

    fn canonical_project(settings: &Settings) -> Option<PathBuf> {
        let root = fs::canonicalize(settings.project.as_ref()?).ok()?;
        root.join("project.toml").is_file().then_some(root)
    }

    /// Everything that makes a warm answer differ from a cold one the caller would get.
    fn identity(root: &Path, settings: &Settings) -> String {
        let exe = std::env::current_exe().ok();
        let (len, mtime) = exe
            .as_ref()
            .and_then(|e| fs::metadata(e).ok())
            .map(|m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos())))
            .unwrap_or((0, 0));
        let text = format!(
            "{}\0{:?}\0{len}\0{mtime}\0{}\0{:?}\0{:?}",
            crate::version_line(),
            exe,
            root.display(),
            settings.author,
            settings.fixed_time
        );
        Hash256::of(text.as_bytes()).to_hex()
    }

    fn control(op: &str) -> String {
        json!({ "smesh-warm": 1, "op": op }).to_string()
    }

    fn send_line(w: &mut impl Write, line: &str) -> std::io::Result<()> {
        w.write_all(line.as_bytes())?;
        w.write_all(b"\n")?;
        w.flush()
    }

    fn read_value(r: &mut impl BufRead) -> Option<Value> {
        let mut line = String::new();
        (r.read_line(&mut line).ok()? > 0).then(|| serde_json::from_str(&line).ok()).flatten()
    }

    /// True when no live server holds the lock (a stale file is not a server).
    fn lock_free(lock: &Path) -> bool {
        let Ok(f) = OpenOptions::new().create(true).truncate(false).write(true).open(lock) else {
            return false;
        };
        f.try_lock().is_ok()
    }

    /// The typed error of a live server that does not answer: its pid is in the lock file.
    fn busy(lock: &Path) -> String {
        let pid = fs::read_to_string(lock).ok().and_then(|t| t.trim().parse::<u32>().ok());
        match pid {
            Some(pid) => format!("project busy: warm server pid {pid}"),
            None => "project busy: warm server pid unknown".to_owned(),
        }
    }

    /// The refusal of a call whose author or clock differs from the live server that others are
    /// attached to. The author and the clock are part of what the server's nodes are made of, so
    /// the call cannot be served beside the others; running it cold would hit the project lock, and
    /// retiring the server would take the live mesh from the writers attached to it.
    fn shared_identity(names: &[String]) -> String {
        format!(
            "the warm server of this project was started with another --author or --fixed-time and {} attached to it ({}); \
             nothing ran and the server was left up. Use the same options, or stop the server first with `smesh warm stop` \
             once they are done",
            if names.len() == 1 { "a client is" } else { "clients are" },
            names.join(", ")
        )
    }

    fn wait_lock_free(lock: &Path) -> bool {
        let end = Instant::now() + RETIRE_WAIT;
        while Instant::now() < end {
            if lock_free(lock) {
                return true;
            }
            std::thread::sleep(POLL);
        }
        false
    }

    // ------------------------------------------------------------------ client

    struct Remote {
        r: BufReader<UnixStream>,
        w: UnixStream,
        next: u64,
        /// The project path as the caller named it, made absolute: the server's working directory is
        /// not the caller's, so a relative `-p` must reach it as the path the caller meant.
        root: String,
    }

    impl Remote {
        /// The server's revision counter and pid (control line `stamp`), taken on this connection.
        fn stamp(&mut self) -> Option<(u64, u64)> {
            send_line(&mut self.w, &control("stamp")).ok()?;
            let v = read_value(&mut self.r)?;
            Some((v["pid"].as_u64()?, v["rev"].as_u64()?))
        }
    }

    impl Endpoint for Remote {
        fn call(&mut self, req: Request) -> Result<Value, RpcError> {
            self.call_as(req, None).0
        }

        fn call_as(&mut self, mut req: Request, writer: Option<&WriterContext>) -> (Result<Value, RpcError>, Option<WriterReply>) {
            if let Request::Open { path, .. } = &mut req {
                path.clone_from(&self.root);
            }
            let io = |what: &str, e: &dyn std::fmt::Display| RpcError::internal(format!("warm server: {what}: {e}"));
            let mut env = Envelope::new(json!(self.next), req);
            env.writer = writer.cloned();
            let text = match serde_json::to_string(&env) {
                Ok(t) => t,
                Err(e) => return (Err(io("encode", &e)), None),
            };
            self.next += 1;
            if let Err(e) = send_line(&mut self.w, &text) {
                return (Err(io("write", &e)), None);
            }
            let mut line = String::new();
            match self.r.read_line(&mut line) {
                Err(e) => return (Err(io("read", &e)), None),
                Ok(0) => return (Err(RpcError::internal("warm server: the server closed the connection")), None),
                Ok(_) => {}
            }
            let resp: Response = match serde_json::from_str(&line) {
                Ok(r) => r,
                Err(e) => return (Err(io("decode", &e)), None),
            };
            let out = match (resp.result, resp.error) {
                (_, Some(e)) => Err(e),
                (Some(v), None) => Ok(v),
                (None, None) => Err(RpcError::internal("warm server: empty reply")),
            };
            (out, resp.writer)
        }
    }

    enum Hello {
        Ok(Remote),
        /// The running server has another identity; it was told to retire.
        Retired,
        /// A server is alive and did not answer in time, or did not release the project.
        Busy,
        /// The running server has another identity (author or clock) and these clients are
        /// attached to it: it was left running and the call did not run.
        Shared(Vec<String>),
        Failed,
    }

    /// Tells the waiting user, on stderr, what the server is busy with: at the first beat and then
    /// every [`NOTE_EVERY`].
    #[derive(Default)]
    struct Noter {
        last: Option<Instant>,
    }

    impl Noter {
        fn beat(&mut self, b: &Value) {
            if self.last.is_some_and(|t| t.elapsed() < NOTE_EVERY) {
                return;
            }
            self.last = Some(Instant::now());
            let secs = b["elapsed_ms"].as_u64().unwrap_or(0) / 1000;
            let who = b["client"].as_str().unwrap_or("another client");
            let pid = b["pid"].as_u64().map_or_else(String::new, |p| format!(" pid {p}"));
            let what = match b["state"].as_str() {
                Some("running") => format!("running {} for {secs} s", b["op"].as_str().unwrap_or("a command")),
                _ => "waiting for another client".to_owned(),
            };
            eprintln!("smesh: the warm server{pid} is busy ({who}: {what}); waiting for it");
        }
    }

    /// The next reply line, skipping the server's beats (`{"wait": ..}`). A server that reports it
    /// is `running` a command is waited for without bound, as long as its beats keep coming (each
    /// must arrive within `wait`); anything else (silence, or a server held by a client that does
    /// not talk) is given `wait` in all. `None`: hang-up, garbage or the bound.
    fn read_reply(r: &mut BufReader<UnixStream>, wait: Duration) -> Option<Value> {
        let mut deadline: Option<Instant> = Some(Instant::now() + wait);
        let mut noter = Noter::default();
        loop {
            let t = deadline.map_or(wait, |d| d.saturating_duration_since(Instant::now()).max(Duration::from_millis(1)));
            let _ = r.get_ref().set_read_timeout(Some(t));
            let v = read_value(r)?;
            let Some(b) = v.get("wait") else {
                return Some(v);
            };
            deadline = if b["state"] == "running" { None } else { deadline.or(Some(Instant::now() + wait)) };
            noter.beat(b);
        }
    }

    fn hello(stream: UnixStream, ident: &str, root: String, lock: &Path, wait: Duration, client: &str) -> Hello {
        let Ok(mut w) = stream.try_clone() else {
            return Hello::Failed;
        };
        let _ = stream.set_write_timeout(Some(wait));
        let mut r = BufReader::new(stream);
        let line = json!({ "smesh-warm": 1, "op": "hello", "identity": ident, "client": client, "pid": std::process::id() }).to_string();
        if send_line(&mut w, &line).is_err() {
            return Hello::Failed;
        }
        let reply = read_reply(&mut r, wait);
        match reply.as_ref().and_then(|v| v["ok"].as_bool()) {
            Some(true) => {
                // Requests may take long; only a dead server matters now, and it closes the socket.
                let _ = r.get_ref().set_read_timeout(None);
                Hello::Ok(Remote { r, w, next: 1, root })
            }
            // Another identity, but clients are attached: the server stays (a retire would take
            // the mesh from under them) and the call does not run.
            Some(false) if reply.as_ref().is_some_and(|v| v["attached"].is_array()) => {
                let names: Vec<String> = reply
                    .iter()
                    .flat_map(|v| v["attached"].as_array().cloned().unwrap_or_default())
                    .filter_map(|n| n.as_str().map(str::to_owned))
                    .collect();
                Hello::Shared(names)
            }
            Some(false) => {
                let _ = send_line(&mut w, &control("retire"));
                let _ = read_reply(&mut r, wait);
                if wait_lock_free(lock) { Hello::Retired } else { Hello::Busy }
            }
            // No beat or reply in time while the lock is held: the server does not answer.
            None if !lock_free(lock) => Hello::Busy,
            None => Hello::Failed,
        }
    }

    fn spawn_server(root: &Path, settings: &Settings) -> bool {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let mut cmd = std::process::Command::new(exe);
        if let Some(a) = &settings.author {
            cmd.arg("--author").arg(a);
        }
        if let Some(t) = &settings.fixed_time {
            cmd.arg("--fixed-time").arg(t);
        }
        cmd.arg("-p").arg(root).arg("warm").arg("serve");
        cmd.current_dir(root).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
        cmd.spawn().is_ok()
    }

    pub(super) fn attach(settings: &Settings) -> Result<Option<Box<dyn Endpoint>>, String> {
        if matches!(settings.warm, Warm::Mcp | Warm::Serve) {
            return Ok(Session::open(settings)?.map(|s| Box::new(s) as Box<dyn Endpoint>));
        }
        Ok(attach_remote(settings, "cli")?.map(|r| Box::new(r) as Box<dyn Endpoint>))
    }

    /// One hello-ed connection to the live server of the project (started on demand for `Start`
    /// and `Session`). `client` names the caller in the server's status.
    fn attach_remote(settings: &Settings, client: &str) -> Result<Option<Remote>, String> {
        let none = Ok(None);
        if settings.warm == Warm::Never {
            return none;
        }
        let Some(root) = canonical_project(settings) else {
            return none;
        };
        let start = matches!(settings.warm, Warm::Start | Warm::Mcp | Warm::Serve);
        let p = match paths_checked(&root, start) {
            Ok(p) => p,
            Err(why) => {
                // The caller asked for a warm server and cannot have one: say so, because the
                // private session this command falls back to locks the project while it runs.
                if start && !why.is_empty() {
                    eprintln!(
                        "smesh: no warm server for this project: {why}. The command runs in a private session that locks the project while it runs; \
                         point TMPDIR at a short path (for example /tmp) to share a warm server."
                    );
                }
                return none;
            }
        };
        if !start && !p.sock.exists() {
            return none;
        }
        let ident = identity(&root, settings);
        // The path the caller named, made absolute but not resolved: cold output shows it.
        let open_path = settings
            .project
            .as_ref()
            .and_then(|p| std::path::absolute(p).ok())
            .unwrap_or_else(|| root.clone())
            .to_string_lossy()
            .into_owned();
        let end = Instant::now() + STARTUP_WAIT;
        let mut spawned = 0;
        loop {
            match UnixStream::connect(&p.sock) {
                Ok(s) => match hello(s, &ident, open_path.clone(), &p.lock, client_wait(), client) {
                    Hello::Ok(r) => return Ok(Some(r)),
                    Hello::Retired => {
                        if !start {
                            return none;
                        }
                    }
                    Hello::Busy => return Err(busy(&p.lock)),
                    Hello::Shared(names) => return Err(shared_identity(&names)),
                    Hello::Failed => return none,
                },
                Err(_) if lock_free(&p.lock) => {
                    // No live server: whatever is left of an earlier one is stale.
                    if !start || spawned >= 2 {
                        return none;
                    }
                    let _ = fs::remove_file(&p.sock);
                    if !spawn_server(&root, settings) {
                        return none;
                    }
                    spawned += 1;
                }
                // The lock is held: a server is starting (or has just been told to retire).
                Err(_) => {}
            }
            if Instant::now() > end {
                return none;
            }
            std::thread::sleep(POLL);
        }
    }

    pub(super) fn retire(project: &Path) -> Result<(), String> {
        let Ok(root) = fs::canonicalize(project) else {
            return Ok(());
        };
        let Some(p) = paths(&root, false) else {
            return Ok(());
        };
        if !p.sock.exists() {
            return Ok(());
        }
        if let Ok(s) = UnixStream::connect(&p.sock)
            && let Ok(mut w) = s.try_clone()
        {
            let wait = client_wait();
            let _ = s.set_write_timeout(Some(wait));
            let mut r = BufReader::new(s);
            if send_line(&mut w, &control("retire")).is_ok() {
                let _ = read_reply(&mut r, wait);
            }
            if !wait_lock_free(&p.lock) {
                return Err(busy(&p.lock));
            }
        }
        Ok(())
    }

    pub(super) fn status(project: &Path) -> String {
        let Ok(root) = fs::canonicalize(project) else {
            return "no warm server (project not found)".to_owned();
        };
        let Some(p) = paths(&root, false) else {
            return "no warm server".to_owned();
        };
        if !p.sock.exists() {
            return "no warm server".to_owned();
        }
        match UnixStream::connect(&p.sock) {
            Ok(s) => {
                let Ok(mut w) = s.try_clone() else {
                    return "warm server not answering".to_owned();
                };
                let wait = client_wait();
                let _ = s.set_write_timeout(Some(wait));
                let mut r = BufReader::new(s);
                match send_line(&mut w, &control("ping")).ok().and_then(|()| read_reply(&mut r, wait)) {
                    Some(v) => {
                        let mut out = format!("warm server running, pid {}", v["pid"]);
                        let a = &v["activity"];
                        let secs = a["elapsed_ms"].as_u64().unwrap_or(0) as f64 / 1000.0;
                        let who = a["client"].as_str().unwrap_or("?");
                        match a["state"].as_str() {
                            Some("running") => out.push_str(&format!(
                                "\n  busy: {} for {secs:.1} s ({who}), {} waiting",
                                a["op"].as_str().unwrap_or("?"),
                                a["queued"].as_u64().unwrap_or(0)
                            )),
                            Some("held") => out.push_str(&format!("\n  held by {who} between requests for {secs:.1} s")),
                            _ => out.push_str("\n  idle"),
                        }
                        match v["attached"].as_array() {
                            Some(list) if !list.is_empty() => {
                                out.push_str("\n  attached:");
                                for c in list {
                                    let secs = c["since_ms"].as_u64().unwrap_or(0) / 1000;
                                    out.push_str(&format!(
                                        "\n    {} (pid {}, {secs} s) as {}",
                                        c["client"].as_str().unwrap_or("?"),
                                        c["pid"],
                                        c["name"].as_str().unwrap_or("?")
                                    ));
                                }
                            }
                            _ => out.push_str("\n  attached: none"),
                        }
                        out
                    }
                    None if !lock_free(&p.lock) => format!("warm server not answering ({})", busy(&p.lock)),
                    None => "warm server not answering".to_owned(),
                }
            }
            Err(_) if lock_free(&p.lock) => "no warm server (stale socket)".to_owned(),
            Err(_) => "warm server starting".to_owned(),
        }
    }

    // ------------------------------------------------------------------ session client

    /// An interactive client (`mcp`, `serve`): holds no connection between calls (the server serves
    /// one connection at a time), only a presence line that `smesh warm status` lists. Every call
    /// is one connection: `session.open`, the request, `session.save` when the request can change
    /// the project, and a stamp. Each call is therefore atomic against every other client, and a
    /// state changed by another client is seen at the next call.
    ///
    /// The session is one **writer** (two-writers design): it keeps the position of its last reply
    /// (head, the node it saw, its redo stack), sends it with every command, and tells its client
    /// what the others did in between. The position is a node hash, stored in
    /// `.cache/writers/<name>.json`, so a restart of the client or of the server keeps it.
    struct Session {
        settings: Settings,
        label: &'static str,
        sock: PathBuf,
        root: PathBuf,
        /// Stamp every reply (`mcp`).
        annotate: bool,
        /// The presence connection and the pid of the server it is with.
        presence: Option<(UnixStream, u64)>,
        /// The writer name asked for: `SMESH_WRITER`, else `agent` (`mcp`) or `viewer` (`serve`).
        want: String,
        /// The name the server granted (`<want>`, or `<want>-2`... when a live client holds it).
        name: Option<String>,
        /// The position of the last reply.
        ctx: together::Ctx,
        /// A suffixed name was reported once.
        warned: bool,
    }

    impl Session {
        fn open(settings: &Settings) -> Result<Option<Session>, String> {
            let label = if settings.warm == Warm::Mcp { "mcp" } else { "serve" };
            // Start the server now (or find it), then let go: it serves one connection at a time.
            let Some(first) = attach_remote(settings, label)? else {
                return Ok(None);
            };
            drop(first);
            let Some(root) = canonical_project(settings) else {
                return Ok(None);
            };
            let Some(p) = paths(&root, false) else {
                return Ok(None);
            };
            let default = if label == "mcp" { "agent" } else { "viewer" };
            let want = std::env::var("SMESH_WRITER")
                .ok()
                .filter(|n| sm_engine::valid_writer_name(n) && n != "user")
                .unwrap_or_else(|| default.to_owned());
            Ok(Some(Session {
                settings: settings.clone(),
                label,
                sock: p.sock,
                root,
                annotate: settings.warm == Warm::Mcp,
                presence: None,
                want,
                name: None,
                ctx: together::Ctx::default(),
                warned: false,
            }))
        }

        /// Make sure the server of `pid` lists this session as attached, and learn the name it grants.
        fn attach_presence(&mut self, pid: u64) {
            if self.presence.as_ref().is_some_and(|(_, sp)| *sp == pid) {
                return;
            }
            self.presence = None;
            let Ok(s) = UnixStream::connect(&self.sock) else {
                return;
            };
            let Ok(mut w) = s.try_clone() else {
                return;
            };
            let asked = self.name.clone().unwrap_or_else(|| self.want.clone());
            let line =
                json!({ "smesh-warm": 1, "op": "attach", "client": self.label, "pid": std::process::id(), "want": asked }).to_string();
            let _ = s.set_read_timeout(Some(client_wait()));
            let mut r = BufReader::new(s);
            if send_line(&mut w, &line).is_ok()
                && let Some(v) = read_value(&mut r)
                && v["ok"] == true
            {
                let _ = r.get_ref().set_read_timeout(None);
                self.presence = Some((w, v["pid"].as_u64().unwrap_or(pid)));
                if let Some(granted) = v["name"].as_str() {
                    self.grant(granted);
                }
            }
        }

        /// A name was granted: a stable one gets the context its last life stored; a suffixed
        /// one (another live client holds the name) reads no file, so its first command carries
        /// no `seen` (design 1.2, "the limit").
        fn grant(&mut self, granted: &str) {
            if self.name.as_deref() == Some(granted) {
                return;
            }
            self.name = Some(granted.to_owned());
            if granted == self.want {
                self.ctx = together::load(&self.root, granted).unwrap_or_default();
            } else {
                self.ctx = together::Ctx::default();
                if !self.warned {
                    self.warned = true;
                    eprintln!(
                        "smesh: another client holds the writer name `{}`; this one is `{granted}` and starts without a stored position. \
                         Give each agent a name of its own with SMESH_WRITER.",
                        self.want
                    );
                }
            }
        }

        fn writer_name(&self) -> String {
            self.name.clone().unwrap_or_else(|| self.want.clone())
        }
    }

    impl Endpoint for Session {
        fn call(&mut self, req: Request) -> Result<Value, RpcError> {
            let unavailable = |m: String| RpcError::internal(m);
            let mut rem = attach_remote(&self.settings, self.label)
                .map_err(unavailable)?
                .ok_or_else(|| RpcError::internal("the warm server of the project is gone and could not be restarted"))?;
            match req {
                // The tool list does not depend on the state.
                Request::Catalog => return rem.call(req),
                Request::Open { .. } => {
                    let r = rem.call(req)?;
                    if r.get("dirty").and_then(Value::as_bool) == Some(true) {
                        rem.call(Request::Save)?;
                    }
                    return Ok(r);
                }
                _ => {}
            }
            // `session_stage` of a relative path means the caller's working directory, as `smesh
            // stage` does; the server's own is the project root.
            let req = match req {
                Request::ScriptRun { text, path, includes } => {
                    Request::ScriptRun { text: stage_from_caller_dir(&text).unwrap_or(text), path, includes }
                }
                other => other,
            };
            if self.presence.is_none()
                && let Some((pid, _)) = rem.stamp()
            {
                // The first call, or the server restarted: (re)attach and learn the name granted.
                self.attach_presence(pid);
            }
            let name = self.writer_name();
            let changes = matches!(effect_of(&req), Effect::Changes);
            // `session.save` is the session around the request, not a request of the writer.
            let carries = !matches!(req, Request::Save);
            let wc = self.ctx.wire(&name);
            let open = Request::Open { path: String::new(), create: false };
            let (mut res, reply) = match rem.call(open) {
                Ok(_) => rem.call_as(req, carries.then_some(&wc)),
                Err(e) => (Err(e), None),
            };
            let mut saved = true;
            if changes && let Err(e) = rem.call(Request::Save) {
                // The op is in memory but not on disk: report it unless the op itself failed.
                saved = false;
                if res.is_ok() {
                    res = Err(e);
                }
            }
            if carries && res.is_ok() && reply.is_none() {
                // A writer must never believe it is protected when it is not.
                res = Err(RpcError::application(sm_protocol::kinds::WRITER_UNSUPPORTED, "the warm server did not act for this writer"));
            }
            // A reply whose save failed is discarded: the server drops the unsaved node, so the
            // position stays what it was (design 1.2).
            let (mut moved, mut conflict) = (None, None);
            if saved && let Some(w) = reply {
                moved = w.moved.clone();
                conflict = w.conflict.clone();
                self.ctx = together::Ctx::of(&w);
                together::store(&self.root, &name, &self.ctx);
            }
            if let Some((pid, rev)) = rem.stamp() {
                let told = moved.is_some() || conflict.is_some();
                if self.annotate || told {
                    let wc = self.ctx.wire(&name);
                    let st = rem.call_as(Request::Status, Some(&wc)).0.unwrap_or(Value::Null);
                    let mut stamp = json!({
                        "server": pid, "rev": rev, "state": st["state"], "position": st["position"], "nodes": st["nodes"],
                    });
                    if told {
                        stamp["writer"] = json!(name);
                        stamp["moved"] = serde_json::to_value(&moved).unwrap_or(Value::Null);
                        stamp["conflict"] = serde_json::to_value(&conflict).unwrap_or(Value::Null);
                        if let Value::Object(m) = &mut stamp {
                            m.retain(|_, v| !v.is_null());
                        }
                    }
                    res = match res {
                        Ok(Value::Object(mut m)) => {
                            m.insert("session".into(), stamp);
                            Ok(Value::Object(m))
                        }
                        Ok(v) => Ok(json!({ "result": v, "session": stamp })),
                        Err(mut e) => {
                            match &mut e.data {
                                Value::Null => e.data = json!({ "session": stamp }),
                                Value::Object(m) => {
                                    m.insert("session".into(), stamp);
                                }
                                _ => {}
                            }
                            Err(e)
                        }
                    };
                }
                drop(rem);
                self.attach_presence(pid);
            }
            res
        }
    }

    // ------------------------------------------------------------------ server

    /// `session.stage("<relative path>")` (the one-line script of the MCP tool `session_stage`)
    /// with the path made absolute against this process's working directory; `None` for any other
    /// text and for a path that is already absolute.
    pub(super) fn stage_from_caller_dir(text: &str) -> Option<String> {
        let inner = text.strip_prefix("session.stage(\"")?.strip_suffix("\")\n")?;
        let mut path = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => path.push(match chars.next()? {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    other => other,
                }),
                '"' => return None,
                c => path.push(c),
            }
        }
        let rel = Path::new(&path);
        if rel.is_absolute() || path.is_empty() {
            return None;
        }
        let abs = std::path::absolute(rel).ok()?.to_string_lossy().into_owned();
        let mut out = String::from("session.stage(\"");
        for c in abs.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '$' => out.push_str("\\$"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c => out.push(c),
            }
        }
        out.push_str("\")\n");
        Some(out)
    }

    /// A cheap hash of everything on disk that a cold open would read: `project.toml`, every ref
    /// file (name and bytes), the node file names, HEAD and the redo stack.
    fn fingerprint(root: &Path) -> Hash256 {
        fn walk(dir: &Path, rel: &str, bytes: bool, out: &mut Vec<u8>) {
            let Ok(rd) = fs::read_dir(dir) else {
                return;
            };
            let mut names: Vec<_> = rd.filter_map(|e| e.ok()).collect();
            names.sort_by_key(|e| e.file_name());
            for e in names {
                let name = e.file_name().to_string_lossy().into_owned();
                let rel = format!("{rel}/{name}");
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    walk(&e.path(), &rel, bytes, out);
                } else {
                    out.extend_from_slice(rel.as_bytes());
                    out.push(0);
                    if bytes {
                        out.extend_from_slice(&fs::read(e.path()).unwrap_or_default());
                        out.push(0);
                    }
                }
            }
        }
        let mut buf = Vec::new();
        for f in ["project.toml", ".cache/HEAD", ".cache/redo.json"] {
            buf.extend_from_slice(f.as_bytes());
            buf.push(0);
            buf.extend_from_slice(&fs::read(root.join(f)).unwrap_or_default());
            buf.push(0);
        }
        walk(&root.join("timeline/refs"), "refs", true, &mut buf);
        walk(&root.join("timeline/ops"), "ops", false, &mut buf);
        Hash256::of(&buf)
    }

    /// What a request does to the project state, for the save-or-discard rule.
    enum Effect {
        /// `session.open`: the baseline fingerprint is taken before it, when there is none.
        Opens,
        Reads,
        Saves,
        Changes,
    }

    fn effect_of(req: &Request) -> Effect {
        match req {
            Request::Save => Effect::Saves,
            Request::Open { .. } => Effect::Opens,
            Request::Catalog
            | Request::Query { .. }
            | Request::Log { .. }
            | Request::Status
            | Request::Hash { .. }
            | Request::Export { .. }
            | Request::ScriptRecord { .. }
            | Request::Script { .. } => Effect::Reads,
            // Anything that can record a node or move HEAD.
            _ => Effect::Changes,
        }
    }

    /// The effect and the wire method of a request line; anything unparsable counts as a change.
    fn classify(line: &str) -> (Effect, &'static str) {
        match Envelope::parse(line).map(|e| e.request) {
            Ok(r) => (effect_of(&r), r.method()),
            Err(_) => (Effect::Changes, "?"),
        }
    }

    type Make = Box<dyn FnMut(&Settings) -> Result<Box<dyn Endpoint>, String>>;

    fn lk<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
        m.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum State {
        /// No connection is being served.
        Free,
        /// A client holds the server between two of its requests.
        Held,
        /// A request (or the replay of the project) is running.
        Running,
    }

    /// What the server is doing, for beats, `ping` and `smesh warm status`.
    struct Activity {
        state: State,
        op: &'static str,
        client: String,
        since: Instant,
    }

    struct Attached {
        client: String,
        /// The writer name granted to this client.
        name: String,
        pid: u64,
        since: Instant,
    }

    /// State shared between the serving thread and the threads that answer for it.
    struct Shared {
        act: Mutex<Activity>,
        attached: Mutex<BTreeMap<u64, Attached>>,
        next: AtomicU64,
        stop: AtomicBool,
        /// Clients that wait in the queue (until the server answers them, or they hang up).
        queued: AtomicUsize,
    }

    impl Shared {
        fn new() -> Arc<Shared> {
            Arc::new(Shared {
                act: Mutex::new(Activity { state: State::Free, op: "", client: String::new(), since: Instant::now() }),
                attached: Mutex::new(BTreeMap::new()),
                next: AtomicU64::new(0),
                stop: AtomicBool::new(false),
                queued: AtomicUsize::new(0),
            })
        }

        fn set(&self, state: State, op: &'static str, client: Option<&str>) {
            let mut a = lk(&self.act);
            a.state = state;
            a.op = op;
            a.since = Instant::now();
            if let Some(c) = client {
                c.clone_into(&mut a.client);
            }
        }

        fn activity(&self) -> Value {
            let a = lk(&self.act);
            let state = match a.state {
                State::Free => "free",
                State::Held => "held",
                State::Running => "running",
            };
            json!({ "state": state, "op": a.op, "client": a.client, "elapsed_ms": a.since.elapsed().as_millis() as u64, "pid": std::process::id(), "queued": self.queued.load(Ordering::Relaxed) })
        }

        fn attached(&self) -> Value {
            Value::Array(
                lk(&self.attached)
                    .values()
                    .map(|c| json!({ "client": c.client, "name": c.name, "pid": c.pid, "since_ms": c.since.elapsed().as_millis() as u64 }))
                    .collect(),
            )
        }
    }

    /// The write side of a connection that waits in the queue: the thread that holds it sends
    /// beats until the serving thread answers (`finish`), which closes the gate.
    struct Gate(Mutex<Option<UnixStream>>);

    impl Gate {
        fn new(w: UnixStream) -> Arc<Gate> {
            Arc::new(Gate(Mutex::new(Some(w))))
        }

        fn is_open(&self) -> bool {
            lk(&self.0).is_some()
        }

        /// Send `v` as the first answer and close the gate; false when the client is gone.
        fn finish(&self, v: &Value) -> bool {
            match lk(&self.0).take() {
                Some(mut w) => send_line(&mut w, &v.to_string()).is_ok(),
                None => false,
            }
        }

        fn beat(&self, v: &Value) {
            let mut g = lk(&self.0);
            if let Some(w) = g.as_mut()
                && send_line(w, &json!({ "wait": v }).to_string()).is_err()
            {
                *g = None;
            }
        }
    }

    /// A client that has said hello (or retire) and waits for its turn.
    struct Job {
        r: BufReader<UnixStream>,
        w: UnixStream,
        gate: Arc<Gate>,
        first: Value,
    }

    /// The writer name for a client that attaches: what it asked for, or the same with `-2`, `-3`...
    /// when a live client holds it. `user` is the command line's; `viewer` is the viewer's.
    fn grant_name(att: &BTreeMap<u64, Attached>, client: &str, want: Option<&str>) -> String {
        let default = if client == "mcp" { "agent" } else { "viewer" };
        let want = want.filter(|n| sm_engine::valid_writer_name(n)).unwrap_or(default);
        let reserved = |n: &str| n == "user" || (n == "viewer" && client != "serve");
        let base = if reserved(want) { format!("{want}-2") } else { want.to_owned() };
        let taken = |n: &str| att.values().any(|a| a.name == n);
        let mut cand = base.clone();
        let mut k = 2;
        while taken(&cand) {
            cand = format!("{base}-{k}");
            k += 1;
        }
        cand
    }

    /// Answers a new connection on its own thread: `ping` and `attach` at once, `hello` and
    /// `retire` by queueing them for the serving thread and beating until it takes them up.
    fn front(s: UnixStream, shared: &Arc<Shared>, tx: &mpsc::Sender<Job>) {
        let _ = s.set_nonblocking(false);
        let Ok(mut w) = s.try_clone() else {
            return;
        };
        let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
        let mut r = BufReader::new(s);
        let Some(first) = read_value(&mut r) else {
            return;
        };
        match first["op"].as_str() {
            Some("ping") => {
                let v = json!({ "ok": true, "pid": std::process::id(), "activity": shared.activity(), "attached": shared.attached() });
                let _ = send_line(&mut w, &v.to_string());
            }
            Some("attach") => {
                let id = shared.next.fetch_add(1, Ordering::Relaxed);
                let client = first["client"].as_str().unwrap_or("?").to_owned();
                // The grant and the insert are one step, so two clients that ask together get two names.
                let name = {
                    let mut att = lk(&shared.attached);
                    let name = grant_name(&att, &client, first["want"].as_str());
                    att.insert(id, Attached { client, name: name.clone(), pid: first["pid"].as_u64().unwrap_or(0), since: Instant::now() });
                    name
                };
                if send_line(&mut w, &json!({ "ok": true, "pid": std::process::id(), "name": name }).to_string()).is_ok() {
                    // Attached until the client hangs up.
                    let _ = r.get_ref().set_read_timeout(None);
                    let mut sink = String::new();
                    while r.read_line(&mut sink).is_ok_and(|n| n > 0) {
                        sink.clear();
                    }
                }
                lk(&shared.attached).remove(&id);
            }
            Some("hello" | "retire") => {
                let Ok(wm) = w.try_clone() else {
                    return;
                };
                let gate = Gate::new(w);
                shared.queued.fetch_add(1, Ordering::Relaxed);
                if tx.send(Job { r, w: wm, gate: gate.clone(), first }).is_err() {
                    shared.queued.fetch_sub(1, Ordering::Relaxed);
                    return;
                }
                let mut waited = Duration::ZERO;
                while gate.is_open() && !shared.stop.load(Ordering::Relaxed) {
                    std::thread::sleep(POLL);
                    waited += POLL;
                    if waited >= BEAT {
                        waited = Duration::ZERO;
                        gate.beat(&shared.activity());
                    }
                }
                shared.queued.fetch_sub(1, Ordering::Relaxed);
            }
            _ => {}
        }
    }

    struct Server {
        make: Make,
        settings: Settings,
        root: PathBuf,
        ident: String,
        ep: Option<Box<dyn Endpoint>>,
        fingerprint: Option<Hash256>,
        /// Longest silence (or unread output) of a client before its connection is dropped.
        read_wait: Duration,
        shared: Arc<Shared>,
        /// A per-process counter, not a position: +1 for every request that can change the project
        /// (whatever its outcome), for every opening of the workspace (start, a reopen after the
        /// project changed on disk) and for a discard of unsaved work. It restarts from 0 with the
        /// server process. It tells a client "something may have moved since you last looked"
        /// within one server's life; the position of a writer is the node hash it last saw.
        rev: u64,
        /// The default writer (`user`) is known to this endpoint: set by the first request without a
        /// writer that can change the project, so a named writer's script is all or nothing from then on
        /// (design 6.1). Reset whenever the endpoint is opened anew.
        user_known: bool,
    }

    enum After {
        Continue,
        Retire,
    }

    impl Server {
        fn open_endpoint(&mut self) -> Result<(), String> {
            if self.ep.is_none() {
                self.shared.set(State::Running, "replay of the project", None);
                self.rev += 1;
                self.ep = Some((self.make)(&self.settings)?);
                self.user_known = false;
            }
            Ok(())
        }

        /// Serve one connection read from `stream` (the first line is read here).
        #[cfg(test)]
        fn connection(&mut self, stream: UnixStream) -> After {
            let Ok(w) = stream.try_clone() else {
                return After::Continue;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
            let mut r = BufReader::new(stream);
            let Some(first) = read_value(&mut r) else {
                return After::Continue;
            };
            let Ok(gw) = w.try_clone() else {
                return After::Continue;
            };
            self.job(Job { r, w, gate: Gate::new(gw), first })
        }

        /// Serve one queued client: its whole connection.
        fn job(&mut self, job: Job) -> After {
            let Job { mut r, mut w, gate, first } = job;
            if !gate.is_open() {
                return After::Continue; // the client gave up while it waited
            }
            self.shared.set(State::Held, "", Some(first["client"].as_str().unwrap_or("cli")));
            let after = self.serve_first(&mut r, &mut w, &gate, &first);
            self.shared.set(State::Free, "", Some(""));
            after
        }

        fn serve_first(&mut self, r: &mut BufReader<UnixStream>, w: &mut UnixStream, gate: &Gate, first: &Value) -> After {
            if first["op"] == "retire" {
                // A requester that has gone (its call timed out, or was cancelled) is not obeyed.
                return if gate.finish(&json!({ "ok": true })) { After::Retire } else { After::Continue };
            }
            if first["identity"].as_str() != Some(self.ident.as_str()) {
                let attached: Vec<String> = lk(&self.shared.attached).values().map(|a| a.name.clone()).collect();
                if !attached.is_empty() {
                    gate.finish(&json!({ "ok": false, "attached": attached }));
                    return After::Continue;
                }
                gate.finish(&json!({ "ok": false }));
                // The client may now ask us to retire.
                if let Some(v) = read_value(r)
                    && v["op"] == "retire"
                {
                    let _ = send_line(w, &json!({ "ok": true }).to_string());
                    return After::Retire;
                }
                return After::Continue;
            }
            // Something changed on disk behind our back: reopen like a cold call.
            if self.ep.is_some() && self.fingerprint != Some(fingerprint(&self.root)) {
                self.ep = None;
                self.fingerprint = None;
            }
            if let Err(e) = self.open_endpoint() {
                gate.finish(&json!({ "ok": false, "error": e }));
                return After::Continue;
            }
            self.shared.set(State::Held, "", None);
            if !gate.finish(&json!({ "ok": true })) {
                return After::Continue;
            }
            // A client that stalls (suspended, or blocked on its own full stdout) must not hold the
            // project for ever: a timeout ends the connection like a hang-up, and the unsaved rule
            // below keeps disk and memory consistent.
            let _ = r.get_ref().set_read_timeout(Some(self.read_wait));
            let _ = w.set_write_timeout(Some(self.read_wait));
            let mut unsaved = false;
            let mut line = String::new();
            loop {
                line.clear();
                match r.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                let text = line.trim_end();
                if text.is_empty() {
                    continue;
                }
                if text.contains("\"smesh-warm\"")
                    && let Ok(v) = serde_json::from_str::<Value>(text)
                    && v["smesh-warm"] == 1
                {
                    let out = if v["op"] == "stamp" {
                        json!({ "ok": true, "pid": std::process::id(), "rev": self.rev })
                    } else {
                        json!({ "ok": false })
                    };
                    if send_line(w, &out.to_string()).is_err() {
                        break;
                    }
                    continue;
                }
                let (eff, method) = classify(text);
                if matches!(eff, Effect::Changes) {
                    unsaved = true;
                }
                // The baseline of what is on disk is taken where the workspace gets its state from
                // disk: before the open of a fresh workspace, and right after each save, both before
                // the client has its reply. Never at the end of the connection: the client may
                // already have gone, and a change on disk in that window would become the baseline.
                let before_open = (matches!(eff, Effect::Opens) && self.fingerprint.is_none()).then(|| fingerprint(&self.root));
                let Some(ep) = self.ep.as_mut() else {
                    break;
                };
                self.shared.set(State::Running, method, None);
                let resp = match Envelope::parse(text) {
                    Ok(mut env) => {
                        // Two writers (design 6.1): a script is all or nothing while another client is
                        // attached. The typed command line sends no writer, so it is made the default
                        // writer for this request; a named writer's server learns the names of the
                        // others (any request of a name registers it; the catalog is the cheapest).
                        // A request without a writer that can change the project is the user's: tell the
                        // server once, so the script of a named writer sees that someone else works here
                        // even when the user never ran a script.
                        if env.writer.is_none() && !self.user_known && matches!(eff, Effect::Changes) {
                            let _ = ep.call_as(Request::Catalog, Some(&WriterContext::new(sm_server::DEFAULT_WRITER)));
                            self.user_known = true;
                        }
                        let others: Vec<String> = lk(&self.shared.attached).values().map(|a| a.name.clone()).collect();
                        let own = env.writer.as_ref().map(|w| w.name.clone());
                        let script = matches!(env.request, Request::ScriptRun { .. });
                        let default = script && own.is_none() && !others.is_empty();
                        if default {
                            env.writer = Some(WriterContext::new(sm_server::DEFAULT_WRITER));
                        }
                        if script && let Some(me) = &own {
                            for n in others.iter().filter(|n| *n != me) {
                                let _ = ep.call_as(Request::Catalog, Some(&WriterContext::new(n.clone())));
                            }
                        }
                        let mut r = ep.handle(env);
                        if default {
                            r.writer = None;
                        }
                        r
                    }
                    Err(_) => ep.handle_text(text),
                };
                if matches!(eff, Effect::Changes) {
                    self.rev += 1;
                }
                if resp.error.is_none() {
                    match eff {
                        Effect::Saves => {
                            unsaved = false;
                            self.fingerprint = Some(fingerprint(&self.root));
                        }
                        Effect::Opens if before_open.is_some() => self.fingerprint = before_open,
                        _ => {}
                    }
                }
                let out = serde_json::to_string(&resp).unwrap_or_else(|e| {
                    format!("{{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{{\"code\":-32603,\"kind\":\"internal\",\"message\":\"{e}\"}}}}")
                });
                // Still `running`: encoding and sending a big reply is part of the request.
                let sent = send_line(w, &out).is_ok();
                self.shared.set(State::Held, "", None);
                if !sent {
                    break;
                }
            }
            if unsaved {
                // Memory is ahead of disk (the client died, or the save failed): what a killed
                // cold command would have left is what is on disk, so start from that.
                self.ep = None;
                self.fingerprint = None;
                self.rev += 1;
            }
            After::Continue
        }
    }

    #[cfg(test)]
    fn test_server(make: Make, root: PathBuf, ident: &str) -> Server {
        Server {
            make,
            settings: Settings::default(),
            root,
            ident: ident.to_owned(),
            ep: None,
            fingerprint: None,
            read_wait: Duration::from_secs(10),
            shared: Shared::new(),
            rev: 0,
            user_known: false,
        }
    }

    pub(super) fn serve(settings: &Settings) -> Result<(), String> {
        let root = canonical_project(settings).ok_or("warm serve: -p must name an existing project")?;
        let p = paths_checked(&root, true).map_err(|why| format!("warm serve: no usable socket directory: {why}"))?;
        // The election: the lock is held for the life of the process.
        let lock = OpenOptions::new().create(true).truncate(false).write(true).open(&p.lock).map_err(|e| e.to_string())?;
        if lock.try_lock().is_err() {
            return Ok(()); // another server won
        }
        // The pid, for the `project busy` error of a client that waits in vain.
        let _ = lock.set_len(0);
        let _ = (&lock).write_all(std::process::id().to_string().as_bytes());
        let _ = fs::remove_file(&p.sock);
        let listener = UnixListener::bind(&p.sock).map_err(|e| format!("bind {}: {e}", p.sock.display()))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let ino = fs::metadata(&p.sock).map(|m| m.ino()).ok();
        let idle = std::env::var("SMESH_WARM_IDLE_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(DEFAULT_IDLE_SECS);
        let mut cold = Settings { project: Some(root.clone()), batch_saves: true, warm: Warm::Never, ..settings.clone() };
        cold.project = Some(root.clone());
        let shared = Shared::new();
        let mut srv = Server {
            make: Box::new(crate::connect_standard),
            ident: identity(&root, settings),
            settings: cold,
            root: root.clone(),
            ep: None,
            fingerprint: None,
            read_wait: env_secs("SMESH_WARM_READ_SECS", DEFAULT_READ_SECS),
            shared: shared.clone(),
            rev: 0,
            user_known: false,
        };
        // Connections are answered on threads of their own, so a client that waits for the serving
        // thread (busy with another client's command) hears beats and `ping` gets an answer.
        let (tx, rx) = mpsc::channel::<Job>();
        let acceptor = {
            let shared = shared.clone();
            std::thread::spawn(move || {
                while !shared.stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((s, _)) => {
                            let (shared, tx) = (shared.clone(), tx.clone());
                            std::thread::spawn(move || front(s, &shared, &tx));
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(POLL),
                        Err(_) => std::thread::sleep(POLL),
                    }
                }
            })
        };
        let mut last = Instant::now();
        let mut checked = Instant::now();
        let result = loop {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(job) => {
                    let after = srv.job(job);
                    last = Instant::now();
                    if matches!(after, After::Retire) {
                        break Ok(());
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    // A client that is attached keeps the server up: the idle clock runs from the
                    // moment the last one leaves, not from its last call (an agent may think for
                    // longer than the bound, and its position lives with the server's pins).
                    if !lk(&shared.attached).is_empty() {
                        last = Instant::now();
                    }
                    if last.elapsed() > Duration::from_secs(idle) {
                        break Ok(());
                    }
                    if checked.elapsed() > Duration::from_secs(1) {
                        checked = Instant::now();
                        let gone = !root.join("project.toml").is_file();
                        let replaced = fs::metadata(&p.sock).map(|m| m.ino()).ok() != ino;
                        if gone || replaced {
                            break Ok(());
                        }
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break Err("accept: the acceptor thread ended".to_owned()),
            }
        };
        shared.stop.store(true, Ordering::Relaxed);
        let _ = acceptor.join();
        drop(srv); // releases the project lock before ours
        if fs::metadata(&p.sock).map(|m| m.ino()).ok() == ino {
            let _ = fs::remove_file(&p.sock);
        }
        drop(lock);
        result
    }

    #[cfg(test)]
    mod tests {
        use std::cell::Cell;
        use std::os::unix::net::UnixStream;
        use std::rc::Rc;

        use serde_json::json;
        use sm_protocol::{Request, RpcError};

        use super::*;

        #[test]
        fn session_stage_of_a_relative_path_means_the_callers_directory() {
            let cwd = std::env::current_dir().unwrap();
            let want = format!("session.stage(\"{}\")\n", cwd.join("part $1.step").to_string_lossy().replace('$', "\\$"));
            assert_eq!(stage_from_caller_dir("session.stage(\"part \\$1.step\")\n"), Some(want));
            assert_eq!(stage_from_caller_dir("session.stage(\"/abs/x.step\")\n"), None, "absolute stays");
            assert_eq!(stage_from_caller_dir("let b = model.create_brick(x: 1.0)\n"), None, "other scripts stay");
        }

        struct Fake(Rc<Cell<usize>>);

        impl Endpoint for Fake {
            fn call(&mut self, _: Request) -> Result<serde_json::Value, RpcError> {
                self.0.set(self.0.get() + 1);
                Ok(json!({}))
            }
        }

        fn line(id: u32, req: &Request) -> String {
            format!("{}\n", serde_json::to_string(&sm_protocol::Envelope::new(json!(id), req.clone())).unwrap())
        }

        /// One connection against `srv`: the lines to send after a good hello, and whether the client
        /// closes the connection at once.
        fn talk(srv: &mut Server, lines: &[String]) -> Vec<String> {
            use std::io::{BufRead, BufReader, Write};
            let (mut client, server_side) = UnixStream::pair().unwrap();
            let hello = json!({"smesh-warm": 1, "op": "hello", "identity": "id"}).to_string();
            writeln!(client, "{hello}").unwrap();
            for l in lines {
                client.write_all(l.as_bytes()).unwrap();
            }
            client.shutdown(std::net::Shutdown::Write).unwrap();
            assert!(matches!(srv.connection(server_side), After::Continue));
            BufReader::new(client).lines().map(Result::unwrap).collect()
        }

        /// One connection where the client sends `lines`, reads every reply, changes the project on
        /// disk (after its replies, before it hangs up) and only then closes.
        fn talk_then_touch_disk(srv: &mut Server, lines: &[String], touch: &Path) {
            use std::io::{BufRead, BufReader, Write};
            let (client, server_side) = UnixStream::pair().unwrap();
            std::thread::scope(|sc| {
                sc.spawn(move || {
                    let mut w = client.try_clone().unwrap();
                    let mut r = BufReader::new(client);
                    let hello = json!({"smesh-warm": 1, "op": "hello", "identity": "id"}).to_string();
                    writeln!(w, "{hello}").unwrap();
                    let mut reply = String::new();
                    r.read_line(&mut reply).unwrap();
                    for l in lines {
                        w.write_all(l.as_bytes()).unwrap();
                        reply.clear();
                        r.read_line(&mut reply).unwrap();
                    }
                    // The client has all its replies: this change is not ours to absorb.
                    std::fs::create_dir_all(touch.parent().unwrap()).unwrap();
                    std::fs::write(touch, "moved\n").unwrap();
                    w.shutdown(std::net::Shutdown::Write).unwrap();
                });
                assert!(matches!(srv.connection(server_side), After::Continue));
            });
        }

        #[test]
        fn a_change_on_disk_after_the_last_reply_is_not_absorbed_into_the_baseline() {
            let made = Rc::new(Cell::new(0));
            let (m, c) = (made.clone(), Rc::new(Cell::new(0)));
            let dir = std::env::temp_dir().join(format!("smw-unit-fp-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let mut srv = test_server(
                Box::new(move |_| {
                    m.set(m.get() + 1);
                    Ok(Box::new(Fake(c.clone())))
                }),
                dir.clone(),
                "id",
            );
            let open = Request::Open { path: dir.to_string_lossy().into_owned(), create: false };
            let apply = Request::Apply { op: "x.y".into(), params: json!({}), version: None };
            // After an open.
            talk_then_touch_disk(&mut srv, &[line(1, &open)], &dir.join("timeline/refs/heads/main"));
            assert_eq!(made.get(), 1);
            talk(&mut srv, &[line(1, &open)]);
            assert_eq!(made.get(), 2, "a change after the open reply forces a reopen");
            // After a save.
            let touched = dir.join("timeline/refs/heads/other");
            talk_then_touch_disk(&mut srv, &[line(1, &open), line(2, &apply), line(3, &Request::Save)], &touched);
            assert_eq!(made.get(), 2);
            talk(&mut srv, &[line(1, &open)]);
            assert_eq!(made.get(), 3, "a change after the save reply forces a reopen");
            // Nothing changed: the workspace is kept.
            talk(&mut srv, &[line(1, &open), line(2, &Request::Status)]);
            talk(&mut srv, &[line(1, &open)]);
            assert_eq!(made.get(), 3);
            std::fs::remove_dir_all(dir).unwrap();
        }

        fn fake_server(dir: &Path, made: &Rc<Cell<usize>>, wait: Duration) -> Server {
            let m = made.clone();
            let calls = Rc::new(Cell::new(0));
            let mut srv = test_server(
                Box::new(move |_| {
                    m.set(m.get() + 1);
                    Ok(Box::new(Fake(calls.clone())))
                }),
                dir.to_path_buf(),
                "id",
            );
            srv.read_wait = wait;
            srv
        }

        #[test]
        fn a_client_that_stops_talking_is_dropped_and_its_unsaved_work_discarded() {
            use std::io::{BufRead, BufReader, Write};
            let made = Rc::new(Cell::new(0));
            let dir = std::env::temp_dir().join(format!("smw-unit-stall-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let mut srv = fake_server(&dir, &made, Duration::from_millis(300));
            let open = Request::Open { path: dir.to_string_lossy().into_owned(), create: false };
            let apply = Request::Apply { op: "x.y".into(), params: json!({}), version: None };
            // The client says hello, applies, and then neither saves nor hangs up.
            let (mut client, server_side) = UnixStream::pair().unwrap();
            let hello = json!({"smesh-warm": 1, "op": "hello", "identity": "id"}).to_string();
            writeln!(client, "{hello}").unwrap();
            client.write_all(line(1, &open).as_bytes()).unwrap();
            client.write_all(line(2, &apply).as_bytes()).unwrap();
            let t = Instant::now();
            assert!(matches!(srv.connection(server_side), After::Continue));
            assert!(t.elapsed() < Duration::from_secs(5), "the connection ended by timeout");
            // The socket is still open on the client side: nothing but the timeout ended it.
            assert_eq!(BufReader::new(&client).lines().take(3).count(), 3);
            // A second client is served at once, from a workspace rebuilt from disk.
            talk(&mut srv, &[line(1, &open)]);
            assert_eq!(made.get(), 2, "state ahead of disk was discarded");
            drop(client);
            std::fs::remove_dir_all(dir).unwrap();
        }

        #[test]
        fn a_hello_that_is_not_answered_while_the_lock_is_held_is_busy_and_a_dead_server_is_seen() {
            let dir = std::env::temp_dir().join(format!("smw-unit-busy-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let lock_path = dir.join("l.lock");
            std::fs::write(&lock_path, "4242").unwrap();
            let held = OpenOptions::new().write(true).open(&lock_path).unwrap();
            held.try_lock().unwrap();
            // A server that never answers.
            let (client, _silent) = UnixStream::pair().unwrap();
            let t = Instant::now();
            let h = hello(client, "id", "p".into(), &lock_path, Duration::from_millis(300), "t");
            assert!(matches!(h, Hello::Busy));
            assert!(t.elapsed() < Duration::from_secs(5));
            assert_eq!(busy(&lock_path), "project busy: warm server pid 4242");
            // Without a live lock holder the same silence is a failure, not "busy".
            drop(held);
            let (client, _silent) = UnixStream::pair().unwrap();
            assert!(matches!(hello(client, "id", "p".into(), &lock_path, Duration::from_millis(300), "t"), Hello::Failed));
            // A server that dies mid-call: the client gets a typed error, never a hang.
            let (c, s) = UnixStream::pair().unwrap();
            let mut remote = Remote { r: BufReader::new(c.try_clone().unwrap()), w: c, next: 1, root: "p".into() };
            drop(s);
            let err = remote.call(Request::Status).unwrap_err();
            assert!(err.message.contains("warm server"), "{}", err.message);
            std::fs::remove_dir_all(dir).unwrap();
        }

        #[test]
        fn a_connection_that_changed_state_without_a_save_discards_the_workspace() {
            let made = Rc::new(Cell::new(0));
            let calls = Rc::new(Cell::new(0));
            let (m, c) = (made.clone(), calls.clone());
            let dir = std::env::temp_dir().join(format!("smw-unit-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let mut srv = test_server(
                Box::new(move |_| {
                    m.set(m.get() + 1);
                    Ok(Box::new(Fake(c.clone())))
                }),
                dir.clone(),
                "id",
            );
            let open = Request::Open { path: dir.to_string_lossy().into_owned(), create: false };
            let apply = Request::Apply { op: "x.y".into(), params: json!({}), version: None };
            // Read-only traffic keeps the workspace.
            let out = talk(&mut srv, &[line(0, &open), line(1, &Request::Status), line(2, &Request::Hash { at: None })]);
            assert_eq!((out.len(), made.get()), (4, 1), "{out:?}");
            talk(&mut srv, &[line(0, &open), line(1, &Request::Status)]);
            assert_eq!(made.get(), 1, "second connection reuses it");
            // A change followed by a successful save keeps it; a change alone (the client died) drops it.
            talk(&mut srv, &[line(0, &open), line(1, &apply), line(2, &Request::Save)]);
            assert_eq!(made.get(), 1);
            talk(&mut srv, &[line(0, &open), line(1, &apply)]);
            talk(&mut srv, &[line(0, &open), line(1, &Request::Status)]);
            assert_eq!(made.get(), 2, "state ahead of disk is discarded");
            // A wrong identity is refused and the connection ends without serving.
            let (mut client, server_side) = UnixStream::pair().unwrap();
            use std::io::Write;
            writeln!(client, "{}", json!({"smesh-warm": 1, "op": "hello", "identity": "other"})).unwrap();
            client.shutdown(std::net::Shutdown::Write).unwrap();
            assert!(matches!(srv.connection(server_side), After::Continue));
            assert!(calls.get() >= 5);
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}
