//! One integration-test binary for the crate: each former `tests/<name>.rs` is a module here.

#[path = "../common/mod.rs"]
mod common;

mod criterion;
mod determinism;
mod flag;
mod golden;
mod quality;
mod scheme_notes;
mod suggest_pair;
mod validate;
mod volume;
