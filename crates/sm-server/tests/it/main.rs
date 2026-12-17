//! One integration-test binary for the crate: each former `tests/<name>.rs` is a module here.

#[path = "../common/mod.rs"]
mod common;

mod auto_select;
mod dagmc_model;
mod determinism;
mod everyday_pairs;
mod export_select;
mod export_wire;
mod live_viewer;
mod reference_core;
mod refusal_wire;
mod regions_split;
mod registry;
mod script_record;
mod session;
mod session_inputs;
mod session_script;
mod sweep_dirs_export;
mod transport;
mod ungraded_wiring;
mod w3_wiring;
mod writers;
