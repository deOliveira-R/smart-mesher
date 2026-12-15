//! The sm-cli integration tests as one binary (ruling F1). `milestone_w5_intake` stays its own
//! binary (wall-clock budgets); the other files live here, one module each.

#[path = "../common/mod.rs"]
mod common;
#[path = "../w3a_support/mod.rs"]
mod w3a_support;

mod binary;
mod cli_full;
mod commands;
mod csg_cli;
mod export_levelmap;
mod milestone;
mod milestone_w3a;
mod milestone_w3b;
mod milestone_w3c_pin;
mod milestone_w4_pin;
mod milestone_w4_poly;
mod milestone_w4_regions;
mod milestone_w5_transport;
mod milestone_w6_exit;
mod p0_rows;
mod platform_pins;
mod script_export;
mod serve_ws;
mod w3_commands;
mod warm;
