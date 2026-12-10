//! Errors of the tet -> polyhedron conversion.

use crate::cellclass::{ClassCounts, DualCellClass};
use sm_core::EntityId;
use sm_mesh_api::{CellIx, FaceIx, MeshError, VertexIx};

/// Why a mesh could not be dualized. All variants are typed input problems except
/// [`PolyError::Mesh`], which wraps a failure of the mesh builder.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum PolyError {
    /// The mesh has no tetrahedron (all hex, wedge, pyramid or polyhedral cells), so there is
    /// nothing to dualize; a mesh that is already polyhedral fails here. `cell` is the first cell.
    #[error("cell {cell:?} is not a tetrahedron and the mesh has no tetrahedron to dualize")]
    NotTet {
        /// The first offending cell.
        cell: CellIx,
    },
    /// The mesh is a dimension-2 (surface) mesh.
    #[error("a dimension-2 mesh cannot be dualized into polyhedra")]
    Dim2,
    /// A face is neither `Interior` nor `Boundary` (for example `NonConformal`).
    #[error("face {face:?} is not an Interior or Boundary face")]
    UnsupportedFaceKind {
        /// The first offending face.
        face: FaceIx,
    },
    /// The tets of one region around a primal edge do not form a single closed ring or a single
    /// open path: the region is not edge-manifold (a checkerboard where two volumes alternate
    /// around the edge, two tets of one volume touching only along it) or the input is not
    /// conformal.
    #[error("the tets around edge ({}, {}) form neither one closed ring nor one open path", edge[0].0, edge[1].0)]
    OpenRing {
        /// The primal edge, as its two (ascending) vertices.
        edge: [VertexIx; 2],
    },
    /// A boundary edge between two different model faces could not be mapped to one feature
    /// curve.
    #[error("cannot resolve the feature edge between faces {a:?} and {b:?}")]
    AmbiguousEdge {
        /// The lower face id (or the first of two disagreeing edge classes).
        a: EntityId,
        /// The higher face id (or the second of two disagreeing edge classes).
        b: EntityId,
    },
    /// A boundary vertex has exactly one feature (split) edge around it in one region (a seam
    /// or a dangling curve), which this version does not handle.
    #[error("vertex {vertex:?} has exactly one feature edge in a region (seam or dangling curve)")]
    UnsupportedFeature {
        /// The vertex.
        vertex: VertexIx,
    },
    /// A region-boundary face is classified on something that is not a model face.
    #[error("face {face:?} separates regions but is not classified on a model face")]
    BadClassification {
        /// The face.
        face: FaceIx,
    },
    /// A dual cell is not star-shaped (or has non-positive volume) and the wedge repair could
    /// not fix it, so the output would fail `validate_geometry`. The cell is the dual of
    /// `vertex` in `region`; `count` is the number of such cells (this is the first, by output
    /// order) and `by_class` splits them by what their node touches.
    #[error(
        "dual cell of vertex {} ({class} node) in region {region:?} near ({:.6e}, {:.6e}, {:.6e}) is not star-shaped about its centroid and could not be repaired ({count} such cell(s): {by_class})",
        vertex.0, at[0], at[1], at[2]
    )]
    UnrepairedCell {
        /// The primal vertex whose dual cell failed.
        vertex: VertexIx,
        /// What the node of `vertex` touches in the source mesh.
        class: DualCellClass,
        /// The failing cells of all nodes by class (`count` in total).
        by_class: ClassCounts,
        /// The model region of the cell.
        region: EntityId,
        /// Centroid of the failing cell (the cell's vertex mean if its volume is not positive).
        at: [f64; 3],
        /// Number of unrepaired cells.
        count: usize,
    },
    /// Dual cells could not be repaired and the cause is the source mesh: a sliver tet (about
    /// zero volume against its longest edge cubed) touches them, so the dual of its corners is
    /// folded. `cell` is the worst such tet, `quality` its `|volume| / longest_edge^3`, `at` the
    /// first failing dual cell's centroid and `count` the number of unrepaired cells. Remesh (or
    /// collapse the sliver) before dualizing.
    #[error(
        "tet {} is a sliver (volume / longest edge^3 = {quality:.3e}) and the dual cells around it near ({:.6e}, {:.6e}, {:.6e}) cannot be repaired ({count} such cell(s)); the tet mesh needs remeshing",
        cell.0, at[0], at[1], at[2]
    )]
    SliverTet {
        /// The worst sliver tet touching a failing dual cell.
        cell: CellIx,
        /// `|volume| / longest_edge^3` of that tet.
        quality: f64,
        /// Centroid of the first failing dual cell.
        at: [f64; 3],
        /// Number of unrepaired dual cells.
        count: usize,
    },
    /// After agglomeration a merged cell is not star-shaped or has non-positive volume, so the
    /// output would fail `validate_geometry`. `region` and `at` describe the first such cell
    /// (by output order); `count` is the number of such cells. Lower the merge ratio or the
    /// concavity limit, or disable agglomeration.
    #[error(
        "agglomerated cell in region {region:?} near ({:.6e}, {:.6e}, {:.6e}) is not star-shaped or has non-positive volume ({count} such cell(s)); reduce the agglomeration ratio or concavity limit",
        at[0], at[1], at[2]
    )]
    InvalidAgglomeration {
        /// The model region of the first failing cell.
        region: EntityId,
        /// Centroid of the first failing cell.
        at: [f64; 3],
        /// Number of failing merged cells.
        count: usize,
    },
    /// The coarse mesh of an agglomeration could not be built or failed validation (a group that
    /// is not face-connected, a coarse cell that is not valid, a builder refusal).
    #[error("agglomeration failed: {0}")]
    Coarsen(String),
    /// A circumcentric dual needs a locally Delaunay mesh whose circumcentres lie inside their
    /// regions, and this mesh is not (exact predicates). Use the barycentric dual, or remesh.
    /// `first_at` is the centroid of the first offending face (else tet).
    #[error(
        "the mesh has no valid circumcentric dual: {non_delaunay_faces} non-Delaunay interior face(s), {outside_circumcentres} tet(s) with an outside circumcentre, first near ({:.6e}, {:.6e}, {:.6e})",
        first_at[0], first_at[1], first_at[2]
    )]
    NotOrthogonalDual {
        /// Interior faces that are not locally Delaunay.
        non_delaunay_faces: usize,
        /// Tets whose circumcentre lies outside their region.
        outside_circumcentres: usize,
        /// Where the first violation is.
        first_at: [f64; 3],
    },
    /// A tet has zero volume (exact `orient3d`), so it has no circumcentre.
    #[error("cell {cell:?} is a flat tetrahedron and has no circumcentre")]
    DegenerateTet {
        /// The first flat tet.
        cell: CellIx,
    },
    /// The circumcentric output failed `validate_geometry` (a folded or zero-area face the
    /// strict gate cannot see, such as on a BCC boundary), or, after a failure-path repair, `validate`
    /// found a topology violation; it is refused instead of returned.
    #[error("the circumcentric dual is not a valid mesh: {count} violation(s), first: {first}")]
    InvalidOutput {
        /// Number of validator violations.
        count: usize,
        /// The first violation, as text.
        first: String,
    },
    /// A mixed (tet plus non-tet) mesh with an option the mixed path does not support, or a
    /// transition face that is not a triangle.
    #[error("mixed mesh: {0}")]
    Mixed(&'static str),
    /// The mesh builder refused something.
    #[error(transparent)]
    Mesh(#[from] MeshError),
}
