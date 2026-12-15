//! One integration-test binary for sm-csgbrep.

#[path = "../common/mod.rs"]
mod common;

mod align_seams;
mod beavrs_repro;
mod bounds;
mod bounds_reuse;
mod check;
mod determinism;
mod error_text;
mod errors_catalogue;
mod fixtures_probe;
mod hex;
mod hex_mixed;
mod import;
mod lattice_walls;
mod mesh_roundtrip;
mod oracle;
mod oracle_mesh;
mod pin;
mod props;
mod reuse;
mod tools_wire;
mod tools_wire_refcorpus;
