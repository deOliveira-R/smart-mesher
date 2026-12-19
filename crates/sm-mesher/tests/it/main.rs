//! One integration-test binary for the crate: each former `tests/<name>.rs` is a module here.

#[path = "../common/mod.rs"]
mod common;

mod auto;
mod beavrs_materials;
mod beavrs_sweep;
mod budget;
mod bulk_perf;
mod cascade;
mod composite_e2e;
mod composite_schemes;
mod conform;
mod conformance;
mod curvature_halves;
mod decompose_plan;
mod default_path;
mod estimate_table;
mod estimate_volumes;
mod face_sets_driver;
mod guard;
mod instances;
mod instances_deck;
mod interval_relation;
mod morph_caps;
mod nested_caps;
mod ops;
mod plan_blame;
mod plan_explain;
mod plan_p1_deck;
mod planar_move;
mod polyhedron;
mod prism;
mod reuse;
mod seam_volfit;
mod size_thin;
mod strategies;
mod surface;
mod two_writers;
mod volfit;
mod voltet;
mod w60b2;
