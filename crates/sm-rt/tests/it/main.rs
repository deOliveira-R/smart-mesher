//! One integration-test binary for the crate: each former `tests/<name>.rs` is a module here.

#[path = "../common/mod.rs"]
mod common;
#[path = "../common/csg.rs"]
mod csg;
#[path = "../dcommon/mod.rs"]
mod dcommon;
#[path = "../common/hex.rs"]
mod hex;

mod analytic;
mod analytic_world;
mod audit;
mod bridge;
mod bridge_op;
mod cache;
mod cellindex;
mod chords;
mod csg_world;
mod decks;
mod delta;
mod delta_jump;
mod delta_stats;
mod delta_world;
mod errors;
mod facets;
mod flat_golden;
mod graze_accept;
mod graze_bound;
mod graze_hops;
mod hex_graze_mesh;
mod hex_world;
mod keys;
mod locate;
mod openmc_hex;
mod plugin;
mod polish;
mod reader;
mod semantics;
mod w4_0_3;
mod warped_wedges;
mod world;
