//! Integration tests of sm-smooth, one binary (one module per former test file).

#[path = "../common/mod.rs"]
mod common;
mod decks;
mod determinism;
mod geometry;
mod never_inverts;
mod op;
mod optimize;
mod planar_faces;
mod recovery;
mod set_select;
mod shared_face;
mod unsupported;
mod warped_columns;
mod winslow;
