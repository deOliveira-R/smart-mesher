//! W6-15 PROTOB (after the review): the g family. Lines through the NEW vertex g (the centre of a cut cell) and along the new
//! edges, through the apexes with random tilts, on the slanted block cut and uncut, on the flat same-star control (`Mode::All` at
//! delta 0) and on an ordinary tetrahedral mesh (the same families about an interior vertex of a Kuhn split). Copied into
//! `crates/sm-rt/tests/it/w615gfam.rs` IN THE CLOUD CHECKOUT ONLY by `run-slanted.sh`. The case generators are in `cut.rs`
//! (`g_cases`, `apex_cases`), shared with `mini.rs`. The first version of these lines was written by the reviewer; the generator
//! differs in one rule decided from geometry before any run of this version: "piece vertex toward g" is generated in ONE
//! direction (into the cell), because the opposite start on a hull corner leaves the model (24 lines per delta that the review had
//! excluded by hand; they are not generated, not filtered after the fact).
use crate::common::*;
use crate::w615cut::{Case, EdgeIdx, Mode, Setup, Surf, V3, add, apex_cases, cut, g_cases, min_edge_dist, run_cases, trace, unit};
use crate::warped_wedges::slanted_block;
use sm_mesh_api::{CellIx, FaceIx, MeshRead};
use sm_rt::{MeshTracker, MeshTrackerBuilder};
use sm_rt_api::{BoundarySpec, BuildInput, ComplementPolicy, RegionRule, Scratch, StepEnd, Tracker};

fn build(m: &dyn MeshRead) -> MeshTracker {
    let (regions, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
    let input = BuildInput::Mesh(sm_rt_api::MeshInput::new(m, &regions, &bnd, &comp));
    let mut o = opts_fail();
    o.planarity_tol = 1e-9;
    MeshTrackerBuilder.build_concrete(&input, &o).expect("build").0
}

fn anatomy(label: &str, t: &MeshTracker, tm: &dyn MeshRead, parent: &[u32], list: &[(String, Case)], hull: &Convex) {
    let mut fl_shown = 0;
    let mut fl_hist = [0usize; 8];
    let mut sc = Scratch::new();
    let mut shown = 0;
    let mut lost_hist = [0usize; 9];
    let mut causes: std::collections::BTreeMap<String, usize> = Default::default();
    for (fl, cs) in list {
        let Some((tin, _)) = hull.clip(cs.o, cs.d) else { continue };
        let tin = if cs.start { 0.0 } else { tin };
        let p0 = add(cs.o, cs.d, tin);
        let l = trace(t, p0, cs.d, &mut sc);
        let mut run = 0usize;
        let mut maxrun = 0usize;
        for s in &l.steps {
            run = if s.1 == 0.0 { run + 1 } else { 0 };
            maxrun = maxrun.max(run);
        }
        // flicker: merged parents A, B (0 < len <= 1e-6), A; histogram of the tiny length by decade (<1e-15 .. >=1e-9)
        if !l.lost {
            let mut mg: Vec<(u32, f64)> = Vec::new();
            for &(c, dd) in &l.steps {
                let p = parent[c as usize];
                match mg.last_mut() {
                    Some(x) if x.0 == p => x.1 += dd,
                    _ => mg.push((p, dd)),
                }
            }
            for w in mg.windows(3) {
                if w[0].0 == w[2].0 && w[1].1 > 0.0 && w[1].1 <= 1e-6 {
                    let b = (0..7).find(|&i| w[1].1 < 10f64.powi(-15 + i as i32)).unwrap_or(7);
                    fl_hist[b] += 1;
                    if fl_shown < 10 {
                        println!("W615|g-anat|flicker|{label}|{fl}|{}|tiny piece {:.3e} in parent {} between {}|o {:?} d {:?}", cs.kind, w[1].1, w[1].0, w[0].0, cs.o, cs.d);
                        fl_shown += 1;
                    }
                }
            }
        }
        if !l.lost {
            continue;
        }
        let Ok(mut st) = t.init_state(sm_core::Point3::new(p0[0], p0[1], p0[2]), sm_core::Vector3::new(cs.d[0], cs.d[1], cs.d[2]), None, &mut sc) else {
            println!("W615|g-anat|anat|{label}|{fl}|{}|init failed", cs.kind);
            continue;
        };
        let mut last = p0;
        let mut cause = String::new();
        for _ in 0..100_000 {
            let Ok(r) = t.step(&mut st, f64::INFINITY, &mut sc) else { break };
            match r.end {
                StepEnd::Lost(i) => {
                    cause = format!("{:?}", i.cause);
                    break;
                }
                StepEnd::CellFace { .. } => last = [st.pos.x, st.pos.y, st.pos.z],
                _ => break,
            }
        }
        let ed = min_edge_dist(tm, last, last);
        let b = (0..8).find(|&i| ed < 10f64.powi(-9 + i as i32)).unwrap_or(8);
        lost_hist[b] += 1;
        *causes.entry(cause.clone()).or_default() += 1;
        if shown < 12 {
            println!(
                "W615|g-anat|anat|{label}|{fl}|{}|lost {}|max zero run {maxrun}|steps {}|cause {cause}|last crossing edge distance {:.2e}|o {:?} d {:?}",
                cs.kind, l.lost, l.steps.len(), min_edge_dist(tm, last, last), cs.o, cs.d
            );
            shown += 1;
        }
    }
    println!("W615|g-anat|lost summary|{label}|last crossing distance to the nearest edge by decade (<1e-9, <1e-8, ... <1e-2, >=1e-2): {lost_hist:?}|causes {causes:?}");
    println!("W615|g-anat|flicker hist|{label}|decades <1e-15,<1e-14,...,<1e-9,>=1e-9 (to 1e-6): {fl_hist:?}");
}


fn interval_of(c: &Case) -> Option<(f64, f64)> {
    let hull = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]);
    let (tin, tout) = hull.clip(c.o, c.d)?;
    Some(if c.start { (0.0, tout) } else { (tin, tout) })
}

/// The slanted block, delta 0 (flat control: `Mode::All`, a plain tet mesh with the same star), 0.02, 0.05, 0.2: cut and uncut.
#[test]
fn w615_g_family() {
    let hull = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]);
    for delta in [0.0, 0.02, 0.05, 0.2] {
        let m = slanted_block(delta);
        let surf = Surf::new(&m);
        let mode = if delta == 0.0 { Mode::All } else { Mode::NonPlanar(1e-9) };
        let c = cut(&m, mode).expect("cut");
        let t = build(&c.mesh);
        let mut r = sm_testkit::surf3::SplitMix64(0x0615_BEEF_0000_0000 ^ (delta * 1000.0) as u64);
        let pcs: Vec<usize> = (0..m.cell_count()).collect();
        let mut list = g_cases(&m, &c.mesh, &c.parent, &pcs, &mut r);
        let faces: Vec<usize> = (0..m.face_count()).filter(|&f| m.face_right(FaceIx::new(f)).is_some() && m.face_vertices(FaceIx::new(f)).len() > 3).collect();
        list.extend(apex_cases(&m, &faces, &mut r));
        println!("W615|gfam|delta {delta}|mode {mode:?}|lines {}", list.len());
        let ec = EdgeIdx::new(&c.mesh);
        let s = Setup { m: &m, tmesh: &c.mesh, t: &t, parent: &c.parent, surf: &surf, pos_scale: None, pos_floor: 0.0, edges: &ec };
        run_cases("cut-g", &format!("delta {delta}"), &s, list.clone(), &interval_of);
        anatomy(&format!("delta {delta} cut"), &t, &c.mesh, &c.parent, &list, &hull);
        let tu = build(&m);
        let ident: Vec<u32> = (0..m.cell_count() as u32).collect();
        let eu = EdgeIdx::new(&m);
        let su = Setup { m: &m, tmesh: &m, t: &tu, parent: &ident, surf: &surf, pos_scale: None, pos_floor: 0.0, edges: &eu };
        run_cases("uncut-g", &format!("delta {delta}"), &su, list, &interval_of);
    }
}

/// An ordinary tetrahedral mesh (Kuhn split, jitter 0 and 0.1): the same families about every interior vertex v (the role of g):
/// from v toward each vertex, edge midpoint and face centroid of its star (faces and edges not incident to v), with offsets 1e-9
/// and 1e-6, random directions, and from each star vertex toward v.
#[test]
fn w615_g_family_control_ordinary_tets() {
    for jitter in [0.0, 0.1] {
        let m = crate::w615slanted::kuhn_mesh(6, 6, 4, jitter);
        let surf = Surf::new(&m);
        let ident: Vec<u32> = (0..m.cell_count() as u32).collect();
        let t = build(&m);
        let interior = |p: V3| p[0] > -0.99 && p[0] < 0.99 && p[1] > -0.99 && p[1] < 0.99 && p[2] > 0.01 && p[2] < 0.99;
        let mut r = sm_testkit::surf3::SplitMix64(0x0615_CAFE_0000_0000 ^ (jitter * 1000.0) as u64);
        let mut star: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
        for c in 0..m.cell_count() {
            let mut vs: Vec<usize> = Vec::new();
            for sf in m.cell_faces(CellIx::new(c)) {
                vs.extend(m.face_vertices(sf.face()).iter().map(|v| v.get()));
            }
            vs.sort_unstable();
            vs.dedup();
            for &v in &vs {
                if interior(crate::w615cut::pt(&m, v)) {
                    star.entry(v).or_default().push(c);
                }
            }
        }
        let mut list: Vec<(String, Case)> = Vec::new();
        let mut push = |fl: &str, kind: &str, o: V3, d: V3, both: bool| {
            let dirs: Vec<V3> = if both { vec![d, [-d[0], -d[1], -d[2]]] } else { vec![d] };
            for dd in dirs {
                list.push((fl.to_owned(), Case { kind: format!("{kind} line"), o, d: dd, start: false, span: None }));
                list.push((fl.to_owned(), Case { kind: format!("{kind} start"), o, d: dd, start: true, span: None }));
            }
        };
        for (&v, cells) in &star {
            let g = crate::w615cut::pt(&m, v);
            let fl = format!("vertex {v}");
            let mut verts: std::collections::BTreeSet<usize> = Default::default();
            let mut edges: std::collections::BTreeSet<(usize, usize)> = Default::default();
            let mut fcent: Vec<V3> = Vec::new();
            for &c in cells {
                for sf in m.cell_faces(CellIx::new(c)) {
                    let l: Vec<usize> = m.face_vertices(sf.face()).iter().map(|x| x.get()).collect();
                    if l.contains(&v) {
                        for &x in &l {
                            if x != v {
                                verts.insert(x);
                            }
                        }
                        continue;
                    }
                    let p: Vec<V3> = l.iter().map(|&x| crate::w615cut::pt(&m, x)).collect();
                    fcent.push(p.iter().fold([0.0; 3], |a, q| add(a, *q, 1.0 / p.len() as f64)));
                    for i in 0..l.len() {
                        let (a, b) = (l[i], l[(i + 1) % l.len()]);
                        edges.insert((a.min(b), a.max(b)));
                    }
                }
            }
            for &x in &verts {
                let p = crate::w615cut::pt(&m, x);
                let d = unit(crate::common::sub(p, g));
                push(&fl, "g toward piece vertex", g, d, true);
                for off in [1e-9, 1e-6] {
                    push(&fl, &format!("g+{off:e} toward piece vertex"), add(g, crate::w615cut::perp(d, &mut r), off), d, true);
                }
                if interior(p) {
                    push(&fl, "piece vertex toward g", p, [-d[0], -d[1], -d[2]], false);
                }
            }
            for &(a, b) in &edges {
                let (pa, pb) = (crate::w615cut::pt(&m, a), crate::w615cut::pt(&m, b));
                let mid = add(pa, crate::common::sub(pb, pa), 0.5);
                push(&fl, "g toward edge midpoint", g, unit(crate::common::sub(mid, g)), true);
            }
            for c in &fcent {
                push(&fl, "g toward face centroid", g, unit(crate::common::sub(*c, g)), true);
            }
            for _ in 0..48 {
                push(&fl, "g random dir", g, crate::w615cut::rdir(&mut r), true);
            }
        }
        println!("W615|gfam|control jitter {jitter}|interior vertices {}|lines {}", star.len(), list.len());
        let ec = EdgeIdx::new(&m);
        let s = Setup { m: &m, tmesh: &m, t: &t, parent: &ident, surf: &surf, pos_scale: None, pos_floor: 0.0, edges: &ec };
        run_cases("tets-g", &format!("control jitter {jitter}"), &s, list.clone(), &interval_of);
        anatomy(&format!("control jitter {jitter}"), &t, &m, &ident, &list, &Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]));
    }
}
