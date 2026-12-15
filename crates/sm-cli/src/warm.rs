//! The warm per-project server (S21): one process per project that keeps the replayed workspace
//! between `smesh` calls. See `DESIGN.md`, "Warm per-project server", for the protocol, the
//! election by lock, the identity handshake, the disk fingerprint and the exit rules.
//!
//! Unix only (a Unix domain socket under the user's temp directory); on other platforms every
//! function is a no-op and every call is cold.

use std::path::Path;

use sm_protocol::Endpoint;

use crate::Settings;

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
    use std::fs::{self, OpenOptions};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::os::unix::process::CommandExt;
    use std::path::PathBuf;
    use std::process::Stdio;
    use std::time::{Duration, Instant, UNIX_EPOCH};

    use serde_json::{Value, json};
    use sm_protocol::{Envelope, Hash256, Request, Response, RpcError};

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

    /// Socket and lock of the project at the canonical path `root`. The directory is private to
    /// the caller (0700, owned by them) or there are no paths. `create` makes it.
    fn paths(root: &Path, create: bool) -> Option<Paths> {
        let tmp = std::env::temp_dir();
        let uid = my_uid(&tmp)?;
        let dir = tmp.join(format!("smesh-warm-{uid}"));
        if create {
            match fs::DirBuilder::new().mode(0o700).create(&dir) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return None,
            }
        }
        let meta = fs::symlink_metadata(&dir).ok()?;
        if !meta.is_dir() || meta.uid() != uid || meta.permissions().mode() & 0o077 != 0 {
            return None;
        }
        let key = Hash256::of(root.as_os_str().as_encoded_bytes()).to_hex();
        let sock = dir.join(format!("{}.sock", &key[..16]));
        (sock.as_os_str().len() < MAX_SOCK_PATH).then(|| Paths { lock: dir.join(format!("{}.lock", &key[..16])), sock })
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

    impl Endpoint for Remote {
        fn call(&mut self, mut req: Request) -> Result<Value, RpcError> {
            if let Request::Open { path, .. } = &mut req {
                path.clone_from(&self.root);
            }
            let io = |what: &str, e: &dyn std::fmt::Display| RpcError::internal(format!("warm server: {what}: {e}"));
            let text = serde_json::to_string(&Envelope::new(json!(self.next), req)).map_err(|e| io("encode", &e))?;
            self.next += 1;
            send_line(&mut self.w, &text).map_err(|e| io("write", &e))?;
            let mut line = String::new();
            if self.r.read_line(&mut line).map_err(|e| io("read", &e))? == 0 {
                return Err(RpcError::internal("warm server: the server closed the connection"));
            }
            let resp: Response = serde_json::from_str(&line).map_err(|e| io("decode", &e))?;
            match (resp.result, resp.error) {
                (_, Some(e)) => Err(e),
                (Some(v), None) => Ok(v),
                (None, None) => Err(RpcError::internal("warm server: empty reply")),
            }
        }
    }

    enum Hello {
        Ok(Remote),
        /// The running server has another identity; it was told to retire.
        Retired,
        /// A server is alive and did not answer in time, or did not release the project.
        Busy,
        Failed,
    }

    fn hello(stream: UnixStream, ident: &str, root: String, lock: &Path, wait: Duration) -> Hello {
        let Ok(mut w) = stream.try_clone() else {
            return Hello::Failed;
        };
        let _ = stream.set_read_timeout(Some(wait));
        let _ = stream.set_write_timeout(Some(wait));
        let mut r = BufReader::new(stream);
        let line = json!({ "smesh-warm": 1, "op": "hello", "identity": ident }).to_string();
        if send_line(&mut w, &line).is_err() {
            return Hello::Failed;
        }
        match read_value(&mut r).and_then(|v| v["ok"].as_bool()) {
            Some(true) => {
                // Requests may take long; only a dead server matters now, and it closes the socket.
                let _ = r.get_ref().set_read_timeout(None);
                Hello::Ok(Remote { r, w, next: 1, root })
            }
            Some(false) => {
                let _ = send_line(&mut w, &control("retire"));
                let _ = read_value(&mut r);
                if wait_lock_free(lock) { Hello::Retired } else { Hello::Busy }
            }
            // No reply in time while the lock is held: the server is busy with someone else.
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
        let none = Ok(None);
        if settings.warm == Warm::Never {
            return none;
        }
        let Some(root) = canonical_project(settings) else {
            return none;
        };
        let start = settings.warm == Warm::Start;
        let Some(p) = paths(&root, start) else {
            return none;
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
                Ok(s) => match hello(s, &ident, open_path.clone(), &p.lock, client_wait()) {
                    Hello::Ok(r) => return Ok(Some(Box::new(r))),
                    Hello::Retired => {
                        if !start {
                            return none;
                        }
                    }
                    Hello::Busy => return Err(busy(&p.lock)),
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
            let _ = s.set_read_timeout(Some(wait));
            let _ = s.set_write_timeout(Some(wait));
            let mut r = BufReader::new(s);
            if send_line(&mut w, &control("retire")).is_ok() {
                let _ = read_value(&mut r);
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
                let _ = s.set_read_timeout(Some(wait));
                let _ = s.set_write_timeout(Some(wait));
                let mut r = BufReader::new(s);
                match send_line(&mut w, &control("ping")).ok().and_then(|()| read_value(&mut r)) {
                    Some(v) => format!("warm server running, pid {}", v["pid"]),
                    None if !lock_free(&p.lock) => format!("warm server not answering ({})", busy(&p.lock)),
                    None => "warm server not answering".to_owned(),
                }
            }
            Err(_) if lock_free(&p.lock) => "no warm server (stale socket)".to_owned(),
            Err(_) => "warm server starting".to_owned(),
        }
    }

    // ------------------------------------------------------------------ server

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

    fn effect(line: &str) -> Effect {
        match Envelope::parse(line).map(|e| e.request) {
            Ok(Request::Save) => Effect::Saves,
            Ok(Request::Open { .. }) => Effect::Opens,
            Ok(
                Request::Catalog
                | Request::Query { .. }
                | Request::Log { .. }
                | Request::Status
                | Request::Hash { .. }
                | Request::Export { .. }
                | Request::ScriptRecord { .. }
                | Request::Script { .. },
            ) => Effect::Reads,
            // Anything that can record a node or move HEAD, and anything unparsable.
            _ => Effect::Changes,
        }
    }

    type Make = Box<dyn FnMut(&Settings) -> Result<Box<dyn Endpoint>, String>>;

    struct Server {
        make: Make,
        settings: Settings,
        root: PathBuf,
        ident: String,
        ep: Option<Box<dyn Endpoint>>,
        fingerprint: Option<Hash256>,
        /// Longest silence (or unread output) of a client before its connection is dropped.
        read_wait: Duration,
    }

    enum After {
        Continue,
        Retire,
    }

    impl Server {
        fn open_endpoint(&mut self) -> Result<(), String> {
            if self.ep.is_none() {
                self.ep = Some((self.make)(&self.settings)?);
            }
            Ok(())
        }

        fn connection(&mut self, stream: UnixStream) -> After {
            let Ok(mut w) = stream.try_clone() else {
                return After::Continue;
            };
            let mut r = BufReader::new(stream);
            let _ = r.get_ref().set_read_timeout(Some(Duration::from_secs(10)));
            let _ = r.get_ref().set_write_timeout(Some(self.read_wait));
            let Some(first) = read_value(&mut r) else {
                return After::Continue;
            };
            let reply = |w: &mut UnixStream, v: Value| {
                let _ = send_line(w, &v.to_string());
            };
            match first["op"].as_str() {
                Some("ping") => {
                    reply(&mut w, json!({ "ok": true, "pid": std::process::id() }));
                    return After::Continue;
                }
                Some("retire") => {
                    reply(&mut w, json!({ "ok": true }));
                    return After::Retire;
                }
                Some("hello") => {}
                _ => return After::Continue,
            }
            if first["identity"].as_str() != Some(self.ident.as_str()) {
                reply(&mut w, json!({ "ok": false }));
                // The client may now ask us to retire.
                if let Some(v) = read_value(&mut r)
                    && v["op"] == "retire"
                {
                    reply(&mut w, json!({ "ok": true }));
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
                reply(&mut w, json!({ "ok": false, "error": e }));
                return After::Continue;
            }
            reply(&mut w, json!({ "ok": true }));
            // A client that stalls (suspended, or blocked on its own full stdout) must not hold the
            // project for ever: a timeout ends the connection like a hang-up, and the unsaved rule
            // below keeps disk and memory consistent.
            let _ = r.get_ref().set_read_timeout(Some(self.read_wait));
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
                let eff = effect(text);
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
                let resp = ep.handle_text(text);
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
                if send_line(&mut w, &out).is_err() {
                    break;
                }
            }
            if unsaved {
                // Memory is ahead of disk (the client died, or the save failed): what a killed
                // cold command would have left is what is on disk, so start from that.
                self.ep = None;
                self.fingerprint = None;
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
        }
    }

    pub(super) fn serve(settings: &Settings) -> Result<(), String> {
        let root = canonical_project(settings).ok_or("warm serve: -p must name an existing project")?;
        let p = paths(&root, true).ok_or("warm serve: no private socket directory or the socket path is too long")?;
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
        let mut srv = Server {
            make: Box::new(crate::connect_standard),
            ident: identity(&root, settings),
            settings: cold,
            root: root.clone(),
            ep: None,
            fingerprint: None,
            read_wait: env_secs("SMESH_WARM_READ_SECS", DEFAULT_READ_SECS),
        };
        let mut last = Instant::now();
        let mut checked = Instant::now();
        let result = loop {
            match listener.accept() {
                Ok((s, _)) => {
                    let _ = s.set_nonblocking(false);
                    let after = srv.connection(s);
                    last = Instant::now();
                    if matches!(after, After::Retire) {
                        break Ok(());
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(POLL);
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
                Err(e) => break Err(format!("accept: {e}")),
            }
        };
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
            let h = hello(client, "id", "p".into(), &lock_path, Duration::from_millis(300));
            assert!(matches!(h, Hello::Busy));
            assert!(t.elapsed() < Duration::from_secs(5));
            assert_eq!(busy(&lock_path), "project busy: warm server pid 4242");
            // Without a live lock holder the same silence is a failure, not "busy".
            drop(held);
            let (client, _silent) = UnixStream::pair().unwrap();
            assert!(matches!(hello(client, "id", "p".into(), &lock_path, Duration::from_millis(300)), Hello::Failed));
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
