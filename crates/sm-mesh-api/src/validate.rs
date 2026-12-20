//! Validators and content hashes. All of them work on any [`MeshRead`] implementor.
//!
//! [`validate`] checks everything that does not need coordinates; [`validate_geometry`] checks
//! that the stored orientation agrees with the coordinates. Findings carry a stable
//! [`ViolationCode`].

#![allow(clippy::needless_range_loop)] // dense-index loops over parallel columns are the clearest form here

use crate::classify::{ClassSet, Classification};
use crate::geometry::{cell_volume_centroid, face_geometry};
use crate::highorder::{face_node_count, node_count};
use crate::index::{CellIx, EdgeIx, FaceIx, FaceKind, MeshDim, MeshEntity, MeshEntityKind, Side, VertexIx};
use crate::read::MeshRead;
use crate::sets::{SetMembers, TagValues};
use crate::shape::{CellShape, LoopRelation, derive_corners, loop_relation, polygon_cycle};
use sm_core::{EntityId, EntityKind, Point3, Vector3};
use smallvec::SmallVec;
use std::collections::{BTreeMap, BTreeSet};

/// Stable machine-readable code of a [`Violation`]; [`ViolationCode::as_str`] never changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub enum ViolationCode {
    /// Ids are unordered, duplicated or of the wrong kind.
    IdsOrder,
    /// Columns or indices are inconsistent in size or out of range.
    IndexRange,
    /// A face loop is malformed.
    LoopInvalid,
    /// A face loop does not start at its smallest vertex.
    LoopNotCanonical,
    /// Faces are not in canonical `(left, right, loop)` order.
    FaceOrder,
    /// `left` is not lower than `right`, or the right cell disagrees with the face kind.
    FaceLeftRight,
    /// A cell's face list is not ascending / in range, or repeats a face.
    CellFacesOrder,
    /// A cell's sign for a face disagrees with `face_left` / `face_right`.
    CellSide,
    /// The face->cell incidence does not match the cell->face lists.
    Incidence,
    /// A cell's faces do not form a closed oriented surface (directed loop edges do not cancel).
    Closedness,
    /// A shape tag disagrees with the topology.
    ShapeTag,
    /// Template corners are missing, or do not realise the template faces.
    Corners,
    /// A high-order cell record is invalid.
    HighOrder,
    /// A face curve record is invalid.
    FaceCurve,
    /// A classification names a non-model entity.
    ClassEntity,
    /// A classification parameter does not fit the classified entity.
    ClassParam,
    /// A face, cell or edge is classified on an entity of the wrong dimension for its role.
    ClassKind,
    /// A sub-entity is classified on a higher-dimensional entity than its parent
    /// (for example an edge on a `TopoFace` with a vertex on a `TopoVolume`).
    ClassDimOrder,
    /// The reverse classification index disagrees with the per-entity columns.
    ClassIndex,
    /// Lineage columns are inconsistent.
    Lineage,
    /// A set is invalid.
    Set,
    /// A tag column is invalid.
    Tag,
    /// The edge table is inconsistent with the faces.
    EdgeTable,
    /// The geometry cache does not match the mesh.
    Cache,
    /// A cell volume is not positive.
    GeomVolume,
    /// A face normal does not point from its left cell towards its right cell (outward at one-cell faces).
    GeomNormal,
    /// A fan side tetrahedron has non-positive volume.
    GeomSideTet,
    /// A face is not planar within the tolerance.
    GeomPlanar,
    /// The Jacobian determinant of the mapped element of a linear wedge is zero or negative
    /// somewhere on the reference element, see [`wedge_jacobian_positive`].
    GeomJacobian,
    /// A dimension-2 cell's corner cycle is not right-handed about the normal of the face it is
    /// classified on (carrier sense applied), see [`validate_geometry_with`].
    GeomShellOrientation,
}

impl ViolationCode {
    /// The stable string form, `"group.detail"`.
    pub const fn as_str(self) -> &'static str {
        use ViolationCode::*;
        match self {
            IdsOrder => "ids.order",
            IndexRange => "index.range",
            LoopInvalid => "loop.invalid",
            LoopNotCanonical => "loop.canonical",
            FaceOrder => "face.order",
            FaceLeftRight => "face.left_right",
            CellFacesOrder => "cell.faces_order",
            CellSide => "cell.side",
            Incidence => "cell.incidence",
            Closedness => "cell.closed",
            ShapeTag => "shape.tag",
            Corners => "shape.corners",
            HighOrder => "highorder.cell",
            FaceCurve => "highorder.face_curve",
            ClassEntity => "class.entity",
            ClassParam => "class.param",
            ClassKind => "class.kind",
            ClassDimOrder => "class.dim_order",
            ClassIndex => "class.index",
            Lineage => "lineage",
            Set => "set",
            Tag => "tag",
            EdgeTable => "edges.table",
            Cache => "cache",
            GeomVolume => "geom.volume",
            GeomNormal => "geom.normal",
            GeomSideTet => "geom.side_tet",
            GeomPlanar => "geom.planar",
            GeomJacobian => "geom.jacobian",
            GeomShellOrientation => "geom.shell_orientation",
        }
    }
}

/// One validation finding. `#[non_exhaustive]` (W0g r4): build it with [`Violation::new`];
/// fields added later are `#[serde(default)]`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct Violation {
    /// Stable code.
    pub code: ViolationCode,
    /// The offending entity, if one can be named.
    pub entity: Option<MeshEntity>,
    /// Human-readable detail.
    pub detail: String,
}

impl Violation {
    /// A finding with `code`, the offending `entity` (if one can be named) and a `detail` text.
    pub fn new(code: ViolationCode, entity: Option<MeshEntity>, detail: impl Into<String>) -> Self {
        Self { code, entity, detail: detail.into() }
    }
}

impl core::fmt::Display for Violation {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "[{}] ", self.code.as_str())?;
        if let Some(e) = self.entity {
            write!(f, "{e:?}: ")?;
        }
        f.write_str(&self.detail)
    }
}

struct Sink(Vec<Violation>);
impl Sink {
    fn add(&mut self, code: ViolationCode, entity: Option<MeshEntity>, detail: impl Into<String>) {
        self.0.push(Violation::new(code, entity, detail));
    }
}

/// Topological validation. Empty result means valid. Checks ids and column sizes, loops,
/// canonical order, the orientation rule in both directions, closedness (directed loop edges
/// cancel per cell), shape tags and template corners, high-order and face-curve records,
/// classification (kinds, parameters, dimension order including edges, reverse index), lineage,
/// sets, tags, the edge table and the geometry cache.
///
/// For a dimension-2 mesh ([`MeshRead::dim`]) facets must have exactly two vertices and are not
/// rotated, closedness means the directed facets of a cell chain into one cycle, every cell
/// carries its vertex cycle as corners, cells lie on face entities and boundary facets on edge
/// entities, and there is no edge table.
pub fn validate(m: &dyn MeshRead) -> Vec<Violation> {
    let mut s = Sink(Vec::new());
    let dim = m.dim();
    let (nv, nf, nc) = (m.count(MeshEntityKind::Vertex), m.count(MeshEntityKind::Face), m.count(MeshEntityKind::Cell));
    let ne = m.count(MeshEntityKind::Edge);
    let co = m.coords();
    let np = co.len();
    if co.y.len() != np || co.z.len() != np || np < nv {
        s.add(ViolationCode::IndexRange, None, "coordinate arrays have inconsistent lengths or fewer points than vertices");
        return s.0;
    }
    let cols = m.columns();
    if cols.face_vertex_offsets.len() != nf + 1
        || cols.face_left.len() != nf
        || cols.face_right.len() != nf
        || cols.cell_face_offsets.len() != nc + 1
    {
        s.add(ViolationCode::IndexRange, None, "topology column sizes disagree with the entity counts");
        return s.0;
    }

    // ids
    for (k, n) in [(MeshEntityKind::Vertex, nv), (MeshEntityKind::Edge, ne), (MeshEntityKind::Face, nf), (MeshEntityKind::Cell, nc)] {
        let want = match k {
            MeshEntityKind::Vertex => EntityKind::MeshVertex,
            MeshEntityKind::Edge => EntityKind::MeshEdge,
            MeshEntityKind::Face => EntityKind::MeshFace,
            MeshEntityKind::Cell => EntityKind::MeshCell,
        };
        for i in 0..n {
            let id = m.id(k, i as u32);
            if id.kind() != want || (i > 0 && m.id(k, i as u32 - 1) >= id) || m.index_of(id) != Some(i as u32) {
                s.add(
                    ViolationCode::IdsOrder,
                    Some(MeshEntity::from_parts(k, i as u32)),
                    format!("{want:?} id is wrong kind, not ascending, or not found by index_of"),
                );
                break;
            }
        }
    }
    if m.mesh_id().kind() != EntityKind::Mesh {
        s.add(ViolationCode::IdsOrder, None, "mesh id is not of kind Mesh");
    }

    // faces
    let mut loops_ok = vec![true; nf];
    for f in 0..nf {
        let fi = FaceIx::new(f);
        let e = Some(MeshEntity::Face(fi));
        let l = m.face_vertices(fi);
        let mut sorted = l.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        if !dim.facet_len_ok(l.len()) || sorted.len() != l.len() || l.iter().any(|v| v.get() >= nv) {
            s.add(
                ViolationCode::LoopInvalid,
                e,
                "loop has the wrong number of vertices for the mesh dimension (< 3, or not 2 in dimension 2), repeats a vertex, or names a missing vertex",
            );
            loops_ok[f] = false;
            continue;
        }
        if dim == MeshDim::Three && l[0] != sorted[0] {
            s.add(ViolationCode::LoopNotCanonical, e, "loop does not start at its smallest vertex");
        }
        let (left, right, kind) = (m.face_left(fi), m.face_right(fi), m.face_kind(fi));
        if left.get() >= nc || right.is_some_and(|r| r.get() >= nc) {
            s.add(ViolationCode::IndexRange, e, "face cell out of range");
            loops_ok[f] = false;
            continue;
        }
        match (kind, right) {
            (FaceKind::Interior, None) => s.add(ViolationCode::FaceLeftRight, e, "Interior face has no right cell"),
            (FaceKind::Interior, Some(r)) if left >= r => s.add(ViolationCode::FaceLeftRight, e, "left cell is not lower than right"),
            (FaceKind::Boundary | FaceKind::NonConformal | FaceKind::PartitionCut, Some(_)) => {
                s.add(ViolationCode::FaceLeftRight, e, format!("{kind:?} face must have exactly one cell"))
            }
            _ => {}
        }
    }
    for f in 1..nf {
        if !loops_ok[f] || !loops_ok[f - 1] {
            continue;
        }
        let (a, b) = (FaceIx::new(f - 1), FaceIx::new(f));
        let key = |x: FaceIx| (m.face_left(x), m.face_right(x).map_or(u32::MAX, |c| c.0), m.face_vertices(x));
        if key(a) >= key(b) {
            s.add(ViolationCode::FaceOrder, Some(MeshEntity::Face(b)), "faces are not strictly ascending by (left, right, loop)");
        }
    }

    // cells -> faces, incidence
    let mut seen: Vec<Vec<(CellIx, Side)>> = vec![Vec::new(); nf];
    let mut cell_ok = vec![true; nc];
    for c in 0..nc {
        let ci = CellIx::new(c);
        let mut prev: Option<FaceIx> = None;
        for &sf in m.cell_faces(ci) {
            let face = sf.face();
            if face.get() >= nf || prev.is_some_and(|p| p >= face) {
                s.add(ViolationCode::CellFacesOrder, Some(MeshEntity::Cell(ci)), "faces out of range, repeated or not ascending");
                cell_ok[c] = false;
                break;
            }
            prev = Some(face);
            let expect = if m.face_left(face) == ci { Side::Left } else { Side::Right };
            if sf.side() != expect {
                s.add(ViolationCode::CellSide, Some(MeshEntity::Cell(ci)), format!("sign for face {face:?} disagrees with face_left"));
            }
            seen[face.get()].push((ci, sf.side()));
        }
    }
    for (f, got) in seen.iter().enumerate() {
        if !loops_ok[f] {
            continue;
        }
        let fi = FaceIx::new(f);
        let expect: Vec<(CellIx, Side)> =
            std::iter::once((m.face_left(fi), Side::Left)).chain(m.face_right(fi).map(|c| (c, Side::Right))).collect();
        if *got != expect {
            s.add(ViolationCode::Incidence, Some(MeshEntity::Face(fi)), "cell incidence does not match cell_faces");
        }
    }

    // per cell: closedness, shape, corners, high order
    for c in 0..nc {
        if !cell_ok[c] || m.cell_faces(CellIx::new(c)).iter().any(|sf| !loops_ok[sf.face().get()]) {
            continue;
        }
        validate_cell(m, CellIx::new(c), np, &mut s);
    }

    face_curve_rules(m, np, &loops_ok, &mut s);

    classification_rules(m, nv, nf, nc, &loops_ok, &mut s);

    lineage_rules(m, nc, &mut s);

    ho_needs_edge_table_rule(m, nf, nc, &mut s);
    set_tag_rules(m, nv, nf, nc, &mut s);
    edge_table_rules(m, nf, &loops_ok, &mut s);

    if let Some(g) = m.geometry_cache() {
        let ok = g.rule == m.geometry_rule()
            && g.face_area.len() == nf
            && g.face_centroid.len() == nf
            && g.face_apex.len() == nf
            && g.cell_volume.len() == nc
            && g.cell_centroid.len() == nc;
        if !ok {
            s.add(ViolationCode::Cache, None, "geometry cache rule or sizes do not match the mesh");
        } else if g.connectivity_hash != connectivity_hash(m) {
            s.add(ViolationCode::Cache, None, "geometry cache was computed for different connectivity");
        } else if g.coordinate_hash != coordinate_hash(m) {
            s.add(ViolationCode::Cache, None, "geometry cache was computed for different coordinates");
        }
    }
    let _ = ne;
    s.0
}

/// Whether face `f`'s loop is valid for the mesh dimension (length, no repeated vertex, vertices
/// in range) and the face's cells exist. Mirrors the flag `validate` derives while checking
/// faces (without reporting). Allocation-free for loops up to 16 vertices and read-only, so
/// callers may evaluate it for all faces in parallel and pass the flags to
/// [`validate_classification_with`] and [`validate_records_with`].
pub fn face_loop_ok(m: &dyn MeshRead, f: FaceIx) -> bool {
    let l = m.face_vertices(f);
    let nv = m.count(MeshEntityKind::Vertex);
    let nc = m.count(MeshEntityKind::Cell);
    // Distinct check without sorting: pairwise for short loops, sort a stack copy otherwise.
    let distinct = if l.len() <= 8 {
        (1..l.len()).all(|i| !l[..i].contains(&l[i]))
    } else {
        let mut t: SmallVec<[VertexIx; 16]> = SmallVec::from_slice(l);
        t.sort_unstable();
        t.windows(2).all(|w| w[0] != w[1])
    };
    m.dim().facet_len_ok(l.len())
        && distinct
        && l.iter().all(|v| v.get() < nv)
        && m.face_left(f).get() < nc
        && m.face_right(f).is_none_or(|r| r.get() < nc)
}

fn loops_ok_of(m: &dyn MeshRead) -> Vec<bool> {
    (0..m.count(MeshEntityKind::Face)).map(|f| face_loop_ok(m, FaceIx::new(f))).collect()
}

/// The classification rules of [`validate`] (kinds, parameters, dimension order including edges,
/// reverse index) plus the lineage rule, without the rest of the checks.
///
/// **Precondition.** The structural checks of [`validate`] pass: column sizes agree with the
/// counts, indices are in range, the id tables are sound. The function computes its own
/// per-face "loop is valid" flags (so a bad loop only skips the dimension-order test of that
/// face) but does not otherwise defend against a structurally broken view; run [`validate`]
/// when the input is untrusted. For a mesh that passes the structural checks the result is
/// exactly the classification and lineage subset of the violations [`validate`] reports, in
/// the same order. Builders use it to re-check what their input can break.
pub fn validate_classification(m: &dyn MeshRead) -> Vec<Violation> {
    validate_classification_with(m, &loops_ok_of(m))
}

/// [`validate_classification`] with the per-face loop flags supplied (one [`face_loop_ok`] per
/// face, in face order), so a caller that also runs [`validate_records_with`] computes them once.
/// Returns an empty list if `loops_ok.len()` is not the face count.
pub fn validate_classification_with(m: &dyn MeshRead, loops_ok: &[bool]) -> Vec<Violation> {
    let mut s = Sink(Vec::new());
    if loops_ok.len() != m.count(MeshEntityKind::Face) {
        return s.0;
    }
    let (nv, nf, nc) = (m.count(MeshEntityKind::Vertex), m.count(MeshEntityKind::Face), m.count(MeshEntityKind::Cell));
    classification_rules(m, nv, nf, nc, loops_ok, &mut s);
    lineage_rules(m, nc, &mut s);
    s.0
}

/// The record rules of [`validate`]: high-order cell records (count, node range, corner
/// prefix), face-curve records (count, node range, loop prefix), the edge table that
/// edge-slot nodes need, and the shape rules of sets and tags (ids, order, member range,
/// lengths).
///
/// Same precondition as [`validate_classification`]: the structural checks of [`validate`]
/// pass. Violations are reported cell by cell, then face curves, then sets and tags (a
/// different order than [`validate`], which interleaves them with the cell checks).
pub fn validate_records(m: &dyn MeshRead) -> Vec<Violation> {
    validate_records_with(m, &loops_ok_of(m))
}

/// [`validate_records`] with the per-face loop flags supplied (see
/// [`validate_classification_with`]). Returns an empty list if `loops_ok.len()` is not the face
/// count.
pub fn validate_records_with(m: &dyn MeshRead, loops_ok: &[bool]) -> Vec<Violation> {
    let mut s = Sink(Vec::new());
    if loops_ok.len() != m.count(MeshEntityKind::Face) {
        return s.0;
    }
    let (nv, nf, nc) = (m.count(MeshEntityKind::Vertex), m.count(MeshEntityKind::Face), m.count(MeshEntityKind::Cell));
    let np = m.coords().len();
    for c in 0..nc {
        validate_high_order(m, CellIx::new(c), np, &mut s);
    }
    face_curve_rules(m, np, loops_ok, &mut s);
    ho_needs_edge_table_rule(m, nf, nc, &mut s);
    set_tag_rules(m, nv, nf, nc, &mut s);
    s.0
}

/// Dimension-2 cell: the directed facets chain into one cycle, the tag matches, and the corners
/// are that cycle in boundary order.
fn validate_cell_2d(m: &dyn MeshRead, ci: CellIx, s: &mut Sink) {
    let e = Some(MeshEntity::Cell(ci));
    let faces = m.cell_faces(ci);
    let directed: Vec<[VertexIx; 2]> = faces
        .iter()
        .filter_map(|sf| {
            let l = m.face_vertices(sf.face());
            (l.len() == 2).then(|| if sf.side() == Side::Left { [l[0], l[1]] } else { [l[1], l[0]] })
        })
        .collect();
    let refs: Vec<&[VertexIx]> = directed.iter().map(|d| d.as_slice()).collect();
    let Some(cyc) = polygon_cycle(&refs) else {
        s.add(ViolationCode::Closedness, e, "directed facets do not chain into one closed cycle");
        return;
    };
    let detected = CellShape::detect(cyc.len(), &vec![2; faces.len()]);
    let shape = m.cell_shape(ci);
    if shape != detected {
        s.add(ViolationCode::ShapeTag, e, format!("tag {shape:?} but topology is {detected:?}"));
    }
    match m.cell_corners(ci) {
        None => s.add(ViolationCode::Corners, e, "a dimension-2 cell must carry its vertex cycle as corners"),
        Some(ov) if loop_relation(ov, &cyc) != Some(LoopRelation::Same) => {
            s.add(ViolationCode::Corners, e, "corners are not the cell's vertex cycle in boundary order")
        }
        Some(_) => {}
    }
}

fn validate_cell(m: &dyn MeshRead, ci: CellIx, np: usize, s: &mut Sink) {
    if m.dim() == MeshDim::Two {
        validate_cell_2d(m, ci, s);
        validate_high_order(m, ci, np, s);
        return;
    }
    let e = Some(MeshEntity::Cell(ci));
    let faces = m.cell_faces(ci);
    // Outward loops, as slices of directed edges.
    let mut dir: Vec<(u32, u32)> = Vec::new();
    let mut verts: Vec<VertexIx> = Vec::new();
    for sf in faces {
        let l = m.face_vertices(sf.face());
        let n = l.len();
        for i in 0..n {
            let (a, b) = (l[i], l[(i + 1) % n]);
            dir.push(if sf.side() == Side::Left { (a.0, b.0) } else { (b.0, a.0) });
        }
        verts.extend_from_slice(l);
    }
    dir.sort_unstable();
    let closed = dir.windows(2).all(|w| w[0] != w[1]) && dir.iter().all(|&(a, b)| dir.binary_search(&(b, a)).is_ok());
    if !closed {
        s.add(ViolationCode::Closedness, e, "directed loop edges do not cancel: not a closed oriented surface");
    }
    verts.sort_unstable();
    verts.dedup();
    let sizes: Vec<usize> = faces.iter().map(|sf| m.face_vertices(sf.face()).len()).collect();
    let detected = CellShape::detect(verts.len(), &sizes);
    let shape = m.cell_shape(ci);
    let corners = m.cell_corners(ci);
    match (shape, corners) {
        (CellShape::Polyhedron, None) => {
            if detected != CellShape::Polyhedron && closed {
                let loops: Vec<Vec<VertexIx>> = faces
                    .iter()
                    .map(|sf| {
                        let l = m.face_vertices(sf.face());
                        if sf.side() == Side::Left { l.to_vec() } else { l.iter().rev().copied().collect() }
                    })
                    .collect();
                let refs: Vec<&[VertexIx]> = loops.iter().map(Vec::as_slice).collect();
                if derive_corners(detected, &refs).is_some() {
                    s.add(ViolationCode::ShapeTag, e, format!("tagged Polyhedron but the topology is a {detected:?}"));
                }
            }
        }
        (CellShape::Polyhedron, Some(_)) => s.add(ViolationCode::Corners, e, "a polyhedron cannot carry template corners"),
        (_, None) => s.add(ViolationCode::Corners, e, format!("{shape:?} cell has no corner list")),
        (sh, Some(ov)) => {
            if sh != detected {
                s.add(ViolationCode::ShapeTag, e, format!("tag {sh:?} but topology is {detected:?}"));
            }
            if sh.vertex_count() != Some(ov.len()) || ov.iter().any(|v| verts.binary_search(v).is_err()) {
                s.add(ViolationCode::Corners, e, "corner list does not fit the shape or names foreign vertices");
            } else {
                for lf in sh.local_faces() {
                    let want: Vec<VertexIx> = lf.iter().map(|&i| ov[i as usize]).collect();
                    let ok = faces.iter().any(|sf| {
                        loop_relation(&want, m.face_vertices(sf.face()))
                            == Some(if sf.side() == Side::Left { LoopRelation::Same } else { LoopRelation::Reversed })
                    });
                    if !ok {
                        s.add(ViolationCode::Corners, e, format!("template face {lf:?} not found with outward orientation"));
                    }
                }
            }
        }
    }
    validate_high_order(m, ci, np, s);
}

fn validate_high_order(m: &dyn MeshRead, ci: CellIx, np: usize, s: &mut Sink) {
    let e = Some(MeshEntity::Cell(ci));
    let shape = m.cell_shape(ci);
    let corners = m.cell_corners(ci);
    if let Some(h) = m.high_order_cell(ci) {
        match (corners, node_count(shape, h.degree, h.basis)) {
            _ if shape.is_general() => {
                s.add(ViolationCode::HighOrder, e, "polyhedra and polygons cannot carry a high-order record (use face curves)")
            }
            (_, _) if h.degree < 2 => s.add(ViolationCode::HighOrder, e, "stored degree must be >= 2"),
            (_, None) => s.add(ViolationCode::HighOrder, e, "unsupported (shape, degree, basis)"),
            (_, Some(n)) if n != h.nodes.len() => {
                s.add(ViolationCode::HighOrder, e, format!("expected {n} nodes, found {}", h.nodes.len()))
            }
            (Some(ov), Some(_)) => {
                if h.nodes.iter().any(|p| p.get() >= np) {
                    s.add(ViolationCode::HighOrder, e, "node out of range");
                } else if h.nodes.iter().zip(ov).any(|(p, v)| p.get() != v.get()) {
                    s.add(ViolationCode::HighOrder, e, "first nodes must equal the cell corners");
                }
            }
            (None, Some(_)) => s.add(ViolationCode::HighOrder, e, "cell has no corners"),
        }
    }
}

/// Face-curve rules: node count, node range, loop-vertex prefix.
fn face_curve_rules(m: &dyn MeshRead, np: usize, loops_ok: &[bool], s: &mut Sink) {
    for f in 0..loops_ok.len() {
        if !loops_ok[f] {
            continue;
        }
        let fi = FaceIx::new(f);
        if let Some(fc) = m.face_curve(fi) {
            let l = m.face_vertices(fi);
            let e = Some(MeshEntity::Face(fi));
            if face_node_count(l.len(), fc.degree, fc.basis) != Some(fc.nodes.len()) {
                s.add(ViolationCode::FaceCurve, e, "node count does not match (loop length, degree, basis)");
            } else if fc.nodes.iter().any(|n| n.get() >= np) {
                s.add(ViolationCode::FaceCurve, e, "node out of range");
            } else if fc.nodes.iter().zip(l).any(|(n, v)| n.get() != v.get()) {
                s.add(ViolationCode::FaceCurve, e, "curve nodes must start with the loop vertices in loop order");
            }
        }
    }
}

/// Lineage rules: parent exists with a lower index; an active cell's parent is inactive.
fn lineage_rules(m: &dyn MeshRead, nc: usize, s: &mut Sink) {
    for c in 0..nc {
        let ci = CellIx::new(c);
        if let Some(p) = m.cell_parent(ci) {
            let e = Some(MeshEntity::Cell(ci));
            if p.get() >= c {
                s.add(ViolationCode::Lineage, e, "parent must exist and have a lower index than its child");
            } else if m.cell_active(ci) && m.cell_active(p) {
                s.add(ViolationCode::Lineage, e, "an active cell's parent must be inactive");
            }
        }
    }
}

/// A dimension-3 mesh with edge-slot nodes needs a (fully classified) edge table, so every
/// extra node's class follows from its slot owner (`MeshRead::point_class`).
fn ho_needs_edge_table_rule(m: &dyn MeshRead, nf: usize, nc: usize, s: &mut Sink) {
    let dim = m.dim();
    if dim == MeshDim::Three && m.edges().is_none() {
        let cell = (0..nc).find(|c| m.high_order_cell(CellIx::new(*c)).is_some()).map(|c| MeshEntity::Cell(CellIx::new(c)));
        let face = (0..nf).find(|f| m.face_curve(FaceIx::new(*f)).is_some()).map(|f| MeshEntity::Face(FaceIx::new(f)));
        if let Some(e) = cell.or(face) {
            s.add(
                ViolationCode::HighOrder,
                Some(e),
                "high-order cells and face curves need an edge table (their edge nodes take the class of their edge)",
            );
        }
    }
}

fn classification_rules(m: &dyn MeshRead, nv: usize, nf: usize, nc: usize, loops_ok: &[bool], s: &mut Sink) {
    let dim = m.dim();
    let check = |k: MeshEntityKind, ix: usize, s: &mut Sink| -> Option<u8> {
        let c = m.classification(k, ix as u32);
        let e = Some(MeshEntity::from_parts(k, ix as u32));
        let Some(d) = c.dim() else {
            s.add(ViolationCode::ClassEntity, e, format!("classified on {:?}, not a model/partition entity", c.entity.kind()));
            return None;
        };
        if !c.param.fits(c.entity.kind()) {
            s.add(ViolationCode::ClassParam, e, format!("parameter {:?} does not fit {:?}", c.param, c.entity.kind()));
        }
        Some(d)
    };
    let vdim: Vec<Option<u8>> = (0..nv).map(|i| check(MeshEntityKind::Vertex, i, s)).collect();
    let fdim: Vec<Option<u8>> = (0..nf).map(|i| check(MeshEntityKind::Face, i, s)).collect();
    // Faces at least as high-dimensional as every vertex need no per-vertex scan.
    let vmax = vdim.iter().flatten().copied().max().unwrap_or(0);
    for c in 0..nc {
        let cl = m.classification(MeshEntityKind::Cell, c as u32);
        let _ = check(MeshEntityKind::Cell, c, s);
        if cl.dim().is_some() && !dim.accepts_cell(cl.entity.kind()) {
            s.add(
                ViolationCode::ClassKind,
                Some(MeshEntity::Cell(CellIx::new(c))),
                format!("cells of a {dim:?} mesh must be classified on an entity of that dimension, not {:?}", cl.entity.kind()),
            );
        }
    }
    for f in 0..nf {
        let fi = FaceIx::new(f);
        let fc = m.face_class(fi);
        let k = fc.entity.kind();
        if fc.dim().is_none() {
            continue;
        }
        if !dim.accepts_facet(m.face_kind(fi), k) {
            s.add(ViolationCode::ClassKind, Some(MeshEntity::Face(fi)), format!("{:?} face classified on {k:?}", m.face_kind(fi)));
        }
        if loops_ok[f]
            && let Some(fd) = fdim[f]
            && fd < vmax
            && m.face_vertices(fi).iter().any(|v| vdim[v.get()].is_some_and(|d| d > fd))
        {
            s.add(
                ViolationCode::ClassDimOrder,
                Some(MeshEntity::Face(fi)),
                "a face vertex is classified on a higher-dimensional entity than the face",
            );
        }
    }
    if let Some(t) = m.edges() {
        let mut edim: Vec<Option<u8>> = Vec::with_capacity(t.len());
        for (i, c) in t.class.iter().enumerate() {
            let e = Some(MeshEntity::Edge(EdgeIx::new(i)));
            let d = c.dim();
            if d.is_none() {
                s.add(ViolationCode::ClassEntity, e, "edge classified on a non model/partition entity");
            } else if !c.param.fits(c.entity.kind()) {
                s.add(ViolationCode::ClassParam, e, "edge parameter does not fit the classified entity");
            }
            edim.push(d);
            if let (Some(d), Some([a, b])) = (d, t.vertices.get(i))
                && [a, b].iter().any(|v| vdim.get(v.get()).copied().flatten().is_some_and(|vd| vd > d))
            {
                s.add(ViolationCode::ClassDimOrder, e, "an edge vertex is classified on a higher-dimensional entity than the edge");
            }
        }
        for f in 0..nf.min(t.face_off.len().saturating_sub(1)) {
            if let Some(fd) = fdim[f] {
                for fe in t.of_face(FaceIx::new(f)) {
                    if edim.get(fe.edge.get()).copied().flatten().is_some_and(|d| d > fd) {
                        s.add(
                            ViolationCode::ClassDimOrder,
                            Some(MeshEntity::Edge(fe.edge)),
                            format!("edge is classified above its face {f}"),
                        );
                    }
                }
            }
        }
    }
    // Reverse index must equal the recomputed one.
    let mut want: BTreeMap<EntityId, ClassSet> = BTreeMap::new();
    // Consecutive entities usually share a class: look the map up only when it changes.
    macro_rules! group {
        ($n:expr, $ent:expr, $field:ident, $ix:ident) => {{
            let mut last: Option<EntityId> = None;
            let mut cur: Option<&mut ClassSet> = None;
            for i in 0..$n {
                let e: EntityId = $ent(i);
                if last != Some(e) {
                    last = Some(e);
                    cur = Some(want.entry(e).or_default());
                }
                if let Some(c) = cur.as_deref_mut() {
                    c.$field.push($ix::new(i));
                }
            }
        }};
    }
    group!(nv, |i| m.vertex_class(VertexIx::new(i)).entity, vertices, VertexIx);
    if let Some(t) = m.edges() {
        for (i, c) in t.class.iter().enumerate() {
            want.entry(c.entity).or_default().edges.push(EdgeIx::new(i));
        }
    }
    group!(nf, |i| m.face_class(FaceIx::new(i)).entity, faces, FaceIx);
    group!(nc, |i| m.cell_class(CellIx::new(i)).entity, cells, CellIx);
    let ents: Vec<EntityId> = want.keys().copied().collect();
    if m.classified_entities() != ents.as_slice() || want.iter().any(|(k, v)| m.classified_on(*k) != Some(v)) {
        s.add(ViolationCode::ClassIndex, None, "reverse classification index disagrees with the per-entity classifications");
    }
}

fn set_tag_rules(m: &dyn MeshRead, nv: usize, nf: usize, nc: usize, s: &mut Sink) {
    let sets = m.sets();
    let np = m.coords().len();
    for (i, st) in sets.iter().enumerate() {
        let n = match (&st.members, st.members.kind()) {
            (SetMembers::Points(_), _) => np,
            (_, MeshEntityKind::Vertex) => nv,
            (_, MeshEntityKind::Face) => nf,
            (_, MeshEntityKind::Cell) => nc,
            (_, MeshEntityKind::Edge) => 0,
        };
        if matches!(st.members, SetMembers::ShellSides(_)) && m.dim() != MeshDim::Two {
            s.add(ViolationCode::Set, None, format!("shell side set '{}' in a dimension-3 mesh", st.name));
        }
        let raw = st.members.raw();
        if st.id.kind() != EntityKind::MeshSet
            || (i > 0 && sets[i - 1].id >= st.id)
            || sets[..i].iter().any(|o| o.name == st.name)
            || raw.windows(2).any(|w| w[0] >= w[1])
            || st.members.max_index().is_some_and(|x| x as usize >= n)
        {
            s.add(
                ViolationCode::Set,
                None,
                format!("set '{}' is invalid (id kind/order, duplicate name, or members not ascending/in range)", st.name),
            );
        }
        if let SetMembers::Sides(v) = &st.members
            && v.iter().any(|sf| (sf.face().0 as usize) < nf && sf.side() == Side::Right && m.face_right(sf.face()).is_none())
        {
            s.add(ViolationCode::Set, None, format!("side set '{}' names the right side of a one-cell face", st.name));
        }
        if st.label.is_some() && sets[..i].iter().any(|o| o.label == st.label && o.members.kind() == st.members.kind()) {
            s.add(ViolationCode::Set, None, format!("set '{}' repeats label {:?} for its members kind", st.name, st.label));
        }
    }
    let tags = m.tags();
    for (i, t) in tags.iter().enumerate() {
        let n = m.count(t.target);
        if t.values.len() != n || (i > 0 && (tags[i - 1].target, &tags[i - 1].name) >= (t.target, &t.name)) {
            s.add(ViolationCode::Tag, None, format!("tag '{}' has wrong length, is duplicated, or is out of order", t.name));
        }
        if t.target == MeshEntityKind::Edge && m.edges().is_none() {
            s.add(ViolationCode::Tag, None, format!("edge tag '{}' without an edge table", t.name));
        }
    }
}

fn edge_table_rules(m: &dyn MeshRead, nf: usize, loops_ok: &[bool], s: &mut Sink) {
    if m.edges().is_some() && m.dim() == MeshDim::Two {
        s.add(ViolationCode::EdgeTable, None, "a dimension-2 mesh has no edge table (its facets are the edges)");
    } else if let Some(t) = m.edges() {
        let mut want: BTreeSet<[VertexIx; 2]> = BTreeSet::new();
        let mut face_ok = true;
        for f in 0..nf {
            if !loops_ok[f] {
                face_ok = false;
                continue;
            }
            let l = m.face_vertices(FaceIx::new(f));
            for i in 0..l.len() {
                want.insert(crate::edges::edge_key(l[i], l[(i + 1) % l.len()]));
            }
        }
        let have: Vec<[VertexIx; 2]> = t.vertices.clone();
        let consistent = t.ids.len() == have.len()
            && t.class.len() == have.len()
            && t.face_off.len() == nf + 1
            && t.ids.windows(2).all(|w| w[0] < w[1])
            && t.ids.iter().all(|i| i.kind() == EntityKind::MeshEdge)
            && have.windows(2).all(|w| w[0] < w[1])
            && have.iter().all(|[a, b]| a < b);
        if !consistent || (face_ok && have != want.iter().copied().collect::<Vec<_>>()) {
            s.add(ViolationCode::EdgeTable, None, "edge table is not the sorted unique edge set of the faces");
        } else if face_ok {
            for f in 0..nf {
                let l = m.face_vertices(FaceIx::new(f));
                let fe = t.of_face(FaceIx::new(f));
                let ok = fe.len() == l.len()
                    && (0..l.len()).all(|i| {
                        let (a, b) = (l[i], l[(i + 1) % l.len()]);
                        t.vertices.get(fe[i].edge.get()) == Some(&crate::edges::edge_key(a, b)) && fe[i].forward == (a < b)
                    });
                if !ok {
                    s.add(ViolationCode::EdgeTable, Some(MeshEntity::Face(FaceIx::new(f))), "face->edge incidence is wrong");
                    break;
                }
            }
        }
    }
}

/// Tolerances for [`validate_geometry`]. `#[non_exhaustive]` (W0g r4): build it with
/// [`GeomTol::new`] / `Default` and the `with_*` setters.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct GeomTol {
    /// Largest allowed distance of a face vertex from the face's best plane, relative to
    /// `sqrt(|area|)`.
    pub planarity: f64,
    /// Cells with volume at most this are reported (default 0: only non-positive volumes).
    pub min_volume: f64,
}

impl Default for GeomTol {
    fn default() -> Self {
        Self { planarity: 1e-6, min_volume: 0.0 }
    }
}

impl GeomTol {
    /// The default tolerances (planarity `1e-6`, min volume `0`).
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the planarity tolerance.
    pub fn with_planarity(mut self, planarity: f64) -> Self {
        self.planarity = planarity;
        self
    }

    /// Replace the minimum cell volume.
    pub fn with_min_volume(mut self, min_volume: f64) -> Self {
        self.min_volume = min_volume;
        self
    }
}

/// Oriented normals of the model faces a dimension-2 mesh is classified on, for the shell
/// orientation rule (W0f gaps 2). Implemented over the topology by the caller (this crate does
/// not depend on it): for a `TopoFace` or `PartitionFace` with a surface carrier, the unit
/// surface normal at the point nearest `near`, times the face's carrier sense (the face normal
/// of `sm-topo-api`); `None` when the entity has no surface carrier (the rule is then not
/// checked for its cells).
pub trait FaceNormals {
    /// The oriented face normal of `entity` near `near`, or `None`.
    fn normal(&self, entity: EntityId, near: Point3) -> Option<Vector3>;
}

/// [`validate_geometry`] plus, for a dimension-2 mesh, the **shell orientation rule** (W0f gaps
/// 2, contract for every mesher): a cell's corner cycle follows the right-hand rule about the
/// normal of the `TopoFace` / `PartitionFace` it is classified on, with the carrier sense
/// applied. The cell's area vector (Newell, over its corner cycle) must have a positive dot
/// product with `normals.normal(entity, centroid)`; cells whose entity has no normal are
/// skipped. This defines the shell normal and its top (side 0 of
/// [`crate::SetMembers::ShellSides`], along the normal) and bottom (side 1).
pub fn validate_geometry_with(m: &dyn MeshRead, tol: &GeomTol, normals: &dyn FaceNormals) -> Vec<Violation> {
    let mut out = validate_geometry(m, tol);
    if m.dim() != MeshDim::Two {
        return out;
    }
    let co = m.coords();
    for c in 0..m.count(MeshEntityKind::Cell) {
        let ci = CellIx::new(c);
        let Some(cyc) = m.cell_corners(ci) else { continue };
        let n = cyc.len();
        if n < 3 {
            continue;
        }
        let entity = m.cell_class(ci).entity;
        let (mut area, mut cen) = (Vector3::new(0.0, 0.0, 0.0), Vector3::new(0.0, 0.0, 0.0));
        for i in 0..n {
            let (a, b) = (co.get(cyc[i].get()), co.get(cyc[(i + 1) % n].get()));
            area = area + Vector3::new(a.x, a.y, a.z).cross(Vector3::new(b.x, b.y, b.z));
            cen = cen + Vector3::new(a.x, a.y, a.z);
        }
        let cen = cen * (1.0 / n as f64);
        let Some(nrm) = normals.normal(entity, Point3::new(cen.x, cen.y, cen.z)) else { continue };
        if area.dot(nrm) <= 0.0 {
            out.push(Violation::new(
                ViolationCode::GeomShellOrientation,
                Some(MeshEntity::Cell(ci)),
                format!("corner cycle is not right-handed about the normal of {entity}"),
            ));
        }
    }
    out
}

/// Whether the Jacobian-sign test of [`validate_geometry`] (`geom.jacobian`) covers a cell of
/// this shape, when the cell is linear (degree 1). True for [`CellShape::Wedge`] and
/// [`CellShape::Hex`].
///
/// What holds for the others (nothing is added for them): a tet has a constant Jacobian, which is
/// its volume (checked by `geom.volume`); a pyramid's mapped element is singular at the apex, so
/// the sign is not a criterion; a polyhedron has no mapped element; higher-order cells (any
/// shape) are not covered and the check skips them. A hex is covered by [`hex_jacobian_status`].
pub const fn jacobian_test_covers(shape: CellShape) -> bool {
    matches!(shape, CellShape::Wedge | CellShape::Hex)
}

/// The rule of the sound validity criterion: true for a `geom.planar` finding on a quad face all
/// of whose adjacent cells are of a shape the Jacobian test covers (asked of
/// [`jacobian_test_covers`], linear cells only). Such a finding is information, not an error,
/// under the sound criterion (`mesh.validate`, `mesh.agglomerate`); every other finding stays an
/// error. `code` and `entity` are those of a [`Violation`] of [`validate_geometry`] on `m`.
pub fn is_sound_planar(m: &dyn MeshRead, code: ViolationCode, entity: Option<MeshEntity>) -> bool {
    let Some(MeshEntity::Face(f)) = entity else { return false };
    if code != ViolationCode::GeomPlanar || m.face_vertices(f).len() != 4 {
        return false;
    }
    let (l, r) = m.face_cells(f);
    [Some(l), r].into_iter().flatten().all(|c| jacobian_test_covers(m.cell_shape(c)) && m.high_order_cell(c).is_none())
}

/// Relative rounding guard of [`wedge_jacobian_positive`]: the Bernstein coefficients are lowered
/// by this times the sum of the absolute values of the terms they are made of (see `abs_cross`;
/// their rounding error is below about 6 machine epsilons of that sum), which makes the test
/// sound in floating point. The sum is built from products only, never from squared lengths, so
/// it cannot underflow before the quantity it bounds does.
const JAC_GUARD: f64 = 32.0 * f64::EPSILON;

/// Absolute part of the guard of [`wedge_jacobian_positive`], `2^-1000`, in units where the
/// largest edge or height vector has a component in `[1, 2)`. The relative guard cannot cover the
/// absolute rounding of products that fall in the subnormal range (an ulp there is `2^-1074`);
/// this floor is about `10^22` such ulps, so every coefficient it leaves positive carries a
/// correct sign. A cell whose smallest height is below about `2^-1000` of its largest extent is
/// conservatively failed.
const JAC_FLOOR: f64 = 9.332_636_185_032_189e-302;

/// `2^k` exactly, for `|k| <= 1000`.
fn pow2(k: i32) -> f64 {
    f64::from_bits(((1023 + i64::from(k)) as u64) << 52)
}

/// Multiplies by `2^-e` in two exact steps (each factor is a normal number even for `|e|` near
/// 1074).
fn scale_pow2(v: [f64; 3], e: i32) -> [f64; 3] {
    let (e1, e2) = (e / 2, e - e / 2);
    let (s1, s2) = (pow2(-e1), pow2(-e2));
    [v[0] * s1 * s2, v[1] * s1 * s2, v[2] * s1 * s2]
}

/// Exact test that the Jacobian determinant of the linear wedge map is positive on the whole
/// reference element. `p` are the six corners in the template order (`0..3` the bottom
/// triangle, counter-clockwise seen from the top; `3..6` the top, `p[3 + i]` above `p[i]`),
/// the node order that the Exodus `WEDGE6` and Gmsh prism (type 6) writers of `sm-meshio` /
/// `sm-exodus` write without permutation and that libMesh `Prism6` reads.
///
/// With `t = (1 + zeta) / 2`, `u(t) = (1-t) u0 + t u1`, `v(t) = (1-t) v0 + t v1` (`u0 = p1-p0`,
/// `v0 = p2-p0`, `u1 = p4-p3`, `v1 = p5-p3`) and `d_i = p[3+i] - p[i]`, the determinant is
/// `J = sum_i L_i(xi, eta) q_i(t)` with the barycentric weights `L_i >= 0` and
/// `q_i(t) = (u(t) x v(t)) . d_i / 2`, a quadratic in `t`; it is positive everywhere iff each
/// `q_i` is positive on `[0, 1]`. In Bernstein form `A (1-t)^2 + 2 B t (1-t) + C t^2` that is
/// `A > 0`, `C > 0` and (`B >= 0` or `B^2 < A C`), evaluated here with the coefficients lowered
/// by their rounding-error bound (the predicate is monotone in them), so a cell whose true
/// determinant is zero or negative somewhere never passes. The difference vectors are first scaled
/// by one exact power of two (largest component in `[1, 2)`) and the bound has an absolute floor
/// of `2^-1000` in those units, so the guarantee holds at any coordinate scale; a cell whose
/// smallest height is below that floor of its largest extent fails conservatively. Non-finite
/// input fails.
///
/// The rounding bound is componentwise: a coefficient `(a x b) . d` is lowered by `32 eps` times
/// `sum_k (|a_i||b_j| + |a_j||b_i|) |d_k|`, made of products of components only (no squared
/// lengths, which underflow once a vector is below `2^-537` of the largest while the coefficient
/// does not). Every term of the bound is either a normal number, where the rounding error of the
/// coefficient is below `6 eps` of the bound, or it underflows, where the absolute error is below
/// `2^-1068` in the scaled units, far under the floor; so one tiny height or edge against normal
/// ones is covered as well as all of them being tiny.
pub fn wedge_jacobian_positive(p: &[[f64; 3]; 6]) -> bool {
    type V = [f64; 3];
    let sub = |a: V, b: V| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |a: V, b: V| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let dot = |a: V, b: V| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // w_k = |a_i||b_j| + |a_j||b_i| (i, j the two indices other than k): the bound of |(a x b)_k|
    // from its terms. Then `sum_k w_k |d_k|` bounds every term of the triple product (a x b) . d.
    let abs_cross = |a: V, b: V| {
        let (a, b) = (a.map(f64::abs), b.map(f64::abs));
        [a[1] * b[2] + a[2] * b[1], a[2] * b[0] + a[0] * b[2], a[0] * b[1] + a[1] * b[0]]
    };
    let (u0, v0, u1, v1) = (sub(p[1], p[0]), sub(p[2], p[0]), sub(p[4], p[3]), sub(p[5], p[3]));
    let dd = [sub(p[3], p[0]), sub(p[4], p[1]), sub(p[5], p[2])];
    // One exact power of two brings the largest component of the six difference vectors into
    // [1, 2): products of three lengths then neither under- nor overflow, and the subnormal
    // range only matters for components far below that, which the absolute floor covers.
    let mut mx = 0.0_f64;
    for v in [u0, v0, u1, v1, dd[0], dd[1], dd[2]] {
        for c in v {
            mx = mx.max(c.abs());
        }
    }
    if !(mx > 0.0 && mx.is_finite()) {
        return false;
    }
    let bits = mx.to_bits();
    // Unbiased exponent of mx; a subnormal is first lifted by 2^600 (exact).
    let e = if bits >> 52 == 0 { (((mx * pow2(600)).to_bits() >> 52) as i32 - 1023) - 600 } else { (bits >> 52) as i32 - 1023 };
    let (u0, v0, u1, v1) = (scale_pow2(u0, e), scale_pow2(v0, e), scale_pow2(u1, e), scale_pow2(v1, e));
    let (n0, n1) = (cross(u0, v0), cross(u1, v1));
    let (c0, c1) = (cross(u0, v1), cross(u1, v0));
    let nm = [(c0[0] + c1[0]) * 0.5, (c0[1] + c1[1]) * 0.5, (c0[2] + c1[2]) * 0.5];
    let (w0, w1) = (abs_cross(u0, v0), abs_cross(u1, v1));
    let (x0, x1) = (abs_cross(u0, v1), abs_cross(u1, v0));
    let wm = [0.5 * (x0[0] + x1[0]), 0.5 * (x0[1] + x1[1]), 0.5 * (x0[2] + x1[2])];
    for dv in dd {
        let d = scale_pow2(dv, e);
        let ad = d.map(f64::abs);
        let (mag0, mag1, magm) = (dot(w0, ad), dot(w1, ad), dot(wm, ad));
        let a = dot(n0, d) - JAC_GUARD * mag0 - JAC_FLOOR;
        let c = dot(n1, d) - JAC_GUARD * mag1 - JAC_FLOOR;
        let b = dot(nm, d) - JAC_GUARD * magm - JAC_FLOOR;
        // b^2 < a c as -b < sqrt(a) sqrt(c) (1 - 8 eps): no underflow of the products, and the
        // margin exceeds the three roundings, so the comparison implies the exact one.
        if !(a > 0.0 && c > 0.0 && (b >= 0.0 || -b < a.sqrt() * c.sqrt() * (1.0 - 8.0 * f64::EPSILON))) {
            return false;
        }
    }
    true
}

/// Outcome of the Jacobian-sign test of a linear hex ([`hex_jacobian_status`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JacobianStatus {
    /// The determinant is proved positive everywhere on the reference cube.
    Positive,
    /// The determinant is proved negative at a point of the reference cube.
    Negative,
    /// Neither: it could not be proved positive and no negative point was proved within the
    /// subdivision depth ([`HEX_JAC_DEPTH`]), or the input is not finite, or the cell is so close
    /// to singular that the rounding guard cannot separate it from zero. Never a pass.
    Undecided,
}

/// Fixed subdivision depth of [`hex_jacobian_status`]: the number of successive bisections along
/// one path (a box of side `2^-30` of the cell is the smallest looked at).
pub const HEX_JAC_DEPTH: u32 = 30;

/// Splits a box with a corner that is neither provably positive nor provably negative may still
/// make (a path beyond it is `Undecided`), to look for a negative point elsewhere in it.
pub const HEX_JAC_GRACE: u32 = 10;

/// Fixed budget of [`hex_jacobian_status`]: the number of boxes it may split; a cell that needs
/// more is `Undecided`.
pub const HEX_JAC_BOXES: u32 = 1 << 16;

type Bern = [f64; 27];

/// Bernstein coefficients of the determinant of the trilinear map, degree 2 per axis, index
/// `9 i + 3 j + k`, with a rounding radius for each (see [`hex_jacobian_status`]).
fn hex_bernstein(p: &[[f64; 3]; 8]) -> Option<(Bern, Bern)> {
    type V = [f64; 3];
    const RING: [(usize, usize); 4] = [(0, 0), (1, 0), (1, 1), (0, 1)];
    let node = |i: usize, j: usize, k: usize| -> V {
        let r = RING.iter().position(|&(a, b)| a == i && b == j).unwrap_or(0);
        p[4 * k + r]
    };
    let sub = |a: V, b: V| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let mut a = [[[0.0; 3]; 2]; 2];
    let mut b = [[[0.0; 3]; 2]; 2];
    let mut c = [[[0.0; 3]; 2]; 2];
    let mut mx = 0.0_f64;
    for u in 0..2 {
        for v in 0..2 {
            a[u][v] = sub(node(1, u, v), node(0, u, v));
            b[u][v] = sub(node(u, 1, v), node(u, 0, v));
            c[u][v] = sub(node(u, v, 1), node(u, v, 0));
            for w in [a[u][v], b[u][v], c[u][v]] {
                for x in w {
                    if !x.is_finite() {
                        return None;
                    }
                    mx = mx.max(x.abs());
                }
            }
        }
    }
    if mx <= 0.0 {
        return None;
    }
    let bits = mx.to_bits();
    let e = if bits >> 52 == 0 { (((mx * pow2(600)).to_bits() >> 52) as i32 - 1023) - 600 } else { (bits >> 52) as i32 - 1023 };
    for u in 0..2 {
        for v in 0..2 {
            a[u][v] = scale_pow2(a[u][v], e);
            b[u][v] = scale_pow2(b[u][v], e);
            c[u][v] = scale_pow2(c[u][v], e);
        }
    }
    let cross = |a: V, b: V| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let abs_cross = |a: V, b: V| {
        let (a, b) = (a.map(f64::abs), b.map(f64::abs));
        [a[1] * b[2] + a[2] * b[1], a[2] * b[0] + a[0] * b[2], a[0] * b[1] + a[1] * b[0]]
    };
    let dot = |a: V, b: V| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (mut val, mut mag) = ([0.0_f64; 27], [0.0_f64; 27]);
    // det(a[j1][k1], b[i2][k2], c[i3][j3]) lands on Bernstein index (i2+i3, j1+j3, k1+k2) with
    // weight 2^-(number of unequal pairs): B_a B_b = C(1,a) C(1,b) / C(2,a+b) B_{a+b} per axis.
    for i2 in 0..2 {
        for k2 in 0..2 {
            for i3 in 0..2 {
                for j3 in 0..2 {
                    let (y, z) = (b[i2][k2], c[i3][j3]);
                    let (yz, ayz) = (cross(y, z), abs_cross(y, z));
                    for j1 in 0..2 {
                        for k1 in 0..2 {
                            let x = a[j1][k1];
                            let (d, m) = (dot(x, yz), dot(x.map(f64::abs), ayz));
                            let w = pow2(-([(i2 != i3), (j1 != j3), (k1 != k2)].iter().filter(|&&q| q).count() as i32));
                            let idx = 9 * (i2 + i3) + 3 * (j1 + j3) + (k1 + k2);
                            val[idx] += w * d;
                            mag[idx] += w * m;
                        }
                    }
                }
            }
        }
    }
    let mut rad = [0.0_f64; 27];
    for i in 0..27 {
        rad[i] = JAC_GUARD * mag[i] + JAC_FLOOR;
    }
    if val.iter().any(|v| !v.is_finite()) {
        return None;
    }
    Some((val, rad))
}

/// Splits the box along `axis` (0, 1, 2) at its midpoint and returns the `side` half (0 low,
/// 1 high): de Casteljau on every line of three coefficients, the rounding radii propagated
/// (`r' = (r_a + r_b) / 2 + eps (|a| + |b|) / 2 + 2^-1057`).
fn bern_half(v: &Bern, r: &Bern, axis: usize, side: usize) -> (Bern, Bern) {
    let stride = [9, 3, 1][axis];
    let bases: [usize; 9] = match axis {
        0 => [0, 1, 2, 3, 4, 5, 6, 7, 8],
        1 => [0, 1, 2, 9, 10, 11, 18, 19, 20],
        _ => [0, 3, 6, 9, 12, 15, 18, 21, 24],
    };
    let avg = |a: f64, ra: f64, b: f64, rb: f64| (0.5 * (a + b), 0.5 * (ra + rb) + 0.5 * f64::EPSILON * (a.abs() + b.abs()) + 8.67e-319);
    let (mut ov, mut or) = ([0.0; 27], [0.0; 27]);
    for base in bases {
        let (i0, i1, i2) = (base, base + stride, base + 2 * stride);
        let (l1, lr1) = avg(v[i0], r[i0], v[i1], r[i1]);
        let (r1, rr1) = avg(v[i1], r[i1], v[i2], r[i2]);
        let (m, mr) = avg(l1, lr1, r1, rr1);
        let t = if side == 0 { [(v[i0], r[i0]), (l1, lr1), (m, mr)] } else { [(m, mr), (r1, rr1), (v[i2], r[i2])] };
        for (q, (x, y)) in t.into_iter().enumerate() {
            ov[base + q * stride] = x;
            or[base + q * stride] = y;
        }
    }
    (ov, or)
}

/// The axis along which the box is bisected: the one with the largest second difference of the
/// coefficients (lowest index on ties), a fixed rule, so a function of one variable costs one
/// child per level, not eight.
fn split_axis(v: &Bern) -> usize {
    let mut best = (0, -1.0_f64);
    for (axis, stride) in [9usize, 3, 1].into_iter().enumerate() {
        let mut w = 0.0_f64;
        for base in [0usize, 1, 2, 3, 4, 5, 6, 7, 8].map(|q| match axis {
            0 => q,
            1 => (q / 3) * 9 + q % 3,
            _ => q * 3,
        }) {
            w = w.max((v[base] - 2.0 * v[base + stride] + v[base + 2 * stride]).abs());
        }
        if w > best.1 {
            best = (axis, w);
        }
    }
    best.0
}

fn hex_box(v: &Bern, r: &Bern, depth: u32, grace: u32, budget: &mut u32) -> JacobianStatus {
    if (0..27).all(|i| v[i] - r[i] > 0.0) {
        return JacobianStatus::Positive;
    }
    // The corner coefficients are the determinant at the corners of the box.
    let mut stuck = false;
    for i in [0, 2] {
        for j in [0, 2] {
            for k in [0, 2] {
                let q = 9 * i + 3 * j + k;
                if v[q] + r[q] < 0.0 {
                    return JacobianStatus::Negative;
                }
                // Not provably positive and not provably negative: every box with this corner
                // is blocked, so the cell cannot pass; but a negative point may lie elsewhere
                // in the box (a zero at a dyadic point), so the search goes on for a short
                // grace of splits, then gives up.
                if v[q] - r[q] <= 0.0 || v[q].is_nan() || r[q].is_nan() {
                    stuck = true;
                }
            }
        }
    }
    if depth == 0 || *budget == 0 || (stuck && grace == 0) {
        return JacobianStatus::Undecided;
    }
    let grace = if stuck { grace - 1 } else { grace };
    *budget -= 1;
    let axis = split_axis(v);
    let mut out = JacobianStatus::Positive;
    for side in 0..2 {
        let (hv, hr) = bern_half(v, r, axis, side);
        match hex_box(&hv, &hr, depth - 1, grace, budget) {
            JacobianStatus::Positive => {}
            JacobianStatus::Negative => return JacobianStatus::Negative,
            JacobianStatus::Undecided => out = JacobianStatus::Undecided,
        }
    }
    out
}

/// Sound Jacobian-sign test of the linear hex. `p` are the eight corners in the template order
/// (`0..3` the bottom quad, counter-clockwise seen from the top; `4..7` the top, `p[4 + i]` above
/// `p[i]`), the node order the Exodus `HEX8` and Gmsh hexahedron (type 5) writers write without
/// permutation and libMesh `Hex8` reads.
///
/// With `x(s, t, u) = sum p_ijk B_i(s) B_j(t) B_k(u)` on `[0, 1]^3` (`B_0 = 1 - x`, `B_1 = x`;
/// `ring(i, j)` is `(0,0), (1,0), (1,1), (0,1)` for nodes 0..3), the three derivatives are
/// `x_s = sum a_jk B_j(t) B_k(u)` with `a_jk = p_1jk - p_0jk`, `x_t = sum b_ik B_i(s) B_k(u)`,
/// `x_u = sum c_ij B_i(s) B_j(t)`. The determinant `J = x_s . (x_t x x_u)` is a polynomial of
/// degree 2 in each variable, and multiplying out with `B_a B_b = C(1,a) C(1,b) / C(2,a+b)
/// B_{a+b}` (degree elevation of the product of two linear Bernstein polynomials, Farin,
/// *Curves and Surfaces for CAGD*, 5th ed., sec. 5.3; the multiplication formula of Bernstein
/// forms) gives its 27 Bernstein coefficients as `sum w det(a_{j1 k1}, b_{i2 k2}, c_{i3 j3})` over
/// the 64 triples, on index `(i2 + i3, j1 + j3, k1 + k2)` with `w = 2^-(number of unequal pairs)`.
/// A polynomial in Bernstein form lies in the convex hull of its coefficients, so if all are
/// positive `J > 0` on the box; the 8 corner coefficients are the values of `J` at the box
/// corners, so a negative one proves `J < 0` there. When the signs are mixed the box is split at
/// its midpoint by de Casteljau along one axis (the one with the largest second difference of the
/// coefficients, the lowest index on ties; low half first), to depth [`HEX_JAC_DEPTH`] along a
/// path and at most [`HEX_JAC_BOXES`] splits in all; refinement converges quadratically (Lane and Riesenfeld, "Bounds on a
/// polynomial", BIT 21, 1981, and the subdivision of Sederberg and Parry). Floating point:
/// the coefficients carry a radius (`32 eps` times the sum of absolute terms, plus an absolute
/// floor, as for [`wedge_jacobian_positive`]), propagated through every subdivision step; a
/// coefficient counts as positive only when it exceeds its radius, as negative only when it is
/// below minus its radius. So `Positive` is returned only for a cell whose determinant is
/// positive everywhere, and `Negative` only for one that is negative somewhere. A path whose
/// box keeps a corner that is neither provably positive nor provably negative for
/// [`HEX_JAC_GRACE`] splits stops (`Undecided`), and
/// so do the depth and box limits and any non-finite input. No heap allocation is made.
pub fn hex_jacobian_status(p: &[[f64; 3]; 8]) -> JacobianStatus {
    match hex_bernstein(p) {
        Some((v, r)) => hex_box(&v, &r, HEX_JAC_DEPTH, HEX_JAC_GRACE, &mut { HEX_JAC_BOXES }),
        None => JacobianStatus::Undecided,
    }
}

/// `hex_jacobian_status(p) == JacobianStatus::Positive`.
pub fn hex_jacobian_positive(p: &[[f64; 3]; 8]) -> bool {
    hex_jacobian_status(p) == JacobianStatus::Positive
}

/// Geometric validation: positive cell volumes, positive side tetrahedra, face normals pointing
/// from the left cell to the right cell (outward at one-cell faces), planarity within tolerance,
/// and for every linear wedge and hex the exact Jacobian-sign test ([`wedge_jacobian_positive`],
/// [`hex_jacobian_status`], code `geom.jacobian`, see [`jacobian_test_covers`]).
///
/// For a dimension-2 mesh only the cell areas are checked (`min_volume` applies to the area):
/// an embedded surface has no inside, so facet orientation is purely topological (checked by
/// [`validate`]); the shell orientation rule against the classified faces' normals needs a
/// normal source, see [`validate_geometry_with`].
pub fn validate_geometry(m: &dyn MeshRead, tol: &GeomTol) -> Vec<Violation> {
    let mut s = Sink(Vec::new());
    let (nf, nc) = (m.count(MeshEntityKind::Face), m.count(MeshEntityKind::Cell));
    let cent: Vec<(f64, Point3)> = (0..nc).map(|c| cell_volume_centroid(m, CellIx::new(c))).collect();
    if m.dim() == MeshDim::Two {
        for (c, (area, _)) in cent.iter().enumerate() {
            if *area <= tol.min_volume {
                s.add(
                    ViolationCode::GeomVolume,
                    Some(MeshEntity::Cell(CellIx::new(c))),
                    format!("area {area} is not above {}", tol.min_volume),
                );
            }
        }
        return s.0;
    }
    let co = m.coords();
    for (c, (vol, g)) in cent.iter().enumerate() {
        let ci = CellIx::new(c);
        let e = Some(MeshEntity::Cell(ci));
        let shape = m.cell_shape(ci);
        if shape == CellShape::Hex
            && m.high_order_cell(ci).is_none()
            && let Some(k) = m.cell_corners(ci)
            && let Ok(k) = <&[VertexIx; 8]>::try_from(k)
        {
            let p = k.map(|v| [co.x[v.get()], co.y[v.get()], co.z[v.get()]]);
            match hex_jacobian_status(&p) {
                JacobianStatus::Positive => {}
                JacobianStatus::Negative => {
                    s.add(ViolationCode::GeomJacobian, e, "the Jacobian of the mapped hex is not positive everywhere".to_string())
                }
                JacobianStatus::Undecided => s.add(
                    ViolationCode::GeomJacobian,
                    e,
                    "the Jacobian of the mapped hex is undecided: not proved positive within the subdivision depth".to_string(),
                ),
            }
        } else if jacobian_test_covers(shape)
            && m.high_order_cell(ci).is_none()
            && let Some(k) = m.cell_corners(ci)
            && let Ok(k) = <&[VertexIx; 6]>::try_from(k)
        {
            let p = k.map(|v| [co.x[v.get()], co.y[v.get()], co.z[v.get()]]);
            if !wedge_jacobian_positive(&p) {
                s.add(ViolationCode::GeomJacobian, e, "the Jacobian of the mapped wedge is not positive everywhere".to_string());
            }
        }
        if *vol <= tol.min_volume {
            s.add(ViolationCode::GeomVolume, e, format!("volume {vol} is not above {}", tol.min_volume));
            continue;
        }
        'cell: for sf in m.cell_faces(ci) {
            let l = m.face_vertices(sf.face());
            let fg = face_geometry(m, sf.face());
            for i in 0..l.len() {
                let (mut a, mut b) = (co.get(l[i].get()), co.get(l[(i + 1) % l.len()].get()));
                if sf.side() == Side::Right {
                    std::mem::swap(&mut a, &mut b);
                }
                if (fg.apex - *g).dot((a - *g).cross(b - *g)) <= 0.0 {
                    s.add(ViolationCode::GeomSideTet, e, format!("side tetrahedron on face {:?} is not positive", sf.face()));
                    break 'cell;
                }
            }
        }
    }
    for f in 0..nf {
        let fi = FaceIx::new(f);
        let e = Some(MeshEntity::Face(fi));
        let g = face_geometry(m, fi);
        let lc = cent[m.face_left(fi).get()].1;
        let target = match m.face_right(fi) {
            Some(rc) => cent[rc.get()].1 - lc,
            None => g.centroid - lc,
        };
        if g.area_vector.dot(target) <= 0.0 {
            s.add(ViolationCode::GeomNormal, e, "normal does not point left -> right (outward at one-cell faces)");
        }
        let l = m.face_vertices(fi);
        let len = g.area_vector.norm();
        if l.len() > 3 && len > 0.0 {
            let nhat = g.area_vector * (1.0 / len);
            let dev = l.iter().map(|v| (co.get(v.get()) - g.apex).dot(nhat).abs()).fold(0.0, f64::max);
            if dev / len.sqrt() > tol.planarity {
                s.add(ViolationCode::GeomPlanar, e, format!("deviation {dev:e} from the face plane"));
            }
        }
    }
    s.0
}

/// FNV-1a over little-endian words; bit-exact, platform independent.
struct Hasher(u64);

impl Hasher {
    fn new(domain: &str) -> Self {
        let mut h = Hasher(0xcbf2_9ce4_8422_2325);
        h.str(domain);
        h
    }
    fn u(&mut self, x: u64) {
        for b in x.to_le_bytes() {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fn str(&mut self, s: &str) {
        self.u(s.len() as u64);
        for b in s.bytes() {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

fn counts(m: &dyn MeshRead) -> [usize; 4] {
    [m.count(MeshEntityKind::Vertex), m.count(MeshEntityKind::Edge), m.count(MeshEntityKind::Face), m.count(MeshEntityKind::Cell)]
}

fn hash_connectivity(h: &mut Hasher, m: &dyn MeshRead) {
    let [nv, _, nf, nc] = counts(m);
    h.u(m.mesh_id().to_raw());
    h.u(u64::from(m.dim().get()));
    for n in [nv, nf, nc, m.coords().len()] {
        h.u(n as u64);
    }
    for i in 0..nv {
        h.u(m.id(MeshEntityKind::Vertex, i as u32).to_raw());
    }
    for f in 0..nf {
        let fi = FaceIx::new(f);
        h.u(m.id(MeshEntityKind::Face, f as u32).to_raw());
        h.u(m.face_left(fi).0.into());
        h.u(m.face_right(fi).map_or(u64::MAX, |c| c.0.into()));
        h.u(u64::from(m.face_kind(fi).code()));
        let l = m.face_vertices(fi);
        h.u(l.len() as u64);
        for v in l {
            h.u(v.0.into());
        }
    }
    for c in 0..nc {
        let ci = CellIx::new(c);
        h.u(m.id(MeshEntityKind::Cell, c as u32).to_raw());
        h.u(u64::from(m.cell_shape(ci).code()));
        h.u(m.cell_parent(ci).map_or(u64::MAX, |p| p.0.into()));
        h.u(u64::from(m.cell_active(ci)));
        let fs = m.cell_faces(ci);
        h.u(fs.len() as u64);
        for sf in fs {
            h.u(sf.to_raw().into());
        }
        let cs = m.cell_corners(ci).unwrap_or(&[]);
        h.u(cs.len() as u64);
        for v in cs {
            h.u(v.0.into());
        }
    }
}

/// Hash of the connectivity only: dimension, ids, counts, face loops, left/right, kinds, signed
/// cell->face lists, shapes, corners and lineage. It does not change when classification, sets, tags,
/// high-order or coordinates change. It keys the geometry cache and hierarchy maps.
pub fn connectivity_hash(m: &dyn MeshRead) -> u64 {
    let mut h = Hasher::new("smartmesh.connectivity.v1");
    hash_connectivity(&mut h, m);
    h.0
}

/// Hash of the point coordinates only (bits of vertices and extra nodes). It keys the geometry
/// cache together with [`connectivity_hash`], so a cache computed before a point moved is
/// rejected by `validate` and `set_geometry_cache`.
pub fn coordinate_hash(m: &dyn MeshRead) -> u64 {
    let mut h = Hasher::new("smartmesh.coordinates.v1");
    let co = m.coords();
    h.u(co.len() as u64);
    for i in 0..co.len() {
        h.u(co.x[i].to_bits());
        h.u(co.y[i].to_bits());
        h.u(co.z[i].to_bits());
    }
    h.0
}

/// Hash of everything stored that is not a real-valued coordinate or parameter: the
/// connectivity, class entities of vertices, edges, faces and cells, the edge table, high-order
/// node indices, face-curve node indices, set members, integer tag values and the names and
/// shapes of real tag columns. Derived caches are excluded.
pub fn topology_hash(m: &dyn MeshRead) -> u64 {
    let mut h = Hasher::new("smartmesh.topology.v1");
    hash_connectivity(&mut h, m);
    let [nv, _, nf, nc] = counts(m);
    for (k, n) in [(MeshEntityKind::Vertex, nv), (MeshEntityKind::Face, nf), (MeshEntityKind::Cell, nc)] {
        for i in 0..n {
            h.u(m.classification(k, i as u32).entity.to_raw());
        }
    }
    match m.edges() {
        None => h.u(0),
        Some(t) => {
            h.u(1 + t.len() as u64);
            for i in 0..t.len() {
                h.u(t.ids[i].to_raw());
                h.u(t.vertices[i][0].0.into());
                h.u(t.vertices[i][1].0.into());
                h.u(t.class[i].entity.to_raw());
            }
            for fe in &t.face_edges {
                h.u(u64::from(fe.edge.0) << 1 | u64::from(fe.forward));
            }
        }
    }
    for c in 0..nc {
        if let Some(ho) = m.high_order_cell(CellIx::new(c)) {
            h.u(c as u64);
            h.u(u64::from(ho.degree));
            h.u(u64::from(ho.basis.code()));
            h.u(ho.nodes.len() as u64);
            for n in &ho.nodes {
                h.u(n.0.into());
            }
        }
    }
    h.u(u64::MAX);
    for f in 0..nf {
        if let Some(fc) = m.face_curve(FaceIx::new(f)) {
            h.u(f as u64);
            h.u(u64::from(fc.degree));
            h.u(u64::from(fc.basis.code()));
            h.u(fc.nodes.len() as u64);
            for n in fc.nodes {
                h.u(n.0.into());
            }
        }
    }
    h.u(u64::MAX);
    h.u(m.sets().len() as u64);
    for st in m.sets() {
        h.u(st.id.to_raw());
        h.str(&st.name);
        match st.label {
            Some(l) => {
                h.u(1);
                h.u(l as u64);
            }
            None => h.u(0),
        }
        h.u(st.members.kind() as u64);
        h.u(u64::from(st.members.code()));
        let raw = st.members.raw();
        h.u(raw.len() as u64);
        for x in raw {
            h.u(x.into());
        }
    }
    h.u(m.tags().len() as u64);
    for t in m.tags() {
        h.str(&t.name);
        h.u(t.target as u64);
        h.u(t.values.len() as u64);
        match &t.values {
            TagValues::I64(v) => {
                h.u(0);
                for x in v {
                    h.u(*x as u64);
                }
            }
            TagValues::F64(_) => h.u(1),
        }
    }
    h.0
}

/// Quantize one float with an absolute step: `round(x / quantum)` (half away from zero, the
/// W0c Q2 rule of `sm_geom_api::ModelTolerance::quantize_with`), `-0` folded to `0`,
/// out-of-range and infinite values saturate, NaN (or a non-positive quantum) maps to
/// `i64::MIN`. [`geometry_hash_quantized`] does not hash saturated codes: a value whose code
/// is out of `i64` range is hashed by its raw bits behind a marker instead.
pub fn quantize_word(x: f64, quantum: f64) -> i64 {
    if x.is_nan() || quantum.is_nan() || quantum <= 0.0 {
        return i64::MIN;
    }
    let r = (x / quantum).round();
    if r == 0.0 { 0 } else { r as i64 }
}

/// The quantization steps of [`geometry_hash_quantized`] (W0g r2). Both enter the hash.
///
/// For the state identity use `length = ModelTolerance::linear * 2^-10` and
/// `param = ModelTolerance::parametric * 2^-10` (`quantum()` / `param_quantum()` in
/// `sm-geom-api`, matching topology's length and parameter codes).
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct HashQuanta {
    /// Absolute step for coordinates (vertices and extra nodes).
    pub length: f64,
    /// Absolute step for classification parameters (curve `t`, surface `(u, v)`). Tag values
    /// are scale-free and do not use it.
    pub param: f64,
}

impl HashQuanta {
    /// Construct (the type is `#[non_exhaustive]`).
    pub const fn new(length: f64, param: f64) -> Self {
        Self { length, param }
    }
}

/// Word marking that a quantized code follows.
const QW_CODE: u64 = 0;
/// Word marking that the raw bits follow (non-finite value, code out of `i64` range, or an
/// invalid quantum); NaN is canonicalized first.
const QW_RAW: u64 = 1;

fn raw_words(h: &mut Hasher, x: f64) {
    h.u(QW_RAW);
    h.u(if x.is_nan() { f64::NAN.to_bits() } else { x.to_bits() });
}

/// Absolute-step float: marker plus `round(x / q)` (`-0` folded), or marker plus raw bits.
fn abs_words(h: &mut Hasher, x: f64, q: f64) {
    if x.is_finite() && q.is_finite() && q > 0.0 {
        let r = (x / q).round();
        if r.abs() < 9.2e18 {
            h.u(QW_CODE);
            h.u(if r == 0.0 { 0 } else { r as i64 as u64 });
            return;
        }
    }
    raw_words(h, x);
}

/// Scale-free float (real tag values): subnormals and -0 hash as 0 (no absolute cutoff: user
/// fields have arbitrary units); otherwise the
/// mantissa is rounded to 40 bits (relative step about 1e-12) and packed with exponent and sign,
/// the rule of `sm_geom_api::ModelTolerance::quantize_scale_free` (never out of range for finite
/// input). Non-finite values hash by raw bits.
fn scale_free_words(h: &mut Hasher, x: f64) {
    if !x.is_finite() {
        return raw_words(h, x);
    }
    let a = x.abs();
    let code = if (a.to_bits() >> 52) == 0 {
        0
    } else {
        // Round half up on the low 13 bits; a mantissa carry moves into the exponent.
        let c = ((a.to_bits() + (1u64 << 12)) >> 13) as i64;
        if x < 0.0 { -c } else { c }
    };
    h.u(QW_CODE);
    h.u(code as u64);
}

/// Cross-platform geometry hash (the W0c Q2 implementation for meshes, `v2` since W0g r2): the
/// content of [`geometry_hash`] (rule id, vertex and extra-node coordinates, every
/// classification `Param`, real tag values) with every float quantized instead of hashed by its
/// bits, so it is platform independent:
///
/// - coordinates: absolute step `q.length`;
/// - classification parameters: absolute step `q.param`;
/// - real tag values: scale-free (relative 40-bit mantissa, no absolute cutoff), so a large
///   value never saturates.
///
/// Every float is a marker word then either its code or, when the code would be out of `i64`
/// range (or the value is not finite), its raw bits, so the stream stays prefix-free and no two
/// distinct large values share a saturated code. Both quanta enter the hash. Keep
/// [`geometry_hash`] (exact bits) for cache keys.
pub fn geometry_hash_quantized(m: &dyn MeshRead, q: &HashQuanta) -> u64 {
    let mut h = Hasher::new("smartmesh.geometry-quantized.v2");
    let (ql, qp) = (q.length, q.param);
    h.str(m.geometry_rule());
    h.u(ql.to_bits());
    h.u(qp.to_bits());
    let co = m.coords();
    h.u(co.len() as u64);
    for i in 0..co.len() {
        abs_words(&mut h, co.x[i], ql);
        abs_words(&mut h, co.y[i], ql);
        abs_words(&mut h, co.z[i], ql);
    }
    let param = |h: &mut Hasher, c: Classification| {
        let [tag, a, b, cc] = c.param_bits();
        h.u(tag);
        for (k, bits) in [a, b, cc].into_iter().enumerate() {
            if (k as u64) < tag {
                abs_words(h, f64::from_bits(bits), qp);
            }
        }
    };
    let [nv, _, nf, nc] = counts(m);
    for (k, n) in [(MeshEntityKind::Vertex, nv), (MeshEntityKind::Face, nf), (MeshEntityKind::Cell, nc)] {
        for i in 0..n {
            param(&mut h, m.classification(k, i as u32));
        }
    }
    if let Some(t) = m.edges() {
        for c in &t.class {
            param(&mut h, *c);
        }
    }
    for t in m.tags() {
        if let TagValues::F64(v) = &t.values {
            h.str(&t.name);
            h.u(t.target as u64);
            h.u(v.len() as u64);
            for x in v {
                scale_free_words(&mut h, *x);
            }
        }
    }
    h.0
}

/// Hash of the real-valued data: coordinate bits (vertices and extra nodes), the parametric
/// coordinates of every classification (vertices, edges, faces, cells), real tag columns and
/// the geometry rule id. Derived caches are excluded.
pub fn geometry_hash(m: &dyn MeshRead) -> u64 {
    let mut h = Hasher::new("smartmesh.geometry.v1");
    h.str(m.geometry_rule());
    let co = m.coords();
    h.u(co.len() as u64);
    for i in 0..co.len() {
        h.u(co.x[i].to_bits());
        h.u(co.y[i].to_bits());
        h.u(co.z[i].to_bits());
    }
    let [nv, _, nf, nc] = counts(m);
    for (k, n) in [(MeshEntityKind::Vertex, nv), (MeshEntityKind::Face, nf), (MeshEntityKind::Cell, nc)] {
        for i in 0..n {
            for w in m.classification(k, i as u32).param_bits() {
                h.u(w);
            }
        }
    }
    if let Some(t) = m.edges() {
        for c in &t.class {
            for w in c.param_bits() {
                h.u(w);
            }
        }
    }
    for t in m.tags() {
        if let TagValues::F64(v) = &t.values {
            h.str(&t.name);
            h.u(t.target as u64);
            for x in v {
                h.u(x.to_bits());
            }
        }
    }
    h.0
}
