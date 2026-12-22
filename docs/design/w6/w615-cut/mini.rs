//! W6-15 PROTOB (2): the mini BEAVRS mesh (after `mesh.preserve_volume`, as in `w613-audit/mini.rs`), cut for tracking, through the
//! real tracker (not changed). Copied into `crates/sm-mesher/tests/it/w615mini.rs` IN THE CLOUD CHECKOUT ONLY by `run-mini.sh`
//! (with `w615cut.rs`, the `mod` lines, and `sm-rt` / `sm-rt-api` as dev-dependencies of sm-mesher there).
//! Rows `W615|mini|...` and `W615|lines|...`. The test asserts only that the cut is sound and conforming (a flat mesh for the
//! tracker); failed lines are results, not assertion failures.
//!
//! (a) the cut: the faces the tracker treats as non-planar are fanned, the cells that have one are cut; conformity is checked
//! from the counts of faces and the parents of their two cells. (b) seeded generic rays through warped faces (the generator and seed of
//! `w613-audit/mini.rs`; the face list differs: the tracker's own non-planar faces at 1e-9, interior ones, so the rays differ): lost, chord sums against the bound `256 (k + 1) eps R` written there before any run, for the
//! uncut and the cut tracker; the first `W615_SEQ` rays also against the sorted crossings of the uncut fan surface (sequence of
//! parents). (c) grazing lines through the apex of `W615_FACES` formerly warped faces (the accept cases and the spoke families of
//! `rv_graze.rs`, spokes 0 and 2), uncut tracker and cut tracker. (d) cost: steps and time per ray, interleaved, one thread.
use std::path::PathBuf;
use std::time::Instant;

use rayon::prelude::*;
use sm_core::EntityId;
use sm_layer_api::MeshLayer;
use sm_mesh_api::{CellIx, FaceIx, MeshEntityKind, MeshRead};
use sm_protocol::{Endpoint, Request};
use sm_rt::{MeshTracker, MeshTrackerBuilder};
use sm_rt_api::{BoundarySpec, BuildInput, BuildOptions, ComplementPolicy, RegionRule, Scratch, Tracker};
use sm_testkit::surf3::SplitMix64;

use crate::beavrs_sweep::{SIZING, lines, mini};
use crate::prism::{imported, script};
use crate::w615cut::{EdgeIdx, Case, Mode, Setup, Surf, V3, add, cross, cut, dot, frame, loop_pts, run_cases, sub, trace, tracker_nonplanar, unit};

const EPS: f64 = f64::EPSILON;

fn build(m: &dyn MeshRead, planarity_tol: f64) -> MeshTracker {
    let (regions, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
    let input = BuildInput::Mesh(sm_rt_api::MeshInput::new(m, &regions, &bnd, &comp));
    let mut o = BuildOptions::default();
    o.planarity_tol = planarity_tol;
    MeshTrackerBuilder.build_concrete(&input, &o).expect("tracker").0
}

fn stamp(what: &str, t0: Instant) {
    println!("W615|mini|stage|{what}|{:.1} s", t0.elapsed().as_secs_f64());
}

/// The grazing lines of one face (apex of the fan about the vertex mean): the accept cases of `graze_accept.rs` and the families
/// of `rv_graze.rs` for ALL spokes (along the spoke, from its midpoint, tilts 1e-9 / 1e-6 / 1e-2 of both signs, bisectors off
/// 1e-6 / -1e-6 / 1e-12, the normal; lines and starts). With `probe` also the 432 lines of `graze.rs` (24 angles x 3 tilts x 6
/// offsets) and its 6 apex starts: a named reduction of the mini run, only on every tenth picked face (cost).
fn cases_mini(m: &dyn MeshRead, f: FaceIx, probe: bool) -> Vec<Case> {
    let (ap, nrm, l) = frame(m, f);
    let mut out: Vec<Case> = Vec::new();
    let mut push = |kind: String, o: V3, d: V3, start: bool| out.push(Case { kind, o, d, start, span: None });
    let u = unit(cross(nrm, [0.0, 0.0, 1.0]));
    let v = cross(nrm, u);
    let th = 0.3f64;
    let tang = unit([u[0] * th.cos() + v[0] * th.sin(), u[1] * th.cos() + v[1] * th.sin(), u[2] * th.cos() + v[2] * th.sin()]);
    push("accept A apex tilt 1e-3".into(), ap, unit(add(tang, nrm, 1e-3)), false);
    push("accept B +1e-3 off".into(), add(ap, nrm, 1e-3), tang, false);
    push("accept B' -1e-3 off".into(), add(ap, nrm, -1e-3), tang, false);
    push("accept in the mean plane".into(), ap, tang, false);
    push("accept C start at apex".into(), ap, tang, true);
    push("accept C start at apex".into(), ap, [-tang[0], -tang[1], -tang[2]], true);
    if probe {
        for k in 0..24 {
            let th = std::f64::consts::PI * k as f64 / 24.0;
            for eps in [0.0, 1e-9, 1e-3] {
                for off in [0.0, 1e-13, 1e-9, 1e-7, 1e-5, 1e-3] {
                    let d = unit(add(add([0.0; 3], u, th.cos()), v, th.sin()));
                    let d = unit(add(d, nrm, eps));
                    let side = unit(cross(d, nrm));
                    let side = if dot(side, side) > 0.5 { side } else { u };
                    let base = add(add(ap, side, off * 0.6), nrm, off * 0.8);
                    push(format!("probe tilt {eps:e} off {off:e}"), base, d, false);
                }
            }
        }
        for d in [nrm, [-nrm[0], -nrm[1], -nrm[2]], u, [-u[0], -u[1], -u[2]], v, [-v[0], -v[1], -v[2]]] {
            push("probe start at apex".into(), ap, d, true);
        }
    }
    let nl = l.len();
    let mut rv: Vec<(String, V3, V3)> = Vec::new();
    for (k, vk) in l.iter().enumerate() {
        let sp = unit(sub(*vk, ap));
        rv.push(("rv along spoke".into(), ap, sp));
        rv.push(("rv spoke from midpoint".into(), add(ap, sub(*vk, ap), 0.5), sp));
        for tilt in [1e-9, 1e-6, 1e-2] {
            rv.push((format!("rv apex tilt {tilt:e}"), ap, unit(add(sp, nrm, tilt))));
            rv.push((format!("rv apex tilt -{tilt:e}"), ap, unit(add(sp, nrm, -tilt))));
        }
        let sq = unit(sub(l[(k + 1) % nl], ap));
        let bis = unit([sp[0] + sq[0], sp[1] + sq[1], sp[2] + sq[2]]);
        for off in [1e-6, -1e-6, 1e-12] {
            rv.push((format!("rv bisector off {off:e}"), add(ap, nrm, off), bis));
        }
    }
    rv.push(("rv normal through apex (control)".into(), ap, nrm));
    for (name, o, d) in rv {
        for dd in [d, [-d[0], -d[1], -d[2]]] {
            push(format!("{name} line"), o, dd, false);
            push(format!("{name} start"), o, dd, true);
        }
    }
    out
}

const CYL: &str = "let cyl = all faces - all faces\nfor f in all faces {\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {\n    set cyl = cyl | f\n  }\n}\n";

#[test]
#[ignore]
fn w615_mini_cut() {
    let t0 = Instant::now();
    let deck: PathBuf = std::env::var("W615_DECK").map(PathBuf::from).unwrap_or_else(|_| mini());
    let nrays: usize = std::env::var("W615_RAYS").ok().and_then(|s| s.parse().ok()).unwrap_or(20_000);
    let nseq: usize = std::env::var("W615_SEQ").ok().and_then(|s| s.parse().ok()).unwrap_or(3_000);
    let nfaces: usize = std::env::var("W615_FACES").ok().and_then(|s| s.parse().ok()).unwrap_or(2_000);
    let rounds: usize = std::env::var("W615_ROUNDS").ok().and_then(|s| s.parse().ok()).unwrap_or(5);
    let mut s = imported(&deck);
    let v = script(
        &mut s,
        &format!("{SIZING}let au = mesh.auto(strategy: \"prism\")\nlet pl = mesh.plan(targets: all volumes)\nlet m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\n{CYL}for f in cyl {{\n  print \"cyl\", f\n}}\n"),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().unwrap_or_else(|_| panic!("mesh id"));
    let cyl: Vec<String> = lines(&out, "cyl").map(str::to_owned).collect();
    stamp("mesh.run", t0);
    s.call(Request::Apply { op: "mesh.preserve_volume".into(), params: serde_json::json!({"mesh": id.to_string(), "surfaces": cyl}), version: None })
        .unwrap_or_else(|e| panic!("preserve: {e} {}", e.data));
    stamp("preserve_volume", t0);
    let st = s.workspace().state();
    let m: &dyn MeshRead = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
    let (nf, nc) = (m.count(MeshEntityKind::Face), m.count(MeshEntityKind::Cell));
    let co = m.coords();
    let big = (0..m.count(MeshEntityKind::Vertex)).map(|v| co.x[v].abs().max(co.y[v].abs()).max(co.z[v].abs())).fold(0.0, f64::max);
    // The tracker calls a face planar up to 1e-9 times the bounding-box diagonal and tracks it as a flat polygon; the reference fans
    // it about the vertex mean, so a boundary on such a face differs by up to that much (named floor of the position tolerance).
    let diag = {
        let ext = |v: &[f64]| v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &x| (l.min(x), h.max(x)));
        let n = m.count(MeshEntityKind::Vertex);
        let (x, y, z) = (ext(&co.x[..n]), ext(&co.y[..n]), ext(&co.z[..n]));
        ((x.1 - x.0).powi(2) + (y.1 - y.0).powi(2) + (z.1 - z.0).powi(2)).sqrt()
    };
    let pos_floor = 1e-9 * diag;

    // ---- (a) the cut ----
    let nonplanar: Vec<usize> = (0..nf).filter(|&f| tracker_nonplanar(m, FaceIx::new(f), 1e-9)).collect();
    let ta = build(m, 1e-9);
    let ia = ta.info();
    println!(
        "W615|mini|mesh|faces {nf}|cells {nc}|faces non-planar for the tracker (own measure) {}|uncut tracker: faceted {} exact {} convex cells {} of {}|memory {} bytes",
        nonplanar.len(), ia.faceted_faces, ia.exact_faces, ia.convex_cells, ia.cells, ia.memory_bytes
    );
    stamp("uncut tracker", t0);
    let c = cut(m, Mode::NonPlanar(1e-9)).expect("cut");
    stamp("cut", t0);
    let tc = build(&c.mesh, 1e-9);
    let ic = tc.info();
    println!("W615|mini|cut|{:?}", c.stats);
    println!(
        "W615|mini|cut tracker|faces {} faceted {} exact {}|convex cells {} of {}|memory {} bytes|uncut memory {} bytes|ratio {:.3}",
        ic.faces, ic.faceted_faces, ic.exact_faces, ic.convex_cells, ic.cells, ic.memory_bytes, ia.memory_bytes, ic.memory_bytes as f64 / ia.memory_bytes as f64
    );
    stamp("cut tracker", t0);
    // conformity: one-cell faces and two-parent faces counted against what the fans must give
    let fanned: std::collections::BTreeSet<usize> = nonplanar.iter().copied().collect();
    let (mut want_one, mut want_two) = (0usize, 0usize);
    for f in 0..nf {
        let n = if fanned.contains(&f) { m.face_vertices(FaceIx::new(f)).len() } else { 1 };
        if m.face_right(FaceIx::new(f)).is_none() { want_one += n } else { want_two += n }
    }
    let (mut got_one, mut got_two_cross, mut got_two_same) = (0usize, 0usize, 0usize);
    for f in 0..c.mesh.face_count() {
        let f = FaceIx::new(f);
        match c.mesh.face_right(f) {
            None => got_one += 1,
            Some(r) if c.parent[c.mesh.face_left(f).get()] != c.parent[r.get()] => got_two_cross += 1,
            Some(_) => got_two_same += 1,
        }
    }
    println!("W615|mini|conformity|one-cell faces: want {want_one} got {got_one}|faces between two parents: want {want_two} got {got_two_cross}|faces inside a parent {got_two_same}");
    assert_eq!(ic.faceted_faces, 0, "the cut mesh must be flat for the tracker");
    assert_eq!((want_one, want_two), (got_one, got_two_cross), "non-conforming interface");
    assert_eq!(c.stats.nonpositive_pieces, 0);

    // ---- (b) generic rays ----
    let surf = Surf::new(m);
    stamp("reference surface", t0);
    let warped: Vec<u32> = nonplanar.iter().filter(|&&f| m.face_right(FaceIx::new(f)).is_some()).map(|&f| f as u32).collect();
    let brute = Surf::build(m, usize::MAX);
    let mut checked = 0;
    for k in 0..40 {
        let f = FaceIx::new(warped[k * warped.len() / 40] as usize);
        let (ap, nrm, _) = frame(m, f);
        let d = unit([0.3 + 0.01 * k as f64, 0.5, 0.8 + nrm[2] * 0.1]);
        assert_eq!(surf.crossings(ap, d, false), brute.crossings(ap, d, false), "grid vs brute, face {}", f.get());
        checked += 1;
    }
    println!("W615|mini|grid|{checked} lines: the grid walk equals the brute-force scan over all {nf} faces");
    drop(brute);
    let mut rng = SplitMix64(0x5713_0000_0000_0001);
    let mut seeds: Vec<(u32, usize, f64, f64, f64, f64)> = Vec::with_capacity(nrays);
    for _ in 0..nrays {
        let f = warped[(rng.unit() * warped.len() as f64) as usize % warped.len()];
        let (u, v) = (0.1 + 0.35 * rng.unit(), 0.1 + 0.35 * rng.unit());
        let (z, ph) = (rng.unit() * 2.0 - 1.0, rng.unit() * std::f64::consts::TAU);
        seeds.push((f, (rng.unit() * 1e6) as usize, u, v, z, ph));
    }
    struct Ray {
        o: V3,
        d: V3,
        iv: Vec<(f64, f64)>,
    }
    let rays: Vec<Option<Ray>> = seeds
        .par_iter()
        .map(|&(f, pick, u, v, z, ph)| {
            let l = loop_pts(m, FaceIx::new(f as usize));
            let tris = crate::w615cut::fan(&l);
            let tri = tris[pick % tris.len()];
            let w = 1.0 - u - v;
            let p = [0, 1, 2].map(|k| w * tri[0][k] + u * tri[1][k] + v * tri[2][k]);
            let n = cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
            let nl = dot(n, n).sqrt();
            let sn = (1.0 - z * z).max(0.0).sqrt();
            let d = [sn * ph.cos(), sn * ph.sin(), z];
            if dot(d, n).abs() / nl <= 0.3 {
                return None;
            }
            let (h, _) = surf.crossings(p, d, true);
            let h: Vec<f64> = h.into_iter().map(|x| x.0).collect();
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
    println!("W615|mini|rays|{} usable|{ambiguous} ambiguous (odd or empty reference crossings)|{total_iv} intervals", rays.len());
    stamp("rays", t0);
    let check = |name: &str, t: &MeshTracker| {
        let res: Vec<(usize, usize, usize, f64, usize)> = rays
            .par_iter()
            .map(|r| {
                let mut sc = Scratch::new();
                let (mut lost, mut over, mut steps, mut maxe, mut ints) = (0, 0, 0, 0.0f64, 0);
                for &(a, b) in &r.iv {
                    let p0 = add(r.o, r.d, a);
                    let l = trace(t, p0, r.d, &mut sc);
                    ints += 1;
                    steps += l.steps.len();
                    if l.lost {
                        lost += 1;
                        continue;
                    }
                    let err = (l.sum - (b - a)).abs();
                    maxe = maxe.max(err);
                    if err > 256.0 * (l.steps.len() as f64 + 1.0) * EPS * big {
                        over += 1;
                    }
                }
                (lost, over, steps, maxe, ints)
            })
            .collect();
        let (mut lost, mut over, mut steps, mut ints, mut maxe) = (0, 0, 0, 0, 0.0f64);
        for x in res {
            lost += x.0;
            over += x.1;
            steps += x.2;
            ints += x.4;
            maxe = maxe.max(x.3);
        }
        println!("W615|mini|generic rays|{name}|intervals {ints}|steps {steps}|lost {lost}|over bound {over}|max abs chord-sum error {maxe:.3e}");
        stamp(&format!("generic {name}"), t0);
    };
    check("uncut", &ta);
    check("cut", &tc);
    // (the cost stage runs here, before the long stages, so that it is not lost to a later failure)
    // ---- (d) cost: the generic rays, one thread, interleaved ----
    if rounds > 0 {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().expect("pool");
        let run = |t: &MeshTracker| -> (f64, usize, usize) {
            let t1 = Instant::now();
            let (mut sink, mut steps, mut ints) = (0.0, 0usize, 0usize);
            pool.install(|| {
                let mut sc = Scratch::new();
                for r in &rays {
                    for &(a, _) in &r.iv {
                        let l = trace(t, add(r.o, r.d, a), r.d, &mut sc);
                        sink += l.sum;
                        steps += l.steps.len();
                        ints += 1;
                    }
                }
            });
            std::hint::black_box(sink);
            (t1.elapsed().as_secs_f64(), steps, ints)
        };
        let _ = run(&ta);
        let _ = run(&tc);
        let (mut va, mut vb, mut sa, mut sb) = (Vec::new(), Vec::new(), 0usize, 0usize);
        let mut ints = 0usize;
        for k in 0..rounds {
            let (a, b) = if k % 2 == 0 {
                let a = run(&ta);
                (a, run(&tc))
            } else {
                let b = run(&tc);
                (run(&ta), b)
            };
            println!("W615|mini|time round {k}|uncut {:.3} s|cut {:.3} s|ratio cut/uncut {:.3}", a.0, b.0, b.0 / a.0);
            va.push(a.0);
            vb.push(b.0);
            (sa, sb, ints) = (a.1, b.1, a.2);
        }
        let med = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        let (ma, mb) = (med(&mut va), med(&mut vb));
        println!(
            "W615|mini|time median|uncut {ma:.3} s|cut {mb:.3} s|ratio {:.3}|intervals {ints}|steps uncut {sa} ({:.2} per interval)|steps cut {sb} ({:.2} per interval)|time per interval uncut {:.3} us cut {:.3} us",
            mb / ma, sa as f64 / ints as f64, sb as f64 / ints as f64, 1e6 * ma / ints as f64, 1e6 * mb / ints as f64
        );
        stamp("timing", t0);
    }
    if std::env::var("W615_STOP_AFTER_COST").is_ok() {
        return;
    }
    // sequence of parents against the sorted crossings of the uncut fan surface, first `nseq` rays
    let ident: Vec<u32> = (0..nc as u32).collect();
    let mut seq_cases: Vec<(String, Case)> = Vec::new();
    'o: for (i, r) in rays.iter().enumerate() {
        for &(a, b) in &r.iv {
            seq_cases.push((format!("ray {i}"), Case { kind: "generic".into(), o: add(r.o, r.d, a), d: r.d, start: false, span: Some((0.0, b - a)) }));
            if seq_cases.len() >= nseq {
                break 'o;
            }
        }
    }
    let (eu, ec) = (EdgeIdx::new(m), EdgeIdx::new(&c.mesh));
    let su = Setup { m, tmesh: m, t: &ta, parent: &ident, surf: &surf, pos_scale: Some(big), pos_floor, edges: &eu };
    let sc_ = Setup { m, tmesh: &c.mesh, t: &tc, parent: &c.parent, surf: &surf, pos_scale: Some(big), pos_floor, edges: &ec };
    let none = |_: &Case| None;
    run_cases("uncut", "mini generic", &su, seq_cases.clone(), &none);
    run_cases("cut", "mini generic", &sc_, seq_cases, &none);
    stamp("generic sequence", t0);

    // ---- (c) grazing lines through the apex of formerly warped faces ----
    let step = (warped.len() / nfaces.max(1)).max(1);
    let picked: Vec<u32> = warped.iter().copied().step_by(step).take(nfaces).collect();
    println!("W615|mini|grazing|faces picked {} of {} warped interior faces (stride {step})", picked.len(), warped.len());
    let mut list: Vec<(String, Case)> = Vec::new();
    for (idx, &f) in picked.iter().enumerate() {
        for cs in cases_mini(m, FaceIx::new(f as usize), idx % 10 == 0) {
            list.push((format!("face {f}"), cs));
        }
    }
    println!("W615|mini|grazing|lines {}", list.len());
    let interval = |c: &Case| -> Option<(f64, f64)> {
        let (h, _) = surf.crossings(c.o, c.d, true);
        let ts: Vec<f64> = h.iter().map(|x| x.0).collect();
        if ts.len() % 2 != 0 || ts.is_empty() {
            return None;
        }
        let (a, b) = ts.chunks(2).map(|p| (p[0], p[1])).find(|&(a, b)| a <= 0.0 && 0.0 <= b)?;
        Some(if c.start { (0.0, b) } else { (a, b) })
    };
    if std::env::var("W615_SKIP_GRAZE").is_err() {
        run_cases("uncut", "mini grazing", &su, list.clone(), &interval);
        stamp("grazing uncut", t0);
        run_cases("cut", "mini grazing", &sc_, list, &interval);
        stamp("grazing cut", t0);
    }

    // ---- (e) the g family: lines through the centre g of cut cells (the new vertex) and along the new edges ----
    let ngc: usize = std::env::var("W615_GCELLS").ok().and_then(|s| s.parse().ok()).unwrap_or(500);
    let mut gp: Vec<usize> = Vec::new();
    {
        let mut seen = std::collections::BTreeSet::new();
        for &f in &picked {
            let c = m.face_left(FaceIx::new(f as usize)).get();
            if seen.insert(c) {
                gp.push(c);
            }
        }
    }
    let gstep = (gp.len() / ngc.max(1)).max(1);
    let gp: Vec<usize> = gp.into_iter().step_by(gstep).take(ngc).collect();
    let mut rg = SplitMix64(0x0615_BEEF_0000_0001);
    let mut glist = crate::w615cut::g_cases(m, &c.mesh, &c.parent, &gp, &mut rg);
    let gfaces: Vec<usize> = picked.iter().map(|&f| f as usize).step_by(gstep).take(ngc).collect();
    glist.extend(crate::w615cut::apex_cases(m, &gfaces, &mut rg));
    println!("W615|mini|gfam|cells {} (stride {gstep}) faces {}|lines {}", gp.len(), gfaces.len(), glist.len());
    run_cases("uncut", "mini g family", &su, glist.clone(), &interval);
    stamp("g family uncut", t0);
    run_cases("cut", "mini g family", &sc_, glist, &interval);
    stamp("g family cut", t0);
    let _ = CellIx::new(0);
}
