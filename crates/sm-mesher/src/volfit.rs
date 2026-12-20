//! `mesh.preserve_volume` (W4-HEX-VOLFIT, ruling D4): move the nodes of circles to the equal-area
//! radius so that a linear n-gon holds the area of its circle.
//!
//! A circle meshed with `n` nodes at angular gaps `g_i` bounds a polygon of area `r^2/2 sum sin g_i`.
//! Scaling its nodes radially by `f = sqrt(2 pi / sum sin g_i)` gives the polygon the area `pi r^2`
//! (for equal gaps `f^2 = (2 pi / n) / sin(2 pi / n)`). Where region boundaries (sector cuts) meet
//! the circle, each wedge between two of them is made exact on its own: see [`MeshPreserveVolume`].
//! The nodes of a cylinder face move with the circles, so a prism over the circle gets exactly the
//! volume of the cylinder. Interface nodes are shared, so both sides move together and the mesh
//! stays conformal.
//!
//! With `surfaces`, the column that hangs under a moved node moves with it (W6-11): a circle that a
//! nested cap cuts into a coarser cap bounds a cylinder only on one side of its plane, and the
//! nodes above it (the swept columns of the neighbour, and the same ring of every cap of the stack)
//! lie on no cylinder. They take the displacement of the node they hang from, so every column
//! stays parallel to its neighbours and the quads between them stay planar. The cap polygons only
//! change inside their boundary, so no region changes its volume.

use sm_fmath::FMath;
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::sync::Arc;

use rayon::prelude::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sm_core::{EntityId, EntityKind, Point3, Vector3};
use sm_layer_api::{LayerResultExt, MeshLayer, ModelLayer};
use sm_mesh_api::{CellIx, CellShape, MeshEntityKind, MeshRead, PointIx, VertexIx, cell_volume};
use sm_op_api::{ApplyCtx, OpError, TypedOp};
use sm_scheme_api::geom::{edge_curve, edge_point};
use sm_topo_api::TopologyView;

use crate::voltet;

/// Relative tolerance for "a node lies on its model circle".
const ON_CIRCLE: f64 = 1e-6;
/// Relative tolerance for "two edges lie on the same circle" and for full coverage.
const SAME: f64 = 1e-7;

/// `mesh.preserve_volume`: move the nodes classified on circular edges (`curves`), or on circular
/// cylinder faces (`surfaces`), radially to the equal-area radius, so that the linear mesh of each
/// round region has the exact volume of the cylinder it approximates. Opt-in; recorded in the history
/// and replayed as an op (no strategy is consulted); deterministic; the node count and every id stay.
///
/// Give exactly one of `curves` (`TopoEdge` ids) and `surfaces` (`TopoFace` ids). Every circle is
/// moved to its own radius, so concentric ring cuts keep each ring's volume exact. A circle with no
/// region boundary on it is scaled by `f = sqrt(2 pi / sum sin g_i)` from the angular gaps `g_i`
/// of its nodes. Where sector cuts meet a circle (a vertex with an edge in the circle's plane), the
/// junction nodes get `f` and the nodes between two junctions share one radius, solved so that the
/// polygon of that wedge has the area of its circular sector; so each sector keeps its volume whatever
/// the node spacing (a wedge of one interval has no free node and is not exact). With `surfaces`, the
/// nodes of the face (axial layers, seams) take the scale of the circle node in their column; with
/// `curves` only the circle nodes move, which suits a single axial layer. A circle split into arcs
/// must be selected whole: pass every arc, or every face that bounds it.
///
/// The op refuses a selection whose nodes are not on the model circle (for example one already
/// preserved: it is not idempotent), a circle with fewer than 3 nodes or a gap of pi or more, a face
/// that is not a cylinder about its circle, and any move that inverts a cell. Only the circle and
/// face nodes move, and with `surfaces` the columns that hang under them (module text); the rest of
/// the interior keeps its place, so the shift is about 5% of the radius at 8 nodes per circle and 1.3%
/// at 16. The report counts the hung nodes (`hung`), the column nodes it did not move because they lie
/// on a model edge, vertex or wall (`blocked`) and the ones reached from two displacements (`conflicts`);
/// when either is above 0 the op also warns (`preserve_volume.columns`) with the counts and the first
/// five nodes (mesh vertex indices): the quads next to those columns may be non-planar. It is a
/// warning and not a refusal: a node on a model curve must not leave it, and the move keeps every
/// volume and inverts no cell.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MeshPreserveVolume {
    /// The mesh.
    #[schemars(extend("x-entity-kind" = ["Mesh"]))]
    pub mesh: EntityId,
    /// Circular edges to move (whole circles).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-entity-kind" = ["TopoEdge"]))]
    pub curves: Option<Vec<EntityId>>,
    /// Cylinder faces to move, with their boundary circles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-entity-kind" = ["TopoFace"]))]
    pub surfaces: Option<Vec<EntityId>>,
    /// `circle` (the default, omitted from canonical params): equal-area circle nodes. `radial`:
    /// closed-form volume match of coaxial cylinders and concentric spheres, any cell shape.
    #[serde(default, skip_serializing_if = "is_default_method")]
    pub method: Option<PreserveMethod>,
}

/// The default method is omitted from canonical params (W5 section 7).
fn is_default_method(m: &Option<PreserveMethod>) -> bool {
    matches!(m, None | Some(PreserveMethod::Circle))
}

/// Method of [`MeshPreserveVolume`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PreserveMethod {
    /// Equal-area circle nodes (swept and hex meshes), the default.
    Circle,
    /// Radial scale of coaxial cylinders and concentric spheres to the model volumes.
    Radial,
}

/// One circle found in the selection.
#[derive(Debug, Clone)]
struct Circle {
    center: Point3,
    axis: Vector3,
    radius: f64,
    edges: Vec<EntityId>,
    coverage: f64,
}

/// What one circle did, for the report.
#[derive(Debug, Serialize)]
struct CircleReport {
    edges: Vec<EntityId>,
    radius: f64,
    nodes: usize,
    junctions: usize,
    max_scale: f64,
}

#[derive(Debug, Serialize)]
struct Report {
    circles: Vec<CircleReport>,
    moved: usize,
    /// Nodes that moved with the column they hang in (not on a circle or a selected face).
    #[serde(skip_serializing_if = "is_zero")]
    hung: usize,
    /// Column nodes not moved because they lie on a model edge, vertex or a wall that is not a cap.
    #[serde(skip_serializing_if = "is_zero")]
    blocked: usize,
    /// Column nodes reached from two sources with different displacements (the first one wins).
    #[serde(skip_serializing_if = "is_zero")]
    conflicts: usize,
    /// The first [`SHOWN`] blocked nodes (mesh vertex indices), for the warning.
    #[serde(skip)]
    blocked_nodes: Vec<usize>,
    /// The first [`SHOWN`] nodes with a conflict.
    #[serde(skip)]
    conflict_nodes: Vec<usize>,
}

/// How many nodes the warning of [`column_warning`] names.
const SHOWN: usize = 5;

/// The warning that says what `hang_columns` left alone, or `None` when it left nothing: a column
/// that stops at a node on a model edge, vertex or wall, or reaches a node from two displacements,
/// can leave a non-planar quad between the moved column and its neighbour. Not a refusal: the move
/// keeps every volume and inverts no cell (both checked by the op), a node on a model curve must not
/// leave it, and `validate` judges the planarity of the result.
fn column_warning(r: &Report) -> Option<String> {
    if r.blocked == 0 && r.conflicts == 0 {
        return None;
    }
    let list = |v: &[usize]| v.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
    let mut parts = Vec::new();
    if r.blocked > 0 {
        parts.push(format!(
            "{} column nodes were not moved because they lie on a model edge, vertex or wall (first: {})",
            r.blocked,
            list(&r.blocked_nodes)
        ));
    }
    if r.conflicts > 0 {
        parts.push(format!(
            "{} column nodes were reached from two different displacements and took the first (first: {})",
            r.conflicts,
            list(&r.conflict_nodes)
        ));
    }
    Some(format!(
        "mesh.preserve_volume: {}; quads next to these columns may be non-planar (node numbers are mesh vertex indices)",
        parts.join("; ")
    ))
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

fn bad(msg: impl Into<String>) -> OpError {
    OpError::Invalid(format!("mesh.preserve_volume: {}", msg.into()))
}

/// Circle through three points of the edge, checked against a fourth; `None` if not a circle.
fn circle_of(t: &dyn TopologyView, e: EntityId) -> Option<Circle> {
    let (curve, cc) = edge_curve(t, e).ok()?;
    let period = curve.domain().period?;
    let pt = |s: f64| edge_point(t, e, s).ok();
    let (a, b, c, d) = (pt(0.13)?, pt(0.41)?, pt(0.77)?, pt(0.29)?);
    let (u, v) = (b - a, c - a);
    let n = u.cross(v);
    let n2 = n.dot(n);
    if n2 < 1e-24 {
        return None;
    }
    let off = (v.cross(n) * u.dot(u) + n.cross(u) * v.dot(v)) * (0.5 / n2);
    let center = a + off;
    let radius = off.norm();
    let axis = n * (1.0 / n2.sqrt());
    let tol = SAME * radius.max(f64::MIN_POSITIVE);
    if radius <= 0.0 || ((d - center).norm() - radius).abs() > tol || (d - center).dot(axis).abs() > tol {
        return None;
    }
    let coverage = (cc.range.hi - cc.range.lo).abs() / period;
    Some(Circle { center, axis, radius, edges: vec![e], coverage })
}

fn same_circle(a: &Circle, b: &Circle) -> bool {
    let tol = SAME * a.radius;
    (a.center - b.center).norm() <= tol && (a.radius - b.radius).abs() <= tol && a.axis.cross(b.axis).norm() <= SAME
}

/// Group circular edges (ascending id) into whole circles.
fn group_circles(t: &dyn TopologyView, edges: &[EntityId]) -> Result<Vec<Circle>, OpError> {
    let mut out: Vec<Circle> = Vec::new();
    for &e in edges {
        let c = circle_of(t, e).ok_or_else(|| bad(format!("edge {e} is not a circle")))?;
        match out.iter_mut().find(|g| same_circle(g, &c)) {
            Some(g) => {
                g.edges.push(e);
                g.coverage += c.coverage;
            }
            None => out.push(c),
        }
    }
    for g in &out {
        if (g.coverage - 1.0).abs() > 1e-6 {
            return Err(bad(format!(
                "the selected edges {:?} cover {:.4} of their circle; select every arc of it \
                 (or every face that bounds it)",
                g.edges, g.coverage
            )));
        }
    }
    Ok(out)
}

/// In-plane angle of `p` about the circle, from a fixed reference direction.
fn frame_of(axis: Vector3) -> (Vector3, Vector3) {
    let h = if axis.x.abs() < 0.6 { Vector3::new(1.0, 0.0, 0.0) } else { Vector3::new(0.0, 1.0, 0.0) };
    let u = h - axis * h.dot(axis);
    let u = u * (1.0 / u.norm());
    (u, axis.cross(u))
}

/// A node of a circle: its mesh vertex, angle about the axis, and whether it is on a region boundary.
#[derive(Clone, Copy)]
struct Node {
    v: usize,
    theta: f64,
    junction: bool,
}

/// Radial scale `rho / r` per node (same order as `nodes`, sorted by angle).
///
/// Without junctions every node gets `f = sqrt(2 pi / sum sin g_i)`. With junctions (nodes where a
/// region boundary meets the circle) the junctions get that `f` and the nodes strictly between two
/// consecutive junctions share one radius, solved so that the polygon of the wedge has the area
/// `r^2 theta / 2` of its circular sector. A wedge of one interval has no free node and keeps `f`.
fn scales(nodes: &[Node], what: &str) -> Result<Vec<f64>, OpError> {
    let n = nodes.len();
    if n < 3 {
        return Err(bad(format!("{what} has {n} node(s); at least 3 are needed")));
    }
    let gap = |i: usize| if i + 1 < n { nodes[i + 1].theta - nodes[i].theta } else { nodes[0].theta + TAU - nodes[i].theta };
    let mut sum = 0.0;
    for i in 0..n {
        let g = gap(i);
        if g >= std::f64::consts::PI {
            return Err(bad(format!("{what} has an angular gap of {g:.3} rad; refine it first")));
        }
        sum += g.fm_sin();
    }
    let f = (TAU / sum).sqrt();
    let mut out = vec![f; n];
    let Some(first) = nodes.iter().position(|x| x.junction) else { return Ok(out) };
    // Walk the wedges from junction to junction, cyclically.
    let mut start = first;
    loop {
        let mut m = 1;
        while !nodes[(start + m) % n].junction {
            m += 1;
        }
        if m >= 2 {
            let g: Vec<f64> = (0..m).map(|k| gap((start + k) % n)).collect();
            let theta: f64 = g.iter().sum();
            let inner: f64 = g[1..m - 1].iter().map(|x| x.fm_sin()).sum();
            let b = (g[0].fm_sin() + g[m - 1].fm_sin()) * f;
            // inner rho^2 + b rho - theta = 0 in units of r (rho = scale).
            let rho = if inner.abs() < 1e-14 { theta / b } else { (-b + (b * b + 4.0 * inner * theta).sqrt()) / (2.0 * inner) };
            for k in 1..m {
                out[(start + k) % n] = rho;
            }
        }
        start = (start + m) % n;
        if start == first {
            break;
        }
    }
    Ok(out)
}

/// True if a region boundary (an edge in the plane of the circle) ends at topology vertex `tv`.
fn is_junction(t: &dyn TopologyView, tv: EntityId, own: &[EntityId], axis: Vector3) -> bool {
    t.coboundary(tv).iter().filter(|i| i.cell.kind() == EntityKind::TopoEdge && !own.contains(&i.cell)).any(|i| {
        let (Ok(p0), Ok(p1)) = (edge_point(t, i.cell, 0.0), edge_point(t, i.cell, 1.0)) else { return false };
        let d = p1 - p0;
        let len = d.norm();
        len > 1e-12 && d.dot(axis).abs() <= 1e-9 * len
    })
}

/// A node's move: the axis line and the radial scale.
#[derive(Clone, Copy)]
struct Claim {
    center: Point3,
    axis: Vector3,
    s: f64,
}

/// One circle's nodes with their scales, for the lookup of column nodes by angle.
struct Table {
    radius: f64,
    center: Point3,
    axis: Vector3,
    u: Vector3,
    w: Vector3,
    rows: Vec<(f64, f64)>,
}

impl Table {
    fn angle(&self, d: Vector3) -> f64 {
        d.dot(self.w).fm_atan2(d.dot(self.u))
    }
    /// Scale of the circle node at the angle of `d`, within 1e-9 rad.
    fn scale_at(&self, d: Vector3) -> Option<f64> {
        let th = self.angle(d);
        self.rows
            .iter()
            .find(|(a, _)| {
                let x = (a - th).rem_euclid(TAU);
                x < 1e-9 || TAU - x < 1e-9
            })
            .map(|r| r.1)
    }
}

/// New positions `(vertex, point)` and a report, for the selection. Pure.
fn plan(
    m: &dyn MeshRead,
    t: &dyn TopologyView,
    curves: &[EntityId],
    surfaces: &[EntityId],
) -> Result<(Vec<(usize, Point3)>, Report), OpError> {
    let mut edges: Vec<EntityId> = curves.to_vec();
    for &f in surfaces {
        if !t.is_alive(f) || f.kind() != EntityKind::TopoFace {
            return Err(bad(format!("{f} is not a live face")));
        }
        let circ: Vec<EntityId> = t.face_edges(f).iter().copied().filter(|&e| circle_of(t, e).is_some()).collect();
        if circ.is_empty() {
            return Err(bad(format!("face {f} has no circular boundary edge")));
        }
        edges.extend(circ);
    }
    for &e in curves {
        if !t.is_alive(e) || e.kind() != EntityKind::TopoEdge {
            return Err(bad(format!("{e} is not a live edge")));
        }
    }
    edges.sort();
    edges.dedup();
    let circles = group_circles(t, &edges)?;

    // Mesh vertices by the model entity they are classified on.
    let mut on: BTreeMap<EntityId, Vec<usize>> = BTreeMap::new();
    for v in 0..m.count(MeshEntityKind::Vertex) {
        on.entry(m.vertex_class(VertexIx::new(v)).entity).or_default().push(v);
    }
    let nodes_of = |id: EntityId| on.get(&id).map_or(&[][..], Vec::as_slice);

    let mut claims: BTreeMap<usize, Claim> = BTreeMap::new();
    let mut report =
        Report { circles: Vec::new(), moved: 0, hung: 0, blocked: 0, conflicts: 0, blocked_nodes: Vec::new(), conflict_nodes: Vec::new() };
    let mut tables: Vec<Table> = Vec::new();
    for c in &circles {
        let mut vs: Vec<(usize, bool)> = Vec::new();
        for &e in &c.edges {
            vs.extend(nodes_of(e).iter().map(|&v| (v, false)));
            for inc in t.boundary(e) {
                if inc.cell.kind() == EntityKind::TopoVertex {
                    let j = is_junction(t, inc.cell, &c.edges, c.axis);
                    vs.extend(nodes_of(inc.cell).iter().map(|&v| (v, j)));
                }
            }
        }
        vs.sort_unstable();
        vs.dedup();
        let (u, w) = frame_of(c.axis);
        let mut nodes = Vec::with_capacity(vs.len());
        for &(v, junction) in &vs {
            let d = m.point(v) - c.center;
            let dev = ((d - c.axis * d.dot(c.axis)).norm() - c.radius).abs().max(d.dot(c.axis).abs());
            if dev > ON_CIRCLE * c.radius {
                return Err(bad(format!(
                    "node {v} of circle {:?} is {dev:.3e} off the model circle (radius {}); \
                     was the circle already preserved or smoothed off its curve?",
                    c.edges, c.radius
                )));
            }
            nodes.push(Node { v, theta: d.dot(w).fm_atan2(d.dot(u)), junction });
        }
        nodes.sort_by(|a, b| a.theta.total_cmp(&b.theta).then(a.v.cmp(&b.v)));
        let sc = scales(&nodes, &format!("circle {:?}", c.edges))?;
        for (nd, s) in nodes.iter().zip(&sc) {
            claims.insert(nd.v, Claim { center: c.center, axis: c.axis, s: *s });
        }
        let smax = sc.iter().copied().fold(f64::MIN, f64::max);
        report.circles.push(CircleReport {
            edges: c.edges.clone(),
            radius: c.radius,
            nodes: nodes.len(),
            junctions: nodes.iter().filter(|x| x.junction).count(),
            max_scale: smax,
        });
        tables.push(Table {
            radius: c.radius,
            center: c.center,
            axis: c.axis,
            u,
            w,
            rows: nodes.iter().zip(&sc).map(|(nd, s)| (nd.theta, *s)).collect(),
        });
    }

    // Face nodes (axial layers, seams) take the scale of the circle node in their column.
    for &s in surfaces {
        let own: Vec<usize> =
            circles.iter().enumerate().filter(|(_, c)| t.face_edges(s).iter().any(|e| c.edges.contains(e))).map(|(i, _)| i).collect();
        let tab = &tables[own[0]];
        let mut ids: Vec<EntityId> = vec![s];
        for &e in t.face_edges(s) {
            ids.push(e);
            for inc in t.boundary(e) {
                if inc.cell.kind() == EntityKind::TopoVertex {
                    ids.push(inc.cell);
                }
            }
        }
        for id in ids {
            for &v in nodes_of(id) {
                if claims.contains_key(&v) {
                    continue;
                }
                let d = m.point(v) - tab.center;
                let rho = (d - tab.axis * d.dot(tab.axis)).norm();
                if (rho - tab.radius).abs() > ON_CIRCLE * tab.radius {
                    return Err(bad(format!(
                        "node {v} of face {s} is at distance {rho} from the axis, not the radius {}: \
                         the face is not a cylinder about its circle",
                        tab.radius
                    )));
                }
                let sc = tab.scale_at(d).ok_or_else(|| {
                    bad(format!(
                        "node {v} of face {s} is not in a column of a node of its circle; the face mesh is not a sweep of the circle"
                    ))
                })?;
                claims.insert(v, Claim { center: tab.center, axis: tab.axis, s: sc });
            }
        }
    }

    let mut out = Vec::with_capacity(claims.len());
    for (&v, c) in &claims {
        let p = m.point(v);
        let d = p - c.center;
        let radial = d - c.axis * d.dot(c.axis);
        out.push((v, p + radial * (c.s - 1.0)));
    }
    report.moved = out.len();
    if !surfaces.is_empty() {
        let hung = hang_columns(m, t, &claims, &out, &mut report)?;
        out.extend(hung);
        out.sort_by_key(|x| x.0);
    }
    Ok((out, report))
}

/// The column edges of the mesh (wedge corner `i` to `i + 3`, hex corner `i` to `i + 4`) as a
/// compressed adjacency over the vertices.
struct ColumnGraph {
    start: Vec<u32>,
    adj: Vec<u32>,
}

impl ColumnGraph {
    fn new(m: &dyn MeshRead) -> Result<Self, OpError> {
        let nv = m.count(MeshEntityKind::Vertex);
        // The tags of `hang_columns` reserve the two largest u32 values.
        if u32::try_from(nv).is_err() || nv >= (u32::MAX - 2) as usize {
            return Err(bad(format!("{nv} vertices do not fit the 32-bit column graph")));
        }
        let nc = m.count(MeshEntityKind::Cell);
        const CHUNK: usize = 1 << 16;
        let parts: Vec<Vec<u64>> = (0..nc.div_ceil(CHUNK))
            .into_par_iter()
            .map(|k| {
                let mut v = Vec::new();
                for c in k * CHUNK..((k + 1) * CHUNK).min(nc) {
                    let ci = CellIx::new(c);
                    let off = match m.cell_shape(ci) {
                        CellShape::Wedge => 3,
                        CellShape::Hex => 4,
                        _ => continue,
                    };
                    let Some(cr) = m.cell_corners(ci) else { continue };
                    if !m.cell_active(ci) || cr.len() < 2 * off {
                        continue;
                    }
                    for i in 0..off {
                        let (a, b) = (cr[i].get() as u32, cr[i + off].get() as u32);
                        v.push((u64::from(a.min(b)) << 32) | u64::from(a.max(b)));
                    }
                }
                v
            })
            .collect();
        let mut all: Vec<u64> = parts.into_iter().flatten().collect();
        all.par_sort_unstable();
        all.dedup();
        let Ok(_) = u32::try_from(all.len() * 2) else {
            return Err(bad(format!("{} column edges do not fit the 32-bit column graph", all.len())));
        };
        let mut start = vec![0u32; nv + 1];
        for &e in &all {
            start[(e >> 32) as usize + 1] += 1;
            start[(e & 0xffff_ffff) as usize + 1] += 1;
        }
        for i in 0..nv {
            start[i + 1] += start[i];
        }
        let mut fill = start.clone();
        let mut adj = vec![0u32; all.len() * 2];
        for &e in &all {
            let (a, b) = ((e >> 32) as usize, (e & 0xffff_ffff) as usize);
            adj[fill[a] as usize] = b as u32;
            fill[a] += 1;
            adj[fill[b] as usize] = a as u32;
            fill[b] += 1;
        }
        Ok(ColumnGraph { start, adj })
    }

    fn neighbours(&self, v: usize) -> &[u32] {
        &self.adj[self.start[v] as usize..self.start[v + 1] as usize]
    }
}

/// The nodes that hang in the columns of the claimed nodes, with their moves: each takes the
/// displacement of the claimed node it hangs from. A column continues along column edges that are
/// parallel to the axis of the circle (within 0.1 rad) through interior nodes and through nodes of
/// caps perpendicular to the axis; it stops at a claimed node, and at a node on a model edge, a
/// vertex or a wall (counted as blocked: moving it would take it off its curve).
fn hang_columns(
    m: &dyn MeshRead,
    t: &dyn TopologyView,
    claims: &BTreeMap<usize, Claim>,
    moves: &[(usize, Point3)],
    report: &mut Report,
) -> Result<Vec<(usize, Point3)>, OpError> {
    const NONE: u32 = u32::MAX;
    const CLAIMED: u32 = u32::MAX - 1;
    let graph = ColumnGraph::new(m)?;
    let nv = m.count(MeshEntityKind::Vertex);
    let mut tag = vec![NONE; nv];
    for &v in claims.keys() {
        tag[v] = CLAIMED;
    }
    let mut cap_of: BTreeMap<EntityId, bool> = BTreeMap::new();
    let mut disps: Vec<Vector3> = Vec::new();
    let mut ok_class = |v: usize, axis: Vector3| -> bool {
        let e = m.vertex_class(VertexIx::new(v)).entity;
        match e.kind() {
            EntityKind::TopoVolume => true,
            EntityKind::TopoFace => {
                *cap_of.entry(e).or_insert_with(|| t.face_plane(e, 1e-9).ok().flatten().is_some_and(|(n, _)| n.cross(axis).norm() <= 1e-9))
            }
            _ => false,
        }
    };
    let mut hung: Vec<usize> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for &(v, np) in moves {
        let (c, p0) = (&claims[&v], m.point(v));
        let dv = np - p0;
        if dv.norm() == 0.0 {
            continue;
        }
        // At most one displacement per claimed node, and the graph checked `nv` below the tags.
        let id = u32::try_from(disps.len()).map_err(|_| bad("more displacements than a 32-bit tag holds"))?;
        disps.push(dv);
        stack.push(v);
        while let Some(a) = stack.pop() {
            let pa = m.point(a);
            for &b in graph.neighbours(a) {
                let b = b as usize;
                let d = m.point(b) - pa;
                let len = d.norm();
                if len == 0.0 || (d - c.axis * d.dot(c.axis)).norm() > 0.1 * len {
                    continue;
                }
                match tag[b] {
                    CLAIMED => {}
                    NONE => {
                        if ok_class(b, c.axis) {
                            tag[b] = id;
                            hung.push(b);
                            stack.push(b);
                        } else {
                            tag[b] = CLAIMED - 1;
                            report.blocked += 1;
                            if report.blocked_nodes.len() < SHOWN {
                                report.blocked_nodes.push(b);
                            }
                        }
                    }
                    k if k == CLAIMED - 1 => {}
                    k => {
                        if (disps[k as usize] - dv).norm() > 1e-9 * dv.norm() {
                            report.conflicts += 1;
                            if report.conflict_nodes.len() < SHOWN && !report.conflict_nodes.contains(&b) {
                                report.conflict_nodes.push(b);
                            }
                        }
                    }
                }
            }
        }
    }
    hung.sort_unstable();
    report.hung = hung.len();
    Ok(hung.iter().map(|&b| (b, m.point(b) + disps[tag[b] as usize])).collect())
}

/// Signed volume of every cell.
fn cell_volumes(m: &dyn MeshRead) -> Vec<f64> {
    (0..m.count(MeshEntityKind::Cell)).map(|c| cell_volume(m, CellIx::new(c))).collect()
}

/// First cell that had a positive volume in `before` and has none now.
fn first_inverted(before: &[f64], m: &dyn MeshRead) -> Option<usize> {
    before.iter().enumerate().find(|&(c, &b)| b > 0.0 && cell_volume(m, CellIx::new(c)) <= 0.0).map(|(c, _)| c)
}

impl TypedOp for MeshPreserveVolume {
    const NAME: &'static str = "mesh.preserve_volume";
    const NO_OUTPUTS: bool = true;

    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        ctx.resolve_kind(self.mesh, EntityKind::Mesh)?;
        let radial = self.method == Some(PreserveMethod::Radial);
        let (curves, surfaces) = match (&self.curves, &self.surfaces) {
            (Some(c), None) if !c.is_empty() && !radial => (c.as_slice(), &[][..]),
            (None, Some(s)) if !s.is_empty() => (&[][..], s.as_slice()),
            _ if radial => return Err(bad("method radial takes a non-empty `surfaces` list (and no `curves`)")),
            _ => return Err(bad("give exactly one non-empty list, `curves` or `surfaces`")),
        };
        let (moves, report, checks, warning, host, alloc) = {
            let meshes = ctx.layer::<MeshLayer>()?;
            let entry = meshes.get(self.mesh).ok_or(OpError::UnknownEntity(self.mesh))?;
            let model = ctx.layer::<ModelLayer>()?;
            let (moves, report, checks, warning) = if radial {
                let p = voltet::plan_radial(entry.mesh(), model.topo(), surfaces)?;
                (p.moves, p.report, p.checks, None)
            } else {
                let (moves, report) = plan(entry.mesh(), model.topo(), curves, surfaces)?;
                (moves, serde_json::to_string(&report).unwrap_or_default(), Vec::new(), column_warning(&report))
            };
            (moves, report, checks, warning, entry.mesh.clone_host(), meshes.alloc().clone())
        };
        if radial && moves.is_empty() {
            // Every shell is already exact: no node is written and the mesh is unchanged.
            ctx.info("preserve_volume.report", report, &[self.mesh]);
            return Ok(());
        }
        let mut host = host;
        let before = cell_volumes(&*host);
        for (v, p) in &moves {
            host.set_point(PointIx::new(*v), *p).map_err(|e| bad(e.to_string()))?;
        }
        if let Some(c) = first_inverted(&before, &*host) {
            return Err(bad(format!("the move would invert cell {c}; use more nodes on the circle or move fewer circles")));
        }
        if radial {
            let worst = voltet::readback(&*host, &checks);
            if worst > voltet::readback_tol() {
                return Err(bad(format!(
                    "the closed form did not hold (cumulative volume error {worst:.3e} after the move): \
                     a shell is not a straight cylinder between planar caps, or a selected face is missing"
                )));
            }
        }
        ctx.layer_mut::<MeshLayer>()?.replace_mesh(self.mesh, Arc::from(host), alloc).or_op()?;
        if let Some(w) = warning {
            ctx.warn("preserve_volume.columns", w, &[self.mesh]);
        }
        ctx.info("preserve_volume.report", report, &[self.mesh]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_mesh_api::MeshEdit;

    fn report(blocked: usize, conflicts: usize) -> Report {
        Report {
            circles: Vec::new(),
            moved: 0,
            hung: 0,
            blocked,
            conflicts,
            blocked_nodes: (0..blocked.min(SHOWN)).map(|i| 10 + i).collect(),
            conflict_nodes: (0..conflicts.min(SHOWN)).map(|i| 90 + i).collect(),
        }
    }

    #[test]
    fn the_column_warning_names_the_counts_and_the_first_nodes_and_is_silent_at_zero() {
        assert_eq!(column_warning(&report(0, 0)), None);
        let w = column_warning(&report(7, 0)).expect("blocked");
        assert!(w.contains("7 column nodes were not moved") && w.contains("first: 10, 11, 12, 13, 14)"), "{w}");
        assert!(!w.contains("two different displacements"), "{w}");
        let w = column_warning(&report(0, 2)).expect("conflicts");
        assert!(w.contains("2 column nodes were reached from two") && w.contains("first: 90, 91)"), "{w}");
        let w = column_warning(&report(1, 1)).expect("both");
        assert!(w.contains("1 column nodes were not moved") && w.contains("1 column nodes were reached"), "{w}");
    }

    #[test]
    fn a_move_that_flips_a_tet_is_found_and_a_shrink_is_not() {
        let mut m = sm_testkit::meshes::single_tet().expect("tet").mesh;
        let before = cell_volumes(&m);
        assert!((before[0] - 1.0 / 6.0).abs() < 1e-15);
        // Lowering the apex from z=1 to z=0.5 shrinks the tet but keeps its orientation.
        m.set_point(PointIx::new(3), Point3::new(0.0, 0.0, 0.5)).expect("move");
        assert_eq!(first_inverted(&before, &m), None);
        // Push the apex through the base plane: the tet is inverted.
        m.set_point(PointIx::new(3), Point3::new(0.0, 0.0, -0.5)).expect("move");
        assert_eq!(first_inverted(&before, &m), Some(0));
        // A cell that was already degenerate or inverted is not reported.
        assert_eq!(first_inverted(&[-1.0], &m), None);
    }
}
