//! W5-TR-CONFORM-C: protection of the input triangles from interior points
//! (`protect_interior`). Judge: a brute-force Gabriel test over the scheme's own output, written
//! here with no code from the crate under test.

use crate::common;
use common::*;
use core::hash::Hasher;
use sm_scheme_tet::{SizeSpec, SurfaceInput, TetMesh, TetOptions, tetrahedralize};
use sm_testkit::determinism::{self, Fnv};
use sm_testkit::surf3;

fn tube(r_out: f64, r_in: Option<f64>, n: u32, nz: u32, h: f64) -> SurfaceInput {
    let mut pts: Vec<[f64; 3]> = Vec::new();
    let mut tris: Vec<[u32; 3]> = Vec::new();
    let ang = |i: u32| 2.0 * core::f64::consts::PI * f64::from(i % n) / f64::from(n);
    let ring = |pts: &mut Vec<[f64; 3]>, r: f64, z: f64| -> u32 {
        let base = pts.len() as u32;
        for i in 0..n {
            pts.push([r * ang(i).cos(), r * ang(i).sin(), z]);
        }
        base
    };
    let side = |pts: &mut Vec<[f64; 3]>, tris: &mut Vec<[u32; 3]>, r: f64, flip: bool| -> (u32, u32) {
        let first = pts.len() as u32;
        for k in 0..=nz {
            ring(pts, r, -h / 2.0 + h * f64::from(k) / f64::from(nz));
        }
        for k in 0..nz {
            for i in 0..n {
                let (b0, b1) = (first + k * n + i, first + k * n + (i + 1) % n);
                let (t0, t1) = (b0 + n, b1 + n);
                if flip {
                    tris.push([b0, t1, b1]);
                    tris.push([b0, t0, t1]);
                } else {
                    tris.push([b0, b1, t1]);
                    tris.push([b0, t1, t0]);
                }
            }
        }
        (first, first + nz * n)
    };
    let (ob, ot) = side(&mut pts, &mut tris, r_out, false);
    // `up`: cap with outward normal +z.
    let strip = |tris: &mut Vec<[u32; 3]>, o: u32, inner: u32, up: bool| {
        for i in 0..n {
            let (o0, o1, i0, i1) = (o + i, o + (i + 1) % n, inner + i, inner + (i + 1) % n);
            if up {
                tris.push([o0, o1, i1]);
                tris.push([o0, i1, i0]);
            } else {
                tris.push([o0, i1, o1]);
                tris.push([o0, i0, i1]);
            }
        }
    };
    if let Some(ri) = r_in {
        let (ib, it) = side(&mut pts, &mut tris, ri, true);
        strip(&mut tris, ot, it, true);
        strip(&mut tris, ob, ib, false);
    } else {
        for (outer, z, up) in [(ot, h / 2.0, true), (ob, -h / 2.0, false)] {
            let mid = ring(&mut pts, 0.6 * r_out, z);
            strip(&mut tris, outer, mid, up);
            let c = pts.len() as u32;
            pts.push([0.0, 0.0, z]);
            for i in 0..n {
                let (a, b) = (mid + i, mid + (i + 1) % n);
                tris.push(if up { [c, a, b] } else { [c, b, a] });
            }
        }
    }
    SurfaceInput { points: pts, tris }
}

fn cyl() -> SurfaceInput {
    // r = 1, h = 2, sagitta r (1 - cos(pi / 24)) = 0.0086 < tol 0.01.
    tube(1.0, None, 24, 8, 2.0)
}

fn annulus() -> SurfaceInput {
    tube(2.0, Some(1.0), 24, 4, 2.0)
}

fn opts(protect: bool, restore: bool, size: f64) -> TetOptions<'static> {
    TetOptions { size: SizeSpec::Constant(size), protect_interior: protect, restore_delaunay: restore, ..TetOptions::default() }
}

fn fixtures() -> Vec<(&'static str, SurfaceInput, f64)> {
    vec![
        ("box", input_of(&surf3::tri_cube(2), 0), 0.2),
        ("cylinder", cyl(), 0.3),
        ("cylinder fine", cyl(), 0.2),
        ("annulus", annulus(), 0.4),
        ("sphere", input_of(&surf3::icosphere(1.0, 2), 0), 0.25),
        ("L-prism", l_prism(), 0.3),
    ]
}

/// Generic (tie-free) closed surfaces: icospheres of three levels, a stretched one, a noisy one.
fn generic() -> Vec<(&'static str, SurfaceInput, f64)> {
    let mut ell = input_of(&surf3::icosphere(1.0, 2), 0);
    for p in &mut ell.points {
        *p = [p[0] * 1.5, p[1], p[2] * 0.7];
    }
    vec![
        ("icosphere 1", input_of(&surf3::icosphere(1.0, 1), 0), 0.5),
        ("icosphere 3", input_of(&surf3::icosphere(1.0, 3), 0), 0.2),
        ("ellipsoid", ell, 0.3),
        ("noisy sphere", input_of(&surf3::noisy_sphere(3), 0), 0.3),
    ]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Circumcentre and squared radius of a triangle (the diametral ball).
fn ball(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> ([f64; 3], f64) {
    let (u, v) = (sub(b, a), sub(c, a));
    let n = cross(u, v);
    let nn = dot(n, n);
    let (uu, vv) = (dot(u, u), dot(v, v));
    let w = cross([uu * v[0] - vv * u[0], uu * v[1] - vv * u[1], uu * v[2] - vv * u[2]], n);
    let o = [w[0] / (2.0 * nn), w[1] / (2.0 * nn), w[2] / (2.0 * nn)];
    ([a[0] + o[0], a[1] + o[1], a[2] + o[2]], dot(o, o))
}

/// Brute force: (interior nodes strictly inside some input triangle's diametral ball, input
/// triangles encroached by an input node).
fn brute(m: &TetMesh, inp: &SurfaceInput) -> (usize, usize) {
    let balls: Vec<_> = inp.tris.iter().map(|t| ball(m.points[t[0] as usize], m.points[t[1] as usize], m.points[t[2] as usize])).collect();
    let inside = |p: [f64; 3], skip: Option<u32>| -> Vec<usize> {
        (0..balls.len())
            .filter(|&i| skip.is_none_or(|v| !inp.tris[i].contains(&v)))
            .filter(|&i| {
                let d = sub(p, balls[i].0);
                dot(d, d) < balls[i].1 * (1.0 - 1e-12)
            })
            .collect()
    };
    let interior = (m.n_input..m.points.len()).filter(|&v| !inside(m.points[v], None).is_empty()).count();
    let mut wall: Vec<usize> = (0..m.n_input).flat_map(|v| inside(m.points[v], Some(v as u32))).collect();
    wall.sort_unstable();
    wall.dedup();
    (interior, wall.len())
}

/// Input triangles with some other mesh node on (within 1e-9 relative of) the diametral sphere.
fn ties(m: &TetMesh, inp: &SurfaceInput) -> usize {
    inp.tris
        .iter()
        .filter(|t| {
            let (c, r2) = ball(m.points[t[0] as usize], m.points[t[1] as usize], m.points[t[2] as usize]);
            m.points.iter().enumerate().any(|(v, p)| {
                let d = sub(*p, c);
                !t.contains(&(v as u32)) && (dot(d, d) - r2).abs() <= 1e-9 * r2
            })
        })
        .count()
}

#[test]
fn protection_removes_interior_encroachers_and_reports_exactly() {
    let mut saw_work = false;
    for (name, inp, h) in fixtures() {
        let off = tetrahedralize(&inp, &opts(false, false, h)).unwrap();
        let on = tetrahedralize(&inp, &opts(true, false, h)).unwrap();
        assert!(off.stats.protect.is_none(), "{name}: default has no report");
        let r = on.stats.protect.expect("report");
        let (b_off, w_off) = brute(&off, &inp);
        let (b_on, w_on) = brute(&on, &inp);
        eprintln!(
            "{name}: tets {} -> {}, interior {} -> {}, interior encroachers {b_off} -> {b_on}, wall-node encroached tris {w_off} -> {w_on}, min mean ratio {:.4} -> {:.4}, min dihedral {:.2} -> {:.2}, {r:?}",
            off.tets.len(),
            on.tets.len(),
            off.points.len() - off.n_input,
            on.points.len() - on.n_input,
            off.stats.min_mean_ratio,
            on.stats.min_mean_ratio,
            off.stats.min_dihedral_deg,
            on.stats.min_dihedral_deg,
        );
        // The report equals the brute-force counts; the unprotected run's count is the pass's
        // before-count (it starts from the same mesh).
        assert_eq!(r.interior_encroachers_before, b_off, "{name}");
        assert_eq!(r.interior_encroachers_after, b_on, "{name}");
        assert_eq!(r.wall_node_encroached_triangles, w_on, "{name}");
        assert_eq!(w_on, w_off, "{name}: input nodes are untouched");
        assert!(b_on <= b_off, "{name}");
        saw_work |= r.relocated > 0;
        // Same surface, input nodes bitwise, volume (facet polyhedron), exact positivity.
        check_boundary(&on, &inp.tris).unwrap_or_else(|e| panic!("{name}: {e}"));
        for i in 0..on.n_input {
            assert_eq!(on.points[i].map(f64::to_bits), off.points[i].map(f64::to_bits), "{name}: input node {i} moved");
        }
        let vol = total_volume(&off);
        assert!((total_volume(&on) - vol).abs() <= 1e-12 * vol, "{name}");
        assert!(all_exact_positive(&on), "{name}");
        assert!((r.min_quality_after - on.stats.min_mean_ratio).abs() < 1e-12, "{name}: report quality is the output's");
    }
    assert!(saw_work, "some fixture has an interior encroacher to remove");
}

#[test]
fn protection_with_restoration_keeps_the_nodes_it_chose() {
    let mut checked = 0;
    // The lattice-like fixtures have exactly cospherical corners (a rectangle's other corner lies
    // on the diametral ball: a tie), where the Delaunay of the nodes may pick the other diagonal
    // and not contain the input triangle, so restoration is only reported there (22 faces left on
    // the cylinder, all `blocked_by_constraint`, with or without protection). The generic
    // spheres have no ties: restoration must be exact once the balls are empty.
    let mut all = fixtures();
    all.extend(generic());
    for (name, inp, h) in all {
        let ro = tetrahedralize(&inp, &opts(false, true, h)).unwrap();
        let p = tetrahedralize(&inp, &opts(true, false, h)).unwrap();
        let pr = tetrahedralize(&inp, &opts(true, true, h)).unwrap();
        assert_eq!(p.points, pr.points, "{name}: restoration moves no node");
        assert_eq!(brute(&pr, &inp), brute(&p, &inp), "{name}");
        let (r, rr, pq) = (ro.stats.restore.unwrap(), pr.stats.restore.unwrap(), pr.stats.protect.unwrap());
        eprintln!(
            "{name}: restore only: {:?} {} left, min mean ratio {:.4}; protect+restore: {:?} {} left, min mean ratio {:.4}, min dihedral {:.2}, tets {}",
            r.method,
            r.remaining_non_delaunay,
            ro.stats.min_mean_ratio,
            rr.method,
            rr.remaining_non_delaunay,
            pr.stats.min_mean_ratio,
            pr.stats.min_dihedral_deg,
            pr.tets.len()
        );
        // Empty diametral balls make every input triangle a face of the Delaunay of the nodes,
        // so the rebuild conforms and the restoration is exact (unless the quality floor refuses).
        let tie = ties(&pr, &inp);
        eprintln!("  {name}: ties {tie}; {pq:?}; {rr:?}");
        if name == "icosphere 1" {
            assert!(rr.delaunay_blocked_by_quality && rr.attempted_min_quality < 0.05, "{rr:?}");
        }
        if pq.interior_encroachers_after == 0 && pq.wall_node_encroached_triangles == 0 && tie == 0 && !rr.delaunay_blocked_by_quality {
            assert_eq!(rr.remaining_non_delaunay, 0, "{name}: {rr:?}");
            checked += 1;
        }
    }
    // icosphere 1 is the quality-blocked case: its balls are empty and the Delaunay of the nodes
    // conforms, but that mesh has a minimum mean ratio of 0.026 (below the floor), so the pass
    // keeps the protected mesh and says so (`delaunay_blocked_by_quality`).
    assert!(checked >= 2, "restoration is exact after protection on the tie-free fixtures: {checked}");
}

/// The L-prism: an L of three unit squares (side 1, 2 x 2 bounding box) extruded 1 in z; volume 3.
fn l_prism() -> SurfaceInput {
    let grid = [[0, 0], [1, 0], [2, 0], [0, 1], [1, 1], [2, 1], [0, 2], [1, 2]];
    let id = |x: i32, y: i32| grid.iter().position(|g| *g == [x, y]).unwrap() as u32;
    let mut points = Vec::new();
    for z in [0.0, 1.0] {
        points.extend(grid.iter().map(|g| [f64::from(g[0]), f64::from(g[1]), z]));
    }
    let (b, t) = (|i: u32| i, |i: u32| i + 8);
    let mut tris = Vec::new();
    for sq in [[0, 0], [1, 0], [0, 1]] {
        let q = [id(sq[0], sq[1]), id(sq[0] + 1, sq[1]), id(sq[0] + 1, sq[1] + 1), id(sq[0], sq[1] + 1)];
        tris.push([t(q[0]), t(q[1]), t(q[2])]);
        tris.push([t(q[0]), t(q[2]), t(q[3])]);
        tris.push([b(q[0]), b(q[2]), b(q[1])]);
        tris.push([b(q[0]), b(q[3]), b(q[2])]);
    }
    let loop_ = [[0, 0], [1, 0], [2, 0], [2, 1], [1, 1], [1, 2], [0, 2], [0, 1]];
    for k in 0..8 {
        let (p, q) = (id(loop_[k][0], loop_[k][1]), id(loop_[(k + 1) % 8][0], loop_[(k + 1) % 8][1]));
        tris.push([b(p), b(q), t(q)]);
        tris.push([b(p), t(q), t(p)]);
    }
    let v = surf3::polyhedron_volume(&points, &tris);
    assert!((v - 3.0).abs() < 1e-12, "L-prism volume {v}");
    SurfaceInput { points, tris }
}

fn hash(m: &TetMesh) -> u64 {
    let mut h = Fnv::default();
    for p in &m.points {
        for c in p {
            h.write(&c.to_bits().to_le_bytes());
        }
    }
    for t in &m.tets {
        for i in t {
            h.write(&i.to_le_bytes());
        }
    }
    let r = m.stats.protect.unwrap();
    for x in [r.interior_encroachers_before, r.relocated, r.interior_encroachers_after, r.wall_node_encroached_triangles] {
        h.write(&(x as u64).to_le_bytes());
    }
    h.finish()
}

#[test]
fn protection_is_deterministic() {
    for (name, inp, h) in fixtures().into_iter().take(2) {
        let o = opts(true, true, h);
        determinism::check(1, 2, |threads| {
            rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap().install(|| hash(&tetrahedralize(&inp, &o).unwrap()))
        })
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

/// Analytic: the unit cube with one right triangle pair per face. Both triangles of a face have
/// their circumcentre at the face centre and radius^2 = 1/2. With `u = p - (1/2, 1/2, 1/2)` the
/// six squared distances to the face centres sum to `6 |u|^2 + 3/2` and the corners lie on the
/// ball surfaces; no point of the open cube is outside all six balls, so protection must remove
/// every interior point and leave the tets of the 8 corner nodes, of total volume 1.
#[test]
fn unit_cube_protection_leaves_no_interior_point() {
    let inp = input_of(&surf3::tri_cube(1), 0);
    let off = tetrahedralize(&inp, &opts(false, false, 0.4)).unwrap();
    assert!(off.points.len() > off.n_input, "the unprotected mesh has interior points");
    let on = tetrahedralize(&inp, &opts(true, false, 0.4)).unwrap();
    let r = on.stats.protect.unwrap();
    eprintln!(
        "unit cube: tets {} -> {}, interior {} -> {}, {r:?}",
        off.tets.len(),
        on.tets.len(),
        off.points.len() - 8,
        on.points.len() - 8
    );
    assert_eq!(on.points.len(), 8, "no interior point survives");
    assert_eq!(r.interior_encroachers_before, off.points.len() - 8, "every interior point encroaches");
    assert_eq!(r.interior_encroachers_after, 0);
    assert!((total_volume(&on) - 1.0).abs() < 1e-14);
    assert!(all_exact_positive(&on));
    assert_eq!(brute(&on, &inp), (0, 0));
}

#[test]
fn protect_param_parses() {
    use sm_scheme_tet::{DelaunayMode, TetParams};
    let parse = |v: serde_json::Value| TetParams::parse(&sm_scheme_api::Params(v));
    assert_eq!(parse(serde_json::json!({"delaunay": "protect"})).unwrap().delaunay, Some(DelaunayMode::Protect));
    assert_eq!(serde_json::to_string(&parse(serde_json::json!({"delaunay": "protect"})).unwrap()).unwrap(), r#"{"delaunay":"protect"}"#);
}
