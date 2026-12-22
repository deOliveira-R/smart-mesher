//! RED GATE, proposed (W6-16 EDGE; not yet in the crate). ACCEPTANCE CHECK for rays on an ordinary tetrahedral mesh
//! (`w616-edge.md`), two causes, both RED today: (1) a ray that STARTS near an edge, a vertex or a face: `locate` puts
//! it in a cell the line does not cross, and it is lost or its chord sum is wrong; (2) a ray IN FLIGHT along an interior
//! face or edge at 1e-9 rad or less: `exit_convex` skips the true exit face and the chord sum is wrong, or (on a mesh
//! with large coordinates) the ray is lost. Self-contained apart from the crate's
//! `tests/common`, so that a later wave can move it to `crates/sm-rt/tests/it/` as it is. The expectation (no ray lost,
//! chord sum equals the length of the line inside the mesh, within 1e-9) is the correct one and is not to be weakened.
use crate::common::*;
use sm_mesh_api::{CellIx, CellShape, MeshRead, reference::ReferenceMesh};
use sm_rt::{MeshTracker, MeshTrackerBuilder};
use sm_rt_api::{BoundarySpec, BuildInput, ComplementPolicy, RegionRule, Scratch};
use sm_testkit::meshes::{CellSpec, build_mesh};

type V3 = [f64; 3];

fn along(a: V3, b: V3, k: f64) -> V3 {
    [a[0] + k * b[0], a[1] + k * b[1], a[2] + k * b[2]]
}

fn unit(a: V3) -> V3 {
    let n = dot(a, a).sqrt();
    [a[0] / n, a[1] / n, a[2] / n]
}

fn build(m: &ReferenceMesh) -> MeshTracker {
    let (regions, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
    let input = BuildInput::Mesh(sm_rt_api::MeshInput::new(m, &regions, &bnd, &comp));
    let mut o = opts_fail();
    o.planarity_tol = 1e-9;
    MeshTrackerBuilder.build_concrete(&input, &o).expect("build").0
}

/// What is wrong with the ray from `p0` along `d`, whose length inside the mesh is `len`.
fn wrong(t: &MeshTracker, p0: V3, d: V3, len: f64, sc: &mut Scratch) -> Option<String> {
    let tr = trace_to_end(t, p0, d, sc);
    let total: f64 = tr.chords.iter().map(|c| c.1).sum();
    (tr.lost || (total - len).abs() > 1e-9).then(|| format!("p0 {p0:?} d {d:?}: lost {} chord {total} vs {len}", tr.lost))
}

/// Tetrahedra given by their corners, points shared by value.
fn tets(cells: &[[V3; 4]]) -> ReferenceMesh {
    let mut pts: Vec<V3> = Vec::new();
    let specs: Vec<CellSpec> = cells
        .iter()
        .map(|c| {
            let mut ix: Vec<usize> = c
                .iter()
                .map(|p| {
                    pts.iter().position(|q| q == p).unwrap_or_else(|| {
                        pts.push(*p);
                        pts.len() - 1
                    })
                })
                .collect();
            if dot(sub(c[1], c[0]), cross(sub(c[2], c[0]), sub(c[3], c[0]))) < 0.0 {
                ix.swap(1, 2);
            }
            CellSpec::Template(CellShape::Tet, ix)
        })
        .collect();
    build_mesh(&pts, &specs, &mut sm_mesh_api::SerialAlloc::new()).expect("tets")
}

/// The smallest reproducers (cut out of the 6x6x4 Kuhn grid). Lost: the start is put in the second tetrahedron, 9e-7
/// outside it across a face the line is parallel to; the third holds the line. Sum off: 3e-7 outside the first.
#[test]
#[ignore = "red gate (W6-16 EDGE): a start near an edge is put in a cell the line does not cross"]
fn the_smallest_near_edge_starts_are_traced() {
    let (a, b, c) = (0.6666666666666667, 0.33333333333333337, 0.33333333333333326);
    let lost = tets(&[
        [[a, 0.0, 0.5], [a, 0.0, 0.75], [1.0, 0.0, 0.75], [1.0, c, 0.75]],
        [[a, 0.0, 0.75], [1.0, 0.0, 0.75], [1.0, c, 0.75], [1.0, c, 1.0]],
        [[a, 0.0, 0.75], [a, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, c, 1.0]],
    ]);
    let off = tets(&[
        [[-b, -1.0, 0.0], [0.0, -1.0, 0.0], [0.0, -a, 0.0], [0.0, -a, 0.25]],
        [[-b, -1.0, 0.0], [0.0, -1.0, 0.0], [0.0, -1.0, 0.25], [0.0, -a, 0.25]],
    ]);
    let cases = [
        (
            "lost",
            lost,
            [0.999999557850881, 0.3333318156193601, 1.0],
            [-0.6246950475544243, -0.6246950475544241, -0.4685212856658182],
            0.5335912569249557,
        ),
        ("sum off", off, [-9.527417436786814e-7, -1.0, 3.7972681352083093e-7], [-0.0, 0.8, 0.6000000000000001], 0.4166648428614645),
    ];
    let mut sc = Scratch::new();
    let bad: Vec<String> = cases.iter().filter_map(|(n, m, p, d, len)| wrong(&build(m), *p, *d, *len, &mut sc).map(|w| format!("{n}: {w}"))).collect();
    assert!(bad.is_empty(), "{} of 2 reproducers failed: {bad:?}", bad.len());
}

/// 6x6x4 Kuhn split of `[-1,1]^2 x [0,1]` (the control of `w615-cut.md`), interior vertices jittered.
fn kuhn(jitter: f64) -> ReferenceMesh {
    let (nx, ny, nz) = (6usize, 6usize, 4usize);
    let mut r = sm_testkit::surf3::SplitMix64(0x6155_0000_0000_0615);
    let id = |i: usize, j: usize, k: usize| (k * (ny + 1) + j) * (nx + 1) + i;
    let (mut pts, mut base) = (Vec::new(), Vec::new());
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
                    if dot(sub(base[v[1]], base[v[0]]), cross(sub(base[v[2]], base[v[0]]), sub(base[v[3]], base[v[0]]))) < 0.0 {
                        v.swap(1, 2);
                    }
                    cells.push(CellSpec::Template(CellShape::Tet, v));
                }
            }
        }
    }
    build_mesh(&pts, &cells, &mut sm_mesh_api::SerialAlloc::new()).expect("kuhn mesh")
}

fn perp(d: V3, r: &mut sm_testkit::surf3::SplitMix64) -> V3 {
    let z = r.unit();
    let ph = (r.unit() + 1.0) * std::f64::consts::PI;
    let s = (1.0 - z * z).max(0.0).sqrt();
    unit(cross(d, [s * ph.cos(), s * ph.sin(), z]))
}

/// Lines through, and 1e-9 and 1e-6 beside, every interior vertex toward each neighbour (the families of the control of
/// `w615-cut.md` that fail), as full lines through the box and as starts on the point.
#[test]
#[ignore = "red gate (W6-16 EDGE): a start near an edge is put in a cell the line does not cross"]
fn rays_starting_near_edges_of_a_tet_mesh_are_not_lost() {
    let hull = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]);
    for jitter in [0.0, 0.1] {
        let m = kuhn(jitter);
        let t = build(&m);
        let pt = |v: usize| [m.coords().x[v], m.coords().y[v], m.coords().z[v]];
        let interior = |p: V3| p[0].abs() < 0.99 && p[1].abs() < 0.99 && p[2] > 0.01 && p[2] < 0.99;
        let mut star: std::collections::BTreeMap<usize, std::collections::BTreeSet<usize>> = Default::default();
        for c in 0..m.cell_count() {
            let vs: std::collections::BTreeSet<usize> =
                m.cell_faces(CellIx::new(c)).iter().flat_map(|sf| m.face_vertices(sf.face()).iter().map(|v| v.get())).collect();
            for &v in vs.iter().filter(|&&v| interior(pt(v))) {
                star.entry(v).or_default().extend(vs.iter().filter(|&&x| x != v));
            }
        }
        let mut r = sm_testkit::surf3::SplitMix64(0x0616_ACCE_0000_0000);
        let mut sc = Scratch::new();
        let (mut n, mut bad) = (0usize, Vec::new());
        for (&v, others) in &star {
            let g = pt(v);
            for &x in others {
                let d = unit(sub(pt(x), g));
                for off in [0.0, 1e-9, 1e-6] {
                    let o = along(g, perp(d, &mut r), off);
                    for dd in [d, [-d[0], -d[1], -d[2]]] {
                        let Some((tin, tout)) = hull.clip(o, dd) else { continue };
                        for (start, t0) in [(false, tin), (true, 0.0)] {
                            n += 1;
                            if let Some(w) = wrong(&t, along(o, dd, t0), dd, tout - t0, &mut sc) {
                                bad.push(format!("jitter {jitter} vertex {v} to {x} off {off:e} start {start}: {w}"));
                            }
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "jitter {jitter}: {} of {n} rays failed, first: {:?}", bad.len(), &bad[..bad.len().min(3)]);
    }
}

/// Starts 1e-6 (the default `tol.linear`) beside an interior face, the direction nearly in the face: the case a source or
/// a collision site can hit on any mesh.
#[test]
#[ignore = "red gate (W6-16 EDGE): a start near a face, moving along it, is put in the wrong cell"]
fn rays_starting_beside_a_face_and_moving_along_it_are_not_lost() {
    let hull = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]);
    for jitter in [0.0, 0.1] {
        let m = kuhn(jitter);
        let t = build(&m);
        let pt = |v: usize| [m.coords().x[v], m.coords().y[v], m.coords().z[v]];
        let faces: Vec<[V3; 3]> = (0..m.face_count())
            .map(sm_mesh_api::FaceIx::new)
            .filter(|&f| m.face_right(f).is_some())
            .map(|f| {
                let l = m.face_vertices(f);
                [pt(l[0].get()), pt(l[1].get()), pt(l[2].get())]
            })
            .collect();
        let mut r = sm_testkit::surf3::SplitMix64(0x0616_FACE_0000_0000);
        let mut sc = Scratch::new();
        let n = 4000usize;
        let mut bad = Vec::new();
        for i in 0..n {
            let f = faces[(i * 7919) % faces.len()];
            let (mut a, mut b) = (0.5 * (r.unit() + 1.0), 0.5 * (r.unit() + 1.0));
            if a + b > 1.0 {
                (a, b) = (1.0 - a, 1.0 - b);
            }
            let q = along(along(f[0], sub(f[1], f[0]), a), sub(f[2], f[0]), b);
            let nrm = unit(cross(sub(f[1], f[0]), sub(f[2], f[0])));
            let side = if i % 2 == 0 { 1e-6 } else { -1e-6 };
            let tilt = if (i / 2) % 2 == 0 { 1e-6 } else { 0.0 };
            let d = unit(along(perp(nrm, &mut r), nrm, if (i / 4) % 2 == 0 { tilt } else { -tilt }));
            let p = along(q, nrm, side);
            let Some((_, tout)) = hull.clip(p, d) else { continue };
            if let Some(w) = wrong(&t, p, d, tout, &mut sc) {
                bad.push(w);
            }
        }
        assert!(bad.is_empty(), "jitter {jitter}: {} of {n} rays failed, first: {:?}", bad.len(), &bad[..bad.len().min(3)]);
    }
}

/// One line of the second cause on the whole jittered grid: it starts 6.9e-3 from every face plane of its cell, and in
/// flight the true exit face (`n.d` = 1.0e-9, slack 2e-12) is skipped as grazing. The chord sum is 1.5e-9 too long.
#[test]
#[ignore = "red gate (W6-16 EDGE): the walk skips the true exit face of a line running along it"]
fn a_ray_in_flight_along_a_face_is_traced() {
    let hull = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]);
    let p0 = [-0.788357121186773, 0.8880806993638567, 0.7391380841330045];
    let d = [0.9516179671682519, 0.3058466521646662, 0.02968282200582976];
    let (_, len) = hull.clip(p0, d).expect("in the box");
    let w = wrong(&build(&kuhn(0.1)), p0, d, len, &mut Scratch::new());
    assert!(w.is_none(), "{w:?}");
}

/// Lines through a point of an interior face, 1e-10 and 1e-9 rad out of it, started 15 to 30 units before the point
/// (the mesh is the jittered grid times 100, where the excess exceeds the absolute bound on many lines). Only starts
/// at least 1e-5 from every face plane are traced, so that no failure is one of the START class.
#[test]
#[ignore = "red gate (W6-16 EDGE): the walk skips the true exit face of a line running along it"]
fn rays_running_along_an_interior_face_are_traced() {
    let s = 100.0;
    let hull = Convex::boxed([-s, -s, 0.0], [s, s, s]);
    let unit_mesh = kuhn(0.1);
    let m = scaled(&unit_mesh, s);
    let t = build(&m);
    let pt = |v: usize| [m.coords().x[v], m.coords().y[v], m.coords().z[v]];
    let faces: Vec<[V3; 3]> = (0..m.face_count())
        .map(sm_mesh_api::FaceIx::new)
        .filter(|&f| m.face_right(f).is_some())
        .map(|f| {
            let l = m.face_vertices(f);
            [pt(l[0].get()), pt(l[1].get()), pt(l[2].get())]
        })
        .collect();
    // (outward unit normal, offset) of the four faces of every cell
    let planes: Vec<[(V3, f64); 4]> = (0..m.cell_count())
        .map(|c| {
            let fs = m.cell_faces(CellIx::new(c));
            let vs: std::collections::BTreeSet<usize> = fs.iter().flat_map(|sf| m.face_vertices(sf.face()).iter().map(|v| v.get())).collect();
            std::array::from_fn(|i| {
                let l = m.face_vertices(fs[i].face());
                let a = pt(l[0].get());
                let mut n = unit(cross(sub(pt(l[1].get()), a), sub(pt(l[2].get()), a)));
                let opposite = vs.iter().copied().find(|v| l.iter().all(|x| x.get() != *v)).expect("fourth corner");
                if dot(n, sub(pt(opposite), a)) > 0.0 {
                    n = [-n[0], -n[1], -n[2]];
                }
                (n, dot(n, a))
            })
        })
        .collect();
    let clear = |p: V3| {
        planes.iter().all(|c| {
            let slack = c.map(|(n, o)| o - dot(n, p));
            slack.iter().any(|&x| x < -1e-5) || slack.iter().all(|&x| x > 1e-5)
        })
    };
    let mut r = sm_testkit::surf3::SplitMix64(0x0616_A106_0000_0000);
    let mut sc = Scratch::new();
    let (mut n, mut bad) = (0usize, Vec::new());
    for i in 0..4000usize {
        let f = faces[(i * 7919) % faces.len()];
        let (mut a, mut b) = (0.5 * (r.unit() + 1.0), 0.5 * (r.unit() + 1.0));
        if a + b > 1.0 {
            (a, b) = (1.0 - a, 1.0 - b);
        }
        let q = along(along(f[0], sub(f[1], f[0]), a), sub(f[2], f[0]), b);
        let nrm = unit(cross(sub(f[1], f[0]), sub(f[2], f[0])));
        let d = unit(along(perp(nrm, &mut r), nrm, if i % 2 == 0 { 1e-9 } else { 1e-10 }));
        let p0 = along(q, d, -s * (0.15 + 0.15 * 0.5 * (r.unit() + 1.0)));
        if !(p0[0].abs() < s && p0[1].abs() < s && p0[2] > 0.0 && p0[2] < s && clear(p0)) {
            continue;
        }
        let Some((_, len)) = hull.clip(p0, d) else { continue };
        n += 1;
        if let Some(w) = wrong(&t, p0, d, len, &mut sc) {
            bad.push(w);
        }
    }
    assert!(bad.is_empty(), "{} of {n} rays failed, first: {:?}", bad.len(), &bad[..bad.len().min(3)]);
}

/// The same tetrahedra with the coordinates times `s`.
fn scaled(m: &ReferenceMesh, s: f64) -> ReferenceMesh {
    let pts: Vec<V3> = (0..m.vertex_count()).map(|v| [m.coords().x[v] * s, m.coords().y[v] * s, m.coords().z[v] * s]).collect();
    let cells: Vec<[V3; 4]> = (0..m.cell_count())
        .map(|c| {
            let vs: std::collections::BTreeSet<usize> =
                m.cell_faces(CellIx::new(c)).iter().flat_map(|sf| m.face_vertices(sf.face()).iter().map(|v| v.get())).collect();
            let mut k = vs.into_iter().map(|v| pts[v]);
            std::array::from_fn(|_| k.next().expect("four corners"))
        })
        .collect();
    tets(&cells)
}

/// The same cause losing a ray: the jittered grid with coordinates times 1e4 (the excess passes the absolute `tol`, the
/// walk goes on in the wrong tetrahedron until it is refused as `Outside`). The start is at least 2 units from every
/// face plane of its cell. Today: lost, 7991 short (recovery off).
#[test]
#[ignore = "red gate (W6-16 EDGE): the walk skips the true exit face and the ray is lost"]
fn a_ray_in_flight_is_not_lost_on_a_large_mesh() {
    let s = 1e4;
    let hull = Convex::boxed([-s, -s, 0.0], [s, s, s]);
    let p0 = [4599.879505542813, -1297.141239655772, 3068.070114605476];
    let d = [-0.9813827989654231, -0.12910169758020984, -0.1421989928821578];
    let (_, len) = hull.clip(p0, d).expect("in the box");
    let w = wrong(&build(&scaled(&kuhn(0.1), s)), p0, d, len, &mut Scratch::new());
    assert!(w.is_none(), "{w:?}");
}

/// Lines through a point of an interior edge (every edge no boundary face holds), 1e-10 and 1e-9 rad out of the edge,
/// started 15 to 30 units before the point on the jittered grid times 100, at least 1e-5 from every face plane.
#[test]
#[ignore = "red gate (W6-16 EDGE): the walk skips the true exit face of a line running along an edge"]
fn rays_running_along_an_interior_edge_are_traced() {
    let s = 100.0;
    let hull = Convex::boxed([-s, -s, 0.0], [s, s, s]);
    let m = scaled(&kuhn(0.1), s);
    let t = build(&m);
    let pt = |v: usize| [m.coords().x[v], m.coords().y[v], m.coords().z[v]];
    let (mut all, mut outer) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
    for f in (0..m.face_count()).map(sm_mesh_api::FaceIx::new) {
        let l = m.face_vertices(f);
        for k in 0..3 {
            let (a, b) = (l[k].get(), l[(k + 1) % 3].get());
            all.insert((a.min(b), a.max(b)));
            if m.face_right(f).is_none() {
                outer.insert((a.min(b), a.max(b)));
            }
        }
    }
    let edges: Vec<[V3; 2]> = all.difference(&outer).map(|&(a, b)| [pt(a), pt(b)]).collect();
    let planes: Vec<[(V3, f64); 4]> = (0..m.cell_count())
        .map(|c| {
            let fs = m.cell_faces(CellIx::new(c));
            let vs: std::collections::BTreeSet<usize> = fs.iter().flat_map(|sf| m.face_vertices(sf.face()).iter().map(|v| v.get())).collect();
            std::array::from_fn(|i| {
                let l = m.face_vertices(fs[i].face());
                let a = pt(l[0].get());
                let mut n = unit(cross(sub(pt(l[1].get()), a), sub(pt(l[2].get()), a)));
                let opposite = vs.iter().copied().find(|v| l.iter().all(|x| x.get() != *v)).expect("fourth corner");
                if dot(n, sub(pt(opposite), a)) > 0.0 {
                    n = [-n[0], -n[1], -n[2]];
                }
                (n, dot(n, a))
            })
        })
        .collect();
    let clear = |p: V3| {
        planes.iter().all(|c| {
            let slack = c.map(|(n, o)| o - dot(n, p));
            slack.iter().any(|&x| x < -1e-5) || slack.iter().all(|&x| x > 1e-5)
        })
    };
    let mut r = sm_testkit::surf3::SplitMix64(0x0616_A1ED_0000_0000);
    let mut sc = Scratch::new();
    let (mut n, mut bad) = (0usize, Vec::new());
    for i in 0..4000usize {
        let e = edges[(i * 7919) % edges.len()];
        let q = along(e[0], sub(e[1], e[0]), 0.1 + 0.8 * 0.5 * (r.unit() + 1.0));
        let a = unit(sub(e[1], e[0]));
        let a = if i % 4 < 2 { a } else { [-a[0], -a[1], -a[2]] };
        let d = unit(along(a, perp(a, &mut r), if i % 2 == 0 { 1e-9 } else { 1e-10 }));
        let p0 = along(q, d, -s * (0.15 + 0.15 * 0.5 * (r.unit() + 1.0)));
        if !(p0[0].abs() < s && p0[1].abs() < s && p0[2] > 0.0 && p0[2] < s && clear(p0)) {
            continue;
        }
        let Some((_, len)) = hull.clip(p0, d) else { continue };
        n += 1;
        if let Some(w) = wrong(&t, p0, d, len, &mut sc) {
            bad.push(w);
        }
    }
    assert!(bad.is_empty(), "{} of {n} rays failed, first: {:?}", bad.len(), &bad[..bad.len().min(3)]);
}
