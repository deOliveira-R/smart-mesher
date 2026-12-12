//! Integration tests of `sm-rt-capi`: one binary, each module is a former `tests/<name>.rs`.

mod abi;
mod bundle;
mod c_abi;
#[cfg(feature = "stubs")]
#[path = "../common/mod.rs"]
mod common;
#[path = "../cutil/mod.rs"]
mod cutil;
mod determinism;
#[cfg(any(feature = "stubs", feature = "sm-rt"))]
#[path = "../common/flight_ref.rs"]
mod flight_ref;
mod handover;
mod header;
mod status;
