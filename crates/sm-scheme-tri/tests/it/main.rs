//! Integration tests of `sm-scheme-tri`: one binary, each module is a former `tests/<name>.rs`.

mod accept_brick;
mod accept_curved;
mod accept_planar;
mod accept_size;
#[path = "../common/mod.rs"]
mod common;
mod crosscheck;
mod determinism;
mod front;
mod kernel;
mod pole_apex;
mod refine;
mod scheme_misc;
mod seam_band;
mod translation;
