//! Integration tests of `sm-mesh`: one binary, each module is a former `tests/<name>.rs`.

mod builder_ops;
mod bulk;
#[path = "../common/mod.rs"]
mod common;
mod contract_determinism;
mod contract_final_fixes;
mod contract_freeze;
mod contract_gaps2;
mod contract_gaps4;
mod contract_hierarchy;
mod contract_highorder;
mod contract_instances;
mod contract_instances_interior;
mod contract_refine;
mod contract_surface;
mod contract_topology;
mod contract_validate_hash;
mod contract_w0f;
mod curves;
mod determinism;
mod differential;
mod edges_adjacency;
mod face_index;
mod flatten_diff;
mod misc;
mod properties;
mod remove_set;
mod template_cells;
