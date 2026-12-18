//! W6-10 SLITS: carried slits (face-sets design sections 2 and 5.2, step 6).
//!
//! A frame strip (a square ring) cut open by a bridge edge, a slit, at one place on one cap and at
//! another place on the other cap; a square inner face fills the hole. Both caps have the vertices
//! of both slits (the outer sides and the inner square are split at both places), so the slits are
//! the only edges that one cap has and the other lacks. The upper cap is a small distance `EPS`
//! away from the lower one (the caps are *near*, merged by a morph). Three planes `z = 0, 1, 2`
//! hold the slits at A, B, A: the root of the class carries a member's slit, and the two A slits
//! reach each other only through the member that carries A.
//!
//! The lower cap is the sweep source of each volume. Lateral walls are hexagons with a joint on
//! the bottom and one on the top edge where the outer sides are split, as in `near_caps`.

use crate::common::{mesh_with, plan_only, registry};
use sm_core::{EntityId, Point3, Vector3};
use sm_geom_api::{CurveDef, Frame, Interval, Line, Plane, SurfaceDef};
use sm_mesh_api::{CellIx, FaceIx, MeshEntityKind, MeshRead, cell_volume, validate};
use sm_model_api::Model;
use sm_scheme_api::{
    CopyFit, Firm, Firmness, IntervalRequest, MeshIntent, Plan, SchemeChoice, ScopedThreads, Sequential, Target, geom::vertex_point,
};
use sm_topo_api::fixtures::with_op;
use sm_topo_api::{
    CellComplex, CoedgeSpec, CurveCarrier, FaceUseSpec, OpId, Sense, ShellKind, ShellSpec, Side, SurfaceCarrier, TopologyEdit,
    TopologyViewExt,
};
use std::collections::{BTreeMap, BTreeSet};

const LAYERS: u32 = 3;
const EPS: f64 = 0.01;

type Key = (i32, i32, i32);

/// Which slit a plane's frame strip has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Slit {
    /// On the outer side `y = 0` to the inner square: `(1, 0)` to `(1, 0.5)`.
    A,
    /// On the outer side `x = 2`: `(2, 1)` to `(1.5, 1)`.
    B,
}

struct Strips {
    topo: CellComplex,
    volumes: Vec<EntityId>,
    /// Per plane: the frame strip and the inner face.
    frames: Vec<(EntityId, EntityId)>,
    /// Per plane: its slit edge.
    slits: Vec<EntityId>,
    /// Every edge with its wanted interval count.
    counts: Vec<(EntityId, u32)>,
}

fn newell(p: &[Point3]) -> Vector3 {
    let mut n = Vector3::default();
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        n = n + Vector3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y));
    }
    n
}

fn key(x: f64, y: f64, z: f64) -> Key {
    ((x * 1e6).round() as i32, (y * 1e6).round() as i32, (z * 1e6).round() as i32)
}

/// Plane `k` is shifted by `off(k)`: the odd planes are `eps` away from the even ones.
fn off(k: usize, eps: f64) -> f64 {
    if k % 2 == 1 { eps } else { 0.0 }
}

/// The ring points of plane `k` (outer, counter-clockwise: corner, joint A, corner, joint B, corner, corner;
/// inner, counter-clockwise: corner, Q_A, corner, Q_B, corner, corner). The joints and Q move by `o` along
/// their sides; the corners stay.
/// Six corner-order points of a ring.
type Ring = [(f64, f64); 6];

fn rings(k: usize, eps: f64) -> (Ring, Ring) {
    let o = off(k, eps);
    (
        [(0.0, 0.0), (1.0 + o, 0.0), (2.0, 0.0), (2.0, 1.0 + o), (2.0, 2.0), (0.0, 2.0)],
        [(0.5, 0.5), (1.0 + o, 0.5), (1.5, 0.5), (1.5, 1.0 + o), (1.5, 1.5), (0.5, 1.5)],
    )
}

/// The planes (each with its slit) between `z = 0` and `z = planes.len() - 1`; counts of the slits `na`, `nb`.
fn build(slits: &[Slit], eps: f64, na: u32, nb: u32) -> Strips {
    let mut topo = CellComplex::new();
    let out = with_op(&mut topo, OpId(1), |t| {
        let mut vid: BTreeMap<Key, EntityId> = BTreeMap::new();
        let mut pts: BTreeMap<Key, Point3> = BTreeMap::new();
        let mut vertex = |t: &mut CellComplex, x: f64, y: f64, z: f64| -> Result<Key, sm_topo_api::fixtures::FixtureError> {
            let k = key(x, y, z);
            if let std::collections::btree_map::Entry::Vacant(e) = vid.entry(k) {
                let p = Point3::new(x, y, z);
                e.insert(t.make_vertex(p)?);
                pts.insert(k, p);
            }
            Ok(k)
        };
        // All vertices first.
        let mut ring_keys: Vec<([Key; 6], [Key; 6])> = Vec::new();
        for k in 0..slits.len() {
            let (o, i) = rings(k, eps);
            let z = k as f64;
            let mut ok = [(0, 0, 0); 6];
            let mut ik = [(0, 0, 0); 6];
            for j in 0..6 {
                ok[j] = vertex(t, o[j].0, o[j].1, z)?;
                ik[j] = vertex(t, i[j].0, i[j].1, z)?;
            }
            ring_keys.push((ok, ik));
        }
        let mut edges: BTreeMap<(Key, Key), EntityId> = BTreeMap::new();
        let mut faces: BTreeMap<Vec<Key>, (EntityId, Vector3)> = BTreeMap::new();
        let mut face =
            |t: &mut CellComplex, cyc: &[Key], outward: Vector3| -> Result<(EntityId, Side), sm_topo_api::fixtures::FixtureError> {
                let mut c = cyc.to_vec();
                let ps: Vec<Point3> = c.iter().map(|k| pts[k]).collect();
                if newell(&ps).dot(outward) < 0.0 {
                    c.reverse();
                }
                let mut sorted = c.clone();
                sorted.sort_unstable();
                let ps: Vec<Point3> = c.iter().map(|k| pts[k]).collect();
                let face_normal = newell(&ps);
                if let Some((f, stored)) = faces.get(&sorted) {
                    let side = if stored.dot(outward) > 0.0 { Side::Left } else { Side::Right };
                    return Ok((*f, side));
                }
                let n = c.len();
                let mut loop_: Vec<CoedgeSpec> = Vec::new();
                for i in 0..n {
                    let (a, b) = (c[i], c[(i + 1) % n]);
                    let k = (a.min(b), a.max(b));
                    let e = match edges.get(&k) {
                        Some(e) => *e,
                        None => {
                            let (p, q) = (pts[&k.0], pts[&k.1]);
                            let d = q - p;
                            let curve = t.shapes_mut()?.add_curve(CurveDef::Line(Line::new(p, d)?))?;
                            let e = t.make_edge(
                                vid[&k.0],
                                vid[&k.1],
                                Some(CurveCarrier { curve, range: Interval::new(0.0, d.norm()), sense: Sense::Forward }),
                            )?;
                            edges.insert(k, e);
                            e
                        }
                    };
                    loop_.push(CoedgeSpec { edge: e, sense: if a < b { Sense::Forward } else { Sense::Reversed } });
                }
                let frame = Frame::from_z(pts[&c[0]], face_normal)?;
                let surface = t.shapes_mut()?.add_surface(SurfaceDef::Plane(Plane { frame }))?;
                let f = t.make_face(&[&loop_], Some(SurfaceCarrier { surface, sense: Sense::Forward }))?;
                faces.insert(sorted, (f, face_normal));
                Ok((f, Side::Left))
            };
        let (up, down) = (Vector3::new(0.0, 0.0, 1.0), Vector3::new(0.0, 0.0, -1.0));
        let (left, right, front, back) =
            (Vector3::new(-1.0, 0.0, 0.0), Vector3::new(1.0, 0.0, 0.0), Vector3::new(0.0, -1.0, 0.0), Vector3::new(0.0, 1.0, 0.0));
        // The frame strip of plane `k`: the outer ring from the slit's outer vertex, the slit, the inner ring
        // clockwise from the slit's inner vertex, the slit back.
        let frame_cycle = |k: usize| -> Vec<Key> {
            let (ok, ik) = ring_keys[k];
            let (oi, ii) = match slits[k] {
                Slit::A => (1usize, 1usize),
                Slit::B => (3, 3),
            };
            let mut c: Vec<Key> = (0..6).map(|j| ok[(oi + j) % 6]).collect();
            c.push(ok[oi]);
            c.push(ik[ii]);
            c.extend((1..6).map(|j| ik[(ii + 6 - j) % 6]));
            c.push(ik[ii]);
            c
        };
        let mut volumes = Vec::new();
        let mut frames: Vec<(EntityId, EntityId)> = Vec::new();
        let mut slit_edges: Vec<(usize, Key, Key)> = Vec::new();
        for k in 0..slits.len() {
            let (ok, ik) = ring_keys[k];
            let (oi, ii) = if slits[k] == Slit::A { (1usize, 1usize) } else { (3, 3) };
            slit_edges.push((k, ok[oi], ik[ii]));
        }
        for k in 0..slits.len() - 1 {
            let (lo, hi) = (ring_keys[k], ring_keys[k + 1]);
            let (zb, zt) = (k as f64, (k + 1) as f64);
            let _ = (zb, zt);
            // Lateral walls: the outer ring of both planes. Outer ring order: 0 corner(0,0), 1 joint A, 2 corner (2,0),
            // 3 joint B, 4 corner (2,2), 5 corner (0,2).
            let wall = |a: usize, joint: Option<usize>, b: usize| -> Vec<Key> {
                let mut w = vec![lo.0[a]];
                if let Some(j) = joint {
                    w.push(lo.0[j]);
                }
                w.push(lo.0[b]);
                w.push(hi.0[b]);
                if let Some(j) = joint {
                    w.push(hi.0[j]);
                }
                w.push(hi.0[a]);
                w
            };
            let fb = face(t, &frame_cycle(k), down)?;
            let ib = face(t, &ring_keys[k].1, down)?;
            let ft = face(t, &frame_cycle(k + 1), up)?;
            let it = face(t, &ring_keys[k + 1].1, up)?;
            let uses = [
                fb,
                ib,
                ft,
                it,
                face(t, &wall(0, Some(1), 2), front)?,
                face(t, &wall(2, Some(3), 4), right)?,
                face(t, &wall(4, None, 5), back)?,
                face(t, &wall(5, None, 0), left)?,
            ];
            if k == 0 {
                frames.push((fb.0, ib.0));
            }
            frames.push((ft.0, it.0));
            let specs: Vec<FaceUseSpec> = uses.iter().map(|(f, s)| FaceUseSpec { face: *f, side: *s }).collect();
            volumes.push(t.make_volume(&[ShellSpec { kind: ShellKind::Outer, uses: &specs }])?);
        }
        t.make_body(&volumes)?;
        let slit_ids: Vec<EntityId> = slit_edges.iter().map(|(_, a, b)| edges[&(*a.min(b), *a.max(b))]).collect();
        let mut counts = Vec::new();
        for (kk, e) in &edges {
            let (a, b) = (pts[&kk.0], pts[&kk.1]);
            let n = if (a.z - b.z).abs() > 0.5 {
                LAYERS
            } else if let Some((k, _, _)) = slit_edges.iter().find(|(_, x, y)| (*x, *y) == (kk.0, kk.1) || (*y, *x) == (kk.0, kk.1)) {
                if slits[*k] == Slit::A { na } else { nb }
            } else if (b - a).norm() > 0.7 {
                4
            } else {
                2
            };
            counts.push((*e, n));
        }
        Ok(Strips { topo: CellComplex::new(), volumes, frames, slits: slit_ids, counts })
    })
    .expect("fixture");
    Strips { topo, ..out }
}

fn intent_of(b: &Strips) -> MeshIntent {
    let mut it = MeshIntent::default();
    for (e, n) in &b.counts {
        it.set_intervals(*e, Firm::hard(IntervalRequest::Count(*n)));
    }
    let (f0, g0) = b.frames[0];
    for (v, w) in b.volumes.iter().zip(b.frames.windows(2)) {
        let src = [w[0].0, w[0].1];
        let tgt = [w[1].0, w[1].1];
        it.set_scheme(*v, SchemeChoice::with_params("sweep", serde_json::json!({ "source": src, "target": tgt }), Firmness::Hard));
    }
    // The root of the class of the strips and of the inner faces: a triangle mesh.
    it.set_scheme(f0, SchemeChoice::new("trimesh", Firmness::Hard));
    it.set_scheme(g0, SchemeChoice::new("trimesh", Firmness::Hard));
    it
}

fn registry_tri() -> sm_scheme_api::SchemeRegistry {
    let mut r = registry();
    sm_scheme_tri::register(&mut r).expect("tri");
    r
}

fn plan(b: &Strips) -> sm_scheme_api::Result<Plan> {
    plan_only(&registry_tri(), &b.topo, &Model::new(), &b.volumes, &intent_of(b))
}

fn coords(m: &dyn MeshRead) -> Vec<[f64; 3]> {
    let c = m.coords();
    (0..c.x.len()).map(|i| [c.x[i], c.y[i], c.z[i]]).collect()
}

/// Topology faces that are not conformal (see `beavrs_sweep::nonconformal_faces`).
fn nonconformal(m: &dyn MeshRead) -> Vec<String> {
    let mut per: BTreeMap<EntityId, (usize, BTreeSet<EntityId>)> = BTreeMap::new();
    for f in 0..m.count(MeshEntityKind::Face) {
        let fx = FaceIx::new(f);
        let on = m.face_class(fx).entity;
        if on.kind() != sm_core::EntityKind::TopoFace {
            continue;
        }
        let row = per.entry(on).or_default();
        let (l, r) = m.face_cells(fx);
        if r.is_some() {
            row.0 += 1;
        } else {
            row.1.insert(m.cell_class(l).entity);
        }
    }
    per.into_iter()
        .filter(|(_, (interior, owners))| owners.len() > 1 || (*interior > 0 && !owners.is_empty()))
        .map(|(f, (i, o))| format!("{f}: {i} interior mesh faces, boundary faces of {o:?}"))
        .collect()
}

fn total_volume(m: &dyn MeshRead) -> f64 {
    (0..m.count(MeshEntityKind::Cell)).map(|c| cell_volume(m, CellIx(c as u32))).sum()
}

/// Mesh edges `(a, b)` of the horizontal plane `z`, from its triangles.
fn plane_edges(m: &dyn MeshRead, z: f64) -> BTreeSet<(usize, usize)> {
    let c = m.coords();
    let mut out = BTreeSet::new();
    for f in 0..m.count(MeshEntityKind::Face) {
        let vs = m.face_vertices(FaceIx::new(f));
        if vs.len() == 3 && vs.iter().all(|v| (c.z[v.get()] - z).abs() < 1e-9) {
            for i in 0..3 {
                let (a, b) = (vs[i].get(), vs[(i + 1) % 3].get());
                out.insert((a.min(b), a.max(b)));
            }
        }
    }
    out
}

/// The slit chain at plane `z` (`from` to `to` in xy, `n` intervals, the plane's shift `o`) is a path of mesh edges
/// of that plane.
fn has_chain(m: &dyn MeshRead, z: f64, from: (f64, f64), to: (f64, f64), n: u32) -> bool {
    let all = coords(m);
    let at = |t: f64| (from.0 + t * (to.0 - from.0), from.1 + t * (to.1 - from.1));
    let near = |p: (f64, f64), tol: f64| -> Option<usize> {
        all.iter().position(|q| (q[2] - z).abs() < 1e-9 && ((q[0] - p.0).powi(2) + (q[1] - p.1).powi(2)).sqrt() < tol)
    };
    let edges = plane_edges(m, z);
    let ids: Vec<Option<usize>> = (0..=n).map(|i| near(at(f64::from(i) / f64::from(n)), 2.0 * EPS)).collect();
    ids.windows(2).all(|w| match (w[0], w[1]) {
        (Some(a), Some(b)) => edges.contains(&(a.min(b), a.max(b))),
        _ => false,
    })
}

#[test]
fn the_plan_carries_each_slit_across_every_morph_and_lists_them_both_ways() {
    let b = build(&[Slit::A, Slit::B, Slit::A], EPS, 2, 3);
    let p = plan(&b).unwrap_or_else(|e| panic!("{e}"));
    let faces: Vec<_> = p.problem.copies.iter().filter(|c| matches!(c.item.target, Target::Surface(_))).collect();
    let carrying: Vec<_> = faces.iter().filter(|c| !c.item.fit.carried().is_empty()).collect();
    assert_eq!(
        carrying.len(),
        2,
        "one frame-strip copy per volume carries slits: {:?}",
        faces.iter().map(|c| &c.item.fit).collect::<Vec<_>>()
    );
    for c in carrying {
        let CopyFit::Morph { carried, .. } = &c.item.fit else { panic!("{:?}", c.item.fit) };
        assert_eq!(carried.len(), 2, "{carried:?}");
        let (Target::Surface(s), Target::Surface(g)) = (c.item.source, c.item.target) else { panic!() };
        let mut want = [
            (b.slits[b.frames.iter().position(|f| f.0 == s).expect("plane")], g),
            (b.slits[b.frames.iter().position(|f| f.0 == g).expect("plane")], s),
        ];
        want.sort_unstable();
        assert_eq!(carried.as_slice(), &want);
    }
}

#[test]
fn three_planes_with_slits_at_a_b_a_mesh_valid_and_conformal_with_each_slit_in_every_cap() {
    let b = build(&[Slit::A, Slit::B, Slit::A], EPS, 2, 3);
    let out = mesh_with(&registry_tri(), &b.topo, &Model::new(), &b.volumes, &intent_of(&b), &Sequential).unwrap_or_else(|e| panic!("{e}"));
    let m = &out.finished.mesh;
    assert!(validate(m).is_empty(), "{:?}", validate(m));
    assert!(nonconformal(m).is_empty(), "{:?}", nonconformal(m));
    let vol = total_volume(m);
    // Two boxes of 2 x 2 x 1, within the sizes of the offsets of the inner square and the joints (the walls are exact).
    assert!((vol - 8.0).abs() < 1e-9, "{vol}");
    for ci in 0..m.count(MeshEntityKind::Cell) {
        assert_eq!(m.cell_faces(CellIx(ci as u32)).len(), 5, "wedges only");
    }
    // Every plane has both slits as paths of mesh edges: its own as the real edge, the other carried.
    for k in 0..3usize {
        let o = off(k, EPS);
        let z = k as f64;
        // Slit A: (1 + o, 0) to (1 + o, 0.5); slit B: (2, 1 + o) to (1.5, 1 + o).
        assert!(has_chain(m, z, (1.0 + o, 0.0), (1.0 + o, 0.5), 2), "slit A at z = {z}");
        assert!(has_chain(m, z, (2.0, 1.0 + o), (1.5, 1.0 + o), 3), "slit B at z = {z}");
    }
}

#[test]
fn one_interval_slits_are_still_forced_as_mesh_edges() {
    let b = build(&[Slit::A, Slit::B], EPS, 1, 1);
    let out = mesh_with(&registry_tri(), &b.topo, &Model::new(), &b.volumes, &intent_of(&b), &Sequential).unwrap_or_else(|e| panic!("{e}"));
    let m = &out.finished.mesh;
    assert!(validate(m).is_empty(), "{:?}", validate(m));
    assert!(nonconformal(m).is_empty(), "{:?}", nonconformal(m));
    for k in 0..2usize {
        let o = off(k, EPS);
        let z = k as f64;
        assert!(has_chain(m, z, (1.0 + o, 0.0), (1.0 + o, 0.5), 1), "slit A at z = {z}");
        assert!(has_chain(m, z, (2.0, 1.0 + o), (1.5, 1.0 + o), 1), "slit B at z = {z}");
    }
}

#[test]
fn the_mesh_is_the_same_on_one_thread_and_on_four() {
    let b = build(&[Slit::A, Slit::B, Slit::A], EPS, 2, 3);
    let go = |ex: &dyn sm_scheme_api::Executor| {
        mesh_with(&registry_tri(), &b.topo, &Model::new(), &b.volumes, &intent_of(&b), ex).unwrap_or_else(|e| panic!("{e}"))
    };
    let (one, four, again) = (go(&Sequential), go(&ScopedThreads(4)), go(&Sequential));
    let bits = |m: &dyn MeshRead| -> Vec<[u64; 3]> { coords(m).iter().map(|p| [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()]).collect() };
    assert_eq!(bits(&one.finished.mesh), bits(&four.finished.mesh));
    assert_eq!(bits(&one.finished.mesh), bits(&again.finished.mesh));
}

#[test]
fn slit_ends_are_matched_vertices_and_the_fixture_is_what_it_says() {
    let b = build(&[Slit::A, Slit::B], EPS, 2, 3);
    // Slit A of plane 0 is (1, 0)-(1, 0.5); slit B of plane 1 is (2, 1.01)-(1.51, 1.01).
    let ends = |e: EntityId| {
        let (x, y) = b.topo.edge_ends(e).expect("ends");
        let (p, q) = (vertex_point(&b.topo, x).expect("p"), vertex_point(&b.topo, y).expect("q"));
        let mut v = [(p.x, p.y), (q.x, q.y)];
        v.sort_by(|a, c| a.partial_cmp(c).expect("finite"));
        v
    };
    assert_eq!(ends(b.slits[0]), [(1.0, 0.0), (1.0, 0.5)]);
    let s1 = ends(b.slits[1]);
    assert!((s1[0].0 - 1.5).abs() < 1e-12 && (s1[1].0 - 2.0).abs() < 1e-12, "{s1:?}");
}

/// W6-11 TIDY item 7: slits of four and five intervals have interior chain nodes (three and four of
/// them). The sweep must give each a column that ends on its image in the next plane (the
/// carried-slit branch of the emit), and the chains stay paths of mesh edges in every plane.
#[test]
fn slits_of_four_and_five_intervals_have_a_column_at_every_interior_chain_node() {
    let (na, nb) = (4u32, 5u32);
    let b = build(&[Slit::A, Slit::B, Slit::A], EPS, na, nb);
    let out = mesh_with(&registry_tri(), &b.topo, &Model::new(), &b.volumes, &intent_of(&b), &Sequential).unwrap_or_else(|e| panic!("{e}"));
    let m = &out.finished.mesh;
    assert!(validate(m).is_empty(), "{:?}", validate(m));
    assert!(nonconformal(m).is_empty(), "{:?}", nonconformal(m));
    let all = coords(m);
    // Every mesh edge, from every face.
    let mut edges: BTreeSet<(usize, usize)> = BTreeSet::new();
    for f in 0..m.count(MeshEntityKind::Face) {
        let vs = m.face_vertices(FaceIx::new(f));
        for i in 0..vs.len() {
            let (a, c) = (vs[i].get(), vs[(i + 1) % vs.len()].get());
            edges.insert((a.min(c), a.max(c)));
        }
    }
    let at = |p: (f64, f64), z: f64| all.iter().position(|q| (q[2] - z).abs() < 1e-9 && (q[0] - p.0).hypot(q[1] - p.1) < 1e-9);
    for k in 0..3usize {
        let (o, z) = (off(k, EPS), k as f64);
        assert!(has_chain(m, z, (1.0 + o, 0.0), (1.0 + o, 0.5), na), "slit A at z = {z}");
        assert!(has_chain(m, z, (2.0, 1.0 + o), (1.5, 1.0 + o), nb), "slit B at z = {z}");
    }
    // Interior nodes of the slit that is a real edge of plane 0 (A, `na` intervals): each is the foot of a
    // column of three intervals whose first node lies one third up and within the morph of it.
    let o = off(0, EPS);
    for i in 1..na {
        let p = (1.0 + o, 0.5 * f64::from(i) / f64::from(na));
        let foot = at(p, 0.0).unwrap_or_else(|| panic!("the chain node {i} of slit A at z = 0"));
        let up = edges
            .iter()
            .filter_map(|(a, c)| {
                if *a == foot {
                    Some(*c)
                } else if *c == foot {
                    Some(*a)
                } else {
                    None
                }
            })
            .any(|q| (all[q][2] - 1.0 / 3.0).abs() < 1e-9 && (all[q][0] - p.0).hypot(all[q][1] - p.1) < 4.0 * EPS);
        assert!(up, "the chain node {i} of slit A has no column");
    }
}

/// The same slit (A) in two consecutive planes is a real edge of both frame faces, so no slit map is made and
/// the interior nodes of its chain take their column end from the slit that one face walks both ways (the
/// shared-edge branch of the emit). With 3 intervals the chain has two interior nodes per plane; each gets a
/// column that runs to the other plane, the mesh is valid and conformal, and the chain stays a path of mesh edges.
fn same_slit_in_consecutive_planes(eps: f64) {
    let n = 3u32;
    let b = build(&[Slit::A, Slit::A], eps, n, n);
    let out = mesh_with(&registry_tri(), &b.topo, &Model::new(), &b.volumes, &intent_of(&b), &Sequential).unwrap_or_else(|e| panic!("{e}"));
    let m = &out.finished.mesh;
    assert!(validate(m).is_empty(), "eps {eps}: {:?}", validate(m));
    assert!(nonconformal(m).is_empty(), "eps {eps}: {:?}", nonconformal(m));
    let all = coords(m);
    let mut edges: BTreeSet<(usize, usize)> = BTreeSet::new();
    for f in 0..m.count(MeshEntityKind::Face) {
        let vs = m.face_vertices(FaceIx::new(f));
        for i in 0..vs.len() {
            let (a, c) = (vs[i].get(), vs[(i + 1) % vs.len()].get());
            edges.insert((a.min(c), a.max(c)));
        }
    }
    let at = |p: (f64, f64), z: f64| all.iter().position(|q| (q[2] - z).abs() < 1e-9 && (q[0] - p.0).hypot(q[1] - p.1) < 1e-9);
    for k in 0..2usize {
        let (o, z) = (off(k, eps), k as f64);
        assert!(has_chain(m, z, (1.0 + o, 0.0), (1.0 + o, 0.5), n), "eps {eps}: slit A at z = {z}");
        // The plane next to it, and the height of the first layer node of a column towards it.
        let (z_next, z_layer) = if k == 0 { (1.0, 1.0 / 3.0) } else { (0.0, 2.0 / 3.0) };
        for i in 1..n {
            let p = (1.0 + o, 0.5 * f64::from(i) / f64::from(n));
            let foot = at(p, z).unwrap_or_else(|| panic!("eps {eps}: chain node {i} of slit A at z = {z}"));
            let up = edges
                .iter()
                .filter_map(|(a, c)| {
                    if *a == foot {
                        Some(*c)
                    } else if *c == foot {
                        Some(*a)
                    } else {
                        None
                    }
                })
                .any(|q| (all[q][2] - z_layer).abs() < 1e-9 && (all[q][0] - p.0).hypot(all[q][1] - p.1) < 4.0 * eps.max(1e-9));
            assert!(up, "eps {eps}: the chain node {i} of slit A at z = {z} has no column towards z = {z_next}");
        }
    }
}

/// W6-11 TIDY item 7, part 1 (review): the shared-edge branch, with a drift between the planes.
#[test]
fn a_slit_repeated_in_consecutive_planes_has_a_column_at_every_interior_chain_node() {
    same_slit_in_consecutive_planes(EPS);
}

/// The same with no drift: the two chains coincide in plane projection.
#[test]
fn a_slit_repeated_in_consecutive_planes_without_drift_has_a_column_at_every_interior_chain_node() {
    same_slit_in_consecutive_planes(0.0);
}

/// W6-11 TIDY item 7 (review): nested caps with a slit. A box `2 x 2 x 1` whose bottom is a frame strip, cut open by a
/// slit from the corner `(0, 0)` to the corner `(0.5, 0.5)` of the inner square, and the inner square; the top is
/// one face, assembled by a set copy. The strip walks the slit both ways and the slit is no edge of the top face
/// (the top's own edges are its four sides), so the column ends of the slit's interior nodes come from the key
/// table of the set copy (the `walked` clause of the nested-caps branch of the emit's `tops`).
fn nested_slit_box(slit: u32) -> (Strips, EntityId) {
    let mut topo = CellComplex::new();
    let out = with_op(&mut topo, OpId(1), |t| {
        let xy = |z: f64| [(0.0, 0.0, z), (2.0, 0.0, z), (2.0, 2.0, z), (0.0, 2.0, z)];
        let inner = [(0.5, 0.5, 0.0), (1.5, 0.5, 0.0), (1.5, 1.5, 0.0), (0.5, 1.5, 0.0)];
        let mut vid: BTreeMap<Key, EntityId> = BTreeMap::new();
        let mut pts: BTreeMap<Key, Point3> = BTreeMap::new();
        for (x, y, z) in xy(0.0).into_iter().chain(inner).chain(xy(1.0)) {
            let p = Point3::new(x, y, z);
            vid.insert(key(x, y, z), t.make_vertex(p)?);
            pts.insert(key(x, y, z), p);
        }
        let (o, i, h): (Vec<Key>, Vec<Key>, Vec<Key>) = (
            xy(0.0).iter().map(|p| key(p.0, p.1, p.2)).collect(),
            inner.iter().map(|p| key(p.0, p.1, p.2)).collect(),
            xy(1.0).iter().map(|p| key(p.0, p.1, p.2)).collect(),
        );
        let mut edges: BTreeMap<(Key, Key), EntityId> = BTreeMap::new();
        let mut face = |t: &mut CellComplex, cyc: &[Key], outward: Vector3| -> Result<FaceUseSpec, sm_topo_api::fixtures::FixtureError> {
            let mut c = cyc.to_vec();
            let ps: Vec<Point3> = c.iter().map(|k| pts[k]).collect();
            if newell(&ps).dot(outward) < 0.0 {
                c.reverse();
            }
            let ps: Vec<Point3> = c.iter().map(|k| pts[k]).collect();
            let normal = newell(&ps);
            let mut loop_: Vec<CoedgeSpec> = Vec::new();
            for j in 0..c.len() {
                let (a, b) = (c[j], c[(j + 1) % c.len()]);
                let k = (a.min(b), a.max(b));
                let e = match edges.get(&k) {
                    Some(e) => *e,
                    None => {
                        let d = pts[&k.1] - pts[&k.0];
                        let curve = t.shapes_mut()?.add_curve(CurveDef::Line(Line::new(pts[&k.0], d)?))?;
                        let e = t.make_edge(
                            vid[&k.0],
                            vid[&k.1],
                            Some(CurveCarrier { curve, range: Interval::new(0.0, d.norm()), sense: Sense::Forward }),
                        )?;
                        edges.insert(k, e);
                        e
                    }
                };
                loop_.push(CoedgeSpec { edge: e, sense: if a < b { Sense::Forward } else { Sense::Reversed } });
            }
            let frame = Frame::from_z(pts[&c[0]], normal)?;
            let surface = t.shapes_mut()?.add_surface(SurfaceDef::Plane(Plane { frame }))?;
            let f = t.make_face(&[&loop_], Some(SurfaceCarrier { surface, sense: Sense::Forward }))?;
            Ok(FaceUseSpec { face: f, side: Side::Left })
        };
        let down = Vector3::new(0.0, 0.0, -1.0);
        let up = Vector3::new(0.0, 0.0, 1.0);
        // The frame strip: the outer ring, the slit, the inner ring clockwise, the slit back.
        let mut strip: Vec<Key> = o.clone();
        strip.extend([o[0], i[0], i[3], i[2], i[1], i[0]]);
        let bottom_strip = face(t, &strip, down)?;
        let bottom_inner = face(t, &i, down)?;
        let top = face(t, &h, up)?;
        let sides = [Vector3::new(0.0, -1.0, 0.0), Vector3::new(1.0, 0.0, 0.0), Vector3::new(0.0, 1.0, 0.0), Vector3::new(-1.0, 0.0, 0.0)];
        let mut uses = vec![bottom_strip, bottom_inner, top];
        for (j, n) in sides.iter().enumerate() {
            let k = (j + 1) % 4;
            uses.push(face(t, &[o[j], o[k], h[k], h[j]], *n)?);
        }
        let v = t.make_volume(&[ShellSpec { kind: ShellKind::Outer, uses: &uses }])?;
        t.make_body(&[v])?;
        let slit_edge = edges[&(o[0].min(i[0]), o[0].max(i[0]))];
        let counts: Vec<(EntityId, u32)> = edges
            .iter()
            .map(|(k, e)| {
                let (a, b) = (pts[&k.0], pts[&k.1]);
                let n = if (a.z - b.z).abs() > 0.5 {
                    LAYERS
                } else if *e == slit_edge {
                    slit
                } else if (b - a).norm() > 1.5 {
                    4
                } else {
                    2
                };
                (*e, n)
            })
            .collect();
        let frames = vec![(uses[0].face, uses[1].face), (uses[2].face, uses[2].face)];
        Ok((Strips { topo: CellComplex::new(), volumes: vec![v], frames, slits: vec![slit_edge], counts }, slit_edge))
    })
    .expect("fixture");
    (Strips { topo, ..out.0 }, out.1)
}

fn nested_slit_intent(b: &Strips) -> MeshIntent {
    let mut it = MeshIntent::default();
    for (e, n) in &b.counts {
        it.set_intervals(*e, Firm::hard(IntervalRequest::Count(*n)));
    }
    let ((strip, inner), (top, _)) = (b.frames[0], b.frames[1]);
    it.set_scheme(
        b.volumes[0],
        SchemeChoice::with_params("sweep", serde_json::json!({ "source": [strip, inner], "target": [top] }), Firmness::Hard),
    );
    it.set_scheme(strip, SchemeChoice::new("trimesh", Firmness::Hard));
    it.set_scheme(inner, SchemeChoice::new("trimesh", Firmness::Hard));
    it
}

#[test]
fn a_slit_walked_both_ways_by_a_fine_source_of_a_set_copy_has_a_column_at_every_interior_node() {
    let slit = 3u32;
    let (b, slit_edge) = nested_slit_box(slit);
    let p = plan_only(&registry_tri(), &b.topo, &Model::new(), &b.volumes, &nested_slit_intent(&b)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(p.problem.set_copies.len(), 1, "the top is assembled from the strip and the inner square");
    assert_eq!(p.intervals(slit_edge), Some(slit));
    let out = mesh_with(&registry_tri(), &b.topo, &Model::new(), &b.volumes, &nested_slit_intent(&b), &Sequential)
        .unwrap_or_else(|e| panic!("{e}"));
    let m = &out.finished.mesh;
    assert!(validate(m).is_empty(), "{:?}", validate(m));
    assert!(nonconformal(m).is_empty(), "{:?}", nonconformal(m));
    assert!((total_volume(m) - 4.0).abs() < 1e-9, "{}", total_volume(m));
    for ci in 0..m.count(MeshEntityKind::Cell) {
        assert_eq!(m.cell_faces(CellIx(ci as u32)).len(), 5, "wedges only");
    }
    // The slit is a path of mesh edges in the bottom and, copied, in the top.
    for z in [0.0, 1.0] {
        assert!(has_chain(m, z, (0.0, 0.0), (0.5, 0.5), slit), "slit at z = {z}");
    }
    // Each interior node of the slit is the foot of a column straight up, and the column reaches the top.
    let all = coords(m);
    let mut edges: BTreeSet<(usize, usize)> = BTreeSet::new();
    for f in 0..m.count(MeshEntityKind::Face) {
        let vs = m.face_vertices(FaceIx::new(f));
        for i in 0..vs.len() {
            let (a, c) = (vs[i].get(), vs[(i + 1) % vs.len()].get());
            edges.insert((a.min(c), a.max(c)));
        }
    }
    let at = |p: (f64, f64), z: f64| all.iter().position(|q| (q[2] - z).abs() < 1e-9 && (q[0] - p.0).hypot(q[1] - p.1) < 1e-9);
    for i in 1..slit {
        let s = 0.5 * f64::from(i) / f64::from(slit);
        let mut node = at((s, s), 0.0).unwrap_or_else(|| panic!("slit node {i} at z = 0"));
        for layer in 1..=LAYERS {
            let z = f64::from(layer) / f64::from(LAYERS);
            let next = edges
                .iter()
                .filter_map(|(a, c)| {
                    if *a == node {
                        Some(*c)
                    } else if *c == node {
                        Some(*a)
                    } else {
                        None
                    }
                })
                .find(|q| (all[*q][2] - z).abs() < 1e-9 && (all[*q][0] - s).hypot(all[*q][1] - s) < 1e-9)
                .unwrap_or_else(|| panic!("slit node {i} has no column step to z = {z}"));
            node = next;
        }
    }
}
