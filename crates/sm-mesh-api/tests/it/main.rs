//! Integration tests of sm-mesh-api, one binary (one module per former test file).

mod bytemuck;
mod codes;
#[path = "../common/mod.rs"]
mod common;
mod determinism;
mod final_fixes;
mod freeze;
mod gaps2;
mod gaps4;
mod hierarchy;
mod highorder;
mod instances;
mod instances_interior;
mod jacobian;
mod jacobian_hex;
mod refine;
mod surface;
mod template_cells;
mod topology;
mod validate_hash;
mod w0f;
