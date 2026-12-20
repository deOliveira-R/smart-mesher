//! One integration-test binary for the crate: each former `tests/<name>.rs` is a module here.

#[path = "../common/mod.rs"]
mod common;
#[path = "../common/select_rig.rs"]
mod rig;

mod abaqus;
mod cgns;
mod corrupt;
mod dagmc;
mod determinism;
mod fluent;
mod foam;
mod foam_2d;
mod foam_parse;
mod foam_split;
mod foam_warp;
mod gmsh;
mod loss;
mod proptests;
mod python_reader;
mod select;
mod smsh;
mod smsh11;
mod vtu;
mod warped_wedges;
