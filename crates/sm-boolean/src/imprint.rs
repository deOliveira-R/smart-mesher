//! `imprint_bodies`: split the faces of bodies along each other's intersections without sharing
//! anything. Each body keeps its own vertices and edges (new ones are created per body), so the
//! bodies stay independent until `merge` makes the coincident cells one.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sm_core::EntityId;
use sm_topo_api::{Coincidence, TopologyEdit, TopologyView, TopologyViewExt};

use crate::arrange;
use crate::bodies;
use crate::error::BooleanError;
use crate::faceclass;
use crate::merge::{MergeKinds, MergeOptions, MergeReport, merge};
use crate::pieces::{self, Other, PairSpec, Share};

/// Options of [`imprint_bodies`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImprintOptions {
    /// Merge the coincident cells after imprinting (Cubit `imprint ... merge`).
    pub merge: bool,
    /// Merge tolerance (see [`MergeOptions::tol`]); used only with `merge`.
    pub tol: Option<f64>,
}

/// What [`imprint_bodies`] produced.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImprintOutcome {
    /// The live fragments of every face that was split, ascending.
    pub faces: Vec<EntityId>,
    /// The live edges created by the imprint, ascending.
    pub edges: Vec<EntityId>,
    /// The merge report when `merge` was requested.
    pub merge: Option<MergeReport>,
}

/// Imprint `bodies` (bodies or volumes, at least two) on each other.
///
/// Every pair of faces of different operands whose surfaces intersect or coincide is cut along
/// the intersection, in each operand separately: the cut edges and their vertices are created
/// once per operand, never shared, and a coplanar overlap becomes the other face's boundary
/// inside this one. Afterwards faces that coincide exactly are recorded
/// `Coincidence::ImprintedNotMerged`. With `o.merge` the coincident vertices, edges and faces are
/// then merged ([`merge`]).
///
/// Runs inside an open operation. The cells are created in a fixed order: operands ascending,
/// within an operand pairs ascending by `(face, face)`, within a pair along the curve parameter.
///
/// # Errors
/// `Unsupported` for operands that are not manifold solids or for geometry the face arrangement
/// cannot express; `Ssi` if two surfaces cannot be intersected; `Topo` if an edit is refused;
/// `ImprintIncomplete` if the result fails its own check: the fragments of a split face must add
/// up to its area, two faces that overlap after the imprint must be the same face (same area),
/// and no body may change volume. The caller rolls the operation back.
pub fn imprint_bodies<E: TopologyEdit + ?Sized>(
    topo: &mut E,
    bodies_in: &[EntityId],
    o: &ImprintOptions,
) -> Result<ImprintOutcome, BooleanError> {
    if bodies_in.len() < 2 {
        return Err(BooleanError::Invalid("imprint needs at least two bodies".into()));
    }
    // One group per operand.
    let mut groups: Vec<Vec<EntityId>> = Vec::new();
    for &b in bodies_in {
        let vols = bodies::volumes_of(&*topo, &[b])?;
        for &v in &vols {
            bodies::check_manifold(&*topo, v)?;
        }
        groups.push(vols);
    }
    let group_faces: Vec<Vec<EntityId>> = groups.iter().map(|g| bodies::faces_of_volumes(&*topo, g)).collect();
    // A face that belongs to two operands is already shared: leave it out.
    let mut owner: BTreeMap<EntityId, Vec<usize>> = BTreeMap::new();
    for (gi, fs) in group_faces.iter().enumerate() {
        for &f in fs {
            owner.entry(f).or_default().push(gi);
        }
    }
    let faces_for: Vec<Vec<EntityId>> = group_faces.iter().map(|fs| fs.iter().copied().filter(|f| owner[f].len() == 1).collect()).collect();
    let tol = *topo.tolerance();
    let mut pairs: Vec<PairSpec> = Vec::new();
    for i in 0..groups.len() {
        for j in (i + 1)..groups.len() {
            for (a, b) in pieces::candidate_pairs(&*topo, &faces_for[i], &faces_for[j], tol.linear_max) {
                pairs.push(PairSpec { a, b: Other::Face(b) });
            }
        }
    }
    let group_of = |f: EntityId| -> usize { owner.get(&f).and_then(|g| g.first()).copied().unwrap_or(0) };
    let computed = pieces::compute(&*topo, &pairs, Share::Private, &group_of, 10.0 * tol.linear_max)?;
    // Measures before the edits, for the outcome check.
    let before = Measures::take(&*topo, &computed.pieces, &groups)?;
    let mut out = ImprintOutcome::default();
    let mut fragments: BTreeMap<EntityId, Vec<EntityId>> = BTreeMap::new();
    for (g, faces) in faces_for.iter().enumerate().take(groups.len()) {
        let ps: Vec<&pieces::Piece> = computed.pieces.iter().filter(|p| p.group == g).collect();
        let applied = arrange::apply(topo, &ps, tol.linear, faces)?;
        out.edges.extend(applied.new_edges.iter().copied());
        fragments.extend(applied.fragments);
    }
    // Outcome check, then record the coincident pairs: fragments that now match exactly.
    let lin = tol.linear;
    let cache = faceclass::FaceCache::new();
    let mut areas = AreaCache::default();
    before.check_split_faces(&*topo, &fragments, &mut areas)?;
    for &(a, b) in &computed.coincident {
        let fa = fragments.get(&a).cloned().unwrap_or_else(|| vec![a]);
        let fb = fragments.get(&b).cloned().unwrap_or_else(|| vec![b]);
        let pa: Vec<Option<sm_core::Point3>> =
            fa.iter().map(|&x| faceclass::interior_point(&*topo, &cache, x)).collect::<Result<_, _>>()?;
        let pb: Vec<Option<sm_core::Point3>> =
            fb.iter().map(|&y| faceclass::interior_point(&*topo, &cache, y)).collect::<Result<_, _>>()?;
        for (&x, px) in fa.iter().zip(&pa) {
            for (&y, py) in fb.iter().zip(&pb) {
                let x_in_y = match px {
                    Some(p) => crate::locate::on_face(&*topo, &cache, y, *p, lin)?,
                    None => false,
                };
                let y_in_x = match py {
                    Some(p) => crate::locate::on_face(&*topo, &cache, x, *p, lin)?,
                    None => false,
                };
                if !(x_in_y || y_in_x) {
                    continue;
                }
                // The faces overlap: after a complete imprint each is the other's piece, so
                // they have the same area. A fragment that lies over a larger or smaller face
                // is a coincidence the imprint did not complete.
                if !areas.close(&*topo, x, y)? {
                    return Err(BooleanError::ImprintIncomplete {
                        entity: x.min(y),
                        detail: "two coplanar or coincident faces overlap but are not the same face after the imprint",
                    });
                }
                if x_in_y && same_boundary(&*topo, x, y, lin) {
                    topo.record_coincidence(x.min(y), x.max(y), Coincidence::ImprintedNotMerged)?;
                }
            }
        }
    }
    before.check_volumes(&*topo)?;
    let mut faces: BTreeSet<EntityId> = BTreeSet::new();
    for v in fragments.values() {
        faces.extend(v.iter().copied());
    }
    let frag_list: Vec<EntityId> = faces.iter().copied().collect();
    crate::pcurves::fix_faces(topo, &frag_list)?;
    if o.merge {
        let mut scope: Vec<EntityId> = Vec::new();
        for g in &groups {
            scope.extend(g.iter().copied());
        }
        let opts = MergeOptions { tol: o.tol, kinds: MergeKinds::default() };
        out.merge = Some(merge(topo, &scope, &[], &opts)?);
    }
    out.faces = faces.into_iter().filter(|f| topo.is_alive(*f)).collect();
    out.edges.sort();
    out.edges.retain(|e| topo.is_alive(*e));
    Ok(out)
}

/// True if the vertex position sets of two faces match within `tol` (the faces are imprinted onto
/// each other).
fn same_boundary<V: TopologyView + ?Sized>(view: &V, x: EntityId, y: EntityId, tol: f64) -> bool {
    let pts = |f: EntityId| -> Vec<sm_core::Point3> {
        let mut v = Vec::new();
        for l in view.loops(f) {
            v.extend(l.entries.iter().filter_map(|e| view.edge_ends(e.cell).and_then(|(s, _)| crate::geo::vertex_point(view, s))));
        }
        v
    };
    let (a, b) = (pts(x), pts(y));
    a.len() == b.len() && a.iter().all(|p| b.iter().any(|q| crate::geo::dist(*p, *q) <= tol))
}

/// Relative agreement of two areas or volumes in the imprint outcome check.
const CHECK_REL: f64 = 1e-6;

fn agree(a: f64, b: f64) -> bool {
    (a - b).abs() <= CHECK_REL * a.abs().max(b.abs())
}

/// Face areas, measured once.
#[derive(Default)]
struct AreaCache(BTreeMap<EntityId, f64>);

impl AreaCache {
    fn area<V: TopologyView + ?Sized>(&mut self, view: &V, f: EntityId) -> Result<f64, BooleanError> {
        if let Some(a) = self.0.get(&f) {
            return Ok(*a);
        }
        let a = view.face_moments(f)?.area;
        self.0.insert(f, a);
        Ok(a)
    }

    fn close<V: TopologyView + ?Sized>(&mut self, view: &V, x: EntityId, y: EntityId) -> Result<bool, BooleanError> {
        Ok(agree(self.area(view, x)?, self.area(view, y)?))
    }
}

/// What the imprint must keep: the area of every face it may split and the volume of every body
/// that holds one.
struct Measures {
    areas: BTreeMap<EntityId, f64>,
    volumes: Vec<(EntityId, f64)>,
}

impl Measures {
    fn take<V: TopologyView + ?Sized>(view: &V, pieces: &[pieces::Piece], groups: &[Vec<EntityId>]) -> Result<Self, BooleanError> {
        let mut faces: BTreeSet<EntityId> = BTreeSet::new();
        let mut active: BTreeSet<usize> = BTreeSet::new();
        for p in pieces {
            faces.extend(p.faces.iter().copied());
            active.insert(p.group);
        }
        // Only the volumes that own a face a piece goes into can change: every other face of the
        // imprint is left as it is, and an edge split inside a neighbouring face moves no
        // boundary integral of a volume that holds none of the faces being cut.
        let volumes: Vec<EntityId> = active
            .into_iter()
            .flat_map(|g| groups[g].iter().copied())
            .filter(|&v| view.volume_faces(v).iter().any(|f| faces.contains(f)))
            .collect();
        Self::of(view, &faces.into_iter().collect::<Vec<_>>(), &volumes)
    }

    fn of<V: TopologyView + ?Sized>(view: &V, faces: &[EntityId], volumes: &[EntityId]) -> Result<Self, BooleanError> {
        let mut areas = BTreeMap::new();
        for &f in faces {
            areas.insert(f, view.face_moments(f)?.area);
        }
        let mut vols = Vec::new();
        for &v in volumes {
            vols.push((v, view.volume_moments(v)?.volume));
        }
        Ok(Self { areas, volumes: vols })
    }

    /// The fragments of every split face add up to the face.
    fn check_split_faces<V: TopologyView + ?Sized>(
        &self,
        view: &V,
        fragments: &BTreeMap<EntityId, Vec<EntityId>>,
        cache: &mut AreaCache,
    ) -> Result<(), BooleanError> {
        for (f, frags) in fragments {
            let Some(&whole) = self.areas.get(f) else { continue };
            let mut sum = 0.0;
            for &x in frags {
                sum += cache.area(view, x)?;
            }
            if !agree(sum, whole) {
                return Err(BooleanError::ImprintIncomplete {
                    entity: *f,
                    detail: "the fragments of a split face do not add up to its area",
                });
            }
        }
        Ok(())
    }

    /// No body changed volume.
    fn check_volumes<V: TopologyView + ?Sized>(&self, view: &V) -> Result<(), BooleanError> {
        for &(v, vol) in &self.volumes {
            if !agree(view.volume_moments(v)?.volume, vol) {
                return Err(BooleanError::ImprintIncomplete { entity: v, detail: "a body changed volume" });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_topo_api::{CellComplex, OpId, fixtures};

    /// A 1 x 2 x 3 brick: the faces have the areas 6, 6, 3, 3, 2, 2.
    fn brick() -> (CellComplex, fixtures::BrickIds) {
        let mut t = CellComplex::new();
        t.begin_op(OpId(1)).unwrap();
        let b = fixtures::brick(&mut t, sm_core::Point3::new(0.0, 0.0, 0.0), [1.0, 2.0, 3.0]).unwrap();
        t.end_op().unwrap();
        (t, b)
    }

    #[test]
    fn split_face_check_fires_on_lost_area_and_passes_on_the_whole() {
        let (t, b) = brick();
        let (f, g) = (b.faces[0], b.faces[2]);
        let m = Measures::of(&t, &[f], &[b.volume]).unwrap();
        let mut c = AreaCache::default();
        // The face "split" into itself (nothing lost) and into a face of another area (lost).
        let whole: BTreeMap<EntityId, Vec<EntityId>> = [(f, vec![f])].into();
        m.check_split_faces(&t, &whole, &mut c).unwrap();
        let lost: BTreeMap<EntityId, Vec<EntityId>> = [(f, vec![g])].into();
        let e = m.check_split_faces(&t, &lost, &mut c).unwrap_err();
        assert!(matches!(e, BooleanError::ImprintIncomplete { entity, .. } if entity == f), "{e}");
        assert!(e.to_string().contains("imprint them pairwise or unite the holed body with its filler first"), "{e}");
    }

    #[test]
    fn volume_check_fires_on_a_changed_volume_and_passes_on_the_same() {
        let (t, b) = brick();
        let m = Measures::of(&t, &[], &[b.volume]).unwrap();
        m.check_volumes(&t).unwrap();
        let stale = Measures { areas: BTreeMap::new(), volumes: vec![(b.volume, 5.0)] };
        let e = stale.check_volumes(&t).unwrap_err();
        assert!(matches!(e, BooleanError::ImprintIncomplete { entity, .. } if entity == b.volume), "{e}");
    }

    fn piece_into(face: EntityId, group: usize) -> pieces::Piece {
        use sm_geom_api::{CurveDef, Interval, Line};
        let line = Line::new(sm_core::Point3::new(0.0, 0.0, 0.0), sm_core::Vector3::new(1.0, 0.0, 0.0)).unwrap();
        pieces::Piece {
            src: pieces::CurveSrc::New(CurveDef::Line(line)),
            key: 0,
            range: Interval::new(0.0, 1.0),
            closed: false,
            faces: smallvec::smallvec![face],
            on_boundary: smallvec::SmallVec::new(),
            group,
            source_edge: None,
            pair: 0,
        }
    }

    #[test]
    fn only_volumes_owning_a_cut_face_are_measured() {
        let mut t = CellComplex::new();
        t.begin_op(OpId(1)).unwrap();
        let a = fixtures::brick(&mut t, sm_core::Point3::new(0.0, 0.0, 0.0), [1.0, 2.0, 3.0]).unwrap();
        let b = fixtures::brick(&mut t, sm_core::Point3::new(5.0, 0.0, 0.0), [1.0, 1.0, 1.0]).unwrap();
        t.end_op().unwrap();
        // One group holding both volumes, a piece into a face of the first only.
        let ps = [piece_into(a.faces[0], 0)];
        let m = Measures::take(&t, &ps, &[vec![a.volume, b.volume]]).unwrap();
        assert_eq!(m.volumes.iter().map(|v| v.0).collect::<Vec<_>>(), vec![a.volume]);
        assert!(m.areas.contains_key(&a.faces[0]));
        // No piece, no group is active: nothing is measured.
        let none = Measures::take(&t, &[], &[vec![a.volume, b.volume]]).unwrap();
        assert!(none.volumes.is_empty());
        // The check on the touched volume still fires on a changed volume.
        let stale = Measures { areas: BTreeMap::new(), volumes: vec![(a.volume, m.volumes[0].1 * 2.0)] };
        assert!(stale.check_volumes(&t).is_err());
    }

    #[test]
    fn overlap_area_check_distinguishes_equal_and_unequal_faces() {
        let (t, b) = brick();
        let mut c = AreaCache::default();
        assert!(c.close(&t, b.faces[0], b.faces[1]).unwrap());
        assert!(!c.close(&t, b.faces[0], b.faces[2]).unwrap());
    }

    #[test]
    fn the_refusal_maps_to_a_code() {
        let (_t, b) = brick();
        let e = BooleanError::ImprintIncomplete { entity: b.volume, detail: "x" };
        let op: sm_op_api::OpError = e.into();
        let r = op.refusal().expect("coded");
        assert_eq!(r.code, "bool.imprint_incomplete");
        assert_eq!(r.kind, sm_op_api::RefusalKind::Unsupported);
    }
}
