//! One integration-test binary for the crate: each former `tests/<name>.rs` is a module here.

#[path = "../common/mod.rs"]
mod common;

mod copy;
mod prim2;
mod primitives;
mod props;
mod queries;
mod region;
mod replay;
mod sphere_part;
mod transforms;
mod vt_tidy;
mod vtopo;
mod vtopo_xform;
mod w3b_props;
mod w3b_replay;
mod xform2;
