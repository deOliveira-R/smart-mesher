//! The `"sweep"` volume scheme.

use crate::discover::{Columns, Reach, discover_column_sets, discover_columns, discover_sets_with, prefilter, vertex_lists};
use crate::emit::generate_prism;
use crate::fit::{best_effort_transform, fit_target_transform};
use crate::params::{SweepParams, TargetMode};
use sm_core::{EntityId, Point3, Transform, Vector3};
use sm_scheme_api::{
    Applicability, Caps, CopyConstraint, CopyReason, Firmness, GenCtx, GenerateFailure, IntervalCtx, IntervalSink, MeshInput, Params,
    Patch, PlanCtx, Rel, Requirements, Role, Scheme, SchemeDim, SchemeError, SchemeName, Target, geom,
};
use sm_topo_api::{Side, TopologyView, TopologyViewExt};
use std::collections::{BTreeMap, BTreeSet};

/// Relative tolerance of the target copy test, times the source bounding-box diagonal. The
/// model tolerance is not reachable through `PlanCtx`, so this is a constant.
const COPY_TOL: f64 = 1e-9;

/// The `"sweep"` scheme: 1-to-1 volume sweep of a source face along columns to a target face.
///
/// See the crate docs and [`SweepParams`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Sweep;

/// What planning learns about a sweep.
pub(crate) struct Analysis {
    pub columns: Columns,
    /// The copy transform of each `[source, target]` pair, in `columns.pairs()` order.
    pub transforms: Vec<Transform>,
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
/// no two opposite planar groups of the same size above one give columns.
fn cap_set_columns(t: &dyn TopologyView, volume: EntityId, one: &[(EntityId, Vec<EntityId>)], faces: &[EntityId]) -> Option<Columns> {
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
            if let Ok(c) = discover_sets_with(t, one, &s.faces, &g.faces, Reach::Relaxed) {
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
        (Some(s), Some(g)) => match (s.as_slice(), g.as_slice()) {
            ([s], [g]) => discover_columns(t, &one, *s, *g),
            _ => discover_column_sets(t, &one, s, g),
        }
        .map(|c| (c, 1))
        .map_err(|e| e.to_string()),
        (None, None) => {
            let mut last = String::from("the piece has fewer than two faces");
            let verts = vertex_lists(t, &faces);
            // Every pair of faces, lowest first. The strict pass is what the sweep always did and
            // names the refusal; a piece it gives nothing for gets the relaxed pass (imprinted
            // caps), then equal sets of cap faces.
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
                                if let Some(l) = last.as_deref_mut() {
                                    *l = e.to_string();
                                }
                            }
                        }
                    }
                }
                first.map(|c| (c, valid))
            };
            pass(Reach::Strict, Some(&mut last))
                .or_else(|| pass(Reach::Relaxed, None))
                .or_else(|| cap_set_columns(t, v, &one, &faces).map(|c| (c, 1)))
                .ok_or_else(|| format!("no pair of faces gives columns (last: {last})"))
        }
        _ => Err("give both source and target, or neither".into()),
    }
}

pub(crate) fn analyse(input: &MeshInput<'_>, target: Target, sp: &SweepParams, count_all: bool) -> Result<(Analysis, usize), String> {
    let t = input.topo;
    let (columns, pairs) = find_columns(input, target, sp, count_all)?;
    let v = target.entity().ok_or("a sweep meshes a single piece")?;
    let mut transforms = Vec::new();
    for [fs, fg] in columns.pairs() {
        transforms.push(pair_transform(t, v, &columns, fs, fg, sp.target_mode)?);
    }
    Ok((Analysis { columns, transforms }, pairs))
}

/// The copy transform of one source/target face pair.
fn pair_transform(
    t: &dyn TopologyView,
    v: EntityId,
    columns: &Columns,
    fs: EntityId,
    fg: EntityId,
    mode: TargetMode,
) -> Result<Transform, String> {
    let vm = columns.face_vertex_map(t, fs);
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
    let tol = COPY_TOL * diag;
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
        let st = &an.columns;
        let pairs = st.pairs();
        for [s, g] in &pairs {
            out.role(Target::Surface(*s), Role::SweepSource { volume: target });
            out.role(Target::Surface(*g), Role::SweepTarget { volume: target });
        }
        for l in &st.linking {
            out.role(Target::Surface(*l), Role::SweepLinking { volume: target });
            out.require_caps(Target::Surface(*l), Caps::QUAD | Caps::BLOCK_STRUCTURED, Firmness::Hard);
        }
        for ([s, g], tr) in pairs.iter().zip(&an.transforms) {
            out.copy(
                CopyConstraint::new(Target::Surface(*s), Target::Surface(*g), *tr, CopyReason::SweepTarget { volume: target })
                    .with_vertex_map(st.face_vertex_map(cx.input.topo, *s)),
            );
        }
        out.set_data(Params(serde_json::to_value(st).map_err(|e| bad_input(e.to_string()))?));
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
        column_equalities(&st, out);
        bare_equalities(cx.input.topo, &st, out);
        if let (Some(n), Some(c)) = (sp.layers, st.columns.first()) {
            let terms: Vec<(EntityId, i32)> = c.path.iter().map(|(e, _)| (*e, 1)).collect();
            out.linear(&terms, Rel::Eq, i64::from(n));
        }
        Ok(())
    }
    fn generate(&self, cx: &GenCtx<'_>, target: Target, p: &Params) -> Result<Patch, GenerateFailure> {
        let sp = SweepParams::from_params(p)
            .map_err(|e| GenerateFailure::new(target, crate::NAME, sm_scheme_api::FailureKind::Constraint, e.to_string()))?;
        let st = columns_of(cx.data(target)).map_err(|e| GenerateFailure::fatal(target, crate::NAME, e.to_string()))?;
        generate_prism(cx, target, &st, &sp)
    }
}
