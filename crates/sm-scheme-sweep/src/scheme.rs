//! The `"sweep"` volume scheme.

use crate::discover::{self, Columns, Reach, discover_column_sets, discover_columns, discover_sets_with, prefilter, vertex_lists};
use crate::emit::generate_prism;
use crate::fit::{best_effort_transform, fit_target_transform};
use crate::params::{SweepParams, TargetMode};
use sm_core::{EntityId, Point3, Transform, Vector3};
use sm_scheme_api::{
    Applicability, Caps, CopyConstraint, CopyFit, CopyReason, EdgeChain, Firmness, GenCtx, GenerateFailure, IntervalCtx, IntervalSink,
    MeshInput, Params, Patch, PlanCtx, Rel, Requirements, Role, Scheme, SchemeDim, SchemeError, SchemeName, SetCopy, Target, geom,
};
use sm_topo_api::{Side, TopologyView, TopologyViewExt};
use std::collections::{BTreeMap, BTreeSet};

/// Relative tolerance of the target copy test, times the source bounding-box diagonal. The
/// model tolerance is not reachable through `PlanCtx`, so this is a constant.
const COPY_TOL: f64 = 1e-9;

/// Absolute floor of that tolerance for the transform of nested caps, whose columns may be a single
/// vertex (a disc): the bounding box of the vertices is then a point and the relative tolerance is zero.
const SET_FLOOR: f64 = 1e-12;

/// The `"sweep"` scheme: 1-to-1 volume sweep of a source face along columns to a target face.
///
/// See the crate docs and [`SweepParams`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Sweep;

/// What planning learns about a sweep.
pub(crate) struct Analysis {
    pub columns: Columns,
    /// The copy transform of each `[source, target]` pair, in `columns.pairs()` order (one for a
    /// sweep of nested caps, whose pairs share the target).
    pub transforms: Vec<Transform>,
    /// The set copy of a sweep of nested caps (`columns.is_set()`).
    pub set: Option<SetCopy>,
    /// The fit of each pair's copy: a morph for a pair that has near vertex pairs.
    pub fits: Vec<CopyFit>,
}

fn outward_normal(t: &dyn TopologyView, volume: EntityId, face: EntityId) -> Result<Vector3, String> {
    let p = t.face_outline(face).first().copied().ok_or_else(|| format!("face {face} has no outline"))?;
    let n = geom::face_normal(t, face, p).map_err(|e| e.to_string())?;
    let side = geom::volume_face_uses(t, volume).into_iter().find(|(f, _)| *f == face).map(|(_, s)| s);
    match side {
        Some(Side::Right) => Ok(-n),
        Some(Side::Both) => Err(format!("face {face} is a baffle of the volume")),
        _ => Ok(n),
    }
}

/// A planar cap group: faces in one plane with the same outward normal.
struct CapGroup {
    normal: Vector3,
    offset: f64,
    faces: Vec<EntityId>,
}

/// Planar faces of the piece grouped by outward normal and plane, ordered by their lowest face
/// id. Only groups with two or more faces can be a cap set (one face is the 1-to-1 case).
fn cap_groups(t: &dyn TopologyView, volume: EntityId, faces: &[EntityId]) -> Vec<CapGroup> {
    let mut groups: Vec<CapGroup> = Vec::new();
    let mut sorted = faces.to_vec();
    sorted.sort_unstable();
    for f in sorted {
        let tol = t.tolerance_of(f).max(t.tolerance().linear);
        let Ok(Some((n, d))) = t.face_plane(f, tol) else { continue };
        let Ok(out) = outward_normal(t, volume, f) else { continue };
        let sign = if n.dot(out) < 0.0 { -1.0 } else { 1.0 };
        let (n, d) = (n * sign, d * sign);
        match groups.iter_mut().find(|g| g.normal.dot(n) > 1.0 - 1e-9 && (g.offset - d).abs() <= tol) {
            Some(g) => g.faces.push(f),
            None => groups.push(CapGroup { normal: n, offset: d, faces: vec![f] }),
        }
    }
    groups
}

/// The columns of the piece swept between two sets of equal size of coplanar cap faces (caps
/// imprinted by neighbours of a different extent), the lowest valid pair of sets. `None` when
/// no two opposite planar groups of the same size above one give columns. With [`Reach::Near`]
/// vertices a small distance apart are matched (a gradual shift, `CopyFit::Morph`); `near_msg`
/// keeps the refusal of the closest pair that names the near limit.
fn cap_set_columns(
    t: &dyn TopologyView,
    volume: EntityId,
    one: &[(EntityId, Vec<EntityId>)],
    faces: &[EntityId],
    reach: Reach,
    near_msg: &mut Option<String>,
) -> Option<Columns> {
    let groups = cap_groups(t, volume, faces);
    for (i, a) in groups.iter().enumerate() {
        if a.faces.len() < 2 {
            continue;
        }
        for b in groups.iter().skip(i + 1) {
            if b.faces.len() != a.faces.len() || a.normal.dot(b.normal) > -1.0 + 1e-9 {
                continue;
            }
            // The source is the cap that faces down along the first axis that matters (z, y, x), so
            // stacked pieces share one direction and one source layer.
            let a_first = [a.normal.z, a.normal.y, a.normal.x].into_iter().find(|c| c.abs() > 1e-9).is_some_and(|c| c < 0.0);
            let (s, g) = if a_first { (a, b) } else { (b, a) };
            match discover_sets_with(t, one, &s.faces, &g.faces, reach) {
                Ok(c) => return Some(c),
                Err(e) => note_near(near_msg, &e.to_string()),
            }
        }
    }
    None
}

/// How far beyond the near limit a refusal is: `delta / limit` of the "more than the near limit" form
/// (at least 1; the closer to 1, the nearer the pair is to being accepted). Any other near-limit form
/// (an ambiguous match) ranks after every such pair.
fn near_excess(msg: &str) -> f64 {
    if !msg.contains("more than the near limit") {
        return f64::INFINITY;
    }
    let nums: Vec<f64> = msg
        .split(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | 'e' | '-' | '+')))
        .filter(|w| w.contains('e') && w.contains('.'))
        .filter_map(|w| w.parse::<f64>().ok())
        .collect();
    match nums.as_slice() {
        [delta, limit, ..] if *limit > 0.0 => delta / limit,
        _ => f64::INFINITY,
    }
}

/// Keep the refusal about the near limit of the closest pair, the one just beyond it (the first of equals).
fn note_near(slot: &mut Option<String>, msg: &str) {
    if msg.contains("near limit") && slot.as_deref().is_none_or(|old| near_excess(msg) < near_excess(old)) {
        *slot = Some(msg.to_owned());
    }
}

/// The columns of the piece swept from a finer partition of one cap to one coarse face on the
/// opposite cap (face-sets design 1.4, the fourth pass): the lowest valid pair of a group of two
/// or more coplanar faces and a group of one. The finer side is the source, whatever its direction.
fn nested_cap_columns(t: &dyn TopologyView, volume: EntityId, one: &[(EntityId, Vec<EntityId>)], faces: &[EntityId]) -> Option<Columns> {
    let groups = cap_groups(t, volume, faces);
    for (i, a) in groups.iter().enumerate() {
        for b in groups.iter().skip(i + 1) {
            if a.normal.dot(b.normal) > -1.0 + 1e-9 {
                continue;
            }
            let (fine, coarse) = match (a.faces.len(), b.faces.len()) {
                (m, 1) if m >= 2 => (a, b),
                (1, m) if m >= 2 => (b, a),
                _ => continue,
            };
            if let Ok(c) = discover_sets_with(t, one, &fine.faces, &coarse.faces, Reach::Relaxed) {
                return Some(c);
            }
        }
    }
    None
}

/// Source and target faces: from the parameters, else the lowest-id valid pair (explicit
/// hashes depend on this choice). Returns the columns and the number of valid pairs, counted
/// exhaustively only when `count_all` (otherwise the search stops at the first and the count
/// is 1). Pairs failing the cheap vertex prefilter skip the column walk with the same error
/// text.
fn find_columns(input: &MeshInput<'_>, target: Target, sp: &SweepParams, count_all: bool) -> Result<(Columns, usize), String> {
    let t = input.topo;
    let faces = input.piece_faces(target).map_err(|e| e.to_string())?;
    let v = target.entity().ok_or("a sweep meshes a single piece")?;
    let one = [(v, faces.clone())];
    match (&sp.source, &sp.target) {
        (Some(s), Some(g)) => {
            let first = match (s.as_slice(), g.as_slice()) {
                ([s], [g]) => discover_columns(t, &one, *s, *g),
                _ => discover_column_sets(t, &one, s, g),
            };
            // Given faces whose cuts lie a small distance apart: the same match as the last automatic pass.
            first
                .or_else(|e| match discover_sets_with(t, &one, s, g, Reach::Near) {
                    Ok(c) => Ok(c),
                    Err(n) if n.to_string().contains("near limit") => Err(n),
                    Err(_) => Err(e),
                })
                .map(|c| (c, 1))
                .map_err(|e| e.to_string())
        }
        (None, None) => {
            let mut last = String::from("the piece has fewer than two faces");
            let verts = vertex_lists(t, &faces);
            // Every pair of faces, lowest first. The strict pass is what the sweep always did and
            // names the refusal; a piece it gives nothing for gets the relaxed pass (imprinted
            // caps), then equal sets of cap faces.
            let near_slot = std::cell::RefCell::new(None::<String>);
            let pass = |reach: Reach, last: Option<&mut String>| -> Option<(Columns, usize)> {
                let mut first: Option<Columns> = None;
                let mut valid = 0usize;
                let mut last = last;
                for (i, &s) in faces.iter().enumerate() {
                    for (j, &g) in faces.iter().enumerate().skip(i + 1) {
                        if let Err(e) = prefilter(&verts[i], &verts[j]) {
                            if let Some(l) = last.as_deref_mut() {
                                *l = e.to_string();
                            }
                            continue;
                        }
                        match discover_sets_with(t, &one, &[s], &[g], reach) {
                            Ok(st) => {
                                valid += 1;
                                if !count_all {
                                    return Some((st, 1));
                                }
                                if first.is_none() {
                                    first = Some(st);
                                }
                            }
                            Err(e) => {
                                note_near(&mut near_slot.borrow_mut(), &e.to_string());
                                if let Some(l) = last.as_deref_mut() {
                                    *l = e.to_string();
                                }
                            }
                        }
                    }
                }
                first.map(|c| (c, valid))
            };
            let found = pass(Reach::Strict, Some(&mut last))
                .or_else(|| pass(Reach::Relaxed, None))
                .or_else(|| cap_set_columns(t, v, &one, &faces, Reach::Relaxed, &mut near_slot.borrow_mut()).map(|c| (c, 1)))
                .or_else(|| nested_cap_columns(t, v, &one, &faces).map(|c| (c, 1)))
                // Last: vertices a small distance apart are matched, so no piece that another pass takes moves.
                .or_else(|| pass(Reach::Near, None))
                .or_else(|| cap_set_columns(t, v, &one, &faces, Reach::Near, &mut near_slot.borrow_mut()).map(|c| (c, 1)));
            found.ok_or_else(|| match near_slot.into_inner() {
                Some(n) => format!("no pair of faces gives columns (last: {last}); {n}"),
                None => format!("no pair of faces gives columns (last: {last})"),
            })
        }
        _ => Err("give both source and target, or neither".into()),
    }
}

pub(crate) fn analyse(input: &MeshInput<'_>, target: Target, sp: &SweepParams, count_all: bool) -> Result<(Analysis, usize), String> {
    let t = input.topo;
    let (columns, pairs) = find_columns(input, target, sp, count_all)?;
    let v = target.entity().ok_or("a sweep meshes a single piece")?;
    let mut transforms = Vec::new();
    let mut fits = Vec::new();
    let mut set = None;
    if columns.is_set() {
        // One transform for the whole partition: fitted from every column of the finer side.
        let tr = pair_transform(t, v, columns.source, columns.target, columns.vertex_map(t), sp.target_mode, SET_FLOOR)?;
        set = Some(build_set_copy(t, v, &columns, &tr)?);
        transforms.push(tr);
        fits.push(CopyFit::Exact);
    } else {
        for [fs, fg] in columns.pairs() {
            // The rigid transform is fitted to the vertices that have a column; the near pairs are
            // the shift that the morph takes up (face-sets design section 5).
            let tr = pair_transform(t, v, fs, fg, columns.exact_face_vertex_map(t, fs), sp.target_mode, 0.0)?;
            let mut shift = 0.0f64;
            for (a, b) in columns.near_pairs(t, fs) {
                let (pa, pb) = (geom::vertex_point(t, a).map_err(|e| e.to_string())?, geom::vertex_point(t, b).map_err(|e| e.to_string())?);
                shift = shift.max((tr.apply_point(pa) - pb).norm());
            }
            // Slits (edges that a cap's face walks both ways) that the other cap has no image of are carried
            // into it (face-sets design 2 and 5.2): between matched vertices, as chains of mesh edges.
            let vm = columns.face_vertex_map(t, fs);
            let carried = carried_slits(t, fs, fg, &vm);
            if shift > 0.0 {
                // A morph joins two caps of one topology up to its slits: every other edge of the source has an
                // image edge between the images of its ends.
                let why = |e: String| format!("faces {fs} and {fg} are near but not one topology ({e})");
                let mut skip: Vec<EntityId> = carried.iter().filter(|(_, into)| *into == fg).map(|x| x.0).collect();
                skip.sort_unstable();
                let em = sm_scheme_api::copy::edge_map_skipping(t, Target::Surface(fs), Target::Surface(fg), &vm, &tr, &skip)
                    .map_err(|e| why(e.to_string()))?;
                let mut target_edges: Vec<EntityId> = t.face_edges(fg).to_vec();
                target_edges.sort_unstable();
                target_edges.dedup();
                if let Some(e) = target_edges.iter().find(|e| !em.iter().any(|m| m.1 == **e) && !carried.iter().any(|c| c.0 == **e)) {
                    return Err(why(format!("edge {e} of the target is the image of no edge of the source")));
                }
            } else if let Some((e, _)) = carried.first() {
                return Err(format!(
                    "faces {fs} and {fg} are exact images of each other, but the slit {e} of one has no image in the other; a slit is carried across a near pair only"
                ));
            }
            fits.push(if shift > 0.0 { CopyFit::morph(shift).with_carried(carried) } else { CopyFit::Exact });
            transforms.push(tr);
        }
    }
    Ok((Analysis { columns, transforms, set, fits }, pairs))
}

/// The slits of two caps that the other has no image of: `(slit edge, the face it is carried into)`, both
/// directions, ascending. A slit is carried when both its ends are matched by the vertex map `vm` (source
/// vertex to target vertex) and the other face has no edge between the images.
fn carried_slits(t: &dyn TopologyView, fs: EntityId, fg: EntityId, vm: &[(EntityId, EntityId)]) -> Vec<(EntityId, EntityId)> {
    let fwd: BTreeMap<EntityId, EntityId> = vm.iter().copied().collect();
    let back: BTreeMap<EntityId, EntityId> = vm.iter().map(|(a, b)| (*b, *a)).collect();
    let mut out: Vec<(EntityId, EntityId)> = Vec::new();
    for (from, into, map) in [(fs, fg, &fwd), (fg, fs, &back)] {
        for e in sm_scheme_api::face_slits(t, from) {
            let Some((a, b)) = t.edge_ends(e) else { continue };
            let (Some(&ma), Some(&mb)) = (map.get(&a), map.get(&b)) else { continue };
            let joined = t.face_edges(into).iter().any(|g| t.edge_ends(*g).is_some_and(|(x, y)| (x, y) == (ma, mb) || (x, y) == (mb, ma)));
            if !joined {
                out.push((e, into));
            }
        }
    }
    out.sort_unstable();
    out
}

/// The copy transform of one source/target face pair, fitted from the vertex pairs `vm` (only the
/// vertices that have a vertical edge: an inner vertex or a joint has no image vertex).
fn pair_transform(
    t: &dyn TopologyView,
    v: EntityId,
    fs: EntityId,
    fg: EntityId,
    vm: Vec<(EntityId, EntityId)>,
    mode: TargetMode,
    floor: f64,
) -> Result<Transform, String> {
    let mut src: Vec<Point3> = Vec::with_capacity(vm.len());
    let mut dst: Vec<Point3> = Vec::with_capacity(vm.len());
    for (a, b) in &vm {
        src.push(geom::vertex_point(t, *a).map_err(|e| e.to_string())?);
        dst.push(geom::vertex_point(t, *b).map_err(|e| e.to_string())?);
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &src {
        for (a, x) in [p.x, p.y, p.z].into_iter().enumerate() {
            lo[a] = lo[a].min(x);
            hi[a] = hi[a].max(x);
        }
    }
    let diag = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2)).sqrt();
    let tol = (COPY_TOL * diag).max(floor);
    let n_s = outward_normal(t, v, fs)?;
    let n_t = outward_normal(t, v, fg)?;
    let strict = fit_target_transform(&src, &dst, n_s, n_t, tol);
    let transform = match (strict, mode) {
        (Some(tr), _) => tr,
        (None, TargetMode::Copy) => {
            let (tr, resid) =
                best_effort_transform(&src, &dst, n_s, n_t).ok_or("no transform can be fitted to the vertex correspondence")?;
            // Until `project` mode exists a copy must be a true copy: refuse a bad fit.
            if resid.is_nan() || resid > tol {
                return Err(format!(
                    "target_mode copy: the target is not an affine image of the source (residual {resid:.3e}, tolerance {tol:.3e}); target_mode project is not implemented"
                ));
            }
            tr
        }
        (None, _) => {
            let resid = best_effort_transform(&src, &dst, n_s, n_t).map(|r| r.1);
            return Err(match resid {
                Some(r) => format!(
                    "the target is not an affine image of the source (residual {r:.3e}, tolerance {tol:.3e}); target_mode project is not implemented"
                ),
                None => "the target is not an affine image of the source".to_string(),
            });
        }
    };
    Ok(transform)
}

/// The set copy of a sweep of nested caps: the finer faces assembled onto the coarse face under
/// `tr`. The refinement test of the design (1.4) is made here with geometry: every edge of the
/// coarse face is either the image of exactly one boundary edge of the finer partition (a chain of
/// length one) or the chain of the fine edges that meet at joints along it, and every other fine
/// edge and vertex lies inside.
///
/// # Errors
/// Text naming the first edge that breaks the rule: the finer side does not refine the coarse
/// face (an edge without image, a fine edge that is not on a coarse edge, a slit, a chain that does
/// not run from the start to the end of its edge or that lies on a closed edge).
fn build_set_copy(t: &dyn TopologyView, volume: EntityId, st: &Columns, tr: &Transform) -> Result<SetCopy, String> {
    let fine: Vec<EntityId> = st.pairs().iter().map(|p| p[0]).collect();
    let coarse = st.target;
    let vmap: BTreeMap<EntityId, EntityId> = st.vertex_map(t).into_iter().collect();
    let joint_of: BTreeMap<EntityId, EntityId> = st.joints.iter().map(|j| (j[0], j[1])).collect();
    let tol = t.tolerance().linear;
    let walks = discover::walks_of(t, &fine);
    let coarse_edges: Vec<EntityId> = {
        let mut e: Vec<EntityId> = t.face_edges(coarse).to_vec();
        e.sort_unstable();
        e.dedup();
        e
    };
    let mut chains: Vec<EdgeChain> = Vec::new();
    let mut inner: Vec<EntityId> = Vec::new();
    let mut used: BTreeSet<EntityId> = BTreeSet::new();
    // Fine boundary edges with a joint at one end, by the coarse edge they lie on.
    let mut partial: BTreeMap<EntityId, Vec<EntityId>> = BTreeMap::new();
    let err = |e: sm_scheme_api::SchemeError| e.to_string();
    for (&e, (n, _)) in &walks {
        if t.flags(e).contains(sm_topo_api::CellFlags::DEGENERATE) {
            continue;
        }
        if *n >= 2 {
            // A cut between two fine faces, or a slit (a bridge walked both ways in one fine face,
            // which the coarse face does not have): either way it lies inside the coarse face.
            inner.push(e);
            continue;
        }
        let (a, b) = t.edge_ends(e).ok_or_else(|| format!("edge {e} has no ends"))?;
        if let Some(c) = joint_of.get(&a).or_else(|| joint_of.get(&b)) {
            partial.entry(*c).or_default().push(e);
            continue;
        }
        let (Some(&ma), Some(&mb)) = (vmap.get(&a), vmap.get(&b)) else {
            return Err(format!("fine boundary edge {e}: its ends have no column"));
        };
        let mid = tr.apply_point(geom::edge_point(t, e, 0.5).map_err(err)?);
        let mut best: Option<(f64, EntityId, bool)> = None;
        for &c in &coarse_edges {
            let (x, y) = t.edge_ends(c).ok_or_else(|| format!("edge {c} has no ends"))?;
            let same = if (x, y) == (ma, mb) && ma != mb {
                true
            } else if (x, y) == (mb, ma) && ma != mb {
                false
            } else if x == y && ma == mb && x == ma {
                // A closed edge: its sense comes from the tangents.
                tr.apply_vector(geom::edge_tangent(t, e, 0.5).map_err(err)?).dot(geom::edge_tangent(t, c, 0.5).map_err(err)?) >= 0.0
            } else {
                continue;
            };
            let d = (geom::edge_point(t, c, 0.5).map_err(err)? - mid).norm();
            // A closed edge's midpoint is opposite its vertex on both: the fraction is the same either way.
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, c, same));
            }
        }
        let Some((_, c, same)) = best else {
            return Err(format!("fine boundary edge {e} is not the image of an edge of the coarse face {coarse}"));
        };
        // The edge lies on the coarse edge: samples at the same fractions.
        for f in [0.125, 0.25, 0.5, 0.75, 0.875] {
            let p = tr.apply_point(geom::edge_point(t, e, f).map_err(err)?);
            let q = geom::edge_point(t, c, if same { f } else { 1.0 - f }).map_err(err)?;
            if (p - q).norm() > tol {
                return Err(format!(
                    "fine edge {e} is not on the coarse edge {c} (distance {:.3e}, tolerance {tol:.1e}): the caps do not nest",
                    (p - q).norm()
                ));
            }
        }
        if !used.insert(c) {
            return Err(format!("two fine boundary edges lie on the coarse edge {c} (and no joint between them)"));
        }
        chains.push(EdgeChain::new(c, vec![(e, same)]));
    }
    // The chains of several fine edges: from the pre-image of the coarse edge's start, edge by edge,
    // through the joints, to the pre-image of its end.
    let pre: BTreeMap<EntityId, EntityId> = vmap.iter().map(|(a, b)| (*b, *a)).collect();
    for (c, es) in partial {
        if used.contains(&c) {
            return Err(format!("the coarse edge {c} is the image of one fine edge and also carries joints"));
        }
        let (x, y) = t.edge_ends(c).ok_or_else(|| format!("edge {c} has no ends"))?;
        if x == y {
            return Err(format!("the coarse edge {c} is closed and made of several fine edges: not supported"));
        }
        let (Some(&u), Some(&w)) = (pre.get(&x), pre.get(&y)) else {
            return Err(format!("the ends of the coarse edge {c} have no vertex of the finer side above them"));
        };
        let (cc, ccar) = geom::edge_curve(t, c).map_err(err)?;
        let mut left: BTreeSet<EntityId> = es.iter().copied().collect();
        let mut cur = u;
        let mut sources: Vec<(EntityId, bool)> = Vec::with_capacity(es.len());
        while cur != w || !left.is_empty() {
            let next: Vec<EntityId> = left.iter().copied().filter(|e| t.edge_ends(*e).is_some_and(|(a, b)| a == cur || b == cur)).collect();
            let [e] = next.as_slice() else {
                return Err(format!(
                    "the chain of the coarse edge {c} is broken at the vertex {cur}: {} fine edges meet there, one is needed",
                    next.len()
                ));
            };
            let (a, b) = t.edge_ends(*e).ok_or_else(|| format!("edge {e} has no ends"))?;
            if a == b {
                return Err(format!("fine edge {e} of the chain of {c} is closed: not supported"));
            }
            let same = a == cur;
            let head = if same { b } else { a };
            // Every sample of the fine edge lies on the coarse curve.
            for f in [0.125, 0.25, 0.5, 0.75, 0.875] {
                let p = tr.apply_point(geom::edge_point(t, *e, f).map_err(err)?);
                let hint = geom::edge_param(&ccar, 0.5);
                let d = cc.project(p, Some(hint)).map_err(|x| x.to_string())?.distance;
                if d > tol {
                    return Err(format!(
                        "fine edge {e} is not on the coarse edge {c} (distance {d:.3e}, tolerance {tol:.1e}): the caps do not nest"
                    ));
                }
            }
            left.remove(e);
            sources.push((*e, same));
            cur = head;
            if cur == w && !left.is_empty() {
                return Err(format!("the chain of the coarse edge {c} reaches its end with {} fine edges left over", left.len()));
            }
        }
        used.insert(c);
        chains.push(EdgeChain::new(c, sources));
    }
    if let Some(c) = coarse_edges.iter().find(|c| !used.contains(c) && !t.flags(**c).contains(sm_topo_api::CellFlags::DEGENERATE)) {
        return Err(format!("coarse edge {c} of face {coarse} is no image of a fine boundary edge"));
    }
    inner.extend(st.inner.iter().map(|p| p[0]));
    let reason = CopyReason::SweepTarget { volume: Target::Volume(volume) };
    Ok(SetCopy::new(fine, coarse, *tr, reason).with_vertex_map(vmap.into_iter().collect()).with_chains(chains).with_inner(inner))
}

fn bad_input(reason: impl Into<String>) -> SchemeError {
    SchemeError::Input(reason.into())
}

fn columns_of(data: Option<&Params>) -> Result<Columns, SchemeError> {
    let d = data.ok_or_else(|| bad_input("no sweep data"))?;
    serde_json::from_value(d.0.clone()).map_err(|e| bad_input(e.to_string()))
}

/// The edges of `edges` met walking from `start` along `first` until a vertex of `stops` (the chain
/// and that vertex).
fn walk_chain(
    t: &dyn TopologyView,
    edges: &BTreeSet<EntityId>,
    stops: &BTreeMap<EntityId, EntityId>,
    start: EntityId,
    first: EntityId,
) -> Option<(Vec<EntityId>, EntityId)> {
    let (mut cur, mut e) = (start, first);
    let mut chain = Vec::new();
    for _ in 0..edges.len() + 1 {
        chain.push(e);
        let (a, b) = t.edge_ends(e)?;
        cur = if a == cur { b } else { a };
        if stops.contains_key(&cur) {
            return Some((chain, cur));
        }
        e = edges.iter().copied().find(|x| *x != e && t.edge_ends(*x).is_some_and(|(p, q)| p == cur || q == cur))?;
    }
    None
}

/// Rows for the vertices without a vertical edge that lie on a linking face: the grid line of
/// the face from such a vertex reaches its image only when the run of edges from it to the next
/// vertex with a column has as many intervals on the source side as on the target side.
fn bare_equalities(t: &dyn TopologyView, st: &Columns, out: &mut IntervalSink<'_>) {
    let vmap: BTreeMap<EntityId, EntityId> = st.vertex_map(t).into_iter().collect();
    let pairs = st.pairs();
    let side = |l: EntityId, faces: &mut dyn Iterator<Item = EntityId>| -> BTreeSet<EntityId> {
        let le: BTreeSet<EntityId> = t.face_edges(l).iter().copied().collect();
        faces.flat_map(|f| t.face_edges(f).to_vec()).filter(|e| le.contains(e)).collect()
    };
    for [v, w] in &st.interior {
        let Some(l) = st.link_of_bare(t, *v) else { continue };
        let src = side(l, &mut pairs.iter().map(|p| p[0]));
        let tgt = side(l, &mut pairs.iter().map(|p| p[1]));
        let inc = |set: &BTreeSet<EntityId>, x: EntityId| -> Vec<EntityId> {
            set.iter().copied().filter(|e| t.edge_ends(*e).is_some_and(|(a, b)| a == x || b == x)).collect()
        };
        for e in inc(&src, *v) {
            let Some((chain, stop)) = walk_chain(t, &src, &vmap, *v, e) else { continue };
            let Some(&stop_img) = vmap.get(&stop) else { continue };
            let image = inc(&tgt, *w).into_iter().find_map(|f| {
                let (c, s) = walk_chain(t, &tgt, &vmap.iter().map(|(k, v)| (*v, *k)).collect(), *w, f)?;
                (s == stop_img).then_some(c)
            });
            if let Some(image) = image {
                out.equal(&chain, &image);
            }
        }
    }
}

/// The unit axis along which heights are measured for level layers: the direction of the first column from its
/// source vertex to its target vertex, signed so that its first nonzero component (z, then y, then x) is positive,
/// so that every piece of a model that sweeps along one line gives the same axis whichever cap it starts from.
fn level_axis(t: &dyn TopologyView, first: &discover::Column) -> sm_scheme_api::Result<Vector3> {
    let ends = |v: EntityId| geom::vertex_point(t, v);
    let mut last = first.vertex;
    for (e, fwd) in &first.path {
        let (a, b) = t.edge_ends(*e).ok_or_else(|| bad_input(format!("edge {e} has no ends")))?;
        last = if *fwd { b } else { a };
    }
    let d = ends(last)? - ends(first.vertex)?;
    let n = d.norm();
    if n <= 0.0 || !n.is_finite() {
        return Err(bad_input("a column has no length"));
    }
    let d = d * (1.0 / n);
    let sign = [d.z, d.y, d.x].into_iter().find(|c| c.abs() > 1e-9).map_or(1.0, f64::signum);
    Ok(d * sign)
}

/// The columns of a sweep for level layers: per step the edge and whether the walk follows its own direction, and the
/// height of every vertex along the sweep axis. Each step must run along the axis (to the model tolerance) and each
/// column must be strictly monotone.
fn level_columns_of(t: &dyn TopologyView, st: &Columns, volume: EntityId) -> sm_scheme_api::Result<sm_scheme_api::LevelColumns> {
    use sm_scheme_api::{CapSide, LevelColumn, LevelColumns};
    let fail = |m: String| bad_input(format!("level layers, Volume#{volume}: {m}"));
    let Some(first) = st.columns.iter().find(|c| !c.path.is_empty()) else {
        return Ok(LevelColumns::default());
    };
    let axis = level_axis(t, first)?;
    let tol = t.tolerance().linear;
    let mut columns = Vec::with_capacity(st.columns.len());
    let mut up: Option<bool> = None;
    for c in st.columns.iter().filter(|c| !c.path.is_empty()) {
        let mut cur = c.vertex;
        let mut heights = vec![{
            let p = geom::vertex_point(t, cur)?;
            p.x * axis.x + p.y * axis.y + p.z * axis.z
        }];
        let mut steps = Vec::with_capacity(c.path.len());
        for (e, fwd) in &c.path {
            let (a, b) = t.edge_ends(*e).ok_or_else(|| fail(format!("edge {e} has no ends")))?;
            let (from, to) = if *fwd { (a, b) } else { (b, a) };
            if from != cur {
                return Err(fail(format!("the column of vertex {} is not a walk at edge {e}", c.vertex)));
            }
            let (p, q) = (geom::vertex_point(t, from)?, geom::vertex_point(t, to)?);
            let d = q - p;
            let along = d.dot(axis);
            if (d - axis * along).norm() > tol {
                return Err(fail(format!(
                    "edge {e} does not run along the sweep axis (it is {:.3e} off it); level layers need straight vertical edges",
                    (d - axis * along).norm()
                )));
            }
            let mid = geom::edge_point(t, *e, 0.5)?;
            if (mid - (p + d * 0.5)).norm() > tol {
                return Err(fail(format!("edge {e} is not a straight line; level layers need straight vertical edges")));
            }
            let dir = along > 0.0;
            if along.abs() <= tol || *up.get_or_insert(dir) != dir {
                return Err(fail(format!("the column of vertex {} is not strictly monotone along the sweep axis at edge {e}", c.vertex)));
            }
            heights.push(q.x * axis.x + q.y * axis.y + q.z * axis.z);
            steps.push((*e, *fwd));
            cur = to;
        }
        columns.push(LevelColumn { steps, heights });
    }
    // The caps: the source faces sit at the start of the columns, the target faces at their end.
    let (lo_is_source, _) = (columns[0].heights[0] < columns[0].heights[columns[0].heights.len() - 1], ());
    let mut caps: Vec<(EntityId, CapSide)> = Vec::new();
    for [s, g] in st.pairs() {
        let (sa, ga) = if lo_is_source { (CapSide::Lower, CapSide::Upper) } else { (CapSide::Upper, CapSide::Lower) };
        caps.push((s, sa));
        caps.push((g, ga));
    }
    caps.sort_unstable();
    caps.dedup();
    Ok(LevelColumns { columns, caps })
}

/// Interval rows shared by every column: the same layer counts step by step.
fn column_equalities(st: &Columns, out: &mut IntervalSink<'_>) {
    let Some(first) = st.columns.first() else {
        return;
    };
    for c in st.columns.iter().skip(1) {
        if c.path.len() == first.path.len() {
            for (a, b) in first.path.iter().zip(&c.path) {
                out.equal(&[a.0], &[b.0]);
            }
        } else {
            let (a, b): (Vec<EntityId>, Vec<EntityId>) = (first.path.iter().map(|p| p.0).collect(), c.path.iter().map(|p| p.0).collect());
            out.equal(&a, &b);
        }
    }
}

impl Scheme for Sweep {
    fn name(&self) -> &str {
        crate::NAME
    }
    fn dim(&self) -> SchemeDim {
        SchemeDim::Volume
    }
    fn caps(&self, _p: &Params) -> Caps {
        Caps::HEX | Caps::WEDGE | Caps::POLY
    }
    fn applicability(&self, cx: &PlanCtx<'_>, target: Target, p: &Params) -> Applicability {
        if matches!(target, Target::Group(_)) {
            return Applicability::no("a sweep meshes one piece (multisweep is not supported)");
        }
        // Bad parameters are reported as `BadParams` when the requirements run.
        let Ok(sp) = SweepParams::from_params(p) else {
            return Applicability::yes(60, "parameters are checked when planning");
        };
        match analyse(cx.input, target, &sp, true) {
            Ok((an, k)) if an.columns.more.is_empty() => {
                Applicability::yes(60, format!("1-to-1 sweepable from {} to {} ({k} valid pairs)", an.columns.source, an.columns.target))
            }
            Ok((an, _)) => Applicability::yes(60, format!("many-to-many sweepable over imprinted faces, {:?}", an.columns.pairs())),
            Err(e) => Applicability::no(e),
        }
    }
    fn requirements(&self, cx: &PlanCtx<'_>, target: Target, p: &Params, out: &mut Requirements<'_>) -> sm_scheme_api::Result<()> {
        let sp = SweepParams::from_params(p)?;
        let (an, _) = analyse(cx.input, target, &sp, false).map_err(|reason| SchemeError::NotApplicable {
            target,
            scheme: SchemeName::new(crate::NAME),
            reason,
        })?;
        let mut st = an.columns.clone();
        let pairs = st.pairs();
        let mut targets: Vec<EntityId> = pairs.iter().map(|p| p[1]).collect();
        targets.dedup();
        for [s, _] in &pairs {
            out.role(Target::Surface(*s), Role::SweepSource { volume: target });
        }
        for g in &targets {
            out.role(Target::Surface(*g), Role::SweepTarget { volume: target });
        }
        for l in &st.linking {
            out.role(Target::Surface(*l), Role::SweepLinking { volume: target });
            out.require_caps(Target::Surface(*l), Caps::QUAD | Caps::BLOCK_STRUCTURED, Firmness::Hard);
        }
        if let Some(set) = an.set.clone() {
            // A refused record fails the requirements after this call (the driver reports why).
            let id = out.copy_set(set);
            st.sets.push(id);
        } else {
            for (([s, g], tr), fit) in pairs.iter().zip(&an.transforms).zip(&an.fits) {
                out.copy(
                    CopyConstraint::new(Target::Surface(*s), Target::Surface(*g), *tr, CopyReason::SweepTarget { volume: target })
                        .with_vertex_map(st.face_vertex_map(cx.input.topo, *s))
                        .with_fit(fit.clone()),
                );
            }
        }
        out.set_data(Params(serde_json::to_value(&st).map_err(|e| bad_input(e.to_string()))?));
        Ok(())
    }
    fn interval_constraints(
        &self,
        cx: &IntervalCtx<'_>,
        target: Target,
        p: &Params,
        out: &mut IntervalSink<'_>,
    ) -> sm_scheme_api::Result<()> {
        let sp = SweepParams::from_params(p)?;
        let st = columns_of(cx.data(target))?;
        // A leveled piece has a fixed count on every edge: equating the k-th edge of two columns would equate
        // different slabs where the columns have vertices at different heights.
        if !cx.is_leveled(target) {
            column_equalities(&st, out);
        }
        bare_equalities(cx.input.topo, &st, out);
        if let (Some(n), Some(c)) = (sp.layers, st.columns.first()) {
            let terms: Vec<(EntityId, i32)> = c.path.iter().map(|(e, _)| (*e, 1)).collect();
            out.linear(&terms, Rel::Eq, i64::from(n));
        }
        Ok(())
    }
    fn level_columns(
        &self,
        cx: &IntervalCtx<'_>,
        target: Target,
        _p: &Params,
    ) -> sm_scheme_api::Result<Option<sm_scheme_api::LevelColumns>> {
        let (Some(v), Some(data)) = (target.entity(), cx.data(target)) else { return Ok(None) };
        let st = columns_of(Some(data))?;
        level_columns_of(cx.input.topo, &st, v).map(Some)
    }
    fn generate(&self, cx: &GenCtx<'_>, target: Target, p: &Params) -> Result<Patch, GenerateFailure> {
        let sp = SweepParams::from_params(p)
            .map_err(|e| GenerateFailure::new(target, crate::NAME, sm_scheme_api::FailureKind::Constraint, e.to_string()))?;
        let st = columns_of(cx.data(target)).map_err(|e| GenerateFailure::fatal(target, crate::NAME, e.to_string()))?;
        generate_prism(cx, target, &st, &sp)
    }
}

#[cfg(test)]
mod near_tests {
    use super::{near_excess, note_near};

    fn far(delta: &str, limit: &str) -> String {
        format!(
            "vertex 3 of the source: the nearest vertex 9 of the target is {delta} from its image, more than the near limit {limit} (0.1 of 1.000e0, the shortest model edge at the two vertices)"
        )
    }

    #[test]
    fn the_closest_pair_beyond_the_limit_is_the_one_kept() {
        let (a, b, c) = (far("5.000e-1", "1.000e-1"), far("1.200e-1", "1.000e-1"), far("3.000e-1", "1.000e-1"));
        assert!((near_excess(&b) - 1.2).abs() < 1e-12, "{}", near_excess(&b));
        let mut slot = None;
        note_near(&mut slot, "unrelated refusal");
        assert_eq!(slot, None);
        for m in [&a, &b, &c] {
            note_near(&mut slot, m);
        }
        assert_eq!(slot.as_deref(), Some(b.as_str()));
        // An ambiguity message ranks after any pair beyond the limit, and an equal one keeps the first.
        note_near(
            &mut slot,
            "vertex 3 of the source: the target vertices 9 (1.0e-2) and 8 (2.0e-2) are both within the near limit of its image",
        );
        assert_eq!(slot.as_deref(), Some(b.as_str()));
        let mut first = None;
        note_near(&mut first, &a);
        note_near(&mut first, &a.replace("vertex 3", "vertex 4"));
        assert_eq!(first.as_deref(), Some(a.as_str()));
    }
}
