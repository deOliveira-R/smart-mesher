//! W6-15 GATE item 2: grazing lines on the mini BEAVRS mesh (after `mesh.preserve_volume`), and the same lines on faces the
//! tracker treats as planar (the control). Built on `docs/design/w6/w613-audit/mini.rs` (same mesh, same reference idea, same
//! bound `256 (steps + 1) eps R`, not widened). Copied into `crates/sm-mesher/tests/it/` IN THE CLOUD CHECKOUT ONLY by `run.sh`.
//! Prints rows `W615|...`. Modes (env `W615_MODE`): `graze` (the two line sets) and `ordinary` (seeded generic rays).
//!
//! Reference: the intervals between the sorted crossings of the boundary faces' fan triangles (faces with one cell), by plain
//! Moller-Trumbore, independent of the tracker. Chord-sum check: each tracked interval must add up to the reference length within
//! the bound. Cell check: the midpoint of every chord (longer than 1e-6) must lie in the cell the tracker names, by the parity of
//! a fixed generic ray against that cell's own fan triangles (None when a hit is within 1e-9 of another: not counted).
//! Faces: interior faces only (two cells). Seeds are fixed; nothing depends on thread count.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use rayon::prelude::*;
use sm_core::{EntityId, Point3, Vector3};
use sm_layer_api::MeshLayer;
use sm_mesh_api::{CellIx, FaceIx, MeshEntityKind, MeshRead};
use sm_protocol::{Endpoint, Request};
use sm_rt::{MeshTracker, MeshTrackerBuilder};
use sm_rt_api::{BoundarySpec, BuildInput, BuildOptions, ComplementPolicy, FaceAction, RegionRule, Scratch, StepEnd, Tracker};
use sm_testkit::surf3::SplitMix64;

use crate::beavrs_sweep::{SIZING, lines, mini};
use crate::prism::{imported, script};

type V3 = [f64; 3];
const EPS: f64 = f64::EPSILON;
const PLANARITY: f64 = 1e-9;

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3, k: f64) -> V3 {
    [a[0] + k * b[0], a[1] + k * b[1], a[2] + k * b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: V3) -> V3 {
    let n = dot(a, a).sqrt();
    [a[0] / n, a[1] / n, a[2] / n]
}
fn neg(a: V3) -> V3 {
    [-a[0], -a[1], -a[2]]
}

fn loop_pts(m: &dyn MeshRead, f: FaceIx) -> Vec<V3> {
    let co = m.coords();
    m.face_vertices(f).iter().map(|v| [co.x[v.get()], co.y[v.get()], co.z[v.get()]]).collect()
}

fn fan(l: &[V3]) -> Vec<[V3; 3]> {
    let n = l.len();
    if n == 3 {
        return vec![[l[0], l[1], l[2]]];
    }
    let s = l.iter().fold([0.0; 3], |a, p| [a[0] + p[0], a[1] + p[1], a[2] + p[2]]);
    let ap = [s[0] / n as f64, s[1] / n as f64, s[2] / n as f64];
    (0..n).map(|i| [ap, l[i], l[(i + 1) % n]]).collect()
}

fn mt(tri: &[V3; 3], o: V3, d: V3) -> Option<f64> {
    let [a, b, c] = *tri;
    let (e1, e2) = (sub(b, a), sub(c, a));
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-18 {
        return None;
    }
    let tv = sub(o, a);
    let u = dot(tv, p) / det;
    let q = cross(tv, e1);
    let v = dot(d, q) / det;
    let e = 1e-12;
    (u >= -e && v >= -e && u + v <= 1.0 + e).then(|| dot(e2, q) / det)
}

/// Boundary faces for the reference, as structure of arrays for the box prefilter.
struct Bnd {
    lo: Vec<V3>,
    hi: Vec<V3>,
    tris: Vec<Vec<[V3; 3]>>,
}

impl Bnd {
    /// Sorted, de-duplicated crossings `t` of the line `o + t d` with the boundary fan triangles.
    fn hits(&self, o: V3, d: V3) -> Vec<f64> {
        let mut out: Vec<f64> = Vec::new();
        'faces: for i in 0..self.lo.len() {
            let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
            for k in 0..3 {
                let (lo, hi) = (self.lo[i][k] - 1e-9, self.hi[i][k] + 1e-9);
                if d[k].abs() < 1e-300 {
                    if o[k] < lo || o[k] > hi {
                        continue 'faces;
                    }
                } else {
                    let (a, c) = ((lo - o[k]) / d[k], (hi - o[k]) / d[k]);
                    t0 = t0.max(a.min(c));
                    t1 = t1.min(a.max(c));
                }
            }
            if t0 > t1 {
                continue;
            }
            let mut mine: Vec<f64> = Vec::new();
            for tri in &self.tris[i] {
                if let Some(t) = mt(tri, o, d) {
                    if !mine.iter().any(|x| (x - t).abs() < 1e-9) {
                        mine.push(t);
                    }
                }
            }
            out.extend(mine);
        }
        out.sort_by(f64::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        out
    }
}

/// One tracked interval.
struct Tr {
    sum: f64,
    steps: usize,
    lost: bool,
    /// Pairs of consecutive steps of length exactly 0.
    zero_pairs: usize,
    /// (cell, chord, distance from the start to the chord's midpoint)
    chords: Vec<(usize, f64, f64)>,
    /// (face, distance from the start) of every cell-face crossing.
    crossed: Vec<(u32, f64)>,
}

fn trace(t: &MeshTracker, p0: V3, d: V3, sc: &mut Scratch, want_chords: bool, want_cross: bool) -> Tr {
    let mut r = Tr { sum: 0.0, steps: 0, lost: false, zero_pairs: 0, chords: Vec::new(), crossed: Vec::new() };
    let Ok(mut st) = t.init_state(Point3::new(p0[0], p0[1], p0[2]), Vector3::new(d[0], d[1], d[2]), None, sc) else {
        r.lost = true;
        return r;
    };
    if st.cell.is_none() {
        r.lost = true;
        return r;
    }
    let mut prev_zero = false;
    for _ in 0..100_000 {
        let Ok(s) = t.step(&mut st, f64::INFINITY, sc) else {
            r.lost = true;
            return r;
        };
        if want_chords && r.chords.len() < 4096 {
            r.chords.push((s.cell.0 as usize, s.dist, r.sum + 0.5 * s.dist));
        }
        r.sum += s.dist;
        r.steps += 1;
        let z = s.dist == 0.0;
        r.zero_pairs += usize::from(z && prev_zero);
        prev_zero = z;
        match s.end {
            StepEnd::Lost(_) => {
                r.lost = true;
                return r;
            }
            StepEnd::CellFace { face, .. } => {
                if want_cross {
                    r.crossed.push((face.0, r.sum));
                }
            }
            StepEnd::RegionBoundary { face, .. } => {
                if want_cross {
                    r.crossed.push((face.0, r.sum));
                }
                if st.cell.is_none() {
                    return r;
                }
            }
            StepEnd::Boundary { action: FaceAction::Reflect | FaceAction::Wrap { .. }, .. } => {}
            StepEnd::Boundary { .. } => return r,
            _ => {}
        }
    }
    r.lost = true;
    r
}

fn build(m: &dyn MeshRead) -> MeshTracker {
    let (regions, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
    let input = BuildInput::Mesh(sm_rt_api::MeshInput::new(m, &regions, &bnd, &comp));
    let mut o = BuildOptions::default();
    o.planarity_tol = PLANARITY;
    MeshTrackerBuilder.build_concrete(&input, &o).expect("tracker").0
}

/// The tracker's own planarity measure (core.rs `derive`): apex, mean-plane normal, warp = max distance of a vertex from the
/// mean plane over the bounding-box diagonal. A face is non-planar for the tracker when n > 3 and warp > 1e-9.
struct FaceGeo {
    l: Vec<V3>,
    apex: V3,
    nrm: V3,
    warp: f64,
    diam: f64,
}

fn face_geo(m: &dyn MeshRead, f: FaceIx) -> Option<FaceGeo> {
    let l = loop_pts(m, f);
    let n = l.len();
    let s = l.iter().fold([0.0; 3], |a, p| [a[0] + p[0], a[1] + p[1], a[2] + p[2]]);
    let apex = [s[0] / n as f64, s[1] / n as f64, s[2] / n as f64];
    let mut a = [0.0; 3];
    for i in 0..n {
        let c = cross(sub(l[i], apex), sub(l[(i + 1) % n], apex));
        a = add(a, c, 0.5);
    }
    let len = dot(a, a).sqrt();
    if len == 0.0 || !len.is_finite() {
        return None;
    }
    let nrm = [a[0] / len, a[1] / len, a[2] / len];
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &l {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let diam = dot(sub(hi, lo), sub(hi, lo)).sqrt();
    let d0 = dot(nrm, apex);
    let dev = l.iter().map(|p| (dot(nrm, *p) - d0).abs()).fold(0.0, f64::max);
    Some(FaceGeo { l, apex, nrm, warp: if n == 3 { 0.0 } else { dev / diam }, diam })
}

fn nonplanar(g: &FaceGeo) -> bool {
    g.l.len() > 3 && g.warp > PLANARITY
}

/// Distance from `p` to the triangle (closest point, Ericson).
fn dist_tri(p: V3, tri: &[V3; 3]) -> f64 {
    let [a, b, c] = *tri;
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    let q = if d1 <= 0.0 && d2 <= 0.0 {
        a
    } else {
        let bp = sub(p, b);
        let (d3, d4) = (dot(ab, bp), dot(ac, bp));
        if d3 >= 0.0 && d4 <= d3 {
            b
        } else {
            let vc = d1 * d4 - d3 * d2;
            if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
                add(a, ab, d1 / (d1 - d3))
            } else {
                let cp = sub(p, c);
                let (d5, d6) = (dot(ab, cp), dot(ac, cp));
                if d6 >= 0.0 && d5 <= d6 {
                    c
                } else {
                    let vb = d5 * d2 - d1 * d6;
                    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
                        add(a, ac, d2 / (d2 - d6))
                    } else {
                        let va = d3 * d6 - d5 * d4;
                        if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
                            add(b, sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)))
                        } else {
                            let den = 1.0 / (va + vb + vc);
                            add(add(a, ab, vb * den), ac, vc * den)
                        }
                    }
                }
            }
        }
    };
    let e = sub(p, q);
    dot(e, e).sqrt()
}

/// Is `p` inside cell `c`? Parity of a fixed generic ray against the cell's fan triangles; `None` when ambiguous, that is when
/// `p` is within `1e-9` of the cell's surface (a chord that rides a face plane cannot be judged) or two hits are within 1e-9.
fn inside_cell(m: &dyn MeshRead, c: usize, p: V3) -> Option<bool> {
    let d = unit([0.371_391_2, 0.557_086_9, 0.742_781_5]);
    let mut ts: Vec<f64> = Vec::new();
    for s in m.cell_faces(CellIx::new(c)).iter() {
        let l = loop_pts(m, s.face());
        for tri in fan(&l) {
            if dist_tri(p, &tri) < 1e-9 {
                return None;
            }
            if let Some(t) = mt(&tri, p, d) {
                if t > 0.0 {
                    ts.push(t);
                }
            }
        }
    }
    ts.sort_by(f64::total_cmp);
    if ts.windows(2).any(|w| w[1] - w[0] < 1e-9) || ts.first().is_some_and(|t| *t < 1e-9) {
        return None;
    }
    Some(ts.len() % 2 == 1)
}

/// Counters of one family of lines: traces, lost, repeated zero steps, chord sum over the bound, wrong cell, ambiguous reference,
/// chords with a reference answer for the cell.
#[derive(Clone, Copy, Default)]
struct Cnt {
    n: u64,
    lost: u64,
    zero: u64,
    sum: u64,
    cell: u64,
    amb: u64,
    cell_checked: u64,
}

impl Cnt {
    fn merge(&mut self, o: &Cnt) {
        self.n += o.n;
        self.lost += o.lost;
        self.zero += o.zero;
        self.sum += o.sum;
        self.cell += o.cell;
        self.amb += o.amb;
        self.cell_checked += o.cell_checked;
    }
    fn bad(&self) -> u64 {
        self.lost + self.zero + self.sum + self.cell
    }
}

/// The first failing line of a kind: description, then the numbers.
type First = BTreeMap<&'static str, String>;

struct Ctx<'a> {
    m: &'a dyn MeshRead,
    t: &'a MeshTracker,
    bnd: &'a Bnd,
    big: f64,
    check_cells: bool,
}

/// Judge one traced interval against the reference length; update `c` and the first-failure record.
#[allow(clippy::too_many_arguments)]
fn judge(cx: &Ctx, c: &mut Cnt, first: &mut First, what: &str, p0: V3, d: V3, want: f64, tr: &Tr) {
    c.n += 1;
    let note = |first: &mut First, k: &'static str, extra: String| {
        first.entry(k).or_insert_with(|| format!("{what} | start {p0:?} dir {d:?} | reference chord {want:.17e} | steps {} | {extra}", tr.steps));
    };
    if tr.lost {
        c.lost += 1;
        note(first, "lost", format!("lost after sum {:.17e}", tr.sum));
        return;
    }
    if tr.zero_pairs > 0 {
        c.zero += 1;
        note(first, "zero", format!("{} pairs of zero-length steps, sum {:.17e}", tr.zero_pairs, tr.sum));
    }
    let err = (tr.sum - want).abs();
    if err > 256.0 * (tr.steps as f64 + 1.0) * EPS * cx.big {
        c.sum += 1;
        note(first, "sum", format!("sum {:.17e} error {err:.3e}", tr.sum));
    }
    if cx.check_cells {
        let mut wrong = false;
        for &(cell, len, mid) in &tr.chords {
            if len <= 1e-6 {
                continue;
            }
            match inside_cell(cx.m, cell, add(p0, d, mid)) {
                Some(true) => c.cell_checked += 1,
                Some(false) => {
                    c.cell_checked += 1;
                    wrong = true;
                    note(first, "cell", format!("chord of {len:.3e} in cell {cell} has its midpoint outside that cell"));
                    break;
                }
                None => {}
            }
        }
        c.cell += u64::from(wrong);
    }
}

/// A full line `o + t d`: trace every reference interval in both directions.
fn full_line(cx: &Ctx, sc: &mut Scratch, c: &mut Cnt, first: &mut First, what: &str, o: V3, d: V3) {
    let h = cx.bnd.hits(o, d);
    if h.len() % 2 != 0 || h.is_empty() {
        c.amb += 1;
        return;
    }
    for w in h.chunks(2) {
        let (a, b) = (w[0], w[1]);
        if b - a <= 1e-9 {
            continue;
        }
        let pa = add(o, d, a);
        let pb = add(o, d, b);
        let tr = trace(cx.t, pa, d, sc, cx.check_cells, false);
        judge(cx, c, first, &format!("{what} (+)"), pa, d, b - a, &tr);
        let tr = trace(cx.t, pb, neg(d), sc, cx.check_cells, false);
        judge(cx, c, first, &format!("{what} (-)"), pb, neg(d), b - a, &tr);
    }
}

/// A ray that starts at `o` (inside the meshed region) and runs to the next boundary crossing, in both directions.
fn start_line(cx: &Ctx, sc: &mut Scratch, c: &mut Cnt, first: &mut First, what: &str, o: V3, d: V3) {
    let h = cx.bnd.hits(o, d);
    let neg_n = h.iter().filter(|t| **t < -1e-9).count();
    let pos_n = h.iter().filter(|t| **t > 1e-9).count();
    if h.iter().any(|t| t.abs() <= 1e-9) || neg_n % 2 != 1 || pos_n % 2 != 1 {
        c.amb += 1;
        return;
    }
    let tp = h.iter().copied().find(|t| *t > 1e-9).unwrap_or(0.0);
    let tn = -h.iter().rev().copied().find(|t| *t < -1e-9).unwrap_or(0.0);
    let tr = trace(cx.t, o, d, sc, cx.check_cells, false);
    judge(cx, c, first, &format!("{what} (+)"), o, d, tp, &tr);
    let tr = trace(cx.t, o, neg(d), sc, cx.check_cells, false);
    judge(cx, c, first, &format!("{what} (-)"), o, neg(d), tn, &tr);
}

const TILTS: [f64; 9] = [0.0, 1e-9, -1e-9, 1e-6, -1e-6, 1e-3, -1e-3, 1e-2, -1e-2];
const OFFS: [f64; 8] = [1e-12, -1e-12, 1e-9, -1e-9, 1e-6, -1e-6, 1e-3, -1e-3];
const START_TILTS: [f64; 5] = [0.0, 1e-6, -1e-6, 1e-2, -1e-2];

/// Which lines of a face failed. `all`: any failure of any kind. `lost`: a lost ray on any line. `lost_big`: a lost ray on a line
/// with tilt or offset of 1e-6 or more (not riding the face plane, so no exit through a mesh vertex or edge of the plane).
/// `lost_bis_big`: the same on a bisector line (which does not aim at a vertex either).
#[derive(Default, Clone, Copy)]
struct Flags {
    all: bool,
    lost: bool,
    lost_big: bool,
    lost_bis_big: bool,
}

/// Every line of the grazing set on one face; counters per kind.
fn face_lines(cx: &Ctx, g: &FaceGeo, sc: &mut Scratch, rows: &mut BTreeMap<String, Cnt>, first: &mut First, first_big: &mut First, fl: &mut Flags) {
    let n = g.l.len();
    let spokes: Vec<V3> = g.l.iter().map(|p| unit(sub(*p, g.apex))).collect();
    let mut dirs: Vec<(String, V3)> = Vec::new();
    for k in 0..n {
        dirs.push((format!("spoke {k}"), spokes[k]));
    }
    for k in 0..n {
        let b = [spokes[k][0] + spokes[(k + 1) % n][0], spokes[k][1] + spokes[(k + 1) % n][1], spokes[k][2] + spokes[(k + 1) % n][2]];
        dirs.push((format!("bisector {k}"), unit(b)));
    }
    for (dn, sp) in &dirs {
        let kind = if dn.starts_with("spoke") { "spoke" } else { "bisector" };
        // One family of lines: runs `f` on the counter of `key`, and records which flags the new failures set.
        let mut run = |key: String, mag: f64, f: &mut dyn FnMut(&mut Cnt, &mut First, &mut Scratch)| {
            let c = rows.entry(format!("{kind}: {key}")).or_default();
            let (before, lost_before) = (c.bad(), c.lost);
            f(c, if mag >= 1e-6 { &mut *first_big } else { &mut *first }, sc);
            fl.all |= c.bad() > before;
            if c.lost > lost_before {
                fl.lost = true;
                fl.lost_big |= mag >= 1e-6;
                fl.lost_bis_big |= kind == "bisector" && mag >= 1e-6;
            }
        };
        for tilt in TILTS {
            let d = unit(add(*sp, g.nrm, tilt));
            run(format!("line through the apex, tilt {tilt:+e}"), tilt.abs(), &mut |c, first, sc| {
                full_line(cx, sc, c, first, &format!("through the apex along {dn}, tilt {tilt:+e}"), g.apex, d);
            });
        }
        for off in OFFS {
            run(format!("line parallel to the mean plane, offset {off:+e}"), off.abs(), &mut |c, first, sc| {
                full_line(cx, sc, c, first, &format!("parallel along {dn}, offset {off:+e}"), add(g.apex, g.nrm, off), *sp);
            });
        }
        for tilt in START_TILTS {
            let d = unit(add(*sp, g.nrm, tilt));
            run(format!("start on the apex, tilt {tilt:+e}"), tilt.abs(), &mut |c, first, sc| {
                start_line(cx, sc, c, first, &format!("start on the apex along {dn}, tilt {tilt:+e}"), g.apex, d);
            });
            run(format!("start on a spoke midpoint, tilt {tilt:+e}"), tilt.abs(), &mut |c, first, sc| {
                for k in 0..n {
                    let mid = add(g.apex, sub(g.l[k], g.apex), 0.5);
                    start_line(cx, sc, c, first, &format!("start on the midpoint of spoke {k} along {dn}, tilt {tilt:+e}"), mid, d);
                }
            });
        }
    }
}

fn stamp(what: &str, t0: Instant) {
    println!("W615|stage|{what}|{:.1}", t0.elapsed().as_secs_f64());
}

fn quantile(v: &[f64], q: f64) -> f64 {
    v[((v.len() - 1) as f64 * q) as usize]
}

fn decade(w: f64) -> i32 {
    if w <= 0.0 { -30 } else { w.log10().floor() as i32 }
}

struct FaceOut {
    face: usize,
    warp: f64,
    rows: BTreeMap<String, Cnt>,
    first: First,
    first_big: First,
    fl: Flags,
}

fn run_set(cx: &Ctx, name: &str, faces: &[usize], geos: &BTreeMap<usize, FaceGeo>, t0: Instant) -> Vec<FaceOut> {
    let outs: Vec<FaceOut> = faces
        .par_iter()
        .map_init(Scratch::new, |sc, &f| {
            let g = &geos[&f];
            let mut o = FaceOut { face: f, warp: g.warp, rows: BTreeMap::new(), first: First::new(), first_big: First::new(), fl: Flags::default() };
            face_lines(cx, g, sc, &mut o.rows, &mut o.first, &mut o.first_big, &mut o.fl);
            o
        })
        .collect();
    stamp(&format!("lines {name}"), t0);
    let mut by_row: BTreeMap<&str, Cnt> = BTreeMap::new();
    let mut tot = Cnt::default();
    for o in &outs {
        for (k, c) in &o.rows {
            by_row.entry(k).or_default().merge(c);
            tot.merge(c);
        }
    }
    println!("W615|{name}|faces {}|traces {}|lost {}|zero-length pairs {}|chord sum over bound {}|wrong cell {}|ambiguous reference {}|chords with a cell answer {}", faces.len(), tot.n, tot.lost, tot.zero, tot.sum, tot.cell, tot.amb, tot.cell_checked);
    for (k, c) in &by_row {
        println!("W615|{name}|row|{k}|traces {}|lost {}|zero {}|sum {}|cell {}|amb {}", c.n, c.lost, c.zero, c.sum, c.cell, c.amb);
    }
    let bad_faces: Vec<&FaceOut> = outs.iter().filter(|o| o.rows.values().any(|c| c.bad() > 0)).collect();
    println!("W615|{name}|faces with at least one failing line {} of {}", bad_faces.len(), faces.len());
    for kind in ["lost", "zero", "sum", "cell"] {
        match outs.iter().find_map(|o| o.first.get(kind).map(|s| (o.face, s))) {
            Some((f, s)) => println!("W615|{name}|first {kind}|face {f}|{s}"),
            None => println!("W615|{name}|first {kind}|none"),
        }
        match outs.iter().find_map(|o| o.first_big.get(kind).map(|s| (o.face, s))) {
            Some((f, s)) => println!("W615|{name}|first {kind} on a line off the face plane (tilt or offset 1e-6 or more)|face {f}|{s}"),
            None => println!("W615|{name}|first {kind} on a line off the face plane (tilt or offset 1e-6 or more)|none"),
        }
    }
    // Warp of the failing faces against all sampled faces, by decade of warp (dev / bbox diagonal), with four readings of "failing".
    let mut hist: BTreeMap<i32, [usize; 5]> = BTreeMap::new();
    for o in &outs {
        let e = hist.entry(decade(o.warp)).or_default();
        e[0] += 1;
        e[1] += usize::from(o.fl.all);
        e[2] += usize::from(o.fl.lost);
        e[3] += usize::from(o.fl.lost_big);
        e[4] += usize::from(o.fl.lost_bis_big);
    }
    for (dk, e) in &hist {
        println!("W615|{name}|warp decade 1e{dk}|faces {}|any failure on any line {}|a lost ray on any line {}|a lost ray on a line off the face plane (tilt or offset 1e-6 or more) {}|a lost ray on a bisector line off the face plane {}", e[0], e[1], e[2], e[3], e[4]);
    }
    for (label, pick) in [("any failure", 0usize), ("a lost ray", 1), ("a lost ray off the face plane", 2), ("a lost ray on a bisector line off the face plane", 3)] {
        let mut wf: Vec<f64> = outs
            .iter()
            .filter(|o| match pick {
                0 => o.fl.all,
                1 => o.fl.lost,
                2 => o.fl.lost_big,
                _ => o.fl.lost_bis_big,
            })
            .map(|o| o.warp)
            .collect();
        wf.sort_by(f64::total_cmp);
        if wf.is_empty() {
            println!("W615|{name}|warp of faces with {label}|none");
        } else {
            println!("W615|{name}|warp of faces with {label}|count {}|min {:.3e}|median {:.3e}|max {:.3e}", wf.len(), wf[0], quantile(&wf, 0.5), wf[wf.len() - 1]);
        }
    }
    outs
}

/// Ordinary rays: counts of lost, zero pairs, over the bound, and how near the apex of a non-planar face each crossing lies.
fn ordinary(cx: &Ctx, name: &str, seeds: &[(V3, V3)], np: &BTreeMap<usize, (V3, f64)>, t0: Instant) {
    #[derive(Default, Clone, Copy)]
    struct R {
        iv: u64,
        steps: u64,
        lost: u64,
        zero: u64,
        sum: u64,
        amb: u64,
        cross_np: u64,
        near3: u64,
        near2: u64,
        min_rel: f64,
    }
    let res: Vec<R> = seeds
        .par_chunks(512)
        .map_init(Scratch::new, |sc, ch| {
            let mut r = R { min_rel: f64::INFINITY, ..R::default() };
            for &(o, d) in ch {
                let h = cx.bnd.hits(o, d);
                if h.len() % 2 != 0 || h.is_empty() {
                    r.amb += 1;
                    continue;
                }
                for w in h.chunks(2) {
                    let (a, b) = (w[0], w[1]);
                    if b - a <= 1e-9 {
                        continue;
                    }
                    let p0 = add(o, d, a);
                    let tr = trace(cx.t, p0, d, sc, false, true);
                    r.iv += 1;
                    r.steps += tr.steps as u64;
                    if tr.lost {
                        r.lost += 1;
                        continue;
                    }
                    r.zero += u64::from(tr.zero_pairs > 0);
                    r.sum += u64::from((tr.sum - (b - a)).abs() > 256.0 * (tr.steps as f64 + 1.0) * EPS * cx.big);
                    for &(f, at) in &tr.crossed {
                        if let Some((apex, diam)) = np.get(&(f as usize)) {
                            let x = add(p0, d, at);
                            let rel = dot(sub(x, *apex), sub(x, *apex)).sqrt() / diam;
                            r.cross_np += 1;
                            r.near2 += u64::from(rel < 1e-2);
                            r.near3 += u64::from(rel < 1e-3);
                            r.min_rel = r.min_rel.min(rel);
                        }
                    }
                }
            }
            r
        })
        .collect();
    let mut t = R { min_rel: f64::INFINITY, ..R::default() };
    for r in &res {
        t.iv += r.iv;
        t.steps += r.steps;
        t.lost += r.lost;
        t.zero += r.zero;
        t.sum += r.sum;
        t.amb += r.amb;
        t.cross_np += r.cross_np;
        t.near3 += r.near3;
        t.near2 += r.near2;
        t.min_rel = t.min_rel.min(r.min_rel);
    }
    println!(
        "W615|ordinary {name}|rays {}|ambiguous reference {}|intervals {}|steps {}|lost {}|zero-length pairs {}|chord sum over bound {}|crossings of non-planar faces {}|within 1e-2 of the apex (relative to the face diagonal) {}|within 1e-3 {}|closest {:.3e}",
        seeds.len(), t.amb, t.iv, t.steps, t.lost, t.zero, t.sum, t.cross_np, t.near2, t.near3, t.min_rel
    );
    stamp(&format!("ordinary {name}"), t0);
}

fn audit(m: &dyn MeshRead, t0: Instant) {
    let mode = std::env::var("W615_MODE").unwrap_or_else(|_| "graze".into());
    let nfaces: usize = std::env::var("W615_FACES").ok().and_then(|s| s.parse().ok()).unwrap_or(2000);
    let nord: usize = std::env::var("W615_RAYS").ok().and_then(|s| s.parse().ok()).unwrap_or(1_000_000);
    let nf = m.count(MeshEntityKind::Face);
    let co = m.coords();
    let big = (0..m.count(MeshEntityKind::Vertex)).map(|v| co.x[v].abs().max(co.y[v].abs()).max(co.z[v].abs())).fold(0.0, f64::max);
    let tr = build(m);
    let info = tr.info();
    println!("W615|mesh|faces {nf}|cells {}|tracker faceted (non-planar) faces {}|convex cells {}|max |coord| {big:.3}", info.cells, info.faceted_faces, info.convex_cells);
    stamp("build", t0);
    // Classification of every face by the tracker's own measure.
    let flags: Vec<(bool, bool, f64)> = (0..nf)
        .into_par_iter()
        .map(|f| match face_geo(m, FaceIx::new(f)) {
            Some(g) => (nonplanar(&g), m.face_right(FaceIx::new(f)).is_some(), g.warp),
            None => (false, false, 0.0),
        })
        .collect();
    let np_all: Vec<usize> = (0..nf).filter(|&f| flags[f].0).collect();
    println!("W615|classification|non-planar by the tracker's measure {} (tracker reports {})|of them interior {}", np_all.len(), info.faceted_faces, np_all.iter().filter(|&&f| flags[f].1).count());
    let mut wall: Vec<f64> = np_all.iter().map(|&f| flags[f].2).collect();
    wall.sort_by(f64::total_cmp);
    println!(
        "W615|warp of all non-planar faces (max distance from the mean plane / bbox diagonal)|min {:.3e}|p10 {:.3e}|median {:.3e}|p90 {:.3e}|p99 {:.3e}|max {:.3e}",
        wall[0], quantile(&wall, 0.1), quantile(&wall, 0.5), quantile(&wall, 0.9), quantile(&wall, 0.99), wall[wall.len() - 1]
    );
    let mut dh: BTreeMap<i32, usize> = BTreeMap::new();
    for w in &wall {
        *dh.entry(decade(*w)).or_default() += 1;
    }
    for (k, v) in &dh {
        println!("W615|warp decade 1e{k} of all non-planar faces|{v}");
    }
    // Boundary faces for the reference.
    let mut bnd = Bnd { lo: Vec::new(), hi: Vec::new(), tris: Vec::new() };
    for f in 0..nf {
        if m.face_right(FaceIx::new(f)).is_none() {
            let l = loop_pts(m, FaceIx::new(f));
            let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            for p in &l {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            bnd.lo.push(lo);
            bnd.hi.push(hi);
            bnd.tris.push(fan(&l));
        }
    }
    println!("W615|boundary faces|{}", bnd.lo.len());
    stamp("reference", t0);
    let check_cells = mode == "graze";
    let cx = Ctx { m, t: &tr, bnd: &bnd, big, check_cells };
    let mut rng = SplitMix64(0x6150_0000_0000_0001);

    if mode == "graze" {
        // Non-planar interior faces: the 50 most warped, plus a seeded sample of `nfaces` of the rest.
        let mut interior: Vec<usize> = np_all.iter().copied().filter(|&f| flags[f].1).collect();
        interior.sort_by(|&a, &b| flags[b].2.total_cmp(&flags[a].2).then(a.cmp(&b)));
        let top: Vec<usize> = interior.iter().copied().take(50).collect();
        let mut rest: Vec<usize> = interior.iter().copied().skip(50).collect();
        rest.sort_unstable();
        let pick = |pool: &mut Vec<usize>, k: usize, rng: &mut SplitMix64| -> Vec<usize> {
            let k = k.min(pool.len());
            for i in 0..k {
                let j = i + ((rng.unit() * 0.5 + 0.5) * (pool.len() - i) as f64) as usize % (pool.len() - i);
                pool.swap(i, j);
            }
            let mut v = pool[..k].to_vec();
            v.sort_unstable();
            v
        };
        let mut set_np = pick(&mut rest, nfaces, &mut rng);
        set_np.extend(top.iter().copied());
        // Control: faces the tracker treats as planar, polygons of 4 or more vertices first (triangles have no warp to test).
        let mut planar: Vec<usize> = (0..nf).filter(|&f| flags[f].1 && !flags[f].0 && m.face_vertices(FaceIx::new(f)).len() > 3).collect();
        println!("W615|control pool|interior planar-treated faces with 4 or more vertices {}", planar.len());
        planar.sort_by(|&a, &b| flags[b].2.total_cmp(&flags[a].2).then(a.cmp(&b)));
        let ctop: Vec<usize> = planar.iter().copied().take(50).collect();
        let mut crest: Vec<usize> = planar.iter().copied().skip(50).collect();
        crest.sort_unstable();
        let mut set_pl = pick(&mut crest, nfaces, &mut rng);
        set_pl.extend(ctop.iter().copied());
        let mut geos: BTreeMap<usize, FaceGeo> = BTreeMap::new();
        for &f in set_np.iter().chain(set_pl.iter()) {
            geos.insert(f, face_geo(m, FaceIx::new(f)).expect("face geometry"));
        }
        println!("W615|sets|non-planar {} (50 most warped + {} seeded)|planar control {} (50 closest to the tolerance + {} seeded)", set_np.len(), set_np.len() - 50, set_pl.len(), set_pl.len() - 50);
        run_set(&cx, "NONPLANAR", &set_np, &geos, t0);
        run_set(&cx, "CONTROL", &set_pl, &geos, t0);
    } else {
        // Ordinary seeded rays. Family F: through a random point of a random non-planar interior face, any direction.
        // Family G: a random point of the mesh bounding box, any direction.
        let npa: BTreeMap<usize, (V3, f64)> = np_all
            .iter()
            .map(|&f| {
                let g = face_geo(m, FaceIx::new(f)).expect("geo");
                (f, (g.apex, g.diam))
            })
            .collect();
        let interior: Vec<usize> = np_all.iter().copied().filter(|&f| flags[f].1).collect();
        let iso = |rng: &mut SplitMix64| {
            let (z, ph) = (rng.unit(), (rng.unit() + 1.0) * std::f64::consts::PI);
            let s = (1.0 - z * z).max(0.0).sqrt();
            [s * ph.cos(), s * ph.sin(), z]
        };
        let mut sf: Vec<(V3, V3)> = Vec::with_capacity(nord);
        for _ in 0..nord {
            let f = interior[((rng.unit() * 0.5 + 0.5) * interior.len() as f64) as usize % interior.len()];
            let l = loop_pts(m, FaceIx::new(f));
            let tris = fan(&l);
            let tri = tris[((rng.unit() * 0.5 + 0.5) * tris.len() as f64) as usize % tris.len()];
            let (mut u, mut v) = ((rng.unit() + 1.0) * 0.5, (rng.unit() + 1.0) * 0.5);
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            let w = 1.0 - u - v;
            let p = [0, 1, 2].map(|k| w * tri[0][k] + u * tri[1][k] + v * tri[2][k]);
            sf.push((p, iso(&mut rng)));
        }
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for v in 0..m.count(MeshEntityKind::Vertex) {
            let p = [co.x[v], co.y[v], co.z[v]];
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let mut sg: Vec<(V3, V3)> = Vec::with_capacity(nord);
        for _ in 0..nord {
            let p = [0, 1, 2].map(|k| lo[k] + (rng.unit() * 0.5 + 0.5) * (hi[k] - lo[k]));
            sg.push((p, iso(&mut rng)));
        }
        ordinary(&cx, "F (through a random point of a non-planar interior face)", &sf, &npa, t0);
        ordinary(&cx, "G (a random point of the bounding box)", &sg, &npa, t0);
    }
}

const CYL: &str = "let cyl = all faces - all faces\nfor f in all faces {\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {\n    set cyl = cyl | f\n  }\n}\n";

#[test]
#[ignore]
fn w615_beavrs_graze() {
    let t0 = Instant::now();
    let deck: PathBuf = std::env::var("W615_DECK").map(PathBuf::from).unwrap_or_else(|_| mini());
    let body = format!("{SIZING}let au = mesh.auto(strategy: \"prism\")\n");
    let mut s = imported(&deck);
    let v = script(
        &mut s,
        &format!("{body}let pl = mesh.plan(targets: all volumes)\nlet m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\n{CYL}for f in cyl {{\n  print \"cyl\", f\n}}\n"),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().unwrap_or_else(|_| panic!("mesh id"));
    let cyl: Vec<String> = lines(&out, "cyl").map(str::to_owned).collect();
    stamp("mesh.run", t0);
    s.call(Request::Apply { op: "mesh.preserve_volume".into(), params: serde_json::json!({"mesh": id.to_string(), "surfaces": cyl}), version: None })
        .unwrap_or_else(|e| panic!("preserve: {e} {}", e.data));
    stamp("preserve_volume", t0);
    let st = s.workspace().state();
    let m = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
    audit(m, t0);
    let _ = FaceIx::new(0);
}
