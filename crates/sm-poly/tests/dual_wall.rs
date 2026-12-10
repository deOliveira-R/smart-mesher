//! W5-DUAL-WALL: circumcentric dual of the L-prism after protection.
#![allow(missing_docs)]
mod common;
use common::*;
use sm_mesh_api::reference::ReferenceMesh;
use sm_mesh_api::{CellShape, GeomTol, MeshEntity, MeshEntityKind, MeshRead, SerialAlloc, TagValues, validate};
use sm_poly::{DualPoints, GENERATOR_TAGS, PolyOptions};
use sm_quality::{RT_PLANARITY_TOL, convexity_report};
use sm_scheme_tet::{SizeSpec, SurfaceInput, TetOptions, tetrahedralize};
use sm_testkit::meshes::{self, CellSpec};
use sm_testkit::surf3;

/// The L-prism (three unit squares, 1 thick, volume 3) with every unit facet split `n x n`,
/// alternating the diagonal so the surface has no preferred direction.
fn l_prism(n: usize) -> SurfaceInput {
    use std::collections::BTreeMap;
    let mut ix: BTreeMap<[i64; 3], u32> = BTreeMap::new();
    let mut points: Vec<[f64; 3]> = Vec::new();
    let mut node = |p: [i64; 3]| -> u32 {
        *ix.entry(p).or_insert_with(|| {
            points.push(p.map(|c| c as f64 / n as f64));
            (points.len() - 1) as u32
        })
    };
    let mut tris: Vec<[u32; 3]> = Vec::new();
    let nn = n as i64;
    let mut quad = |q: [[i64; 3]; 4], flip: bool, tris: &mut Vec<[u32; 3]>| {
        let v = q.map(&mut node);
        if flip {
            tris.push([v[0], v[1], v[3]]);
            tris.push([v[1], v[2], v[3]]);
        } else {
            tris.push([v[0], v[1], v[2]]);
            tris.push([v[0], v[2], v[3]]);
        }
    };
    // top (z = 1, +z normal) and bottom (z = 0, -z normal)
    for sq in [[0i64, 0], [1, 0], [0, 1]] {
        for i in 0..nn {
            for j in 0..nn {
                let (x, y) = (sq[0] * nn + i, sq[1] * nn + j);
                let flip = (i + j) % 2 == 1;
                let c = |x: i64, y: i64, z: i64| [x, y, z * nn];
                quad([c(x, y, 1), c(x + 1, y, 1), c(x + 1, y + 1, 1), c(x, y + 1, 1)], flip, &mut tris);
                quad([c(x, y, 0), c(x, y + 1, 0), c(x + 1, y + 1, 0), c(x + 1, y, 0)], flip, &mut tris);
            }
        }
    }
    let lp = [[0, 0], [1, 0], [2, 0], [2, 1], [1, 1], [1, 2], [0, 2], [0, 1]];
    for k in 0..8 {
        let (p, q) = (lp[k], lp[(k + 1) % 8]);
        let (dx, dy) = ((q[0] - p[0]), (q[1] - p[1]));
        for i in 0..nn {
            for j in 0..nn {
                let at = |s: i64, z: i64| [p[0] * nn + dx * s, p[1] * nn + dy * s, z];
                quad([at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)], (i + j) % 2 == 1, &mut tris);
            }
        }
    }
    let v = surf3::polyhedron_volume(&points, &tris);
    assert!((v - 3.0).abs() < 1e-12, "L-prism volume {v}");
    SurfaceInput { points, tris }
}

fn src(n: usize, h: f64, restore: bool) -> ReferenceMesh {
    let o = TetOptions { size: SizeSpec::Constant(h), protect_interior: true, restore_delaunay: restore, ..TetOptions::default() };
    let m = tetrahedralize(&l_prism(n), &o).unwrap();
    let cells: Vec<CellSpec> = m.tets.iter().map(|t| CellSpec::Template(CellShape::Tet, t.iter().map(|&v| v as usize).collect())).collect();
    meshes::build_mesh(&m.points, &cells, &mut SerialAlloc::new()).unwrap()
}

fn generators(m: &dyn MeshRead) -> Vec<[f64; 3]> {
    let col = |k: usize| match &m.tag(MeshEntityKind::Cell, GENERATOR_TAGS[k]).unwrap().values {
        TagValues::F64(v) => v.clone(),
        o => panic!("{o:?}"),
    };
    let (x, y, z) = (col(0), col(1), col(2));
    (0..x.len()).map(|i| [x[i], y[i], z[i]]).collect()
}

/// Generator on the reflex edge x = y = 1 of the L-prism.
fn on_reflex(p: [f64; 3]) -> bool {
    (p[0] - 1.0).abs() < 1e-9 && (p[1] - 1.0).abs() < 1e-9
}

fn circ() -> PolyOptions {
    PolyOptions::new().with_dual(DualPoints::Circumcentric)
}

/// Sum of tet volumes of the source (the dual must have exactly this volume).
fn tet_volume(s: &dyn MeshRead) -> f64 {
    sm_math::sum::sum_neumaier(&volumes(s))
}

/// CONFORM-B acceptance 5: protect + restore on the L-prism passes the strict gate but the
/// circumcentric dual was refused (`UnrepairedCell`). Classified: every cell the validator
/// rejected before the fix is a reflex-edge node (`n + 1` of them on an `n`-split prism); the fix
/// cuts the L-shaped bisector faces between them and the result validates.
#[test]
fn l_prism_after_protect_builds_valid_circumcentric_dual() {
    for (n, h) in [(3, 0.3), (4, 0.25), (5, 0.2)] {
        let s = src(n, h, true);
        let o = circ();
        // step 1: classify the cells that fail without the fix (the ungated hook skips the fix)
        let (raw, raw_rep) = sm_poly::with_ungated_circumcentric(|| dual_ref(&s, &o, &PairResolver)).unwrap();
        assert_eq!(raw_rep.star_split_faces, 0, "the hook runs no fix");
        let g = generators(&raw);
        let bad: Vec<usize> = sm_mesh_api::validate_geometry(&raw, &GeomTol::default())
            .iter()
            .filter_map(|v| match v.entity {
                Some(MeshEntity::Cell(c)) => Some(c.get()),
                _ => None,
            })
            .collect();
        assert_eq!(bad.len(), n + 1, "n = {n}: one failing cell per reflex-edge node");
        assert!(bad.iter().all(|&c| on_reflex(g[c])), "n = {n}: failing cells are reflex-edge nodes");
        // step 2: the default circumcentric path now succeeds
        let (m, rep) = dual_ref(&s, &o, &PairResolver).unwrap_or_else(|e| panic!("n = {n}: {e}"));
        assert_eq!(rep.star_split_faces, n, "one L-shaped bisector face per reflex-edge segment: {rep:?}");
        assert!(validate(&m).is_empty());
        assert!(sm_mesh_api::validate_geometry(&m, &GeomTol::default()).is_empty());
        assert_eq!(m.count(MeshEntityKind::Cell), raw.count(MeshEntityKind::Cell), "cells are not split");
        // volumes: the tet volume, the analytic L-prism volume 3, and per cell positive
        let (vt, vd) = (tet_volume(&s), tet_volume(&m));
        assert!((vt - 3.0).abs() < 1e-12 && ((vd - vt) / vt).abs() < 1e-12, "n = {n}: tets {vt} dual {vd}");
        assert!(volumes(&m).iter().all(|&v| v > 0.0));
        // reflex-edge cells are accepted non-convex and counted; everything else is convex
        let cc = sm_poly::convexity_by_wall_class(&s, &m, sm_poly::REFLEX_DEG_DEFAULT, RT_PLANARITY_TOL).expect("generator tags");
        let rep_cv = convexity_report(&m, RT_PLANARITY_TOL);
        assert_eq!(cc.reflex_edge.cells, n + 1);
        assert_eq!(cc.reflex_edge.convex, 0, "every reflex-edge cell is L-shaped");
        assert_eq!(rep_cv.cells - rep_cv.convex, n + 1, "non-convex cells are exactly the reflex-edge cells");
    }
}

/// The fix is failure-path only: a mesh that needs none reports 0 and a Kuhn block is unchanged.
#[test]
fn convex_domain_needs_no_cut() {
    let f = meshes::tet_block([3, 3, 3], [1.0; 3]).unwrap();
    let (_, rep) = dual_ref(&f.mesh, &circ(), &sm_poly::VertexClassResolver).unwrap();
    assert_eq!(rep.star_split_faces, 0);
}

/// Bit-identical output across runs and thread counts.
#[test]
fn l_prism_dual_is_deterministic() {
    let s = src(4, 0.25, true);
    let run = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| {
            let (m, rep) = dual_prod(&s, &circ(), &PairResolver).unwrap();
            (sm_mesh_api::topology_hash(&m), sm_mesh_api::geometry_hash(&m), rep.star_split_faces)
        })
    };
    let h = sm_testkit::determinism::check(2, 4, run).unwrap();
    assert!(h.2 > 0);
}
