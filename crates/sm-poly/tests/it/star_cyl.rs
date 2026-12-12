//! W5-MESH-STAR: the curvature-sized tet mesh of the OpenMC fixture `quadric_cyl`.
//! `tests/data/quadric_cyl_sliver.smsh` is the one written at the W5 base (it holds a flat tet,
//! so `to_poly` refuses it by name); `tests/data/quadric_cyl_tet.smsh` is the current tet scheme's
//! mesh of the same deck (W5 OR-an), which `to_poly` accepts. Both: release CLI, curvature
//! sizing `tol 0.001, h_max 0.531`.
#![allow(missing_docs)]

use crate::common;

use common::*;
use sm_core::EntityId;
use sm_core::Point3;
use sm_mesh_api::Classification;
use sm_mesh_api::reference::{ReferenceBuilder, ReferenceMesh};
use sm_mesh_api::{CellIx, MeshRead};
use sm_mesh_api::{CellShape, FaceIx, MeshBuild, MeshEdit, MeshEntityRef, SerialAlloc, VertexIx};
use sm_meshio::SmshFile;
use sm_poly::{EdgeResolver, PolyError, PolyOptions, VertexClassResolver, poly_error_to_op};

const SLIVER: &[u8] = include_bytes!("../data/quadric_cyl_sliver.smsh");
const SMSH: &[u8] = include_bytes!("../data/quadric_cyl_tet.smsh");

/// Points, tets (vertex quadruples) and the classified mesh of the fixture.
fn load(bytes: &[u8]) -> (Vec<[f64; 3]>, Vec<[usize; 4]>, ReferenceMesh) {
    let d = SmshFile::parse(bytes).unwrap().decode().unwrap();
    let pts: Vec<[f64; 3]> = (0..d.x.len()).map(|i| [d.x[i], d.y[i], d.z[i]]).collect();
    let mut b = ReferenceBuilder::new();
    let vs: Vec<VertexIx> = pts.iter().map(|p| b.add_vertex(Point3::new(p[0], p[1], p[2])).unwrap()).collect();
    let mut tets = Vec::new();
    for c in 0..d.cell_shape.len() {
        let ix = &d.cell_corners[d.cell_corner_offsets[c] as usize..d.cell_corner_offsets[c + 1] as usize];
        let t = [ix[0] as usize, ix[1] as usize, ix[2] as usize, ix[3] as usize];
        let added = b.add_cell_from_vertices(CellShape::Tet, &t.map(|i| vs[i])).unwrap();
        b.set_class(MeshEntityRef::Cell(added.cell), d.cell_class[c]).unwrap();
        tets.push(t);
    }
    for (i, v) in vs.iter().enumerate() {
        b.set_class(MeshEntityRef::Vertex(*v), d.vertex_class[i]).unwrap();
    }
    let mut fc: std::collections::BTreeMap<Vec<u32>, _> = Default::default();
    for f in 0..d.face_ids.len() {
        let mut k = d.face_loop(f).to_vec();
        k.sort_unstable();
        fc.insert(k, d.face_class[f]);
    }
    for f in 0..b.face_count() {
        let fx = FaceIx::new(f);
        let mut k: Vec<u32> = b.face_loop(fx).iter().map(|v| v.get() as u32).collect();
        k.sort_unstable();
        b.set_class(MeshEntityRef::Face(fx), fc[&k]).unwrap();
    }
    let mut mesh = b.finish(&mut SerialAlloc::new()).unwrap().mesh;
    if let Some(e) = &d.edges {
        let explicit: Vec<_> = e.vertices.iter().zip(&e.class).map(|(v, c)| (v[0], v[1], *c)).collect();
        mesh.ensure_edges(&mut SerialAlloc::new(), &explicit).unwrap();
    }
    (pts, tets, mesh)
}

/// Vertex classes first (an end on a `TopoEdge`), else a curve minted from the face pair: the
/// fixture has no model topology, and its model edges meeting at a corner vertex are single
/// intervals.
struct FixtureResolver;

impl EdgeResolver for FixtureResolver {
    fn resolve(&self, a: EntityId, b: EntityId, ends: [Classification; 2]) -> Option<EntityId> {
        VertexClassResolver.resolve(a, b, ends).or_else(|| PairResolver.resolve(a, b, ends))
    }
}

type P = [f64; 3];

fn tet_volume(pts: &[P], t: &[usize; 4]) -> f64 {
    let d = |i: usize| [pts[t[i]][0] - pts[t[0]][0], pts[t[i]][1] - pts[t[0]][1], pts[t[i]][2] - pts[t[0]][2]];
    let (u, v, w) = (d(1), d(2), d(3));
    (u[0] * (v[1] * w[2] - v[2] * w[1]) - u[1] * (v[0] * w[2] - v[2] * w[0]) + u[2] * (v[0] * w[1] - v[1] * w[0])) / 6.0
}

fn quality(pts: &[P], t: &[usize; 4]) -> f64 {
    let mut e2 = 0.0f64;
    for a in 0..4 {
        for b in a + 1..4 {
            e2 = e2.max((0..3).map(|k| (pts[t[a]][k] - pts[t[b]][k]).powi(2)).sum());
        }
    }
    tet_volume(pts, t).abs() / (e2 * e2.sqrt())
}

/// Step 1 of W5-MESH-STAR: the tet mesh, not the dual, is at fault. Exactly one tet (cell 19,
/// corners 3, 7, 551, 305) is a flat sliver (volume 8e-17 against a longest edge near 0.5; every
/// other tet is above 1e-3 in `volume / edge^3`), and it holds vertex 3, the vertex of the
/// refused dual cell. The 4 unrepaired cells are the duals of its 4 corners.
#[test]
fn the_tet_mesh_has_one_flat_sliver_at_the_refused_cell() {
    let (pts, tets, m) = load(SLIVER);
    assert_eq!(tets.len(), 5857);
    let total: f64 = tets.iter().map(|t| tet_volume(&pts, t)).sum();
    assert!((total - 1.8).abs() <= 1e-12, "tet volume {total}"); // 3 x 3 x 0.2
    let slivers: Vec<usize> = (0..tets.len()).filter(|&i| quality(&pts, &tets[i]) < 1e-3).collect();
    assert_eq!(slivers, vec![19]);
    assert!(quality(&pts, &tets[19]) < 1e-14);
    assert_eq!(tets[19], [3, 7, 551, 305]);
    let _ = m;
}

/// `to_poly` of that mesh is refused with a typed error naming the sliver, not a generic
/// "not star-shaped" refusal.
#[test]
fn dualize_refuses_with_the_sliver_named() {
    let (_, _, m) = load(SLIVER);
    let e = dual_ref(&m, &PolyOptions::new(), &FixtureResolver).unwrap_err();
    let PolyError::SliverTet { cell, quality, at, count } = e.clone() else { panic!("{e:?}") };
    assert_eq!(cell, CellIx::new(19));
    assert!(quality < 1e-14, "{quality}");
    assert_eq!(count, 4);
    assert!(at.iter().all(|x| x.is_finite()));
    assert!(e.to_string().contains("tet 19 is a sliver"), "{e}");
    assert!(matches!(poly_error_to_op(e), sm_op_api::OpError::Failed(_)));
}

/// W5 OR-an: the current tet scheme's mesh of the same deck has no sliver, and `to_poly`
/// accepts it. The mesh is valid, and the total and per-region poly volumes equal the tet
/// volumes to 1e-12 (3 x 3 x 0.2 in all).
#[test]
fn current_tet_mesh_dualizes_with_volumes_equal_to_the_tets() {
    let d = SmshFile::parse(SMSH).unwrap().decode().unwrap();
    let (pts, tets, m) = load(SMSH);
    assert_eq!(tets.len(), 5855);
    assert!(sm_mesh_api::validate(&m).is_empty());
    let worst = tets.iter().map(|t| quality(&pts, t)).fold(f64::MAX, f64::min);
    assert!(worst > 1e-3, "tet quality {worst}");
    let mut want: std::collections::BTreeMap<EntityId, f64> = Default::default();
    for (c, t) in tets.iter().enumerate() {
        *want.entry(d.cell_class[c].entity).or_default() += tet_volume(&pts, t);
    }
    assert_eq!(want.len(), 2, "two regions");
    let total: f64 = want.values().sum();
    assert!((total - 1.8).abs() <= 1e-12, "tet volume {total}");

    let (p, rep) = dual_ref(&m, &PolyOptions::new(), &FixtureResolver).unwrap_or_else(|e| panic!("{e}"));
    assert!(sm_mesh_api::validate(&p).is_empty());
    assert!(sm_mesh_api::validate_geometry(&p, &sm_mesh_api::GeomTol::default()).is_empty());
    let vols = volumes(&p);
    assert!(vols.iter().all(|&v| v > 0.0));
    let sum: f64 = vols.iter().sum();
    assert!((sum - total).abs() <= 1e-12, "poly {sum} tets {total}");
    let mut got: std::collections::BTreeMap<EntityId, f64> = Default::default();
    for (c, v) in vols.iter().enumerate() {
        *got.entry(p.classification(sm_mesh_api::MeshEntityKind::Cell, c as u32).entity).or_default() += v;
    }
    assert_eq!(got.keys().collect::<Vec<_>>(), want.keys().collect::<Vec<_>>());
    for (k, w) in &want {
        assert!((got[k] - w).abs() <= 1e-12, "{k:?}: poly {} tets {w}", got[k]);
    }
    assert_eq!(rep.cells, vols.len());
    assert_eq!(vols.len(), 1636, "one cell per tet vertex");
}
