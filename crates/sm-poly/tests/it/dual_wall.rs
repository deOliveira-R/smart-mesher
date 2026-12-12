//! W5-DUAL-WALL: circumcentric dual of the L-prism after protection.
#![allow(missing_docs)]
use crate::common;
use common::*;
use sm_mesh_api::VertexIx;
use sm_mesh_api::reference::ReferenceMesh;
use sm_mesh_api::{CellShape, GeomTol, MeshEntity, MeshEntityKind, MeshRead, SerialAlloc, TagValues, validate};
use sm_poly::{ClassCounts, DualCellClass, DualPoints, GENERATOR_TAGS, PolyError, PolyOptions, classify_dual_cells};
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

// ---- the unstructured L-prism (the real pipeline) ----

const H03: &str = include_str!("../data/lprism_h0p3.txt");
const H02: &str = include_str!("../data/lprism_h0p2.txt");
const H022: &str = include_str!("../data/lprism_h0p22.txt");

/// The tet mesh of a dumped L-prism (see the header of the data files): unstructured trimesh
/// walls, CONFORM `protect`, as `mesh.to_poly` sees it.
fn dumped(text: &str) -> ReferenceMesh {
    let mut it = text.lines().filter(|l| !l.starts_with('#'));
    let hd: Vec<usize> = it.next().unwrap().split(' ').map(|x| x.parse().unwrap()).collect();
    let mut row = || -> Vec<f64> { it.next().unwrap().split(' ').map(|x| x.parse().unwrap()).collect() };
    let pts: Vec<[f64; 3]> = (0..hd[0])
        .map(|_| {
            let v = row();
            [v[0], v[1], v[2]]
        })
        .collect();
    let cells: Vec<CellSpec> =
        (0..hd[1]).map(|_| CellSpec::Template(CellShape::Tet, row().iter().map(|&x| x as usize).collect())).collect();
    meshes::build_mesh(&pts, &cells, &mut SerialAlloc::new()).unwrap()
}

/// Class counts of the cells the validator rejects in `raw` (a dual built without the repair).
fn failing_classes(src: &ReferenceMesh, raw: &ReferenceMesh) -> ClassCounts {
    let g = generators(raw);
    let co = src.coords();
    let by_pos: std::collections::BTreeMap<[u64; 3], usize> =
        (0..co.x.len()).map(|v| ([co.x[v].to_bits(), co.y[v].to_bits(), co.z[v].to_bits()], v)).collect();
    let nodes: Vec<VertexIx> = sm_mesh_api::validate_geometry(raw, &GeomTol::default())
        .iter()
        .filter_map(|v| match v.entity {
            Some(MeshEntity::Cell(c)) => Some(c.get()),
            _ => None,
        })
        .map(|c| VertexIx::new(by_pos[&g[c].map(f64::to_bits)]))
        .collect();
    ClassCounts::of(&classify_dual_cells(src, &nodes))
}

/// OR-am step 1 on the real setup: the cells that fail before the repair, by class. These match
/// an independent classification of the same meshes (4 reflex, 4 wall-edge, 24 wall-face at
/// h = 0.3; 2, 10, 33 at h = 0.2).
#[test]
fn unstructured_l_prism_failing_cells_by_class() {
    for (text, tets, cells, want) in [
        (H03, 1013, 284, ClassCounts { reflex_edge: 4, wall_edge: 4, wall_face: 24, ..Default::default() }),
        (H02, 1747, 446, ClassCounts { reflex_edge: 2, wall_edge: 10, wall_face: 33, ..Default::default() }),
    ] {
        let s = dumped(text);
        assert_eq!(s.count(MeshEntityKind::Cell), tets);
        let (raw, _) = sm_poly::with_ungated_circumcentric(|| dual_ref(&s, &circ(), &PairResolver)).unwrap();
        assert_eq!(raw.count(MeshEntityKind::Cell), cells);
        assert_eq!(failing_classes(&s, &raw), want, "{tets} tets");
    }
}

/// OR-am step 2: the failure path repairs the plain wall-face and wall-edge cells and the
/// reflex cells. The result is valid, its volume is the tet volume (and the analytic L-prism
/// volume 3) to 1e-12, no cell is split, and the only non-convex cells are the reflex-edge ones.
/// `h = 0.22` also needs the near-weld pass (two dual points that differ in the last bits).
#[test]
fn unstructured_l_prism_builds_valid_circumcentric_dual() {
    for (text, cells, welds, spikes, cuts, reflex) in [(H02, 446, 0, 31, 1, 6), (H022, 746, 1, 26, 2, 6)] {
        let s = dumped(text);
        let (m, rep) = dual_ref(&s, &circ(), &PairResolver).unwrap_or_else(|e| panic!("{cells} cells: {e}"));
        assert_eq!(m.count(MeshEntityKind::Cell), cells);
        assert_eq!((rep.star_split_faces, rep.spike_points), (cuts, spikes), "{rep:?}");
        assert_eq!(rep.near_welded_points > 0, welds > 0, "{rep:?}");
        assert!(validate(&m).is_empty());
        assert!(sm_mesh_api::validate_geometry(&m, &GeomTol::default()).is_empty());
        let (vt, vd) = (tet_volume(&s), tet_volume(&m));
        assert!((vt - 3.0).abs() < 1e-12 && ((vd - vt) / vt).abs() < 1e-12, "tets {vt} dual {vd}");
        assert!(volumes(&m).iter().all(|&v| v > 0.0));
        let cc = sm_poly::convexity_by_wall_class(&s, &m, sm_poly::REFLEX_DEG_DEFAULT, RT_PLANARITY_TOL).expect("generator tags");
        let cv = convexity_report(&m, RT_PLANARITY_TOL);
        assert_eq!(cc.reflex_edge.cells, reflex, "nodes on the reflex edge (both ends and the nodes between)");
        assert_eq!(cv.cells - cv.convex, cc.reflex_edge.cells - cc.reflex_edge.convex, "non-convex cells are reflex-edge cells");
    }
}

/// h = 0.3: one cell is left, the L-shaped cell at the end of the reflex edge whose centroid is
/// on the void side of a wall plane (no face edit can fix that). The refusal names its class.
#[test]
fn unstructured_l_prism_end_of_reflex_edge_is_refused_with_its_class() {
    let s = dumped(H03);
    let Err(e) = dual_ref(&s, &circ(), &PairResolver) else { panic!("expected a refusal") };
    let PolyError::UnrepairedCell { vertex, class, by_class, count, at, .. } = &e else { panic!("{e}") };
    assert_eq!((*class, *count), (DualCellClass::ReflexEdge, 1));
    assert_eq!(*by_class, ClassCounts { reflex_edge: 1, ..Default::default() });
    // the node is the bottom end of the reflex edge: (0, 0, -1/2)
    let co = s.coords();
    let v = vertex.get();
    assert_eq!([co.x[v], co.y[v], co.z[v]], [0.0, 0.0, -0.5]);
    assert!(at.iter().all(|c| c.abs() < 0.5));
    assert!(e.to_string().contains("reflex-edge node"), "{e}");
}

/// Bit-identical output across runs and thread counts on the unstructured prism.
#[test]
fn unstructured_l_prism_dual_is_deterministic() {
    let s = dumped(H022);
    let run = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| {
            let (m, rep) = dual_prod(&s, &circ(), &PairResolver).unwrap();
            (sm_mesh_api::topology_hash(&m), sm_mesh_api::geometry_hash(&m), rep.near_welded_points, rep.spike_points)
        })
    };
    let h = sm_testkit::determinism::check(2, 4, run).unwrap();
    assert!(h.2 > 0 && h.3 > 0);
}

/// Measurement, not asserted (`--nocapture`): quality of the repaired duals.
#[test]
fn unstructured_l_prism_measurement() {
    for text in [H02, H022] {
        let s = dumped(text);
        let (m, rep) = dual_ref(&s, &circ(), &PairResolver).unwrap();
        let geom = sm_quality::fv_geometry(&m).unwrap();
        let col = sm_quality::fv_compute(&m, &geom, &[sm_quality::FvMetric::NonOrthogonality]).unwrap();
        let no = col[0].values.iter().copied().filter(|v| v.is_finite()).fold(0.0f64, f64::max);
        let cv = convexity_report(&m, RT_PLANARITY_TOL);
        eprintln!(
            "tets {} cells {} points {} min vol {:e} nonplanarity {:e} nonconvex {}/{} max non-orth {no:.3} deg; {rep:?}",
            s.count(MeshEntityKind::Cell),
            rep.cells,
            rep.points,
            rep.min_cell_volume,
            rep.max_nonplanarity,
            cv.cells - cv.convex,
            cv.cells
        );
    }
}
