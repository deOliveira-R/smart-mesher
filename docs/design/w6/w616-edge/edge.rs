//! W6-16 EDGE: measurement of the near-edge losses of today's tracker on tetrahedral meshes. Copied into
//! `crates/sm-rt/tests/it/w616edge.rs` IN THE CLOUD CHECKOUT ONLY by `run.sh` (needs `w615cut.rs` and `w615slanted.rs`
//! of `../w615-cut/`). Nothing here changes the tracker.
//!
//! `control_cases` is the line generator of `w615_g_family_control_ordinary_tets` (gfam.rs), copied without change.
use crate::common::*;
use crate::w615cut::{Case, V3, add, trace, unit};
use sm_mesh_api::{CellIx, FaceIx, MeshRead};
use sm_rt::{MeshTracker, MeshTrackerBuilder};
use sm_rt_api::{BoundarySpec, BuildInput, BuildOptions, ComplementPolicy, RegionRule, Scratch, Tracker};
use std::io::Write;

pub const HULL_LO: V3 = [-1.0, -1.0, 0.0];
pub const HULL_HI: V3 = [1.0, 1.0, 1.0];
pub const SUM_TOL: f64 = 1e-9;

pub fn out_dir() -> std::path::PathBuf {
    let d = std::env::var("W616_OUT").unwrap_or_else(|_| "/tmp/w616".into());
    std::fs::create_dir_all(&d).expect("out dir");
    d.into()
}

pub fn build_opts(m: &dyn MeshRead, o: &BuildOptions) -> MeshTracker {
    let (regions, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
    let input = BuildInput::Mesh(sm_rt_api::MeshInput::new(m, &regions, &bnd, &comp));
    MeshTrackerBuilder.build_concrete(&input, o).expect("build").0
}

/// The options of the W6-15 count: recovery off, planarity 1e-9, default `tol.linear`.
pub fn opts_w615() -> BuildOptions {
    let mut o = opts_fail();
    o.planarity_tol = 1e-9;
    o
}

/// The lines of `w615_g_family_control_ordinary_tets`, verbatim (same seed, same order of the random draws).
pub fn control_cases(m: &dyn MeshRead, jitter: f64) -> Vec<(String, Case)> {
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
            if interior(crate::w615cut::pt(m, v)) {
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
        let g = crate::w615cut::pt(m, v);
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
                let p: Vec<V3> = l.iter().map(|&x| crate::w615cut::pt(m, x)).collect();
                fcent.push(p.iter().fold([0.0; 3], |a, q| add(a, *q, 1.0 / p.len() as f64)));
                for i in 0..l.len() {
                    let (a, b) = (l[i], l[(i + 1) % l.len()]);
                    edges.insert((a.min(b), a.max(b)));
                }
            }
        }
        for &x in &verts {
            let p = crate::w615cut::pt(m, x);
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
            let (pa, pb) = (crate::w615cut::pt(m, a), crate::w615cut::pt(m, b));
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
    list
}

pub fn hull() -> Convex {
    Convex::boxed(HULL_LO, HULL_HI)
}

/// The start point and the expected length of a case, or `None` when its line misses the hull.
pub fn stretch(c: &Case) -> Option<(V3, f64)> {
    let (tin, tout) = hull().clip(c.o, c.d)?;
    let tin = if c.start { 0.0 } else { tin };
    Some((add(c.o, c.d, tin), tout - tin))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fate {
    Ok,
    Lost,
    SumOff,
}

pub fn fate(t: &MeshTracker, p0: V3, d: V3, len: f64, sc: &mut Scratch) -> (Fate, f64, Vec<(u32, f64)>) {
    let l = trace(t, p0, d, sc);
    let f = if l.lost {
        Fate::Lost
    } else if (l.sum - len).abs() > SUM_TOL {
        Fate::SumOff
    } else {
        Fate::Ok
    };
    (f, l.sum - len, l.steps)
}

/// `[lost, sum off]` over a list, with the per-kind split.
pub fn count(t: &MeshTracker, list: &[(String, Case)]) -> ([usize; 2], std::collections::BTreeMap<String, [usize; 3]>) {
    use rayon::prelude::*;
    let res: Vec<Option<(Fate, &str)>> = list
        .par_iter()
        .map_init(Scratch::new, |sc, (_, c)| stretch(c).map(|(p0, len)| (fate(t, p0, c.d, len, sc).0, c.kind.as_str())))
        .collect();
    let mut tot = [0; 2];
    let mut kinds: std::collections::BTreeMap<String, [usize; 3]> = Default::default();
    for (f, k) in res.into_iter().flatten() {
        let e = kinds.entry(k.to_owned()).or_default();
        e[2] += 1;
        if f == Fate::Lost {
            tot[0] += 1;
            e[0] += 1;
        }
        if f == Fate::SumOff {
            tot[1] += 1;
            e[1] += 1;
        }
    }
    (tot, kinds)
}

fn v(a: V3) -> String {
    format!("[{:?},{:?},{:?}]", a[0], a[1], a[2])
}

/// Mesh and every line with the tracker's steps, for the Python classifier (`classify.py`).
fn dump(path: &std::path::Path, m: &dyn MeshRead, t: &MeshTracker, list: &[(String, Case)]) {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).expect("dump"));
    let verts: Vec<String> = (0..m.vertex_count()).map(|i| v(crate::w615cut::pt(m, i))).collect();
    let faces: Vec<String> = (0..m.face_count())
        .map(|i| {
            let fi = FaceIx::new(i);
            let ring: Vec<usize> = m.face_vertices(fi).iter().map(|x| x.get()).collect();
            format!("[{ring:?},{},{}]", m.face_left(fi).get(), m.face_right(fi).map_or(-1, |c| c.get() as i64))
        })
        .collect();
    writeln!(f, "{{\"tol\":{:?},\"cells\":{},\"verts\":[{}],\"faces\":[{}]}}", t.info().tol.linear, m.cell_count(), verts.join(","), faces.join(","))
        .expect("write");
    let mut sc = Scratch::new();
    for (i, (fl, c)) in list.iter().enumerate() {
        let Some((p0, len)) = stretch(c) else { continue };
        let st = t.init_state(sm_core::Point3::new(p0[0], p0[1], p0[2]), sm_core::Vector3::new(c.d[0], c.d[1], c.d[2]), None, &mut sc);
        let cell = st.ok().map_or(-1, |s| if s.cell.is_none() { -1 } else { s.cell.get() as i64 });
        let (ft, err, steps) = fate(t, p0, c.d, len, &mut sc);
        let s: Vec<String> = steps.iter().map(|s| format!("[{},{:?}]", i64::from(s.0 as i32), s.1)).collect();
        writeln!(
            f,
            "{{\"i\":{i},\"fl\":\"{fl}\",\"kind\":\"{}\",\"start\":{},\"p0\":{},\"d\":{},\"len\":{:?},\"cell\":{cell},\"fate\":\"{ft:?}\",\"err\":{:?},\"steps\":[{}]}}",
            c.kind,
            c.start,
            v(p0),
            v(c.d),
            len,
            err,
            s.join(",")
        )
        .expect("write");
    }
}

/// The counts of W6-15 (must be 484 / 838 and 512 / 120), then the same lines under: the client's default options
/// (`Nudge { tries: 3 }`), other values of the BUILD OPTION `tol.linear` (an experiment, not a proposal), and
/// `planarity_tol = -1`, which classifies no cell convex, so every tetrahedron runs `exit_generic`.
#[test]
fn w616_counts() {
    for jitter in [0.0, 0.1] {
        let m = crate::w615slanted::kuhn_mesh(6, 6, 4, jitter);
        let list = control_cases(&m, jitter);
        let t = build_opts(&m, &opts_w615());
        let (tot, kinds) = count(&t, &list);
        println!("W616|counts|jitter {jitter}|w615 options|tol {:e}|lines {}|lost {}|sum off {}", t.info().tol.linear, list.len(), tot[0], tot[1]);
        for (k, c) in &kinds {
            println!("W616|kind|jitter {jitter}|{k}|lines {}|lost {}|sum off {}", c[2], c[0], c[1]);
        }
        dump(&out_dir().join(format!("kuhn-{jitter}.jsonl")), &m, &t, &list);

        let mut co = BuildOptions::default();
        co.planarity_tol = 1e-9;
        let client = build_opts(&m, &co);
        let (c, _) = count(&client, &list);
        println!("W616|counts|jitter {jitter}|default recovery|lost {}|sum off {}|nudges {}", c[0], c[1], client.nudge_count());

        for tol in [1e-6, 1e-7, 1e-9, 1e-12, 1e-14, 1e-16, 0.0] {
            let mut o = opts_w615();
            o.tol.linear = tol;
            let t = build_opts(&m, &o);
            let (c, _) = count(&t, &list);
            println!("W616|tol scan|jitter {jitter}|tol {tol:e}|lost {}|sum off {}", c[0], c[1]);
        }
        for tol in [1e-6, 1e-12] {
            let mut o = opts_w615();
            o.tol.linear = tol;
            o.planarity_tol = -1.0;
            let t = build_opts(&m, &o);
            let (c, _) = count(&t, &list);
            println!("W616|generic path|jitter {jitter}|tol {tol:e}|lost {}|sum off {}", c[0], c[1]);
        }
    }
}

/// Sensitivity: every failing line again with its start point moved perpendicular to the line by a fixed ladder (and by
/// one ulp in each coordinate), from the same start cell located afresh.
#[test]
fn w616_ladder() {
    use rayon::prelude::*;
    for jitter in [0.0, 0.1] {
        let m = crate::w615slanted::kuhn_mesh(6, 6, 4, jitter);
        let list = control_cases(&m, jitter);
        let t = build_opts(&m, &opts_w615());
        let mut sc = Scratch::new();
        let failing: Vec<(V3, V3, f64, Fate)> = list
            .iter()
            .filter_map(|(_, c)| {
                let (p0, len) = stretch(c)?;
                let f = fate(&t, p0, c.d, len, &mut sc).0;
                (f != Fate::Ok).then_some((p0, c.d, len, f))
            })
            .collect();
        for off in [0.0, 1e-14, 1e-12, 1e-9, 1e-7, 1e-5] {
            // off = 0.0 stands for one ulp: all 6 single-coordinate neighbours.
            let res: Vec<[usize; 4]> = failing
                .par_iter()
                .enumerate()
                .map_init(Scratch::new, |sc, (i, &(p0, d, len, f))| {
                    let mut r = sm_testkit::surf3::SplitMix64(0x0616_1ADD_0000_0000 ^ i as u64);
                    let pts: Vec<V3> = if off == 0.0 {
                        (0..6)
                            .map(|k| {
                                let mut p = p0;
                                p[k / 2] = if k % 2 == 0 { p[k / 2].next_up() } else { p[k / 2].next_down() };
                                p
                            })
                            .collect()
                    } else {
                        (0..6).map(|_| add(p0, crate::w615cut::perp(d, &mut r), off)).collect()
                    };
                    let mut c = [0usize; 4];
                    for p in pts {
                        let g = fate(&t, p, d, len, sc).0;
                        c[0] += 1;
                        c[1] += usize::from(g == Fate::Lost);
                        c[2] += usize::from(g == Fate::SumOff);
                        c[3] += usize::from(g == f);
                    }
                    c
                })
                .collect();
            let s = res.iter().fold([0usize; 4], |a, b| [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]);
            let label = if off == 0.0 { "1 ulp".to_owned() } else { format!("{off:e}") };
            println!("W616|ladder|jitter {jitter}|failing {}|move {label}|trials {}|lost {}|sum off {}|same fate {}", failing.len(), s[0], s[1], s[2], s[3]);
        }
    }
}

/// Outward unit normal and offset of the four faces of a tetrahedron given by its corners.
pub fn tet_planes(c: &[V3; 4]) -> [(V3, f64); 4] {
    let mut out = [([0.0; 3], 0.0); 4];
    for (i, o) in out.iter_mut().enumerate() {
        let f: Vec<V3> = (0..4).filter(|&k| k != i).map(|k| c[k]).collect();
        let mut n = unit(cross(sub(f[1], f[0]), sub(f[2], f[0])));
        if dot(n, sub(c[i], f[0])) > 0.0 {
            n = [-n[0], -n[1], -n[2]];
        }
        *o = (n, dot(n, f[0]));
    }
    out
}

pub fn corners(m: &dyn MeshRead, c: usize) -> [V3; 4] {
    let mut vs: Vec<usize> = Vec::new();
    for sf in m.cell_faces(CellIx::new(c)) {
        vs.extend(m.face_vertices(sf.face()).iter().map(|v| v.get()));
    }
    vs.sort_unstable();
    vs.dedup();
    [0, 1, 2, 3].map(|k| crate::w615cut::pt(m, vs[k]))
}

/// The distance `p` lies outside the tetrahedron (negative inside).
pub fn outside_by(pl: &[(V3, f64); 4], p: V3) -> f64 {
    pl.iter().map(|&(n, d)| dot(n, p) - d).fold(f64::NEG_INFINITY, f64::max)
}

/// Parameter interval of `p + t d` in the tetrahedron.
fn clip_tet(pl: &[(V3, f64); 4], p: V3, d: V3) -> Option<(f64, f64)> {
    Convex { planes: pl.to_vec() }.clip(p, d)
}

/// Length from `p` to the first point where `p + t d` leaves the union of the tetrahedra (gaps of at most 1e-12 closed).
fn length_in_union(tets: &[[V3; 4]], p: V3, d: V3) -> f64 {
    let mut iv: Vec<(f64, f64)> = tets.iter().filter_map(|c| clip_tet(&tet_planes(c), p, d)).collect();
    iv.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut end = 0.0f64;
    for (a, b) in iv {
        if a > end + 1e-12 {
            break;
        }
        end = end.max(b);
    }
    end
}

/// A mesh of the given tetrahedra (corner points), points shared by value, cells in the given order.
pub fn tet_mesh(tets: &[[V3; 4]]) -> sm_mesh_api::reference::ReferenceMesh {
    use sm_testkit::meshes::{CellSpec, build_mesh};
    let mut pts: Vec<V3> = Vec::new();
    let mut cells = Vec::new();
    for t in tets {
        let mut ix: Vec<usize> = t
            .iter()
            .map(|p| {
                pts.iter().position(|q| q == p).unwrap_or_else(|| {
                    pts.push(*p);
                    pts.len() - 1
                })
            })
            .collect();
        if dot(sub(t[1], t[0]), cross(sub(t[2], t[0]), sub(t[3], t[0]))) < 0.0 {
            ix.swap(1, 2);
        }
        cells.push(CellSpec::Template(sm_mesh_api::CellShape::Tet, ix));
    }
    build_mesh(&pts, &cells, &mut sm_mesh_api::SerialAlloc::new()).expect("sub-mesh")
}

/// The fate of the line on the sub-mesh alone, when the sub-mesh builds.
fn fate_on(tets: &[[V3; 4]], p: V3, d: V3, sc: &mut Scratch) -> Option<(Fate, f64, Vec<(u32, f64)>)> {
    // the sub-mesh must still hold the line: a set where the line has nowhere to go shows nothing
    if length_in_union(tets, p, d) <= 1e-3 {
        return None;
    }
    let m = std::panic::catch_unwind(|| tet_mesh(tets)).ok()?;
    let (regions, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
    let input = BuildInput::Mesh(sm_rt_api::MeshInput::new(&m, &regions, &bnd, &comp));
    let t = MeshTrackerBuilder.build_concrete(&input, &opts_w615()).ok()?.0;
    Some(fate(&t, p, d, length_in_union(tets, p, d), sc))
}

/// Smallest reproducers: for every failing line, drop tetrahedra one at a time while the line still has the same fate
/// on what is left; keep the case with the fewest tetrahedra (first in list order among equals).
#[test]
fn w616_reproducers() {
    std::panic::set_hook(Box::new(|_| {}));
    for jitter in [0.0, 0.1] {
        let m = crate::w615slanted::kuhn_mesh(6, 6, 4, jitter);
        let list = control_cases(&m, jitter);
        let t = build_opts(&m, &opts_w615());
        let all: Vec<[V3; 4]> = (0..m.cell_count()).map(|c| corners(&m, c)).collect();
        let planes: Vec<_> = all.iter().map(tet_planes).collect();
        let mut sc = Scratch::new();
        let mut best: std::collections::BTreeMap<&str, (usize, usize, Vec<usize>, V3, V3)> = Default::default();
        for (i, (_, c)) in list.iter().enumerate() {
            let Some((p0, len)) = stretch(c) else { continue };
            let (f, _, steps) = fate(&t, p0, c.d, len, &mut sc);
            if f == Fate::Ok {
                continue;
            }
            let class = if f == Fate::Lost { "lost" } else { "sum off" };
            if best.get(class).is_some_and(|b| b.0 <= 2) {
                continue;
            }
            let mut set: std::collections::BTreeSet<usize> = steps.iter().map(|s| s.0 as usize).filter(|&c| c < all.len()).collect();
            set.extend((0..all.len()).filter(|&c| outside_by(&planes[c], p0) <= 2e-6 && crate::common::dot(crate::common::sub(all[c][0], p0), crate::common::sub(all[c][0], p0)) < 1.0));
            let tets = |s: &std::collections::BTreeSet<usize>| s.iter().map(|&c| all[c]).collect::<Vec<_>>();
            if fate_on(&tets(&set), p0, c.d, &mut sc).is_none_or(|x| x.0 != f) {
                continue;
            }
            for c2 in set.clone().into_iter().rev() {
                let mut s = set.clone();
                s.remove(&c2);
                if !s.is_empty() && fate_on(&tets(&s), p0, c.d, &mut sc).is_some_and(|x| x.0 == f) {
                    set = s;
                }
            }
            if best.get(class).is_none_or(|b| set.len() < b.0) {
                best.insert(class, (set.len(), i, set.into_iter().collect(), p0, c.d));
            }
        }
        for (class, (n, i, cells, p0, d)) in best {
            let tets: Vec<[V3; 4]> = cells.iter().map(|&c| all[c]).collect();
            let (f, err, steps) = fate_on(&tets, p0, d, &mut sc).expect("kept");
            println!("W616|repro|jitter {jitter}|{class}|tets {n}|line {i} ({})|p0 {p0:?}|d {d:?}|cells of the 6x6x4 mesh {cells:?}", list[i].1.kind);
            println!("W616|repro|jitter {jitter}|{class}|fate {f:?}|sum - length {err:e}|length to the sub-mesh exit {:?}|steps (cell, dist) {steps:?}", length_in_union(&tets, p0, d));
            for (k, t) in tets.iter().enumerate() {
                let pl = tet_planes(t);
                println!("W616|repro|jitter {jitter}|{class}|cell {k}|corners {t:?}|start outside by {:e}|line interval {:?}", outside_by(&pl, p0), clip_tet(&pl, p0, d));
            }
        }
    }
}
