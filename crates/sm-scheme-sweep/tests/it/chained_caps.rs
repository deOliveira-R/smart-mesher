//! W6-10 SET-CHAINS: a coarse edge that is a chain of fine edges (face-sets design 1.3, step 4).
//!
//! Two boxes `A` (y in 0..1) and `B` (y in -1..0), both 2 x 1 x 1, share the wall `y = 0`. Their
//! bottoms (z = 0) are cut in two faces each by the line `x = 1`; their tops are one face each. So
//! the walls have a bottom edge split at `x = 1` (a joint with no vertical edge) and a whole top
//! edge: the top edge `E` of the shared wall is the chain of the two bottom edges. Both boxes are
//! swept from the finer bottom; the top is assembled by a set copy, and `E` is assembled too: its
//! middle node is the image of the joint.

use crate::common::{hex_gauss_volume, mesh_with, plan_only, registry};
use sm_core::{EntityId, Point3, Vector3};
use sm_geom_api::{CurveDef, Frame, Interval, Line, Plane, SurfaceDef};
use sm_mesh_api::{MeshEntityKind, MeshRead, validate};
use sm_model_api::Model;
use sm_scheme_api::geom::vertex_point;
use sm_scheme_api::{
    Driver, Firm, Firmness, IntervalRequest, MeshInput, MeshIntent, NodeKey, ReferenceCornerPicker, ReferenceIntervalSolver, SchemeChoice,
    Selection, Sequential, Target, WholeFaces,
};
use sm_topo_api::fixtures::with_op;
use sm_topo_api::TopologyViewExt;
use sm_topo_api::{
    CellComplex, CoedgeSpec, CurveCarrier, FaceUseSpec, OpId, Sense, ShellKind, ShellSpec, Side, SurfaceCarrier, TopologyEdit,
};
use std::collections::BTreeMap;

const LAYERS: u32 = 3;

struct Boxes {
    topo: CellComplex,
    /// `A` (y in 0..1) and `B` (y in -1..0).
    volumes: Vec<EntityId>,
    /// Per box: its two bottom faces and its top face.
    caps: Vec<([EntityId; 2], EntityId)>,
    /// The top edge `E` of the shared wall `y = 0`.
    top_edge: EntityId,
    /// The joint (bottom, `(1, 0, 0)`).
    joint: EntityId,
    /// Every edge with its wanted interval count.
    counts: Vec<(EntityId, u32)>,
}

/// A grid point.
type Key = (i32, i32, i32);

/// Newell normal of a vertex cycle.
fn newell(p: &[Point3]) -> Vector3 {
    let mut n = Vector3::default();
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        n = n + Vector3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y));
    }
    n
}

/// `boxes`: one box (`A` only) or two sharing the wall `y = 0`.
fn build(two: bool) -> Boxes {
    let mut topo = CellComplex::new();
    let ys: &[f64] = if two { &[-1.0, 0.0, 1.0] } else { &[0.0, 1.0] };
    let out = with_op(&mut topo, OpId(1), |t| {
        let mut vid: BTreeMap<(i32, i32, i32), EntityId> = BTreeMap::new();
        let mut pts: BTreeMap<(i32, i32, i32), Point3> = BTreeMap::new();
        let key = |x: f64, y: f64, z: f64| (x as i32, y as i32, z as i32);
        for &y in ys {
            for x in [0.0, 1.0, 2.0] {
                let p = Point3::new(x, y, 0.0);
                vid.insert(key(x, y, 0.0), t.make_vertex(p)?);
                pts.insert(key(x, y, 0.0), p);
            }
            for x in [0.0, 2.0] {
                let p = Point3::new(x, y, 1.0);
                vid.insert(key(x, y, 1.0), t.make_vertex(p)?);
                pts.insert(key(x, y, 1.0), p);
            }
        }
        let mut edges: BTreeMap<(Key, Key), EntityId> = BTreeMap::new();
        // A face from a cycle of vertex keys, oriented so that its Newell normal is `outward`.
        let mut faces: BTreeMap<Vec<Key>, (EntityId, Vector3)> = BTreeMap::new();
        let mut face = |t: &mut CellComplex,
                        cyc: &[(i32, i32, i32)],
                        outward: Vector3|
         -> Result<(EntityId, Side), sm_topo_api::fixtures::FixtureError> {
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
                // A second volume uses the face from the other side.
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
        let mut volumes = Vec::new();
        let mut caps: Vec<([EntityId; 2], EntityId)> = Vec::new();
        for w in ys.windows(2) {
            let (y0, y1) = (w[0], w[1]);
            let (up, down, left, right, front, back) = (
                Vector3::new(0.0, 0.0, 1.0),
                Vector3::new(0.0, 0.0, -1.0),
                Vector3::new(-1.0, 0.0, 0.0),
                Vector3::new(1.0, 0.0, 0.0),
                Vector3::new(0.0, -1.0, 0.0),
                Vector3::new(0.0, 1.0, 0.0),
            );
            let bottom_left = [key(0.0, y0, 0.0), key(1.0, y0, 0.0), key(1.0, y1, 0.0), key(0.0, y1, 0.0)];
            let bottom_right = [key(1.0, y0, 0.0), key(2.0, y0, 0.0), key(2.0, y1, 0.0), key(1.0, y1, 0.0)];
            let top = [key(0.0, y0, 1.0), key(2.0, y0, 1.0), key(2.0, y1, 1.0), key(0.0, y1, 1.0)];
            let wall = |y: f64| [key(0.0, y, 0.0), key(1.0, y, 0.0), key(2.0, y, 0.0), key(2.0, y, 1.0), key(0.0, y, 1.0)];
            let side = |x: f64| [key(x, y0, 0.0), key(x, y1, 0.0), key(x, y1, 1.0), key(x, y0, 1.0)];
            let uses = [
                face(t, &bottom_left, down)?,
                face(t, &bottom_right, down)?,
                face(t, &top, up)?,
                face(t, &wall(y0), front)?,
                face(t, &wall(y1), back)?,
                face(t, &side(0.0), left)?,
                face(t, &side(2.0), right)?,
            ];
            caps.push(([uses[0].0, uses[1].0], uses[2].0));
            let specs: Vec<FaceUseSpec> = uses.iter().map(|(f, s)| FaceUseSpec { face: *f, side: *s }).collect();
            volumes.push(t.make_volume(&[ShellSpec { kind: ShellKind::Outer, uses: &specs }])?);
        }
        t.make_body(&volumes)?;
        let ek = |a: (i32, i32, i32), b: (i32, i32, i32)| edges[&(a.min(b), a.max(b))];
        let top_edge = ek(key(0.0, 0.0, 1.0), key(2.0, 0.0, 1.0));
        let joint = vid[&key(1.0, 0.0, 0.0)];
        // Counts: the pieces 2, the cut lines and the edges along y 3, the whole top edges 4, the columns LAYERS.
        let mut counts = Vec::new();
        for (k, e) in &edges {
            let (a, b) = (pts[&k.0], pts[&k.1]);
            let n = if (a.z - b.z).abs() > 0.5 {
                LAYERS
            } else if (a.x - b.x).abs() < 1e-9 {
                3
            } else if (a.z - 1.0).abs() < 1e-9 {
                4
            } else {
                2
            };
            counts.push((*e, n));
        }
        Ok(Boxes { topo: CellComplex::new(), volumes, caps, top_edge, joint, counts })
    })
    .expect("fixture");
    Boxes { topo, ..out }
}

fn intent_of(b: &Boxes) -> MeshIntent {
    let mut it = MeshIntent::default();
    for (e, n) in &b.counts {
        // The top edges are the chain's total, set by the row; leave them to the solver.
        if *n != 4 {
            it.set_intervals(*e, Firm::hard(IntervalRequest::Count(*n)));
        }
    }
    // Explicit caps: a brick has three equally valid axes and the search takes the lowest pair.
    for (v, (src, tgt)) in b.volumes.iter().zip(&b.caps) {
        it.set_scheme(*v, SchemeChoice::with_params("sweep", serde_json::json!({ "source": src, "target": [tgt] }), Firmness::Hard));
        for f in src {
            it.set_scheme(*f, SchemeChoice::new("map", Firmness::Hard));
        }
    }
    it
}

fn driver_plan(b: &Boxes) -> sm_scheme_api::Plan {
    plan_only(&registry(), &b.topo, &Model::new(), &b.volumes, &intent_of(b)).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn a_chained_top_edge_is_assembled_with_the_joint_image_as_a_node() {
    let b = build(false);
    let plan = driver_plan(&b);
    assert_eq!(plan.problem.set_copies.len(), 1);
    let set = &plan.problem.set_copies[0];
    let chain = set.item.chains.iter().find(|c| c.target == b.top_edge).expect("the chain of the top edge");
    assert_eq!(chain.sources.len(), 2, "{chain:?}");
    // The edge is assembled, with as many intervals as its chain.
    let row = plan.target(Target::Curve(b.top_edge)).expect("row");
    assert_eq!(row.selection, Selection::Assembled { set: set.id });
    assert_eq!(plan.intervals(b.top_edge), Some(4));
    // One row ties the counts.
    let rows = plan
        .problem
        .intervals
        .iter()
        .filter(|r| {
            matches!(&r.item, sm_scheme_api::IntervalConstraint::Linear { terms, .. } if terms.iter().any(|t| t.0 == b.top_edge) && terms.len() == 3)
                && matches!(&r.origin, sm_scheme_api::Origin::Scheme { scheme, .. } if scheme.as_str() == "sweep")
        })
        .count();
    assert_eq!(rows, 1);

    let reg = registry();
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let driver = Driver::new(&reg, &solver, &picker);
    let model = Model::new();
    let input = MeshInput::new(&b.topo, &model, &WholeFaces, &b.volumes);
    let ps = driver.generate(&input, &plan, &Sequential).expect("generate");
    // The middle node of the coarse edge is the image of the joint, within tolerance.
    let want = set.item.transform.apply_point(vertex_point(&b.topo, b.joint).expect("joint"));
    let mid = ps.point(NodeKey::new(b.top_edge, 2)).expect("middle node");
    assert!((mid - want).norm() < 1e-12, "{mid:?} against {want:?}");
    assert!((mid - Point3::new(1.0, 0.0, 1.0)).norm() < 1e-12);
    // Its other nodes are the images of the chain's nodes, 4 intervals in all.
    for (k, x) in [(1u32, 0.5), (3, 1.5)] {
        let p = ps.point(NodeKey::new(b.top_edge, k)).expect("node");
        assert!((p - Point3::new(x, 0.0, 1.0)).norm() < 1e-12, "{k}: {p:?}");
    }
    assert!(ps.point(NodeKey::new(b.top_edge, 4)).is_none());
}

#[test]
fn a_chained_box_meshes_as_hexes_with_its_volume_and_a_valid_mesh() {
    let b = build(false);
    let out = mesh_with(&registry(), &b.topo, &Model::new(), &b.volumes, &intent_of(&b), &Sequential).unwrap_or_else(|e| panic!("{e}"));
    let m = &out.finished.mesh;
    assert!(validate(m).is_empty(), "{:?}", validate(m));
    // 2 fine faces of 2 x 3 quads, 3 layers.
    assert_eq!(m.count(MeshEntityKind::Cell), 2 * 2 * 3 * LAYERS as usize);
    let (vol, least) = hex_gauss_volume(m);
    assert!((vol - 2.0).abs() < 1e-12 && least > 0.0, "{vol} {least}");
    // The joint's image is a mesh vertex of the top (the middle node of the coarse edge).
    let co = m.coords();
    assert!((0..co.x.len()).any(|i| (co.x[i] - 1.0).abs() < 1e-12 && co.y[i].abs() < 1e-12 && (co.z[i] - 1.0).abs() < 1e-12));
}

#[test]
fn two_boxes_that_share_the_chained_wall_give_one_producer() {
    let b = build(true);
    let plan = driver_plan(&b);
    assert_eq!(plan.problem.set_copies.len(), 2, "one set copy per box");
    // Both set copies chain the top edge of the shared wall from the same two pieces.
    let chains: Vec<_> = plan.problem.set_copies.iter().filter_map(|s| s.item.chains.iter().find(|c| c.target == b.top_edge)).collect();
    assert_eq!(chains.len(), 2);
    assert_eq!(chains[0].sources, chains[1].sources);
    // One producer: the edge is written by one of them, and one row ties its count.
    let first = plan.problem.set_copies[0].id;
    assert_eq!(plan.target(Target::Curve(b.top_edge)).map(|t| t.selection.clone()), Some(Selection::Assembled { set: first }));
    let rows = plan
        .problem
        .intervals
        .iter()
        .filter(|r| {
            matches!(&r.item, sm_scheme_api::IntervalConstraint::Linear { terms, .. } if terms.iter().any(|t| t.0 == b.top_edge) && terms.len() == 3)
                && matches!(&r.origin, sm_scheme_api::Origin::Scheme { scheme, .. } if scheme.as_str() == "sweep")
        })
        .count();
    assert_eq!(rows, 1, "merged identical chains tie the count once");
    let out = mesh_with(&registry(), &b.topo, &Model::new(), &b.volumes, &intent_of(&b), &Sequential).unwrap_or_else(|e| panic!("{e}"));
    let m = &out.finished.mesh;
    assert!(validate(m).is_empty(), "{:?}", validate(m));
    let (vol, least) = hex_gauss_volume(m);
    assert!((vol - 4.0).abs() < 1e-12 && least > 0.0, "{vol} {least}");
}

/// A chain that does not add up is refused by name; the coarse edge keeps its count from the sum.
#[test]
fn the_counts_of_a_chain_add_up_to_the_coarse_edge() {
    let b = build(false);
    let mut it = intent_of(&b);
    it.set_intervals(b.top_edge, Firm::hard(IntervalRequest::Count(5)));
    assert!(plan_only(&registry(), &b.topo, &Model::new(), &b.volumes, &it).is_err(), "5 against 2 + 2");
}

/// A bottom piece of the wall `y = 0`.
fn is_wall_piece(b: &Boxes, e: EntityId) -> bool {
    let (p, q) = b.topo.edge_ends(e).expect("ends");
    [p, q].iter().all(|v| vertex_point(&b.topo, *v).expect("point").y.abs() < 1e-12)
}

/// A hard count on the coarse edge and sizing goals on the fine pieces (goal 5 each) plan: the
/// floors that keep the fine edges fine are a preference and give way to the hard count (4 = 2 + 2).
#[test]
fn a_hard_count_on_the_coarse_edge_beats_the_fine_edge_floors() {
    let b = build(false);
    let mut it = MeshIntent::default();
    for (e, n) in &b.counts {
        match *n {
            // The two pieces under the coarse edge: goals of 5 intervals each.
            2 if is_wall_piece(&b, *e) => it.set_intervals(*e, Firm::auto(IntervalRequest::Size(0.2))),
            4 => {}
            n => it.set_intervals(*e, Firm::hard(IntervalRequest::Count(n))),
        }
    }
    it.set_intervals(b.top_edge, Firm::hard(IntervalRequest::Count(4)));
    for (v, (src, tgt)) in b.volumes.iter().zip(&b.caps) {
        it.set_scheme(*v, SchemeChoice::with_params("sweep", serde_json::json!({ "source": src, "target": [tgt] }), Firmness::Hard));
        for f in src {
            it.set_scheme(*f, SchemeChoice::new("map", Firmness::Hard));
        }
    }
    let plan = plan_only(&registry(), &b.topo, &Model::new(), &b.volumes, &it).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(plan.intervals(b.top_edge), Some(4));
    let chain = plan.problem.set_copies[0].item.chains.iter().find(|c| c.target == b.top_edge).expect("chain");
    let sum: u32 = chain.sources.iter().map(|(e, _)| plan.intervals(*e).expect("count")).sum();
    assert_eq!(sum, 4);
}
