//! S21: the warm per-project server against the cold call, which is the oracle. Two copies of one
//! project receive the same commands, one cold and one through a warm server; stdout, exit codes
//! and every file of the project must be equal. The server's socket directory is private to each
//! test (`TMPDIR`) and every server is stopped when its test ends.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

const MILESTONE: &str = r#"let b = model.create_brick(x: 4.0, y: 4.0, z: 4.0)
mesh.size(targets: b.volume, size: 1.0)
mesh.scheme(targets: b.volume, scheme: "map")
let m = mesh.run(targets: b.volume)
fem.block_add(block: 1, volumes: b.volume)
fem.block_element_type(block: 1, element_type: "HEX8")
session.export(path: "out.vtu")
print session.hash()
"#;

static N: AtomicUsize = AtomicUsize::new(0);

/// A scratch area: a short socket directory (`sun_path` is short) and projects beside it.
struct Area {
    root: PathBuf,
    sock: PathBuf,
    threads: Option<&'static str>,
    projects: Vec<PathBuf>,
}

impl Area {
    fn new(threads: Option<&'static str>) -> Self {
        let n = N.fetch_add(1, Ordering::Relaxed);
        let root = std::path::PathBuf::from(format!("/tmp/smw-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let sock = root.join("s");
        std::fs::create_dir_all(&sock).unwrap();
        Self { root, sock, threads, projects: Vec::new() }
    }

    /// A fresh project `<area>/<tag>/p` (every copy is named `p`, so `project.toml` is equal).
    fn project(&mut self, tag: &str) -> PathBuf {
        let p = self.root.join(tag).join("p");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        let o = self.smesh(&p, false, &["new", p.to_str().unwrap()]);
        assert_eq!(o.0, 0, "{}", o.2);
        self.projects.push(p.clone());
        p
    }

    /// Run `smesh` for `project`, returning (exit code, stdout, stderr). `warm` adds `--warm`.
    fn smesh(&self, project: &Path, warm: bool, args: &[&str]) -> (i32, String, String) {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_smesh"));
        cmd.args(["--fixed-time", "2026-01-01T00:00:00Z", "--author", "t"]);
        if warm {
            cmd.arg("--warm");
        }
        if args[0] != "new" {
            cmd.arg("-p").arg(project);
        }
        cmd.args(args)
            .current_dir(&self.root)
            .env("TMPDIR", &self.sock)
            .env("SMESH_WARM_IDLE_SECS", "120")
            .env_remove("SMESH_WARM")
            .stdin(Stdio::null());
        match self.threads {
            Some(t) => cmd.env("RAYON_NUM_THREADS", t),
            None => cmd.env_remove("RAYON_NUM_THREADS"),
        };
        let o = cmd.output().expect("spawn smesh");
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
    }

    /// Every file of the project but the lock, relative path to bytes.
    fn tree(project: &Path) -> BTreeMap<String, Vec<u8>> {
        fn go(dir: &Path, rel: &str, out: &mut BTreeMap<String, Vec<u8>>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let e = e.unwrap();
                let name = e.file_name().to_string_lossy().into_owned();
                let rel = if rel.is_empty() { name } else { format!("{rel}/{name}") };
                if e.file_type().unwrap().is_dir() {
                    go(&e.path(), &rel, out);
                } else if rel != ".cache/lock" {
                    out.insert(rel, std::fs::read(e.path()).unwrap());
                }
            }
        }
        let mut out = BTreeMap::new();
        go(project, "", &mut out);
        out
    }

    fn server_pid(&self, project: &Path) -> Option<u32> {
        let (_, out, _) = self.smesh(project, false, &["warm", "status"]);
        // The first line names the pid; the lines after it say what the server does and who is attached.
        out.lines().next()?.trim().strip_prefix("warm server running, pid ").and_then(|p| p.parse().ok())
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        for p in &self.projects.clone() {
            let _ = self.smesh(p, false, &["warm", "stop"]);
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn kill9(pid: u32) {
    assert!(Command::new("kill").args(["-9", &pid.to_string()]).status().unwrap().success());
    for _ in 0..200 {
        if Command::new("kill").args(["-0", &pid.to_string()]).stderr(Stdio::null()).status().unwrap().success() {
            std::thread::sleep(std::time::Duration::from_millis(10));
        } else {
            return;
        }
    }
    panic!("server {pid} did not die");
}

/// Same commands on a cold and a warm copy: equal exit code, stdout (project path masked) and
/// files after every step.
fn oracle(threads: Option<&'static str>) {
    let mut a = Area::new(threads);
    let cold = a.project("cold");
    let warm = a.project("warm");
    for p in [&cold, &warm] {
        std::fs::write(p.join("m.smesh"), MILESTONE).unwrap();
        std::fs::write(p.join("more.smesh"), "mesh.size(targets: all volumes, size: 0.5)\n").unwrap();
        std::fs::write(p.join("bad.smesh"), "mesh.size(targets: all volumes, size: 0.7)\nassert false\n").unwrap();
    }
    let steps: &[&[&str]] = &[
        &["run", "m.smesh", "--print-hash"],
        &["status"],
        &["hash"],
        &["log"],
        &["validate"],
        &["quality"],
        &["export", "again.smsh"],
        &["export", "again.vtu"],
        &["apply", "model.create_brick", r#"{"x":3.0,"y":3.0,"z":3.0}"#],
        &["run", "more.smesh"],
        &["status"],
        &["undo"],
        &["status"],
        &["redo"],
        &["run", "bad.smesh"],
        &["status"],
        &["log"],
        &["hash"],
        &["record"],
    ];
    for (i, step) in steps.iter().enumerate() {
        let mut results = Vec::new();
        for (is_warm, p) in [(false, &cold), (true, &warm)] {
            let mut args: Vec<String> = step.iter().map(|s| (*s).to_owned()).collect();
            if args[0] == "run" {
                args[1] = p.join(step[1]).to_string_lossy().into_owned();
            }
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let r = a.smesh(p, is_warm, &refs);
            let mask = |t: &str| t.replace(p.parent().unwrap().to_str().unwrap(), "<P>");
            results.push((r.0, mask(&r.1), mask(&r.2)));
        }
        assert_eq!(results[0], results[1], "step {i} {step:?}: cold vs warm");
        assert_eq!(Area::tree(&cold), Area::tree(&warm), "step {i} {step:?}: project files");
    }
    assert!(a.server_pid(&warm).is_some(), "the warm project has a live server");
    assert!(a.server_pid(&cold).is_none(), "the cold project never started one");
}

#[test]
fn warm_and_cold_calls_agree_on_every_command_one_thread() {
    oracle(Some("1"));
}

#[test]
fn warm_and_cold_calls_agree_on_every_command_default_threads() {
    oracle(None);
}

#[test]
fn a_killed_server_is_replaced_and_the_project_is_intact() {
    let mut a = Area::new(Some("1"));
    let p = a.project("kill");
    std::fs::write(p.join("m.smesh"), MILESTONE).unwrap();
    assert_eq!(a.smesh(&p, true, &["run", p.join("m.smesh").to_str().unwrap()]).0, 0);
    let before = a.smesh(&p, true, &["hash"]);
    let pid = a.server_pid(&p).expect("server up");
    kill9(pid);
    // A stale socket and a free lock: the next call starts a new server and gets the same answer.
    assert_eq!(a.smesh(&p, true, &["hash"]), before);
    let pid2 = a.server_pid(&p).expect("a new server");
    assert_ne!(pid, pid2);
    // Without --warm a call still works (it uses the live server, or goes cold when there is none).
    kill9(pid2);
    assert_eq!(a.smesh(&p, false, &["hash"]), before);
}

#[test]
fn changes_on_disk_are_seen_by_a_live_server() {
    let mut a = Area::new(Some("1"));
    let p = a.project("disk");
    std::fs::write(p.join("m.smesh"), MILESTONE).unwrap();
    std::fs::write(p.join("more.smesh"), "mesh.size(targets: all volumes, size: 0.5)\n").unwrap();
    assert_eq!(a.smesh(&p, true, &["run", p.join("m.smesh").to_str().unwrap()]).0, 0);
    let first = a.smesh(&p, true, &["hash"]).1;
    assert_eq!(a.smesh(&p, true, &["run", p.join("more.smesh").to_str().unwrap()]).0, 0);
    let second = a.smesh(&p, true, &["hash"]).1;
    assert_ne!(first, second);
    // Move main back one node behind the server's back, as a `git checkout` of the ref would.
    let log = a.smesh(&p, true, &["--json", "log", "--limit", "1000"]).1;
    let v: serde_json::Value = serde_json::from_str(&log).unwrap();
    let nodes: Vec<String> = v["nodes"].as_array().unwrap().iter().map(|e| e["node"].as_str().unwrap().to_owned()).collect();
    let older = nodes[1].clone();
    std::fs::write(p.join("timeline/refs/heads/main"), format!("{older}\n")).unwrap();
    let copy = a.root.join("disk-copy").join("p");
    copy_dir(&p, &copy);
    let _ = std::fs::remove_file(copy.join(".cache/lock"));
    let cold = a.smesh(&copy, false, &["hash"]).1;
    assert_eq!(a.smesh(&p, true, &["hash"]).1, cold, "the server reopened from disk");
    assert_eq!(cold, first, "and the older tip has the first state");
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

#[test]
fn another_identity_retires_the_server_and_a_cold_command_never_hits_the_lock() {
    let mut a = Area::new(Some("1"));
    let p = a.project("ident");
    assert_eq!(a.smesh(&p, true, &["status"]).0, 0);
    let pid = a.server_pid(&p).expect("server up");
    // Another author is another identity: the old server is retired and the call is served.
    let o = Command::new(env!("CARGO_BIN_EXE_smesh"))
        .args(["--author", "other", "--fixed-time", "2026-01-01T00:00:00Z", "-p"])
        .arg(&p)
        .args(["status"])
        .env("TMPDIR", &a.sock)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_ne!(a.server_pid(&p), Some(pid));
    // A cold command that opens the project itself (`serve` with `SMESH_WARM=0`, a private
    // session) steps the server aside.
    let _ = a.smesh(&p, true, &["status"]);
    let o = smesh_env(&a, &p, false, &["serve", "--stdio"], &[("SMESH_WARM", "0")]);
    assert_eq!(o.0, 0, "{}", o.2);
    assert!(a.server_pid(&p).is_none(), "a cold open retired the server");
    // `serve` by default is interactive, hence warm (F13): it uses the server and leaves it up.
    let o = a.smesh(&p, false, &["serve", "--stdio"]);
    assert_eq!(o.0, 0, "{}", o.2);
    assert!(a.server_pid(&p).is_some(), "serve attached to a warm server of the project");
}

#[test]
fn concurrent_commands_are_serialized_not_interleaved() {
    let mut a = Area::new(Some("1"));
    let p = a.project("conc");
    assert_eq!(a.smesh(&p, true, &["status"]).0, 0);
    let base = a.smesh(&p, true, &["--json", "log", "--limit", "1000"]).1;
    let before = serde_json::from_str::<serde_json::Value>(&base).unwrap()["nodes"].as_array().unwrap().len();
    let area = &a;
    std::thread::scope(|s| {
        let hs: Vec<_> = (0..6)
            .map(|i| {
                let p = &p;
                s.spawn(move || {
                    let params = format!("{{\"x\":{},\"y\":2.0,\"z\":2.0}}", 1.0 + f64::from(i) / 10.0);
                    area.smesh(p, true, &["apply", "model.create_brick", &params])
                })
            })
            .collect();
        for h in hs {
            let r = h.join().unwrap();
            assert_eq!(r.0, 0, "{}", r.2);
        }
    });
    let log = a.smesh(&p, true, &["--json", "log", "--limit", "1000"]).1;
    let after = serde_json::from_str::<serde_json::Value>(&log).unwrap()["nodes"].as_array().unwrap().len();
    assert_eq!(after, before + 6, "every command recorded exactly one node");
}

/// A project as after a `git clone`: no `.cache`. `open` repairs it (writes HEAD, reports clean);
/// a read-only command must leave the same project and the same `dirty` cold and warm as the
/// autosaving `serve --stdio` path does.
#[test]
fn a_read_only_command_on_a_project_without_cache_repairs_it_cold_and_warm() {
    let mut a = Area::new(Some("1"));
    let cold = a.project("cold");
    let warm = a.project("warm");
    let viaserve = a.project("serve");
    for p in [&cold, &warm, &viaserve] {
        std::fs::write(p.join("m.smesh"), MILESTONE).unwrap();
        assert_eq!(a.smesh(p, false, &["run", p.join("m.smesh").to_str().unwrap()]).0, 0);
        std::fs::remove_dir_all(p.join(".cache")).unwrap();
    }
    // The oracle: the autosaving stream path.
    let o = Command::new(env!("CARGO_BIN_EXE_smesh"))
        .args(["--fixed-time", "2026-01-01T00:00:00Z", "--author", "t", "-p"])
        .arg(&viaserve)
        .args(["serve", "--stdio"])
        .env("TMPDIR", &a.sock)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(o.status.success());
    let want = Area::tree(&viaserve);
    assert!(want.contains_key(".cache/HEAD"));
    for (is_warm, p) in [(false, &cold), (true, &warm)] {
        let o = a.smesh(p, is_warm, &["status"]);
        assert_eq!(o.0, 0, "{}", o.2);
        assert!(o.1.contains("dirty: false"), "warm={is_warm}: {}", o.1);
        assert!(p.join(".cache/HEAD").is_file(), "warm={is_warm}: open repaired the project");
        assert_eq!(Area::tree(p).keys().collect::<Vec<_>>(), want.keys().collect::<Vec<_>>(), "warm={is_warm}");
    }
    // A second call, now served from the live server, agrees with the cold one.
    let mask = |p: &Path, t: String| t.replace(p.parent().unwrap().to_str().unwrap(), "<P>");
    assert_eq!(mask(&warm, a.smesh(&warm, true, &["status"]).1), mask(&cold, a.smesh(&cold, false, &["status"]).1));
}

/// A script whose output (about 300 KB) cannot fit in a pipe that nobody reads.
fn loud_script() -> String {
    let mut s = String::from("let b = model.create_brick(x: 2.0, y: 2.0, z: 2.0)\n");
    let line = "x".repeat(1000);
    for _ in 0..300 {
        s.push_str(&format!("print \"{line}\"\n"));
    }
    s
}

/// Start a warm `run` whose stdout is a pipe that is never read: after its save the client blocks
/// writing its result, with the connection to the server still open.
fn stalled_client(a: &Area, p: &Path, env: &[(&str, &str)]) -> std::process::Child {
    std::fs::write(p.join("loud.smesh"), loud_script()).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_smesh"));
    cmd.args(["--fixed-time", "2026-01-01T00:00:00Z", "--author", "t", "--warm", "-p"])
        .arg(p)
        .args(["run", p.join("loud.smesh").to_str().unwrap()])
        .current_dir(&a.root)
        .env("TMPDIR", &a.sock)
        .env("SMESH_WARM_IDLE_SECS", "120")
        .env("RAYON_NUM_THREADS", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let child = cmd.spawn().unwrap();
    // Wait until the run has saved (a node file exists), then a little for the write to block.
    for _ in 0..1200 {
        if std::fs::read_dir(p.join("timeline/ops")).map_or(0, Iterator::count) > 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    std::thread::sleep(std::time::Duration::from_millis(500));
    let mut child = child;
    assert!(child.try_wait().unwrap().is_none(), "the client is blocked on its full stdout, still connected");
    child
}

fn smesh_env(a: &Area, p: &Path, warm: bool, args: &[&str], env: &[(&str, &str)]) -> (i32, String, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_smesh"));
    cmd.args(["--fixed-time", "2026-01-01T00:00:00Z", "--author", "t"]);
    if warm {
        cmd.arg("--warm");
    }
    cmd.arg("-p").arg(p).args(args).current_dir(&a.root).env("TMPDIR", &a.sock).env("RAYON_NUM_THREADS", "1").stdin(Stdio::null());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let o = cmd.output().unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

#[test]
fn a_stalled_client_does_not_block_the_next_call_beyond_the_bound() {
    let mut a = Area::new(Some("1"));
    let p = a.project("stall");
    let cold = a.project("stallcold");
    std::fs::write(cold.join("loud.smesh"), loud_script()).unwrap();
    // The cold oracle runs the same script, reading all of it.
    assert_eq!(a.smesh(&cold, false, &["run", cold.join("loud.smesh").to_str().unwrap()]).0, 0);
    let want = a.smesh(&cold, false, &["hash"]).1;
    // The server drops a silent connection after 2 s.
    let mut child = stalled_client(&a, &p, &[("SMESH_WARM_READ_SECS", "2")]);
    let t = std::time::Instant::now();
    let r = a.smesh(&p, true, &["hash"]);
    let waited = t.elapsed();
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(r.0, 0, "{}", r.2);
    assert!(waited < std::time::Duration::from_secs(40), "second call waited {waited:?}");
    assert_eq!(r.1, want, "same state hash as the cold call");
    assert_eq!(a.smesh(&p, true, &["hash"]).1, want);
}

#[test]
fn a_server_that_stays_busy_gives_a_typed_error_not_a_hang() {
    let mut a = Area::new(Some("1"));
    let p = a.project("busy");
    // The server waits 600 s for the stalled client; the callers give up after 2 s.
    let mut child = stalled_client(&a, &p, &[("SMESH_WARM_READ_SECS", "600")]);
    let env = [("SMESH_WARM_WAIT_SECS", "2")];
    let t = std::time::Instant::now();
    let warm = smesh_env(&a, &p, true, &["hash"], &env);
    let cold = smesh_env(&a, &p, false, &["hash"], &env);
    let stopped = smesh_env(&a, &p, false, &["warm", "stop"], &env);
    let waited = t.elapsed();
    let _ = child.kill();
    let _ = child.wait();
    for (what, r) in [("warm", &warm), ("cold", &cold), ("stop", &stopped)] {
        assert_ne!(r.0, 0, "{what}: {r:?}");
        assert!(r.2.contains("project busy: warm server pid "), "{what}: {}", r.2);
    }
    assert!(waited < std::time::Duration::from_secs(60), "{waited:?}");
    // The client is gone: the server frees the project and the next call works.
    assert_eq!(a.smesh(&p, true, &["status"]).0, 0);
}

/// `apply <op> -` with a stdin producer slower than the server's read bound: the input is read
/// before the connection exists, so the call succeeds and leaves the cold call's state.
#[test]
fn slow_stdin_params_do_not_hit_the_server_read_bound() {
    use std::io::Write;
    let mut a = Area::new(Some("1"));
    let p = a.project("slowin");
    let cold = a.project("slowincold");
    let params = r#"{"x":3.0,"y":1.0,"z":1.0}"#;
    let c = a.smesh(&cold, false, &["apply", "model.create_brick", params]);
    assert_eq!(c.0, 0, "{}", c.2);
    let want = a.smesh(&cold, false, &["hash"]).1;
    let mut child = Command::new(env!("CARGO_BIN_EXE_smesh"))
        .args(["--fixed-time", "2026-01-01T00:00:00Z", "--author", "t", "--warm", "-p"])
        .arg(&p)
        .args(["apply", "model.create_brick", "-"])
        .current_dir(&a.root)
        .env("TMPDIR", &a.sock)
        .env("SMESH_WARM_IDLE_SECS", "120")
        .env("SMESH_WARM_READ_SECS", "2")
        .env("RAYON_NUM_THREADS", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    std::thread::sleep(std::time::Duration::from_secs(5));
    writeln!(stdin, "{params}").unwrap();
    drop(stdin);
    let o = child.wait_with_output().unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(0), "{err}");
    assert_eq!(a.smesh(&p, true, &["hash"]).1, want, "same state hash as the cold call");
}

// ---- F12 item 5: a call waits for a busy server; F13: MCP on the warm server -------------------

use std::time::{Duration, Instant};

/// A script that keeps the server busy for a few seconds: a hex mesh of about 2e6 cells.
fn long_script() -> String {
    "let b = model.create_brick(x: 10.0, y: 10.0, z: 10.0)\n\
     mesh.size(targets: b.volume, size: 0.08)\n\
     mesh.scheme(targets: b.volume, scheme: \"map\")\n\
     let m = mesh.run(targets: b.volume)\n\
     print session.hash()\n"
        .to_owned()
}

fn spawn_long(a: &Area, p: &Path) -> std::process::Child {
    std::fs::write(p.join("long.smesh"), long_script()).unwrap();
    Command::new(env!("CARGO_BIN_EXE_smesh"))
        .args(["--fixed-time", "2026-01-01T00:00:00Z", "--author", "t", "--warm", "-p"])
        .arg(p)
        .args(["run", p.join("long.smesh").to_str().unwrap()])
        .current_dir(&a.root)
        .env("TMPDIR", &a.sock)
        .env("SMESH_WARM_IDLE_SECS", "120")
        .env("RAYON_NUM_THREADS", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Wait until the server reports that it runs a command.
fn wait_running(a: &Area, p: &Path) {
    for _ in 0..400 {
        if a.smesh(p, false, &["warm", "status"]).1.contains("busy: ") {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("the server never reported a running command");
}

/// The server's long command here is the replay of a project with a big mesh (a few seconds, and a
/// small reply), which is what a first warm call after a restart pays.
#[test]
fn a_call_queued_behind_a_long_command_waits_for_it_and_succeeds() {
    let mut a = Area::new(Some("1"));
    let p = a.project("wait");
    std::fs::write(p.join("long.smesh"), long_script()).unwrap();
    assert_eq!(a.smesh(&p, false, &["run", p.join("long.smesh").to_str().unwrap()]).0, 0);
    let want = a.smesh(&p, false, &["hash"]).1;
    let t = Instant::now();
    // The first warm call starts the server, which replays the project.
    let first = Command::new(env!("CARGO_BIN_EXE_smesh"))
        .args(["--fixed-time", "2026-01-01T00:00:00Z", "--author", "t", "--warm", "-p"])
        .arg(&p)
        .arg("hash")
        .current_dir(&a.root)
        .env("TMPDIR", &a.sock)
        .env("SMESH_WARM_IDLE_SECS", "120")
        .env("RAYON_NUM_THREADS", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    wait_running(&a, &p);
    // The bound is 2 s; the replay runs longer, and the server answers with beats meanwhile.
    let r = smesh_env(&a, &p, true, &["hash"], &[("SMESH_WARM_WAIT_SECS", "2")]);
    let waited = t.elapsed();
    let o = first.wait_with_output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(r.0, 0, "{}", r.2);
    assert!(r.2.contains("is busy") && r.2.contains("running session.open"), "the user is told what the server does: {}", r.2);
    assert_eq!(r.1, want, "same state as the cold call");
    assert_eq!(String::from_utf8_lossy(&o.stdout), want);
    assert!(waited > Duration::from_secs(2), "the replay did outlast the bound: {waited:?}");
}

#[test]
fn a_stopped_server_gives_the_busy_error_within_the_bound() {
    let mut a = Area::new(Some("1"));
    let p = a.project("stopped");
    assert_eq!(a.smesh(&p, true, &["status"]).0, 0);
    let pid = a.server_pid(&p).unwrap();
    let sig = |s: &str| assert!(Command::new("kill").args([s, &pid.to_string()]).status().unwrap().success());
    sig("-STOP");
    let t = Instant::now();
    let r = smesh_env(&a, &p, true, &["hash"], &[("SMESH_WARM_WAIT_SECS", "2")]);
    let st = smesh_env(&a, &p, false, &["warm", "status"], &[("SMESH_WARM_WAIT_SECS", "2")]);
    let waited = t.elapsed();
    sig("-CONT");
    assert_ne!(r.0, 0);
    assert!(r.2.contains(&format!("project busy: warm server pid {pid}")), "{}", r.2);
    assert!(st.1.contains("not answering"), "{}", st.1);
    assert!(waited < Duration::from_secs(30), "{waited:?}");
    assert_eq!(a.smesh(&p, true, &["status"]).0, 0, "the server is fine after SIGCONT");
}

#[test]
fn cancelling_a_waiting_call_leaves_the_server_and_the_project_consistent() {
    let mut a = Area::new(Some("1"));
    let p = a.project("cancel");
    let cold = a.project("cancelcold");
    std::fs::write(cold.join("long.smesh"), long_script()).unwrap();
    assert_eq!(a.smesh(&cold, false, &["run", cold.join("long.smesh").to_str().unwrap()]).0, 0);
    let want = a.smesh(&cold, false, &["hash"]).1;
    assert_eq!(a.smesh(&p, true, &["status"]).0, 0);
    let pid = a.server_pid(&p).unwrap();
    let child = spawn_long(&a, &p);
    wait_running(&a, &p);
    // A call that waits, and is interrupted (Ctrl-C is SIGINT) while it waits.
    // (Through perl so that SIGINT has its default action even when a shell started the test run in
    // the background, which makes children ignore it.)
    let mut waiting = Command::new("perl")
        .args(["-e", "$SIG{INT} = 'DEFAULT'; exec @ARGV", env!("CARGO_BIN_EXE_smesh")])
        .args(["--fixed-time", "2026-01-01T00:00:00Z", "--author", "t", "--warm", "-p"])
        .arg(&p)
        .args(["apply", "model.create_brick", r#"{"x":9.0,"y":1.0,"z":1.0}"#])
        .env("TMPDIR", &a.sock)
        .env("RAYON_NUM_THREADS", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // It is queued: the server says one is waiting.
    for _ in 0..400 {
        if a.smesh(&p, false, &["warm", "status"]).1.contains(", 1 waiting") {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(a.smesh(&p, false, &["warm", "status"]).1.contains(", 1 waiting"));
    assert!(Command::new("kill").args(["-INT", &waiting.id().to_string()]).status().unwrap().success());
    let _ = waiting.wait();
    let o = child.wait_with_output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(a.server_pid(&p), Some(pid), "the same server, undisturbed");
    assert_eq!(a.smesh(&p, true, &["hash"]).1, want, "the cancelled call applied nothing; the long one is whole");
    assert_eq!(a.smesh(&p, true, &["--json", "log", "--limit", "100"]).0, 0);
}

/// An MCP client of a project, on the real binary.
struct McpClient {
    child: std::process::Child,
    out: std::io::BufReader<std::process::ChildStdout>,
    id: u64,
}

impl McpClient {
    fn start(a: &Area, p: &Path) -> Self {
        Self::start_with(a, p, &[])
    }

    /// With extra environment (`SMESH_WRITER`, `SMESH_WARM_IDLE_SECS`, ...).
    fn start_with(a: &Area, p: &Path, env: &[(&str, &str)]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_smesh"))
            .args(["--fixed-time", "2026-01-01T00:00:00Z", "--author", "t", "-p"])
            .arg(p)
            .arg("mcp")
            .current_dir(&a.root)
            .env("TMPDIR", &a.sock)
            .env("SMESH_WARM_IDLE_SECS", "120")
            .env("RAYON_NUM_THREADS", "1")
            .env_remove("SMESH_WARM")
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let out = std::io::BufReader::new(child.stdout.take().unwrap());
        let mut c = Self { child, out, id: 0 };
        let r = c.rpc("initialize", serde_json::json!({"protocolVersion": "2025-06-18"}));
        assert!(r["result"]["serverInfo"].is_object(), "{r}");
        c
    }

    fn rpc(&mut self, method: &str, params: serde_json::Value) -> serde_json::Value {
        use std::io::{BufRead, Write};
        self.id += 1;
        let line = serde_json::json!({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params});
        writeln!(self.child.stdin.as_mut().unwrap(), "{line}").unwrap();
        let mut reply = String::new();
        self.out.read_line(&mut reply).unwrap();
        serde_json::from_str(&reply).unwrap_or_else(|e| panic!("{e}: {reply}"))
    }

    /// The whole `result` of a tool call: `content` text, `structuredContent`, `isError`.
    fn call(&mut self, name: &str, args: serde_json::Value) -> serde_json::Value {
        let r = self.rpc("tools/call", serde_json::json!({"name": name, "arguments": args}));
        assert!(r["result"].is_object(), "{r}");
        r["result"].clone()
    }

    /// `structuredContent` of a tool call (or the error object of a failed tool).
    fn tool(&mut self, name: &str, args: serde_json::Value) -> serde_json::Value {
        let r = self.rpc("tools/call", serde_json::json!({"name": name, "arguments": args}));
        assert!(r["result"].is_object(), "{r}");
        r["result"]["structuredContent"].clone()
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

#[test]
fn mcp_and_warm_calls_act_on_one_live_session() {
    let mut a = Area::new(Some("1"));
    let p = a.project("mcp");
    let cold = a.project("mcpcold");
    let brick = |x: f64| format!("{{\"x\":{x},\"y\":2.0,\"z\":2.0}}");
    let mut m = McpClient::start(&a, &p);
    // Apply through MCP; the warm CLI sees it at once.
    let r = m.tool("model__create_brick", serde_json::json!({"x": 1.0, "y": 2.0, "z": 2.0}));
    let s1 = r["session"].clone();
    assert!(s1["state"].is_string() && s1["rev"].is_u64() && s1["server"].is_u64(), "every reply carries the stamp: {r}");
    let h = a.smesh(&p, true, &["hash"]).1;
    assert!(h.contains(s1["state"].as_str().unwrap()), "{h} vs {s1}");
    let n1 = a.smesh(&p, true, &["--json", "log", "--limit", "100"]).1;
    assert_eq!(serde_json::from_str::<serde_json::Value>(&n1).unwrap()["nodes"].as_array().unwrap().len(), 1);
    // Apply through the CLI; MCP sees it, and the stamp says the state moved.
    assert_eq!(a.smesh(&p, true, &["apply", "model.create_brick", &brick(3.0)]).0, 0);
    let st = m.tool("session_status", serde_json::json!({}));
    assert_eq!(st["nodes"], 2, "{st}");
    assert_ne!(st["session"]["state"], s1["state"]);
    assert!(st["session"]["rev"].as_u64() > s1["rev"].as_u64(), "the revision moved: {st} vs {s1}");
    // Undo through the CLI, apply through MCP: the node chain is the cold replay of the same ops.
    assert_eq!(a.smesh(&p, true, &["undo"]).0, 0);
    // The agent looks first (the user took back the step it had seen: its next op would otherwise be
    // a conflict on a side branch, see the hazard tests); then its op lands on the shared mesh.
    let _ = m.tool("session_status", serde_json::json!({}));
    let r = m.tool("model__create_brick", serde_json::json!({"x": 5.0, "y": 2.0, "z": 2.0}));
    assert!(r["session"]["state"].is_string());
    let warm_hash = a.smesh(&p, true, &["hash"]).1;
    for x in [1.0, 5.0] {
        assert_eq!(a.smesh(&cold, false, &["apply", "model.create_brick", &brick(x)]).0, 0);
    }
    let st = m.tool("session_status", serde_json::json!({}));
    assert_eq!(st["state"].as_str().map(|s| warm_hash.contains(s)), Some(true), "MCP and the CLI hash the same state");
    drop(m);
    assert_eq!(a.smesh(&p, false, &["warm", "stop"]).0, 0);
    let cold_hash = a.smesh(&cold, false, &["hash"]).1;
    assert_eq!(warm_hash, cold_hash, "the shared session is the cold replay of its ops");
    assert_eq!(a.smesh(&p, false, &["hash"]).1, cold_hash, "and so is the project on disk");
}

#[test]
fn a_conflicting_write_is_saved_on_a_side_branch_with_the_stamp() {
    // Rewritten for F14/F15: it used to assert the op's own error (`unknown entity`) for the loser.
    // Now the writer's command runs on the mesh it saw and is saved on a side branch.
    let mut a = Area::new(Some("1"));
    let p = a.project("conflict");
    let mut m = McpClient::start(&a, &p);
    let r = m.tool("model__create_brick", serde_json::json!({"x": 1.0, "y": 1.0, "z": 1.0}));
    let vol = r["delta"]["outputs"]["volume"].clone();
    assert!(!vol.is_null(), "{r}");
    // Another client undoes the brick: the entity the MCP client holds is gone.
    assert_eq!(a.smesh(&p, true, &["undo"]).0, 0);
    let main = serde_json::from_str::<serde_json::Value>(a.smesh(&p, true, &["--json", "status"]).1.trim()).unwrap();
    let e = m.call("mesh__size", serde_json::json!({"targets": vol, "size": 0.5}));
    assert_eq!(e["isError"], false, "the command ran on the mesh the writer saw: {e}");
    let s = &e["structuredContent"]["session"];
    assert_eq!(s["conflict"]["branch"], "main.agent.1", "{e}");
    assert!(s["state"].is_string(), "and the stamp: {e}");
    let after = serde_json::from_str::<serde_json::Value>(a.smesh(&p, true, &["--json", "status"]).1.trim()).unwrap();
    assert_eq!(after["position"], main["position"], "the shared mesh is unchanged");
}

#[test]
fn warm_status_lists_attached_clients_and_session_script_returns_to_cold() {
    let mut a = Area::new(Some("1"));
    let p = a.project("attached");
    let mut m = McpClient::start(&a, &p);
    m.tool("model__create_brick", serde_json::json!({"x": 2.0, "y": 2.0, "z": 2.0}));
    let st = a.smesh(&p, false, &["warm", "status"]).1;
    assert!(st.contains("attached:") && st.contains("mcp (pid "), "{st}");
    // The agent hands back the script of the interactive session; it runs from cold to the same state.
    let r = m.tool("session_script", serde_json::json!({"verify": true}));
    let text = r["text"].as_str().expect("script text").to_owned();
    assert_eq!(r["view"], "path");
    let hash = a.smesh(&p, true, &["hash"]).1;
    drop(m);
    let _ = a.smesh(&p, false, &["warm", "stop"]);
    let fresh = a.project("attachedcold");
    std::fs::write(fresh.join("s.smesh"), &text).unwrap();
    let run = a.smesh(&fresh, false, &["run", fresh.join("s.smesh").to_str().unwrap()]);
    assert_eq!(run.0, 0, "{}", run.2);
    assert_eq!(a.smesh(&fresh, false, &["hash"]).1, hash, "the script reproduces the session state");
    // After the MCP client left nobody is attached.
    assert_eq!(a.smesh(&p, true, &["status"]).0, 0);
    let st = a.smesh(&p, false, &["warm", "status"]).1;
    assert!(st.contains("attached: none"), "{st}");
}

// ---------------------------------------------------------------- two writers on one mesh
//
// F14 item 3 and F15: the four hazards, with one real MCP process (the agent) and warm CLI calls
// (the user) on one project, each giving the ruled outcome.

use serde_json::{Value, json};

fn cli_json(a: &Area, p: &Path, args: &[&str]) -> Value {
    let mut v = vec!["--json"];
    v.extend_from_slice(args);
    let o = a.smesh(p, true, &v);
    assert_eq!(o.0, 0, "smesh {args:?}: {}\n{}", o.1, o.2);
    serde_json::from_str(o.1.trim()).unwrap_or_else(|e| panic!("{e}: {}", o.1))
}

fn cli_brick(a: &Area, p: &Path) -> String {
    let v = cli_json(a, p, &["apply", "model.create_brick", r#"{"x":1.0,"y":1.0,"z":1.0}"#]);
    v["delta"]["outputs"]["volume"][0].as_str().expect("volume").to_owned()
}

fn text_of(r: &Value) -> String {
    r["content"][0]["text"].as_str().unwrap_or_default().to_owned()
}

fn branches(a: &Area, p: &Path) -> (Value, Value) {
    let st = cli_json(a, p, &["status"]);
    (st["head"].clone(), st["branches"].clone())
}

/// (a) An id is reused after an undo: the agent's size does not land on the sphere.
#[test]
fn hazard_a_a_reused_id_is_a_conflict_saved_on_a_side_branch() {
    let mut a = Area::new(Some("1"));
    let p = a.project("hz-a");
    let mut m = McpClient::start(&a, &p);
    cli_brick(&a, &p);
    // The agent makes volume 2, the user takes it back and makes a sphere: volume 2 again.
    let r = m.call("model__create_brick", json!({"x": 1.0, "y": 1.0, "z": 1.0}));
    let v2 = r["structuredContent"]["delta"]["outputs"]["volume"][0].clone();
    assert_eq!(a.smesh(&p, true, &["undo"]).0, 0);
    let sphere = cli_json(&a, &p, &["apply", "model.create_sphere", r#"{"radius":1.0}"#]);
    assert_eq!(sphere["delta"]["outputs"]["volume"][0], v2, "the id is reused");
    let main_before = cli_json(&a, &p, &["status"])["position"].clone();
    // The agent sizes volume 2 as it remembers it.
    let r = m.call("mesh__size", json!({"targets": [v2], "size": 0.5}));
    assert_eq!(r["isError"], false, "{r}");
    let conflict = &r["structuredContent"]["session"]["conflict"];
    assert_eq!(conflict["branch"], "main.agent.1", "{r}");
    assert_eq!(conflict["shared"], "main");
    let reborn = &r["structuredContent"]["session"]["moved"]["reborn"];
    assert!(
        reborn.as_array().is_some_and(|a| a.iter().any(|g| g["kind"] == "TopoVolume")),
        "the reused id is reported as reborn: {reborn}"
    );
    let text = text_of(&r);
    assert!(text.starts_with("CONFLICT: "), "{text}");
    for want in ["main.agent.1", "main is untouched", "timeline_adopt", "timeline_delete", "timeline_checkout rev=main"] {
        assert!(text.contains(want), "{want} in {text}");
    }
    // The shared mesh did not move, and the user still stands on it.
    let st = cli_json(&a, &p, &["status"]);
    assert_eq!(st["position"], main_before, "main is untouched");
    assert_eq!(st["head"]["ref"], "main");
    assert!(st["branches"]["main.agent.1"].is_string(), "{st}");
    // The agent is on its branch; adopting is a ref move.
    let s = m.tool("session_status", json!({}));
    assert_eq!(s["head"]["ref"], "main.agent.1", "{s}");
    let r = m.call("timeline_checkout", json!({"rev": "main"}));
    assert_eq!(r["isError"], false, "{r}");
    let r = m.call("timeline_delete", json!({"name": "main.agent.1"}));
    assert_eq!(r["isError"], false, "{r}");
    assert!(cli_json(&a, &p, &["status"])["branches"]["main.agent.1"].is_null());
}

/// (b) One writer's fork does not move the other.
#[test]
fn hazard_b_a_fork_moves_only_the_writer_that_made_it() {
    let mut a = Area::new(Some("1"));
    let p = a.project("hz-b");
    let mut m = McpClient::start(&a, &p);
    cli_brick(&a, &p);
    let r = m.call("timeline_branch", json!({"name": "alt"}));
    assert_eq!(r["isError"], false, "{r}");
    // The user's next op lands on main, not on the agent's fork.
    cli_brick(&a, &p);
    let (head, br) = branches(&a, &p);
    assert_eq!(head["ref"], "main", "the user stays on main");
    assert_ne!(br["main"], br["alt"], "{br}");
    // The agent's next op lands on its fork; main does not move.
    let main_tip = br["main"].clone();
    let r = m.call("model__create_brick", json!({"x": 1.0, "y": 1.0, "z": 1.0}));
    assert_eq!(r["isError"], false, "{r}");
    let (head, br2) = branches(&a, &p);
    assert_eq!((head["ref"].as_str(), &br2["main"]), (Some("main"), &main_tip));
    assert_ne!(br2["alt"], br["alt"], "alt moved");
    assert_eq!(m.tool("session_status", json!({}))["head"]["ref"], "alt");
}

/// (c) Undo and redo follow the writer.
#[test]
fn hazard_c_undo_and_redo_are_the_writers_own() {
    let mut a = Area::new(Some("1"));
    let p = a.project("hz-c");
    let mut m = McpClient::start(&a, &p);
    cli_brick(&a, &p);
    // Different parameters: a node is its content, so a twin made by the user would share the owner.
    m.call("model__create_brick", json!({"x": 2.0, "y": 1.0, "z": 1.0}));
    // The agent takes back its own step; the user's new op does not clear the agent's redo.
    assert_eq!(m.call("timeline_undo", json!({}))["isError"], false);
    cli_brick(&a, &p);
    let r = m.call("timeline_redo", json!({}));
    assert_eq!(r["isError"], true, "someone built on top: {r}");
    assert_eq!(r["structuredContent"]["error"]["kind"], "redo-built-on");
    assert!(text_of(&r).starts_with("redo-built-on: "), "{}", text_of(&r));
    // The user takes back its own op: the agent's redo works again (its stack was kept).
    assert_eq!(a.smesh(&p, true, &["undo"]).0, 0);
    let r = m.call("timeline_redo", json!({}));
    assert_eq!(r["isError"], false, "the stack was kept: {r}");
    // The user builds on the agent's step: the agent cannot pull it out from under them.
    cli_brick(&a, &p);
    let r = m.call("timeline_undo", json!({}));
    assert_eq!(r["isError"], true, "{r}");
    assert_eq!(r["structuredContent"]["error"]["kind"], "undo-built-on");
    assert!(text_of(&r).contains("timeline_branch"), "{}", text_of(&r));
    // And the user's undo takes back the user's step (the tip), as before.
    assert_eq!(a.smesh(&p, true, &["undo"]).0, 0);
}

/// (d) A script that fails part-way leaves nothing on a shared mesh; a lone writer keeps today's behaviour.
#[test]
fn hazard_d_a_script_on_a_shared_mesh_is_all_or_nothing() {
    let mut a = Area::new(Some("1"));
    let p = a.project("hz-d");
    let bad = a.root.join("bad.smesh");
    std::fs::write(&bad, "let b = model.create_brick(x: 1.0, y: 1.0, z: 1.0)\nmodel.nothing_like_this()\n").unwrap();
    let nodes = |a: &Area, p: &Path| cli_json(a, p, &["status"])["nodes"].as_u64().unwrap();
    // Alone: the first statement stays (the cold oracle, `warm_and_cold_calls_agree...`).
    let o = a.smesh(&p, true, &["run", bad.to_str().unwrap()]);
    assert_eq!(o.0, 1, "{}", o.2);
    assert_eq!(nodes(&a, &p), 1, "a lone writer keeps the statements before the failure");
    // The agent alone, on a project the user has not touched in this server's life: today's
    // behaviour for it too. (Rewritten: it used to run after the user's own warm `run`, which now
    // registers the user as a writer, so the agent's script is atomic there.)
    let p2 = a.project("hz-d-agent");
    let mut m2 = McpClient::start(&a, &p2);
    let r = m2.call("run_script", json!({"text": "let b = model.create_brick(x: 1.0, y: 1.0, z: 1.0)\nmodel.nothing_like_this()\n"}));
    assert_eq!(r["isError"], true, "{r}");
    assert_eq!(nodes(&a, &p2), 1, "a lone agent keeps the statements before the failure");
    drop(m2);
    // Roles reversed: the user typed an op, then the agent's failing script leaves nothing.
    let p3 = a.project("hz-d-reverse");
    cli_brick(&a, &p3);
    let before = nodes(&a, &p3);
    let mut m3 = McpClient::start(&a, &p3);
    let _ = m3.call("session_status", json!({}));
    let r = m3.call("run_script", json!({"text": "let b = model.create_brick(x: 2.0, y: 1.0, z: 1.0)\nmodel.nothing_like_this()\n"}));
    assert_eq!(r["isError"], true, "{r}");
    assert_eq!(nodes(&a, &p3), before, "the agent's failed script left nothing where the user works");
    drop(m3);
    let mut m = McpClient::start(&a, &p);
    let _ = m.call("session_status", json!({}));
    // With the agent attached, the user's script is all or nothing.
    let o = a.smesh(&p, true, &["run", bad.to_str().unwrap()]);
    assert_eq!(o.0, 1, "{}", o.2);
    assert_eq!(nodes(&a, &p), 1, "the failed script left nothing");
    // And a script that works still lands.
    let good = a.root.join("good.smesh");
    std::fs::write(&good, "let b = model.create_brick(x: 1.0, y: 1.0, z: 1.0)\n").unwrap();
    assert_eq!(a.smesh(&p, true, &["run", good.to_str().unwrap()]).0, 0);
    assert_eq!(nodes(&a, &p), 2);
    drop(m);
}

/// An MCP client that restarts keeps its position: the next reply tells what happened in between.
#[test]
fn an_mcp_restart_keeps_the_position_it_was_told() {
    let mut a = Area::new(Some("1"));
    let p = a.project("hz-restart");
    let mut m = McpClient::start(&a, &p);
    let r = m.call("model__create_brick", json!({"x": 1.0, "y": 1.0, "z": 1.0}));
    assert!(r["structuredContent"]["session"]["moved"].is_null(), "a lone writer is told nothing: {r}");
    drop(m);
    cli_brick(&a, &p);
    cli_brick(&a, &p);
    // A new process of the same name asks the server for it, and finds its stored position.
    let mut m = McpClient::start(&a, &p);
    let r = m.call("session_status", json!({}));
    let moved = &r["structuredContent"]["session"]["moved"];
    assert_eq!(moved["steps"].as_array().map(Vec::len), Some(2), "{r}");
    assert!(text_of(&r).contains("2 steps by user"), "{}", text_of(&r));
    // It was told, so the next reply is quiet again.
    let r = m.call("session_status", json!({}));
    assert!(r["structuredContent"]["session"]["moved"].is_null(), "{r}");
    // The context is in a gitignored file by node hash, not in the project.
    let f = p.join(".cache/writers/agent.json");
    let ctx: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    assert!(ctx["seen"]["node"].is_string(), "{ctx}");
}

/// `--seen` on the command line: a command that uses what changed is saved on a side branch (exit 3).
#[test]
fn the_command_line_with_seen_gets_exit_3_and_a_side_branch() {
    let mut a = Area::new(Some("1"));
    let p = a.project("seen");
    let mut m = McpClient::start(&a, &p);
    cli_brick(&a, &p);
    let v2 = cli_brick(&a, &p);
    let seen = cli_json(&a, &p, &["status"])["position"].as_str().unwrap().to_owned();
    // The user takes it back, and the agent makes the same id again.
    assert_eq!(a.smesh(&p, true, &["undo"]).0, 0);
    let r = m.call("model__create_sphere", json!({"radius": 1.0}));
    assert_eq!(r["structuredContent"]["delta"]["outputs"]["volume"][0], v2.as_str());
    let o = a.smesh(&p, true, &["--seen", &seen, "apply", "mesh.size", &format!(r#"{{"targets":["{v2}"],"size":0.5}}"#)]);
    assert_eq!(o.0, 3, "ran on the mesh it saw, saved on a branch: {} {}", o.1, o.2);
    assert!(o.2.contains("conflict:") && o.2.contains("main.user.1") && o.2.contains("smesh adopt main.user.1 --into main"), "{}", o.2);
    // The command line is now on that branch; it can adopt or drop it.
    assert_eq!(branches(&a, &p).0["ref"], "main.user.1");
    let o = a.smesh(&p, true, &["checkout", "main"]);
    assert_eq!(o.0, 0, "{}", o.2);
    let o = a.smesh(&p, true, &["branch", "--delete", "main.user.1"]);
    assert_eq!(o.0, 0, "{}", o.2);
    assert!(branches(&a, &p).1["main.user.1"].is_null());
}

/// A refused command is never reported as applied: undo and redo with `--seen` after the agent
/// built on top of the user's step.
#[test]
fn a_refused_command_with_seen_is_not_called_applied() {
    let mut a = Area::new(Some("1"));
    let p = a.project("seen-refused");
    let mut m = McpClient::start(&a, &p);
    cli_brick(&a, &p);
    let seen = cli_json(&a, &p, &["status"])["position"].as_str().unwrap().to_owned();
    m.call("model__create_sphere", json!({"radius": 1.0}));
    for (cmd, code) in [("undo", "undo-built-on"), ("redo", "nothing-to-redo")] {
        let o = a.smesh(&p, true, &["--seen", &seen, cmd]);
        assert_eq!(o.0, 1, "{cmd}: {} {}", o.1, o.2);
        assert!(o.2.contains(code) && o.2.contains("the mesh changed since"), "{cmd}: {}", o.2);
        assert!(o.2.contains("was not applied") && !o.2.contains("changed; applied"), "{cmd}: {}", o.2);
    }
}

/// F15 item 5 leftovers: attached clients keep the server up, another identity does not retire a
/// shared server, and `session_stage` means the caller's directory.
#[test]
fn an_attached_client_keeps_the_server_up_and_another_identity_does_not_retire_it() {
    let mut a = Area::new(Some("1"));
    let p = a.project("attached-idle");
    let mut m = McpClient::start_with(&a, &p, &[("SMESH_WARM_IDLE_SECS", "2")]);
    m.tool("session_status", json!({}));
    let pid = a.server_pid(&p).expect("server up");
    std::thread::sleep(std::time::Duration::from_secs(5));
    assert_eq!(a.server_pid(&p), Some(pid), "the idle exit did not fire while a client is attached");
    // Another author is not served beside the others, and does not retire the server.
    let o = Command::new(env!("CARGO_BIN_EXE_smesh"))
        .args(["--author", "other", "--fixed-time", "2026-01-01T00:00:00Z", "-p"])
        .arg(&p)
        .args(["status"])
        .env("TMPDIR", &a.sock)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("attached") && err.contains("agent") && err.contains("nothing ran"), "{err}");
    assert_eq!(a.server_pid(&p), Some(pid), "the server was left up");
    // The agent is still served.
    assert_eq!(m.call("session_status", json!({}))["isError"], false);
    // After the client leaves, the idle clock runs and the server goes.
    drop(m);
    let mut gone = false;
    for _ in 0..80 {
        if a.server_pid(&p).is_none() {
            gone = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    assert!(gone, "the idle exit fired after the client left");
}

#[test]
fn session_stage_of_a_relative_path_is_the_callers_directory_on_the_warm_path() {
    let mut a = Area::new(Some("1"));
    let p = a.project("stage-rel");
    std::fs::write(a.root.join("part.step"), b"hello").unwrap();
    let mut m = McpClient::start(&a, &p);
    // The MCP process runs in the area, not in the project: the file is beside the caller.
    let r = m.call("session_stage", json!({"path": "part.step"}));
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(r["structuredContent"]["bytes"], 5);
}

/// Ruling F16 item 3: a typed `smesh undo` takes back the tip, also when the agent made it, says
/// whose step it was, and `smesh redo` puts it back.
#[test]
fn a_typed_undo_of_the_agents_step_says_so_and_redo_puts_it_back() {
    let mut a = Area::new(Some("1"));
    let p = a.project("undo-note");
    let mut m = McpClient::start(&a, &p);
    let v1 = cli_brick(&a, &p);
    let _ = m.call("session_status", json!({}));
    let before = cli_json(&a, &p, &["status"])["position"].clone();
    let r = m.call("mesh__size", json!({"targets": [v1], "size": 0.5}));
    assert_eq!(r["isError"], false, "{r}");
    let after = cli_json(&a, &p, &["status"])["position"].clone();
    let o = a.smesh(&p, true, &["undo"]);
    assert_eq!(o.0, 0, "{}", o.2);
    assert!(o.2.contains("note: this undid agent's mesh.size on Volume 1 (smesh redo puts it back)."), "{}", o.2);
    assert_eq!(cli_json(&a, &p, &["status"])["position"], before);
    let o = a.smesh(&p, true, &["redo"]);
    assert_eq!(o.0, 0, "{}", o.2);
    assert_eq!(cli_json(&a, &p, &["status"])["position"], after, "the redo the note names puts the step back");
    // The typed field is in the JSON result.
    let o = a.smesh(&p, true, &["--json", "undo"]);
    let v: Value = serde_json::from_str(o.1.trim()).unwrap();
    assert_eq!((v["undid"]["writer"].as_str(), v["undid"]["op"].as_str()), (Some("agent"), Some("mesh.size")), "{v}");
    // A step of one's own gives no note.
    cli_brick(&a, &p);
    let o = a.smesh(&p, true, &["undo"]);
    assert_eq!(o.0, 0, "{}", o.2);
    assert!(!o.2.contains("this undid"), "{}", o.2);
}

/// Ruling F16 item 3, other side: the agent is told, at its next call, that the user took its step back.
#[test]
fn the_agent_is_told_that_the_users_typed_undo_took_its_step_back() {
    let mut a = Area::new(Some("1"));
    let p = a.project("undo-told");
    let mut m = McpClient::start(&a, &p);
    cli_brick(&a, &p);
    let _ = m.call("session_status", json!({}));
    m.call("model__create_brick", json!({"x": 2.0, "y": 1.0, "z": 1.0}));
    assert_eq!(a.smesh(&p, true, &["undo"]).0, 0);
    let r = m.call("session_status", json!({}));
    let moved = &r["structuredContent"]["session"]["moved"];
    assert_eq!(moved["taken_back"][0]["op"], "model.create_brick", "{r}");
}

/// Ruling F16 item 3 of W6-8 (open item 3): a script rolled back because another writer works on
/// the mesh leads with one plain line, and the undone statements are not listed as events.
#[test]
fn a_rolled_back_script_says_so_first_in_the_cli_and_the_mcp_text() {
    let mut a = Area::new(Some("1"));
    let p = a.project("rolled-back");
    cli_brick(&a, &p);
    let note = "rolled back: another writer works on this mesh, so nothing of this script was kept.";
    let mut m = McpClient::start(&a, &p);
    let _ = m.call("session_status", json!({}));
    // The agent's failing script, with the user as the other writer.
    let r = m.call("run_script", json!({"text": "let b = model.create_brick(x: 2.0, y: 1.0, z: 1.0)\nmodel.nothing_like_this()\n"}));
    assert_eq!(r["isError"], true, "{r}");
    let text = text_of(&r);
    assert!(text.starts_with(note), "{text}");
    let data = &r["structuredContent"]["error"]["data"];
    assert_eq!(data["events"], json!([]), "{data}");
    assert_eq!(data["undone_events"].as_array().map(Vec::len), Some(1), "{data}");
    // The user's failing script, with the agent attached.
    let bad = a.root.join("bad2.smesh");
    std::fs::write(&bad, "let b = model.create_brick(x: 1.0, y: 1.0, z: 1.0)\nmodel.nothing_like_this()\n").unwrap();
    let o = a.smesh(&p, true, &["run", bad.to_str().unwrap()]);
    assert_eq!(o.0, 1, "{}", o.2);
    assert!(o.2.starts_with(note), "{}", o.2);
    // A lone writer's failing script has no such line.
    let p2 = a.project("rolled-back-lone");
    let o = a.smesh(&p2, true, &["run", bad.to_str().unwrap()]);
    assert_eq!(o.0, 1, "{}", o.2);
    assert!(!o.2.contains("rolled back"), "{}", o.2);
}

/// W6-8 open item 3 sibling: a socket path that does not fit in `sun_path` falls back to a short
/// one derived from the project (same rule for every client), instead of a private session.
#[test]
fn a_deep_temp_directory_and_a_deep_project_still_get_a_shared_warm_server() {
    let mut a = Area::new(Some("1"));
    // A temp directory and a project folder of more than 200 characters.
    let deep = |base: &Path| {
        let mut d = base.to_path_buf();
        for i in 0..5 {
            d = d.join(format!("a-rather-long-directory-name-number-{i}-{}", "x".repeat(10)));
        }
        std::fs::create_dir_all(&d).unwrap();
        d
    };
    a.sock = deep(&a.root.join("tmpdeep"));
    let base = deep(&a.root.join("projdeep"));
    assert!(a.sock.as_os_str().len() > 200 && base.as_os_str().len() > 200);
    let p = base.join("p");
    let o = a.smesh(&p, false, &["new", p.to_str().unwrap()]);
    assert_eq!(o.0, 0, "{}", o.2);
    a.projects.push(p.clone());
    // A warm command starts a server whose socket is not under the deep temp directory.
    let o = a.smesh(&p, true, &["apply", "model.create_brick", r#"{"x":1.0,"y":1.0,"z":1.0}"#]);
    assert_eq!(o.0, 0, "{}", o.2);
    assert!(!o.2.contains("no warm server"), "{}", o.2);
    let pid = a.server_pid(&p).expect("a warm server is running for the deep project");
    // A second client finds it (same rule), and sees the state: a cold open would not.
    let o = a.smesh(&p, true, &["--json", "status"]);
    let st: Value = serde_json::from_str(o.1.trim()).unwrap();
    assert_eq!(st["nodes"], 1, "{st}");
    assert_eq!(a.server_pid(&p), Some(pid), "the same server served both");
    // An MCP client attaches to the same server.
    let mut m = McpClient::start(&a, &p);
    assert_eq!(m.tool("session_status", json!({}))["nodes"], 1);
    drop(m);
}
