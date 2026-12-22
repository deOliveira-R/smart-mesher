//! F13: `smesh script` (the `path` and `journal` views of `session.script`), the project history
//! setting, and the property that an exported script run on a fresh project reproduces the
//! session.
#![allow(missing_docs)]

use std::io::Cursor;
use std::path::Path;

use serde_json::Value;
use sm_cli::{Io, connect_standard, run};
use sm_protocol::{Endpoint, Request, RpcError};

use crate::common::Scratch;

const AUTHOR: &str = "it";
const TIME: &str = "2026-12-01T00:00:00Z";

/// `smesh <args>` in-process on the standard server: (exit code, stdout, stderr).
fn smesh(args: &[&str]) -> (i32, String, String) {
    smesh_as(AUTHOR, TIME, args)
}

/// As [`smesh`] with another author and node time.
fn smesh_as(author: &str, time: &str, args: &[&str]) -> (i32, String, String) {
    let mut input = Cursor::new(Vec::new());
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = {
        let mut io = Io { stdin: &mut input, stdout: &mut out, stderr: &mut err };
        let argv: Vec<&str> =
            std::iter::once("smesh").chain(["--author", author, "--fixed-time", time]).chain(args.iter().copied()).collect();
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

/// The node files and the ref files of a project, by name: the timeline as git would see it.
fn timeline_files(p: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn walk(dir: &Path, rel: &str, out: &mut std::collections::BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = format!("{rel}/{}", e.file_name().to_string_lossy());
            if e.path().is_dir() {
                walk(&e.path(), &name, out);
            } else {
                out.insert(name, std::fs::read(e.path()).unwrap());
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    for sub in ["ops", "refs/heads"] {
        walk(&p.join("timeline").join(sub), sub, &mut out);
    }
    out
}

/// Both views replay to the session's state; the journal also to its nodes, refs and tip.
fn property(scratch: &Scratch, name: &str, script: &str) {
    let p = build(scratch, name, script, &[]);
    property_of(scratch, name, &p);
}

fn property_of(scratch: &Scratch, name: &str, p: &Path) {
    let p = p.to_path_buf();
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
    // Every node file (abandoned ones included) and every ref file is the same, byte for byte.
    assert_eq!(timeline_files(&r), timeline_files(&p), "{name}: the rebuilt timeline");
    // The rebuilt project's own process is the journal it was built from, and exporting twice
    // gives the same text.
    assert_eq!(export(&r, "journal"), full, "{name}: journal of the rebuilt project");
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
fn an_openmc_deck_project() {
    let sc = Scratch::new(&format!("f13-openmc-{}", std::process::id()));
    let geo = sc.join("geometry.xml");
    std::fs::write(
        &geo,
        "<?xml version=\"1.0\"?><geometry>\
         <cell id=\"1\" material=\"1\" region=\"1 -2 3 -4 5 -6\" universe=\"1\"/>\
         <cell id=\"2\" material=\"2\" region=\"7 -8 3 -4 5 -6\" universe=\"1\"/>\
         <surface id=\"1\" type=\"x-plane\" boundary=\"vacuum\" coeffs=\"0\"/><surface id=\"2\" type=\"x-plane\" coeffs=\"5\"/>\
         <surface id=\"7\" type=\"x-plane\" coeffs=\"5\"/><surface id=\"8\" type=\"x-plane\" boundary=\"vacuum\" coeffs=\"10\"/>\
         <surface id=\"3\" type=\"y-plane\" boundary=\"vacuum\" coeffs=\"0\"/><surface id=\"4\" type=\"y-plane\" boundary=\"vacuum\" coeffs=\"10\"/>\
         <surface id=\"5\" type=\"z-plane\" boundary=\"vacuum\" coeffs=\"0\"/><surface id=\"6\" type=\"z-plane\" boundary=\"vacuum\" coeffs=\"10\"/></geometry>",
    )
    .unwrap();
    let p = sc.join("openmc");
    ok(&["new", &s(&p)]);
    ok(&["-p", &s(&p), "import-openmc", &s(&geo)]);
    property_of(&sc, "openmc", &p);
    let v = json(&["-p", &s(&p), "script"]);
    assert_eq!(v["inputs"].as_array().unwrap().len(), 1, "the deck is a staged input: {v}");
}

#[test]
fn a_journal_does_not_depend_on_who_ran_it_or_when() {
    let sc = Scratch::new(&format!("f13-meta-{}", std::process::id()));
    let p = sc.join("mixed");
    ok(&["new", &s(&p)]);
    let run1 = sc.join("run1.smesh");
    std::fs::write(
        &run1,
        "let a = model.create_brick(x: 2.0, y: 2.0, z: 2.0)\nlet h0 = timeline.head().node\nmesh.size(targets: a.volume, size: 1.0)\n\
         timeline.branch(\"alt\", at: h0)\nmesh.size(targets: a.volume, size: 0.5)\n",
    )
    .unwrap();
    let run2 = sc.join("run2.smesh");
    std::fs::write(
        &run2,
        "timeline.checkout(\"main\")\nlet m = timeline.head().node\nmesh.scheme(targets: all volumes, scheme: \"map\")\n\
         timeline.checkout(node: m)\nmesh.size(targets: all volumes, size: 0.25)\n",
    )
    .unwrap();
    // Two runs by different people at different times; the second ends detached after an op.
    assert_eq!(smesh_as("ann", "2026-11-01T00:00:00Z", &["-p", &s(&p), "run", &s(&run1)]).0, 0);
    assert_eq!(smesh_as("bob", "2026-12-24T12:00:00Z", &["-p", &s(&p), "run", &s(&run2)]).0, 0);
    let st = json(&["-p", &s(&p), "status"]);
    assert!(st["head"].get("node").is_some(), "the session ends detached: {st}");

    let full = ok(&["-p", &s(&p), "script", "--view", "journal", "--verify"]);
    assert!(full.contains("distinct author/time pairs"), "{full}");
    assert!(!full.contains(&st["position"].as_str().unwrap().to_owned()), "no node hash in the script");
    let q = sc.join("mixed-replay");
    replay(&full, &p, &q);
    // Another author and time: node hashes differ, nothing else does.
    let (a, b) = (shape(&p), shape(&q));
    assert_eq!(a["state"], b["state"]);
    assert_eq!(a["nodes"], b["nodes"]);
    assert_eq!(
        a["branches"].as_object().unwrap().keys().collect::<Vec<_>>(),
        b["branches"].as_object().unwrap().keys().collect::<Vec<_>>()
    );
    assert_eq!(a["head"].get("node").is_some(), b["head"].get("node").is_some());
    for rev in ["main", "alt"] {
        assert_eq!(ok(&["-p", &s(&p), "hash", "--at", rev]), ok(&["-p", &s(&q), "hash", "--at", rev]), "{rev}");
    }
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

/// W6-14 SMALLS (2): the validity setting of the source project travels in the script's header and `smesh run` applies it to
/// the project it runs on, so `mesh.validate` in the replay judges by the criterion of the source (its report names `sound`);
/// a source under the default writes no line and the replay stays flat. The mesh has no warped quad, so this checks that the
/// criterion travels, not that the verdict differs.
#[test]
fn a_replay_judges_by_the_validity_of_the_source() {
    let sc = Scratch::new(&format!("w614-validity-{}", std::process::id()));
    let p = build(&sc, "v", MESHED, &[]);
    for (setting, criterion) in [("sound", Some("sound")), ("flat", None)] {
        ok(&["-p", &s(&p), "validity", setting]);
        let text = export(&p, "path");
        assert!(text.contains(&format!("// project setting: validity \"{setting}\"")), "{text}");
        let q = sc.join(format!("v-{setting}"));
        replay(&text, &p, &q);
        assert_eq!(json(&["-p", &s(&q), "validity"])["validity"], setting);
        let mine = json(&["-p", &s(&p), "validate"]);
        let theirs = json(&["-p", &s(&q), "validate"]);
        assert_eq!(theirs.get("criterion").and_then(Value::as_str), criterion, "{theirs}");
        assert_eq!(theirs["valid"], mine["valid"]);
        assert_eq!(theirs.get("information"), mine.get("information"));
        assert!(ok(&["-p", &s(&q), "validate"]).contains(&format!("criterion {}", criterion.unwrap_or("flat"))));
    }
}

/// The script `text` run by `smesh -p q run` (exit code, stderr).
fn run_on(text: &str, q: &Path, name: &str) -> (i32, String) {
    let f = q.parent().unwrap().join(format!("{name}.smesh"));
    std::fs::write(&f, text).unwrap();
    let (c, _, e) = smesh(&["-p", &s(q), "run", &s(&f)]);
    (c, e)
}

fn setting(q: &Path) -> String {
    json(&["-p", &s(q), "validity"])["validity"].as_str().unwrap().to_owned()
}

/// W6-15 REPLAY (1): a script exported from a flat project, run on an existing project set to `sound`, judges by `flat`
/// (the export names the default too); a sound export on a flat project judges by `sound`. A script with no header line
/// (by hand) leaves the project's setting as it is.
#[test]
fn a_replay_on_an_existing_project_takes_the_setting_of_its_source_in_both_directions() {
    let sc = Scratch::new(&format!("w615-replay-both-{}", std::process::id()));
    let p = build(&sc, "src", MESHED, &[]);
    let flat = export(&p, "path");
    ok(&["-p", &s(&p), "validity", "sound"]);
    let sound = export(&p, "path");
    for (name, text, onto, expect) in [("f2s", &flat, "sound", "flat"), ("s2f", &sound, "flat", "sound")] {
        let q = sc.join(name);
        ok(&["new", &s(&q)]);
        ok(&["-p", &s(&q), "validity", onto]);
        assert_eq!(run_on(text, &q, name).0, 0);
        assert_eq!(setting(&q), expect, "{name}");
        let v = json(&["-p", &s(&q), "validate"]);
        assert_eq!(v.get("criterion").and_then(Value::as_str), (expect == "sound").then_some("sound"), "{name}: {v}");
    }
    // No header line: the setting stays.
    let by_hand: String = flat.lines().filter(|l| !l.contains("project setting: validity")).map(|l| format!("{l}\n")).collect();
    let q = sc.join("hand");
    ok(&["new", &s(&q)]);
    ok(&["-p", &s(&q), "validity", "sound"]);
    assert_eq!(run_on(&by_hand, &q, "hand").0, 0);
    assert_eq!(setting(&q), "sound");
}

/// W6-15 REPLAY (2): a script that fails leaves the project's validity as it was: a syntax error, and a failure at the
/// second statement.
#[test]
fn a_failed_run_leaves_the_validity_of_the_project() {
    let sc = Scratch::new(&format!("w615-replay-fail-{}", std::process::id()));
    let head = "// project setting: validity \"sound\"\n";
    let bad = [
        ("syntax", format!("{head}let a = model.create_brick(\n")),
        ("second", format!("{head}let a = model.create_brick(10.0)\nmodel.no_such_op(x: 1)\n")),
    ];
    for (name, text) in &bad {
        let q = sc.join(name);
        ok(&["new", &s(&q)]);
        assert_eq!(setting(&q), "flat");
        let (c, e) = run_on(text, &q, name);
        assert_ne!(c, 0, "{name}: {e}");
        assert!(e.contains("note: the run failed; validity put back to flat\n"), "{name}: {e}");
        assert_eq!(setting(&q), "flat", "{name}");
        // And the other way: a sound project stays sound under a failing flat script.
        ok(&["-p", &s(&q), "validity", "sound"]);
        let (c, e) = run_on(&text.replace("\"sound\"", "\"flat\""), &q, name);
        assert_ne!(c, 0);
        assert!(e.contains("note: the run failed; validity put back to sound\n"), "{name}: {e}");
        assert_eq!(setting(&q), "sound", "{name}");
    }
}

/// W6-15 REPLAY (3): a project that `run` creates itself starts with the validity of the header; a failing run on a
/// project it would create leaves it flat.
#[test]
fn a_project_created_by_run_starts_with_the_validity_of_the_header() {
    let sc = Scratch::new(&format!("w615-replay-new-{}", std::process::id()));
    let p = build(&sc, "src", MESHED, &[]);
    ok(&["-p", &s(&p), "validity", "sound"]);
    let text = export(&p, "path");
    let q = sc.join("created");
    assert_eq!(run_on(&text, &q, "created").0, 0);
    assert_eq!(setting(&q), "sound");
    assert_eq!(json(&["-p", &s(&q), "validate"]).get("criterion").and_then(Value::as_str), Some("sound"));
    let r = sc.join("created-bad");
    let (c, e) = run_on("// project setting: validity \"sound\"\nlet a = model.create_brick(\n", &r, "created-bad");
    assert_ne!(c, 0);
    assert!(e.contains("note: the run failed; validity put back to flat\n"), "{e}");
    assert_eq!(setting(&r), "flat");
}

/// An endpoint for a restore that fails: it opens and saves nothing, and `script.run` leaves a `project.toml` that does
/// not parse and then fails, so `sm_engine::set_project_validity` cannot read the setting it is to put back.
struct BreaksTheProject(std::path::PathBuf);

impl Endpoint for BreaksTheProject {
    fn call(&mut self, req: Request) -> Result<Value, RpcError> {
        match req {
            Request::ScriptRun { .. } => {
                std::fs::write(self.0.join("project.toml"), "not = [toml").unwrap();
                Err(RpcError::application("broken", "the script failed"))
            }
            _ => Ok(serde_json::json!({})),
        }
    }
}

/// W6-16 SMALL (1): a restore that fails is said on stderr, with the setting it could not put back and why. It is made to
/// fail by [`BreaksTheProject`] (an unreadable `project.toml`, which does not depend on file permissions).
#[test]
fn a_restore_that_fails_is_reported() {
    let sc = Scratch::new(&format!("w616-restore-fail-{}", std::process::id()));
    let q = sc.join("q");
    ok(&["new", &s(&q)]);
    let f = sc.join("sound.smesh");
    std::fs::write(&f, "// project setting: validity \"sound\"\nlet a = 1\n").unwrap();
    let (project, script) = (s(&q), s(&f));
    let mut input = Cursor::new(Vec::new());
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = {
        let mut io = Io { stdin: &mut input, stdout: &mut out, stderr: &mut err };
        let broken = q.clone();
        run(["smesh", "-p", &project, "run", &script], &mut |_| Ok(Box::new(BreaksTheProject(broken.clone()))), &mut io)
    };
    let err = String::from_utf8(err).unwrap();
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("warning: the run failed and validity could not be put back to flat: "), "{err}");
    assert!(!err.contains("validity put back to"), "{err}");
    // The setting was switched for the run and stayed so: `project.toml` is what the endpoint left.
    assert_eq!(std::fs::read_to_string(q.join("project.toml")).unwrap(), "not = [toml");
}

/// W6-16 SMALL (2): a header that names an unknown value is said on stderr and changes nothing; a script with no header
/// line says nothing.
#[test]
fn an_unknown_validity_in_the_header_is_noted() {
    let sc = Scratch::new(&format!("w616-unknown-{}", std::process::id()));
    let q = sc.join("q");
    ok(&["new", &s(&q)]);
    ok(&["-p", &s(&q), "validity", "sound"]);
    for (name, value) in [("bogus", "bogus"), ("capital", "Sound")] {
        let (c, e) = run_on(&format!("// project setting: validity \"{value}\"\n"), &q, name);
        assert_eq!(c, 0, "{e}");
        let note = format!("note: the script's header names validity \"{value}\", which is not flat or sound");
        assert!(e.contains(&note), "{e}");
        assert_eq!(setting(&q), "sound", "{name}");
    }
    let (c, e) = run_on("let a = 1\n", &q, "none");
    assert_eq!(c, 0, "{e}");
    assert!(!e.contains("validity"), "{e}");
}
