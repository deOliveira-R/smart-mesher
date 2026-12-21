//! One integration-test binary for the crate: each former `tests/<name>.rs` is a module here.

#[path = "../common/mod.rs"]
mod common;

mod crash;
mod determinism;
mod git;
mod history;
mod persistence;
mod policy;
mod property;
mod refusal;
mod seed_check;
mod timeline;
mod two_writers;
mod validity;
