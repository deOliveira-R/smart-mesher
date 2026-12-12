//! W5-TR-MEASURE: encroached wall triangles, reflex wall edges, interface non-Delaunay faces,
//! whole-region circumcentres, and dual convexity by wall class. Analytic fixtures first.
#![allow(missing_docs)]

use crate::common;

use common::*;
use sm_mesh_api::{CellIx, CellShape, FaceIx, MeshEntityKind, MeshRead, SerialAlloc, VertexIx};
use sm_poly::{
    DualEligibility, DualPoints, MeasureOptions, PolyOptions, REFLEX_DEG_DEFAULT, VertexClassResolver, convexity_by_wall_class,
    dual_eligibility, dual_eligibility_with, encroached_wall_triangles, reflex_wall_edges,
};
use sm_quality::RT_PLANARITY_TOL;
use sm_testkit::determinism::check;
use sm_testkit::meshes::{self, CellSpec, build_mesh, build_mesh_volumes};

const S3: f64 = 1.732_050_807_568_877_2;

/// One tet: equilateral triangle T of side 1 in z = 0 (vertices 0..3) and the apex above its
/// circumcentre at height `h`.
fn tet_over_triangle(h: f64) -> sm_mesh_api::reference::ReferenceMesh {
    let pts = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.5, S3 / 2.0, 0.0], [0.5, S3 / 6.0, h]];
    build_mesh(&pts, &[CellSpec::Template(CellShape::Tet, vec![0, 1, 2, 3])], &mut SerialAlloc::new()).unwrap()
}

fn face_of(m: &dyn MeshRead, verts: [usize; 3]) -> FaceIx {
    let want: Vec<usize> = {
        let mut v = verts.to_vec();
        v.sort_unstable();
        v
    };
    (0..m.count(MeshEntityKind::Face))
        .map(FaceIx::new)
        .find(|&f| {
            let mut v: Vec<usize> = m.face_vertices(f).iter().map(|x| x.get()).collect();
            v.sort_unstable();
            v == want
        })
        .expect("face")
}

#[test]
fn single_tet_encroachment_matches_the_analytic_gabriel_test() {
    // Base T has circumradius 1/sqrt(3) = 0.577; the apex at height 0.1 is inside its diametral ball.
    let m = tet_over_triangle(0.1);
    let t = face_of(&m, [0, 1, 2]);
    assert_eq!(encroached_wall_triangles(&m), vec![(t, VertexIx::new(3))]);
    let e = dual_eligibility(&m).unwrap();
    assert_eq!((e.wall_triangles, e.encroached_wall_triangles, e.encroached_near_ties), (4, 1, 0));
    // The lateral faces are obtuse at the apex; the opposite corner is outside their diametral ball.
    // At h = 1/sqrt(3) + 0.1 the base is not encroached either, so nothing is.
    let far = tet_over_triangle(1.0 / S3 + 0.1);
    assert!(encroached_wall_triangles(&far).is_empty());
    let e = dual_eligibility(&far).unwrap();
    assert_eq!((e.wall_triangles, e.encroached_wall_triangles), (4, 0));
    // Lateral circumradius at h = 0.1 + 1/sqrt(3): hand value 0.538 (face A,B,P with A=(0,0,0), B=(1,0,0),
    // P=(.5,.2887,.6774)); the opposite corner C is 0.81 from its circumcentre.
    let d = |p: [f64; 3], q: [f64; 3]| ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
    let (a, b, p) = ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.5, S3 / 6.0, 1.0 / S3 + 0.1]);
    let (ab, ap, bp) = (d(a, b), d(a, p), d(b, p));
    let area = 0.5 * ab * (ap * ap - 0.25).sqrt();
    let r = ab * ap * bp / (4.0 * area);
    assert!((r - 0.538).abs() < 1e-3, "lateral circumradius {r}");
}

#[test]
fn kuhn_block_has_only_cospherical_ties_and_no_encroachment() {
    let f = meshes::tet_block([3, 3, 3], [1.0; 3]).unwrap();
    let e = dual_eligibility(&f.mesh).unwrap();
    // 6 faces x 9 squares x 2 triangles
    assert_eq!(e.wall_triangles, 108);
    assert_eq!(e.encroached_wall_triangles, 0);
    assert!(e.encroached_near_ties > 0, "cospherical corners are ties, not encroachers");
    assert_eq!((e.reflex_wall_edges, e.interface_non_delaunay_faces), (0, 0));
    assert_eq!((e.non_delaunay_faces, e.outside_circumcentres, e.outside_circumcentres_domain), (0, 0, 0));
}

/// Brute force over all node/wall-triangle pairs with the same tolerance rule.
fn brute_force(m: &dyn MeshRead) -> Vec<(FaceIx, VertexIx)> {
    let co = m.coords();
    let p = |v: VertexIx| [co.x[v.get()], co.y[v.get()], co.z[v.get()]];
    let mut out = Vec::new();
    for f in 0..m.count(MeshEntityKind::Face) {
        let f = FaceIx::new(f);
        let fv = m.face_vertices(f);
        let wall = match m.face_right(f) {
            None => true,
            Some(r) => {
                m.classification(MeshEntityKind::Cell, m.face_left(f).get() as u32).entity
                    != m.classification(MeshEntityKind::Cell, r.get() as u32).entity
            }
        };
        if !wall || fv.len() != 3 {
            continue;
        }
        let (a, b, c) = (p(fv[0]), p(fv[1]), p(fv[2]));
        let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let nn: f64 = n.iter().map(|x| x * x).sum();
        let (uu, vv): (f64, f64) = (u.iter().map(|x| x * x).sum(), v.iter().map(|x| x * x).sum());
        let w = [uu * v[0] - vv * u[0], uu * v[1] - vv * u[1], uu * v[2] - vv * u[2]];
        let wn = [w[1] * n[2] - w[2] * n[1], w[2] * n[0] - w[0] * n[2], w[0] * n[1] - w[1] * n[0]];
        let o = wn.map(|x| x / (2.0 * nn));
        let r2: f64 = o.iter().map(|x| x * x).sum();
        let c0 = [a[0] + o[0], a[1] + o[1], a[2] + o[2]];
        let best = (0..co.x.len())
            .filter(|&v| !fv.contains(&VertexIx::new(v)))
            .map(|v| (v, (0..3).map(|k| (p(VertexIx::new(v))[k] - c0[k]).powi(2)).sum::<f64>()))
            .filter(|&(_, d2)| d2 < r2 - 1e-12 * r2)
            .min_by(|x, y| x.1.total_cmp(&y.1).then(x.0.cmp(&y.0)));
        if let Some((v, _)) = best {
            out.push((f, VertexIx::new(v)));
        }
    }
    out
}

#[test]
fn encroachment_equals_brute_force_on_warped_and_two_region_meshes() {
    for (name, f) in [
        ("warped", meshes::tet_block_warped([5, 5, 5], [1.0; 3], 0.3).unwrap()),
        ("two_volumes", meshes::tet_block_two_volumes([4, 3, 3], [1.0, 0.5, 0.25], 2).unwrap()),
        ("lshape", meshes::tet_lshape(2, 1.0).unwrap()),
    ] {
        let got = encroached_wall_triangles(&f.mesh);
        assert_eq!(got, brute_force(&f.mesh), "{name}");
        println!("{name}: {} encroached of {}", got.len(), dual_eligibility(&f.mesh).unwrap().wall_triangles);
    }
}

fn two_tet_regions(d1: [f64; 3], d2: [f64; 3], vols: [u64; 2]) -> sm_mesh_api::reference::ReferenceMesh {
    let pts = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], d1, d2];
    let cells =
        [(CellSpec::Template(CellShape::Tet, vec![0, 1, 2, 3]), vols[0]), (CellSpec::Template(CellShape::Tet, vec![0, 2, 1, 4]), vols[1])];
    build_mesh_volumes(&pts, &cells, &mut SerialAlloc::new()).unwrap()
}

#[test]
fn interface_faces_and_cross_interface_encroachment() {
    // Same geometry as the single-region non-Delaunay pair of `measure.rs`: face (0,1,2) is non
    // Delaunay (d2 inside the circumsphere of tet 0).
    let (d1, d2) = ([0.2, 0.2, -1.0], [0.2, 0.2, 0.1]);
    let one = dual_eligibility(&two_tet_regions(d1, d2, [1, 1])).unwrap();
    assert_eq!((one.non_delaunay_faces, one.interface_non_delaunay_faces), (1, 0));
    let m = two_tet_regions(d1, d2, [1, 2]);
    let two = dual_eligibility(&m).unwrap();
    assert_eq!((two.non_delaunay_faces, two.interface_non_delaunay_faces), (1, 1));
    // the interface triangle is a wall now; node 4 (other region's apex) is inside its diametral
    // ball (circumcentre (.5,.5,0), r^2 = .5, d^2 = .19)
    assert_eq!(two.wall_triangles, 7);
    let list = encroached_wall_triangles(&m);
    assert!(list.contains(&(face_of(&m, [0, 1, 2]), VertexIx::new(4))), "{list:?}");
    // one region: the shared face is not a wall and is not tested
    assert_eq!(dual_eligibility(&two_tet_regions(d1, d2, [1, 1])).unwrap().wall_triangles, 6);
}

/// Prisms over a planar triangulation, three tets each, split by the lowest-index rule so that
/// neighbouring prisms agree on the diagonal of their shared side quad.
fn prism_tets(tri: [usize; 3], top: &dyn Fn(usize) -> usize, pts: &[[f64; 3]]) -> Vec<CellSpec> {
    let mut t = tri;
    t.sort_unstable();
    let [i, j, k] = t;
    let (i2, j2, k2) = (top(i), top(j), top(k));
    [[i, j, k, k2], [i, j, j2, k2], [i, i2, j2, k2]]
        .into_iter()
        .map(|mut c| {
            let v = |a: usize, b: usize| [0, 1, 2].map(|q| pts[b][q] - pts[a][q]);
            let (u, w, x) = (v(c[0], c[1]), v(c[0], c[2]), v(c[0], c[3]));
            let det = u[0] * (w[1] * x[2] - w[2] * x[1]) - u[1] * (w[0] * x[2] - w[2] * x[0]) + u[2] * (w[0] * x[1] - w[1] * x[0]);
            if det < 0.0 {
                c.swap(2, 3);
            }
            CellSpec::Template(CellShape::Tet, c.to_vec())
        })
        .collect()
}

/// One layer (z in [0, 0.5]) of a washer (regular `n`-gon hole of radius 1, outer `n`-gon of
/// radius 2, region 1) around a plug filling the hole (region 2).
fn washer_plug(n: usize) -> sm_mesh_api::reference::ReferenceMesh {
    let ring = |r: f64, i: usize| {
        let a = 2.0 * std::f64::consts::PI * i as f64 / n as f64;
        (r * a.cos(), r * a.sin())
    };
    let mut bottom: Vec<(f64, f64)> = Vec::new();
    bottom.extend((0..n).map(|i| ring(1.0, i))); // 0..n inner
    bottom.extend((0..n).map(|i| ring(2.0, i))); // n..2n outer
    bottom.push((0.0, 0.0)); // 2n centre
    let nb = bottom.len();
    let mut pts: Vec<[f64; 3]> = bottom.iter().map(|p| [p.0, p.1, 0.0]).collect();
    pts.extend(bottom.iter().map(|p| [p.0, p.1, 0.5]));
    let top = move |v: usize| v + nb;
    let mut cells: Vec<(CellSpec, u64)> = Vec::new();
    for i in 0..n {
        let i1 = (i + 1) % n;
        for tri in [[i, n + i, n + i1], [i, n + i1, i1]] {
            cells.extend(prism_tets(tri, &top, &pts).into_iter().map(|c| (c, 1)));
        }
        cells.extend(prism_tets([2 * n, i, i1], &top, &pts).into_iter().map(|c| (c, 2)));
    }
    build_mesh_volumes(&pts, &cells, &mut SerialAlloc::new()).unwrap()
}

#[test]
fn slab_with_a_regular_36_gon_hole_has_36_reflex_wall_edges_of_190_degrees() {
    let m = washer_plug(36);
    // one z layer: every hole edge is a single vertical segment
    let r = reflex_wall_edges(&m, REFLEX_DEG_DEFAULT);
    assert_eq!(r.len(), 36, "{r:?}");
    let slab = r[0].region;
    for e in &r {
        assert_eq!(e.region, slab, "only the slab is reflex");
        assert!((e.angle_deg - 190.0).abs() < 1e-9, "{e:?}");
        // vertical: same (x, y), z apart by the layer height
        let co = m.coords();
        let (a, b) = (e.edge[0].get(), e.edge[1].get());
        assert!((co.x[a] - co.x[b]).abs() < 1e-15 && (co.y[a] - co.y[b]).abs() < 1e-15);
        assert!((co.x[a].hypot(co.y[a]) - 1.0).abs() < 1e-12, "on the hole");
    }
    let e = dual_eligibility(&m).unwrap();
    assert_eq!(e.reflex_wall_edges, 36);
    // threshold option: 189 keeps them, 191 drops them (and the plug's 170 never counts)
    assert_eq!(dual_eligibility_with(&m, &MeasureOptions::default().with_reflex_deg(189.0)).unwrap().reflex_wall_edges, 36);
    assert_eq!(dual_eligibility_with(&m, &MeasureOptions::default().with_reflex_deg(191.0)).unwrap().reflex_wall_edges, 0);
}

#[test]
fn l_prism_has_one_reflex_pair_per_segment_of_the_reflex_line() {
    for (mm, segments) in [(1u32, 1usize), (2, 2), (3, 3)] {
        let f = meshes::tet_lshape(mm, 1.0).unwrap();
        let r = reflex_wall_edges(&f.mesh, REFLEX_DEG_DEFAULT);
        assert_eq!(r.len(), segments, "m = {mm}");
        for e in &r {
            assert!((e.angle_deg - 270.0).abs() < 1e-9, "{e:?}");
        }
    }
}

#[test]
fn region_walk_finds_circumcentres_that_leave_through_another_tets_wall() {
    // Two thin tets glued on a base face: each circumcentre lies far beyond the other tet's
    // lateral wall, so the own-wall count can miss it while the region count cannot.
    let m = two_tet_regions([0.2, 0.2, 0.1], [0.2, 0.2, -0.1], [1, 1]);
    let e = dual_eligibility(&m).unwrap();
    assert!(e.outside_circumcentres_domain >= e.outside_circumcentres);
    assert_eq!(e.outside_circumcentres_domain, 2, "{e:?}");
}

#[test]
fn domain_count_is_at_least_the_own_wall_count_everywhere() {
    for (name, f) in [
        ("tet_block", meshes::tet_block([3, 3, 3], [1.0; 3]).unwrap()),
        ("warped", meshes::tet_block_warped([6, 6, 6], [1.0; 3], 0.3).unwrap()),
        ("two_volumes", meshes::tet_block_two_volumes([4, 2, 2], [1.0; 3], 2).unwrap()),
        ("lshape", meshes::tet_lshape(2, 1.0).unwrap()),
    ] {
        let e: DualEligibility = dual_eligibility(&f.mesh).unwrap();
        assert!(e.outside_circumcentres_domain >= e.outside_circumcentres, "{name}: {e:?}");
        assert!(e.interface_non_delaunay_faces <= e.non_delaunay_faces, "{name}: {e:?}");
        println!(
            "{name}: outside {} domain {} nonDel {} interfaceNonDel {} enc {}/{} ties {} reflex {}",
            e.outside_circumcentres,
            e.outside_circumcentres_domain,
            e.non_delaunay_faces,
            e.interface_non_delaunay_faces,
            e.encroached_wall_triangles,
            e.wall_triangles,
            e.encroached_near_ties,
            e.reflex_wall_edges
        );
    }
    let kuhn = dual_eligibility(&meshes::tet_block([3, 3, 3], [1.0; 3]).unwrap().mesh).unwrap();
    assert_eq!((kuhn.outside_circumcentres, kuhn.outside_circumcentres_domain), (0, 0));
    let one = dual_eligibility(&meshes::tet_block([3, 3, 3], [1.0; 3]).unwrap().mesh).unwrap();
    assert_eq!(one.interface_non_delaunay_faces, 0);
}

#[test]
fn wall_node_and_interior_cells_partition_the_circumcentric_kuhn_dual() {
    let f = meshes::tet_block([4, 4, 4], [1.0; 3]).unwrap();
    let (d, _) = dual_ref(&f.mesh, &PolyOptions::new().with_dual(DualPoints::Circumcentric), &VertexClassResolver).unwrap();
    let g = convexity_by_wall_class(&f.mesh, &d, REFLEX_DEG_DEFAULT, RT_PLANARITY_TOL).expect("generator tags");
    let nc = d.count(MeshEntityKind::Cell);
    assert_eq!(nc, 125);
    assert_eq!(g.wall_node.cells + g.interior.cells, nc);
    // lattice nodes: 5^3 total, 3^3 strictly inside
    assert_eq!((g.interior.cells, g.wall_node.cells), (27, 98));
    assert!(g.interior.max_convexity <= 1e-12, "{g:?}");
    assert_eq!(g.interior.convex, g.interior.cells);
    assert_eq!(g.reflex_edge.cells, 0);
    // a source that is not the generator mesh is refused
    let other = meshes::tet_block([2, 2, 2], [1.0; 3]).unwrap();
    assert!(convexity_by_wall_class(&other.mesh, &d, REFLEX_DEG_DEFAULT, RT_PLANARITY_TOL).is_none());
    let _ = CellIx::new(0);
}

#[test]
fn measures_are_bit_identical_across_thread_counts() {
    let f = meshes::tet_block_warped([14, 14, 14], [1.0; 3], 0.3).unwrap();
    assert!(f.mesh.count(MeshEntityKind::Cell) > 4096, "more than one chunk");
    let run = |t: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(t).build().unwrap();
        pool.install(|| {
            (
                serde_json::to_string(&dual_eligibility(&f.mesh).unwrap()).unwrap(),
                encroached_wall_triangles(&f.mesh),
                reflex_wall_edges(&f.mesh, 150.0).iter().map(|r| (r.edge, r.angle_deg.to_bits())).collect::<Vec<_>>(),
            )
        })
    };
    check(2, 4, run).unwrap();
    let ambient = (
        serde_json::to_string(&dual_eligibility(&f.mesh).unwrap()).unwrap(),
        encroached_wall_triangles(&f.mesh),
        reflex_wall_edges(&f.mesh, 150.0).iter().map(|r| (r.edge, r.angle_deg.to_bits())).collect::<Vec<_>>(),
    );
    assert_eq!(ambient, run(1));
}

/// Brute force: the tets whose circumcentre lies in no tet of their own region (closed tets,
/// barycentric slack 1e-9).
fn brute_outside_region(m: &dyn MeshRead) -> usize {
    let co = m.coords();
    let nc = m.count(MeshEntityKind::Cell);
    let tets: Vec<([[f64; 3]; 4], sm_core::EntityId)> = (0..nc)
        .map(|c| {
            let k = m.cell_corners(CellIx::new(c)).unwrap();
            (
                [0, 1, 2, 3].map(|i| [co.x[k[i].get()], co.y[k[i].get()], co.z[k[i].get()]]),
                m.classification(MeshEntityKind::Cell, c as u32).entity,
            )
        })
        .collect();
    let det = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| {
        a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])
    };
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let bary = |t: &[[f64; 3]; 4], q: [f64; 3]| {
        let (b, c, d, x) = (sub(t[1], t[0]), sub(t[2], t[0]), sub(t[3], t[0]), sub(q, t[0]));
        let v = det(b, c, d);
        [det(x, c, d) / v, det(b, x, d) / v, det(b, c, x) / v]
    };
    let mut out = 0;
    for (t, reg) in &tets {
        let (b, c, d) = (sub(t[1], t[0]), sub(t[2], t[0]), sub(t[3], t[0]));
        let k = 1.0 / (2.0 * det(b, c, d));
        let (cd, db, bc) = (cross(c, d), cross(d, b), cross(b, c));
        let q: [f64; 3] = [0, 1, 2].map(|i| t[0][i] + (dot(b, b) * cd[i] + dot(c, c) * db[i] + dot(d, d) * bc[i]) * k);
        let inside = tets.iter().filter(|(_, r)| r == reg).any(|(u, _)| {
            let w = bary(u, q);
            let w0 = 1.0 - w[0] - w[1] - w[2];
            w.iter().all(|&x| x > -1e-9) && w0 > -1e-9
        });
        out += usize::from(!inside);
    }
    out
}

#[test]
fn region_count_equals_a_brute_force_point_location() {
    for (name, f) in [
        ("warped", meshes::tet_block_warped([5, 5, 5], [1.0; 3], 0.3).unwrap().mesh),
        ("warped2", meshes::tet_block_warped([4, 4, 4], [1.0; 3], 0.45).unwrap().mesh),
        ("lshape", meshes::tet_lshape(2, 1.0).unwrap().mesh),
        ("thin", two_tet_regions([0.2, 0.2, 0.1], [0.2, 0.2, -0.1], [1, 1])),
        ("thin_regions", two_tet_regions([0.2, 0.2, 0.1], [0.2, 0.2, -0.1], [1, 2])),
    ] {
        let e = dual_eligibility(&f).unwrap();
        println!("{name}: walk {} brute {} own-wall {}", e.outside_circumcentres_domain, brute_outside_region(&f), e.outside_circumcentres);
        assert_eq!(e.outside_circumcentres_domain, brute_outside_region(&f), "{name}");
    }
}

#[test]
fn poly_stats_json_carries_the_new_fields() {
    let m = tet_over_triangle(0.1);
    let j = serde_json::to_value(sm_poly::poly_stats(&m)).unwrap();
    let e = &j["dual_eligibility"];
    for k in [
        "wall_triangles",
        "encroached_wall_triangles",
        "encroached_near_ties",
        "reflex_wall_edges",
        "interface_non_delaunay_faces",
        "outside_circumcentres_domain",
    ] {
        assert!(e.get(k).is_some(), "{k} missing in {e}");
    }
    assert_eq!(e["encroached_wall_triangles"], 1);
    // an old JSON without the fields still reads
    let old =
        r#"{"tets":1,"interior_faces":0,"non_delaunay_faces":0,"outside_circumcentres":0,"non_delaunay_share":0.0,"outside_share":0.0}"#;
    assert_eq!(serde_json::from_str::<DualEligibility>(old).unwrap().wall_triangles, 0);
}

/// Cost of the new measures: `cargo test -p sm-poly --release --test it wall:: -- --ignored --nocapture`.
#[test]
#[ignore = "timing table for the report; prints, asserts nothing"]
fn measurement_cost() {
    let f = meshes::tet_block_warped([40, 40, 40], [1.0; 3], 0.15).unwrap();
    let t = std::time::Instant::now();
    let e = dual_eligibility(&f.mesh).unwrap();
    println!(
        "tets {} walls {} enc {} ties {} reflex {} domain {} in {:?}",
        e.tets,
        e.wall_triangles,
        e.encroached_wall_triangles,
        e.encroached_near_ties,
        e.reflex_wall_edges,
        e.outside_circumcentres_domain,
        t.elapsed()
    );
}
