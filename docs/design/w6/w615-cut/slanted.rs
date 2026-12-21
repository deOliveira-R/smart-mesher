//! W6-15 PROTOB (1): the slanted block of the audit, cut for tracking, through the real tracker (not changed). Copied into
//! `crates/sm-rt/tests/it/w615slanted.rs` IN THE CLOUD CHECKOUT ONLY by `run-slanted.sh`, with `w615cut.rs` (cut.rs) and the
//! two `mod` lines in main.rs. Prints rows `W615|...`; the measurement tests do not assert on the counts of lost lines (a result
//! is a result); they assert only that the cut itself is sound (volumes, conformity, tracker sees only flat faces).
use crate::common::*;
use crate::w615cut::{EdgeIdx, Case, Mode, Setup, Surf, Tally, V3, add, cut, frame, loop_pts, run_cases, unit};
use crate::warped_wedges::slanted_block;
use sm_mesh_api::reference::ReferenceMesh;
use sm_mesh_api::{FaceIx, MeshRead};
use sm_rt::{MeshTracker, MeshTrackerBuilder};
use sm_rt_api::{BoundarySpec, BuildInput, ComplementPolicy, RegionRule, Scratch, Tracker};

fn build(m: &dyn MeshRead, planarity_tol: f64) -> MeshTracker {
    let (regions, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
    let input = BuildInput::Mesh(sm_rt_api::MeshInput::new(m, &regions, &bnd, &comp));
    let mut o = opts_fail();
    o.planarity_tol = planarity_tol;
    MeshTrackerBuilder.build_concrete(&input, &o).expect("build").0
}

fn cases(m: &dyn MeshRead, f: FaceIx) -> Vec<Case> {
    let (ap, nrm, l) = frame(m, f);
    let mut out: Vec<Case> = Vec::new();
    let mut push = |kind: String, o: V3, d: V3, start: bool| out.push(Case { kind, o, d, start, span: None });
    // ---- graze_accept.rs (A, B, B', in the mean plane, C starts) ----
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
    // ---- graze.rs (probe): 24 angles x 3 tilts x 6 offsets ----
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
    // ---- rv_graze.rs: spokes, tilts, bisectors, starts ----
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

fn run_mode(name: &str, delta: f64, m: &ReferenceMesh, tmesh: &ReferenceMesh, t: &MeshTracker, parent: &[u32], surf: &Surf) -> Tally {
    let mut list: Vec<(String, Case)> = Vec::new();
    for f in (0..m.face_count()).map(FaceIx::new).filter(|&f| m.face_right(f).is_some()) {
        for c in cases(m, f) {
            list.push((format!("face {}", f.get()), c));
        }
    }
    run_cases_hull(name, &format!("delta {delta}"), m, tmesh, t, parent, surf, list)
}

fn run_cases_hull(name: &str, label: &str, m: &ReferenceMesh, tmesh: &ReferenceMesh, t: &MeshTracker, parent: &[u32], surf: &Surf, list: Vec<(String, Case)>) -> Tally {
    let hull = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]);
    let setup = Setup { m, tmesh, t, parent, surf, pos_scale: None, pos_floor: 0.0, edges: &EdgeIdx::new(tmesh) };
    run_cases(name, label, &setup, list, &|c: &Case| {
        let (tin, tout) = hull.clip(c.o, c.d)?;
        Some(if c.start { (0.0, tout) } else { (tin, tout) })
    })
}

/// The cut itself: sound, conforming, the tracker sees flat faces only; and the volumes.
#[test]
fn w615_the_cut_of_the_slanted_block_is_sound() {
    for delta in [0.0, 0.02, 0.05, 0.2] {
        let m = slanted_block(delta);
        for (name, mode) in [("cut", Mode::NonPlanar(1e-9)), ("all", Mode::All)] {
            let c = cut(&m, mode).expect("cut");
            let t = build(&c.mesh, 1e-9);
            let tu0 = build(&m, 1e-9);
            let (ti, tu) = (t.info(), tu0.info());
            println!(
                "W615|cut|delta {delta}|{name}|{:?}|tracker cut: faces {} faceted {} cells {} convex {}|uncut tracker: faces {} faceted {} cells {} convex {}",
                c.stats, ti.faces, ti.faceted_faces, ti.cells, ti.convex_cells, tu.faces, tu.faceted_faces, tu.cells, tu.convex_cells
            );
            assert_eq!(ti.faceted_faces, 0, "{delta} {name}: the cut mesh must be flat for the tracker");
            assert_eq!(c.stats.nonpositive_pieces, 0);
            assert!(c.stats.max_rel_volume_error < 1e-13, "{delta} {name}: {}", c.stats.max_rel_volume_error);
            // conformity: a face of the cut mesh has one cell (a model boundary) or two; every interior original face is a
            // set of triangles with two cells, both of the two parents
            let mut shared_between_parents = 0usize;
            for f in 0..c.mesh.face_count() {
                let f = FaceIx::new(f);
                if let Some(r) = c.mesh.face_right(f) {
                    if c.parent[c.mesh.face_left(f).get()] != c.parent[r.get()] {
                        shared_between_parents += 1;
                    }
                }
            }
            println!("W615|cut|delta {delta}|{name}|faces shared by two different parents {shared_between_parents}|total cut faces {}", c.mesh.face_count());
        }
    }
}

#[test]
fn w615_slanted_lines() {
    for delta in [0.0, 0.02, 0.05, 0.2] {
        let m = slanted_block(delta);
        let surf = Surf::new(&m);
        let ident: Vec<u32> = (0..m.cell_count() as u32).collect();
        let tu = build(&m, 1e-9);
        run_mode("uncut", delta, &m, &m, &tu, &ident, &surf);
        for (name, mode) in [("cut", Mode::NonPlanar(1e-9)), ("all", Mode::All)] {
            let c = cut(&m, mode).expect("cut");
            let t = build(&c.mesh, 1e-9);
            run_mode(name, delta, &m, &c.mesh, &t, &c.parent, &surf);
        }
    }
}



// ---- the control: an ordinary tetrahedral mesh (Kuhn split of a jittered grid), the same lines along its own edges ----

pub fn kuhn_mesh(nx: usize, ny: usize, nz: usize, jitter: f64) -> sm_mesh_api::reference::ReferenceMesh {
    use sm_mesh_api::CellShape;
    use sm_testkit::meshes::{CellSpec, build_mesh};
    let mut r = sm_testkit::surf3::SplitMix64(0x6155_0000_0000_0615);
    let id = |i: usize, j: usize, k: usize| (k * (ny + 1) + j) * (nx + 1) + i;
    let mut pts = Vec::new();
    let mut base = Vec::new();
    for k in 0..=nz {
        for j in 0..=ny {
            for i in 0..=nx {
                let mut p = [-1.0 + 2.0 * i as f64 / nx as f64, -1.0 + 2.0 * j as f64 / ny as f64, k as f64 / nz as f64];
                base.push(p);
                if i > 0 && i < nx && j > 0 && j < ny && k > 0 && k < nz {
                    for c in 0..3 {
                        p[c] += jitter * (2.0 * r.unit() - 1.0) * 2.0 / [nx, ny, nz][c] as f64 * 0.5;
                    }
                }
                pts.push(p);
            }
        }
    }
    let mut cells = Vec::new();
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                for perm in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
                    let mut c = [i, j, k];
                    let mut v = vec![id(c[0], c[1], c[2])];
                    for &a in &perm {
                        c[a] += 1;
                        v.push(id(c[0], c[1], c[2]));
                    }
                    // the orientation of the unjittered grid (all tets of a Kuhn split are consistent with it)
                    let (p0, p1, p2, p3) = (base[v[0]], base[v[1]], base[v[2]], base[v[3]]);
                    let det = dot(sub(p1, p0), cross(sub(p2, p0), sub(p3, p0)));
                    if det < 0.0 {
                        v.swap(1, 2);
                    }
                    cells.push(CellSpec::Template(CellShape::Tet, v));
                }
            }
        }
    }
    build_mesh(&pts, &cells, &mut sm_mesh_api::SerialAlloc::new()).expect("kuhn mesh")
}

/// The same line families as `rv_graze.rs` (along an edge through a vertex, tilts off the plane of a face of the edge, the
/// bisector), for every edge of the control mesh at every interior vertex.
#[test]
fn w615_control_ordinary_tets() {
    for jitter in [0.0, 0.1] {
        let m = kuhn_mesh(6, 6, 4, jitter);
        let surf = Surf::new(&m);
        let ident: Vec<u32> = (0..m.cell_count() as u32).collect();
        let t = build(&m, 1e-9);
        let interior = |p: V3| p[0] > -0.99 && p[0] < 0.99 && p[1] > -0.99 && p[1] < 0.99 && p[2] > 0.01 && p[2] < 0.99;
        let mut list: Vec<(String, Case)> = Vec::new();
        let mut seen: std::collections::BTreeSet<(usize, usize)> = std::collections::BTreeSet::new();
        for f in 0..m.face_count() {
            let l = m.face_vertices(FaceIx::new(f));
            let pts = loop_pts(&m, FaceIx::new(f));
            let n = unit(cross(sub(pts[1], pts[0]), sub(pts[2], pts[0])));
            for i in 0..3 {
                for (a, b) in [(i, (i + 1) % 3), (i, (i + 2) % 3)] {
                    let (va, vb) = (l[a].get(), l[b].get());
                    if !interior(pts[a]) || !seen.insert((va, vb)) {
                        continue;
                    }
                    let (v, w) = (pts[a], pts[b]);
                    let sp = unit(sub(w, v));
                    let mut rv: Vec<(String, V3, V3)> = vec![("rv along spoke".into(), v, sp)];
                    for tilt in [1e-9, 1e-6, 1e-2] {
                        rv.push((format!("rv apex tilt {tilt:e}"), v, unit(add(sp, n, tilt))));
                        rv.push((format!("rv apex tilt -{tilt:e}"), v, unit(add(sp, n, -tilt))));
                    }
                    // the bisector family: in the plane of the face, aimed at the middle of its edge `v w`, `off` off the plane
                    // (the line passes `off` from that edge); once per directed edge, from the centroid of the face
                    let cen = [(pts[0][0] + pts[1][0] + pts[2][0]) / 3.0, (pts[0][1] + pts[1][1] + pts[2][1]) / 3.0, (pts[0][2] + pts[1][2] + pts[2][2]) / 3.0];
                    let mid = [(v[0] + w[0]) / 2.0, (v[1] + w[1]) / 2.0, (v[2] + w[2]) / 2.0];
                    for off in [1e-6, -1e-6, 1e-12] {
                        rv.push((format!("rv bisector off {off:e}"), add(cen, n, off), unit(sub(mid, cen))));
                    }
                    for (name, o, d) in rv {
                        for dd in [d, [-d[0], -d[1], -d[2]]] {
                            list.push((format!("edge {va}-{vb}"), Case { kind: format!("{name} line"), o, d: dd, start: false, span: None }));
                            list.push((format!("edge {va}-{vb}"), Case { kind: format!("{name} start"), o, d: dd, start: true, span: None }));
                        }
                    }
                }
            }
        }
        println!("W615|control|jitter {jitter}|tets {} faces {} interior directed edges {}", m.cell_count(), m.face_count(), seen.len());
        run_cases_hull("tets", &format!("control jitter {jitter}"), &m, &m, &t, &ident, &surf, list);
    }
}

/// The anatomy of the lines the cut mesh loses: the last face crossed, the cosine of the angle between the line and that face's
/// plane, and the distance of the position to the nearest edge of the traced mesh. Rows `W615|lost|...`.
#[test]
fn w615_lost_anatomy() {
    use crate::w615cut::{min_edge_dist, trace};
    use sm_rt_api::{StepEnd, Tracker};
    for delta in [0.02, 0.2] {
        let m = slanted_block(delta);
        let c = cut(&m, Mode::NonPlanar(1e-9)).expect("cut");
        let t = build(&c.mesh, 1e-9);
        let hull = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]);
        let mut sc = Scratch::new();
        for f in (0..m.face_count()).map(FaceIx::new).filter(|&f| m.face_right(f).is_some()) {
            for cs in cases(&m, f) {
                let Some((tin, _)) = hull.clip(cs.o, cs.d) else { continue };
                let tin = if cs.start { 0.0 } else { tin };
                let p0 = add(cs.o, cs.d, tin);
                if !trace(&t, p0, cs.d, &mut sc).lost {
                    continue;
                }
                let mut st = t.init_state(sm_core::Point3::new(p0[0], p0[1], p0[2]), sm_core::Vector3::new(cs.d[0], cs.d[1], cs.d[2]), None, &mut sc).expect("init");
                let (mut last_face, mut last_pos, mut steps, mut cause) = (None, p0, 0usize, String::new());
                for _ in 0..100_000 {
                    let Ok(r) = t.step(&mut st, f64::INFINITY, &mut sc) else { break };
                    steps += 1;
                    match r.end {
                        StepEnd::CellFace { face, .. } => {
                            last_face = Some(face.0);
                            last_pos = [st.pos.x, st.pos.y, st.pos.z];
                        }
                        StepEnd::Lost(info) => {
                            cause = format!("{:?}", info.cause);
                            break;
                        }
                        _ => break,
                    }
                }
                let cosang = last_face.map(|fc| {
                    let l = loop_pts(&c.mesh, FaceIx::new(fc as usize));
                    let n = unit(crate::common::cross(crate::common::sub(l[1], l[0]), crate::common::sub(l[2], l[0])));
                    crate::common::dot(n, cs.d).abs()
                });
                let edge = min_edge_dist(&c.mesh, last_pos, last_pos);
                println!(
                    "W615|lost|delta {delta}|face {}|{}|steps {steps}|cause {cause}|last face {:?}|cos(line, face plane normal) {:?}|distance of the last crossing to the nearest edge {edge:.2e}",
                    f.get(), cs.kind, last_face, cosang
                );
            }
        }
    }
}

/// The grid walk of `Surf` gives the same crossings as the brute-force scan (random lines, lines along edges, lines in planes).
#[test]
fn w615_grid_matches_brute() {
    let m = kuhn_mesh(6, 6, 4, 0.1);
    let (brute, grid) = (Surf::build(&m, usize::MAX), Surf::build(&m, 0));
    let mut r = rng("w615_grid");
    let mut n = 0;
    for _ in 0..3000 {
        let (o, d) = iur_line(&mut r, [0.0, 0.0, 0.5], 1.5);
        for bo in [false, true] {
            assert_eq!(brute.crossings(o, d, bo), grid.crossings(o, d, bo), "line {o:?} {d:?} boundary_only {bo}");
            n += 1;
        }
    }
    // lines through vertices along coordinate axes and diagonals
    for k in 0..200 {
        let o = [-1.0 + 0.01 * k as f64, -1.0 + (k % 7) as f64 / 3.0, 0.25];
        for d in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], unit([1.0, 1.0, 0.0]), unit([1.0, 1.0, 1.0])] {
            assert_eq!(brute.crossings(o, d, false), grid.crossings(o, d, false), "line {o:?} {d:?}");
            n += 1;
        }
    }
    println!("W615|grid|{n} lines: grid walk equals the brute-force scan");
}

/// `EdgeIdx` gives the brute-force distance to the nearest edge (where it is below `EDGE_CAP`, else infinity).
#[test]
fn w615_edge_index_matches_brute() {
    use crate::w615cut::{EDGE_CAP, min_edge_dist};
    let m = kuhn_mesh(6, 6, 4, 0.1);
    let idx = EdgeIdx::build(&m, 0);
    let mut r = rng("w615_edges");
    let mut n = 0;
    for _ in 0..2000 {
        let (o, d) = iur_line(&mut r, [0.0, 0.0, 0.5], 1.0);
        let b = add(o, d, 0.3);
        let (x, y) = (min_edge_dist(&m, o, b), idx.min_dist(&m, o, b));
        assert!(if x <= EDGE_CAP { x == y } else { y.is_infinite() }, "{x} vs {y}");
        n += 1;
    }
    println!("W615|edges|{n} segments: EdgeIdx equals the brute-force distance below {EDGE_CAP:e}");
}
