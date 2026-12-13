//! One integration-test binary for the crate: each former `tests/<name>.rs` is a module here.

#[path = "../common/mod.rs"]
mod common;

mod arrange_loops;
mod arrange_slab;
mod bool_tools;
mod boolean_planar;
mod candidates;
mod concentric_spheres;
mod conformal_mesh;
mod contact;
mod cyl_patch;
mod defeature;
mod determinism;
mod heal;
mod heal_check;
mod imprint;
mod kernel_repro;
mod kfix;
mod locate;
mod marched;
mod merge;
mod ops;
mod ops_merge;
mod prop_bricks;
mod quadric_ops;
mod regularize_op;
mod shared_face;
mod slab_pins;
mod subdivide;
mod tangent;
mod testkit_cases;
mod unite_fold;
mod vtopo_guard;
mod webcut;
mod webcut_curved;
mod webcut_probe;
mod webcut_prop;
mod webcut_tools;
