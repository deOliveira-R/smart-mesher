//! Integration tests of `sm-model-api`: one binary, each module is a former `tests/<name>.rs`.

mod clusters;
#[path = "../common/mod.rs"]
mod common;
mod decomposition;
mod detect;
mod determinism;
mod freeze;
mod gaps3;
mod gaps4;
mod group_store;
mod instancing;
mod realized;
mod regions;
mod review_fixes;
mod round3;
mod row_editing;
mod scenarios;
mod serde_roundtrip;
