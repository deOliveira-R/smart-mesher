//! One integration-test binary for the crate: each former `tests/<name>.rs` is a module here.

#[path = "../common/mod.rs"]
mod common;

mod curvature;
mod dedup;
mod fields;
mod index;
mod lattice;
mod optimality;
mod picker;
mod preference;
mod reproducer;
mod thickness;
