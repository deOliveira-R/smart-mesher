//! W6-11 LAYERS: where the `geom.planar` findings of the mini BEAVRS mesh are, with the option off and on.
//! Not part of the suite: `planar.sh` copies it to `crates/sm-mesher/tests/it/w611planar.rs` on a cloud machine.
//! Prints rows `PLANAR|...`: findings per owner volume (off, on), the owners that differ, and examples.

use std::collections::BTreeMap;

use crate::beavrs_sweep::{SIZING, lines, mini, sweepable};
use crate::prism::{imported, script};
use sm_core::EntityId;
use sm_layer_api::MeshLayer;
use sm_mesh_api::{GeomTol, MeshEntity, MeshRead, validate_geometry};

fn one(level: bool, mv: bool) -> BTreeMap<u64, Vec<String>> {
    let (ok, _) = sweepable();
    let list = ok.join(", ");
    let mut s = imported(&mini());
    let layers = if level { "mesh.default_layers(mode: \"level\")\n" } else { "" };
    let post = if mv {
        "let cyl = all faces - all faces\nfor f in all faces {\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {\n    set cyl = cyl | f\n  }\n}\nmesh.preserve_volume(mesh: m.mesh[0], surfaces: cyl)\n"
    } else {
        ""
    };
    let v = script(
        &mut s,
        &format!("{layers}{SIZING}let sel = [{list}]\nlet au = mesh.auto(strategy: \"prism\", targets: sel)\nlet m = mesh.run(targets: sel)\n{post}print \"mesh\", m.mesh[0]\n"),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().expect("mesh id");
    let state = s.workspace().state();
    let m: &dyn MeshRead = state.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
    let co = m.coords();
    let mut per: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    for v in validate_geometry(m, &GeomTol::new()) {
        let Some(MeshEntity::Face(f)) = v.entity else { continue };
        let (l, r) = m.face_cells(f);
        let owner = m.cell_class(l).entity.serial();
        let _ = r;
        let nodes = Some(m.face_vertices(f)).map(|vs| vs.iter().map(|x| format!("({:.6},{:.6},{:.6})", co.x[x.get()], co.y[x.get()], co.z[x.get()])).collect::<Vec<_>>().join(" ")).unwrap_or_default();
        per.entry(owner).or_default().push(format!("{} | {}", v.detail, nodes));
    }
    per
}

#[test]
#[ignore]
fn w611_planar() {
    for mv in [false, true] {
        let (off, on) = (one(false, mv), one(true, mv));
        let tag = if mv { "after" } else { "before" };
        println!("PLANAR|{tag}|total|off {}|on {}", off.values().map(Vec::len).sum::<usize>(), on.values().map(Vec::len).sum::<usize>());
        let keys: std::collections::BTreeSet<u64> = off.keys().chain(on.keys()).copied().collect();
        let mut more = 0usize;
        for k in keys {
            let (a, b) = (off.get(&k).map_or(0, Vec::len), on.get(&k).map_or(0, Vec::len));
            if a != b {
                println!("PLANAR|{tag}|owner Volume#{k}|off {a}|on {b}");
                more += 1;
                if more <= 6 {
                    for e in off.get(&k).into_iter().flatten().take(2) {
                        println!("PLANAR|{tag}|example off|Volume#{k}|{e}");
                    }
                    for e in on.get(&k).into_iter().flatten().take(3) {
                        println!("PLANAR|{tag}|example on|Volume#{k}|{e}");
                    }
                }
            }
        }
        println!("PLANAR|{tag}|owners that differ|{more}");
    }
}
