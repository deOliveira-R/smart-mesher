//! W6-10 SET-SWEEP: nested caps through the `prism` strategy on a synthetic stack, with analytic
//! volumes. A wide brick `B` (3 x 3 x 1), a cylinder `S` (radius 0.5, height 1) on its middle and a
//! wide brick `C` (3 x 3 x 1) on `S`, imprinted and merged. The top of `B` and the bottom of `C` are cut
//! in two faces by the footprint of `S` (a disc and a square with a hole), the other caps are one
//! face: `B` and `C` are swept from the finer cap, and the coarse cap is assembled by a set copy
//! (face-sets design 1.4; the circle is an inner edge with an inner seam vertex). The meshes are valid
//! and conformal, every volume has its analytic volume (after the volume-preserving move of the
//! cylinder), and one thread and many give the same mesh.

use crate::beavrs_sweep::{lines, nonconformal_faces, owner_volumes};
use crate::prism::script;
use sm_core::EntityId;
use sm_layer_api::MeshLayer;
use sm_protocol::Endpoint;
use sm_server::{Server, standard_with};

const MODEL: &str = "model.create_brick(x: 3.0, y: 3.0, z: 1.0, center: [0.0, 0.0, -1.0])\n\
    model.create_cylinder(height: 1.0, radius: 0.5)\n\
    model.create_brick(x: 3.0, y: 3.0, z: 1.0, center: [0.0, 0.0, 1.0])\n\
    model.imprint(bodies: all bodies)\nmodel.merge()\n";

struct Out {
    out: String,
    state: String,
    nonconformal: Vec<String>,
}

fn mesh_stack() -> Out {
    let mut s = Server::new(standard_with(Some("tester".into()), Some("2026-12-17T00:00:00Z".into()))).expect("server");
    let v = script(
        &mut s,
        &format!(
            "{MODEL}mesh.size(targets: all volumes, size: 0.5)\n\
             let au = mesh.auto(strategy: \"prism\")\n\
             let m = mesh.run(targets: all volumes)\n\
             let val = mesh.validate(mesh: m.mesh[0])\nprint \"valid\", val.valid, val.total\n\
             let cyl = all faces - all faces\nfor f in all faces {{\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {{\n    set cyl = cyl | f\n  }}\n}}\n\
             mesh.preserve_volume(mesh: m.mesh[0], surfaces: cyl)\n\
             let after = mesh.validate(mesh: m.mesh[0], planarity: 0.1)\nprint \"after\", after.valid, after.total\n\
             let mi = mesh.info(mesh: m.mesh[0])\nprint \"mesh\", m.mesh[0]\nprint \"shapes\", mi.cell_shapes\n\
             print \"hashes\", mi.topology_hash, mi.geometry_hash\nprint \"by_owner\", mi.volume_by_owner\n"
        ),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().unwrap_or_else(|_| panic!("mesh id in {out}"));
    let state = s.workspace().state();
    let nonconformal = nonconformal_faces(state.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh());
    Out { out, state: format!("{:?}", state.hash()), nonconformal }
}

#[test]
fn a_stack_with_nested_caps_meshes_as_wedges_with_its_analytic_volumes() {
    let r = mesh_stack();
    let one = |k: &str| lines(&r.out, k).next().unwrap_or("").to_owned();
    assert_eq!(one("valid"), "true 0");
    // The volume-preserving move shifts the circle and the cylinder face and leaves the interior: only
    // the planarity of the quads next to them moves (see beavrs_sweep.rs).
    assert_eq!(one("after"), "true 0");
    let shapes = one("shapes");
    assert!(shapes.starts_with("{Wedge: ") && !shapes.contains(','), "wedges only: {shapes}");
    assert!(r.nonconformal.is_empty(), "not conformal: {:?}", r.nonconformal);
    let mut v: Vec<f64> = owner_volumes(&one("by_owner")).values().copied().collect();
    v.sort_by(f64::total_cmp);
    // S is a cylinder of radius 0.5 and height 1; B and C are 3 x 3 x 1 (S sits on a cap, it is not cut out of them).
    assert_eq!(v.len(), 3, "{v:?}");
    for (got, want) in v.iter().zip([core::f64::consts::FRAC_PI_4, 9.0, 9.0]) {
        assert!((got - want).abs() < 1e-9 * want, "{v:?}");
    }
}

#[test]
fn the_nested_stack_mesh_is_the_same_for_one_thread_and_four() {
    let go = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("pool");
        pool.install(|| {
            let r = mesh_stack();
            (lines(&r.out, "hashes").next().unwrap_or("").to_owned(), r.state)
        })
    };
    let (one, four, again) = (go(1), go(4), go(1));
    assert!(!one.0.is_empty());
    assert_eq!(one, four, "1 thread against 4");
    assert_eq!(one, again, "run twice");
}
