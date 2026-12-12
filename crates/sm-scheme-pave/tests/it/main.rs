//! Integration tests of `sm-scheme-pave`: one binary, each module is a former `tests/<name>.rs`.

mod applicability;
#[path = "../common/mod.rs"]
mod common;
mod corner_cells;
mod determinism;
mod driver;
mod no_perfect_matching;
mod scheme_grid_spacer;
