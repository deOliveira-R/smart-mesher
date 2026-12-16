//! Many-to-many sweep of a twisted square prism whose source and target are each split in two
//! by an imprinted chord (H5-SCHEMES): non-planar (bilinear) linking faces, one transform per
//! pair, and `shared_edge_top` on both orientations of the target chord. Also the refusal text
//! for an imprinted line with an interior vertex.

use crate::common;

use common::{hex_gauss_volume, mesh_with, min_scaled_jacobian, registry};
use sm_core::{EntityId, Point3, Vector3};
use sm_geom_api::{CurveDef, Frame, Interval, Line, NurbsSurface, Plane, SurfaceDef};
use sm_mesh_api::{MeshEntityKind, MeshRead, validate};
use sm_model_api::Model;
use sm_scheme_api::{Firm, Firmness, IntervalRequest, MeshIntent, SchemeChoice, Sequential};
use sm_scheme_sweep::discover_column_sets;
use sm_topo_api::fixtures::{FixtureError, with_op};
use sm_topo_api::{
    CellComplex, CoedgeSpec, CurveCarrier, FaceUseSpec, OpId, Sense, ShellKind, ShellSpec, Side, SurfaceCarrier, TopologyEdit, TopologyView,
};

const SIDE: f64 = 2.0;
const H: f64 = 3.0;
const LAYERS: u32 = 4;

struct Twisted {
    topo: CellComplex,
    volume: EntityId,
    source: [EntityId; 2],
    target: [EntityId; 2],
    /// Bottom edges with their interval counts (the chord is last), and the 6 columns.
    bottom_edges: Vec<(EntityId, u32)>,
    columns: Vec<EntityId>,
    /// The imprinted chords at the bottom and the top.
    chords: [EntityId; 2],
}

const F: Sense = Sense::Forward;
const R: Sense = Sense::Reversed;

fn line_edge(t: &mut CellComplex, a: (EntityId, Point3), b: (EntityId, Point3)) -> Result<EntityId, FixtureError> {
    let d = b.1 - a.1;
    let curve = t.shapes_mut()?.add_curve(CurveDef::Line(Line::new(a.1, d)?))?;
    Ok(t.make_edge(a.0, b.0, Some(CurveCarrier { curve, range: Interval::new(0.0, d.norm()), sense: F }))?)
}

fn cs(c: &[(EntityId, Sense)]) -> Vec<CoedgeSpec> {
    c.iter().map(|(edge, sense)| CoedgeSpec { edge: *edge, sense: *sense }).collect()
}

fn face(t: &mut CellComplex, l: &[(EntityId, Sense)], surface: EntityId) -> Result<EntityId, FixtureError> {
    Ok(t.make_face(&[&cs(l)], Some(SurfaceCarrier { surface, sense: F }))?)
}

fn plane(t: &mut CellComplex, z: f64, nz: f64) -> Result<EntityId, FixtureError> {
    let f = Frame::from_z(Point3::new(0.0, 0.0, z), Vector3::new(0.0, 0.0, nz))?;
    Ok(t.shapes_mut()?.add_surface(SurfaceDef::Plane(Plane { frame: f }))?)
}

fn patch(t: &mut CellComplex, ctrl: Vec<Point3>) -> Result<EntityId, FixtureError> {
    let ns = NurbsSurface::new(1, 1, vec![0.0, 0.0, 1.0, 1.0], vec![0.0, 0.0, 1.0, 1.0], 2, 2, ctrl, None)?;
    Ok(t.shapes_mut()?.add_surface(SurfaceDef::Nurbs(ns))?)
}

/// Square of side `SIDE` at `z = 0` and its rotation by `twist` at `z = H`; the midpoints of the
/// edges `v1 v2` and `v3 v0` are joined by a chord on both ends (an imprint, no linking face).
/// `reversed_top`: the target chord is stored from the `v3 v0` midpoint to the `v1 v2` midpoint.
fn twisted_imprinted(twist: f64, reversed_top: bool) -> Twisted {
    let q = 0.5 * SIDE;
    let (c, s) = (twist.cos(), twist.sin());
    // Square corners CCW, then the midpoints m1 (on v1 v2) and m3 (on v3 v0).
    let sq = [(-q, -q), (q, -q), (q, q), (-q, q), (q, 0.0), (-q, 0.0)];
    let bot: Vec<Point3> = sq.iter().map(|p| Point3::new(p.0, p.1, 0.0)).collect();
    let top: Vec<Point3> = sq.iter().map(|p| Point3::new(c * p.0 - s * p.1, s * p.0 + c * p.1, H)).collect();
    let mut topo = CellComplex::new();
    let ids = with_op(&mut topo, OpId(1), |t| {
        let vb: Vec<EntityId> = bot.iter().map(|p| t.make_vertex(*p)).collect::<Result<_, _>>()?;
        let vt: Vec<EntityId> = top.iter().map(|p| t.make_vertex(*p)).collect::<Result<_, _>>()?;
        let (m1, m3) = (4, 5);
        // Boundary pieces in loop order: e0 v0 v1, e1a v1 m1, e1b m1 v2, e2 v2 v3, e3a v3 m3, e3b m3 v0.
        let pieces = [(0, 1), (1, m1), (m1, 2), (2, 3), (3, m3), (m3, 0)];
        let mut eb = Vec::new();
        let mut et = Vec::new();
        for (a, b) in pieces {
            eb.push(line_edge(t, (vb[a], bot[a]), (vb[b], bot[b]))?);
            et.push(line_edge(t, (vt[a], top[a]), (vt[b], top[b]))?);
        }
        let cb = line_edge(t, (vb[m1], bot[m1]), (vb[m3], bot[m3]))?;
        let ct = if reversed_top {
            line_edge(t, (vt[m3], top[m3]), (vt[m1], top[m1]))?
        } else {
            line_edge(t, (vt[m1], top[m1]), (vt[m3], top[m3]))?
        };
        let col: Vec<EntityId> = (0..6).map(|i| line_edge(t, (vb[i], bot[i]), (vt[i], top[i]))).collect::<Result<_, _>>()?;
        let (s_src, s_tgt) = (plane(t, 0.0, -1.0)?, plane(t, H, 1.0)?);
        // Source faces face -z (CCW loops reversed): A = v0 v1 m1 m3, B = m1 v2 v3 m3.
        let src_a = face(t, &[(eb[5], R), (cb, R), (eb[1], R), (eb[0], R)], s_src)?;
        let src_b = face(t, &[(cb, F), (eb[4], R), (eb[3], R), (eb[2], R)], s_src)?;
        let (tc_a, tc_b) = if reversed_top { (R, F) } else { (F, R) };
        let tgt_a = face(t, &[(et[0], F), (et[1], F), (ct, tc_a), (et[5], F)], s_tgt)?;
        let tgt_b = face(t, &[(et[2], F), (et[3], F), (et[4], F), (ct, tc_b)], s_tgt)?;
        // One exact bilinear patch per square edge, shared by the two halves of a split edge.
        let mut p = |a: usize, b: usize| patch(t, vec![bot[a], top[a], bot[b], top[b]]);
        let (p01, p12, p23, p30) = (p(0, 1)?, p(1, 2)?, p(2, 3)?, p(3, 0)?);
        let surfs = [p01, p12, p12, p23, p30, p30];
        let mut all = vec![src_a, src_b, tgt_a, tgt_b];
        for (i, (a, b)) in pieces.into_iter().enumerate() {
            all.push(face(t, &[(eb[i], F), (col[b], F), (et[i], R), (col[a], R)], surfs[i])?);
        }
        let uses: Vec<FaceUseSpec> = all.iter().map(|f| FaceUseSpec { face: *f, side: Side::Left }).collect();
        let volume = t.make_volume(&[ShellSpec { kind: ShellKind::Outer, uses: &uses }])?;
        t.make_body(&[volume])?;
        // Intervals: the chord and the full edges v0 v1, v2 v3 take 3, the half edges 2.
        let counts = [3, 2, 2, 3, 2, 2];
        let bottom_edges: Vec<(EntityId, u32)> = eb.iter().copied().zip(counts).chain([(cb, 3)]).collect();
        Ok((volume, [src_a, src_b], [tgt_a, tgt_b], bottom_edges, col, [cb, ct]))
    })
    .expect("fixture");
    Twisted { topo, volume: ids.0, source: ids.1, target: ids.2, bottom_edges: ids.3, columns: ids.4, chords: ids.5 }
}

fn sweep(f: &Twisted) -> SchemeChoice {
    SchemeChoice::with_params("sweep", serde_json::json!({ "source": f.source, "target": f.target }), Firmness::Hard)
}

fn run(twist: f64, reversed_top: bool) -> sm_scheme_api::Meshed<sm_mesh_api::reference::ReferenceMesh> {
    let f = twisted_imprinted(twist, reversed_top);
    let mut it = MeshIntent::default();
    for (e, n) in &f.bottom_edges {
        it.set_intervals(*e, Firm::hard(IntervalRequest::Count(*n)));
    }
    for e in &f.columns {
        it.set_intervals(*e, Firm::hard(IntervalRequest::Count(LAYERS)));
    }
    it.set_scheme(f.volume, sweep(&f));
    for s in f.source {
        it.set_scheme(s, SchemeChoice::new("map", Firmness::Hard));
    }
    mesh_with(&registry(), &f.topo, &Model::new(), &[f.volume], &it, &Sequential).unwrap_or_else(|e| panic!("{e}"))
}

/// Both chord orientations: all hexes valid with positive Jacobians, the volume equals the
/// twisted prism's closed form `side^2 h (2 + cos twist) / 3` (the chord does not change the solid), the
/// cell count is `2 * 3 * 2 * layers`, and the two orientations give the same node set.
#[test]
fn imprinted_twisted_prism_volume_and_both_chord_orientations() {
    for twist_deg in [0.0f64, 35.0, 90.0] {
        let twist = twist_deg.to_radians();
        let exact = SIDE * SIDE * H * (2.0 + twist.cos()) / 3.0;
        let mut node_sets = Vec::new();
        for reversed in [false, true] {
            let out = run(twist, reversed);
            let m = &out.finished.mesh;
            assert!(validate(m).is_empty(), "twist {twist_deg} reversed {reversed}");
            assert_eq!(m.count(MeshEntityKind::Cell), 2 * 6 * LAYERS as usize);
            let (vol, least) = hex_gauss_volume(m);
            assert!((vol - exact).abs() / exact < 1e-9, "twist {twist_deg} reversed {reversed}: {vol} vs {exact}");
            assert!(least > 0.0 && min_scaled_jacobian(m) > 0.0, "inverted cell: {least}");
            let co = m.coords();
            let mut v: Vec<[i64; 3]> = (0..co.x.len()).map(|i| [co.x[i], co.y[i], co.z[i]].map(|x| (x * 1e9).round() as i64)).collect();
            v.sort_unstable();
            node_sets.push(v);
        }
        assert_eq!(node_sets[0], node_sets[1], "twist {twist_deg}: orientation changes the nodes");
    }
}

/// Split both chords at their midpoint; the new vertices have no linking edge. Returns them
/// (bottom, top).
fn split_chords(f: &mut Twisted) -> [EntityId; 2] {
    let [cb, ct] = f.chords;
    with_op(&mut f.topo, OpId(2), |t| {
        let mut ids = Vec::with_capacity(2);
        for (e, z) in [(cb, 0.0), (ct, H)] {
            let m = t.make_vertex(Point3::new(0.0, 0.0, z))?;
            t.split_edge(e, m, 0.5 * SIDE)?;
            ids.push(m);
        }
        Ok([ids[0], ids[1]])
    })
    .expect("split")
}

/// An imprinted line with an interior vertex whose columns share one translation: the vertex is
/// paired with the target vertex one translation away (it has no vertical edge).
#[test]
fn interior_vertex_on_a_translation_imprint_is_paired_with_its_image() {
    let mut f = twisted_imprinted(0.0, false);
    let [mb, mt] = split_chords(&mut f);
    let faces: Vec<EntityId> = f.topo.volume_faces(f.volume).to_vec();
    let members = vec![(f.volume, faces)];
    let c = discover_column_sets(&f.topo, &members, &f.source, &f.target).expect("paired");
    assert_eq!(c.interior, vec![[mb, mt]]);
    assert_eq!(c.columns.len(), 6, "the six corner columns keep their edges");
    assert!(c.vertex_map(&f.topo).contains(&(mb, mt)));
    assert_eq!(c.pairs().len(), 2);
}

/// With a twist the columns are not one translation: refused with the documented sentence.
#[test]
fn interior_vertex_on_a_twisted_imprint_is_refused_with_a_clear_message() {
    let mut f = twisted_imprinted(0.6, false);
    split_chords(&mut f);
    let faces: Vec<EntityId> = f.topo.volume_faces(f.volume).to_vec();
    let members = vec![(f.volume, faces)];
    let e = discover_column_sets(&f.topo, &members, &f.source, &f.target).expect_err("interior vertex").to_string();
    assert!(e.contains("found 0"), "{e}");
    assert!(e.contains("an imprinted line with an interior vertex is not supported"), "{e}");
    assert!(e.contains("not one translation"), "{e}");
}
