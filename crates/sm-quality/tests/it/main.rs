//! One integration-test binary for the crate: each former `tests/<name>.rs` is a module here.

#[path = "../common/mod.rs"]
mod common;

mod convexity;
mod determinism;
mod distorted;
mod elements;
mod fv;
mod mesh;
mod properties;
mod scale_flat;
mod stats;
mod verdict_ref;
mod warped_wedges;
mod w3b_metrics;
