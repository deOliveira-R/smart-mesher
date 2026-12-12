//! One integration-test binary for sm-topo.

#[path = "../common/mod.rs"]
mod common;
#[path = "../common/scenario.rs"]
mod scenario;

mod conformance;
mod determinism;
mod differential;
mod props;
mod random;
mod scale;
