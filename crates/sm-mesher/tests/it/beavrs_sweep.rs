//! BEAVRS-FIX: the committed 3x3 BEAVRS fixture (`sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3`)
//! through the sweep scheme, volume by volume. Pieces of different axial extent imprint each
//! other's caps; the sweep has to follow them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::prism::{imported, script};

fn mini() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3")
}

/// `mesh.plan` of every volume alone with the sweep scheme forced: status and first message.
fn probe() -> Vec<(String, String, String)> {
    let mut s = imported(&mini());
    let v = script(
        &mut s,
        "mesh.size(targets: all volumes, size: 5.0)\n\
         for v in all volumes {\n  let one = (all volumes - all volumes) | v\n  mesh.scheme(targets: one, scheme: \"sweep\")\n  let p = mesh.plan(targets: one)\n  print \"probe\", v, p.status\n  if p.status == \"infeasible\" {\n    print \"why\", v, p.failure.message\n  }\n}\n",
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let mut rows: BTreeMap<String, (String, String)> = BTreeMap::new();
    for l in out.lines() {
        let mut it = l.splitn(3, ' ');
        match (it.next(), it.next(), it.next()) {
            (Some("probe"), Some(v), Some(st)) => {
                rows.entry(v.to_owned()).or_default().0 = st.to_owned();
            }
            (Some("why"), Some(v), Some(m)) => {
                rows.entry(v.to_owned()).or_default().1 = m.to_owned();
            }
            _ => {}
        }
    }
    rows.into_iter().map(|(v, (s, m))| (v, s, m)).collect()
}

#[test]
fn probe_report() {
    let rows = probe();
    let mut by: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (v, st, m) in &rows {
        let key = if st == "infeasible" {
            let m = m.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut k: String = m.chars().take(160).collect();
            // keep the text up to the first entity number so groups merge
            k = k.chars().filter(|c| !c.is_ascii_digit()).collect();
            k
        } else {
            st.clone()
        };
        by.entry(key).or_default().push(v.clone());
    }
    println!("volumes {}", rows.len());
    for (k, v) in &by {
        println!("{:4}  {}   e.g. {}", v.len(), k, v[0]);
    }
}

/// The volumes the sweep does not refuse, as a script list.
fn sweepable() -> (Vec<String>, usize) {
    let rows = probe();
    let n = rows.len();
    let ok = rows.into_iter().filter(|(_, _, m)| !m.contains("`sweep` is not applicable")).map(|(v, _, _)| v).collect();
    (ok, n)
}

#[test]
fn prism_report() {
    let (ok, n) = sweepable();
    println!("sweepable {} of {n}", ok.len());
    let list = ok.join(", ");
    let mut s = imported(&mini());
    let v = script(
        &mut s,
        &format!(
            "{}let sel = [{list}]\nlet au = mesh.auto(strategy: \"prism\", targets: sel)\nlet m = mesh.run(targets: sel)\nlet mi = mesh.info(mesh: m.mesh[0])\nprint \"cells\", mi.cells\nprint \"shapes\", mi.cell_shapes\nlet val = mesh.validate(mesh: m.mesh[0])\nprint \"valid\", val.total\n",
            crate::prism::SIZING,
        ),
    );
    println!("{}", v["output"].as_str().unwrap_or_default());
    for e in v["events"].as_array().cloned().unwrap_or_default() {
        for d in e["delta"]["diagnostics"].as_array().cloned().unwrap_or_default() {
            println!("DIAG {} {}", d["code"], d["message"].as_str().unwrap_or_default().chars().take(400).collect::<String>());
        }
    }
}

#[test]
fn dbg_faces() {
    let mut s = imported(&mini());
    let v = script(
        &mut s,
        "for v in all volumes {\n  for f in faces in v {\n    if f == Face#134 {\n      let vm = model.measure(entity: v)\n      print \"vol\", v, vm.bbox.lo[2], vm.bbox.hi[2]\n      for g in faces in v {\n        let fm = model.measure(entity: g)\n        print \"  f\", g, fm.area, fm.bbox.lo[2], fm.bbox.hi[2]\n        for e in edges in g {\n          let em = model.measure(entity: e)\n          print \"     e\", e, em.length, em.bbox.lo[0], em.bbox.hi[0]\n        }\n      }\n    }\n  }\n}\n",
    );
    println!("{}", v["output"].as_str().unwrap_or_default());
}

#[test]
fn dbg_one() {
    let vol = std::env::var("DBG_VOL").unwrap_or("Volume#180".into());
    let mut s = imported(&mini());
    let v = script(
        &mut s,
        &format!("{}let sel = [{vol}]\nlet au = mesh.auto(strategy: \"prism\", targets: sel)\nlet m = mesh.run(targets: sel)\nlet mi = mesh.info(mesh: m.mesh[0])\nprint \"cells\", mi.cells\nprint \"shapes\", mi.cell_shapes\n", crate::prism::SIZING),
    );
    println!("{}", v["output"].as_str().unwrap_or_default());
}
