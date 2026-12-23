//! W6-16 RUST stage 2: the slanted block. The cases and bounds are those of `crates/sm-rt/tests/it/graze_accept.rs`,
//! `w613-audit/graze.rs` (the probe) and `w614-track/rv_graze.rs`, run through today's tracker AND the prototype rule.
//! Copied into `crates/sm-rt/tests/it/` in a checkout only.
use crate::common::*;
use crate::w616flight::Proto;
use crate::w616glue::{Scratch, Traced, Walker};
use crate::warped_wedges::slanted_block;
use sm_mesh_api::{CellIx, FaceIx, MeshRead};
use sm_rt::MeshTrackerBuilder;
use sm_rt_api::{BoundarySpec, BuildInput, ComplementPolicy, RegionRule};

type V3 = [f64; 3];

fn pt(m: &dyn MeshRead, v: usize) -> V3 {
    let co = m.coords();
    [co.x[v], co.y[v], co.z[v]]
}
fn build_with(m: &sm_mesh_api::reference::ReferenceMesh, planarity_tol: f64) -> (sm_rt::MeshTracker, sm_rt_api::BuildReport) {
    let (regions, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
    let input = BuildInput::Mesh(sm_rt_api::MeshInput::new(m, &regions, &bnd, &comp));
    let mut o = opts_fail();
    o.planarity_tol = planarity_tol;
    MeshTrackerBuilder.build_concrete(&input, &o).expect("build")
}

/// Apex (vertex mean) and mean-plane unit normal of face `f`.
fn apex_and_normal(m: &dyn MeshRead, f: FaceIx) -> (V3, V3) {
    let l: Vec<V3> = m.face_vertices(f).iter().map(|v| pt(m, v.get())).collect();
    let n = l.len() as f64;
    let ap = l.iter().fold([0.0; 3], |a, p| [a[0] + p[0] / n, a[1] + p[1] / n, a[2] + p[2] / n]);
    let mut ar = [0.0; 3];
    for i in 0..l.len() {
        let c = cross(sub(l[i], ap), sub(l[(i + 1) % l.len()], ap));
        ar = [ar[0] + c[0], ar[1] + c[1], ar[2] + c[2]];
    }
    let k = dot(ar, ar).sqrt();
    (ap, [ar[0] / k, ar[1] / k, ar[2] / k])
}


/// The expectation of `graze_accept.rs`, unchanged: no ray lost, chord sum equals the hull chord within 1e-9.
#[test]
fn w616_s2_accept() {
    for delta in [0.02, 0.2] {
        let m = slanted_block(delta);
        let (t, _) = build_with(&m, 1e-9);
        let proto = Proto::from_mesh(&m);
        for (who, w) in [("today", Walker { t: &t, proto: None }), ("flight", Walker { t: &t, proto: Some(&proto) })] {
            let mut sc = Scratch::new();
            let hull = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]);
            let unit = |a: V3| {
                let n = dot(a, a).sqrt();
                [a[0] / n, a[1] / n, a[2] / n]
            };
            let mut lost = Vec::new();
            let (mut lines, mut no_cell) = (0, 0);
            for f in (0..m.face_count()).map(FaceIx::new).filter(|&f| m.face_right(f).is_some()) {
                let (ap, nrm) = apex_and_normal(&m, f);
                let u = unit(cross(nrm, [0.0, 0.0, 1.0]));
                let v = cross(nrm, u);
                let th = 0.3f64;
                let tang = unit([u[0] * th.cos() + v[0] * th.sin(), u[1] * th.cos() + v[1] * th.sin(), u[2] * th.cos() + v[2] * th.sin()]);
                let off = |p: V3, k: f64| [p[0] + k * nrm[0], p[1] + k * nrm[1], p[2] + k * nrm[2]];
                let cases: Vec<(&str, V3, V3)> = vec![
                    ("A: through the apex, tilt 1e-3", ap, unit(off(tang, 1e-3))),
                    ("B: parallel to the mean plane, +1e-3 off the apex", off(ap, 1e-3), tang),
                    ("B': parallel to the mean plane, -1e-3 off the apex", off(ap, -1e-3), tang),
                    ("in the mean plane through the apex", ap, tang),
                ];
                for (name, o, d) in cases {
                    let Some((tin, tout)) = hull.clip(o, d) else { continue };
                    let p0 = [o[0] + tin * d[0], o[1] + tin * d[1], o[2] + tin * d[2]];
                    let tr = w.trace(p0, d, &mut sc);
                    lines += 1;
                    no_cell += usize::from(tr.no_cell);
                    if tr.lost || (tr.sum - (tout - tin)).abs() > 1e-9 {
                        lost.push(format!("delta {delta} face {} {name}: lost {} {} chord {} vs {}", f.get(), tr.lost, tr.cause, tr.sum, tout - tin));
                    }
                }
                for dd in [tang, [-tang[0], -tang[1], -tang[2]]] {
                    let tr = w.trace(ap, dd, &mut sc);
                    lines += 1;
                    let (_, tout) = hull.clip(ap, dd).expect("apex is inside the hull");
                    if tr.lost || (tr.sum - tout).abs() > 1e-9 {
                        lost.push(format!("delta {delta} face {}: start at the apex along a tangent, lost {} {} chord {} vs {tout}", f.get(), tr.lost, tr.cause, tr.sum));
                    }
                }
            }
            println!("W616|s2|accept|{who}|delta {delta}|lines {lines}|failed {}|starts with no cell from locate {no_cell}", lost.len());
            for l in lost.iter().take(3) {
                println!("W616|s2|accept|{who}|first|{l}");
            }
        }
    }
}

fn madd(a: V3, b: V3, k: f64) -> V3 { [a[0] + k * b[0], a[1] + k * b[1], a[2] + k * b[2]] }

/// `w614-track/rv_graze.rs`: its lines, its bounds (1e-9 on the chord sum, no pair of zero steps on a line).
#[test]
fn w616_s2_rv() {
    for delta in [0.02, 0.05, 0.2] {
        let m = slanted_block(delta);
        let (regions, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
        let input = BuildInput::Mesh(sm_rt_api::MeshInput::new(&m, &regions, &bnd, &comp));
        let mut o = opts_fail();
        o.planarity_tol = 1e-9;
        let (t, _) = MeshTrackerBuilder.build_concrete(&input, &o).expect("build");
        let proto = Proto::from_mesh(&m);
        for (who, w) in [("today", Walker { t: &t, proto: None }), ("flight", Walker { t: &t, proto: Some(&proto) })] {
        let mut sc = Scratch::new();
        let (mut total_bad, mut total, mut bad_lines, mut bad_starts) = (0, 0, 0, 0);
        let mut shown = 0;
        let hull = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]);
        for f in (0..m.face_count()).map(FaceIx::new).filter(|&f| m.face_right(f).is_some()) {
            let l: Vec<V3> = m.face_vertices(f).iter().map(|v| pt(&m, v.get())).collect();
            let ap = l.iter().fold([0.0; 3], |a, p| [a[0] + p[0] / 4.0, a[1] + p[1] / 4.0, a[2] + p[2] / 4.0]);
            let mut ar = [0.0; 3];
            for i in 0..4 { let c = cross(sub(l[i], ap), sub(l[(i + 1) % 4], ap)); ar = [ar[0] + c[0], ar[1] + c[1], ar[2] + c[2]]; }
            let nrm = unit(ar);
            let mut cases: Vec<(String, V3, V3)> = Vec::new();
            for (k, vk) in l.iter().enumerate() {
                let sp = unit(sub(*vk, ap));
                cases.push((format!("along spoke {k}"), ap, sp));
                cases.push((format!("along spoke {k}, from its midpoint"), madd(ap, sub(*vk, ap), 0.5), sp));
                for tilt in [1e-9, 1e-6, 1e-2] {
                    cases.push((format!("apex, spoke {k} tilt {tilt}"), ap, unit(madd(sp, nrm, tilt))));
                    cases.push((format!("apex, spoke {k} tilt -{tilt}"), ap, unit(madd(sp, nrm, -tilt))));
                }
                // bisector between spokes k and k+1, in the mean plane, 1e-6 off
                let sq = unit(sub(l[(k + 1) % 4], ap));
                let bis = unit([sp[0] + sq[0], sp[1] + sq[1], sp[2] + sq[2]]);
                for off in [1e-6, -1e-6, 1e-12] { cases.push((format!("bisector {k}, off {off}"), madd(ap, nrm, off), bis)); }
            }
            cases.push(("normal through apex (control)".into(), ap, nrm));
            for (name, o, d) in cases {
                for dd in [d, [-d[0], -d[1], -d[2]]] {
                    // (1) full line from the hull
                    if let Some((tin, tout)) = hull.clip(o, dd) {
                        total += 1;
                        let p0 = madd(o, dd, tin);
                        let tr = w.trace(p0, dd, &mut sc);
                        let s: f64 = tr.sum;
                        let zeros = tr.steps.windows(2).filter(|w| w[0].1 == 0.0 && w[1].1 == 0.0).count();
                        if tr.lost || (s - (tout - tin)).abs() > 1e-9 || zeros > 0 {
                            total_bad += 1;
                            bad_lines += 1;
                            shown += 1;
                            if shown <= 3 { println!("W616|s2|rv|{who}|BAD d{delta} f{} {name} line: lost {} {} sum {s} vs {} steps {} zero-pairs {zeros} o {o:?} d {dd:?}", f.get(), tr.lost, tr.cause, tout - tin, tr.steps.len()); }
                        }
                    }
                    // (2) a start on the point o itself
                    total += 1;
                    let (_, tout) = hull.clip(o, dd).expect("inside");
                    let tr = w.trace(o, dd, &mut sc);
                    if tr.lost || (tr.sum - tout).abs() > 1e-9 {
                        total_bad += 1;
                        bad_starts += 1;
                        shown += 1;
                        if shown <= 6 { println!("W616|s2|rv|{who}|BAD d{delta} f{} {name} start: lost {} {} sum {} vs {tout} o {o:?} d {dd:?}", f.get(), tr.lost, tr.cause, tr.sum); }
                    }
                }
            }
        }
        println!("W616|s2|rv|{who}|delta {delta}|bad {total_bad} of {total}|bad full lines {bad_lines}|bad starts {bad_starts}");
        }
    }
}

/// The probe `w613-audit/graze.rs`: 1,728 lines per delta, cells judged by the winding number.
fn unit(a: V3) -> V3 { let n = dot(a, a).sqrt(); [a[0] / n, a[1] / n, a[2] / n] }
fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn sc(a: V3, s: f64) -> V3 { [a[0] * s, a[1] * s, a[2] * s] }
fn fan(m: &dyn MeshRead, f: FaceIx) -> (V3, V3, Vec<[V3; 3]>) {
    let l: Vec<V3> = m.face_vertices(f).iter().map(|v| pt(m, v.get())).collect();
    let n = l.len() as f64;
    let ap = l.iter().fold([0.0; 3], |a, p| add(a, sc(*p, 1.0 / n)));
    let mut ar = [0.0; 3];
    for i in 0..l.len() { ar = add(ar, sc(cross(sub(l[i], ap), sub(l[(i + 1) % l.len()], ap)), 0.5)); }
    let tris = if l.len() == 3 { vec![[l[0], l[1], l[2]]] } else { (0..l.len()).map(|i| [ap, l[i], l[(i + 1) % l.len()]]).collect() };
    (ap, unit(ar), tris)
}
fn tri_dist(p: V3, a: V3, b: V3, c: V3) -> f64 {
    // brute: min over a fine barycentric grid refined near the best (enough for a 1e-7 filter)
    let mut best = (f64::INFINITY, 0.0, 0.0);
    let n = 200;
    for i in 0..=n { for j in 0..=(n - i) {
        let (u, v) = (i as f64 / n as f64, j as f64 / n as f64);
        let q = add(add(sc(a, 1.0 - u - v), sc(b, u)), sc(c, v));
        let d = sub(p, q); let d2 = dot(d, d);
        if d2 < best.0 { best = (d2, u, v); }
    }}
    // refine
    let (mut u0, mut v0, mut h) = (best.1, best.2, 1.0 / n as f64);
    for _ in 0..40 { for (du, dv) in [(h,0.0),(-h,0.0),(0.0,h),(0.0,-h),(h,-h),(-h,h)] {
        let (u, v) = (u0 + du, v0 + dv);
        if u < 0.0 || v < 0.0 || u + v > 1.0 { continue }
        let q = add(add(sc(a, 1.0 - u - v), sc(b, u)), sc(c, v));
        let d = sub(p, q); let d2 = dot(d, d);
        if d2 < best.0 { best = (d2, u, v); u0 = u; v0 = v; }
    } h *= 0.6; }
    best.0.sqrt()
}
fn face_dist(m: &dyn MeshRead, p: V3) -> f64 {
    let mut d = f64::INFINITY;
    for f in (0..m.face_count()).map(FaceIx::new) { for t in fan(m, f).2 { d = d.min(tri_dist(p, t[0], t[1], t[2])); } }
    d
}
/// Winding number of cell c about p (solid angles of the fan triangles, outward orientation).
fn winding(m: &dyn MeshRead, c: usize, p: V3) -> f64 {
    let mut w = 0.0;
    for s in m.cell_faces(CellIx::new(c)).iter() {
        let f = s.face();
        let left = m.face_left(f).get() == c;
        for t in fan(m, f).2 {
            let (a, b, cc) = (sub(t[0], p), sub(t[1], p), sub(t[2], p));
            let (la, lb, lc) = (dot(a, a).sqrt(), dot(b, b).sqrt(), dot(cc, cc).sqrt());
            let num = dot(a, cross(b, cc));
            let den = la * lb * lc + dot(a, b) * lc + dot(a, cc) * lb + dot(b, cc) * la;
            let om = 2.0 * num.atan2(den);
            w += if left { om } else { -om };
        }
    }
    w / (4.0 * std::f64::consts::PI)
}

#[test]
fn w616_s2_probe() {
    for delta in [0.0, 0.02, 0.2] {
        let m = slanted_block(delta);
        let (regions, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
        let input = BuildInput::Mesh(sm_rt_api::MeshInput::new(&m, &regions, &bnd, &comp));
        let (t, _) = MeshTrackerBuilder.build_concrete(&input, &opts_fail()).expect("build");
        let hull = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]);
        let proto = Proto::from_mesh(&m);
        // delta 0 is a flat mesh: there the rule is FORCED (a control; a tracker would not run it)
        for (who, w) in [("today", Walker { t: &t, proto: None }), ("flight", Walker { t: &t, proto: Some(&proto) })] {
        let mut s = Scratch::new();
        let mut lines = 0;
        let (mut n, mut worst_sum, mut worst_cell, mut on_face, mut lost, mut wrong, mut apex_bad) = (0, 0.0f64, 0.0f64, 0, 0, 0, 0);
        for f in (0..m.face_count()).map(FaceIx::new).filter(|&f| m.face_right(f).is_some()) {
            let (ap, nrm, _) = fan(&m, f);
            let u = unit(cross(nrm, [0.0, 0.0, 1.0]));
            let v = cross(nrm, u);
            for k in 0..24 {
                let th = std::f64::consts::PI * k as f64 / 24.0;
                for (eps, off) in [0.0, 1e-9, 1e-3].iter().flat_map(|&e| [0.0, 1e-13, 1e-9, 1e-7, 1e-5, 1e-3].map(move |o| (e, o))) {
                    let d = unit(add(add(sc(u, th.cos()), sc(v, th.sin())), sc(nrm, eps)));
                    let side = unit(cross(d, nrm));
                    let side = if dot(side, side) > 0.5 { side } else { u };
                    let base = add(add(ap, sc(side, off * 0.6)), sc(nrm, off * 0.8));
                    let Some((tin, tout)) = hull.clip(base, d) else { continue };
                    let p0 = add(base, sc(d, tin));
                    let tr: Traced = w.trace(p0, d, &mut s);
                    lines += 1;
                    if tr.lost {
                        if lost < 3 { println!("W616|s2|probe|{who}|LOST delta {delta} face {} th {th} eps {eps:e} off {off:e} p0 {p0:?} d {d:?}: {}", f.get(), tr.cause); }
                        lost += 1;
                        continue;
                    }
                    let tot: f64 = tr.sum;
                    worst_sum = worst_sum.max((tot - (tout - tin)).abs());
                    // per-cell check: midpoint of each chord lies in the cell the tracker names (winding 1) unless near a face
                    let mut at = 0.0;
                    for &(c, len) in &tr.steps {
                        if len > 1e-6 {
                            let mid = add(p0, sc(d, at + len / 2.0));
                            let w = winding(&m, c as usize, mid);
                            if (w - 0.5).abs() < 1e-4 { on_face += 1; at += len; continue; }
                            worst_cell = worst_cell.max((w - 1.0).abs());
                            if (w - 1.0).abs() >= 1e-6 && face_dist(&m, mid) > 1e-7 {
                                let all: Vec<String> = (0..4).map(|q| format!("{:.3}", winding(&m, q, mid))).collect();
                                if wrong < 3 { println!("W616|s2|probe|{who}|WRONG delta {delta} face {} th {th:.4} eps {eps:e}: chord len {len:.4} named cell {c}, windings {all:?}, total {tot:.15} vs hull {:.15}, chords {:?}", f.get(), tout - tin, tr.steps); }
                                wrong += 1;
                            }
                        }
                        at += len;
                    }
                    n += 1;
                }
            }
            // a ray started exactly at the apex, both ways along the normal and along u
            for d in [nrm, sc(nrm, -1.0), u, sc(u, -1.0), v, sc(v, -1.0)] {
                let tr = w.trace(ap, d, &mut s);
                let tot = tr.sum;
                let ok = !tr.lost;
                let (_, tout) = hull.clip(ap, d).unwrap();
                if !ok || (tot - tout).abs() > 1e-12 { apex_bad += 1; }
            }
        }
        println!("W616|s2|probe|{who}|delta {delta}|lines {lines}|BAD-FROM-APEX {apex_bad} of 24|LOST {lost}|WRONG-CELL chords {wrong}|traced {n}|chords lying in a face {on_face}|max chord-sum error {worst_sum:.2e}|max winding error {worst_cell:.2e}");
        }
    }
}
