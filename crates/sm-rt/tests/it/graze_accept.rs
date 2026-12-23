//! RED GATE (ruling F27 item 2). ACCEPTANCE CHECK for the tracker fix of grazing lines through the centre of a warped face
//! (w613-audit.md sections 2a and 4 item 0; moved from docs/design/w6/w613-audit/). RED today: 9 failing cases at delta 0.02.
//! Ignored in the ordinary run and run, blocking, by the CI job `tracker-grazing`. When the tracker is fixed and this passes,
//! the `ignore` and the job are removed together. Cases, bounds and assertions are not to be weakened.
use crate::common::*;
use crate::warped_wedges::slanted_block;
use sm_mesh_api::{FaceIx, MeshRead};
use sm_rt::MeshTrackerBuilder;
use sm_rt_api::{BoundarySpec, BuildInput, ComplementPolicy, RegionRule, Scratch, StepEnd, Tracker};

type V3 = [f64; 3];
const DELTAS: [f64; 2] = [0.02, 0.2];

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

/// OPEN ITEM (review of W6-13 AUDIT): lines that graze the centre of a warped face are lost by the tracker.
/// (A) through the apex with a tilt of 1e-3 off the mean plane: the line ping-pongs across one face with zero-length steps
/// (`entered_via` remembers only the face, and two fan triangles cross the same face at the same point);
/// (B) parallel to the mean plane, 1e-3 off the apex: `exit_generic` drops every crossing of the entry face (`graze` is tested
/// against the mean plane), but a warped face is re-crossed at a macroscopic distance; (C) a start at the apex along a tangent.
/// The expectation is the correct one (no ray lost, chord sum equals the hull chord) and is not to be weakened. It is the
/// ACCEPTANCE CHECK of the tracker fix (mechanism A needs the contract change, mechanism B `walk.rs` `exit_generic`); it lives
/// in the crate's test tree, ignored there and run by the CI job `tracker-grazing`, because it is red today.
#[test]
#[ignore = "red gate (F27): run by the CI job tracker-grazing, which stays red until the tracker is fixed"]
fn rays_grazing_the_centre_of_a_warped_face_are_not_lost() {
    for delta in DELTAS {
        let m = slanted_block(delta);
        let (t, _) = build_with(&m, 1e-9);
        let mut sc = Scratch::new();
        let hull = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]);
        let unit = |a: V3| {
            let n = dot(a, a).sqrt();
            [a[0] / n, a[1] / n, a[2] / n]
        };
        let mut lost = Vec::new();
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
                let tr = trace_to_end(&t, p0, d, &mut sc);
                let total: f64 = tr.chords.iter().map(|c| c.1).sum();
                if tr.lost || (total - (tout - tin)).abs() > 1e-9 {
                    lost.push(format!("delta {delta} face {} {name}: lost {} chord {total} vs {}", f.get(), tr.lost, tout - tin));
                }
            }
            // (C) a start at the apex along the tangent, both ways
            for dd in [tang, [-tang[0], -tang[1], -tang[2]]] {
                let Ok(mut st) = t.init_state(p3(ap), v3(dd), None, &mut sc) else {
                    lost.push(format!("delta {delta} face {}: init at the apex failed", f.get()));
                    continue;
                };
                let (_, tout) = hull.clip(ap, dd).expect("apex is inside the hull");
                let mut tot = 0.0;
                let mut ok = false;
                for _ in 0..1000 {
                    let Ok(r) = t.step(&mut st, f64::INFINITY, &mut sc) else { break };
                    tot += r.dist;
                    match r.end {
                        StepEnd::CellFace { .. } => {}
                        StepEnd::Boundary { .. } => {
                            ok = true;
                            break;
                        }
                        _ => break,
                    }
                }
                if !ok || (tot - tout).abs() > 1e-9 {
                    lost.push(format!("delta {delta} face {}: start at the apex along a tangent, ok {ok}, chord {tot} vs {tout}", f.get()));
                }
            }
        }
        assert!(lost.is_empty(), "{} grazing cases failed, first: {:?}", lost.len(), &lost[..lost.len().min(4)]);
    }
}
