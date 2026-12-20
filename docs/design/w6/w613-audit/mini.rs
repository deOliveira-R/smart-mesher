//! W6-13 AUDIT (1): the tracker on the mini BEAVRS mesh (after `mesh.preserve_volume`), whose wedges have warped side quads.
//! Run in the cloud by `run.sh` (copied into `crates/sm-mesher/tests/it/`, with `sm-rt` and `sm-rt-api` added as dev-dependencies
//! of that crate in the cloud checkout only). Prints rows `W613|...`.
//!
//! Rays: seeded, each through a random interior point of a fan triangle of a random face that fails planarity at the
//! validator's `1e-6` (a face of the near volumes), in a random direction with `|d . n| > 0.3`.
//! Reference chord of a line through the meshed region: the intervals between the sorted crossings of the boundary faces'
//! fan triangles (faces with one cell), independent of the tracker (plain Moller-Trumbore, brute force over an AABB prefilter).
//! The tracker traces each interval from its entry point; its chords must add up to the interval length within the bound
//! `BOUND = 256 (k + 1) eps R` (k = faces crossed on the interval, R = largest |coordinate| of the mesh, eps = 2^-52): the
//! distance to a face is computed from coordinates of size R with a few operations (a few eps R, here with a factor 64 of
//! margin for the glancing angles that the `|d . n| > 0.3` bound only covers for the warped faces), and the k + 1 chords are
//! added. The bound is written here before any run; a ray over it is a failure to report, not a reason to change the bound.
//! Timing: the same rays and intervals through the tracker built at the default planarity `1e-9` and through a counterfactual
//! one built at planarity 1.0 (every face takes the planar path and every cell the convex fast path; it is NOT a proposal, it
//! shows what the warped faces cost), interleaved, one thread, `W613_ROUNDS` rounds.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Instant;

use rayon::prelude::*;
use sm_core::{EntityId, EntityKind, Point3, Vector3};
use sm_layer_api::MeshLayer;
use sm_mesh_api::{CellIx, FaceIx, GeomTol, MeshEntity, MeshEntityKind, MeshRead, ViolationCode, validate_geometry};
use sm_protocol::{Endpoint, Request};
use sm_rt::{MeshTracker, MeshTrackerBuilder};
use sm_rt_api::{BoundarySpec, BuildInput, BuildOptions, ComplementPolicy, FaceAction, RegionRule, Scratch, StepEnd, Tracker};
use sm_testkit::surf3::SplitMix64;

use crate::beavrs_sweep::{SIZING, lines, mini};
use crate::prism::{imported, script};

type V3 = [f64; 3];
const EPS: f64 = f64::EPSILON;

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn loop_pts(m: &dyn MeshRead, f: FaceIx) -> Vec<V3> {
    let co = m.coords();
    m.face_vertices(f).iter().map(|v| [co.x[v.get()], co.y[v.get()], co.z[v.get()]]).collect()
}

/// Fan triangles of a face about the vertex mean (the triangle itself for a triangle).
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

struct Bf {
    tris: Vec<[V3; 3]>,
    lo: V3,
    hi: V3,
}

fn hits(bfs: &[Bf], o: V3, d: V3) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for b in bfs {
        // slab test on the face box (padded)
        let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
        let mut ok = true;
        for k in 0..3 {
            let (lo, hi) = (b.lo[k] - 1e-9, b.hi[k] + 1e-9);
            if d[k].abs() < 1e-300 {
                if o[k] < lo || o[k] > hi {
                    ok = false;
                    break;
                }
            } else {
                let (a, c) = ((lo - o[k]) / d[k], (hi - o[k]) / d[k]);
                t0 = t0.max(a.min(c));
                t1 = t1.min(a.max(c));
            }
        }
        if !ok || t0 > t1 {
            continue;
        }
        let mut mine: Vec<f64> = Vec::new();
        for tri in &b.tris {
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

struct Ray {
    o: V3,
    d: V3,
    /// Intervals `(t_in, t_out)` of the meshed region along the line (from the boundary crossings).
    iv: Vec<(f64, f64)>,
}

/// One traced interval: chords sum, steps, whether lost, warped faces crossed.
struct Tr {
    sum: f64,
    steps: usize,
    lost: bool,
    warped: usize,
}

fn trace(t: &MeshTracker, p0: V3, d: V3, warped: &[u32], sc: &mut Scratch) -> Tr {
    let mut r = Tr { sum: 0.0, steps: 0, lost: false, warped: 0 };
    let Ok(mut st) = t.init_state(Point3::new(p0[0], p0[1], p0[2]), Vector3::new(d[0], d[1], d[2]), None, sc) else {
        r.lost = true;
        return r;
    };
    if st.cell.is_none() {
        r.lost = true;
        return r;
    }
    let is_w = |f: u32| warped.binary_search(&f).is_ok();
    for _ in 0..1_000_000 {
        let Ok(s) = t.step(&mut st, f64::INFINITY, sc) else {
            r.lost = true;
            return r;
        };
        r.sum += s.dist;
        r.steps += 1;
        match s.end {
            StepEnd::Lost(_) => {
                r.lost = true;
                return r;
            }
            StepEnd::CellFace { face, .. } => r.warped += usize::from(is_w(face.0)),
            StepEnd::RegionBoundary { face, .. } => {
                r.warped += usize::from(is_w(face.0));
                if st.cell.is_none() {
                    return r;
                }
            }
            StepEnd::Boundary { face, action: FaceAction::Reflect | FaceAction::Wrap { .. }, .. } => {
                r.warped += usize::from(is_w(face.0));
            }
            StepEnd::Boundary { face, .. } => {
                r.warped += usize::from(is_w(face.0));
                return r;
            }
            _ => {}
        }
    }
    r.lost = true;
    r
}

fn build(m: &dyn MeshRead, planarity_tol: f64) -> (MeshTracker, usize) {
    let (regions, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
    let input = BuildInput::Mesh(sm_rt_api::MeshInput::new(m, &regions, &bnd, &comp));
    let mut o = BuildOptions::default();
    o.planarity_tol = planarity_tol;
    let (t, rep) = MeshTrackerBuilder.build_concrete(&input, &o).expect("tracker");
    let listed = rep.issues.iter().filter(|i| i.code == "mesh.nonplanar_face").count();
    (t, listed)
}

fn stamp(what: &str, t0: Instant) {
    println!("W613|stage|{what}|{:.1}", t0.elapsed().as_secs_f64());
}

fn audit(m: &dyn MeshRead, nrays: usize, rounds: usize, t0: Instant) {
    let nf = m.count(MeshEntityKind::Face);
    let nc = m.count(MeshEntityKind::Cell);
    let co = m.coords();
    let big = (0..m.count(MeshEntityKind::Vertex)).map(|v| co.x[v].abs().max(co.y[v].abs()).max(co.z[v].abs())).fold(0.0, f64::max);
    // Faces that fail planarity at the validator's default (information under `sound`).
    let viol = validate_geometry(m, &GeomTol::default());
    let mut warped: Vec<u32> = viol
        .iter()
        .filter(|v| v.code == ViolationCode::GeomPlanar)
        .filter_map(|v| match v.entity {
            Some(MeshEntity::Face(f)) => Some(f.get() as u32),
            _ => None,
        })
        .collect();
    warped.sort_unstable();
    warped.dedup();
    let other: BTreeSet<String> = viol.iter().filter(|v| v.code != ViolationCode::GeomPlanar).map(|v| format!("{:?}", v.code)).collect();
    let mut vols: BTreeSet<EntityId> = BTreeSet::new();
    let mut ncell_w = 0usize;
    for c in 0..nc {
        let ci = CellIx::new(c);
        if m.cell_faces(ci).iter().any(|s| warped.binary_search(&(s.face().get() as u32)).is_ok()) {
            ncell_w += 1;
            vols.insert(m.cell_class(ci).entity);
        }
    }
    let _ = EntityKind::TopoVolume;
    println!(
        "W613|mesh|faces {nf}|cells {nc}|geom.planar {}|other codes {other:?}|cells with a warped face {ncell_w}|near volumes {}|max |coord| {big:.3}",
        warped.len(),
        vols.len()
    );
    stamp("validate", t0);
    // Boundary faces for the reference.
    let bfs: Vec<Bf> = (0..nf)
        .filter(|&f| m.face_right(FaceIx::new(f)).is_none())
        .map(|f| {
            let l = loop_pts(m, FaceIx::new(f));
            let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            for p in &l {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            Bf { tris: fan(&l), lo, hi }
        })
        .collect();
    println!("W613|boundary faces|{}", bfs.len());
    // Seeded rays through the warped faces.
    let mut rng = SplitMix64(0x5713_0000_0000_0001);
    let mut seeds: Vec<(u32, usize, f64, f64, f64, f64, f64)> = Vec::with_capacity(nrays);
    for _ in 0..nrays {
        let f = warped[(rng.unit() * warped.len() as f64) as usize % warped.len()];
        let (u, v) = (0.1 + 0.35 * rng.unit(), 0.1 + 0.35 * rng.unit());
        let (z, ph) = (rng.unit() * 2.0 - 1.0, rng.unit() * std::f64::consts::TAU);
        seeds.push((f, (rng.unit() * 1e6) as usize, u, v, z, ph, 0.0));
    }
    let rays: Vec<Option<Ray>> = seeds
        .par_iter()
        .map(|&(f, pick, u, v, z, ph, _)| {
            let l = loop_pts(m, FaceIx::new(f as usize));
            let tris = fan(&l);
            let tri = tris[pick % tris.len()];
            let w = 1.0 - u - v;
            let p = [0, 1, 2].map(|k| w * tri[0][k] + u * tri[1][k] + v * tri[2][k]);
            let n = cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
            let nl = dot(n, n).sqrt();
            let s = (1.0 - z * z).max(0.0).sqrt();
            let d = [s * ph.cos(), s * ph.sin(), z];
            if dot(d, n).abs() / nl <= 0.3 {
                return None;
            }
            let h = hits(&bfs, p, d);
            if h.len() % 2 != 0 || h.is_empty() {
                return Some(Ray { o: p, d, iv: vec![(f64::NAN, f64::NAN)] });
            }
            Some(Ray { o: p, d, iv: h.chunks(2).map(|c| (c[0], c[1])).filter(|(a, b)| b - a > 1e-9).collect() })
        })
        .collect();
    let rays: Vec<Ray> = rays.into_iter().flatten().collect();
    let ambiguous = rays.iter().filter(|r| r.iv.iter().any(|(a, _)| a.is_nan())).count();
    let rays: Vec<Ray> = rays.into_iter().filter(|r| !r.iv.iter().any(|(a, _)| a.is_nan())).collect();
    let total_iv: usize = rays.iter().map(|r| r.iv.len()).sum();
    println!("W613|rays|{} usable|{ambiguous} ambiguous (odd or empty reference crossings)|{total_iv} intervals", rays.len());
    stamp("rays", t0);

    // The tracker at its own tolerance, and its counts.
    let (ta, listed) = build(m, 1e-9);
    let ia = ta.info();
    println!(
        "W613|tracker 1e-9|faces {}|faceted (non-planar) {}|exact {}|convex cells {} of {}|issues listed (cap 16) {listed}",
        ia.faces, ia.faceted_faces, ia.exact_faces, ia.convex_cells, ia.cells
    );
    stamp("build 1e-9", t0);

    // sm-quality on the same mesh: convexity at the tracker's tolerance must equal the tracker's convex cells; the pyramid-rule
    // volume against the validator's fan volume; the Transport flatness grades.
    let cr = sm_quality::convexity_report(m, sm_quality::RT_PLANARITY_TOL);
    println!("W613|sm-quality convexity at 1e-9|convex {}|eligible {}|tracker convex cells {}|max convexity {:.3e}", cr.convex, cr.eligible, ia.convex_cells, cr.max_convexity);
    let fv = sm_quality::fv_geometry(m).expect("fv geometry");
    let (mut max_rel, mut max_abs) = (0.0f64, 0.0f64);
    for c in 0..nc {
        let a = sm_mesh_api::cell_volume(m, CellIx::new(c));
        let d = (fv.cell_volume[c] - a).abs();
        max_abs = max_abs.max(d);
        max_rel = max_rel.max(d / a.abs());
    }
    println!("W613|sm-quality pyramid-rule volume vs fan volume|max abs difference {max_abs:.3e}|max relative {max_rel:.3e}");
    let flat = sm_quality::fv_compute(m, &fv, &[sm_quality::FvMetric::FaceFlatness]).expect("flatness");
    let rule = sm_quality::rules(sm_quality::Profile::Transport)
        .iter()
        .find(|r| matches!(r.measure, sm_quality::Measure::Fv(sm_quality::FvMetric::FaceFlatness)))
        .copied()
        .expect("transport flatness rule");
    let (mut worst_flat, mut warn, mut fail) = (1.0f64, 0usize, 0usize);
    for (f, &x) in flat[0].values.iter().enumerate() {
        if !x.is_finite() {
            continue;
        }
        worst_flat = worst_flat.min(x);
        match rule.grade(x, m.face_right(FaceIx::new(f)).is_none()) {
            sm_quality::Grade::Warn => warn += 1,
            sm_quality::Grade::Fail => fail += 1,
            _ => {}
        }
    }
    println!("W613|sm-quality Transport flatness|smallest {worst_flat:.6}|warn {warn}|fail {fail}");
    stamp("sm-quality", t0);

    // Check pass: every interval, bound, losses.
    let pass = |t: &MeshTracker| -> (usize, usize, usize, f64, f64, usize, usize, usize) {
        let (mut lost, mut over, mut nowarp, mut maxe, mut maxr, mut steps, mut ints, mut rl) = (0, 0, 0, 0.0f64, 0.0f64, 0, 0, 0);
        let res: Vec<(usize, usize, usize, f64, f64, usize, usize, usize)> = rays
            .par_iter()
            .map(|r| {
                let mut sc = Scratch::new();
                let (mut l, mut ov, mut me, mut mr, mut st, mut wr, mut ni) = (0usize, 0usize, 0.0f64, 0.0f64, 0usize, 0usize, 0usize);
                for &(a, b) in &r.iv {
                    let p0 = [r.o[0] + a * r.d[0], r.o[1] + a * r.d[1], r.o[2] + a * r.d[2]];
                    let tr = trace(t, p0, r.d, &warped, &mut sc);
                    ni += 1;
                    st += tr.steps;
                    wr += tr.warped;
                    if tr.lost {
                        l += 1;
                        continue;
                    }
                    let err = (tr.sum - (b - a)).abs();
                    let bound = 256.0 * (tr.steps as f64 + 1.0) * EPS * big;
                    me = me.max(err);
                    mr = mr.max(err / (b - a));
                    if err > bound {
                        ov += 1;
                    }
                }
                (l, ov, usize::from(wr == 0), me, mr, st, ni, usize::from(l > 0))
            })
            .collect();
        for x in res {
            lost += x.0;
            over += x.1;
            nowarp += x.2;
            maxe = maxe.max(x.3);
            maxr = maxr.max(x.4);
            steps += x.5;
            ints += x.6;
            rl += x.7;
        }
        let _ = rl;
        (lost, over, nowarp, maxe, maxr, steps, ints, rl)
    };
    let (lost, over, nowarp, maxe, maxr, steps, ints, _) = pass(&ta);
    println!(
        "W613|check 1e-9|intervals {ints}|steps {steps}|lost {lost}|over bound {over}|rays crossing no warped face {nowarp}|max abs chord-sum error {maxe:.3e}|max relative {maxr:.3e}"
    );
    stamp("check", t0);

    // Counterfactual: planarity 1.0, every face planar-tracked.
    let (tb, _) = build(m, 1.0);
    let ib = tb.info();
    println!("W613|tracker counterfactual 1.0|faceted {}|convex cells {} of {}", ib.faceted_faces, ib.convex_cells, ib.cells);
    let (lost_b, over_b, _, maxe_b, maxr_b, steps_b, _, _) = pass(&tb);
    println!("W613|check counterfactual|steps {steps_b}|lost {lost_b}|over bound {over_b}|max abs chord-sum error {maxe_b:.3e}|max relative {maxr_b:.3e}");
    stamp("build and check counterfactual", t0);

    // Timing: one thread, interleaved (W613_ROUNDS=0 skips it: the correctness part does not need the c3 machine).
    if rounds > 0 {
    let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().expect("pool");
    let run = |t: &MeshTracker| -> f64 {
        let t1 = Instant::now();
        let mut sink = 0.0;
        pool.install(|| {
            let mut sc = Scratch::new();
            for r in &rays {
                for &(a, _) in &r.iv {
                    let p0 = [r.o[0] + a * r.d[0], r.o[1] + a * r.d[1], r.o[2] + a * r.d[2]];
                    sink += trace(t, p0, r.d, &warped, &mut sc).sum;
                }
            }
        });
        std::hint::black_box(sink);
        t1.elapsed().as_secs_f64()
    };
    let _ = run(&ta); // warm
    let _ = run(&tb);
    let (mut sa, mut sb) = (Vec::new(), Vec::new());
    for k in 0..rounds {
        let (a, b) = if k % 2 == 0 { (run(&ta), run(&tb)) } else { let b = run(&tb); (run(&ta), b) };
        println!("W613|time round {k}|default 1e-9 {a:.3} s|counterfactual 1.0 {b:.3} s|ratio {:.3}", a / b);
        sa.push(a);
        sb.push(b);
    }
    let med = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    println!("W613|time median|default {:.3} s|counterfactual {:.3} s|ratio {:.3}|steps {steps}", med(&mut sa), med(&mut sb), med(&mut sa.clone()) / med(&mut sb.clone()));
    stamp("timing", t0);
    }
    assert_eq!(lost, 0, "lost rays");
    assert_eq!(ambiguous, 0, "reference crossings of odd parity");
    assert_eq!(over, 0, "chord sums over the bound");
    assert_eq!(nowarp, 0, "rays that crossed no warped face");
}

const CYL: &str = "let cyl = all faces - all faces\nfor f in all faces {\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {\n    set cyl = cyl | f\n  }\n}\n";

#[test]
#[ignore]
fn w613_audit_mini() {
    let t0 = Instant::now();
    let deck: PathBuf = std::env::var("W613_DECK").map(PathBuf::from).unwrap_or_else(|_| mini());
    let nrays: usize = std::env::var("W613_RAYS").ok().and_then(|s| s.parse().ok()).unwrap_or(20_000);
    let rounds: usize = std::env::var("W613_ROUNDS").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    let body = match std::env::var("W613_SCRIPT") {
        Ok(p) => std::fs::read_to_string(p).expect("script"),
        Err(_) => format!("{SIZING}let au = mesh.auto(strategy: \"prism\")\n"),
    };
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
    audit(m, nrays, rounds, t0);
}
