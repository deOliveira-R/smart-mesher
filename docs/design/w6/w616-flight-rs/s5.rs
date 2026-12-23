//! W6-16 RUST stage 5: the prototype against today's tracker on the mini BEAVRS mesh, one thread, interleaved.
//! Ray sets, all chosen before any timing:
//! (F, G) the ordinary families of `w615-beavrs-graze` with its formulas and seed (`SplitMix64::unit` is in [-1, 1) and is
//! mapped to [0, 1) where a fraction is meant): F through a random point of a random non-planar interior face, G from a
//! random point of the bounding box, any direction; 20,000 seeds each.
//! (cut-task) the rays of `w615-cut/mini.rs` (b) AS THAT FILE DRAWS THEM, kept for comparison only: it uses `unit()` as if in
//! [0, 1), so half the seeds take face 0, half have z < -1 (direction (0, 0, z), not unit) and barycentrics leave the triangle.
//! (flat) rays that stay in cells whose faces are all planar, chosen by walking today's tracker (start: mean of the face
//! apexes of a flat cell, direction from a cube, not isotropic; cut at the last face before a cell that is not flat or at
//! the hull; at least 3 steps).
//! Copied into `crates/sm-mesher/tests/it/w616s5.rs` in a checkout only, with the patched `w615cut.rs`.
use std::path::PathBuf;
use std::time::Instant;

use sm_core::{EntityId, Point3, Vector3};
use sm_layer_api::MeshLayer;
use sm_mesh_api::{CellIx, FaceIx, MeshEntityKind, MeshRead};
use sm_protocol::{Endpoint, Request};
use sm_rt::{MeshTracker, MeshTrackerBuilder};
use sm_rt_api::{BoundarySpec, BuildInput, BuildOptions, ComplementPolicy, RegionRule, Scratch, StepEnd, TrackState, Tracker};
use sm_testkit::surf3::SplitMix64;

use crate::beavrs_sweep::{SIZING, lines, mini};
use crate::prism::{imported, script};
use crate::w615cut::{Surf, V3, add, cross, dot, fan, frame, loop_pts, sub, tracker_nonplanar, unit};
use crate::w616flight::{End, NONE, Proto, State, Scratch as FlScratch};

const CYL: &str = "let cyl = all faces - all faces\nfor f in all faces {\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {\n    set cyl = cyl | f\n  }\n}\n";

struct Ray {
    p0: V3,
    d: V3,
    max: f64,
    state: TrackState,
    cell: u32,
}

fn walk_today(t: &MeshTracker, r: &Ray, sc: &mut Scratch) -> (f64, u64, bool) {
    let mut st = r.state.clone();
    let (mut sum, mut steps) = (0.0, 0u64);
    for _ in 0..100_000 {
        let Ok(s) = t.step(&mut st, r.max - sum, sc) else { return (sum, steps, true) };
        sum += s.dist;
        steps += 1;
        match s.end {
            StepEnd::Lost(_) => return (sum, steps, true),
            StepEnd::CellFace { .. } => {}
            StepEnd::RegionBoundary { .. } if !st.cell.is_none() => {}
            _ => return (sum, steps, false),
        }
    }
    (sum, steps, true)
}

fn walk_flight(p: &Proto, r: &Ray, sc: &mut FlScratch) -> (f64, u64, bool) {
    let mut st = State::new(r.cell, r.p0, r.d);
    let (mut sum, mut steps) = (0.0, 0u64);
    for _ in 0..100_000 {
        match p.step(&mut st, r.max - sum, sc) {
            Err(_) => return (sum, steps, true),
            Ok((_, End::Enter)) => {}
            Ok((len, end)) => {
                sum += len;
                steps += 1;
                if end != End::Face {
                    return (sum, steps, false);
                }
            }
        }
    }
    (sum, steps, true)
}

fn ray(t: &MeshTracker, p: &Proto, p0: V3, d: V3, max: f64, sc: &mut Scratch) -> Option<Ray> {
    let state = t.init_state(Point3::new(p0[0], p0[1], p0[2]), Vector3::new(d[0], d[1], d[2]), None, sc).ok()?;
    if state.cell.is_none() {
        return None;
    }
    let c = state.cell.get();
    Some(Ray { p0, d, max, cell: if c < p.n_cells() { c as u32 } else { NONE }, state })
}

fn time_set(name: &str, t: &MeshTracker, p: &Proto, rays: &[Ray], rounds: usize) {
    let mut sc = Scratch::new();
    let mut fc = FlScratch::default();
    // counts, untimed
    let (mut st, mut sf, mut lt, mut lf, mut differ) = (0u64, 0u64, 0u64, 0u64, 0u64);
    for r in rays {
        let (a, b) = (walk_today(t, r, &mut sc), walk_flight(p, r, &mut fc));
        st += a.1;
        sf += b.1;
        lt += u64::from(a.2);
        lf += u64::from(b.2);
        differ += u64::from(!a.2 && !b.2 && (a.0 - b.0).abs() > 1e-9);
    }
    let c = fc.count;
    let n = rays.len() as f64;
    println!("W616|s5|{name}|rays {}|steps today {st} ({:.2} per ray) flight {sf} ({:.2} per ray)|lost today {lt} flight {lf}|track length differs by more than 1e-9 on {differ}", rays.len(), st as f64 / n, sf as f64 / n);
    let per = |x: u64| x as f64 / c.steps as f64;
    println!(
        "W616|s5|{name}|per flight step ({} steps): edge signs {:.2}|of them on an exact zero {:.2e}|parameters {:.2}|exact order or sign {:.3e}|exact rounding {:.3e}|parallel parameters {:.3e}|fresh {:.3e}|relocate {:.3e}|enter {:.3e}|miss {:.3e}",
        c.steps, per(c.edge), per(c.edge_zero), per(c.param), per(c.exact_cmp), per(c.exact_round), per(c.degenerate_param), per(c.fresh), per(c.relocate), per(c.enter), per(c.miss)
    );
    let mut run_t = || {
        let t0 = Instant::now();
        let mut sink = 0.0;
        for r in rays {
            sink += walk_today(t, r, &mut sc).0;
        }
        std::hint::black_box(sink);
        t0.elapsed().as_secs_f64()
    };
    let mut run_f = || {
        let t0 = Instant::now();
        let mut sink = 0.0;
        for r in rays {
            sink += walk_flight(p, r, &mut fc).0;
        }
        std::hint::black_box(sink);
        t0.elapsed().as_secs_f64()
    };
    let _ = (run_t(), run_f());
    let (mut va, mut vb) = (Vec::new(), Vec::new());
    for k in 0..rounds {
        let (a, b) = if k % 2 == 0 {
            let a = run_t();
            (a, run_f())
        } else {
            let b = run_f();
            (run_t(), b)
        };
        println!("W616|s5|{name}|round {k}|today {a:.4} s|flight {b:.4} s|ratio {:.3}", b / a);
        va.push(a);
        vb.push(b);
    }
    va.sort_by(f64::total_cmp);
    vb.sort_by(f64::total_cmp);
    let (ma, mb) = (va[va.len() / 2], vb[vb.len() / 2]);
    println!(
        "W616|s5|{name}|median|today {ma:.4} s|flight {mb:.4} s|time per ray today {:.3} us flight {:.3} us|per step today {:.1} ns flight {:.1} ns|ratio flight/today {:.3}|spread today {:.4}-{:.4} flight {:.4}-{:.4}",
        1e6 * ma / n, 1e6 * mb / n, 1e9 * ma / st as f64, 1e9 * mb / sf as f64, mb / ma, va[0], va[va.len() - 1], vb[0], vb[vb.len() - 1]
    );
}

#[test]
#[ignore]
fn w616_timing() {
    let deck: PathBuf = std::env::var("W615_DECK").map(PathBuf::from).unwrap_or_else(|_| mini());
    let rounds: usize = std::env::var("W616_ROUNDS").ok().and_then(|s| s.parse().ok()).unwrap_or(7);
    let mut s = imported(&deck);
    let v = script(&mut s, &format!("{SIZING}let au = mesh.auto(strategy: \"prism\")\nlet pl = mesh.plan(targets: all volumes)\nlet m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\n{CYL}for f in cyl {{\n  print \"cyl\", f\n}}\n"));
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().unwrap_or_else(|_| panic!("mesh id"));
    let cyl: Vec<String> = lines(&out, "cyl").map(str::to_owned).collect();
    s.call(Request::Apply { op: "mesh.preserve_volume".into(), params: serde_json::json!({"mesh": id.to_string(), "surfaces": cyl}), version: None })
        .unwrap_or_else(|e| panic!("preserve: {e} {}", e.data));
    let st = s.workspace().state();
    let m: &dyn MeshRead = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
    let (nf, nc) = (m.count(MeshEntityKind::Face), m.count(MeshEntityKind::Cell));
    let (regions, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
    let input = BuildInput::Mesh(sm_rt_api::MeshInput::new(m, &regions, &bnd, &comp));
    let mut o = BuildOptions::default();
    o.planarity_tol = 1e-9;
    let t = MeshTrackerBuilder.build_concrete(&input, &o).expect("tracker").0;
    let p = Proto::from_mesh(m);
    let flat: Vec<bool> = (0..nc).map(|c| m.cell_faces(CellIx::new(c)).iter().all(|s| p.planar[s.face().get()])).collect();
    let nonplanar: Vec<usize> = (0..nf).filter(|&f| tracker_nonplanar(m, FaceIx::new(f), 1e-9)).collect();
    println!("W616|s5|mesh|faces {nf}|cells {nc}|non-planar faces {}|flat cells {}", nonplanar.len(), flat.iter().filter(|&&x| x).count());
    let mut sc = Scratch::new();

    // generic rays: the generator and seed of w615-cut/mini.rs (b)
    let surf = Surf::new(m);
    let warped: Vec<u32> = nonplanar.iter().filter(|&&f| m.face_right(FaceIx::new(f)).is_some()).map(|&f| f as u32).collect();
    let mut rng = SplitMix64(0x5713_0000_0000_0001);
    let mut cut_task: Vec<Ray> = Vec::new();
    let (mut face0, mut steep, mut outside) = (0u32, 0u32, 0u32);
    for _ in 0..20_000 {
        let f = warped[(rng.unit() * warped.len() as f64) as usize % warped.len()];
        let (u, v) = (0.1 + 0.35 * rng.unit(), 0.1 + 0.35 * rng.unit());
        let (z, ph) = (rng.unit() * 2.0 - 1.0, rng.unit() * std::f64::consts::TAU);
        let pick = (rng.unit() * 1e6) as usize;
        let l = loop_pts(m, FaceIx::new(f as usize));
        let tris = fan(&l);
        let tri = tris[pick % tris.len()];
        face0 += u32::from(f == warped[0]);
        steep += u32::from(z <= -1.0);
        outside += u32::from(u < 0.0 || v < 0.0);
        let w = 1.0 - u - v;
        let pt = [0, 1, 2].map(|k| w * tri[0][k] + u * tri[1][k] + v * tri[2][k]);
        let n = cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
        let nl = dot(n, n).sqrt();
        let sn = (1.0 - z * z).max(0.0).sqrt();
        let d = [sn * ph.cos(), sn * ph.sin(), z];
        if dot(d, n).abs() / nl <= 0.3 {
            continue;
        }
        let (h, _) = surf.crossings(pt, d, true);
        let h: Vec<f64> = h.into_iter().map(|x| x.0).collect();
        if h.len() % 2 != 0 || h.is_empty() {
            continue;
        }
        for c in h.chunks(2).filter(|c| c[1] - c[0] > 1e-9) {
            cut_task.extend(ray(&t, &p, add(pt, d, c[0]), d, f64::INFINITY, &mut sc));
        }
    }
    println!("W616|s5|cut-task draw|of 20000 seeds: first face {face0}|z <= -1 {steep}|a barycentric below 0 {outside}");
    // the families F and G of w615-beavrs-graze (correctly drawn)
    let interior = &warped;
    let mut rng = SplitMix64(0x6150_0000_0000_0001);
    let iso = |rng: &mut SplitMix64| {
        let (z, ph) = (rng.unit(), (rng.unit() + 1.0) * std::f64::consts::PI);
        let s = (1.0 - z * z).max(0.0).sqrt();
        [s * ph.cos(), s * ph.sin(), z]
    };
    let at = |rng: &mut SplitMix64, n: usize| ((rng.unit() * 0.5 + 0.5) * n as f64) as usize % n;
    let mut seeds_f: Vec<(V3, V3)> = Vec::new();
    let mut picked = std::collections::BTreeSet::new();
    for _ in 0..20_000 {
        let f = interior[at(&mut rng, interior.len())] as usize;
        picked.insert(f);
        let l = loop_pts(m, FaceIx::new(f));
        let tris = fan(&l);
        let tri = tris[at(&mut rng, tris.len())];
        let (mut u, mut v) = ((rng.unit() + 1.0) * 0.5, (rng.unit() + 1.0) * 0.5);
        if u + v > 1.0 {
            (u, v) = (1.0 - u, 1.0 - v);
        }
        let w = 1.0 - u - v;
        seeds_f.push(([0, 1, 2].map(|k| w * tri[0][k] + u * tri[1][k] + v * tri[2][k]), iso(&mut rng)));
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for f in 0..nf {
        for p in loop_pts(m, FaceIx::new(f)) {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    let seeds_g: Vec<(V3, V3)> = (0..20_000).map(|_| ([0, 1, 2].map(|k| lo[k] + (rng.unit() * 0.5 + 0.5) * (hi[k] - lo[k])), iso(&mut rng))).collect();
    println!("W616|s5|family draw|faces in F {} of 20000 seeds|box {lo:?} {hi:?}", picked.len());
    let mut family = |name: &str, seeds: &[(V3, V3)]| {
        let (mut rays, mut skipped) = (Vec::new(), 0u32);
        for &(pt, d) in seeds {
            let (h, _) = surf.crossings(pt, d, true);
            let h: Vec<f64> = h.into_iter().map(|x| x.0).collect();
            if h.len() % 2 != 0 || h.is_empty() {
                skipped += 1;
                continue;
            }
            for c in h.chunks(2).filter(|c| c[1] - c[0] > 1e-9) {
                rays.extend(ray(&t, &p, add(pt, d, c[0]), d, f64::INFINITY, &mut sc));
            }
        }
        println!("W616|s5|family {name}|seeds {}|with odd or no crossings {skipped}|rays {}", seeds.len(), rays.len());
        rays
    };
    let fam_f = family("F", &seeds_f);
    let fam_g = family("G", &seeds_g);
    // rays that stay in flat cells
    let mut rng = SplitMix64(0x0616_F1A7_0000_0001);
    let mut flats: Vec<Ray> = Vec::new();
    let flat_cells: Vec<usize> = (0..nc).filter(|&c| flat[c]).collect();
    let mut tries = 0;
    while !flat_cells.is_empty() && flats.len() < 20_000 && tries < 400_000 {
        tries += 1;
        let c = flat_cells[(rng.next_u64() % flat_cells.len() as u64) as usize];
        let faces = m.cell_faces(CellIx::new(c));
        let mut centre = [0.0; 3];
        for s in faces.iter() {
            centre = add(centre, frame(m, s.face()).0, 1.0 / faces.len() as f64);
        }
        let d = unit([rng.unit(), rng.unit(), rng.unit()]);
        let Ok(mut st) = t.init_state(Point3::new(centre[0], centre[1], centre[2]), Vector3::new(d[0], d[1], d[2]), None, &mut sc) else { continue };
        if st.cell.is_none() || st.cell.get() != c {
            continue;
        }
        let (mut sum, mut max, mut n) = (0.0, 0.0, 0);
        for _ in 0..1000 {
            let Ok(s) = t.step(&mut st, f64::INFINITY, &mut sc) else { break };
            if !matches!(s.end, StepEnd::CellFace { .. } | StepEnd::Boundary { .. } | StepEnd::RegionBoundary { .. }) {
                break;
            }
            sum += s.dist;
            // the cell just left is flat: the ray may run to the end of this step
            max = sum;
            n += 1;
            if st.cell.is_none() || st.cell.get() >= nc || !flat[st.cell.get()] || matches!(s.end, StepEnd::Boundary { .. }) {
                break;
            }
        }
        if n >= 3 {
            // just short of the last face, so that both stop by the limit inside the last flat cell
            flats.extend(ray(&t, &p, centre, d, max * (1.0 - 1e-12), &mut sc));
        }
    }
    println!("W616|s5|sets|F {}|G {}|cut-task {}|flat {} of {tries} tries", fam_f.len(), fam_g.len(), cut_task.len(), flats.len());
    time_set("family F", &t, &p, &fam_f, rounds);
    time_set("family G", &t, &p, &fam_g, rounds);
    time_set("cut-task set (defective draw)", &t, &p, &cut_task, rounds);
    if !flats.is_empty() {
        time_set("flat cells only", &t, &p, &flats, rounds);
    }
}
