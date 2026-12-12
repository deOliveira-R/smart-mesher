//! One integration-test binary for the crate: each former `tests/<name>.rs` is a module here.

#[path = "../common/mod.rs"]
mod common;

mod exodus_write;
mod external;
mod libmesh;
mod netcdf;
mod sides;
