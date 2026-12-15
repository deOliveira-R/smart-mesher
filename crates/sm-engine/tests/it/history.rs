//! The history setting (`history = "path" | "process"`), the durable journal and script export
//! (ruling F13).

use crate::common;

use std::fs;
use std::path::Path;

use common::*;
use sm_engine::{
    EngineError, History, ProcessSource, ProjectConfig, ScriptCheck, ScriptOptions, ScriptView, Workspace, project_history,
    set_project_history,
};
use sm_op_api::Rev;

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if src.is_dir() { copy_dir(&src, &dst) } else { fs::copy(&src, &dst).map(drop).unwrap() }
    }
}

fn fixture(dir: &TempDir) -> std::path::PathBuf {
    let p = dir.project("old");
    copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/pre_f13_project"), &p);
    p
}

fn journal_files(p: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(p.join("timeline/journal"))
        .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn process_cfg(name: &str) -> ProjectConfig {
    let mut c = ProjectConfig::new(name);
    c.history = History::Process;
    c
}

/// A session with undo, redo, a fork, a checkout and an abandoned branch.
fn eventful(ws: &mut Workspace) {
    let id = create(ws, "a", 1);
    add(ws, id, 2);
    add(ws, id, 3);
    ws.undo().unwrap();
    ws.redo().unwrap();
    ws.undo().unwrap();
    ws.fork("alt", None).unwrap();
    add(ws, id, 10);
    ws.checkout(Rev::Ref("main".into())).unwrap();
    add(ws, id, 5);
    let first = ws.log(None, 10).unwrap()[1].node;
    ws.checkout(Rev::Node(first)).unwrap();
}

fn view(v: ScriptView) -> ScriptOptions {
    ScriptOptions { view: v, verify: true, ..ScriptOptions::default() }
}

#[test]
fn a_project_from_before_the_setting_opens_unchanged() {
    let dir = TempDir::new("old");
    let p = fixture(&dir);
    let before = tree(&p, false);
    let toml = before["project.toml"].clone();
    {
        let (b, _) = builder();
        let ws = b.open(&p).unwrap();
        assert_eq!(ws.history(), History::Path);
        let _ = ws.status();
        ws.close().unwrap();
    }
    // Open and status wrote nothing new next to the project's own files.
    for (rel, bytes) in &before {
        assert_eq!(&fs::read(p.join(rel)).unwrap(), bytes, "{rel}");
    }
    let after_open = tree(&p, true);
    assert_eq!(after_open.keys().collect::<Vec<_>>(), before.keys().collect::<Vec<_>>());
    // An op adds its node and moves its ref; nothing else changes and nothing is journaled.
    {
        let (b, _) = builder();
        let mut ws = b.open(&p).unwrap();
        assert!(ws.query("counter.total", &serde_json::json!({})).unwrap()["total"].as_i64().is_some());
        ws.undo().unwrap();
        ws.close().unwrap();
    }
    let after = tree(&p, true);
    assert_eq!(after["project.toml"], toml);
    assert!(!p.join("timeline/journal").exists());
    assert!(after.keys().all(|k| !k.contains("journal")));
    for (rel, bytes) in &before {
        if rel != "timeline/refs/heads/main" {
            assert_eq!(&after[rel], bytes, "{rel}");
        }
    }
}

#[test]
fn process_projects_write_one_small_file_per_step_and_it_is_deterministic() {
    let run = |tag: &str| {
        let dir = TempDir::new(tag);
        let p = dir.project("p");
        let (b, _) = builder();
        let mut ws = b.create(&p, process_cfg("proc")).unwrap();
        eventful(&mut ws);
        ws.close().unwrap();
        let files = journal_files(&p);
        let text = fs::read_to_string(p.join("timeline/journal").join(&files[0])).unwrap();
        (files, text, tree_hash(&p), fs::read_to_string(p.join("project.toml")).unwrap())
    };
    let (files, first, hash, toml) = run("p1");
    assert!(toml.contains("history = \"process\""), "{toml}");
    // create, add, add, undo, redo, undo, branch + checkout (a fork), add (alt), checkout,
    // add, checkout
    assert_eq!(files.len(), 12, "{files:?}");
    assert!(files[0].starts_with("0000000001-") && files[0].ends_with(".toml"));
    assert_eq!(first, "seq = 1\naction = \"apply\"\nref = \"main\"\nto = \"".to_owned() + &first[first.find("to = \"").unwrap() + 6..]);
    assert!(!first.contains("time") && !first.contains("author"), "no clock in the journal: {first}");
    let (files2, _, hash2, _) = run("p2");
    assert_eq!(files, files2);
    assert_eq!(hash, hash2, "same session, same bytes");
}

#[test]
fn path_projects_write_no_journal_but_the_cache_log_serves_the_journal_view() {
    let dir = TempDir::new("path");
    let p = dir.project("p");
    let (b, _) = builder();
    let mut ws = b.create(&p, ProjectConfig::new("lean")).unwrap();
    eventful(&mut ws);
    assert!(!p.join("timeline/journal").exists());
    let j = ws.export_script(&view(ScriptView::Journal)).unwrap();
    assert_eq!(j.source, Some(ProcessSource::Cache));
    assert_eq!(j.verified, Some(true), "{}", j.text);
    assert!(j.complete);
    for stmt in ["timeline.undo()", "timeline.redo()", "timeline.checkout(\"main\")", "timeline.branch(\"alt\")"] {
        assert!(j.text.contains(stmt), "{stmt} in\n{}", j.text);
    }
    assert!(j.text.contains("timeline.checkout(node: \""));
    ws.close().unwrap();
    // After a restart the cache log still covers the process.
    let (b, _) = builder();
    let ws = b.open(&p).unwrap();
    let j2 = ws.export_script(&view(ScriptView::Journal)).unwrap();
    assert_eq!(j2.text, j.text);
}

#[test]
fn a_path_project_without_its_cache_log_says_the_process_was_not_recorded() {
    let dir = TempDir::new("nocache");
    let p = dir.project("p");
    {
        let (b, _) = builder();
        let mut ws = b.create(&p, ProjectConfig::new("lean")).unwrap();
        eventful(&mut ws);
        ws.close().unwrap();
    }
    fs::remove_file(p.join(".cache/reflog.jsonl")).unwrap();
    let (b, _) = builder();
    let ws = b.open(&p).unwrap();
    let e = ws.export_script(&view(ScriptView::Journal)).unwrap_err();
    assert!(matches!(e, EngineError::ProcessNotRecorded(_)), "{e}");
    assert_eq!(e.code(), "process-not-recorded");
    assert!(e.to_string().contains("not recorded"));
    // The lean view does not need the process.
    assert!(ws.export_script(&view(ScriptView::Path)).is_ok());
    // A cache log trimmed below the process is not mistaken for a complete one either.
    let dir2 = TempDir::new("trim");
    let p2 = dir2.project("p");
    let (b, _) = builder();
    let mut ws = b.reflog_limit(3).create(&p2, ProjectConfig::new("lean")).unwrap();
    eventful(&mut ws);
    ws.close().unwrap();
    let (b, _) = builder();
    let ws = b.reflog_limit(3).open(&p2).unwrap();
    assert_eq!(ws.export_script(&view(ScriptView::Journal)).unwrap_err().code(), "process-not-recorded");
}

#[test]
fn a_process_project_serves_the_journal_from_the_durable_log_in_a_fresh_clone() {
    let dir = TempDir::new("clone");
    let p = dir.project("p");
    let (b, _) = builder();
    let mut ws = b.create(&p, process_cfg("proc")).unwrap();
    eventful(&mut ws);
    ws.checkout(Rev::Ref("main".into())).unwrap();
    let live = ws.export_script(&view(ScriptView::Journal)).unwrap();
    assert_eq!(live.source, Some(ProcessSource::Durable));
    ws.close().unwrap();
    // A clone carries `project.toml` and `timeline/`, not `.cache/`.
    let q = dir.project("clone");
    fs::create_dir_all(&q).unwrap();
    fs::copy(p.join("project.toml"), q.join("project.toml")).unwrap();
    copy_dir(&p.join("timeline"), &q.join("timeline"));
    let (b, _) = builder();
    let ws = b.open(&q).unwrap();
    let j = ws.export_script(&view(ScriptView::Journal)).unwrap();
    assert_eq!(j.verified, Some(true), "{}", j.text);
    assert_eq!(j.text, live.text, "the clone returns the same journal as the session that made it");
}

#[test]
fn a_clone_that_stands_elsewhere_than_the_process_ended_is_reported() {
    let dir = TempDir::new("clone2");
    let p = dir.project("p");
    let (b, _) = builder();
    let mut ws = b.create(&p, process_cfg("proc")).unwrap();
    eventful(&mut ws); // ends detached
    ws.close().unwrap();
    let q = dir.project("clone");
    fs::create_dir_all(&q).unwrap();
    fs::copy(p.join("project.toml"), q.join("project.toml")).unwrap();
    copy_dir(&p.join("timeline"), &q.join("timeline"));
    let (b, _) = builder();
    let ws = b.open(&q).unwrap();
    let e = ws.export_script(&view(ScriptView::Journal)).unwrap_err();
    assert_eq!(e.code(), "journal-incomplete", "{e}");
}

#[test]
fn switching_the_setting_is_recorded_and_backfills_from_the_cache_log() {
    let dir = TempDir::new("switch");
    let p = dir.project("p");
    let (b, _) = builder();
    let mut ws = b.create(&p, ProjectConfig::new("lean")).unwrap();
    eventful(&mut ws);
    ws.checkout(Rev::Ref("main".into())).unwrap();
    assert!(journal_files(&p).is_empty());
    ws.set_history(History::Process).unwrap();
    assert_eq!(ws.history(), History::Process);
    // 13 steps (the checkout above included) plus the switch.
    let n = journal_files(&p).len();
    assert_eq!(n, 14, "{:?}", journal_files(&p));
    let last = fs::read_to_string(p.join("timeline/journal").join(journal_files(&p).last().unwrap())).unwrap();
    assert!(last.contains("action = \"history\"") && last.contains("value = \"process\""), "{last}");
    let j = ws.export_script(&view(ScriptView::Journal)).unwrap();
    assert_eq!(j.source, Some(ProcessSource::Durable));
    assert_eq!(j.verified, Some(true));
    assert!(j.text.contains("// history switched to process"));
    // New steps are journaled; switching back records the switch and stops.
    ws.undo().unwrap();
    assert_eq!(journal_files(&p).len(), n + 1);
    ws.set_history(History::Path).unwrap();
    assert_eq!(journal_files(&p).len(), n + 2);
    ws.redo().unwrap();
    assert_eq!(journal_files(&p).len(), n + 2, "nothing is written under path");
    assert_eq!(project_history(&p).unwrap(), History::Path);
    ws.close().unwrap();
    // Back on process later: the stretch spent on `path` is filled in from the cache log.
    set_project_history(&p, History::Process).unwrap();
    assert_eq!(project_history(&p).unwrap(), History::Process);
    let (b, _) = builder();
    let ws = b.open(&p).unwrap();
    let j = ws.export_script(&view(ScriptView::Journal)).unwrap();
    assert_eq!(j.verified, Some(true), "{}", j.text);
    assert!(j.text.matches("timeline.redo()").count() >= 2, "{}", j.text);
}

#[test]
fn the_offline_switch_needs_the_lock_and_a_project() {
    let dir = TempDir::new("offline");
    let p = dir.project("p");
    let (b, _) = builder();
    let ws = b.create(&p, ProjectConfig::new("lean")).unwrap();
    assert_eq!(set_project_history(&p, History::Process).unwrap_err().code(), "locked");
    ws.close().unwrap();
    assert_eq!(set_project_history(dir.project("nope"), History::Process).unwrap_err().code(), "not-a-project");
    assert_eq!(set_project_history(&p, History::Path).unwrap(), History::Path, "no change, no entry");
    assert!(journal_files(&p).is_empty());
}

#[test]
fn the_path_view_is_the_lean_chain_and_checks_its_branch() {
    let dir = TempDir::new("pathview");
    let p = dir.project("p");
    let (b, _) = builder();
    let mut ws = b.create(&p, ProjectConfig::new("lean")).unwrap();
    eventful(&mut ws);
    let lean = ws.export_script(&view(ScriptView::Path)).unwrap();
    assert_eq!(lean.verified, Some(true), "{}", lean.text);
    assert!(!lean.text.contains("timeline.undo"), "{}", lean.text);
    let alt = ws.export_script(&ScriptOptions { branch: Some("alt".into()), verify: true, ..ScriptOptions::default() }).unwrap();
    assert_eq!(alt.verified, Some(true), "{}", alt.text);
    assert_eq!(alt.nodes, 3);
    assert!(alt.text.contains("timeline.branch(\"alt\")"));
    let none = ws.export_script(&ScriptOptions { check: ScriptCheck::None, ..ScriptOptions::default() }).unwrap();
    assert!(!none.text.contains("assert"));
    let e = ws.export_script(&ScriptOptions { branch: Some("nope".into()), ..ScriptOptions::default() }).unwrap_err();
    assert_eq!(e.code(), "unknown-ref");
    // Same session, same text.
    assert_eq!(lean.text, ws.export_script(&view(ScriptView::Path)).unwrap().text);
}

#[test]
fn a_reset_is_written_as_a_comment_and_the_export_says_it_is_incomplete() {
    let dir = TempDir::new("reset");
    let p = dir.project("p");
    let (b, _) = builder();
    let mut ws = b.create(&p, ProjectConfig::new("lean")).unwrap();
    let id = create(&mut ws, "a", 1);
    let first = ws.status().position.unwrap();
    add(&mut ws, id, 2);
    ws.reset_branch("main", first).unwrap();
    let j = ws.export_script(&ScriptOptions { view: ScriptView::Journal, ..ScriptOptions::default() }).unwrap();
    assert!(!j.complete);
    assert!(j.text.contains("// NOT REPRODUCED") && j.text.contains("reset main"), "{}", j.text);
    assert_eq!(j.notes.len(), 1);
}

#[test]
fn an_empty_session_exports_an_empty_script() {
    let (b, _) = builder();
    let ws = b.memory().unwrap();
    for v in [ScriptView::Path, ScriptView::Journal] {
        let s = ws.export_script(&view(v)).unwrap();
        assert_eq!((s.nodes, s.statements), (0, 0));
        assert_eq!(s.verified, Some(true));
    }
}
