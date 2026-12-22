//! W6-16 EDGE: measurement of the near-edge losses of today's tracker on tetrahedral meshes. Copied into
//! `crates/sm-rt/tests/it/w616edge.rs` IN THE CLOUD CHECKOUT ONLY by `run.sh` (needs `w615cut.rs` and `w615slanted.rs`
//! of `../w615-cut/`). Nothing here changes the tracker.
//!
//! `control_cases` is the line generator of `w615_g_family_control_ordinary_tets` (gfam.rs), copied without change.
use crate::common::*;
use crate::w615cut::{Case, V3, add, trace, unit};
// `add(a, b, k) = a + k b`, `sub`, `dot`, `cross` of the harness.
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
    dump_in(path, m, t, list, 1.0, [0.0; 3]);
}

/// The hull of a box `scale` times the unit model's, moved by `shift`.
fn placed_hull(scale: f64, shift: V3) -> Convex {
    Convex::boxed(add([-scale, -scale, 0.0], shift, 1.0), add([scale, scale, scale], shift, 1.0))
}

/// The coordinate magnitude of that box, which the far threshold is relative to: the scale itself when not shifted.
fn magnitude(scale: f64, shift: V3) -> f64 {
    if shift == [0.0; 3] { scale } else { shift.iter().fold(0.0f64, |a, x| a.max(x.abs())) + scale }
}

/// `dump` for a mesh whose box is `scale` times the unit model's, moved by `shift`.
fn dump_in(path: &std::path::Path, m: &dyn MeshRead, t: &MeshTracker, list: &[(String, Case)], scale: f64, shift: V3) {
    let hull = placed_hull(scale, shift);
    let mag = magnitude(scale, shift);
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).expect("dump"));
    let verts: Vec<String> = (0..m.vertex_count()).map(|i| v(crate::w615cut::pt(m, i))).collect();
    let faces: Vec<String> = (0..m.face_count())
        .map(|i| {
            let fi = FaceIx::new(i);
            let ring: Vec<usize> = m.face_vertices(fi).iter().map(|x| x.get()).collect();
            format!("[{ring:?},{},{}]", m.face_left(fi).get(), m.face_right(fi).map_or(-1, |c| c.get() as i64))
        })
        .collect();
    writeln!(f, "{{\"scale\":{scale:?},\"mag\":{mag:?},\"tol\":{:?},\"cells\":{},\"verts\":[{}],\"faces\":[{}]}}", t.info().tol.linear, m.cell_count(), verts.join(","), faces.join(","))
        .expect("write");
    let mut sc = Scratch::new();
    for (i, (fl, c)) in list.iter().enumerate() {
        // every case of a scaled dump is a start on its point
        let Some((tin, tout)) = hull.clip(c.o, c.d) else { continue };
        let tin = if c.start { 0.0 } else { tin };
        let (p0, len) = (add(c.o, c.d, tin), tout - tin);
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
        {
            use rayon::prelude::*;
            // every line by the distance of its start and of its whole stretch to the nearest edge (threshold: tol)
            let res: Vec<(bool, bool, Fate)> = list
                .par_iter()
                .map_init(Scratch::new, |sc, (_, c)| {
                    stretch(c).map(|(p0, len)| {
                        let near = crate::w615cut::min_edge_dist(&m, p0, p0) <= 1e-6;
                        let pass = crate::w615cut::min_edge_dist(&m, p0, add(p0, c.d, len)) <= 1e-6;
                        (near, pass, fate(&t, p0, c.d, len, sc).0)
                    })
                })
                .flatten()
                .collect();
            for (label, near, pass) in [("start within 1e-6 of an edge", true, true), ("start farther, line passes within 1e-6", false, true), ("never within 1e-6", false, false)] {
                let sel: Vec<_> = res.iter().filter(|r| r.0 == near && r.1 == pass).collect();
                let n = |f: Fate| sel.iter().filter(|r| r.2 == f).count();
                println!("W616|starts and flight|jitter {jitter}|{label}|lines {}|lost {}|sum off {}", sel.len(), n(Fate::Lost), n(Fate::SumOff));
            }
        }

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
            // the sub-mesh itself, for the per-face table of `traces.py starts`
            let sub = tet_mesh(&tets);
            let one = (class.to_owned(), Case { kind: class.to_owned(), o: p0, d, start: true, span: None });
            dump(&out_dir().join(format!("repro-{jitter}-{}.jsonl", class.replace(' ', "-"))), &sub, &build_opts(&sub, &opts_w615()), &[one]);
            for (k, t) in tets.iter().enumerate() {
                let pl = tet_planes(t);
                println!("W616|repro|jitter {jitter}|{class}|cell {k}|corners {t:?}|start outside by {:e}|line interval {:?}", outside_by(&pl, p0), clip_tet(&pl, p0, d));
            }
        }
    }
}

// ----------------------------------------------------------------------------------------------------------------------
// Lines in flight and generic starts. Everything below (meshes, strata, sizes, seeds, the one geometric rejection) was
// written before the first run.

/// Far-cell threshold of `classify.py`, relative to the coordinate scale.
const FAR: f64 = 1e-12;

struct Field {
    m: sm_mesh_api::reference::ReferenceMesh,
    t: MeshTracker,
    planes: Vec<[(V3, f64); 4]>,
    corners: Vec<[V3; 4]>,
    /// Box half-widths and height are `scale` times the unit model's.
    scale: f64,
    /// The box is moved by this.
    shift: V3,
}

fn scaled(m: &sm_mesh_api::reference::ReferenceMesh, s: f64) -> sm_mesh_api::reference::ReferenceMesh {
    placed(m, s, [0.0; 3])
}

/// The same tetrahedra with the coordinates times `s`, plus `shift`.
fn placed(m: &sm_mesh_api::reference::ReferenceMesh, s: f64, shift: V3) -> sm_mesh_api::reference::ReferenceMesh {
    use sm_testkit::meshes::{CellSpec, build_mesh};
    let pts: Vec<V3> = (0..m.vertex_count())
        .map(|i| {
            let p = crate::w615cut::pt(m, i);
            add([p[0] * s, p[1] * s, p[2] * s], shift, 1.0)
        })
        .collect();
    let cells: Vec<CellSpec> = (0..m.cell_count())
        .map(|c| {
            let mut vs: Vec<usize> = m.cell_faces(CellIx::new(c)).iter().flat_map(|sf| m.face_vertices(sf.face()).iter().map(|v| v.get())).collect();
            vs.sort_unstable();
            vs.dedup();
            if dot(sub(pts[vs[1]], pts[vs[0]]), cross(sub(pts[vs[2]], pts[vs[0]]), sub(pts[vs[3]], pts[vs[0]]))) < 0.0 {
                vs.swap(1, 2);
            }
            CellSpec::Template(sm_mesh_api::CellShape::Tet, vs)
        })
        .collect();
    build_mesh(&pts, &cells, &mut sm_mesh_api::SerialAlloc::new()).expect("scaled mesh")
}

impl Field {
    fn new(m: sm_mesh_api::reference::ReferenceMesh, scale: f64) -> Self {
        Self::at(m, scale, [0.0; 3])
    }

    /// `m` is already placed (`placed(.., scale, shift)`).
    fn at(m: sm_mesh_api::reference::ReferenceMesh, scale: f64, shift: V3) -> Self {
        let t = build_opts(&m, &opts_w615());
        let corners: Vec<[V3; 4]> = (0..m.cell_count()).map(|c| corners(&m, c)).collect();
        let planes = corners.iter().map(tet_planes).collect();
        Self { m, t, planes, corners, scale, shift }
    }

    fn hull(&self) -> Convex {
        placed_hull(self.scale, self.shift)
    }

    /// Whether `p` is inside the box (open) and at least 1e-5 from every face plane of every cell that decides it.
    fn clear_start(&self, p: V3) -> bool {
        let (s, q) = (self.scale, sub(p, self.shift));
        let in_box = q[0].abs() < s && q[1].abs() < s && q[2] > 0.0 && q[2] < s;
        in_box && self.planes.iter().all(|pl| outside_by(pl, p) > 1e-5 || pl.iter().all(|&(n, o)| o - dot(n, p) > 1e-5))
    }

    /// Over the faces of the cells the walk of this line visits: the smallest `|n.d|` (normals of `tet_planes`), and
    /// whether some face has it at most 1e-15 (rounding) or in (1e-15, 1e-9] (the band the skip does damage in).
    fn tilts(&self, p0: V3, d: V3, sc: &mut Scratch) -> (f64, bool, bool) {
        let len = self.hull().clip(p0, d).map_or(0.0, |x| x.1);
        let (mut min, mut round, mut band) = (f64::INFINITY, false, false);
        for (c, _) in fate(&self.t, p0, d, len, sc).2 {
            if let Some(pl) = self.planes.get(c as usize) {
                for &(n, _) in pl {
                    let md = dot(n, d).abs();
                    min = min.min(md);
                    round |= md <= 1e-15;
                    band |= md > 1e-15 && md <= 1e-9;
                }
            }
        }
        (min, round, band)
    }

    /// Whether `p` lies within `2 tol` of a face plane of the cell the tracker locates it in.
    fn start_near_a_face(&self, p: V3, d: V3, sc: &mut Scratch) -> bool {
        let st = self.t.init_state(sm_core::Point3::new(p[0], p[1], p[2]), sm_core::Vector3::new(d[0], d[1], d[2]), None, sc);
        let tol = self.t.info().tol.linear;
        st.ok().is_none_or(|s| s.cell.is_none() || self.planes[s.cell.get()].iter().any(|&(n, o)| (o - dot(n, p)).abs() <= 2.0 * tol))
    }

    /// `(fate, books a far cell, closest approach to an edge of a traversed cell)`.
    fn run(&self, p0: V3, d: V3, sc: &mut Scratch, edges: bool) -> (Fate, bool, f64) {
        let len = self.hull().clip(p0, d).map_or(0.0, |x| x.1);
        let (f, _, steps) = fate(&self.t, p0, d, len, sc);
        let (mut at, mut far, mut near) = (0.0, false, f64::INFINITY);
        for &(c, t) in &steps {
            let c = c as usize;
            if c < self.planes.len() {
                if t > 1e-9 * self.scale {
                    far |= [at, at + t].iter().any(|&x| outside_by(&self.planes[c], add(p0, d, x)) > FAR * magnitude(self.scale, self.shift));
                }
                if edges {
                    let k = &self.corners[c];
                    for i in 0..4 {
                        for j in i + 1..4 {
                            near = near.min(line_segment(p0, d, k[i], k[j]));
                        }
                    }
                }
            }
            at += t;
        }
        (f, far, near)
    }
}

/// Distance between the line `p + t d` (unit `d`) and the segment `a b`.
fn line_segment(p: V3, d: V3, a: V3, b: V3) -> f64 {
    let across = |v: V3| add(v, d, -dot(v, d));
    let (u, w) = (across(sub(a, p)), across(sub(b, a)));
    let ww = dot(w, w);
    let s = if ww > 0.0 { (-dot(u, w) / ww).clamp(0.0, 1.0) } else { 0.0 };
    let q = add(u, w, s);
    dot(q, q).sqrt()
}

fn decade_bin(x: f64) -> usize {
    (0..8).find(|&i| x < 10f64.powi(-14 + 2 * i as i32)).unwrap_or(8)
}

/// `[lines, lost, sum off, far cell]`.
fn add4(a: [usize; 4], r: (Fate, bool, f64)) -> [usize; 4] {
    [a[0] + 1, a[1] + usize::from(r.0 == Fate::Lost), a[2] + usize::from(r.0 == Fate::SumOff), a[3] + usize::from(r.1)]
}

fn uni(r: &mut sm_testkit::surf3::SplitMix64) -> f64 {
    0.5 * (r.unit() + 1.0)
}

/// Running summary of `Field::tilts` over a set of lines.
#[derive(Clone, Copy)]
struct Nd {
    min: f64,
    rounding: usize,
    band: usize,
}

impl Default for Nd {
    fn default() -> Self {
        Self { min: f64::INFINITY, rounding: 0, band: 0 }
    }
}

impl Nd {
    fn add(self, x: (f64, bool, bool)) -> Self {
        Self { min: self.min.min(x.0), rounding: self.rounding + usize::from(x.1), band: self.band + usize::from(x.2) }
    }

    fn merge(self, o: Self) -> Self {
        Self { min: self.min.min(o.min), rounding: self.rounding + o.rounding, band: self.band + o.band }
    }
}

impl std::fmt::Display for Nd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "smallest |n.d| {:e}|lines with a face at |n.d| <= 1e-15: {}|lines with a face at |n.d| in (1e-15, 1e-9]: {}", self.min, self.rounding, self.band)
    }
}

/// Generic rays: start uniform in the box, direction uniform; the closest approach to an edge as a histogram.
#[test]
fn w616_generic() {
    use rayon::prelude::*;
    let unit_box: [(&str, usize, usize, usize, f64, f64); 4] =
        [("K0 6x6x4", 6, 6, 4, 0.0, 1.0), ("K 6x6x4", 6, 6, 4, 0.1, 1.0), ("R 30x30x30", 30, 30, 30, 0.1, 1.0), ("R100 30x30x30 x100", 30, 30, 30, 0.1, 100.0)];
    for (name, nx, ny, nz, jitter, s) in unit_box {
        let base = crate::w615slanted::kuhn_mesh(nx, ny, nz, jitter);
        let f = Field::new(if s == 1.0 { base } else { scaled(&base, s) }, s);
        let n = 2_000_000usize;
        let tot_hist = (0..n)
            .into_par_iter()
            .map_init(Scratch::new, |sc, i| {
                let mut r = sm_testkit::surf3::SplitMix64(0x0616_6E4E_0000_0000u64.wrapping_add((i as u64) << 8));
                let p = [s * r.unit(), s * r.unit(), s * uni(&mut r)];
                let d = unit(crate::w615cut::rdir(&mut r));
                // `rdir` covers z >= 0; the sign flip makes it the whole sphere
                let d = if r.unit() < 0.0 { [-d[0], -d[1], -d[2]] } else { d };
                let nd = f.tilts(p, d, sc);
                let r = f.run(p, d, sc, true);
                // far cells are booked by starts within `tol` or by a walk in flight: count the second apart
                let flight_far = r.1 && !f.start_near_a_face(p, d, sc);
                (r, flight_far, nd)
            })
            .fold(
                || ([0usize; 4], [0usize; 9], Nd::default()),
                |(a, mut h, m), (r, ff, nd)| {
                    h[decade_bin(r.2 / s)] += 1;
                    let mut a = add4(a, r);
                    a[0] += if ff { 1 << 32 } else { 0 };
                    (a, h, m.add(nd))
                },
            )
            .reduce(
                || ([0usize; 4], [0usize; 9], Nd::default()),
                |a, b| {
                    let mut t = a.0;
                    let mut h = a.1;
                    for i in 0..4 {
                        t[i] += b.0[i];
                    }
                    for i in 0..9 {
                        h[i] += b.1[i];
                    }
                    (t, h, a.2.merge(b.2))
                },
            );
        let (tot, hist, nd) = tot_hist;
        println!(
            "W616|generic|{name}|cells {}|rays {}|lost {}|sum off {}|far cell {}|far cell with a start farther than 2 tol from the faces of its first cell {}|closest edge approach / scale, bins <1e-14,<1e-12,...,<1,>=1 {hist:?}",
            f.m.cell_count(),
            tot[0] & 0xffff_ffff,
            tot[1],
            tot[2],
            tot[3],
            tot[0] >> 32
        );
        println!("W616|near parallel|generic|{name}|{nd}");
    }
}

/// Interior edges, interior vertices and interior faces of the unit-box mesh.
fn features(f: &Field) -> (Vec<[V3; 2]>, Vec<V3>, Vec<[V3; 3]>) {
    let inside = |p: V3| p[0].abs() < 0.99 && p[1].abs() < 0.99 && p[2] > 0.01 && p[2] < 0.99;
    let pt = |i: usize| crate::w615cut::pt(&f.m, i);
    let mut edges = std::collections::BTreeSet::new();
    let mut faces = Vec::new();
    for i in 0..f.m.face_count() {
        let fi = FaceIx::new(i);
        let l: Vec<usize> = f.m.face_vertices(fi).iter().map(|v| v.get()).collect();
        for k in 0..3 {
            let (a, b) = (l[k], l[(k + 1) % 3]);
            if inside(pt(a)) && inside(pt(b)) {
                edges.insert((a.min(b), a.max(b)));
            }
        }
        if f.m.face_right(fi).is_some() {
            faces.push([pt(l[0]), pt(l[1]), pt(l[2])]);
        }
    }
    let verts = (0..f.m.vertex_count()).map(pt).filter(|&p| inside(p)).collect();
    (edges.into_iter().map(|(a, b)| [pt(a), pt(b)]).collect(), verts, faces)
}

/// Lines that start at least 1e-5 (10 `tol`) from every edge and face and pass at a distance `r` from an edge, a vertex
/// or along a face. A draw whose start is nearer than that, or outside the box, is drawn again (decided from geometry,
/// before the tracker runs).
#[test]
fn w616_flight() {
    use rayon::prelude::*;
    for jitter in [0.0, 0.1] {
        let f = Field::new(crate::w615slanted::kuhn_mesh(6, 6, 4, jitter), 1.0);
        let (edges, verts, faces) = features(&f);
        if jitter > 0.0 {
            let max = edges.iter().fold(0.0f64, |m, e| {
                let along = unit(sub(e[1], e[0]));
                let held = |k: &[V3; 4]| k.contains(&e[0]) && k.contains(&e[1]);
                (0..f.corners.len()).filter(|&c| held(&f.corners[c])).fold(m, |m, c| {
                    // a face holds the edge when the corner opposite to it is not an end of the edge
                    (0..4).filter(|&i| f.corners[c][i] != e[0] && f.corners[c][i] != e[1]).fold(m, |m, i| m.max(dot(f.planes[c][i].0, along).abs()))
                })
            });
            println!("W616|near parallel|jitter {jitter}|interior edges {}|largest |n.d| of the direction exactly along an edge against the faces holding it {max:e}", edges.len());
        }
        let mut classes = vec!["edge, random direction", "edge, angle 1e-2", "edge, angle 1e-4", "vertex, random direction", "face, angle 1e-4"];
        // exactly parallel to an edge (the family that fails at the start). Not on the flat grid: there the line of an
        // edge is a grid line, and no start on it is clear of the faces.
        if jitter > 0.0 {
            classes.push("edge, parallel");
        }
        for class in classes {
            for off in [0.0, 1e-16, 1e-14, 1e-12, 1e-10, 1e-8, 1e-7, 3e-7, 1e-6, 3e-6] {
                let n = 20_000usize;
                let res: Vec<((Fate, bool, f64), (f64, bool, bool))> = (0..n)
                    .into_par_iter()
                    .map_init(Scratch::new, |sc, i| {
                        let mut r = sm_testkit::surf3::SplitMix64(0x0616_F11E_0000_0000u64.wrapping_add((i as u64) << 16));
                        loop {
                            let dir = crate::w615cut::rdir(&mut r);
                            let dir = if r.unit() < 0.0 { [-dir[0], -dir[1], -dir[2]] } else { dir };
                            let (target, d) = if class.starts_with("edge") {
                                let e = edges[(uni(&mut r) * edges.len() as f64) as usize % edges.len()];
                                let q = add(e[0], sub(e[1], e[0]), 0.1 + 0.8 * uni(&mut r));
                                let along = unit(sub(e[1], e[0]));
                                let d = if class.ends_with("parallel") {
                                    if r.unit() < 0.0 { [-along[0], -along[1], -along[2]] } else { along }
                                } else if class.ends_with("1e-2") {
                                    unit(add(along, crate::w615cut::perp(along, &mut r), 1e-2))
                                } else if class.ends_with("1e-4") {
                                    unit(add(along, crate::w615cut::perp(along, &mut r), 1e-4))
                                } else {
                                    dir
                                };
                                (q, d)
                            } else if class.starts_with("vertex") {
                                (verts[(uni(&mut r) * verts.len() as f64) as usize % verts.len()], dir)
                            } else {
                                let t = faces[(uni(&mut r) * faces.len() as f64) as usize % faces.len()];
                                let (mut a, mut b) = (uni(&mut r), uni(&mut r));
                                if a + b > 1.0 {
                                    (a, b) = (1.0 - a, 1.0 - b);
                                }
                                let q = add(add(t[0], sub(t[1], t[0]), a), sub(t[2], t[0]), b);
                                let nrm = unit(cross(sub(t[1], t[0]), sub(t[2], t[0])));
                                (q, unit(add(crate::w615cut::perp(nrm, &mut r), nrm, 1e-4)))
                            };
                            let aim = add(target, crate::w615cut::perp(d, &mut r), off);
                            let p0 = add(aim, d, -(0.15 + 0.15 * uni(&mut r)));
                            let in_box = p0[0].abs() < 1.0 && p0[1].abs() < 1.0 && p0[2] > 0.0 && p0[2] < 1.0;
                            let clear = in_box && f.planes.iter().all(|pl| outside_by(pl, p0) > 1e-5 || pl.iter().all(|&(n, o)| o - dot(n, p0) > 1e-5));
                            if clear {
                                return (f.run(p0, d, sc, true), f.tilts(p0, d, sc));
                            }
                        }
                    })
                    .collect();
                let mut hist = [0usize; 9];
                for r in &res {
                    hist[decade_bin(r.0.2)] += 1;
                }
                let nd = res.iter().fold(Nd::default(), |a, r| a.add(r.1));
                let t = res.into_iter().map(|r| r.0).fold([0usize; 4], add4);
                println!("W616|flight|jitter {jitter}|{class}|offset {off:e}|lines {}|lost {}|sum off {}|far cell {}|closest edge approach {hist:?}", t[0], t[1], t[2], t[3]);
                println!("W616|near parallel|flight|jitter {jitter}|{class}|offset {off:e}|{nd}");
            }
        }
    }
}

/// Starts near a face, an edge or a vertex (the case a source or a collision site can hit): the start at distance `delta`,
/// direction random or (faces) at a set angle to the face. The first 2,000 of every stratum are dumped for `classify.py`.
#[test]
fn w616_near_starts() {
    use rayon::prelude::*;
    for jitter in [0.0, 0.1] {
        let f = Field::new(crate::w615slanted::kuhn_mesh(6, 6, 4, jitter), 1.0);
        let (edges, verts, faces) = features(&f);
        let mut dumped: Vec<(String, Case)> = Vec::new();
        let mut strata: Vec<(String, u8, f64, f64)> = Vec::new();
        for delta in [1e-12, 1e-9, 1e-7, 1e-6, 1e-5] {
            for (name, ang) in [("random", -1.0), ("1e-3", 1e-3), ("1e-6", 1e-6), ("0", 0.0)] {
                strata.push((format!("start near face delta {delta:e} angle {name}"), 0, delta, ang));
            }
            strata.push((format!("start near edge delta {delta:e}"), 1, delta, -1.0));
            strata.push((format!("start near vertex delta {delta:e}"), 2, delta, -1.0));
        }
        for (si, (label, what, delta, ang)) in strata.iter().enumerate() {
            let n = 20_000usize;
            let res: Vec<(V3, V3, (Fate, bool, f64))> = (0..n)
                .into_par_iter()
                .map_init(Scratch::new, |sc, i| {
                    let mut r = sm_testkit::surf3::SplitMix64(0x0616_57A7_0000_0000u64.wrapping_add(((si as u64) << 40) + ((i as u64) << 8)));
                    let dir = crate::w615cut::rdir(&mut r);
                    let dir = if r.unit() < 0.0 { [-dir[0], -dir[1], -dir[2]] } else { dir };
                    let (p, d) = match what {
                        0 => {
                            let t = faces[(uni(&mut r) * faces.len() as f64) as usize % faces.len()];
                            let (mut a, mut b) = (uni(&mut r), uni(&mut r));
                            if a + b > 1.0 {
                                (a, b) = (1.0 - a, 1.0 - b);
                            }
                            let q = add(add(t[0], sub(t[1], t[0]), a), sub(t[2], t[0]), b);
                            let nrm = unit(cross(sub(t[1], t[0]), sub(t[2], t[0])));
                            let side = if r.unit() < 0.0 { -1.0 } else { 1.0 };
                            let d = if *ang < 0.0 {
                                dir
                            } else {
                                let tilt = if r.unit() < 0.0 { -*ang } else { *ang };
                                unit(add(crate::w615cut::perp(nrm, &mut r), nrm, tilt))
                            };
                            (add(q, nrm, side * delta), d)
                        }
                        1 => {
                            let e = edges[(uni(&mut r) * edges.len() as f64) as usize % edges.len()];
                            let q = add(e[0], sub(e[1], e[0]), 0.1 + 0.8 * uni(&mut r));
                            (add(q, crate::w615cut::perp(unit(sub(e[1], e[0])), &mut r), *delta), dir)
                        }
                        _ => {
                            let q = verts[(uni(&mut r) * verts.len() as f64) as usize % verts.len()];
                            (add(q, unit(crate::w615cut::rdir(&mut r)), *delta), dir)
                        }
                    };
                    (p, d, f.run(p, d, sc, false))
                })
                .collect();
            for (p, d, _) in res.iter().take(2000) {
                dumped.push((label.clone(), Case { kind: label.clone(), o: *p, d: *d, start: true, span: None }));
            }
            let t = res.iter().fold([0usize; 4], |a, x| add4(a, x.2));
            println!("W616|near start|jitter {jitter}|{label}|lines {}|lost {}|sum off {}|far cell {}", t[0], t[1], t[2], t[3]);
        }
        dump(&out_dir().join(format!("near-{jitter}.jsonl")), &f.m, &f.t, &dumped);
    }
}

// ----------------------------------------------------------------------------------------------------------------------
// Lines in flight ALONG AN INTERIOR FACE at a tilt around `GRAZE_COS` (the second cause: the walk skips the true exit
// face). Added after the Opus review; meshes, tilts, offsets, sizes and seeds written before the first run. Jittered
// grids only: on the flat grid every face plane is tiled by faces, so no start on such a line is clear of them.

/// `(p0, d)` of line `i`: through a random point of an interior face (moved `off` across the line), tilted `tilt` rad out
/// of the face, started 0.15 to 0.3 (times the scale) before it, at least 1e-5 from every face plane of every cell.
fn graze_line(f: &Field, faces: &[[V3; 3]], tilt: f64, off: f64, i: usize) -> (V3, V3) {
    let s = f.scale;
    let mut r = sm_testkit::surf3::SplitMix64(0x0616_62A2_0000_0000u64.wrapping_add((i as u64) << 16));
    loop {
        let t = faces[(uni(&mut r) * faces.len() as f64) as usize % faces.len()];
        let (mut a, mut b) = (uni(&mut r), uni(&mut r));
        if a + b > 1.0 {
            (a, b) = (1.0 - a, 1.0 - b);
        }
        let q = add(add(t[0], sub(t[1], t[0]), a), sub(t[2], t[0]), b);
        let nrm = unit(cross(sub(t[1], t[0]), sub(t[2], t[0])));
        let d = unit(add(crate::w615cut::perp(nrm, &mut r), nrm, tilt));
        let aim = add(q, crate::w615cut::perp(d, &mut r), off);
        let p0 = add(aim, d, -s * (0.15 + 0.15 * uni(&mut r)));
        if f.clear_start(p0) {
            return (p0, d);
        }
    }
}

fn interior_faces(f: &Field) -> Vec<[V3; 3]> {
    (0..f.m.face_count())
        .map(FaceIx::new)
        .filter(|&fi| f.m.face_right(fi).is_some())
        .map(|fi| {
            let l = f.m.face_vertices(fi);
            [0, 1, 2].map(|k| crate::w615cut::pt(&f.m, l[k].get()))
        })
        .collect()
}

#[test]
fn w616_graze() {
    use rayon::prelude::*;
    let sets: [(&str, &str, usize, usize, usize, f64); 3] =
        [("K 6x6x4", "graze", 6, 6, 4, 1.0), ("K100 6x6x4 x100", "graze100", 6, 6, 4, 100.0), ("M 20x20x20", "graze20", 20, 20, 20, 1.0)];
    for (name, file, nx, ny, nz, s) in sets {
        let base = crate::w615slanted::kuhn_mesh(nx, ny, nz, 0.1);
        let f = Field::new(if s == 1.0 { base } else { scaled(&base, s) }, s);
        let faces = interior_faces(&f);
        let mut dumped: Vec<(String, Case)> = Vec::new();
        for tilt in [1e-10, 1e-9, 2e-9, 1e-8] {
            for off in [0.0, 1e-12] {
                let n = 4_000usize;
                let res: Vec<(V3, V3, (Fate, bool, f64), f64)> = (0..n)
                    .into_par_iter()
                    .map_init(Scratch::new, |sc, i| {
                        let (p0, d) = graze_line(&f, &faces, tilt, off, i);
                        let len = f.hull().clip(p0, d).map_or(0.0, |x| x.1);
                        let (_, _, steps) = fate(&f.t, p0, d, len, sc);
                        let (mut at, mut worst) = (0.0, 0.0f64);
                        for &(c, t) in &steps {
                            if (c as usize) < f.planes.len() && t > 1e-9 * s {
                                for x in [at, at + t] {
                                    worst = worst.max(outside_by(&f.planes[c as usize], add(p0, d, x)));
                                }
                            }
                            at += t;
                        }
                        (p0, d, f.run(p0, d, sc, false), worst)
                    })
                    .collect();
                let label = format!("along face tilt {tilt:e} offset {off:e}");
                for (p0, d, _, _) in &res {
                    dumped.push((label.clone(), Case { kind: label.clone(), o: *p0, d: *d, start: true, span: None }));
                }
                let t = res.iter().fold([0usize; 4], |a, x| add4(a, x.2));
                let worst = res.iter().map(|x| x.3).fold(0.0, f64::max);
                println!("W616|graze|{name}|{label}|lines {}|lost {}|sum off {}|far cell {}|max dist {worst:.3e}", t[0], t[1], t[2], t[3]);
            }
        }
        dump_in(&out_dir().join(format!("{file}.jsonl")), &f.m, &f.t, &dumped, s, [0.0; 3]);
    }
}

/// The smallest sub-mesh that keeps the fate of the review's line (skip of the true exit face).
#[test]
fn w616_graze_repro() {
    std::panic::set_hook(Box::new(|_| {}));
    let m = crate::w615slanted::kuhn_mesh(6, 6, 4, 0.1);
    let t = build_opts(&m, &opts_w615());
    let p0 = [-0.788357121186773, 0.8880806993638567, 0.7391380841330045];
    let d = [0.9516179671682519, 0.3058466521646662, 0.02968282200582976];
    let len = hull().clip(p0, d).expect("in the box").1;
    let mut sc = Scratch::new();
    let (f, err, steps) = fate(&t, p0, d, len, &mut sc);
    println!("W616|graze repro|full mesh|fate {f:?}|sum - length {err:e}|steps {steps:?}");
    let all: Vec<[V3; 4]> = (0..m.cell_count()).map(|c| corners(&m, c)).collect();
    let mut set: std::collections::BTreeSet<usize> = steps.iter().map(|s| s.0 as usize).filter(|&c| c < all.len()).collect();
    let tets = |s: &std::collections::BTreeSet<usize>| s.iter().map(|&c| all[c]).collect::<Vec<_>>();
    let start = fate_on(&tets(&set), p0, d, &mut sc);
    println!("W616|graze repro|visited cells {set:?}|{:?}", start.as_ref().map(|x| (x.0, x.1)));
    if start.is_none_or(|x| x.0 != f) || f == Fate::Ok {
        return;
    }
    for c in set.clone().into_iter().rev() {
        let mut s = set.clone();
        s.remove(&c);
        if !s.is_empty() && fate_on(&tets(&s), p0, d, &mut sc).is_some_and(|x| x.0 == f) {
            set = s;
        }
    }
    let kept = tets(&set);
    let (f, err, steps) = fate_on(&kept, p0, d, &mut sc).expect("kept");
    println!("W616|graze repro|tets {}|cells {set:?}|fate {f:?}|sum - length {err:e}|length {:?}|steps {steps:?}", kept.len(), length_in_union(&kept, p0, d));
    for (k, c) in kept.iter().enumerate() {
        println!("W616|graze repro|cell {k}|corners {c:?}|line interval {:?}", clip_tet(&tet_planes(c), p0, d));
    }
}

// ----------------------------------------------------------------------------------------------------------------------
// The lines of the second review, verbatim (their generator is not this file's): no seed or stratum is involved.

pub const REVIEW_LINES: [(&str, f64, V3, V3); 3] = [
    ("x1e4 along face, tilt 9.9e-10", 1e4, [4599.879505542813, -1297.141239655772, 3068.070114605476], [-0.9813827989654231, -0.12910169758020984, -0.1421989928821578]),
    ("unit along edge, sum +1.22e-9", 1.0, [0.457436207035374, -0.5243551562535531, 0.26906059364228185], [-0.6418746049598114, -0.6674249682772172, -0.37754589552508944]),
    ("unit along edge, line 4409", 1.0, [0.11286908375446242, -0.17228431585487242, 0.2779007323196624], [-0.7023141278114009, -0.7106112369133337, -0.04226743248664802]),
];

#[test]
fn w616_review_lines() {
    let mut dumped_unit: Vec<(String, Case)> = Vec::new();
    for (name, s, p0, d) in REVIEW_LINES {
        let base = crate::w615slanted::kuhn_mesh(6, 6, 4, 0.1);
        let f = Field::new(if s == 1.0 { base } else { scaled(&base, s) }, s);
        let len = f.hull().clip(p0, d).expect("in the box").1;
        let mut sc = Scratch::new();
        let (ft, err, steps) = fate(&f.t, p0, d, len, &mut sc);
        let clear = f.planes.iter().map(|pl| {
            let o = outside_by(pl, p0);
            if o > 0.0 { o } else { -o }
        });
        let clear = clear.fold(f64::INFINITY, f64::min);
        println!("W616|review line|{name}|fate {ft:?}|sum - length {err:e}|length {len:?}|nearest face plane set {clear:.3e}|steps {steps:?}");
        let mut o = BuildOptions::default();
        o.planarity_tol = 1e-9;
        let client = build_opts(&f.m, &o);
        let (ft, err, _) = fate(&client, p0, d, len, &mut sc);
        println!("W616|review line|{name}|default recovery|fate {ft:?}|sum - length {err:e}");
        let case = (name.to_owned(), Case { kind: name.to_owned(), o: p0, d, start: true, span: None });
        if s == 1.0 {
            dumped_unit.push(case);
        } else {
            dump_in(&out_dir().join("review4.jsonl"), &f.m, &f.t, &[case], s, [0.0; 3]);
        }
    }
    let m = crate::w615slanted::kuhn_mesh(6, 6, 4, 0.1);
    let t = build_opts(&m, &opts_w615());
    dump(&out_dir().join("review1.jsonl"), &m, &t, &dumped_unit);
}

// ----------------------------------------------------------------------------------------------------------------------
// Second review: lines in flight along a face AND along an edge, over four coordinate scales. Sizes, tilts, scales and
// seeds written before the first run of this stratum (the review's own lines had been reproduced by then).

pub const AIM_TILTS: [f64; 10] = [1e-11, 1e-10, 3e-10, 7e-10, 9.9e-10, 1.01e-9, 2e-9, 3e-9, 1e-8, 1e-7];
pub const AIM_SCALES: [(f64, &str); 4] = [(1.0, "s1"), (100.0, "s100"), (1000.0, "s1000"), (10000.0, "s10000")];
const AIM_LINES: usize = 3_000;

/// Edges of interior faces with both ends inside the box.
fn interior_edges(f: &Field) -> Vec<[V3; 2]> {
    let (s, o) = (f.scale, f.shift);
    let inside = |p: V3| {
        let p = sub(p, o);
        (p[0] / s).abs() < 0.99 && (p[1] / s).abs() < 0.99 && p[2] / s > 0.01 && p[2] / s < 0.99
    };
    let pt = |i: usize| crate::w615cut::pt(&f.m, i);
    let mut set = std::collections::BTreeSet::new();
    for i in 0..f.m.face_count() {
        let l: Vec<usize> = f.m.face_vertices(FaceIx::new(i)).iter().map(|v| v.get()).collect();
        for k in 0..3 {
            let (a, b) = (l[k], l[(k + 1) % 3]);
            if inside(pt(a)) && inside(pt(b)) {
                set.insert((a.min(b), a.max(b)));
            }
        }
    }
    set.into_iter().map(|(a, b)| [pt(a), pt(b)]).collect()
}

/// Every edge that no boundary face holds (its ends may lie on the boundary). Added after the first run of
/// `w616_aimed`, which had only edges with both ends strictly inside and saw no sum off along an edge, unlike the
/// review: the lines along an edge that runs TO the boundary were missing.
fn all_interior_edges(f: &Field) -> Vec<[V3; 2]> {
    let mut all = std::collections::BTreeSet::new();
    let mut outer = std::collections::BTreeSet::new();
    for i in 0..f.m.face_count() {
        let fi = FaceIx::new(i);
        let l: Vec<usize> = f.m.face_vertices(fi).iter().map(|v| v.get()).collect();
        for k in 0..3 {
            let (a, b) = (l[k], l[(k + 1) % 3]);
            let e = (a.min(b), a.max(b));
            all.insert(e);
            if f.m.face_right(fi).is_none() {
                outer.insert(e);
            }
        }
    }
    all.difference(&outer).map(|&(a, b)| [crate::w615cut::pt(&f.m, a), crate::w615cut::pt(&f.m, b)]).collect()
}

/// As `graze_line`, but through a point of an interior edge, tilted `tilt` rad out of the EDGE (its angle to a face of
/// the cells around the edge is that or smaller).
fn edge_line(f: &Field, edges: &[[V3; 2]], tilt: f64, i: usize) -> (V3, V3) {
    let s = f.scale;
    let mut r = sm_testkit::surf3::SplitMix64(0x0616_ED6E_0000_0000u64.wrapping_add((i as u64) << 16));
    loop {
        let e = edges[(uni(&mut r) * edges.len() as f64) as usize % edges.len()];
        let q = add(e[0], sub(e[1], e[0]), 0.1 + 0.8 * uni(&mut r));
        let along = unit(sub(e[1], e[0]));
        let along = if r.unit() < 0.0 { [-along[0], -along[1], -along[2]] } else { along };
        let d = unit(add(along, crate::w615cut::perp(along, &mut r), tilt));
        let p0 = add(q, d, -s * (0.15 + 0.15 * uni(&mut r)));
        if f.clear_start(p0) {
            return (p0, d);
        }
    }
}

#[test]
fn w616_aimed() {
    use rayon::prelude::*;
    for (s, tag) in AIM_SCALES {
        let base = crate::w615slanted::kuhn_mesh(6, 6, 4, 0.1);
        let f = Field::new(if s == 1.0 { base } else { scaled(&base, s) }, s);
        let mut o = BuildOptions::default();
        o.planarity_tol = 1e-9;
        let client = build_opts(&f.m, &o);
        let faces = interior_faces(&f);
        let edges = interior_edges(&f);
        let edges_b = all_interior_edges(&f);
        for aim in ["face", "edge", "edgeb"] {
            let mut dumped: Vec<(String, Case)> = Vec::new();
            for tilt in AIM_TILTS {
                let res: Vec<(V3, V3, (Fate, bool, f64), Fate)> = (0..AIM_LINES)
                    .into_par_iter()
                    .map_init(Scratch::new, |sc, i| {
                        let (p0, d) = match aim {
                            "face" => graze_line(&f, &faces, tilt, 0.0, i),
                            "edge" => edge_line(&f, &edges, tilt, i),
                            _ => edge_line(&f, &edges_b, tilt, i),
                        };
                        let len = f.hull().clip(p0, d).map_or(0.0, |x| x.1);
                        let c = fate(&client, p0, d, len, sc).0;
                        (p0, d, f.run(p0, d, sc, false), c)
                    })
                    .collect();
                let label = format!("along {aim} tilt {tilt:e}");
                for (p0, d, _, _) in &res {
                    dumped.push((label.clone(), Case { kind: label.clone(), o: *p0, d: *d, start: true, span: None }));
                }
                let t = res.iter().fold([0usize; 4], |a, x| add4(a, x.2));
                let cl = res.iter().filter(|x| x.3 == Fate::Lost).count();
                let co = res.iter().filter(|x| x.3 == Fate::SumOff).count();
                println!("W616|aimed|scale {s:e}|{label}|lines {}|lost {}|sum off {}|far cell {}|default recovery: lost {cl}|sum off {co}", t[0], t[1], t[2], t[3]);
            }
            dump_in(&out_dir().join(format!("aim-{aim}-{tag}.jsonl")), &f.m, &f.t, &dumped, s, [0.0; 3]);
        }
    }
}

// ----------------------------------------------------------------------------------------------------------------------
// Third review: tilts 1e-13 and 1e-12, lines through a VERTEX, one shifted mesh, and isotropic lines at large
// coordinates. Sizes, tilts, meshes and seeds written before the first run of these strata (the review's counts on its
// own lines had been read by then). The rows of `w616_aimed` above are unchanged.

pub const MORE_TILTS: [f64; 2] = [1e-13, 1e-12];
/// The shifted mesh: the unit grid moved by this (the shift of the review's check).
pub const SHIFT: V3 = [1e3, -2e3, 5e2];
const MORE_LINES: usize = 1_000;

/// Through an interior vertex, tilted `tilt` rad out of an edge that ends there (`in_face` false) or out of a face that
/// holds the vertex, in a random direction of that face (`in_face` true); start as in `edge_line`.
fn vertex_line(f: &Field, spokes: &[(V3, V3)], fans: &[(V3, V3)], in_face: bool, tilt: f64, i: usize) -> (V3, V3) {
    let s = f.scale;
    let seed: u64 = if in_face { 0x0616_7FAC_0000_0000 } else { 0x0616_7E8E_0000_0000 };
    let mut r = sm_testkit::surf3::SplitMix64(seed.wrapping_add((i as u64) << 16));
    loop {
        let (v, d) = if in_face {
            let (v, nrm) = fans[(uni(&mut r) * fans.len() as f64) as usize % fans.len()];
            (v, unit(add(crate::w615cut::perp(nrm, &mut r), nrm, tilt)))
        } else {
            let (v, w) = spokes[(uni(&mut r) * spokes.len() as f64) as usize % spokes.len()];
            let along = unit(sub(w, v));
            let along = if r.unit() < 0.0 { [-along[0], -along[1], -along[2]] } else { along };
            (v, unit(add(along, crate::w615cut::perp(along, &mut r), tilt)))
        };
        let p0 = add(v, d, -s * (0.15 + 0.15 * uni(&mut r)));
        if f.clear_start(p0) {
            return (p0, d);
        }
    }
}

/// `(vertex, other end)` of every edge at an interior vertex, and `(vertex, unit normal)` of every face there.
fn vertex_features(f: &Field) -> (Vec<(V3, V3)>, Vec<(V3, V3)>) {
    let (s, o) = (f.scale, f.shift);
    let pt = |i: usize| crate::w615cut::pt(&f.m, i);
    let inside = |i: usize| {
        let p = sub(pt(i), o);
        (p[0] / s).abs() < 0.99 && (p[1] / s).abs() < 0.99 && p[2] / s > 0.01 && p[2] / s < 0.99
    };
    let mut spokes = std::collections::BTreeSet::new();
    let mut fans = Vec::new();
    for i in 0..f.m.face_count() {
        let l: Vec<usize> = f.m.face_vertices(FaceIx::new(i)).iter().map(|v| v.get()).collect();
        let nrm = unit(cross(sub(pt(l[1]), pt(l[0])), sub(pt(l[2]), pt(l[0]))));
        for k in 0..3 {
            if inside(l[k]) {
                fans.push((pt(l[k]), nrm));
                spokes.insert((l[k], l[(k + 1) % 3]));
                spokes.insert((l[k], l[(k + 2) % 3]));
            }
        }
    }
    (spokes.into_iter().map(|(a, b)| (pt(a), pt(b))).collect(), fans)
}

/// The stratum rows of one set of lines, and its dump.
fn aimed_rows(f: &Field, client: &MeshTracker, mesh: &str, aim: &str, tilts: &[f64], line: &(dyn Fn(f64, usize) -> (V3, V3) + Sync), n: usize, file: &str) {
    use rayon::prelude::*;
    let mut dumped: Vec<(String, Case)> = Vec::new();
    for &tilt in tilts {
        let res: Vec<(V3, V3, (Fate, bool, f64), Fate)> = (0..n)
            .into_par_iter()
            .map_init(Scratch::new, |sc, i| {
                let (p0, d) = line(tilt, i);
                let len = f.hull().clip(p0, d).map_or(0.0, |x| x.1);
                let c = fate(client, p0, d, len, sc).0;
                (p0, d, f.run(p0, d, sc, false), c)
            })
            .collect();
        let label = if aim == "isotropic" { aim.to_owned() } else { format!("along {aim} tilt {tilt:e}") };
        for (p0, d, _, _) in &res {
            dumped.push((label.clone(), Case { kind: label.clone(), o: *p0, d: *d, start: true, span: None }));
        }
        let t = res.iter().fold([0usize; 4], |a, x| add4(a, x.2));
        let cl = res.iter().filter(|x| x.3 == Fate::Lost).count();
        let co = res.iter().filter(|x| x.3 == Fate::SumOff).count();
        println!("W616|aimed|{mesh}|{label}|lines {}|lost {}|sum off {}|far cell {}|default recovery: lost {cl}|sum off {co}", t[0], t[1], t[2], t[3]);
    }
    dump_in(&out_dir().join(format!("{file}.jsonl")), &f.m, &f.t, &dumped, f.scale, f.shift);
}

fn client_of(f: &Field) -> MeshTracker {
    let mut o = BuildOptions::default();
    o.planarity_tol = 1e-9;
    build_opts(&f.m, &o)
}

#[test]
fn w616_aimed_more() {
    let meshes: [(&str, &str, f64, V3); 5] = [
        ("scale 1e0", "s1", 1.0, [0.0; 3]),
        ("scale 1e2", "s100", 100.0, [0.0; 3]),
        ("scale 1e3", "s1000", 1000.0, [0.0; 3]),
        ("scale 1e4", "s10000", 10000.0, [0.0; 3]),
        ("scale 1e0 shifted", "shift", 1.0, SHIFT),
    ];
    let mut all_tilts = MORE_TILTS.to_vec();
    all_tilts.extend(AIM_TILTS);
    for (mesh, tag, s, shift) in meshes {
        let f = Field::at(placed(&crate::w615slanted::kuhn_mesh(6, 6, 4, 0.1), s, shift), s, shift);
        let client = client_of(&f);
        let (faces, edges, edges_b) = (interior_faces(&f), interior_edges(&f), all_interior_edges(&f));
        let (spokes, fans) = vertex_features(&f);
        // the old aims: only the new tilts, except on the shifted mesh, which had no rows
        let tilts: &[f64] = if tag == "shift" { &all_tilts } else { &MORE_TILTS };
        aimed_rows(&f, &client, mesh, "face", tilts, &|t, i| graze_line(&f, &faces, t, 0.0, i), MORE_LINES, &format!("aimx-face-{tag}"));
        aimed_rows(&f, &client, mesh, "edge", tilts, &|t, i| edge_line(&f, &edges, t, i), MORE_LINES, &format!("aimx-edge-{tag}"));
        aimed_rows(&f, &client, mesh, "edgeb", tilts, &|t, i| edge_line(&f, &edges_b, t, i), MORE_LINES, &format!("aimx-edgeb-{tag}"));
        for (aim, in_face) in [("vertex-edge", false), ("vertex-face", true)] {
            aimed_rows(&f, &client, mesh, aim, &all_tilts, &|t, i| vertex_line(&f, &spokes, &fans, in_face, t, i), MORE_LINES, &format!("aimx-{aim}-{tag}"));
        }
    }
}

/// Ordinary lines: start uniform in the box and clear of the faces, direction uniform; and lines 1e-5 rad out of an
/// edge. At coordinates times 1e4 (jittered and flat grid) and, as a control, times 1.
#[test]
fn w616_iso() {
    let iso = |f: &Field, i: usize| {
        let s = f.scale;
        let mut r = sm_testkit::surf3::SplitMix64(0x0616_1507_0000_0000u64.wrapping_add((i as u64) << 16));
        loop {
            let p = [s * r.unit(), s * r.unit(), s * uni(&mut r)];
            let d = unit(crate::w615cut::rdir(&mut r));
            let d = if r.unit() < 0.0 { [-d[0], -d[1], -d[2]] } else { d };
            if f.clear_start(p) {
                return (p, d);
            }
        }
    };
    for (mesh, tag, s, jitter) in [("scale 1e4", "k1e4", 10000.0, 0.1), ("scale 1e4 flat", "flat1e4", 10000.0, 0.0), ("scale 1e0", "k1", 1.0, 0.1)] {
        let f = Field::new(scaled(&crate::w615slanted::kuhn_mesh(6, 6, 4, jitter), s), s);
        let client = client_of(&f);
        aimed_rows(&f, &client, mesh, "isotropic", &[0.0], &|_, i| iso(&f, i), 3_000, &format!("iso-{tag}"));
        if tag == "k1e4" {
            let edges = all_interior_edges(&f);
            aimed_rows(&f, &client, mesh, "edgeb", &[1e-5], &|t, i| edge_line(&f, &edges, t, i), 3_000, "iso-edge5-k1e4");
        }
    }
}

// ----------------------------------------------------------------------------------------------------------------------
// Fourth review: generic rays on meshes with SMALL coordinates, starts near a face at LARGE coordinates, and the
// review's own lines. Meshes, sizes, distances, angles, seeds and the dumped sample were written before the first run of
// these strata (the review's counts on its own lines had been read by then).

/// The rays of `w616_generic` (same seed and draws) on the jittered grids with small coordinates. Dumped for
/// `classify.py`: every ray that fails with recovery off or with the default recovery, every far-cell ray whose index is
/// a multiple of 20, and every ray whose index is a multiple of 1,000.
#[test]
fn w616_generic_small() {
    use rayon::prelude::*;
    let meshes: [(&str, &str, usize, usize, usize, f64); 6] = [
        ("K x1e-2", "k1e-2", 6, 6, 4, 1e-2),
        ("K x1e-3", "k1e-3", 6, 6, 4, 1e-3),
        ("K x1e-4", "k1e-4", 6, 6, 4, 1e-4),
        ("R x1e-1", "r1e-1", 30, 30, 30, 1e-1),
        ("R x3e-2", "r3e-2", 30, 30, 30, 3e-2),
        ("R x1e-2", "r1e-2", 30, 30, 30, 1e-2),
    ];
    for (name, tag, nx, ny, nz, s) in meshes {
        let f = Field::new(scaled(&crate::w615slanted::kuhn_mesh(nx, ny, nz, 0.1), s), s);
        let client = client_of(&f);
        let n = 2_000_000usize;
        // (index, start, direction, recovery off, far cell, start within 2 tol of a face, default recovery)
        let res: Vec<(usize, V3, V3, Fate, bool, bool, Fate)> = (0..n)
            .into_par_iter()
            .map_init(Scratch::new, |sc, i| {
                let mut r = sm_testkit::surf3::SplitMix64(0x0616_6E4E_0000_0000u64.wrapping_add((i as u64) << 8));
                let p = [s * r.unit(), s * r.unit(), s * uni(&mut r)];
                let d = unit(crate::w615cut::rdir(&mut r));
                let d = if r.unit() < 0.0 { [-d[0], -d[1], -d[2]] } else { d };
                let len = f.hull().clip(p, d).map_or(0.0, |x| x.1);
                let c = fate(&client, p, d, len, sc).0;
                let x = f.run(p, d, sc, false);
                let near = (x.0 != Fate::Ok || x.1) && f.start_near_a_face(p, d, sc);
                (i, p, d, x.0, x.1, near, c)
            })
            .filter(|x| x.3 != Fate::Ok || x.6 != Fate::Ok || x.4 || x.0 % 1000 == 0)
            .collect();
        let c = |g: &dyn Fn(&(usize, V3, V3, Fate, bool, bool, Fate)) -> bool| res.iter().filter(|x| g(x)).count();
        // the smallest grid spacing of the unjittered grid, over tol
        let h = s * (2.0 / nx as f64).min(2.0 / ny as f64).min(1.0 / nz as f64);
        println!(
            "W616|generic small|{name}|cells {}|spacing {h:.3e}|spacing over tol {:.0}|rays {n}|lost {}|sum off {}|far cell {}|far cell with a start farther than 2 tol from the faces of its first cell {}|failing with a start farther than 2 tol {}|default recovery: lost {}|sum off {}",
            f.m.cell_count(),
            h / f.t.info().tol.linear,
            c(&|x| x.3 == Fate::Lost),
            c(&|x| x.3 == Fate::SumOff),
            c(&|x| x.4),
            c(&|x| x.4 && !x.5),
            c(&|x| x.3 != Fate::Ok && !x.5),
            c(&|x| x.6 == Fate::Lost),
            c(&|x| x.6 == Fate::SumOff),
        );
        let dumped: Vec<(String, Case)> = res
            .iter()
            .filter(|x| x.3 != Fate::Ok || x.6 != Fate::Ok || (x.4 && x.0 % 20 == 0) || x.0 % 1000 == 0)
            .map(|x| (name.to_owned(), Case { kind: name.to_owned(), o: x.1, d: x.2, start: true, span: None }))
            .collect();
        dump_in(&out_dir().join(format!("gen-{tag}.jsonl")), &f.m, &f.t, &dumped, s, [0.0; 3]);
    }
}

/// Starts beside an interior face (the construction of `w616_near_starts`) on K and on a grid with jitter 1e-9, with
/// coordinates times 1, 100, 1e3, 1e4. The distance is absolute. All lines are dumped.
#[test]
fn w616_near_scaled() {
    use rayon::prelude::*;
    for (grid, jitter, seed) in [("K", 0.1, 1u64), ("N", 1e-9, 2)] {
        for (s, tag) in [(1.0, "x1"), (100.0, "x100"), (1e3, "x1e3"), (1e4, "x1e4")] {
            let f = Field::new(scaled(&crate::w615slanted::kuhn_mesh(6, 6, 4, jitter), s), s);
            let client = client_of(&f);
            let faces = interior_faces(&f);
            let mut dumped: Vec<(String, Case)> = Vec::new();
            let mut row = 0u64;
            for delta in [1e-9, 1e-7, 9e-7, 1e-5] {
                for ang in [0.0, 1e-9, 1e-6, 1e-3] {
                    row += 1;
                    let res: Vec<(V3, V3, (Fate, bool, f64), Fate)> = (0..1_000usize)
                        .into_par_iter()
                        .map_init(Scratch::new, |sc, i| {
                            let mut r = sm_testkit::surf3::SplitMix64(0x0616_5CA1_0000_0000u64.wrapping_add((seed << 56) + (row << 40) + ((i as u64) << 8)));
                            let t = faces[(uni(&mut r) * faces.len() as f64) as usize % faces.len()];
                            let (mut a, mut b) = (uni(&mut r), uni(&mut r));
                            if a + b > 1.0 {
                                (a, b) = (1.0 - a, 1.0 - b);
                            }
                            let q = add(add(t[0], sub(t[1], t[0]), a), sub(t[2], t[0]), b);
                            let nrm = unit(cross(sub(t[1], t[0]), sub(t[2], t[0])));
                            let side = if r.unit() < 0.0 { -1.0 } else { 1.0 };
                            let tilt = if r.unit() < 0.0 { -ang } else { ang };
                            let d = unit(add(crate::w615cut::perp(nrm, &mut r), nrm, tilt));
                            let p = add(q, nrm, side * delta);
                            let len = f.hull().clip(p, d).map_or(0.0, |x| x.1);
                            let c = fate(&client, p, d, len, sc).0;
                            (p, d, f.run(p, d, sc, false), c)
                        })
                        .collect();
                    let label = format!("near face delta {delta:e} angle {ang:e}");
                    for (p, d, _, _) in &res {
                        dumped.push((label.clone(), Case { kind: label.clone(), o: *p, d: *d, start: true, span: None }));
                    }
                    let t = res.iter().fold([0usize; 4], |a, x| add4(a, x.2));
                    let cl = res.iter().filter(|x| x.3 == Fate::Lost).count();
                    let co = res.iter().filter(|x| x.3 == Fate::SumOff).count();
                    println!("W616|near scaled|{grid} {tag}|{label}|lines {}|lost {}|sum off {}|far cell {}|default recovery: lost {cl}|sum off {co}", t[0], t[1], t[2], t[3]);
                }
            }
            dump_in(&out_dir().join(format!("nearx-{grid}-{tag}.jsonl")), &f.m, &f.t, &dumped, s, [0.0; 3]);
        }
    }
}

/// The fourth review's near-face lines (its generator, copied: seed, order of the draws, angle and side by the index) on
/// its two meshes, and its two example rays.
#[test]
fn w616_review4() {
    use rayon::prelude::*;
    for (tag, jitter) in [("K-x1e4", 0.1), ("N-x1e4", 1e-9)] {
        let s = 1e4;
        let f = Field::new(scaled(&crate::w615slanted::kuhn_mesh(6, 6, 4, jitter), s), s);
        let client = client_of(&f);
        let faces = interior_faces(&f);
        let mut dumped: Vec<(String, Case)> = Vec::new();
        for par in [1e-9, 1e-7, 9e-7] {
            let res: Vec<(V3, V3, (Fate, bool, f64), Fate)> = (0..2_000usize)
                .into_par_iter()
                .map_init(Scratch::new, |sc, i| {
                    let mut r = sm_testkit::surf3::SplitMix64(0x4444_0000_0000_0000u64.wrapping_add(3u64 << 40).wrapping_add((i as u64) << 12));
                    // the review's generator draws these three before the face, whatever the kind
                    let _ = crate::w615cut::rdir(&mut r);
                    let _ = r.unit();
                    let _ = [s * r.unit(), s * r.unit(), s * uni(&mut r)];
                    let t = faces[(uni(&mut r) * faces.len() as f64) as usize % faces.len()];
                    let (mut a, mut b) = (uni(&mut r), uni(&mut r));
                    if a + b > 1.0 {
                        (a, b) = (1.0 - a, 1.0 - b);
                    }
                    let q = add(add(t[0], sub(t[1], t[0]), a), sub(t[2], t[0]), b);
                    let nrm = unit(cross(sub(t[1], t[0]), sub(t[2], t[0])));
                    let ang = [0.0, 1e-9, 1e-6, 1e-3][i % 4];
                    let p = add(q, nrm, if i % 8 < 4 { par } else { -par });
                    let d = unit(add(crate::w615cut::perp(nrm, &mut r), nrm, ang));
                    let len = f.hull().clip(p, d).map_or(0.0, |x| x.1);
                    let c = fate(&client, p, d, len, sc).0;
                    (p, d, f.run(p, d, sc, false), c)
                })
                .collect();
            let label = format!("review4 near face {par:e}");
            for (p, d, _, _) in &res {
                dumped.push((label.clone(), Case { kind: label.clone(), o: *p, d: *d, start: true, span: None }));
            }
            let t = res.iter().fold([0usize; 4], |a, x| add4(a, x.2));
            let cl = res.iter().filter(|x| x.3 == Fate::Lost).count();
            let co = res.iter().filter(|x| x.3 == Fate::SumOff).count();
            println!("W616|review4|{tag}|{label}|lines {}|lost {}|sum off {}|far cell {}|default recovery: lost {cl}|sum off {co}", t[0], t[1], t[2], t[3]);
        }
        dump_in(&out_dir().join(format!("own4-{tag}.jsonl")), &f.m, &f.t, &dumped, s, [0.0; 3]);
    }
    let examples: [(&str, (usize, usize, usize), f64, V3, V3); 2] = [
        ("R x1e-2 lost", (30, 30, 30), 1e-2, [0.00603361440584318, 0.007307116450356719, 0.003259771264235335], [0.5258589843128034, 0.8505065571861897, 0.010532084352179671]),
        ("K x1e-3 sum off", (6, 6, 4), 1e-3, [0.0007862161466530918, -0.0006756203746121814, 0.000993848308797597], [0.3752103195169437, 0.7489516213406944, 0.5461581135707299]),
    ];
    for (name, n, s, p, d) in examples {
        let f = Field::new(scaled(&crate::w615slanted::kuhn_mesh(n.0, n.1, n.2, 0.1), s), s);
        let mut sc = Scratch::new();
        let len = f.hull().clip(p, d).map_or(0.0, |x| x.1);
        let (ft, err, _) = fate(&f.t, p, d, len, &mut sc);
        let (fc, errc, _) = fate(&client_of(&f), p, d, len, &mut sc);
        println!("W616|review4 example|{name}|fate {ft:?}|sum - length {err:e}|length {len:e}|default recovery {fc:?} {errc:e}");
    }
}
