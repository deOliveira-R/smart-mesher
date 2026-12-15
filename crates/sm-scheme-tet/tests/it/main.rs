//! One integration-test binary for the crate: each former `tests/<name>.rs` is a module here.

#[path = "../common/mod.rs"]
mod common;

mod a01_delaunay;
mod a02_cube;
mod a03_curved;
mod a04_cavity;
mod a05_shared;
mod a06_hard;
mod a07_size;
mod a08_quality;
mod a09_errors;
mod a11_determinism;
mod a12_misc;
mod a13_schonhardt_family;
mod a14_s4;
mod a15_recovery_robust;
mod a16_restore;
mod a17_protect;
mod adapter;
mod cancel_driver;
mod closed_shells;
mod fuzz_voxel;
mod int7;
mod int7_r5;
mod lone_closed_solid;
mod near_flat;
mod non_manifold_fixture;
mod pyramid;
mod s17_probe;
mod stress;
mod w60b2;
