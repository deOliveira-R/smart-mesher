//! Integration tests of `sm-fem`: one binary, each module is a former `tests/<name>.rs`.

mod acceptance;
#[path = "../common/mod.rs"]
mod common;
mod determinism;
mod formats;
mod levelmap_smsh;
mod ops;
mod region_lower;
mod region_scale;
mod select_export;
