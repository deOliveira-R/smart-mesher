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
        let t0 = total(&ws);
        ws.apply(&AddAll { delta: 7 }, &opts()).unwrap();
        assert_eq!(total(&ws), t0 + 7);
        ws.close().unwrap();
    }
    let after = tree(&p, true);
    assert_eq!(after["project.toml"], toml);
    assert!(!p.join("timeline/journal").exists());
    assert!(after.keys().all(|k| !k.contains("journal")));
    let added: Vec<&String> = after.keys().filter(|k| !before.contains_key(*k)).collect();
    assert_eq!(added.len(), 1, "exactly the new node file: {added:?}");
    assert!(added[0].starts_with("timeline/ops/"));
    for (rel, bytes) in &before {
        if rel != "timeline/refs/heads/main" {
            assert_eq!(&after[rel], bytes, "{rel}");
        }
    }
    assert_ne!(after["timeline/refs/heads/main"], before["timeline/refs/heads/main"]);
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
    assert!(j.text.contains("timeline.checkout(node: jn"), "{}", j.text);
    assert!(!j.text.contains("checkout(node: \""), "no node hash in the script:\n{}", j.text);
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
fn a_clone_that_stands_elsewhere_than_the_process_ended_still_exports() {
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
    let mut ws = b.open(&q).unwrap();
    ws.apply(&AddAll { delta: 3 }, &opts()).unwrap();
    let j = ws.export_script(&view(ScriptView::Journal)).unwrap();
    assert_eq!(j.source, Some(ProcessSource::Durable));
    assert_eq!(j.verified, Some(true), "{}", j.text);
}

#[test]
fn a_clone_deleting_the_branch_the_original_stood_on_still_exports_complete() {
    let dir = TempDir::new("clone3");
    let p = dir.project("p");
    let (b, _) = builder();
    let mut ws = b.create(&p, process_cfg("proc")).unwrap();
    ws.apply(&AddAll { delta: 1 }, &opts()).unwrap();
    ws.fork("feature", None).unwrap();
    ws.apply(&AddAll { delta: 2 }, &opts()).unwrap();
    ws.close().unwrap();
    let q = dir.project("clone");
    fs::create_dir_all(&q).unwrap();
    fs::copy(p.join("project.toml"), q.join("project.toml")).unwrap();
    copy_dir(&p.join("timeline"), &q.join("timeline"));
    let (b, _) = builder();
    let mut ws = b.open(&q).unwrap();
    ws.delete_branch("feature").unwrap();
    let j = ws.export_script(&ScriptOptions { view: ScriptView::Journal, verify: true, ..ScriptOptions::default() }).unwrap();
    assert_eq!(j.source, Some(ProcessSource::Durable));
    assert!(j.complete, "{}", j.text);
    assert_eq!(j.verified, Some(true), "{}", j.text);
    assert!(j.text.contains("timeline.delete_branch(\"feature\")"), "{}", j.text);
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

/// Export the journal view of `ws`, check it replays to the same nodes, refs and tip, and return it.
fn complete_journal(ws: &Workspace) -> sm_engine::ScriptExport {
    let j = ws
        .export_script(&ScriptOptions { view: ScriptView::Journal, verify: true, check: ScriptCheck::Every, ..ScriptOptions::default() })
        .unwrap();
    assert!(j.complete, "{}", j.text);
    assert!(!j.text.contains("NOT REPRODUCED") && j.notes.is_empty(), "{}", j.text);
    assert_eq!(j.verified, Some(true), "{}", j.text);
    j
}

#[test]
fn a_reset_is_a_statement_and_the_journal_replays_to_the_same_refs() {
    let dir = TempDir::new("reset");
    let p = dir.project("p");
    let (b, _) = builder();
    let mut ws = b.create(&p, ProjectConfig::new("lean")).unwrap();
    let id = create(&mut ws, "a", 1);
    let first = ws.status().position.unwrap();
    add(&mut ws, id, 2);
    ws.reset_branch("main", first).unwrap();
    let j = complete_journal(&ws);
    assert!(j.text.contains("timeline.reset(\"main\", to: jn0)"), "{}", j.text);
    // A reset of a branch HEAD is not on leaves the position alone.
    ws.fork("side", None).unwrap();
    add(&mut ws, id, 3);
    ws.checkout(Rev::Ref("main".into())).unwrap();
    let tip = ws.status().branches["side"];
    ws.reset_branch("side", first).unwrap();
    ws.reset_branch("side", tip).unwrap();
    let j = complete_journal(&ws);
    assert_eq!(j.text.matches("timeline.reset(").count(), 3, "{}", j.text);
}

#[test]
fn a_branch_delete_and_a_rename_are_statements() {
    let dir = TempDir::new("delren");
    let p = dir.project("p");
    let (b, _) = builder();
    let mut ws = b.create(&p, process_cfg("proc")).unwrap();
    let id = create(&mut ws, "a", 1);
    ws.fork("b1", None).unwrap();
    add(&mut ws, id, 2);
    ws.checkout(Rev::Ref("main".into())).unwrap();
    ws.delete_branch("b1").unwrap();
    ws.fork("b2", None).unwrap();
    ws.rename_branch("b2", "b3").unwrap(); // HEAD follows
    add(&mut ws, id, 4);
    ws.rename_branch("main", "trunk").unwrap(); // not the attached branch
    let j = complete_journal(&ws);
    assert_eq!(j.source, Some(ProcessSource::Durable));
    for stmt in
        ["timeline.delete_branch(\"b1\")", "timeline.rename_branch(\"b2\", to: \"b3\")", "timeline.rename_branch(\"main\", to: \"trunk\")"]
    {
        assert!(j.text.contains(stmt), "{stmt} in\n{}", j.text);
    }
    // The same project in a fresh process still exports it.
    ws.close().unwrap();
    let (b, _) = builder();
    let ws = b.open(&p).unwrap();
    assert_eq!(complete_journal(&ws).text, j.text);
}

#[test]
fn a_branch_created_without_switching_is_a_statement() {
    let dir = TempDir::new("create");
    let p = dir.project("p");
    let (b, _) = builder();
    let mut ws = b.create(&p, ProjectConfig::new("lean")).unwrap();
    let id = create(&mut ws, "a", 1);
    add(&mut ws, id, 2);
    ws.create_branch("keep", None).unwrap();
    let first = ws.log(None, 10).unwrap()[1].node;
    ws.create_branch("old", Some(first)).unwrap();
    add(&mut ws, id, 3);
    let j = complete_journal(&ws);
    assert!(j.text.contains("switch: false"), "{}", j.text);
    assert_eq!(j.text.matches("switch: false").count(), 2, "{}", j.text);
    // A fork is still the plain `timeline.branch` form.
    ws.fork("forked", None).unwrap();
    assert_eq!(complete_journal(&ws).text.matches("switch: false").count(), 2);
}

#[test]
fn a_project_mixing_every_ref_edit_exports_complete_and_replays_to_the_same_state() {
    for process in [false, true] {
        let dir = TempDir::new("mixed");
        let p = dir.project("p");
        let (b, _) = builder();
        let mut ws = b.create(&p, if process { process_cfg("mix") } else { ProjectConfig::new("mix") }).unwrap();
        let id = create(&mut ws, "a", 1);
        let first = ws.status().position.unwrap();
        add(&mut ws, id, 2);
        add(&mut ws, id, 3);
        ws.create_branch("mark", None).unwrap();
        ws.fork("work", None).unwrap();
        add(&mut ws, id, 10);
        ws.undo().unwrap();
        ws.redo().unwrap();
        ws.reset_branch("work", first).unwrap();
        ws.checkout(Rev::Ref("main".into())).unwrap();
        ws.rename_branch("mark", "tag1").unwrap();
        ws.create_branch("tmp", Some(first)).unwrap();
        ws.delete_branch("tmp").unwrap();
        ws.rename_branch("work", "w2").unwrap();
        ws.reset_branch("main", first).unwrap();
        add(&mut ws, id, 7);
        ws.checkout(Rev::Ref("w2".into())).unwrap();
        let j = complete_journal(&ws);
        for stmt in
            ["timeline.reset(", "timeline.delete_branch(", "timeline.rename_branch(", "switch: false", "timeline.undo()", "timeline.redo()"]
        {
            assert!(j.text.contains(stmt), "{stmt} in\n{}", j.text);
        }
        assert_eq!(j.refs, ws.status().branches);
    }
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

#[test]
fn journal_is_bit_identical_across_thread_counts() {
    let scenario = |threads: usize| {
        rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("pool").install(|| {
            let dir = TempDir::new(&format!("jthreads{threads}"));
            let p = dir.project("p");
            let (b, _) = builder();
            let mut ws = b.create(&p, process_cfg("proc")).unwrap();
            eventful(&mut ws);
            let text = ws.export_script(&view(ScriptView::Journal)).unwrap().text;
            ws.close().unwrap();
            (tree_hash(&p), text)
        })
    };
    let one = scenario(1);
    assert_eq!(one, scenario(4));
    assert_eq!(one, scenario(1));
}

#[test]
fn an_op_applied_while_detached_is_followed_by_the_journal() {
    let dir = TempDir::new("detached");
    let p = dir.project("p");
    let (b, _) = builder();
    let mut ws = b.create(&p, ProjectConfig::new("lean")).unwrap();
    let id = create(&mut ws, "a", 1);
    let first = add(&mut ws, id, 2);
    add(&mut ws, id, 3);
    ws.checkout(Rev::Node(first)).unwrap();
    ws.apply(&AddAll { delta: 4 }, &opts()).unwrap();
    ws.apply(&AddAll { delta: 5 }, &opts()).unwrap();
    let j = ws.export_script(&view(ScriptView::Journal)).unwrap();
    assert_eq!(j.verified, Some(true), "{}", j.text);
    assert!(j.text.contains("timeline.checkout(node: "), "{}", j.text);
}

#[test]
fn a_clone_continues_a_process_it_did_not_start() {
    let dir = TempDir::new("clone3");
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
    let mut ws = b.open(&q).unwrap();
    // The clone stands on `main`, not where the origin ended: the process still exports.
    let j = ws.export_script(&view(ScriptView::Journal)).unwrap();
    assert_eq!(j.verified, Some(true), "{}", j.text);
    // It works on, with a fork, an undo and an op of its own; one more clone-side checkout too.
    ws.apply(&AddAll { delta: 9 }, &opts()).unwrap();
    ws.undo().unwrap();
    ws.fork("mine", None).unwrap();
    ws.apply(&AddAll { delta: 11 }, &opts()).unwrap();
    ws.checkout(Rev::Ref("alt".into())).unwrap();
    let j = ws.export_script(&view(ScriptView::Journal)).unwrap();
    assert_eq!(j.verified, Some(true), "{}", j.text);
    assert!(j.text.contains("implied checkout"), "{}", j.text);
    assert!(j.text.contains("timeline.branch(\"mine\""), "{}", j.text);
    // Sequence numbers continue the origin's.
    let files = journal_files(&q);
    assert!(files.last().unwrap().starts_with(&format!("{:010}-", files.len())), "{files:?}");
}

#[test]
fn a_crash_at_any_write_leaves_a_project_that_opens_and_a_journal_that_is_whole_or_refused() {
    let dir = TempDir::new("jcrash");
    let base = dir.project("base");
    let (b, _) = builder();
    let mut ws = b.create(&base, process_cfg("proc")).unwrap();
    let id = create(&mut ws, "a", 0);
    add(&mut ws, id, 1);
    ws.close().unwrap();
    let act = |ws: &mut Workspace| -> Result<(), EngineError> {
        ws.apply(&AddAll { delta: 5 }, &opts())?;
        ws.undo()?;
        ws.fork("try", None)?;
        ws.apply(&AddAll { delta: 6 }, &opts())?;
        Ok(())
    };
    let counted = dir.project("count");
    copy_dir(&base, &counted);
    let inj = sm_engine::FaultInjector::counting();
    let (b, _) = builder();
    let mut ws = b.fault(inj.clone()).open(&counted).unwrap();
    act(&mut ws).unwrap();
    ws.close().unwrap();
    let points = inj.points();
    assert!(points > 8, "{points}");
    let mut refused = 0;
    for k in 0..points {
        let work = dir.project(&format!("w{k}"));
        copy_dir(&base, &work);
        let inj = sm_engine::FaultInjector::fail_at(k);
        let (b, _) = builder();
        let mut ws = b.fault(inj.clone()).open(&work).unwrap();
        assert!(act(&mut ws).is_err() && inj.tripped(), "point {k}");
        drop(ws);
        let (b, _) = builder();
        let mut ws = b.open(&work).unwrap_or_else(|e| panic!("point {k}: does not open: {e}"));
        match ws.export_script(&view(ScriptView::Journal)) {
            // Whole and verified, or it says itself that it is not (a fork that crashed after the
            // branch was made leaves a bare branch step the language cannot write).
            Ok(j) => assert!(j.verified == Some(true) || !j.complete, "point {k}: {}", j.text),
            Err(e) => {
                // Refused, never wrong: the step that reached the refs but not the journal.
                assert_eq!(e.code(), "journal-incomplete", "point {k}: {e}");
                refused += 1;
            }
        }
        ws.apply(&AddAll { delta: 1 }, &opts()).unwrap_or_else(|e| panic!("point {k}: {e}"));
    }
    assert!(refused < points, "some crash points leave a whole journal");
}
