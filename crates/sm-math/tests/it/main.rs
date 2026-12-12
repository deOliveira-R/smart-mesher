//! One integration-test binary for the crate: each former `tests/<name>.rs` is a module here.

#[path = "../common/mod.rs"]
mod common;

mod determinism;
mod exact;
mod fix1;
mod interval;
mod invariants;
mod linalg;
mod polish0;
mod predicates;
mod roots;
mod sos;
mod sum;
