//! W5-TR-CONFORM-A: Delaunay restoration (`restore_delaunay`). Judge: exact `insphere` over the
//! scheme's own tets (`sm_math::insphere`), no `sm-poly`.

use crate::common;
use common::*;
use core::hash::Hasher;
use sm_core::Point3;
use sm_math::Sign;
use sm_scheme_tet::{RestoreMethod, SizeSpec, SurfaceInput, TetMesh, TetOptions, tetrahedralize};
use sm_testkit::determinism::{self, Fnv};
use sm_testkit::surf3;
use std::collections::BTreeMap;

fn p3(p: [f64; 3]) -> Point3 {
    Point3::new(p[0], p[1], p[2])
}

fn sorted(f: [u32; 3]) -> [u32; 3] {
    let mut f = f;
    f.sort_unstable();
    f
}

/// Faces of the tets with their tet index and the opposite vertex.
fn face_map(m: &TetMesh) -> BTreeMap<[u32; 3], Vec<(usize, u32)>> {
    let mut map: BTreeMap<[u32; 3], Vec<(usize, u32)>> = BTreeMap::new();
    for (ti, t) in m.tets.iter().enumerate() {
        for k in 0..4 {
            let f = [t[(k + 1) % 4], t[(k + 2) % 4], t[(k + 3) % 4]];
            map.entry(sorted(f)).or_default().push((ti, t[k]));
        }
    }
    map
}

/// Brute-force exact count of interior faces whose neighbour apex is strictly inside the
/// circumsphere (cospherical ties are Delaunay).
fn brute_non_delaunay(m: &TetMesh) -> usize {
    let mut n = 0;
    for list in face_map(m).values() {
        if let [(ta, ua), (tb, ub)] = list[..] {
            // Count the face once if either side sees the other apex strictly inside.
            let inside = |t: usize, u: u32| {
                let q = m.tets[t].map(|i| p3(m.points[i as usize]));
                // Positive tets: insphere is negative when the point is inside.
                sm_math::insphere(q[0], q[1], q[2], q[3], p3(m.points[u as usize])) == Sign::Negative
            };
            if inside(ta, ub) || inside(tb, ua) {
                n += 1;
            }
        }
    }
    n
}

/// Boundary triangles of the mesh (faces of exactly one tet), sorted vertex triples.
fn surface_set(m: &TetMesh) -> Vec<[u32; 3]> {
    face_map(m).into_iter().filter(|(_, v)| v.len() == 1).map(|(f, _)| f).collect()
}

/// A solid cylinder (`r_in` = None) or a hollow one (annulus): `n` segments, `nz` layers.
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

fn opts(restore: bool, size: f64) -> TetOptions<'static> {
    TetOptions { size: SizeSpec::Constant(size), restore_delaunay: restore, ..TetOptions::default() }
}

fn fixtures() -> Vec<(&'static str, SurfaceInput, f64, f64)> {
    vec![
        ("box", input_of(&surf3::tri_cube(4), 0), 0.15, 1.0),
        ("cylinder", cyl(), 0.3, core::f64::consts::PI * 2.0),
        ("annulus", annulus(), 0.4, core::f64::consts::PI * (4.0 - 1.0) * 2.0),
    ]
}

#[test]
fn restoration_is_exact_and_moves_no_node() {
    for (name, inp, h, _vol) in fixtures() {
        let off = tetrahedralize(&inp, &opts(false, h)).unwrap();
        let on = tetrahedralize(&inp, &opts(true, h)).unwrap();
        assert!(off.stats.restore.is_none(), "{name}: default has no report");
        let r = on.stats.restore.expect("report");
        let brute_off = brute_non_delaunay(&off);
        let brute = brute_non_delaunay(&on);
        eprintln!(
            "{name}: tets {} -> {}, non-Delaunay faces {brute_off} -> {brute}, {r:?}, min mean ratio {:.4} -> {:.4}",
            off.tets.len(),
            on.tets.len(),
            off.stats.min_mean_ratio,
            on.stats.min_mean_ratio
        );
        // 1. The report equals the brute-force exact count; exact zero when the pass can claim it.
        assert_eq!(r.remaining_non_delaunay, brute, "{name}");
        assert_eq!(r.remaining_non_delaunay, r.stuck_unflippable + r.blocked_by_constraint, "{name}");
        if r.method == RestoreMethod::Rebuild || (r.stuck_unflippable == 0 && r.blocked_by_constraint == 0) {
            assert_eq!(brute, 0, "{name}");
        }
        assert!(brute <= brute_off, "{name}: restoration never adds non-Delaunay faces");
        // 2. Same surface triangles (sorted triple list) and same nodes, bitwise.
        assert_eq!(surface_set(&on), surface_set(&off), "{name}");
        check_boundary(&on, &inp.tris).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(on.points.len(), off.points.len(), "{name}");
        for (a, b) in on.points.iter().zip(&off.points) {
            assert_eq!(a.map(f64::to_bits), b.map(f64::to_bits), "{name}: a node moved");
        }
        // 3. Volume and orientation.
        let (va, vb) = (total_volume(&on), total_volume(&off));
        assert!((va - vb).abs() <= 1e-14 * vb, "{name}: volume {va} vs {vb}");
        assert!(all_exact_positive(&on), "{name}");
    }
}

#[test]
fn gap_annulus_reports_its_own_count() {
    // The annulus is meshed as one volume; its Delaunay does not conform to its walls, so the
    // report is checked against the brute-force count, with no boundary triangle changed.
    let inp = annulus();
    let on = tetrahedralize(&inp, &opts(true, 0.4)).unwrap();
    let r = on.stats.restore.unwrap();
    assert_eq!(r.remaining_non_delaunay, brute_non_delaunay(&on));
    check_boundary(&on, &inp.tris).unwrap();
    // Faceted volume of the 24-gon prism ring: n/2 sin(2 pi / n) (R^2 - r^2) h.
    let facet = 12.0 * (2.0 * core::f64::consts::PI / 24.0).sin() * (4.0 - 1.0) * 2.0;
    assert!((total_volume(&on) - facet).abs() < 1e-12 * facet);
}

#[test]
fn quality_floor_keeps_the_pre_restore_mesh() {
    // A floor of 1 refuses any restoration that lowers the minimum mean ratio.
    let mut seen_block = false;
    for (name, inp, h, _) in fixtures() {
        let off = tetrahedralize(&inp, &opts(false, h)).unwrap();
        let strict = TetOptions { floor_mean_ratio: 1.0, ..opts(true, h) };
        let on = tetrahedralize(&inp, &strict).unwrap();
        let r = on.stats.restore.unwrap();
        eprintln!("{name}: floor 1: {r:?}");
        if r.delaunay_blocked_by_quality {
            seen_block = true;
            assert!(r.attempted_min_quality < r.min_quality_before, "{name}");
            assert_eq!(on.tets, off.tets, "{name}: pre-restore mesh kept");
            assert_eq!(r.min_quality_after.to_bits(), r.min_quality_before.to_bits(), "{name}");
            assert_eq!((r.method, r.flips), (RestoreMethod::Flips, 0), "{name}: a reverted attempt reports no flips or method");
        } else {
            assert!(r.attempted_min_quality >= r.min_quality_before, "{name}");
        }
    }
    assert!(seen_block, "a fixture where restoration lowers the minimum quality");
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
    let r = m.stats.restore.unwrap();
    for x in [r.flips, r.remaining_non_delaunay, r.stuck_unflippable, r.blocked_by_constraint, r.method as usize] {
        h.write(&(x as u64).to_le_bytes());
    }
    for x in [r.min_quality_before, r.min_quality_after, r.attempted_min_quality] {
        h.write(&x.to_bits().to_le_bytes());
    }
    h.finish()
}

#[test]
fn restoration_is_deterministic() {
    // Box and cylinder: the annulus adds cost, not coverage (it takes the same code path).
    for (name, inp, h, _) in fixtures().into_iter().take(2) {
        let o = opts(true, h);
        determinism::check(1, 2, |threads| {
            rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap().install(|| hash(&tetrahedralize(&inp, &o).unwrap()))
        })
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

#[test]
fn delaunay_param_parses_and_is_absent_by_default() {
    use sm_scheme_tet::{DelaunayMode, TetParams};
    let parse = |v: serde_json::Value| TetParams::parse(&sm_scheme_api::Params(v));
    assert_eq!(parse(serde_json::json!({"delaunay": "restore"})).unwrap().delaunay, Some(DelaunayMode::Restore));
    assert!(parse(serde_json::json!({"delaunay": "yes"})).is_err());
    assert_eq!(serde_json::to_string(&TetParams::default()).unwrap(), "{}");
    assert_eq!(serde_json::to_string(&parse(serde_json::json!({"delaunay": "restore"})).unwrap()).unwrap(), r#"{"delaunay":"restore"}"#);
}
