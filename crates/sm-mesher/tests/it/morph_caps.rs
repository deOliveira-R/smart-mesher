//! W6-10 MORPH on the mini BEAVRS fixture: the 18 volumes whose two caps are cut along
//! near-coincident curves (face-sets design 5) are swept by a gradual shift. The mesh of
//! `mesh.run`, before the volume-preserving move, is checked here:
//!
//! - every node classified on a model edge lies on that edge's own curve, to rounding (not to the
//!   shift of 3.4e-4 the caps differ by);
//! - the quads that are not planar to 1e-6 (the columns of a near volume are slanted by the shift)
//!   all belong to those 18 volumes, and none is off by 1e-3.

use std::collections::BTreeSet;

use crate::beavrs_sweep::{SIZING, mini, sweepable};
use crate::prism::{imported, script};
use sm_core::{EntityId, EntityKind};
use sm_layer_api::{MeshLayer, ModelLayer};
use sm_mesh_api::{CellIx, FaceIx, GeomTol, MeshEntity, MeshEntityKind, MeshRead, VertexIx, validate_geometry};
use sm_scheme_api::geom;

/// The volumes that had no sweep before the morph (their caps are near but not equal).
const NEAR: [u64; 18] = [170, 236, 401, 425, 676, 688, 933, 947, 975, 989, 1017, 1031, 1059, 1073, 1101, 1115, 1137, 1143];

#[test]
fn the_morphed_caps_have_their_nodes_on_their_own_curves_and_only_they_slant_the_quads() {
    let (ok, _) = sweepable();
    let mut s = imported(&mini());
    let list = ok.join(", ");
    let v = script(
        &mut s,
        &format!(
            "{SIZING}let sel = [{list}]\nlet au = mesh.auto(strategy: \"prism\", targets: sel)\nlet m = mesh.run(targets: sel)\nprint \"mesh\", m.mesh[0]\n"
        ),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId =
        out.lines().find_map(|l| l.strip_prefix("mesh ")).and_then(|x| x.trim().parse().ok()).unwrap_or_else(|| panic!("mesh id in {out}"));
    let state = s.workspace().state();
    let ml = state.layer::<ModelLayer>().expect("model");
    let topo = ml.topo();
    let m: &dyn MeshRead = state.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
    let co = m.coords();

    // 1. Nodes on edges: distance to the carrier curve, over every edge-classified node.
    let (mut worst, mut n_edge) = (0.0_f64, 0usize);
    for vx in 0..m.count(MeshEntityKind::Vertex) {
        let on = m.vertex_class(VertexIx::new(vx)).entity;
        if on.kind() != EntityKind::TopoEdge {
            continue;
        }
        let (curve, _) = geom::edge_curve(topo, on).expect("edge curve");
        let p = sm_core::Point3::new(co.x[vx], co.y[vx], co.z[vx]);
        let d = curve.project(p, None).expect("projection").distance;
        worst = worst.max(d);
        n_edge += 1;
    }
    println!("{n_edge} edge nodes, worst distance to the own curve {worst:.3e}");
    assert!(n_edge > 10_000);
    assert!(worst < 1e-10, "a node is {worst:.3e} off its curve");

    // 2. Planarity: loose is clean; strict violations belong to the near volumes.
    let strict = validate_geometry(m, &GeomTol::new());
    let loose = validate_geometry(m, &GeomTol::new().with_planarity(1e-3));
    assert!(loose.is_empty(), "planarity 1e-3: {:?}", loose.iter().take(3).collect::<Vec<_>>());
    let near: BTreeSet<u64> = NEAR.into_iter().collect();
    let mut owners: BTreeSet<u64> = BTreeSet::new();
    let mut other = 0usize;
    for v in &strict {
        let Some(MeshEntity::Face(f)) = v.entity else {
            other += 1;
            continue;
        };
        let (l, r) = m.face_cells(f);
        for c in [Some(l), r].into_iter().flatten() {
            let _: (CellIx, FaceIx) = (c, f);
            owners.insert(m.cell_class(c).entity.serial());
        }
    }
    println!("{} planarity violations at 1e-6 ({other} not on a face), owner volumes {owners:?}", strict.len());
    assert_eq!(other, 0);
    assert!(!strict.is_empty(), "the slant is real: nothing to attribute");
    assert!(owners.is_subset(&near), "violations in volumes that are not near: {:?}", owners.difference(&near).collect::<Vec<_>>());
}
