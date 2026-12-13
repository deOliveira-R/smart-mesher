//! One integration-test binary for the crate: each former `tests/<name>.rs` is a module here.

#[path = "../common/mod.rs"]
mod common;

mod acceptance;
mod assembly_bomb;
mod attributes;
mod bad_files;
mod determinism;
mod errors_catalogue;
mod export;
mod export_losses;
mod inputs;
mod op_level;
mod reader_rules;
mod refusal_text;
mod repair;
mod robust;
mod roundtrip;
mod sew;
mod shared_shell;
mod split_budget;
