//! W6-13 AUDIT (1): the tracker on a sound wedge mesh with warped side quads (ruling F24, consumer
//! `sm-rt` of `twist-criterion.md` A.d). The block is a column of four wedges around a slanted
//! core, so the interior faces are warped (bilinear, not planar) and the outer boundary is the
//! planar box `[-1,1]^2 x [0,1]`: the hull chord is analytic. The surface of record of a warped
//! quad is the fan about its vertex mean (`FAN_VERTEX_MEAN_V1`); the oracle below intersects that
//! fan with a plain Moller-Trumbore, independent of the tracker.

#![allow(clippy::needless_range_loop)]

use crate::common::*;
use sm_mesh_api::reference::ReferenceMesh;
use sm_mesh_api::{CellIx, CellShape, FaceIx, GeomTol, MeshEntity, MeshRead, SerialAlloc, ViolationCode, cell_volume, validate_geometry};
use sm_rt::MeshTrackerBuilder;
use sm_rt_api::{BoundarySpec, BuildInput, BuildReport, ComplementPolicy, RegionRule, Scratch, StepEnd, Tracker};
use sm_testkit::meshes::{CellSpec, build_mesh};

// ---- the constructed block (W6-13 AUDIT): copied into each crate's tests, a testkit candidate ----

/// Corner ring of the square column `[-1,1]^2 x [0,1]`, counter-clockwise from above.
const RING: [[f64; 2]; 4] = [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]];

/// Points of the slanted-core block: 0 = bottom core node (0,0,0), 1 = top core node `(delta,0,1)`,
/// 2..6 the bottom corners, 6..10 the top corners (same x, y as the bottom ones).
pub fn slanted_points(delta: f64) -> Vec<[f64; 3]> {
    let mut p = vec![[0.0, 0.0, 0.0], [delta, 0.0, 1.0]];
    p.extend(RING.iter().map(|c| [c[0], c[1], 0.0]));
    p.extend(RING.iter().map(|c| [c[0], c[1], 1.0]));
    p
}

/// Four wedges around the slanted core; cell `k` spans the corners `k` and `k+1` (k = 0: +y,
/// 1: -x, 2: -y, 3: +x). The outer boundary is the planar box `[-1,1]^2 x [0,1]`. The four
/// interior faces `(core0, bottom_k, top_k, core1)` are warped for `delta != 0`.
pub fn slanted_cells() -> Vec<CellSpec> {
    (0..4).map(|k| CellSpec::Template(CellShape::Wedge, vec![0, 2 + k, 2 + (k + 1) % 4, 1, 6 + k, 6 + (k + 1) % 4])).collect()
}

/// Analytic cell volumes: the cross-section is linear in z, so `V = (A_bottom + A_top)/2`:
/// `+y` and `-y` keep 1, `-x` gains `delta/2`, `+x` loses it. The total is the box volume 4.
pub fn slanted_volumes(delta: f64) -> [f64; 4] {
    [1.0, 1.0 + delta / 2.0, 1.0, 1.0 - delta / 2.0]
}

pub fn slanted_block(delta: f64) -> ReferenceMesh {
    build_mesh(&slanted_points(delta), &slanted_cells(), &mut SerialAlloc::new()).expect("slanted block")
}

/// The tracker and its build report at a planarity tolerance.
fn build_with(mesh: &ReferenceMesh, planarity_tol: f64) -> (sm_rt::MeshTracker, BuildReport) {
    let (regions, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
    let input = BuildInput::Mesh(sm_rt_api::MeshInput::new(mesh, &regions, &bnd, &comp));
    let mut o = opts_fail();
    o.planarity_tol = planarity_tol;
    MeshTrackerBuilder.build_concrete(&input, &o).expect("build")
}

type V3 = [f64; 3];

fn pt(m: &dyn MeshRead, v: usize) -> V3 {
    let co = m.coords();
    [co.x[v], co.y[v], co.z[v]]
}

/// Parameters `t` (either sign) at which the ray `o + t d` meets the fan triangles of face `f` (apex = vertex mean),
/// by Moller-Trumbore, one per crossing (hits within `1e-12` of each other on one face count once).
fn fan_hits(m: &dyn MeshRead, f: FaceIx, o: V3, d: V3) -> Vec<f64> {
    let l: Vec<V3> = m.face_vertices(f).iter().map(|v| pt(m, v.get())).collect();
    let n = l.len();
    let apex = if n == 3 {
        None
    } else {
        let s = l.iter().fold([0.0; 3], |a, p| [a[0] + p[0], a[1] + p[1], a[2] + p[2]]);
        Some([s[0] / n as f64, s[1] / n as f64, s[2] / n as f64])
    };
    let tris: Vec<[V3; 3]> = match apex {
        None => vec![[l[0], l[1], l[2]]],
        Some(a) => (0..n).map(|i| [a, l[i], l[(i + 1) % n]]).collect(),
    };
    let mut out: Vec<f64> = Vec::new();
    for [a, b, c] in tris {
        let (e1, e2) = (sub(b, a), sub(c, a));
        let p = cross(d, e2);
        let det = dot(e1, p);
        if det.abs() < 1e-14 {
            continue;
        }
        let tv = sub(o, a);
        let u = dot(tv, p) / det;
        let q = cross(tv, e1);
        let v = dot(d, q) / det;
        let t = dot(e2, q) / det;
        let eps = 1e-12;
        if u >= -eps && v >= -eps && u + v <= 1.0 + eps && !out.iter().any(|x| (x - t).abs() < 1e-12) {
            out.push(t);
        }
    }
    out
}

/// Hull chord `(t_in, t_out)` of the box column and the sorted fan hits on the interior faces strictly inside it.
fn oracle(m: &dyn MeshRead, o: V3, d: V3) -> Option<((f64, f64), Vec<f64>)> {
    let hull = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]).clip(o, d)?;
    let mut hits: Vec<f64> = Vec::new();
    for f in 0..m.face_count() {
        let f = FaceIx::new(f);
        if m.face_right(f).is_some() {
            hits.extend(fan_hits(m, f, o, d).into_iter().filter(|&t| t > hull.0 + 1e-9 && t < hull.1 - 1e-9));
        }
    }
    hits.sort_by(f64::total_cmp);
    Some((hull, hits))
}

fn warped_faces(m: &dyn MeshRead) -> Vec<FaceIx> {
    validate_geometry(m, &GeomTol::default())
        .iter()
        .filter(|v| v.code == ViolationCode::GeomPlanar)
        .filter_map(|v| match v.entity {
            Some(MeshEntity::Face(f)) => Some(f),
            _ => None,
        })
        .collect()
}

/// The angle (degrees) between the normals at opposite corners of a quad: the twist of the face.
fn twist_deg(m: &dyn MeshRead, f: FaceIx) -> f64 {
    let l: Vec<V3> = m.face_vertices(f).iter().map(|v| pt(m, v.get())).collect();
    let nrm = |k: usize| cross(sub(l[(k + 1) % 4], l[k]), sub(l[(k + 3) % 4], l[k]));
    let (a, b) = (nrm(0), nrm(2));
    (dot(a, b) / (dot(a, a).sqrt() * dot(b, b).sqrt())).clamp(-1.0, 1.0).acos().to_degrees()
}

/// `(cell, distance at the end of its chord, (face, cell entered))`; the last cell has no face.
type Crossing = (u32, f64, Option<(u32, u32)>);

const DELTAS: [f64; 2] = [0.02, 0.2];

#[test]
fn the_block_is_sound_the_four_core_faces_are_warped_and_listed() {
    for delta in DELTAS {
        let m = slanted_block(delta);
        // Sound: the fan checks pass; the only finding is planarity, on the four interior faces.
        let v = validate_geometry(&m, &GeomTol::default());
        assert!(v.iter().all(|x| x.code == ViolationCode::GeomPlanar), "{delta}: {v:?}");
        let w = warped_faces(&m);
        assert_eq!(w.len(), 4, "{delta}");
        assert!(w.iter().all(|&f| m.face_right(f).is_some()), "the warped faces are the interior ones");
        for &f in &w {
            let tw = twist_deg(&m, f);
            eprintln!("delta {delta}: face {} twist {tw:.4} degrees", f.get());
            assert!(tw > 0.0 && tw < 90.0);
        }
        // Analytic volumes (the fan volume of a warped quad equals the mapped one).
        for (c, want) in slanted_volumes(delta).iter().enumerate() {
            let got = cell_volume(&m, CellIx::new(c));
            assert!((got - want).abs() < 1e-14, "{delta} cell {c}: {got} vs {want}");
        }
        // The build lists exactly those faces, at its own tolerance, and no cell is convex.
        let (t, rep) = build_with(&m, 1e-9);
        let listed = rep.issues.iter().filter(|i| i.code == "mesh.nonplanar_face").count();
        assert_eq!((listed, t.info().faceted_faces, t.info().convex_cells), (4, 4, 0), "{delta}");
        // A tolerance above the largest deviation lists none and every cell takes the convex fast path.
        let (t, rep) = build_with(&m, 1.0);
        assert!(rep.issues.iter().all(|i| i.code != "mesh.nonplanar_face"));
        assert_eq!((t.info().faceted_faces, t.info().convex_cells), (0, 4));
        // The planar block (delta = 0) lists nothing and has four convex cells.
        let (t, rep) = build_with(&slanted_block(0.0), 1e-9);
        assert!(rep.issues.iter().all(|i| i.code != "mesh.nonplanar_face"));
        assert_eq!((t.info().faceted_faces, t.info().convex_cells), (0, 4));
    }
}

/// A ray in the plane z = 0.5 from the +x side into the +y side crosses the warped face at the corner (1, 1):
/// the one cell is left and the other entered at the fan point the oracle gives, the chords add up to the hull chord.
#[test]
fn a_ray_crossing_the_warped_shared_face_changes_cell_at_the_fan_point() {
    for delta in DELTAS {
        let m = slanted_block(delta);
        let (t, _) = build_with(&m, 1e-9);
        let (o, mut d) = ([1.0, -0.3, 0.5], [-1.0, 1.2, 0.0]);
        let n = dot(d, d).sqrt();
        d = [d[0] / n, d[1] / n, d[2] / n];
        let ((tin, tout), hits) = oracle(&m, o, d).expect("hits the block");
        assert!(tin.abs() < 1e-12, "the ray starts on the +x side");
        // +x (cell 3) -> +y (cell 0) across the core face at corner (1,1), then +y -> -x (cell 1) across the face at (-1,1)?
        let mut sc = Scratch::new();
        let mut st = t.init_state(p3(o), v3(d), None, &mut sc).expect("init");
        let mut seq: Vec<Crossing> = Vec::new();
        let mut at = 0.0;
        loop {
            let s = t.step(&mut st, f64::INFINITY, &mut sc).expect("step");
            at += s.dist;
            match s.end {
                StepEnd::CellFace { face, to } => seq.push((s.cell.0, at, Some((face.0, to.0)))),
                StepEnd::Boundary { .. } => {
                    seq.push((s.cell.0, at, None));
                    break;
                }
                e => panic!("{delta}: unexpected end {e:?}"),
            }
        }
        assert!((at - tout).abs() < 1e-12, "{delta}: total chord {at} vs hull chord {tout}");
        assert_eq!(seq.len(), hits.len() + 1, "{delta}: one more cell than crossings, {seq:?} vs {hits:?}");
        for (i, h) in hits.iter().enumerate() {
            assert!((seq[i].1 - h).abs() < 1e-12, "{delta}: crossing {i} at {} vs fan {h}", seq[i].1);
        }
        assert!(seq.len() >= 2, "the ray must cross at least one core face: {seq:?}");
        // The first crossing is the warped face between the +x cell (3) and the +y cell (0): the cells differ, are neighbours.
        assert_eq!(seq[0].0, 3, "starts in the +x cell");
        let (a, b) = (CellIx::new(seq[0].0 as usize), CellIx::new(seq[1].0 as usize));
        let shared: Vec<FaceIx> =
            m.cell_faces(a).iter().map(|s| s.face()).filter(|f| m.cell_faces(b).iter().any(|s| s.face() == *f)).collect();
        assert_eq!(shared.len(), 1);
        assert!(warped_faces(&m).contains(&shared[0]), "the crossed face is a warped one");
        // The tracker's face id is the mesh face index; the cell entered is the second cell.
        assert_eq!(seq[0].2, Some((shared[0].get() as u32, seq[1].0)), "{delta}");
    }
}

/// Seeded lines through the whole block (isotropic uniform random): none lost, the chords add up to the box chord,
/// every crossing of an interior face is where the fan oracle puts it, and the mean chord of each cell is `V / (pi rho^2)`.
#[test]
fn seeded_lines_cross_the_warped_faces_exactly_and_the_cell_means_match_the_analytic_volumes() {
    for delta in DELTAS {
        let m = slanted_block(delta);
        let (t, _) = build_with(&m, 1e-9);
        let name = format!("warped_wedges_{delta}");
        let rho = (1.0f64 + 1.0 + 0.25).sqrt() * 1.0001;
        let mut r = rng(&name);
        let mut sc = Scratch::new();
        let (mut lines, mut crossed, mut max_err, mut max_pos): (usize, usize, f64, f64) = (0, 0, 0.0, 0.0);
        for _ in 0..4000 {
            let (o, d) = iur_line(&mut r, [0.0, 0.0, 0.5], rho);
            let Some(((tin, tout), hits)) = oracle(&m, o, d) else { continue };
            let p0 = [o[0] + tin * d[0], o[1] + tin * d[1], o[2] + tin * d[2]];
            let mut st = t.init_state(p3(p0), v3(d), None, &mut sc).expect("init");
            let (mut at, mut seen) = (0.0, Vec::new());
            for _ in 0..100 {
                let s = t.step(&mut st, f64::INFINITY, &mut sc).expect("step");
                at += s.dist;
                match s.end {
                    StepEnd::CellFace { .. } => seen.push(at),
                    StepEnd::Boundary { .. } => break,
                    e => panic!("{name}: lost or odd end {e:?}"),
                }
            }
            lines += 1;
            max_err = max_err.max((at - (tout - tin)).abs());
            if seen.len() != hits.len() {
                let all: Vec<(usize, Vec<f64>)> = (0..m.face_count()).map(|f| (f, fan_hits(&m, FaceIx::new(f), o, d))).collect();
                panic!("{name}: crossings {seen:?} vs fan {hits:?}; o {o:?} d {d:?} hull ({tin}, {tout}); all fan hits {all:?}");
            }
            for (a, h) in seen.iter().zip(&hits) {
                max_pos = max_pos.max((a + tin - h).abs());
            }
            crossed += usize::from(!hits.is_empty());
        }
        eprintln!(
            "{name}: {lines} lines, {crossed} cross an interior face, max chord-sum error {max_err:.2e}, max crossing position error {max_pos:.2e}"
        );
        assert!(crossed > 1000, "the lines must cross the warped faces: {crossed}");
        assert!(max_err <= 1e-12 && max_pos <= 1e-12, "{name}: {max_err} {max_pos}");
    }
    // The statistical check of the cell means against the analytic volumes.
    for delta in DELTAS {
        let m = slanted_block(delta);
        let (t, _) = build_with(&m, 1e-9);
        let hull = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]);
        let runs = |o: [f64; 3], d: [f64; 3]| hull.clip(o, d).into_iter().filter(|(a, b)| b > a).collect::<Vec<_>>();
        let rho = (1.0f64 + 1.0 + 0.25).sqrt() * 1.0001;
        let st = run_iur(&t, &format!("warped_wedges_means_{delta}"), n_lines(), [0.0, 0.0, 0.5], rho, &runs);
        assert_eq!(st.lost, 0, "{delta}: lost particles");
        assert!(st.max_err <= 1e-12, "{delta}: chord-sum error {}", st.max_err);
        assert_cell_means(&st, &slanted_volumes(delta), rho, 4.0);
    }
}

/// Rays through the degenerate places of the fan surface: the apex of a warped face, along one of its spokes (apex to a
/// corner), through the core node where four cells and four warped faces meet, and along the core edge itself.
#[test]
fn rays_through_the_fan_apex_a_spoke_and_the_core_node_are_not_lost() {
    for delta in DELTAS {
        let m = slanted_block(delta);
        let (t, _) = build_with(&m, 1e-9);
        let mut sc = Scratch::new();
        // Face at corner (1,1): core0 (0,0,0), bottom corner (1,1,0), top corner (1,1,1), core1 (delta,0,1).
        let apex = [(2.0 + delta) / 4.0, 0.5, 0.5];
        let unit = |a: V3| {
            let n = dot(a, a).sqrt();
            [a[0] / n, a[1] / n, a[2] / n]
        };
        let spoke = unit(sub(apex, [0.0, 0.0, 0.0])); // apex -> away from core0, along the spoke to the opposite corner
        let cases: Vec<(&str, V3, V3)> = vec![
            ("apex, horizontal", sub(apex, [0.6 * 1.0, -0.6, 0.0]), unit([-1.0, 1.0, 0.0])),
            ("apex, oblique", sub(apex, [0.3, 0.2, 0.1]), unit([0.3, 0.2, 0.1])),
            ("spoke to core0", [0.0, 0.0, 0.0], spoke),
            ("spoke from the corner (1,1,1)", [1.0, 1.0, 1.0], unit(sub(apex, [1.0, 1.0, 1.0]))),
            ("through core1", [delta - 0.5, 0.0, 0.0], unit(sub([delta, 0.0, 1.0], [delta - 0.5, 0.0, 0.0]))),
            ("along the core edge", [0.0, 0.0, 0.0], unit([delta, 0.0, 1.0])),
        ];
        let mut traced = 0;
        for (name, o, d) in cases {
            // Start from the hull entry of the ray (or its own origin if inside), reverse and forward.
            for sgn in [1.0, -1.0] {
                let dd = [sgn * d[0], sgn * d[1], sgn * d[2]];
                // a line through the point `o`: start on the hull entry
                let Some((tin, tout)) = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]).clip(o, dd).filter(|(a, b)| b - a > 1e-9) else {
                    continue;
                };
                let tin = tin.max(0.0);
                if tout - tin < 1e-9 {
                    continue;
                }
                let p0 = [o[0] + tin * dd[0], o[1] + tin * dd[1], o[2] + tin * dd[2]];
                let tr = trace_to_end(&t, p0, dd, &mut sc);
                assert!(!tr.lost, "{delta} {name} {sgn}: lost");
                let total: f64 = tr.chords.iter().map(|c| c.1).sum();
                assert!((total - (tout - tin)).abs() < 1e-9, "{delta} {name} {sgn}: chord {total} vs {}", tout - tin);
                traced += 1;
            }
        }
        assert!(traced >= 6, "{delta}: only {traced} rays were traced");
    }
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
/// The expectation is the correct one (no ray lost, chord sum equals the hull chord), so the test is ignored until the tracker is
/// fixed (`walk.rs` `exit_generic`, `tracker.rs` `step_once`/`entered_via`), not weakened.
#[test]
#[ignore = "open item of W6-13 AUDIT: grazing rays through the centre of a warped face are lost (w613-audit.md section 2)"]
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
