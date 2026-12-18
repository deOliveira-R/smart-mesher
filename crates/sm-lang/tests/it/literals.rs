//! The literal-id mark (two-writers.md 2.4): the interpreter tells the host which ids of a record
//! it took from an earlier result (bound) and which it did not (literal).

use crate::common::*;

use sm_core::EntityId;
use sm_lang::{Host, HostError, Interpreter, Options};

/// Forwards to a replay host and records the literal ids of every applied record.
struct Rec<'a> {
    inner: sm_lang::EngineHost<'a>,
    seen: Vec<Vec<String>>,
}

impl Host for Rec<'_> {
    fn relations(&self) -> Option<&dyn sm_lang::Relations> {
        self.inner.relations()
    }
    fn registry(&self) -> &sm_op_api::Registry {
        self.inner.registry()
    }
    fn state(&self) -> &sm_op_api::State {
        self.inner.state()
    }
    fn apply(&mut self, rec: &sm_op_api::OpRecord) -> Result<sm_op_api::Delta, HostError> {
        self.inner.apply(rec)
    }
    fn apply_checked(&mut self, rec: &sm_op_api::OpRecord, literals: &[EntityId]) -> Result<sm_op_api::Delta, HostError> {
        self.seen.push(literals.iter().map(ToString::to_string).collect());
        self.inner.apply(rec)
    }
    fn query(&mut self, name: &str, params: &serde_json::Value) -> Result<serde_json::Value, HostError> {
        self.inner.query(name, params)
    }
}

/// The literal ids per applied record of `src`.
fn literals(src: &str) -> Vec<Vec<String>> {
    let e = engine();
    let mut h = Rec { inner: host(&e), seen: Vec::new() };
    let rep = Interpreter::new(&mut h, Options::default()).run_source("t", src);
    assert!(rep.ok(), "{src}: {:?}", rep.diagnostics);
    h.seen
}

const MAKE: &str = "let b = model.create_brick(x: 1, y: 1, z: 1)\n";

#[test]
fn a_written_id_is_literal_in_every_spelling() {
    for sp in ["Body#1", "\"Body#1\"", "Body#(0 + 1)", "ents(\"Body#1\")", "(Body#1 | Body#1)"] {
        let got = literals(&format!("{MAKE}model.pick({sp})\n"));
        assert_eq!(got.last().unwrap(), &["TopoBody#1"], "{sp}: {got:?}");
    }
}

#[test]
fn an_id_taken_from_a_result_is_bound() {
    for sp in ["b.body", "b.body[0]", "b.created[0]", "(b.body | b.body)"] {
        let got = literals(&format!("{MAKE}model.pick({sp})\n"));
        assert!(got.last().unwrap().is_empty(), "{sp}: {got:?}");
    }
    // Looping over a result and indexing it keep the mark.
    let got = literals(&format!("{MAKE}for x in b.body {{ model.pick(x) }}\n"));
    assert!(got.last().unwrap().is_empty(), "{got:?}");
    // Mixing in a literal makes the union literal, and only the record that holds it lists it.
    let got = literals(&format!("{MAKE}model.pick(Body#1)\nmodel.pick(b.body)\n"));
    assert_eq!((got[1].as_slice(), got[2].as_slice()), (&["TopoBody#1".to_owned()][..], &[][..]), "{got:?}");
}

#[test]
fn a_set_derived_by_in_from_a_bound_set_stays_bound_and_no_literal_becomes_bound() {
    // From a bound set: bound, nothing is listed.
    let got = literals(&format!("{MAKE}intent.set_size(ids: faces in b.volume, size: 0.5)\n"));
    assert!(got.last().unwrap().is_empty(), "{got:?}");
    // From a literal: the derived ids are literal (the host sees them).
    let got = literals(&format!("{MAKE}intent.set_size(ids: faces in Volume#1, size: 0.5)\n"));
    assert!(!got.last().unwrap().is_empty(), "{got:?}");
    // From a mixed set (one literal member): not marked bound, so the literals are listed.
    let got = literals(&format!("{MAKE}intent.set_size(ids: faces in (b.volume | Volume#1), size: 0.5)\n"));
    assert!(!got.last().unwrap().is_empty(), "{got:?}");
}
