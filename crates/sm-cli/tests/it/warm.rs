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
        let mut child = Command::new(env!("CARGO_BIN_EXE_smesh"))
            .args(["--fixed-time", "2026-01-01T00:00:00Z", "--author", "t", "-p"])
            .arg(p)
            .arg("mcp")
            .current_dir(&a.root)
            .env("TMPDIR", &a.sock)
            .env("SMESH_WARM_IDLE_SECS", "120")
            .env("RAYON_NUM_THREADS", "1")
            .env_remove("SMESH_WARM")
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
fn a_conflicting_write_gets_the_ops_own_error_and_the_stamp() {
    let mut a = Area::new(Some("1"));
    let p = a.project("conflict");
    let mut m = McpClient::start(&a, &p);
    let r = m.tool("model__create_brick", serde_json::json!({"x": 1.0, "y": 1.0, "z": 1.0}));
    let vol = r["delta"]["outputs"]["volume"].clone();
    assert!(!vol.is_null(), "{r}");
    // Another client undoes the brick: the entity the MCP client holds is gone.
    assert_eq!(a.smesh(&p, true, &["undo"]).0, 0);
    let e = m.tool("mesh__size", serde_json::json!({"targets": vol, "size": 0.5}));
    assert!(e["error"].is_object(), "the loser gets the op's error against the current state: {e}");
    assert!(e["error"]["data"]["session"]["state"].is_string(), "and the stamp, so it can tell the state moved: {e}");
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
