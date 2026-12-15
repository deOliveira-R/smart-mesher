//! F13: `smesh script` (the `path` and `journal` views of `session.script`), the project history
//! setting, and the property that an exported script run on a fresh project reproduces the
//! session.
#![allow(missing_docs)]

use std::io::Cursor;
use std::path::Path;

use serde_json::Value;
use sm_cli::{Io, connect_standard, run};

use crate::common::Scratch;

const AUTHOR: &str = "it";
const TIME: &str = "2026-12-01T00:00:00Z";

/// `smesh <args>` in-process on the standard server: (exit code, stdout, stderr).
fn smesh(args: &[&str]) -> (i32, String, String) {
    let mut input = Cursor::new(Vec::new());
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = {
        let mut io = Io { stdin: &mut input, stdout: &mut out, stderr: &mut err };
        let argv: Vec<&str> =
            std::iter::once("smesh").chain(["--author", AUTHOR, "--fixed-time", TIME]).chain(args.iter().copied()).collect();
        run(argv, &mut |s| connect_standard(s), &mut io)
    };
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

fn ok(args: &[&str]) -> String {
    let (c, o, e) = smesh(args);
    assert_eq!(c, 0, "smesh {args:?}\nstdout: {o}\nstderr: {e}");
    o
}

fn json(args: &[&str]) -> Value {
    let mut a = args.to_vec();
    a.push("--json");
    serde_json::from_str(ok(&a).trim()).unwrap_or_else(|e| panic!("{args:?}: {e}"))
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// What two sessions must share: head, position, state, node count and branches.
fn shape(project: &Path) -> Value {
    let mut v = json(&["-p", &s(project), "status"]);
    for k in ["dirty", "redo", "project"] {
        v.as_object_mut().unwrap().remove(k);
    }
    v
}

/// The exported script of `project` in `view`.
fn export(project: &Path, view: &str) -> String {
    ok(&["-p", &s(project), "script", "--view", view, "--verify"])
}

/// Run `text` on a fresh project `q` (inputs copied across as the script's header asks).
fn replay(text: &str, from: &Path, q: &Path) {
    ok(&["new", &s(q)]);
    if from.join("inputs").is_dir() {
        std::fs::create_dir_all(q.join("inputs")).unwrap();
        for e in std::fs::read_dir(from.join("inputs")).unwrap().flatten() {
            std::fs::copy(e.path(), q.join("inputs").join(e.file_name())).unwrap();
        }
    }
    let f = q.parent().unwrap().join(format!("{}.smesh", q.file_name().unwrap().to_string_lossy()));
    std::fs::write(&f, text).unwrap();
    ok(&["-p", &s(q), "run", &s(&f)]);
}

const MODEL: &str = "let a = model.create_brick(x: 2.0, y: 2.0, z: 2.0, center: [1.0, 1.0, 1.0])\n\
let b = model.create_brick(x: 2.0, y: 2.0, z: 2.0, center: [3.0, 1.0, 1.0])\n\
batch {\n  model.imprint(bodies: a.body | b.body)\n  model.merge(entities: a.body | b.body)\n}\n\
batch {\n  fem.block_add(block: 1, volumes: a.volume, name: \"fuel\")\n  fem.block_add(block: 2, volumes: b.volume, name: \"water\")\n}\n";

const MESHED: &str = "let b = model.create_brick(10.0)\n\
mesh.size(targets: b.volume, size: 2.0)\n\
mesh.scheme(targets: b.volume, scheme: \"map\")\n\
mesh.run(targets: b.volume)\n\
fem.block_add(block: 1, volumes: b.volume)\n\
fem.block_element_type(block: 1, element_type: \"HEX8\")\n";

/// Undo, redo, an abandoned node, a fork and a checkout back.
const EVENTFUL: &str = "let a = model.create_brick(x: 2.0, y: 2.0, z: 2.0)\n\
let b = model.create_brick(x: 1.0, y: 1.0, z: 1.0, center: [5.0, 0.0, 0.0])\n\
timeline.undo()\n\
timeline.redo()\n\
timeline.undo()\n\
mesh.size(targets: a.volume, size: 1.0)\n\
timeline.branch(\"alt\")\n\
mesh.size(targets: a.volume, size: 0.5)\n\
timeline.checkout(\"main\")\n\
mesh.scheme(targets: a.volume, scheme: \"map\")\n";

fn build(scratch: &Scratch, name: &str, script: &str, extra: &[&str]) -> std::path::PathBuf {
    let p = scratch.join(name);
    let f = scratch.join(format!("{name}-src.smesh"));
    std::fs::write(&f, script).unwrap();
    let ps = s(&p);
    let mut a = vec!["new", ps.as_str()];
    a.extend(extra);
    ok(&a);
    ok(&["-p", &s(&p), "run", &s(&f)]);
    p
}

/// Both views replay to the session's state; the journal also to its nodes, refs and tip.
fn property(scratch: &Scratch, name: &str, script: &str) {
    let p = build(scratch, name, script, &[]);
    let want = shape(&p);

    let lean = export(&p, "path");
    let q = scratch.join(format!("{name}-path"));
    replay(&lean, &p, &q);
    let st = |v: &Value| v["state"].clone();
    assert_eq!(st(&shape(&q)), st(&want), "{name}: the path view reproduces the state\n{lean}");
    assert_eq!(ok(&["-p", &s(&q), "hash"]), ok(&["-p", &s(&p), "hash"]));

    let full = export(&p, "journal");
    let r = scratch.join(format!("{name}-journal"));
    replay(&full, &p, &r);
    assert_eq!(shape(&r), want, "{name}: the journal reproduces nodes, refs and tip\n{full}");
    assert_eq!(
        ok(&["-p", &s(&r), "log", "-n", "1000"]),
        ok(&["-p", &s(&p), "log", "-n", "1000"]),
        "{name}: the same node hashes in the same order"
    );

    // Journal to path: the lean script of a project rebuilt from a journal is the lean script
    // of the source.
    assert_eq!(export(&r, "path"), lean, "{name}: path view of the rebuilt project");
    // The journal of the rebuilt project is the journal it was built from (its process is the
    // script's steps), and exporting is deterministic.
    assert_eq!(export(&p, "journal"), full);
}

#[test]
fn model_only_project() {
    let sc = Scratch::new(&format!("f13-model-{}", std::process::id()));
    property(&sc, "model", MODEL);
}

#[test]
fn meshed_project() {
    let sc = Scratch::new(&format!("f13-meshed-{}", std::process::id()));
    property(&sc, "meshed", MESHED);
}

#[test]
fn a_tip_reached_after_undos_and_an_abandoned_branch() {
    let sc = Scratch::new(&format!("f13-eventful-{}", std::process::id()));
    property(&sc, "eventful", EVENTFUL);
    let p = sc.join("eventful");
    let lean = export(&p, "path");
    assert!(!lean.contains("timeline.undo") && !lean.contains("timeline.redo"), "{lean}");
    // brick a, size 1.0, scheme: the abandoned brick b and the alt branch are not on the path.
    assert_eq!(lean.matches("model.create_brick").count(), 1, "{lean}");
    let alt = ok(&["-p", &s(&p), "script", "--branch", "alt"]);
    assert!(alt.contains("size: 0.5") && alt.contains("timeline.branch(\"alt\")"), "{alt}");
    let journal = export(&p, "journal");
    for st in ["timeline.undo()", "timeline.redo()", "timeline.branch(\"alt\")", "timeline.checkout(\"main\")"] {
        assert!(journal.contains(st), "{st}\n{journal}");
    }
    assert_eq!(journal.matches("model.create_brick").count(), 2, "{journal}");
}

#[test]
fn staged_inputs_are_checked_by_path_and_hash() {
    let sc = Scratch::new(&format!("f13-inputs-{}", std::process::id()));
    let step = sc.join("part.step");
    std::fs::write(&step, sm_testkit::step::W3A_PART.bytes).unwrap();
    let sha = sm_testkit::step::W3A_PART.sha256;
    let script = format!("let st = session.stage(\"{}\")\nlet p = model.import_step(source: {{sha256: st.sha256}})\n", step.display());
    property(&sc, "inputs", &script);
    let p = sc.join("inputs");

    let lean = export(&p, "path");
    let rel = format!("inputs/{sha}.stp");
    assert!(lean.contains(&format!("// requires input sha256:{sha} at {rel}")), "{lean}");
    assert!(lean.contains(&format!("let input0 = session.stage(\"{rel}\")")), "{lean}");
    assert!(lean.contains(&format!("assert input0.sha256 == \"{sha}\"")), "{lean}");
    let v = json(&["-p", &s(&p), "script"]);
    assert_eq!(v["inputs"][0]["sha256"], sha);
    assert_eq!(v["inputs"][0]["path"], rel);

    // A missing input is a typed error before any op; the project stays empty.
    let missing = sc.join("missing");
    ok(&["new", &s(&missing)]);
    let f = sc.join("lean.smesh");
    std::fs::write(&f, &lean).unwrap();
    let (c, o, _) = smesh(&["-p", &s(&missing), "run", &s(&f), "--json"]);
    assert_eq!(c, 1, "{o}");
    assert_eq!(json(&["-p", &s(&missing), "status"])["nodes"], 0);

    // A changed input is not a different result either: the hash check stops the script.
    let changed = sc.join("changed");
    ok(&["new", &s(&changed)]);
    std::fs::create_dir_all(changed.join("inputs")).unwrap();
    std::fs::write(changed.join(&rel), b"not the part").unwrap();
    let (c, o, _) = smesh(&["-p", &s(&changed), "run", &s(&f), "--json"]);
    assert_eq!(c, 1, "{o}");
    assert!(o.contains("assert"), "{o}");
    assert_eq!(json(&["-p", &s(&changed), "status"])["nodes"], 0);
}

#[test]
fn history_process_keeps_the_journal_in_the_project() {
    let sc = Scratch::new(&format!("f13-process-{}", std::process::id()));
    let p = build(&sc, "proc", EVENTFUL, &["--history", "process"]);
    assert_eq!(ok(&["-p", &s(&p), "history"]).trim(), "history: process");
    assert!(std::fs::read_to_string(p.join("project.toml")).unwrap().contains("history = \"process\""));
    let n = std::fs::read_dir(p.join("timeline/journal")).unwrap().count();
    assert!(n > 10, "{n} journal files");
    // The journal comes from the durable log, not the cache.
    assert_eq!(json(&["-p", &s(&p), "script", "--view", "journal"])["source"], "durable");

    // Switching is recorded; back on path nothing is added.
    assert_eq!(ok(&["-p", &s(&p), "history", "path"]).trim(), "history: path (was process)");
    let after_switch = std::fs::read_dir(p.join("timeline/journal")).unwrap().count();
    assert_eq!(after_switch, n + 1);
    // Under `path` new steps are not journaled, and the cache log still serves the journal view.
    let more = sc.join("more.smesh");
    std::fs::write(&more, "let c = model.create_brick(3.0)\n").unwrap();
    ok(&["-p", &s(&p), "run", &s(&more)]);
    assert_eq!(std::fs::read_dir(p.join("timeline/journal")).unwrap().count(), n + 1);
    // Switching back to `process` fills the gap from the cache log: the journal view is whole.
    ok(&["-p", &s(&p), "history", "process"]);
    let full = export(&p, "journal");
    assert!(full.matches("model.create_brick").count() >= 3, "{full}");
    let r = sc.join("proc-again");
    replay(&full, &p, &r);
    assert_eq!(shape(&r), shape(&p));
}

#[test]
fn a_path_project_without_a_log_says_the_process_was_not_recorded() {
    let sc = Scratch::new(&format!("f13-notrec-{}", std::process::id()));
    let p = build(&sc, "lean", EVENTFUL, &[]);
    assert_eq!(ok(&["-p", &s(&p), "history"]).trim(), "history: path");
    assert!(!p.join("timeline/journal").exists());
    // The cache log of this checkout serves the journal view.
    assert!(export(&p, "journal").contains("timeline.undo()"));
    // A fresh checkout (no `.cache/`) has no process to return.
    std::fs::remove_dir_all(p.join(".cache")).unwrap();
    let (c, o, _) = smesh(&["-p", &s(&p), "script", "--view", "journal", "--json"]);
    assert_eq!(c, 1);
    let v: Value = serde_json::from_str(o.trim()).unwrap();
    assert_eq!(v["error"]["kind"], "process-not-recorded", "{o}");
    assert!(v["error"]["message"].as_str().unwrap().contains("not recorded"));
    // The lean view does not need it.
    assert!(export(&p, "path").contains("model.create_brick"));
    // `history process` later fills in from the log, when there is one: here there is none, and
    // the journal then says so rather than returning a partial process.
    ok(&["-p", &s(&p), "history", "process"]);
    let (c, o, _) = smesh(&["-p", &s(&p), "script", "--view", "journal", "--json"]);
    assert_eq!(c, 1, "{o}");
}

#[test]
fn script_help_and_unknown_branch() {
    let sc = Scratch::new(&format!("f13-misc-{}", std::process::id()));
    let p = build(&sc, "m", MODEL, &[]);
    let (c, o, _) = smesh(&["-p", &s(&p), "script", "--branch", "nope", "--json"]);
    assert_eq!(c, 1);
    assert_eq!(serde_json::from_str::<Value>(o.trim()).unwrap()["error"]["kind"], "unknown-ref");
    let out = sc.join("out.smesh");
    ok(&["-p", &s(&p), "script", "-o", &s(&out)]);
    assert!(std::fs::read_to_string(out).unwrap().contains("model.create_brick"));
}
