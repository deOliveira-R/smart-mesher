//! The timeline statements that edit refs: `timeline.reset`, `delete_branch`, `rename_branch` and
//! `timeline.branch(.., switch: false)`.

use crate::common;

use sm_lang::{Event, Host, HostError, Interpreter, Options, ReplayHost, TimelineCommand};
use sm_op_api::Head;

use common::*;

const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// A host that records timeline commands and accepts them.
struct Rec {
    inner: ReplayHost,
    cmds: Vec<TimelineCommand>,
}

impl Host for Rec {
    fn registry(&self) -> &sm_op_api::Registry {
        self.inner.registry()
    }
    fn state(&self) -> &sm_op_api::State {
        self.inner.state()
    }
    fn apply(&mut self, rec: &sm_op_api::OpRecord) -> Result<sm_op_api::Delta, HostError> {
        self.inner.apply(rec)
    }
    fn query(&mut self, name: &str, params: &serde_json::Value) -> Result<serde_json::Value, HostError> {
        self.inner.query(name, params)
    }
    fn timeline(&mut self, cmd: &TimelineCommand) -> Result<(), HostError> {
        self.cmds.push(cmd.clone());
        Ok(())
    }
}

fn diag(src: &str) -> sm_lang::Diagnostic {
    let mut h = ReplayHost::new(engine());
    let rep = Interpreter::new(&mut h, Options::default()).run_source("t", src);
    rep.diagnostics.into_iter().find(|d| d.is_error()).unwrap_or_else(|| panic!("`{src}` ran without an error"))
}

#[test]
fn the_new_statements_reach_the_host_as_commands() {
    let mut h = Rec { inner: ReplayHost::new(engine()), cmds: Vec::new() };
    let rep = {
        let mut it = Interpreter::new(&mut h, Options::default());
        it.run_source(
            "t",
            &format!(
                "timeline.branch(\"a\", switch: false)\ntimeline.branch(\"b\", at: \"{HASH}\", switch: false)\ntimeline.branch(\"c\", switch: true)\n\
                 timeline.reset(\"main\", to: \"{HASH}\")\ntimeline.delete_branch(\"a\")\ntimeline.rename_branch(\"b\", to: \"d\")\n"
            ),
        )
    };
    assert!(rep.ok(), "{:?}", rep.diagnostics);
    assert_eq!(
        h.cmds,
        [
            TimelineCommand::Create { name: "a".into(), at: None },
            TimelineCommand::Create { name: "b".into(), at: Some(HASH.parse().unwrap()) },
            TimelineCommand::Branch { name: "c".into(), at: None },
            TimelineCommand::Reset { name: "main".into(), to: HASH.parse().unwrap() },
            TimelineCommand::DeleteBranch("a".into()),
            TimelineCommand::RenameBranch { from: "b".into(), to: "d".into() },
        ]
    );
    assert_eq!(rep.events.iter().filter(|e| matches!(e, Event::Timeline { applied: true, .. })).count(), 6);
}

#[test]
fn misuse_is_diagnosed_like_the_other_timeline_statements() {
    assert_eq!(diag("timeline.reset()").code, "missing-argument");
    assert_eq!(diag("timeline.reset(\"main\")").code, "missing-argument");
    assert_eq!(diag("timeline.reset(\"main\", to: \"nothex\")").code, "invalid-argument");
    assert_eq!(diag("timeline.delete_branch()").code, "missing-argument");
    assert_eq!(diag("timeline.rename_branch(\"a\")").code, "missing-argument");
    assert_eq!(diag("timeline.delete_branch(\"a\", to: \"b\")").code, "unknown-argument");
    assert_eq!(diag("timeline.branch(\"a\", switch: 1)").code, "type-mismatch");
    assert_eq!(diag("batch { timeline.reset(\"a\", to: \"x\") }").code, "timeline-in-batch");
    let d = diag("timeline.rename(\"a\")");
    assert_eq!(d.code, "unknown-name");
    assert!(d.help.unwrap().contains("rename_branch"));
}

#[test]
fn a_session_replays_resets_renames_deletes_and_branches_that_stay() {
    let mut h = ReplayHost::new(engine());
    let rep = {
        let mut it = Interpreter::new(&mut h, Options::default());
        it.run_source(
            "t",
            "model.create_brick(x: 1, y: 1, z: 1)\nlet first = timeline.head().node\nmodel.create_brick(x: 2, y: 2, z: 2)\n\
             let second = timeline.head().node\ntimeline.branch(\"keep\", switch: false)\ntimeline.branch(\"tmp\", at: first, switch: false)\n\
             timeline.rename_branch(\"tmp\", to: \"old\")\ntimeline.delete_branch(\"old\")\ntimeline.reset(\"main\", to: first)\n\
             timeline.rename_branch(\"main\", to: \"trunk\")\n",
        )
    };
    assert!(rep.ok(), "{:?}", rep.diagnostics);
    let s = h.replayed();
    let refs: Vec<(&str, String)> = s.timeline().refs().iter().map(|(k, v)| (k.as_str(), v.to_hex())).collect();
    assert_eq!(refs.iter().map(|(k, _)| *k).collect::<Vec<_>>(), ["keep", "trunk"]);
    // `keep` stayed on the second node, HEAD followed the rename and the reset moved the session back.
    assert_eq!(s.head(), &Head::Ref("trunk".into()));
    assert_eq!(s.timeline().len(), 2);
    assert_eq!(refs[1].1, s.position().unwrap().to_hex());
    assert_ne!(refs[0].1, refs[1].1);
}

#[test]
fn refusals_come_back_as_timeline_failed_with_the_hosts_code() {
    // Deleting the attached branch, resetting an unknown one, and renaming onto a taken name all leave nothing changed.
    let mut h = ReplayHost::new(engine());
    let rep = {
        let mut it = Interpreter::new(&mut h, Options::default());
        it.run_source(
            "t",
            "model.create_brick(x: 1, y: 1, z: 1)\ntimeline.branch(\"x\", switch: false)\ntimeline.delete_branch(\"main\")\n",
        )
    };
    assert_eq!(rep.diagnostics[0].code, "timeline-failed");
    assert!(rep.diagnostics[0].message.contains("timeline.delete_branch"), "{}", rep.diagnostics[0].message);
    assert_eq!(h.replayed().timeline().refs().len(), 2);
    assert_eq!(diag("model.create_brick(x: 1, y: 1, z: 1)\ntimeline.rename_branch(\"main\", to: \"main\")\ntimeline.rename_branch(\"nope\", to: \"z\")").code, "timeline-failed");
}
