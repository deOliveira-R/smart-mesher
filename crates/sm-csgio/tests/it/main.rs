//! Integration tests of sm-csgio, one binary (one module per former test file).

mod canonical;
mod cli;
#[path = "../common/mod.rs"]
mod common;
mod content_hash_golden;
mod deck_o;
mod determinism;
mod errors;
mod lattice;
mod model_xml;
mod openmc_cross;
mod openmc_hex;
mod openmc_oracle;
mod openmc_reader;
mod stepped;
