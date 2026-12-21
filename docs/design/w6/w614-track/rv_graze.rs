//! The W6-14 final reviewer's own grazing lines, kept for the next tracker task. Not part of any crate: it ran as a file of `crates/sm-rt/tests/it/`. Its log is `rv_graze.log` (macOS arm64, release).
use crate::common::*;
use crate::warped_wedges::slanted_block;
use sm_mesh_api::{FaceIx, MeshRead};
use sm_rt::MeshTrackerBuilder;
use sm_rt_api::{BoundarySpec, BuildInput, ComplementPolicy, RegionRule, Scratch, StepEnd, Tracker};
type V3 = [f64; 3];
fn pt(m: &dyn MeshRead, v: usize) -> V3 { let co = m.coords(); [co.x[v], co.y[v], co.z[v]] }
fn unit(a: V3) -> V3 { let n = dot(a, a).sqrt(); [a[0] / n, a[1] / n, a[2] / n] }
fn add(a: V3, b: V3, k: f64) -> V3 { [a[0] + k * b[0], a[1] + k * b[1], a[2] + k * b[2]] }

#[test]
fn reviewer_grazing_lines() {
    let mut total_bad = 0;
    let mut total = 0;
    for delta in [0.02, 0.05, 0.2] {
        let m = slanted_block(delta);
        let (regions, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
        let input = BuildInput::Mesh(sm_rt_api::MeshInput::new(&m, &regions, &bnd, &comp));
        let mut o = opts_fail();
        o.planarity_tol = 1e-9;
        let (t, _) = MeshTrackerBuilder.build_concrete(&input, &o).expect("build");
        let mut sc = Scratch::new();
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
                cases.push((format!("along spoke {k}, from its midpoint"), add(ap, sub(*vk, ap), 0.5), sp));
                for tilt in [1e-9, 1e-6, 1e-2] {
                    cases.push((format!("apex, spoke {k} tilt {tilt}"), ap, unit(add(sp, nrm, tilt))));
                    cases.push((format!("apex, spoke {k} tilt -{tilt}"), ap, unit(add(sp, nrm, -tilt))));
                }
                // bisector between spokes k and k+1, in the mean plane, 1e-6 off
                let sq = unit(sub(l[(k + 1) % 4], ap));
                let bis = unit([sp[0] + sq[0], sp[1] + sq[1], sp[2] + sq[2]]);
                for off in [1e-6, -1e-6, 1e-12] { cases.push((format!("bisector {k}, off {off}"), add(ap, nrm, off), bis)); }
            }
            cases.push(("normal through apex (control)".into(), ap, nrm));
            for (name, o, d) in cases {
                for dd in [d, [-d[0], -d[1], -d[2]]] {
                    // (1) full line from the hull
                    if let Some((tin, tout)) = hull.clip(o, dd) {
                        total += 1;
                        let p0 = add(o, dd, tin);
                        let tr = trace_to_end(&t, p0, dd, &mut sc);
                        let s: f64 = tr.chords.iter().map(|c| c.1).sum();
                        let zeros = tr.chords.windows(2).filter(|w| w[0].1 == 0.0 && w[1].1 == 0.0).count();
                        if tr.lost || (s - (tout - tin)).abs() > 1e-9 || zeros > 0 {
                            total_bad += 1;
                            println!("BAD d{delta} f{} {name} line: lost {} sum {s} vs {} steps {} zero-pairs {zeros}", f.get(), tr.lost, tout - tin, tr.chords.len());
                        }
                    }
                    // (2) a start on the point o itself
                    total += 1;
                    let (_, tout) = hull.clip(o, dd).expect("inside");
                    match t.init_state(p3(o), v3(dd), None, &mut sc) {
                        Err(e) => { total_bad += 1; println!("BAD d{delta} f{} {name} start: init {e:?}", f.get()); }
                        Ok(mut st) => {
                            let (mut tot, mut ok, mut n) = (0.0, false, 0);
                            for _ in 0..1000 { n += 1;
                                let Ok(r) = t.step(&mut st, f64::INFINITY, &mut sc) else { break };
                                tot += r.dist;
                                match r.end { StepEnd::CellFace { .. } => {}, StepEnd::Boundary { .. } => { ok = true; break } _ => break }
                            }
                            if !ok || (tot - tout).abs() > 1e-9 { total_bad += 1; println!("BAD d{delta} f{} {name} start: ok {ok} sum {tot} vs {tout} steps {n}", f.get()); }
                        }
                    }
                }
            }
        }
    }
    println!("REVIEWER SUMMARY: {total_bad} bad of {total}");
}
