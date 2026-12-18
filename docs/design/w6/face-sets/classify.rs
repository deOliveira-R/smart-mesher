//! W6-10 SET-SWEEP: which volumes of a deck the sweep still refuses, counted in one pass over the
//! topology with `Sweep::applicability` (no plan, no mesh): the way `prism` probes them, for all
//! 12,043 volumes at once instead of one plan each. Not part of the test suite: `classify.sh`
//! copies it to `crates/sm-mesher/tests/it/w610classify.rs` on the cloud machine.
//!
//! Prints rows `W610|refused|<volume>|<first words of the reason>` and `W610|total|<n>|<refused>`.

use std::path::PathBuf;

use sm_core::EntityKind;
use sm_layer_api::ModelLayer;
use sm_scheme_api::{Applicability, MeshInput, MeshIntent, Params, PlanCtx, SchemeDim, Target, WholeFaces};
use sm_topo_api::Dim;

use crate::prism::imported;

#[test]
#[ignore]
fn w610_classify() {
    let dir = PathBuf::from(std::env::var("W610_DECK").expect("W610_DECK"));
    let s = imported(&dir);
    let state = s.workspace().state();
    let ml = state.layer::<ModelLayer>().expect("model");
    let topo = ml.topo();
    let vols: Vec<_> = topo.cells(Dim::Volume).iter().copied().filter(|v| v.kind() == EntityKind::TopoVolume).collect();
    let mi = MeshInput::new(topo, ml.model(), &WholeFaces, &vols);
    let registry = sm_server::standard_schemes().expect("schemes");
    let sweep = registry.get(SchemeDim::Volume, "sweep").expect("sweep");
    let intent = MeshIntent::default();
    let cx = PlanCtx::new(&mi, &intent);
    let t0 = std::time::Instant::now();
    let mut refused = 0usize;
    for &v in &vols {
        if let Applicability::NotApplicable { reason, .. } = sweep.applicability(&cx, Target::Volume(v), &Params::empty()) {
            refused += 1;
            println!("W610|refused|{v}|{}", reason.chars().take(110).collect::<String>());
        }
    }
    println!("W610|total|{}|{refused}|{:.1}s", vols.len(), t0.elapsed().as_secs_f64());
}
