//! One shared subdivision of the element walls of a reusable lattice (W6-BL-26).
//!
//! The prototype of a universe is cut by itself, so the order in which its pieces are cut decides
//! where its wall faces carry extra vertices (a strap plane meeting the box wall splits the edge on
//! one wall and not on the opposite one). A prototype and its translate then hold faces with the
//! same footprint but different edge subdivisions, and `merge` refuses them as overlapping
//! without matching boundaries. The flat partition has no such split because the neighbour's
//! pieces are cut by the same planes.
//!
//! The fix is made before the copies. The vertices of all the walls of all the prototypes, and
//! of the opposite walls (mapped by the lattice translation), are collected in element-local
//! coordinates; every wall edge that has one of them in its interior is split there. Walls that
//! already agree are not touched. Two walls whose footprints differ (another face layout, not
//! another subdivision) stay different and are still refused by `merge`.

use sm_core::{EntityId, Point3};
use sm_geom_api::{CurveDef, SurfaceDef};
use sm_layer_api::TopoHost;
use sm_topo_api::{Carrier, TopologyViewExt};

use crate::error::CsgbrepError;

/// One prototype of a lattice: its element box and its volumes.
#[derive(Clone, Copy, Debug)]
pub struct WallProto<'a> {
    /// Lower corner of the element box.
    pub lo: [f64; 3],
    /// Upper corner of the element box.
    pub hi: [f64; 3],
    /// The volumes of the element.
    pub volumes: &'a [EntityId],
}

/// A straight wall edge with its end points in the edge's own direction.
#[derive(Clone, Copy, Debug)]
struct Seg {
    edge: EntityId,
    a: [f64; 3],
    b: [f64; 3],
}

fn point_of(topo: &dyn TopoHost, v: EntityId) -> Option<[f64; 3]> {
    match topo.carrier(v) {
        Carrier::Point(q) => Some([q.x, q.y, q.z]),
        _ => None,
    }
}

/// The axis (0, 1, 2) a plane of unit axis-aligned normal `n` is perpendicular to.
fn plane_axis(n: [f64; 3]) -> Option<usize> {
    (0..3).find(|&i| (n[i].abs() - 1.0).abs() < 1e-9 && n[(i + 1) % 3].abs() < 1e-9 && n[(i + 2) % 3].abs() < 1e-9)
}

/// The walls of one prototype: its faces lying on a side plane of the element box, with the
/// `(axis, upper)` of the plane, for the axes in `active`.
fn wall_faces(topo: &dyn TopoHost, p: &WallProto<'_>, active: [bool; 3], tol: f64) -> Vec<(EntityId, usize, bool)> {
    let mut out = Vec::new();
    for &v in p.volumes {
        for &f in topo.volume_faces(v) {
            let Carrier::Surface(sc) = topo.carrier(f) else { continue };
            let Some(SurfaceDef::Plane(pl)) = topo.shapes().surface_def(sc.surface) else { continue };
            let Some(a) = plane_axis([pl.frame.z.x, pl.frame.z.y, pl.frame.z.z]) else { continue };
            if !active[a] {
                continue;
            }
            let c = [pl.frame.origin.x, pl.frame.origin.y, pl.frame.origin.z][a];
            if (c - p.lo[a]).abs() <= tol {
                out.push((f, a, false));
            } else if (c - p.hi[a]).abs() <= tol {
                out.push((f, a, true));
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// True when `p` lies in the interior of the segment (farther than `tol` from both ends).
fn inside(s: &Seg, p: [f64; 3], tol: f64) -> bool {
    let d = [0, 1, 2].map(|i| s.b[i] - s.a[i]);
    let len2: f64 = d.iter().map(|x| x * x).sum();
    if len2 <= tol * tol {
        return false;
    }
    let t = [0, 1, 2].map(|i| (p[i] - s.a[i]) * d[i]).iter().sum::<f64>() / len2;
    let len = len2.sqrt();
    if t * len <= tol || (1.0 - t) * len <= tol {
        return false;
    }
    (0..3).all(|i| (s.a[i] + t * d[i] - p[i]).abs() <= tol)
}

/// Give the walls of the prototypes one shared subdivision. `pitch` is the element size per axis
/// (0 where the lattice is unbounded) and `dims` the slot counts: only an axis with more than one
/// slot and a pitch equal to the prototype's box extent has walls that meet a neighbour. Returns
/// the number of edge splits (0 when the walls already agree).
///
/// Deterministic: the points are sorted and merged with the model tolerance, prototypes and
/// edges are visited in the order given and in ascending id order.
pub fn share_walls(topo: &mut dyn TopoHost, pitch: [f64; 3], dims: [u32; 3], protos: &[WallProto<'_>]) -> Result<usize, CsgbrepError> {
    let tol = 10.0 * topo.tolerance().linear;
    let finite = |v: &[f64; 3]| v.iter().all(|x| x.is_finite());
    if !finite(&pitch) || protos.iter().any(|p| !finite(&p.lo) || !finite(&p.hi)) {
        return Err(CsgbrepError::Invalid("lattice wall sharing: a prototype box or the pitch has a non-finite bound".into()));
    }
    let mut walls: Vec<Vec<(EntityId, usize, bool)>> = Vec::new();
    // Element-local points of every wall vertex and of its image on the opposite wall.
    let mut points: Vec<[f64; 3]> = Vec::new();
    for p in protos {
        let active = [0, 1, 2].map(|a| dims[a] > 1 && pitch[a] > 0.0 && ((p.hi[a] - p.lo[a]) - pitch[a]).abs() <= tol);
        let faces = if active.iter().any(|&x| x) { wall_faces(&*topo, p, active, tol) } else { Vec::new() };
        for &(f, _, _) in &faces {
            for c in topo.coedges(f) {
                let Some((s, e)) = topo.edge_ends(c.key.edge) else { continue };
                for v in [s, e] {
                    let Some(q) = point_of(&*topo, v) else { continue };
                    let r = [0, 1, 2].map(|i| q[i] - p.lo[i]);
                    points.push(r);
                    // Axes on whose wall the point lies; its images are the flips of every non-empty
                    // subset of them (a corner edge is shared by up to four elements, a corner by eight).
                    let on: Vec<usize> = (0..3).filter(|&a| active[a] && (r[a].abs() <= tol || (r[a] - pitch[a]).abs() <= tol)).collect();
                    for mask in 1..(1usize << on.len()) {
                        let mut m = r;
                        for (k, &a) in on.iter().enumerate() {
                            if mask >> k & 1 == 1 {
                                m[a] = if r[a].abs() <= tol { pitch[a] } else { 0.0 };
                            }
                        }
                        points.push(m);
                    }
                }
            }
        }
        walls.push(faces);
    }
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])).then(a[2].total_cmp(&b[2])));
    let mut keep: Vec<[f64; 3]> = Vec::new();
    // `points` is sorted by x, so only the kept points within `tol` in x can match: scan back from the end.
    for q in points {
        let dup = keep.iter().rev().take_while(|k| q[0] - k[0] <= tol).any(|k| (0..3).all(|i| (k[i] - q[i]).abs() <= tol));
        if !dup {
            keep.push(q);
        }
    }

    let mut splits = 0;
    for (p, faces) in protos.iter().zip(&walls) {
        // The straight wall edges, ascending by id.
        let mut ids: Vec<EntityId> = faces.iter().flat_map(|&(f, _, _)| topo.coedges(f).map(|c| c.key.edge).collect::<Vec<_>>()).collect();
        ids.sort_unstable();
        ids.dedup();
        let mut segs: Vec<Seg> = Vec::new();
        for e in ids {
            let line = match topo.carrier(e) {
                Carrier::Curve(cc) => matches!(topo.shapes().curve_def(cc.curve), Some(CurveDef::Line(_))),
                _ => true,
            };
            let Some((s, t)) = topo.edge_ends(e) else { continue };
            if let (true, Some(a), Some(b)) = (line, point_of(&*topo, s), point_of(&*topo, t)) {
                segs.push(Seg { edge: e, a, b });
            }
        }
        for q in &keep {
            let at = [0, 1, 2].map(|i| p.lo[i] + q[i]);
            let Some(i) = segs.iter().position(|s| inside(s, at, tol)) else { continue };
            let s = segs[i];
            // The point of the edge nearest to `at`, and its curve parameter.
            let (pt, param) = match topo.carrier(s.edge) {
                Carrier::Curve(cc) => {
                    let Some(c) = topo.shapes().curve(cc.curve) else { continue };
                    let Ok(pr) = c.project(Point3::new(at[0], at[1], at[2]), None) else { continue };
                    (pr.point, pr.t)
                }
                // No carrier: a straight edge between its vertices; the parameter is ignored by the split.
                Carrier::None => {
                    let d = [0, 1, 2].map(|i| s.b[i] - s.a[i]);
                    let t = [0, 1, 2].map(|i| (at[i] - s.a[i]) * d[i]).iter().sum::<f64>() / d.iter().map(|x| x * x).sum::<f64>();
                    (Point3::new(at[0], at[1], at[2]), t)
                }
                other => {
                    return Err(CsgbrepError::Invalid(format!(
                        "lattice wall edge {} has a {} carrier and cannot be subdivided",
                        s.edge,
                        match other {
                            Carrier::Composite(_) => "composite",
                            _ => "non-curve",
                        }
                    )));
                }
            };
            let split = |e: sm_topo_api::TopoError| CsgbrepError::Invalid(format!("splitting a lattice wall edge: {e}"));
            let v = topo.make_vertex(pt).map_err(split)?;
            let [e1, e2] = topo.split_edge(s.edge, v, param).map_err(split)?;
            let m = [pt.x, pt.y, pt.z];
            segs[i] = Seg { edge: e1, a: s.a, b: m };
            segs.insert(i + 1, Seg { edge: e2, a: m, b: s.b });
            splits += 1;
        }
    }
    Ok(splits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_topo::TopoStore;
    use sm_topo_api::*;
    use sm_geom_api::{GeomAppend, GeomStore, ModelTolerance, PCurve};
    use smallvec::SmallVec;
    use sm_topo_api::{Dim, OpId, TopologyEdit, TopologyView, fixtures::brick};

    /// The edge of `t` whose end points are `a` and `b` (either order).
    fn edge_between(t: &TopoStore, a: [f64; 3], b: [f64; 3]) -> EntityId {
        let near = |p: [f64; 3], q: [f64; 3]| (0..3).all(|i| (p[i] - q[i]).abs() < 1e-12);
        t.cells(Dim::Edge)
            .iter()
            .copied()
            .find(|&e| {
                let (s, f) = t.edge_ends(e).unwrap();
                let (s, f) = (point_of(t, s).unwrap(), point_of(t, f).unwrap());
                (near(s, a) && near(f, b)) || (near(s, b) && near(f, a))
            })
            .expect("edge")
    }

    fn split_at(t: &mut TopoStore, e: EntityId, at: [f64; 3]) {
        let Carrier::Curve(cc) = t.carrier(e).clone() else { panic!("no curve") };
        let c = t.shapes().curve(cc.curve).unwrap();
        let pr = c.project(Point3::new(at[0], at[1], at[2]), None).unwrap();
        let v = t.make_vertex(pr.point).unwrap();
        t.split_edge(e, v, pr.t).unwrap();
    }

    fn vertex_count(t: &TopoStore, vol: EntityId) -> usize {
        let mut vs = std::collections::BTreeSet::new();
        for &f in t.volume_faces(vol) {
            for c in t.coedges(f) {
                let (s, e) = t.edge_ends(c.key.edge).unwrap();
                vs.insert(s);
                vs.insert(e);
            }
        }
        vs.len()
    }

    /// Two unit elements, one with a vertex on its x = 1 wall at y = 0.3 and the other with one on its
    /// x = 0 wall at y = 0.7: afterwards every wall edge of both has both vertices, and a second call
    /// finds nothing to split.
    #[test]
    fn the_walls_of_two_elements_get_one_subdivision() {
        let mut t = TopoStore::new();
        t.begin_op(OpId(1)).unwrap();
        let a = brick(&mut t, Point3::new(0.0, 0.0, 0.0), [1.0, 1.0, 1.0]).unwrap();
        let b = brick(&mut t, Point3::new(5.0, 0.0, 0.0), [1.0, 1.0, 1.0]).unwrap();
        let ea = edge_between(&t, [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]);
        split_at(&mut t, ea, [1.0, 0.3, 0.0]);
        let eb = edge_between(&t, [5.0, 0.0, 1.0], [5.0, 1.0, 1.0]);
        split_at(&mut t, eb, [5.0, 0.7, 1.0]);
        assert_eq!((vertex_count(&t, a.volume), vertex_count(&t, b.volume)), (9, 9));
        let protos = [
            WallProto { lo: [0.0; 3], hi: [1.0; 3], volumes: &[a.volume] },
            WallProto { lo: [5.0, 0.0, 0.0], hi: [6.0, 1.0, 1.0], volumes: &[b.volume] },
        ];
        // An axis with one slot has no neighbour: nothing is split.
        assert_eq!(share_walls(&mut t, [1.0; 3], [1, 1, 1], &protos).unwrap(), 0);
        // The four points (1, .3, 0), (0, .3, 0), (0, .7, 1), (1, .7, 1): each element lacks three.
        let n = share_walls(&mut t, [1.0; 3], [2, 1, 1], &protos).unwrap();
        assert_eq!(n, 6);
        assert_eq!((vertex_count(&t, a.volume), vertex_count(&t, b.volume)), (12, 12));
        assert_eq!(share_walls(&mut t, [1.0; 3], [2, 1, 1], &protos).unwrap(), 0);
    }

    /// A split on a corner edge of one element must reach the corner edge of the diagonal neighbour
    /// of a 2x2 lattice: (0,0,z) has the images (1,0,z), (0,1,z) and (1,1,z).
    #[test]
    fn a_corner_edge_split_reaches_the_diagonal_corner() {
        let mut t = TopoStore::new();
        t.begin_op(OpId(1)).unwrap();
        let a = brick(&mut t, Point3::new(0.0, 0.0, 0.0), [1.0, 1.0, 1.0]).unwrap();
        let e = edge_between(&t, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        split_at(&mut t, e, [0.0, 0.0, 0.5]);
        assert_eq!(vertex_count(&t, a.volume), 9);
        let protos = [WallProto { lo: [0.0; 3], hi: [1.0; 3], volumes: &[a.volume] }];
        let n = share_walls(&mut t, [1.0; 3], [2, 2, 1], &protos).unwrap();
        // The other three z-edges of the brick are split at z = 0.5, including the (1,1) one.
        assert_eq!(n, 3);
        assert_eq!(vertex_count(&t, a.volume), 12);
        let e11 = edge_between(&t, [1.0, 1.0, 0.0], [1.0, 1.0, 0.5]);
        assert!(t.edge_ends(e11).is_some());
        assert_eq!(share_walls(&mut t, [1.0; 3], [2, 2, 1], &protos).unwrap(), 0);
    }

    /// A wall edge without a carrier is split where the point is: the halves meet at y = 0.3.
    /// The split ignores the parameter for such an edge, so this checks the point; it does not
    /// tell the old code (parameter 0.5) from the new, which pass alike.
    #[test]
    fn a_carrierless_wall_edge_is_split_at_the_point() {
        let mut t = TopoStore::new();
        t.begin_op(OpId(1)).unwrap();
        let a = brick(&mut t, Point3::new(0.0, 0.0, 0.0), [1.0, 1.0, 1.0]).unwrap();
        let b = brick(&mut t, Point3::new(5.0, 0.0, 0.0), [1.0, 1.0, 1.0]).unwrap();
        let eb = edge_between(&t, [5.0, 0.0, 0.0], [5.0, 1.0, 0.0]);
        split_at(&mut t, eb, [5.0, 0.3, 0.0]);
        let ea = edge_between(&t, [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]);
        t.set_carrier(ea, Carrier::None).unwrap();
        let protos = [
            WallProto { lo: [0.0; 3], hi: [1.0; 3], volumes: &[a.volume] },
            WallProto { lo: [5.0, 0.0, 0.0], hi: [6.0, 1.0, 1.0], volumes: &[b.volume] },
        ];
        // The point (0.3 on y) reaches the x = 1 wall of A (image of B's x = 0 vertex) and A's x = 0 wall.
        assert!(share_walls(&mut t, [1.0; 3], [2, 1, 1], &protos).unwrap() >= 2);
        // The halves meet at (1, 0.3, 0).
        let lo = edge_between(&t, [1.0, 0.0, 0.0], [1.0, 0.3, 0.0]);
        let hi = edge_between(&t, [1.0, 0.3, 0.0], [1.0, 1.0, 0.0]);
        assert_ne!(lo, hi);
        assert_eq!(share_walls(&mut t, [1.0; 3], [2, 1, 1], &protos).unwrap(), 0);
    }

    /// A non-finite bound or pitch is an error, not a silent no-op.
    #[test]
    fn a_non_finite_bound_is_an_error() {
        let mut t = TopoStore::new();
        t.begin_op(OpId(1)).unwrap();
        let a = brick(&mut t, Point3::new(0.0, 0.0, 0.0), [1.0, 1.0, 1.0]).unwrap();
        let ok = WallProto { lo: [0.0; 3], hi: [1.0; 3], volumes: &[a.volume] };
        let bad_hi = WallProto { hi: [1.0, f64::NAN, 1.0], ..ok };
        let bad_lo = WallProto { lo: [f64::NEG_INFINITY, 0.0, 0.0], ..ok };
        for p in [bad_hi, bad_lo] {
            assert!(matches!(share_walls(&mut t, [1.0; 3], [2, 1, 1], &[p]), Err(CsgbrepError::Invalid(_))));
        }
        assert!(matches!(share_walls(&mut t, [f64::NAN, 1.0, 1.0], [2, 1, 1], &[ok]), Err(CsgbrepError::Invalid(_))));
    }

    /// A wall edge with a composite carrier cannot be subdivided: an error, not a wrong split.
    #[test]
    fn a_composite_wall_edge_is_refused() {
        let mut t = TopoStore::new();
        t.begin_op(OpId(1)).unwrap();
        let a = brick(&mut t, Point3::new(0.0, 0.0, 0.0), [1.0, 1.0, 1.0]).unwrap();
        let b = brick(&mut t, Point3::new(5.0, 0.0, 0.0), [1.0, 1.0, 1.0]).unwrap();
        let eb = edge_between(&t, [5.0, 0.0, 0.0], [5.0, 1.0, 0.0]);
        split_at(&mut t, eb, [5.0, 0.3, 0.0]);
        let ea = edge_between(&t, [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]);
        let mut host = CompositeHost(t, ea, Carrier::Composite([ea].into_iter().collect()));
        let protos = [
            WallProto { lo: [0.0; 3], hi: [1.0; 3], volumes: &[a.volume] },
            WallProto { lo: [5.0, 0.0, 0.0], hi: [6.0, 1.0, 1.0], volumes: &[b.volume] },
        ];
        let err = share_walls(&mut host, [1.0; 3], [2, 1, 1], &protos).unwrap_err();
        assert!(matches!(&err, CsgbrepError::Invalid(m) if m.contains("composite carrier")), "{err}");
    }

    /// A host whose edge `.1` reports the carrier `.2` (a `TopoStore` refuses to set a composite one).
    #[derive(Clone)]
    struct CompositeHost(TopoStore, EntityId, Carrier);

    impl TopologyView for CompositeHost {
        fn carrier(&self, id: EntityId) -> &Carrier {
            if id == self.1 { &self.2 } else { self.0.carrier(id) }
        }
        fn tolerance(&self) -> &ModelTolerance {
            self.0.tolerance()
        }
        fn shapes(&self) -> &dyn GeomStore {
            self.0.shapes()
        }
        fn dim_of(&self, id: EntityId) -> Option<Dim> {
            self.0.dim_of(id)
        }
        fn state(&self, id: EntityId) -> Option<EntityState> {
            self.0.state(id)
        }
        fn cells(&self, dim: Dim) -> &[EntityId] {
            self.0.cells(dim)
        }
        fn boundary(&self, id: EntityId) -> &[Incidence] {
            self.0.boundary(id)
        }
        fn coboundary(&self, id: EntityId) -> &[Incidence] {
            self.0.coboundary(id)
        }
        fn flags(&self, id: EntityId) -> CellFlags {
            self.0.flags(id)
        }
        fn pcurve(&self, k: CoedgeKey) -> Option<&PCurve> {
            self.0.pcurve(k)
        }
        fn shell_kind(&self, volume: EntityId, ring: u16) -> Option<ShellKind> {
            self.0.shell_kind(volume, ring)
        }
        fn radial_uses(&self, edge: EntityId) -> &[EdgeUse] {
            self.0.radial_uses(edge)
        }
        fn tolerance_override(&self, id: EntityId) -> Option<f64> {
            self.0.tolerance_override(id)
        }
        fn coincidences(&self) -> &[FacePair] {
            self.0.coincidences()
        }
        fn coincident_faces(&self, f: EntityId) -> &[FacePair] {
            self.0.coincident_faces(f)
        }
        fn lineage(&self) -> &LineageLog {
            self.0.lineage()
        }
        fn born(&self, id: EntityId) -> Option<OpId> {
            self.0.born(id)
        }
        fn revision(&self) -> OpId {
            self.0.revision()
        }
        fn volume_faces(&self, v: EntityId) -> &[EntityId] {
            self.0.volume_faces(v)
        }
        fn face_edges(&self, f: EntityId) -> &[EntityId] {
            self.0.face_edges(f)
        }
    }

    impl TopologyEdit for CompositeHost {
        fn begin_op(&mut self, op: OpId) -> Result<(), TopoError> {
            self.0.begin_op(op)
        }
        fn end_op(&mut self) -> Result<OpSummary, TopoError> {
            self.0.end_op()
        }
        fn abort_op(&mut self) {
            self.0.abort_op()
        }
        fn shapes_mut(&mut self) -> Result<&mut dyn GeomAppend, TopoError> {
            self.0.shapes_mut()
        }
        fn set_model_tolerance(&mut self, tol: ModelTolerance) -> Result<(), TopoError> {
            self.0.set_model_tolerance(tol)
        }
        fn make_vertex(&mut self, p: Point3) -> Result<EntityId, TopoError> {
            self.0.make_vertex(p)
        }
        fn make_edge(&mut self, start: EntityId, end: EntityId, curve: Option<CurveCarrier>) -> Result<EntityId, TopoError> {
            self.0.make_edge(start, end, curve)
        }
        fn make_face(&mut self, loops: &[&[CoedgeSpec]], surface: Option<SurfaceCarrier>) -> Result<EntityId, TopoError> {
            self.0.make_face(loops, surface)
        }
        fn make_volume(&mut self, shells: &[ShellSpec<'_>]) -> Result<EntityId, TopoError> {
            self.0.make_volume(shells)
        }
        fn make_body(&mut self, members: &[EntityId]) -> Result<EntityId, TopoError> {
            self.0.make_body(members)
        }
        fn add_shell(&mut self, volume: EntityId, shell: ShellSpec<'_>) -> Result<u16, TopoError> {
            self.0.add_shell(volume, shell)
        }
        fn add_face_use(&mut self, volume: EntityId, ring: u16, use_: FaceUseSpec) -> Result<(), TopoError> {
            self.0.add_face_use(volume, ring, use_)
        }
        fn remove_face_use(&mut self, volume: EntityId, face: EntityId, side: Side) -> Result<(), TopoError> {
            self.0.remove_face_use(volume, face, side)
        }
        fn embed(&mut self, parent: EntityId, child: EntityId) -> Result<(), TopoError> {
            self.0.embed(parent, child)
        }
        fn unembed(&mut self, parent: EntityId, child: EntityId) -> Result<(), TopoError> {
            self.0.unembed(parent, child)
        }
        fn split_edge(&mut self, edge: EntityId, at: EntityId, param: f64) -> Result<[EntityId; 2], TopoError> {
            self.0.split_edge(edge, at, param)
        }
        fn split_face(&mut self, face: EntityId, cut: FaceCut<'_>, inner: InnerLoopAssign<'_>) -> Result<[EntityId; 2], TopoError> {
            self.0.split_face(face, cut, inner)
        }
        fn split_volume(&mut self, volume: EntityId, cut: &[EntityId], assign: ShellAssign<'_>) -> Result<[EntityId; 2], TopoError> {
            self.0.split_volume(volume, cut, assign)
        }
        fn bridge_loops(&mut self, face: EntityId, edge: EntityId) -> Result<(), TopoError> {
            self.0.bridge_loops(face, edge)
        }
        fn make_inner_loop(&mut self, face: EntityId, lp: &[CoedgeSpec]) -> Result<u16, TopoError> {
            self.0.make_inner_loop(face, lp)
        }
        fn kill_inner_loop(&mut self, face: EntityId, ring: u16) -> Result<(), TopoError> {
            self.0.kill_inner_loop(face, ring)
        }
        fn merge_vertices(&mut self, keep: EntityId, drop: EntityId, max_gap: Option<f64>) -> Result<(), TopoError> {
            self.0.merge_vertices(keep, drop, max_gap)
        }
        fn merge_edges(&mut self, keep: EntityId, drop: EntityId, relative: Sense) -> Result<(), TopoError> {
            self.0.merge_edges(keep, drop, relative)
        }
        fn merge_faces(&mut self, keep: EntityId, drop: EntityId, relative: Sense) -> Result<(), TopoError> {
            self.0.merge_faces(keep, drop, relative)
        }
        fn reverse_face(&mut self, face: EntityId) -> Result<(), TopoError> {
            self.0.reverse_face(face)
        }
        fn kill(&mut self, cell: EntityId) -> Result<(), TopoError> {
            self.0.kill(cell)
        }
        fn kill_cascade(&mut self, cell: EntityId) -> Result<SmallVec<[EntityId; 16]>, TopoError> {
            self.0.kill_cascade(cell)
        }
        fn set_vertex_point(&mut self, v: EntityId, p: Point3) -> Result<(), TopoError> {
            self.0.set_vertex_point(v, p)
        }
        fn set_carrier(&mut self, cell: EntityId, carrier: Carrier) -> Result<(), TopoError> {
            self.0.set_carrier(cell, carrier)
        }
        fn set_pcurve(&mut self, key: CoedgeKey, pcurve: Option<PCurve>) -> Result<(), TopoError> {
            self.0.set_pcurve(key, pcurve)
        }
        fn replace_curve(&mut self, id: EntityId, def: CurveDef) -> Result<(), TopoError> {
            self.0.replace_curve(id, def)
        }
        fn replace_surface(&mut self, id: EntityId, def: SurfaceDef) -> Result<(), TopoError> {
            self.0.replace_surface(id, def)
        }
        fn raise_tolerance(&mut self, cell: EntityId, tol: f64) -> Result<(), TopoError> {
            self.0.raise_tolerance(cell, tol)
        }
        fn set_flags(&mut self, cell: EntityId, flags: CellFlags) -> Result<(), TopoError> {
            self.0.set_flags(cell, flags)
        }
        fn record_coincidence(&mut self, a: EntityId, b: EntityId, status: Coincidence) -> Result<(), TopoError> {
            self.0.record_coincidence(a, b, status)
        }
        fn record_split(&mut self, parent: EntityId, children: &[EntityId]) -> Result<(), TopoError> {
            self.0.record_split(parent, children)
        }
        fn record_generated(&mut self, cell: EntityId, from_surface: EntityId) -> Result<(), TopoError> {
            self.0.record_generated(cell, from_surface)
        }
        fn record_created(&mut self, cell: EntityId) -> Result<(), TopoError> {
            self.0.record_created(cell)
        }
    }
}
