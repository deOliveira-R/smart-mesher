//! Class of a dual cell by what its generator node touches, for the typed refusals
//! ([`crate::PolyError::UnrepairedCell`]) and for tests that classify failing cells.

use crate::geom::{self, V3};
use crate::wall::{REFLEX_DEG_DEFAULT, is_wall, reflex_wall_edges};
use sm_mesh_api::{FaceIx, MeshEntityKind, MeshRead, VertexIx};
use std::fmt;

/// Two wall planes at a node count as one when their normals are within this angle (cosine).
const SAME_PLANE_COS: f64 = 0.996_194_698_091_745_5; // 5 degrees

/// What the generator node of a dual cell touches in the source mesh. A *wall* is a boundary
/// face or a face between two regions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DualCellClass {
    /// No wall face at the node.
    Interior,
    /// All wall faces at the node lie in one plane (within 5 degrees).
    WallFace,
    /// The wall faces at the node lie in two planes: a convex wall edge.
    WallEdge,
    /// The wall faces at the node lie in three or more planes: a wall corner.
    WallCorner,
    /// The node is an end of a reflex wall edge ([`crate::reflex_wall_edges`] at
    /// [`crate::REFLEX_DEG_DEFAULT`]); its dual cell is L-shaped. Takes precedence over the
    /// other wall classes.
    ReflexEdge,
}

impl fmt::Display for DualCellClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Interior => "interior",
            Self::WallFace => "wall-face",
            Self::WallEdge => "wall-edge",
            Self::WallCorner => "wall-corner",
            Self::ReflexEdge => "reflex-edge",
        })
    }
}

/// Number of cells of each [`DualCellClass`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClassCounts {
    /// Cells at a node with no wall face.
    pub interior: usize,
    /// Cells at a node on one wall plane.
    pub wall_face: usize,
    /// Cells at a convex wall edge.
    pub wall_edge: usize,
    /// Cells at a wall corner.
    pub wall_corner: usize,
    /// Cells at an end of a reflex wall edge.
    pub reflex_edge: usize,
}

impl ClassCounts {
    /// Count `classes`.
    pub fn of(classes: &[DualCellClass]) -> Self {
        let mut c = Self::default();
        for k in classes {
            *match k {
                DualCellClass::Interior => &mut c.interior,
                DualCellClass::WallFace => &mut c.wall_face,
                DualCellClass::WallEdge => &mut c.wall_edge,
                DualCellClass::WallCorner => &mut c.wall_corner,
                DualCellClass::ReflexEdge => &mut c.reflex_edge,
            } += 1;
        }
        c
    }
}

impl fmt::Display for ClassCounts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rows = [
            (self.interior, "interior"),
            (self.wall_face, "wall-face"),
            (self.wall_edge, "wall-edge"),
            (self.wall_corner, "wall-corner"),
            (self.reflex_edge, "reflex-edge"),
        ];
        let mut first = true;
        for (n, name) in rows.into_iter().filter(|r| r.0 > 0) {
            write!(f, "{}{n} {name}", if first { "" } else { ", " })?;
            first = false;
        }
        if first { f.write_str("none") } else { Ok(()) }
    }
}

/// Classify the nodes `nodes` of the all-tet mesh `src` (see [`DualCellClass`]). Reads the whole
/// mesh once; meant for diagnostics, not hot paths.
pub fn classify_dual_cells(src: &dyn MeshRead, nodes: &[VertexIx]) -> Vec<DualCellClass> {
    let nv = src.coords().x.len();
    let mut normals: Vec<Vec<V3>> = vec![Vec::new(); nv];
    let co = src.coords();
    let p = |v: VertexIx| [co.x[v.get()], co.y[v.get()], co.z[v.get()]];
    for f in 0..src.count(MeshEntityKind::Face) {
        let f = FaceIx::new(f);
        if !is_wall(src, f) {
            continue;
        }
        let l = src.face_vertices(f);
        if l.len() < 3 {
            continue;
        }
        let n = geom::cross(geom::sub(p(l[1]), p(l[0])), geom::sub(p(l[2]), p(l[0])));
        let len = geom::norm(n);
        if len > 0.0 {
            let u = [n[0] / len, n[1] / len, n[2] / len];
            for v in l {
                normals[v.get()].push(u);
            }
        }
    }
    let mut reflex = vec![false; nv];
    for r in reflex_wall_edges(src, REFLEX_DEG_DEFAULT) {
        reflex[r.edge[0].get()] = true;
        reflex[r.edge[1].get()] = true;
    }
    nodes
        .iter()
        .map(|&v| {
            if reflex[v.get()] {
                return DualCellClass::ReflexEdge;
            }
            // planes: greedy clusters of normals (n and -n are one plane)
            let mut planes: Vec<V3> = Vec::new();
            for &u in &normals[v.get()] {
                if !planes.iter().any(|&q| geom::dot(q, u).abs() >= SAME_PLANE_COS) {
                    planes.push(u);
                }
            }
            match planes.len() {
                0 => DualCellClass::Interior,
                1 => DualCellClass::WallFace,
                2 => DualCellClass::WallEdge,
                _ => DualCellClass::WallCorner,
            }
        })
        .collect()
}
