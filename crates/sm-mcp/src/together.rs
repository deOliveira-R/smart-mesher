//! What an agent is told when it shares a live mesh (docs/design/w6/two-writers.md, 7.3): the
//! leading line of a tool result, built from the typed fields `session.moved` and
//! `session.conflict` (the same facts, for a reader of text). A lone writer has neither field, so
//! its replies are unchanged.

use serde_json::Value;
use sm_protocol::{Conflict, EntityId, IdRange, Moved, MovedStep};

/// `Kind#a` or `Kind#a..b` for a run of serials.
fn run_text(r: &IdRange) -> String {
    let k = r.kind.name();
    if r.end == r.first + 1 { format!("{k}#{}", r.first) } else { format!("{k}#{}..{}", r.first, r.end - 1) }
}

fn runs_text(rs: &[IdRange]) -> String {
    rs.iter().map(run_text).collect::<Vec<_>>().join(", ")
}

fn in_runs(rs: &[IdRange], id: EntityId) -> bool {
    rs.iter().any(|r| r.kind == id.kind() && (r.first..r.end).contains(&id.serial()))
}

/// The reader's writer name when the stamp carries none (the in-process path): the default of the
/// warm server's agent channel.
const AGENT: &str = "agent";

fn who(s: &MovedStep) -> &str {
    s.writer.as_deref().unwrap_or("user")
}

/// "2 steps by user (mesh.size, model.webcut_plane), 1 taken back (mesh.size)".
fn steps_text(m: &Moved, me: &str) -> String {
    let list = |steps: &[MovedStep]| steps.iter().map(|s| s.op.as_str()).collect::<Vec<_>>().join(", ");
    let mut by: Vec<&str> = m.steps.iter().map(who).collect();
    by.dedup();
    let mut parts = Vec::new();
    if !m.steps.is_empty() {
        let n = m.steps.len();
        parts.push(format!("{n} step{} by {} ({})", if n == 1 { "" } else { "s" }, by.join(" and "), list(&m.steps)));
    }
    if !m.taken_back.is_empty() {
        // A step of the reader's own writer name `me` is the reader's own; only another writer can
        // have taken it back.
        let (own, other): (Vec<&MovedStep>, Vec<&MovedStep>) = m.taken_back.iter().partition(|s| s.writer.as_deref() == Some(me));
        let ops = |v: &[&MovedStep]| v.iter().map(|s| s.op.as_str()).collect::<Vec<_>>().join(", ");
        if !own.is_empty() {
            let n = own.len();
            if n == 1 {
                parts.push(format!("the user took back your own step ({})", ops(&own)));
            } else {
                parts.push(format!("the user took back {n} of your own steps ({})", ops(&own)));
            }
        }
        if !other.is_empty() {
            let mut tb: Vec<&str> = other.iter().map(|s| who(s)).collect();
            tb.dedup();
            parts.push(format!(
                "{} step{} by {} taken back ({})",
                other.len(),
                if other.len() == 1 { "" } else { "s" },
                tb.join(" and "),
                ops(&other)
            ));
        }
    }
    if parts.is_empty() { "nothing a step explains".to_owned() } else { parts.join(", ") }
}

/// What in the changes meets the command: the ids and settings of the conflict.
fn what(c: &Conflict, m: Option<&Moved>) -> String {
    let mut parts: Vec<String> = c
        .uses
        .iter()
        .map(|id| match m {
            Some(m) if in_runs(&m.reborn, *id) => format!("{id} is a different entity now: taken back and created again"),
            Some(m) if in_runs(&m.gone, *id) => format!("{id} is gone"),
            _ => format!("{id} changed"),
        })
        .collect();
    parts.extend(c.settings.iter().map(|l| format!("the {l} settings changed")));
    if c.everything {
        parts.push("it uses the whole mesh and something changed".to_owned());
    }
    if parts.is_empty() { "the check cannot tell what it uses".to_owned() } else { parts.join("; ") }
}

/// The text a conflict reply leads with.
pub(crate) fn conflict_text(c: &Conflict, m: Option<&Moved>, failure: Option<&str>) -> String {
    let shared = &c.shared;
    let why = what(c, m);
    match (&c.branch, failure) {
        (Some(b), _) => format!(
            "CONFLICT: the mesh changed since you last saw it, and this command uses what changed ({why}). \
             It ran on the mesh as you saw it and is saved on branch {b}; {shared} is untouched. You are now on {b}. \
             Choose with the user: look at both (timeline_log from here shows your result; timeline_checkout rev={shared} \
             shows theirs, and timeline_checkout rev={b} comes back), run the command again on {shared} \
             (timeline_checkout rev={shared}, then the same command), adopt this result (timeline_adopt branch={b} into={shared}; \
             if {shared} has moved on its work is kept as {shared}.kept.<n>, and {shared} is where the user works, so ask first), \
             drop it (timeline_checkout rev={shared}, then timeline_delete name={b}), or keep working here."
        ),
        (None, f) => format!(
            "CONFLICT: the mesh changed since you last saw it, and this command uses what changed ({why}). \
             On the mesh as you saw it, it fails{}. Nothing was changed; you are still on {shared}, and session.moved lists what \
             changed. Look again before you retry.",
            f.map_or_else(String::new, |f| format!(": {f}"))
        ),
    }
}

/// The text a clean reply leads with when the mesh moved: `changes` is whether the command
/// itself changed the mesh and `me` is the reader's writer name.
pub(crate) fn moved_text(m: &Moved, changes: bool, me: &str) -> String {
    let mut s = String::new();
    s.push_str(if changes { "applied; " } else { "NOTE: " });
    s.push_str(&format!("the mesh changed since you last looked: {}.", steps_text(m, me)));
    if changes {
        s.push_str(" This command does not use what changed.");
    }
    if !m.born.is_empty() {
        s.push_str(&format!(" Born: {}.", runs_text(&m.born)));
    }
    if !m.gone.is_empty() {
        s.push_str(&format!(" Gone: {}.", runs_text(&m.gone)));
    }
    if !m.reborn.is_empty() {
        s.push_str(&format!(" Reborn (the same number names another entity now): {}.", runs_text(&m.reborn)));
    }
    if !m.listed {
        s.push_str(
            " The earlier mesh was not in memory, so what changed is not listed; the next command that changes the mesh is checked.",
        );
    }
    if !m.listed {
        // Nothing is listed, so ids may have moved: warn without pointing to session.moved.
        s.push_str(" Ids you remember from before may now name other entities; look them up again.");
    } else if !m.born.is_empty() || !m.gone.is_empty() || !m.reborn.is_empty() {
        s.push_str(" Ids you remember from before may now name other entities: see session.moved.");
    }
    s
}

/// The leading line of a refusal of the writer rules, and what to do next.
fn refusal_text(kind: &str, message: &str) -> Option<String> {
    let next = match kind {
        "undo-built-on" => {
            "Nothing was changed. To take your result away and keep the other writer's step, use the inverse command (for a mesh, \
             mesh_delete); to continue without your step on a branch of your own, find the node before it with timeline_log and use \
             timeline_branch at=<that node>."
        }
        "redo-built-on" => {
            "Nothing was changed and your redo stack is kept; redo works again if the other writer undoes its work. To put the step back \
             on top of theirs, run the command again."
        }
        "taken-back" => "Nothing was changed; session.moved lists the mesh as it is now. Run the command again if you still want it.",
        "nothing-of-yours" => "Nothing was changed: you have made no step on this line that you can undo.",
        "head-lost" => "Nothing ran; you are now where the message says, at the same node. Send the command again.",
        "seen-unknown" => {
            "Nothing ran. The position you last saw is not in the timeline, so anything may have changed: look it up again (session_status, \
             timeline_log) and do not trust ids you remember."
        }
        "branch-in-use" => "Nothing was changed: the shared mesh stands on this branch. Check out another branch first.",
        _ => return None,
    };
    Some(format!("{kind}: {message}. {next}"))
}

/// The line a tool result leads with, from the stamp `session` (or, for an error, the one in its
/// `data`). `changes` says whether the request itself changes the mesh.
pub(crate) fn lead(structured: &Value, changes: bool) -> Option<String> {
    let err = structured.get("error");
    let stamp = structured.get("session").or_else(|| err.and_then(|e| e.get("data")).and_then(|d| d.get("session")));
    let moved: Option<Moved> = stamp.and_then(|s| s.get("moved")).and_then(|m| serde_json::from_value(m.clone()).ok());
    let conflict: Option<Conflict> = stamp.and_then(|s| s.get("conflict")).and_then(|m| serde_json::from_value(m.clone()).ok());
    let me = stamp.and_then(|s| s.get("writer")).and_then(Value::as_str).unwrap_or(AGENT);
    let message = err.and_then(|e| e.get("message")).and_then(Value::as_str);
    let mut lines = Vec::new();
    // A script that failed on a shared mesh was rolled back whole: say so before anything else.
    if let Some(note) = err.and_then(|e| e.get("data")).and_then(|d| d.get("rolled_back_note")).and_then(Value::as_str) {
        lines.push(note.to_owned());
    }
    if let Some(c) = &conflict {
        lines.push(conflict_text(c, moved.as_ref(), if c.branch.is_none() { message } else { None }));
    } else if let Some(kind) = err.and_then(|e| e.get("kind")).and_then(Value::as_str)
        && let Some(t) = refusal_text(kind, message.unwrap_or_default())
    {
        lines.push(t);
    }
    if conflict.is_none()
        && let Some(m) = &moved
    {
        lines.push(moved_text(m, changes && err.is_none(), me));
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_lone_writer_gets_no_line() {
        assert_eq!(lead(&json!({"node": "a", "session": {"server": 1, "rev": 2}}), true), None);
    }

    #[test]
    fn a_conflict_names_the_branch_and_every_way_forward() {
        let c = json!({"uses": ["TopoVolume#2"], "branch": "main.agent.1", "shared": "main", "at": "empty"});
        let m = json!({"from": "empty", "to": "empty", "steps": [], "taken_back": [],
            "reborn": [{"kind": "TopoVolume", "first": 2, "end": 3}], "listed": true});
        let t = lead(&json!({"session": {"conflict": c, "moved": m}}), true).expect("line");
        for want in [
            "CONFLICT",
            "main.agent.1",
            "main is untouched",
            "different entity",
            "timeline_adopt",
            "timeline_delete",
            "timeline_checkout rev=main",
            "ask first",
        ] {
            assert!(t.contains(want), "{want}: {t}");
        }
    }

    #[test]
    fn a_clean_move_is_applied_with_who_and_what() {
        let m = json!({"from": "empty", "to": "empty", "listed": true, "taken_back": [],
            "steps": [{"node": "00".repeat(32), "op": "mesh.size", "writer": null}]});
        let t = lead(&json!({"session": {"moved": m}}), true).expect("line");
        assert!(t.starts_with("applied; the mesh changed since you last looked: 1 step by user (mesh.size)."), "{t}");
    }

    #[test]
    fn the_ids_warning_only_when_something_was_born_gone_or_reborn() {
        let plain = json!({"from": "empty", "to": "empty", "listed": true, "taken_back": [],
            "steps": [{"node": "00".repeat(32), "op": "mesh.size", "writer": null}]});
        let t = lead(&json!({"session": {"moved": plain}}), true).expect("line");
        assert!(!t.contains("Ids you remember"), "{t}");
        let born = json!({"from": "empty", "to": "empty", "listed": true, "taken_back": [], "steps": [],
            "born": [{"kind": "TopoVolume", "first": 2, "end": 3}]});
        let t = lead(&json!({"session": {"moved": born}}), true).expect("line");
        assert!(t.contains("Ids you remember"), "{t}");
        // Unlisted: we cannot tell, so the warning stays, without pointing to session.moved.
        let unlisted = json!({"from": "empty", "to": "empty", "listed": false, "taken_back": [],
            "steps": [{"node": "00".repeat(32), "op": "mesh.size", "writer": null}]});
        let t = lead(&json!({"session": {"moved": unlisted}}), true).expect("line");
        assert!(t.contains("Ids you remember"), "{t}");
        assert!(!t.contains("see session.moved"), "{t}");
    }

    #[test]
    fn a_step_of_the_reader_taken_back_says_so_in_plain_words() {
        let m = json!({"from": "empty", "to": "empty", "listed": true, "steps": [],
            "taken_back": [{"node": "00".repeat(32), "op": "mesh.size", "writer": "agent"}]});
        let t = lead(&json!({"session": {"moved": m}}), true).expect("line");
        assert!(t.contains("the user took back your own step (mesh.size)"), "{t}");
        assert!(!t.contains("from agent"), "{t}");
    }

    #[test]
    fn two_steps_of_the_reader_taken_back_say_so_in_the_plural() {
        let m = json!({"from": "empty", "to": "empty", "listed": true, "steps": [],
            "taken_back": [{"node": "00".repeat(32), "op": "mesh.size", "writer": "agent"},
                           {"node": "01".repeat(32), "op": "mesh.run", "writer": "agent"}]});
        let t = lead(&json!({"session": {"moved": m}}), true).expect("line");
        assert!(t.contains("the user took back 2 of your own steps (mesh.size, mesh.run)"), "{t}");
        assert!(!t.contains("your own step ("), "{t}");
    }

    #[test]
    fn a_step_of_another_agent_is_not_called_the_readers_own() {
        let m = json!({"from": "empty", "to": "empty", "listed": true, "steps": [],
            "taken_back": [{"node": "00".repeat(32), "op": "mesh.size", "writer": "agent"}]});
        let t = lead(&json!({"session": {"writer": "agent-2", "moved": m}}), true).expect("line");
        assert!(!t.contains("your own"), "{t}");
        assert!(t.contains("1 step by agent taken back (mesh.size)"), "{t}");
        let mine = json!({"from": "empty", "to": "empty", "listed": true, "steps": [],
            "taken_back": [{"node": "00".repeat(32), "op": "mesh.size", "writer": "agent-2"}]});
        let t = lead(&json!({"session": {"writer": "agent-2", "moved": mine}}), true).expect("line");
        assert!(t.contains("the user took back your own step (mesh.size)"), "{t}");
    }

    #[test]
    fn a_rolled_back_script_leads_with_that_it_kept_nothing() {
        let note = "rolled back: another writer works on this mesh, so nothing of this script was kept.";
        let e = json!({"error": {"kind": "script-error", "message": "boom", "data": {"rolled_back": true, "rolled_back_note": note}}});
        let t = lead(&e, true).expect("line");
        assert_eq!(t, note);
        // A lone writer's failing script has no note and no line.
        let e = json!({"error": {"kind": "script-error", "message": "boom", "data": {"events": []}}});
        assert_eq!(lead(&e, true), None);
    }

    #[test]
    fn a_refusal_says_what_to_do_next() {
        let e = json!({"error": {"kind": "undo-built-on", "message": "user built on top of your last step (mesh.size): mesh.run"}});
        let t = lead(&e, true).expect("line");
        assert!(t.starts_with("undo-built-on: user built on top"), "{t}");
        assert!(t.contains("timeline_branch"), "{t}");
    }
}
