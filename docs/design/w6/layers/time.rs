//! W6-11 LAYERS: one mesh of the mini fixture (`mesh.auto` + `mesh.run`) with the option off or on
//! (`W611_LEVEL=on|off`), for the timing loop of `time.sh`. Not part of the suite.

use crate::beavrs_sweep::{SIZING, mini, sweepable};
use crate::prism::{imported, script};

#[test]
#[ignore]
fn w611_time() {
    let level = std::env::var("W611_LEVEL").map(|v| v == "on").unwrap_or(false);
    let (ok, _) = sweepable();
    let list = ok.join(", ");
    let mut s = imported(&mini());
    let layers = if level { "mesh.default_layers(mode: \"level\")\n" } else { "" };
    let v = script(
        &mut s,
        &format!("{layers}{SIZING}let sel = [{list}]\nlet au = mesh.auto(strategy: \"prism\", targets: sel)\nlet m = mesh.run(targets: sel)\nlet mi = mesh.info(mesh: m.mesh[0])\nprint \"cells\", mi.cells\n"),
    );
    println!("TIME|level {level}|{}", v["output"].as_str().unwrap_or_default().replace('\n', " "));
}
