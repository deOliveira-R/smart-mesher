//! REVIEWER PROBE (not committed): rays grazing the centre (apex) of a warped face.
use crate::common::*;
use crate::warped_wedges::slanted_block;
use sm_mesh_api::{CellIx, FaceIx, MeshRead};
use sm_rt::MeshTrackerBuilder;
use sm_rt_api::{BoundarySpec, BuildInput, ComplementPolicy, RegionRule, Scratch, StepEnd, Tracker};

type V3 = [f64; 3];
fn pt(m: &dyn MeshRead, v: usize) -> V3 { let c = m.coords(); [c.x[v], c.y[v], c.z[v]] }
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
fn review_rays_grazing_the_apex_of_a_warped_face() {
    for delta in [0.0, 0.02, 0.2] {
        let m = slanted_block(delta);
        let (regions, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
        let input = BuildInput::Mesh(sm_rt_api::MeshInput::new(&m, &regions, &bnd, &comp));
        let (t, _) = MeshTrackerBuilder.build_concrete(&input, &opts_fail()).expect("build");
        let hull = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]);
        let mut s = Scratch::new();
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
                    let tr = trace_to_end(&t, p0, d, &mut s);
                    if tr.lost {
                        if lost < 3 { eprintln!("LOST: delta {delta} face {} th {th} eps {eps} p0 {p0:?} d {d:?} ap {ap:?} nchords {} first {:?}", f.get(), tr.chords.len(), &tr.chords[..tr.chords.len().min(6)]);
                        match t.init_state(p3(p0), v3(d), None, &mut s) {
                            Err(e) => eprintln!("  init error {e:?}"),
                            Ok(mut st) => { eprintln!("  init cell {:?}", st.cell); for _ in 0..6 { match t.step(&mut st, f64::INFINITY, &mut s) { Err(e) => { eprintln!("  step err {e:?}"); break } Ok(r) => { eprintln!("  step {:?} {} {:?}", r.cell, r.dist, r.end); if !matches!(r.end, StepEnd::CellFace{..}) { break } } } } }
                        }
                        }
                        lost += 1; eprintln!("LOSTEPS delta {delta} eps {eps:e} off {off:e} nchords {}", tr.chords.len()); continue;
                    }
                    assert!(!tr.lost, "delta {delta} face {} th {th} eps {eps}: lost", f.get());
                    let tot: f64 = tr.chords.iter().map(|c| c.1).sum();
                    worst_sum = worst_sum.max((tot - (tout - tin)).abs());
                    // per-cell check: midpoint of each chord lies in the cell the tracker names (winding 1) unless near a face
                    let mut at = 0.0;
                    for &(c, len) in &tr.chords {
                        if len > 1e-6 {
                            let mid = add(p0, sc(d, at + len / 2.0));
                            let w = winding(&m, c as usize, mid);
                            if (w - 0.5).abs() < 1e-4 { on_face += 1; at += len; continue; }
                            worst_cell = worst_cell.max((w - 1.0).abs());
                            if (w - 1.0).abs() >= 1e-6 && face_dist(&m, mid) > 1e-7 {
                                let all: Vec<String> = (0..4).map(|q| format!("{:.3}", winding(&m, q, mid))).collect();
                                eprintln!("WRONG: delta {delta} face {} th {th:.4} eps {eps:e}: chord len {len:.4} named cell {c}, windings {all:?}, total {tot:.15} vs hull {:.15}, chords {:?}", f.get(), tout - tin, tr.chords);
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
                let Ok(mut st) = t.init_state(p3(ap), v3(d), None, &mut s) else { apex_bad += 1; continue };
                let mut tot = 0.0;
                let mut ok = true;
                for _ in 0..1000 {
                    let Ok(r) = t.step(&mut st, f64::INFINITY, &mut s) else { ok = false; break };
                    tot += r.dist;
                    match r.end { StepEnd::CellFace { .. } => {}, StepEnd::Boundary { .. } => break, e => { if apex_bad < 4 { eprintln!("APEX delta {delta} face {} d {d:?}: {e:?}", f.get()); } ok = false; break } }
                }
                let (_, tout) = hull.clip(ap, d).unwrap();
                if !ok || (tot - tout).abs() > 1e-12 { apex_bad += 1; }
            }
        }
        eprintln!("SUMMARY delta {delta}: {apex_bad} BAD-FROM-APEX of 24, {lost} LOST, {wrong} WRONG-CELL chords, {n} grazing lines, {on_face} chords lying in a face, max chord-sum error {worst_sum:.2e}, max winding error {worst_cell:.2e}");
        let _ = (worst_sum, lost, wrong, apex_bad);
    }
}

#[test]
fn review_minimal_repro() {
    for delta in [0.0, 0.02] {
        let m = slanted_block(delta);
        let (regions, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
        let input = BuildInput::Mesh(sm_rt_api::MeshInput::new(&m, &regions, &bnd, &comp));
        let (t, _) = MeshTrackerBuilder.build_concrete(&input, &opts_fail()).expect("build");
        let hull = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]);
        let mut s = Scratch::new();
        let f = FaceIx::new(1);
        let (ap, nrm, _) = fan(&m, f);
        let u = unit(cross(nrm, [0.0, 0.0, 1.0]));
        let v = cross(nrm, u);
        let th = 0.3f64;
        let tang = unit(add(sc(u, th.cos()), sc(v, th.sin())));
        for (name, o, d) in [
            ("A: through the apex, tilt 1e-3", ap, unit(add(tang, sc(nrm, 1e-3)))),
            ("B: parallel to the mean plane, 1e-3 off the apex", add(ap, sc(nrm, 1e-3)), tang),
            ("B': same, -1e-3 off", add(ap, sc(nrm, -1e-3)), tang),
        ] {
            let (tin, tout) = hull.clip(o, d).unwrap();
            let p0 = add(o, sc(d, tin));
            let tr = trace_to_end(&t, p0, d, &mut s);
            let tot: f64 = tr.chords.iter().map(|c| c.1).sum();
            eprintln!("REPRO delta {delta} face {} {name}: p0 {p0:?} d {d:?} n.d {:.1e}: lost {} steps {} sum {tot:.15} hull {:.15} first {:?}", f.get(), dot(nrm, d), tr.lost, tr.chords.len(), tout - tin, &tr.chords[..tr.chords.len().min(5)]);
            if tr.lost {
                let mut st = t.init_state(p3(p0), v3(d), None, &mut s).unwrap();
                for _ in 0..5 { let r = t.step(&mut st, f64::INFINITY, &mut s).unwrap(); eprintln!("   {:?} {:.3e} {:?}", r.cell, r.dist, r.end); if !matches!(r.end, StepEnd::CellFace{..}) {break} }
            }
        }
    }
}
