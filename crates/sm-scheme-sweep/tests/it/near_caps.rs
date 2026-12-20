//! W6-10 MORPH: caps whose cuts are a small distance apart are merged by a gradual shift (face-sets
//! design section 5, `CopyFit::Morph`).
//!
//! One box `2 x 1 x 1`. Its bottom (z = 0) is cut in two faces by the line `x = 1`, its top (z = 1) by
//! the line `x = 1 + eps`: the same topology, the cut `eps` apart. The two walls `y = 0` and `y = 1`
//! are hexagons with a joint on the bottom edge and one on the top edge (no vertical edge at either).
//! The joints are matched as near vertices, the shortest model edge at them is `1 - eps` long, so the
//! limit is `0.1 (1 - eps)`: `eps = 0.09` is merged, `eps = 0.1` is refused with the two distances.

use crate::common::{hex_gauss_volume, mesh_with, plan_only, registry};
use sm_core::{EntityId, Point3, Vector3};
use sm_geom_api::{CurveDef, Frame, Interval, Line, Plane, SurfaceDef};
use sm_mesh_api::{MeshEntityKind, MeshRead, validate};
use sm_model_api::Model;
use sm_scheme_api::{
    CopyFit, Firm, Firmness, IntervalRequest, MeshIntent, Plan, SchemeChoice, ScopedThreads, Sequential, Target, geom::vertex_point,
};
use sm_topo_api::fixtures::with_op;
use sm_topo_api::{
    CellComplex, CoedgeSpec, CurveCarrier, FaceUseSpec, OpId, Sense, ShellKind, ShellSpec, Side, SurfaceCarrier, TopologyEdit,
    TopologyViewExt,
};
use std::collections::BTreeMap;

const LAYERS: u32 = 3;

struct NearBox {
    topo: CellComplex,
    volume: EntityId,
    /// The bottom faces (left, right) and the top faces (left, right).
    bottom: [EntityId; 2],
    top: [EntityId; 2],
    /// Every edge with its wanted interval count.
    counts: Vec<(EntityId, u32)>,
    /// The cut on the top cap.
    top_cut: EntityId,
    /// The bottom and top edges `x in 0..cut` of the wall `y = 0`.
    left_pieces: [EntityId; 2],
}

type Key = (i32, i32, i32);

fn newell(p: &[Point3]) -> Vector3 {
    let mut n = Vector3::default();
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        n = n + Vector3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y));
    }
    n
}

fn build(eps: f64) -> NearBox {
    let mut topo = CellComplex::new();
    let xt = 1.0 + eps;
    let out = with_op(&mut topo, OpId(1), |t| {
        let key = |x: f64, y: f64, z: f64| ((x * 1e6).round() as i32, (y * 1e6).round() as i32, (z * 1e6).round() as i32);
        let mut vid: BTreeMap<Key, EntityId> = BTreeMap::new();
        let mut pts: BTreeMap<Key, Point3> = BTreeMap::new();
        for y in [0.0, 1.0] {
            for (x, z) in [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (0.0, 1.0), (xt, 1.0), (2.0, 1.0)] {
                let p = Point3::new(x, y, z);
                vid.insert(key(x, y, z), t.make_vertex(p)?);
                pts.insert(key(x, y, z), p);
            }
        }
        let mut edges: BTreeMap<(Key, Key), EntityId> = BTreeMap::new();
        let mut face =
            |t: &mut CellComplex, cyc: &[Key], outward: Vector3| -> Result<(EntityId, Side), sm_topo_api::fixtures::FixtureError> {
                let mut c = cyc.to_vec();
                let ps: Vec<Point3> = c.iter().map(|k| pts[k]).collect();
                if newell(&ps).dot(outward) < 0.0 {
                    c.reverse();
                }
                let ps: Vec<Point3> = c.iter().map(|k| pts[k]).collect();
                let face_normal = newell(&ps);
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
                Ok((f, Side::Left))
            };
        let (up, down, left, right, front, back) = (
            Vector3::new(0.0, 0.0, 1.0),
            Vector3::new(0.0, 0.0, -1.0),
            Vector3::new(-1.0, 0.0, 0.0),
            Vector3::new(1.0, 0.0, 0.0),
            Vector3::new(0.0, -1.0, 0.0),
            Vector3::new(0.0, 1.0, 0.0),
        );
        let k = key;
        let bl = face(t, &[k(0.0, 0.0, 0.0), k(1.0, 0.0, 0.0), k(1.0, 1.0, 0.0), k(0.0, 1.0, 0.0)], down)?;
        let br = face(t, &[k(1.0, 0.0, 0.0), k(2.0, 0.0, 0.0), k(2.0, 1.0, 0.0), k(1.0, 1.0, 0.0)], down)?;
        let tl = face(t, &[k(0.0, 0.0, 1.0), k(xt, 0.0, 1.0), k(xt, 1.0, 1.0), k(0.0, 1.0, 1.0)], up)?;
        let tr = face(t, &[k(xt, 0.0, 1.0), k(2.0, 0.0, 1.0), k(2.0, 1.0, 1.0), k(xt, 1.0, 1.0)], up)?;
        let wall = |y: f64| [k(0.0, y, 0.0), k(1.0, y, 0.0), k(2.0, y, 0.0), k(2.0, y, 1.0), k(xt, y, 1.0), k(0.0, y, 1.0)];
        let side = |x: f64| [k(x, 0.0, 0.0), k(x, 1.0, 0.0), k(x, 1.0, 1.0), k(x, 0.0, 1.0)];
        let uses = [
            bl,
            br,
            tl,
            tr,
            face(t, &wall(0.0), front)?,
            face(t, &wall(1.0), back)?,
            face(t, &side(0.0), left)?,
            face(t, &side(2.0), right)?,
        ];
        let specs: Vec<FaceUseSpec> = uses.iter().map(|(f, s)| FaceUseSpec { face: *f, side: *s }).collect();
        let volume = t.make_volume(&[ShellSpec { kind: ShellKind::Outer, uses: &specs }])?;
        t.make_body(&[volume])?;
        let mut counts = Vec::new();
        for (kk, e) in &edges {
            let (a, b) = (pts[&kk.0], pts[&kk.1]);
            counts.push((
                *e,
                if (a.z - b.z).abs() > 0.5 {
                    LAYERS
                } else if (a.x - b.x).abs() < 1e-9 {
                    3
                } else {
                    2
                },
            ));
        }
        let ek = |a: Key, b: Key| edges[&(a.min(b), a.max(b))];
        Ok(NearBox {
            topo: CellComplex::new(),
            volume,
            bottom: [bl.0, br.0],
            top: [tl.0, tr.0],
            counts,
            top_cut: ek(k(xt, 0.0, 1.0), k(xt, 1.0, 1.0)),
            left_pieces: [ek(k(0.0, 0.0, 0.0), k(1.0, 0.0, 0.0)), ek(k(0.0, 0.0, 1.0), k(xt, 0.0, 1.0))],
        })
    })
    .expect("fixture");
    NearBox { topo, ..out }
}

fn intent_of(b: &NearBox) -> MeshIntent {
    intent_with(b, serde_json::json!({ "source": b.bottom, "target": b.top }))
}

fn intent_with(b: &NearBox, params: serde_json::Value) -> MeshIntent {
    let mut it = MeshIntent::default();
    for (e, n) in &b.counts {
        it.set_intervals(*e, Firm::hard(IntervalRequest::Count(*n)));
    }
    it.set_scheme(b.volume, SchemeChoice::with_params("sweep", params, Firmness::Hard));
    for f in b.bottom {
        it.set_scheme(f, SchemeChoice::new("map", Firmness::Hard));
    }
    it
}

fn plan(b: &NearBox) -> sm_scheme_api::Result<Plan> {
    plan_only(&registry(), &b.topo, &Model::new(), &[b.volume], &intent_of(b))
}

#[test]
fn a_near_pair_is_a_morph_and_its_curve_copies_are_morphs_where_their_ends_move() {
    let eps = 0.05;
    let b = build(eps);
    let p = plan(&b).unwrap_or_else(|e| panic!("{e}"));
    let faces: Vec<_> = p.problem.copies.iter().filter(|c| matches!(c.item.target, Target::Surface(_))).collect();
    assert_eq!(faces.len(), 2);
    for c in &faces {
        let CopyFit::Morph { max_shift, .. } = c.item.fit.clone() else { panic!("{:?}", c.item.fit) };
        assert!((max_shift - eps).abs() < 1e-12, "{max_shift}");
    }
    // A curve copy whose ends do not move is exact; the pieces under the cut and the cut itself move by eps.
    let edge = |e: EntityId| p.problem.copies.iter().find(|c| c.item.target == Target::Curve(e));
    let piece = edge(b.left_pieces[1]).expect("piece copy");
    assert!(matches!(&piece.item.fit, CopyFit::Morph { max_shift, .. } if (max_shift - eps).abs() < 1e-12), "{:?}", piece.item.fit);
    let cut = edge(b.top_cut).expect("cut copy");
    assert!(matches!(&cut.item.fit, CopyFit::Morph { max_shift, .. } if (max_shift - eps).abs() < 1e-12), "{:?}", cut.item.fit);
    let exact = p.problem.copies.iter().filter(|c| matches!(c.item.target, Target::Curve(_)) && c.item.fit.is_exact()).count();
    assert!(exact >= 2, "the edges on x = 0 and x = 2 copy exactly ({exact})");
    // Members whose path holds a morph carry its shift.
    assert!(p.copies.iter().flat_map(|c| &c.members).any(|m| (m.max_shift - eps).abs() < 1e-12));
    assert!(p.copies.iter().flat_map(|c| &c.members).all(|m| m.max_shift == 0.0 || (m.max_shift - eps).abs() < 1e-12));
}

/// Coordinates of every vertex of a mesh.
fn coords(m: &dyn MeshRead) -> Vec<[f64; 3]> {
    let c = m.coords();
    (0..c.x.len()).map(|i| [c.x[i], c.y[i], c.z[i]]).collect()
}

#[test]
fn a_near_box_meshes_with_its_volume_its_nodes_on_its_own_cut_and_a_bounded_shift() {
    let eps = 0.05;
    let b = build(eps);
    let out = mesh_with(&registry(), &b.topo, &Model::new(), &[b.volume], &intent_of(&b), &Sequential).unwrap_or_else(|e| panic!("{e}"));
    let m = &out.finished.mesh;
    assert!(validate(m).is_empty(), "{:?}", validate(m));
    // 2 fine faces of 2 x 3 quads, 3 layers: hexes, and the volume of the box.
    assert_eq!(m.count(MeshEntityKind::Cell), 2 * 2 * 3 * LAYERS as usize);
    let (vol, least) = hex_gauss_volume(m);
    assert!((vol - 2.0).abs() < 1e-12 && least > 0.0, "{vol} {least}");
    let all = coords(m);
    // The top cut: its four nodes are on x = 1 + eps (the own curve), to rounding, not to the shift.
    let on_cut: Vec<&[f64; 3]> = all.iter().filter(|p| (p[2] - 1.0).abs() < 1e-12 && (p[0] - (1.0 + eps)).abs() < 1e-12).collect();
    assert_eq!(on_cut.len(), 4, "{on_cut:?}");
    // The bottom cut stays at x = 1.
    assert_eq!(all.iter().filter(|p| p[2].abs() < 1e-12 && (p[0] - 1.0).abs() < 1e-12).count(), 4);
    // The middle nodes of the top edges of the left face keep their fraction on the longer edge.
    for y in [0.0, 1.0] {
        assert!(
            all.iter().any(|p| (p[2] - 1.0).abs() < 1e-12 && (p[1] - y).abs() < 1e-12 && (p[0] - 0.5 * (1.0 + eps)).abs() < 1e-12),
            "no middle node at y = {y}"
        );
    }
    // The interior nodes of the top-left face move by less than the boundary does (a convex average of it).
    let inner: Vec<&[f64; 3]> =
        all.iter().filter(|p| (p[2] - 1.0).abs() < 1e-12 && p[1] > 1e-9 && p[1] < 1.0 - 1e-9 && p[0] > 0.25 && p[0] < 0.75).collect();
    assert_eq!(inner.len(), 2);
    for p in inner {
        let shift = p[0] - 0.5;
        assert!(shift > 0.0 && shift < eps, "interior shift {shift} not in (0, {eps})");
    }
    // The top cap's left face has the area of its own outline: 1 + eps.
    let c = m.coords();
    let area: f64 = (0..m.count(MeshEntityKind::Face))
        .map(sm_mesh_api::FaceIx::new)
        .filter(|f| m.face_vertices(*f).len() == 4 && m.face_vertices(*f).iter().all(|v| (c.z[v.get()] - 1.0).abs() < 1e-12))
        .map(|f| {
            let v: Vec<[f64; 3]> = m.face_vertices(f).iter().map(|v| [c.x[v.get()], c.y[v.get()], 0.0]).collect();
            // Shoelace over the quad.
            (0..4).map(|i| v[i][0] * v[(i + 1) % 4][1] - v[(i + 1) % 4][0] * v[i][1]).sum::<f64>().abs() * 0.5
        })
        .sum();
    assert!((area - 2.0).abs() < 1e-12, "area of the top cap {area}");
    assert_eq!(vertex_point(&b.topo, b.topo.edge_ends(b.top_cut).expect("ends").0).expect("p").x, 1.0 + eps);
}

#[test]
fn the_morph_is_the_same_on_one_thread_and_on_four() {
    let b = build(0.05);
    let one = mesh_with(&registry(), &b.topo, &Model::new(), &[b.volume], &intent_of(&b), &Sequential).unwrap_or_else(|e| panic!("{e}"));
    let four =
        mesh_with(&registry(), &b.topo, &Model::new(), &[b.volume], &intent_of(&b), &ScopedThreads(4)).unwrap_or_else(|e| panic!("{e}"));
    let again = mesh_with(&registry(), &b.topo, &Model::new(), &[b.volume], &intent_of(&b), &Sequential).unwrap_or_else(|e| panic!("{e}"));
    let bits = |m: &dyn MeshRead| -> Vec<[u64; 3]> { coords(m).iter().map(|p| [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()]).collect() };
    assert_eq!(bits(&one.finished.mesh), bits(&four.finished.mesh));
    assert_eq!(bits(&one.finished.mesh), bits(&again.finished.mesh));
}

/// Just inside the limit (`eps = 0.09`, limit `0.1 (1 - eps) = 0.091`) the pair is merged; just beyond it
/// (`eps = 0.092`) it is refused and the message names both distances.
#[test]
fn a_pair_just_beyond_the_limit_is_refused_with_the_two_distances() {
    plan(&build(0.09)).unwrap_or_else(|e| panic!("inside the limit: {e}"));
    let err = plan(&build(0.092)).expect_err("beyond the limit").to_string();
    assert!(err.contains("near limit"), "{err}");
    assert!(err.contains("9.200e-2"), "the distance of the pair: {err}");
    assert!(err.contains("9.080e-2"), "the limit 0.1 (1 - 0.092): {err}");
}

/// A pair that is not near at all names the distances too.
#[test]
fn a_far_pair_is_refused_naming_both_distances() {
    let err = plan(&build(0.4)).expect_err("far").to_string();
    assert!(err.contains("near limit") && err.contains("4.000e-1"), "{err}");
}

/// The even spread (ruling F24 item 6): the interior nodes of the top-left face sit at `x = 1/2` on the bottom and at
/// `1/2 + eps/2` on the top (they keep their fraction of the longer edge); every layer between takes up its share, so
/// layer `l` of `LAYERS` is at `1/2 + (l / LAYERS) eps/2` to rounding, and the heights are those of the layers.
#[test]
fn the_shift_is_spread_evenly_over_the_layers_of_a_near_box() {
    let eps = 0.05;
    let b = build(eps);
    let on = intent_with(&b, serde_json::json!({ "source": b.bottom, "target": b.top, "spread": true }));
    let out = mesh_with(&registry(), &b.topo, &Model::new(), &[b.volume], &on, &Sequential).unwrap_or_else(|e| panic!("{e}"));
    let m = &out.finished.mesh;
    assert!(validate(m).is_empty(), "{:?}", validate(m));
    let all = coords(m);
    // The top ends, at y below and above 1/2: the morph puts them at 1/2 + eps/2 to the accuracy of its fit.
    let mut top = [0.0; 2];
    for p in all.iter().filter(|p| (p[2] - 1.0).abs() < 1e-12 && p[1] > 1e-9 && p[1] < 1.0 - 1e-9 && p[0] > 0.25 && p[0] < 0.75) {
        top[(p[1] > 0.5) as usize] = p[0];
        assert!((p[0] - (0.5 + eps / 2.0)).abs() < 1e-9, "{p:?}");
    }
    let mut seen = 0;
    for l in 0..=LAYERS {
        let z = f64::from(l) / f64::from(LAYERS);
        let col: Vec<&[f64; 3]> =
            all.iter().filter(|p| (p[2] - z).abs() < 1e-12 && p[1] > 1e-9 && p[1] < 1.0 - 1e-9 && p[0] > 0.25 && p[0] < 0.75).collect();
        assert_eq!(col.len(), 2, "layer {l}: {col:?}");
        for p in col {
            // Linear in the node's own height (the layer heights come from the placement, to 1e-12).
            let (x0, x1) = (0.5, top[(p[1] > 0.5) as usize]);
            let want = x0 + p[2] * (x1 - x0);
            assert!((p[0] - want).abs() < 2e-16, "layer {l}: x {} against {want}", p[0]);
            seen += 1;
        }
    }
    assert_eq!(seen, 2 * (LAYERS as usize + 1));
}

/// The spread is off by default and an explicit setting is recorded; either setting keeps the cells and the volume.
#[test]
fn the_spread_is_off_by_default_and_an_explicit_setting_is_recorded() {
    let b = build(0.05);
    let on_intent = intent_with(&b, serde_json::json!({ "source": b.bottom, "target": b.top, "spread": true }));
    let on = mesh_with(&registry(), &b.topo, &Model::new(), &[b.volume], &on_intent, &Sequential).unwrap_or_else(|e| panic!("{e}"));
    let off_intent = intent_of(&b);
    let off = mesh_with(&registry(), &b.topo, &Model::new(), &[b.volume], &off_intent, &Sequential).unwrap_or_else(|e| panic!("{e}"));
    assert!(validate(&off.finished.mesh).is_empty());
    assert_eq!(on.finished.mesh.count(MeshEntityKind::Cell), off.finished.mesh.count(MeshEntityKind::Cell));
    // Both meshes keep the volume of the box; the spread moves interior nodes only, in their column.
    let (v_on, _) = hex_gauss_volume(&on.finished.mesh);
    let (v_off, _) = hex_gauss_volume(&off.finished.mesh);
    assert!((v_on - 2.0).abs() < 1e-12 && (v_off - 2.0).abs() < 1e-12, "{v_on} {v_off}");
    // The default is off (the never-worse condition of F24 item 6 fails, w613-spread.md) and is not serialised, so no
    // recorded parameter set changes; an explicit `true` is.
    let p = sm_scheme_sweep::SweepParams::default();
    assert!(!p.spread && !serde_json::to_string(&p).expect("json").contains("spread"));
    let q = sm_scheme_sweep::SweepParams { spread: true, ..p };
    assert!(serde_json::to_string(&q).expect("json").contains("\"spread\":true"));
}
