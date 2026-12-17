//! One integration-test binary for sm-lang.

#[path = "../common/mod.rs"]
mod common;
#[path = "../script_support/mod.rs"]
mod script_support;

mod batch;
mod complete;
mod determinism;
mod entity;
mod fix0;
mod fix1;
mod help;
mod interp_fuzz;
mod kinds;
mod literals;
mod parse;
mod parse_golden;
mod parse_props;
mod polish2;
mod refusal;
mod run;
mod run_golden;
mod schema;
mod script_formats;
mod script_print;
mod script_record;
mod timeline_edit;
mod w2;
