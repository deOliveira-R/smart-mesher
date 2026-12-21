//! Integration tests of sm-poly, one binary (one module per former test file).

mod acceptance;
mod agg_op;
mod agglomerate;
#[path = "../common/mod.rs"]
mod common;
mod dual_wall;
mod htet_closure;
mod measure;
mod mixed;
mod ops;
mod props;
mod resolvers;
mod robust;
mod shapes;
mod smsh_export;
mod star_cyl;
mod starness;
mod sweep;
mod sweep_dirs;
mod sweep_op;
mod voro;
mod voro_patch;
mod voro_rt;
mod wall;
mod warped_wedges;
