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
        out.trim().strip_prefix("warm server running, pid ").and_then(|p| p.parse().ok())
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
    // `serve`-like commands open the project themselves: the live server steps aside.
    let _ = a.smesh(&p, true, &["status"]);
    let o = a.smesh(&p, false, &["serve", "--stdio"]);
    assert_eq!(o.0, 0, "{}", o.2);
    assert!(a.server_pid(&p).is_none(), "a cold open retired the server");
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
