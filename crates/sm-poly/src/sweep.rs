//! Sweep-order data for discrete-ordinates transport (`mesh.sweep_order`).
//!
//! For a unit direction `w`, a cell A is upwind of its neighbour B when the unit normal `n` of
//! their shared face, pointing from A to B, has `w . n > graze_tol`; the reverse holds for
//! `w . n < -graze_tol`; a face with `|w . n| <= graze_tol` is grazing and adds no dependency.
//! Strongly connected components (cycles of the dependency graph) are reported, not broken.
//! Per direction the result holds, for every cell:
//!
//! * `level`: the longest-path level of the cell's component in the condensation (0 = nothing
//!   upwind outside the component);
//! * `scc`: the size of the cell's component (1 = acyclic);
//! * `sccid`: the smallest cell index in the component, which tells apart two components of
//!   equal size and level so a consumer can break each cycle without recomputing components.
//!
//! The tags written onto the mesh copy are `sweep.level.<k>`, `sweep.scc.<k>` and
//! `sweep.sccid.<k>`, `k` being the position of the direction in the op's `directions` list (or
//! in the table order of [`level_symmetric`]).
//!
//! Determinism: component search is an iterative Tarjan over adjacency lists sorted by cell index;
//! levels follow from the emission order of the components; directions run in parallel but are
//! collected in input order, so the output is bit-identical for any thread count.

use rayon::prelude::*;
use sm_core::Point3;
use sm_mesh_api::{
    CellIx, FaceIx, FaceKind, Finished, MeshBuild, MeshDim, MeshEntityKind, MeshEntityRef, MeshError, MeshRead, SerialAlloc, TagValues,
    VertexIx, face_area_vector,
};

/// Default grazing tolerance on `w . n` (both unit vectors).
pub const GRAZE_TOL_DEFAULT: f64 = 1e-12;
/// Prefix of the tags this module writes (a source tag with this prefix is replaced, not copied).
pub const SWEEP_TAG_PREFIX: &str = "sweep.";

/// Why a sweep could not be computed.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum SweepError {
    /// The mesh is not a dimension-3 mesh.
    #[error("sweep order needs a 3D mesh")]
    NotThreeD,
    /// The mesh has high-order cells or curved faces, which the straight-face normals ignore.
    #[error("sweep order does not support high-order cells or curved faces")]
    HighOrder,
    /// A face is non-conformal (hanging nodes): its far side is not a cell neighbour, so the
    /// dependency graph would miss that coupling.
    #[error("face {0} is non-conformal; sweep order needs a conformal mesh")]
    NonConformal(u32),
    /// A cell is an inactive refined parent, whose faces would carry dependencies through it.
    #[error("cell {0} is inactive (a refined parent); sweep the leaf mesh")]
    Inactive(u32),
    /// A direction is zero or not finite.
    #[error("direction {index} is zero or not finite")]
    BadDirection {
        /// Position in the direction list.
        index: usize,
    },
    /// The grazing tolerance is not a finite number in `[0, 1)`.
    #[error("graze_tol must be a finite number in [0, 1), got {0}")]
    BadTolerance(f64),
    /// No direction was given.
    #[error("no direction given")]
    NoDirections,
    /// The quadrature order is not 2, 4, 6 or 8.
    #[error("level-symmetric order must be 2, 4, 6 or 8, got {0}")]
    BadOrder(u32),
    /// The mesh builder refused the copy (for example a tag name collision).
    #[error(transparent)]
    Mesh(#[from] MeshError),
}

/// The sweep data of one direction.
#[derive(Clone, Debug, PartialEq)]
pub struct DirectionSweep {
    /// The direction, normalised to unit length.
    pub direction: [f64; 3],
    /// Per cell: longest-path level of its component (0 = no upwind component).
    pub level: Vec<u32>,
    /// Per cell: size of its component (1 = acyclic).
    pub scc: Vec<u32>,
    /// Per cell: smallest cell index of its component.
    pub sccid: Vec<u32>,
    /// Largest level.
    pub max_level: u32,
    /// Number of components of size at least 2.
    pub cycles: usize,
    /// Number of cells in such components.
    pub cyclic_cells: usize,
    /// Size of the largest component.
    pub max_scc: u32,
}

type FaceRow = (u32, u32, [f64; 3]);

/// The unit normals of the interior faces: `(left, right, n)` in face order, `n` along the loop
/// normal (left to right). A zero-area face gets `n = 0` (always grazing).
fn interior_normals(mesh: &dyn MeshRead) -> Vec<FaceRow> {
    let rows: Vec<Option<FaceRow>> = (0..mesh.face_count())
        .into_par_iter()
        .map(|f| {
            let fi = FaceIx::new(f);
            if mesh.face_kind(fi) != FaceKind::Interior {
                return None;
            }
            let r = mesh.face_right(fi)?;
            let a = face_area_vector(mesh, fi);
            let len = (a.x * a.x + a.y * a.y + a.z * a.z).sqrt();
            let n = if len > 0.0 { [a.x / len, a.y / len, a.z / len] } else { [0.0; 3] };
            Some((mesh.face_left(fi).get() as u32, r.get() as u32, n))
        })
        .collect();
    rows.into_iter().flatten().collect()
}

fn unit(w: [f64; 3], index: usize) -> Result<[f64; 3], SweepError> {
    let len = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt();
    if !w.iter().all(|x| x.is_finite()) || len <= 0.0 || !len.is_finite() {
        return Err(SweepError::BadDirection { index });
    }
    Ok([w[0] / len, w[1] / len, w[2] / len])
}

/// The directions of `directions` normalised to unit length, exactly as the sweep does.
///
/// # Errors
/// [`SweepError::BadDirection`] for a zero or non-finite entry.
pub fn unit_directions(directions: &[[f64; 3]]) -> Result<Vec<[f64; 3]>, SweepError> {
    directions.iter().enumerate().map(|(i, w)| unit(*w, i)).collect()
}

fn check_mesh(mesh: &dyn MeshRead, tol: f64) -> Result<(), SweepError> {
    if mesh.dim() != MeshDim::Three {
        return Err(SweepError::NotThreeD);
    }
    if !(0.0..1.0).contains(&tol) {
        return Err(SweepError::BadTolerance(tol));
    }
    if let Some(c) = (0..mesh.cell_count()).find(|&c| !mesh.cell_active(CellIx::new(c))) {
        return Err(SweepError::Inactive(c as u32));
    }
    if let Some(f) = (0..mesh.face_count()).find(|&f| mesh.face_kind(FaceIx::new(f)) == FaceKind::NonConformal) {
        return Err(SweepError::NonConformal(f as u32));
    }
    Ok(())
}

/// The dependency edges `(upwind, downwind)` of direction `w` (normalised here), sorted and
/// without duplicates. The edge set for `-w` is exactly the reversed set of `w`.
///
/// # Errors
/// [`SweepError`] for a bad direction, tolerance, mesh dimension, a non-conformal face or an
/// inactive cell.
pub fn dependencies(mesh: &dyn MeshRead, w: [f64; 3], graze_tol: f64) -> Result<Vec<[u32; 2]>, SweepError> {
    check_mesh(mesh, graze_tol)?;
    let w = unit(w, 0)?;
    Ok(edges_of(&interior_normals(mesh), w, graze_tol))
}

fn edges_of(faces: &[FaceRow], w: [f64; 3], tol: f64) -> Vec<[u32; 2]> {
    let mut e: Vec<[u32; 2]> = Vec::with_capacity(faces.len());
    for &(l, r, n) in faces {
        let d = w[0] * n[0] + w[1] * n[1] + w[2] * n[2];
        if d > tol {
            e.push([l, r]);
        } else if d < -tol {
            e.push([r, l]);
        }
    }
    e.sort_unstable();
    e.dedup();
    e
}

const UNSET: u32 = u32::MAX;

/// Components of the graph (`edges` sorted by source), numbered in Tarjan emission order: every
/// edge between two components goes from the higher number to the lower. Also returns the
/// CSR offsets of `edges` by source.
fn components(n: usize, edges: &[[u32; 2]]) -> (Vec<u32>, usize, Vec<u32>) {
    let mut off = vec![0u32; n + 1];
    for e in edges {
        off[e[0] as usize + 1] += 1;
    }
    for i in 0..n {
        off[i + 1] += off[i];
    }
    let adj = |u: usize| &edges[off[u] as usize..off[u + 1] as usize];
    let (mut index, mut low) = (vec![UNSET; n], vec![0u32; n]);
    let mut comp = vec![UNSET; n];
    let mut on_stack = vec![false; n];
    let (mut stack, mut call): (Vec<u32>, Vec<(u32, u32)>) = (Vec::new(), Vec::new());
    let (mut next_index, mut ncomp) = (0u32, 0u32);
    for root in 0..n {
        if index[root] != UNSET {
            continue;
        }
        call.push((root as u32, 0));
        index[root] = next_index;
        low[root] = next_index;
        next_index += 1;
        stack.push(root as u32);
        on_stack[root] = true;
        while let Some(&(u, k)) = call.last() {
            let u = u as usize;
            if let Some(e) = adj(u).get(k as usize) {
                if let Some(top) = call.last_mut() {
                    top.1 += 1;
                }
                let v = e[1] as usize;
                if index[v] == UNSET {
                    index[v] = next_index;
                    low[v] = next_index;
                    next_index += 1;
                    stack.push(v as u32);
                    on_stack[v] = true;
                    call.push((v as u32, 0));
                } else if on_stack[v] {
                    low[u] = low[u].min(index[v]);
                }
            } else {
                call.pop();
                if low[u] == index[u] {
                    while let Some(x) = stack.pop() {
                        on_stack[x as usize] = false;
                        comp[x as usize] = ncomp;
                        if x as usize == u {
                            break;
                        }
                    }
                    ncomp += 1;
                }
                if let Some(&(p, _)) = call.last() {
                    low[p as usize] = low[p as usize].min(low[u]);
                }
            }
        }
    }
    (comp, ncomp as usize, off)
}

fn sweep_one(n: usize, faces: &[FaceRow], w: [f64; 3], tol: f64) -> DirectionSweep {
    let edges = edges_of(faces, w, tol);
    let (comp, nc, off) = components(n, &edges);
    let (mut size, mut minid) = (vec![0u32; nc], vec![UNSET; nc]);
    for (c, &k) in comp.iter().enumerate() {
        size[k as usize] += 1;
        if minid[k as usize] == UNSET {
            minid[k as usize] = c as u32;
        }
    }
    // Cells grouped by component number (stable counting sort).
    let mut start = vec![0usize; nc + 1];
    for &k in &comp {
        start[k as usize + 1] += 1;
    }
    for i in 0..nc {
        start[i + 1] += start[i];
    }
    let mut order = vec![0u32; n];
    let mut fill = start.clone();
    for (c, &k) in comp.iter().enumerate() {
        order[fill[k as usize]] = c as u32;
        fill[k as usize] += 1;
    }
    // Descending component number is a topological order: all predecessors come first.
    let mut clevel = vec![0u32; nc];
    for k in (0..nc).rev() {
        let next = clevel[k] + 1;
        for &u in &order[start[k]..start[k + 1]] {
            for e in &edges[off[u as usize] as usize..off[u as usize + 1] as usize] {
                let kv = comp[e[1] as usize] as usize;
                if kv != k && clevel[kv] < next {
                    clevel[kv] = next;
                }
            }
        }
    }
    let level: Vec<u32> = comp.iter().map(|&k| clevel[k as usize]).collect();
    let scc: Vec<u32> = comp.iter().map(|&k| size[k as usize]).collect();
    let sccid: Vec<u32> = comp.iter().map(|&k| minid[k as usize]).collect();
    DirectionSweep {
        direction: w,
        max_level: level.iter().copied().max().unwrap_or(0),
        cycles: size.iter().filter(|&&s| s >= 2).count(),
        cyclic_cells: size.iter().filter(|&&s| s >= 2).map(|&s| s as usize).sum(),
        max_scc: size.iter().copied().max().unwrap_or(0),
        level,
        scc,
        sccid,
    }
}

/// Sweep data of `mesh` for every direction (each normalised), in input order.
///
/// Only `Interior` faces create dependencies. `graze_tol` bounds `|w . n|` for a grazing face
/// ([`GRAZE_TOL_DEFAULT`] is 1e-12).
///
/// # Errors
/// [`SweepError`] for a non-3D mesh, a non-conformal face, an inactive (refined-parent) cell, no
/// direction, a zero or non-finite direction, or a bad tolerance.
pub fn sweep_order(mesh: &dyn MeshRead, directions: &[[f64; 3]], graze_tol: f64) -> Result<Vec<DirectionSweep>, SweepError> {
    check_mesh(mesh, graze_tol)?;
    if directions.is_empty() {
        return Err(SweepError::NoDirections);
    }
    let dirs: Vec<[f64; 3]> = directions.iter().enumerate().map(|(i, w)| unit(*w, i)).collect::<Result<_, _>>()?;
    let faces = interior_normals(mesh);
    let n = mesh.cell_count();
    Ok(dirs.par_iter().map(|&w| sweep_one(n, &faces, w, graze_tol)).collect())
}

/// Copy `src` into the builder `b` with the sweep tags `sweep.level.<k>`, `sweep.scc.<k>` and
/// `sweep.sccid.<k>` added as cell tags (the geometry cache is not carried; a source tag with the
/// `sweep.` prefix is replaced). Returns the finished mesh (new ids from `alloc`) and the sweeps.
///
/// # Errors
/// [`SweepError`] as [`sweep_order`], for high-order meshes, or when the builder refuses a tag.
pub fn sweep_tagged_mesh<B: MeshBuild>(
    src: &dyn MeshRead,
    directions: &[[f64; 3]],
    graze_tol: f64,
    mut b: B,
    alloc: &mut SerialAlloc,
) -> Result<(Finished<B::Output>, Vec<DirectionSweep>), SweepError> {
    let sweeps = sweep_order(src, directions, graze_tol)?;
    copy_into(src, &mut b)?;
    for (k, s) in sweeps.iter().enumerate() {
        let col = |v: &[u32]| TagValues::I64(v.iter().map(|&x| i64::from(x)).collect());
        b.add_tag(&format!("{SWEEP_TAG_PREFIX}level.{k}"), MeshEntityKind::Cell, col(&s.level))?;
        b.add_tag(&format!("{SWEEP_TAG_PREFIX}scc.{k}"), MeshEntityKind::Cell, col(&s.scc))?;
        b.add_tag(&format!("{SWEEP_TAG_PREFIX}sccid.{k}"), MeshEntityKind::Cell, col(&s.sccid))?;
    }
    Ok((b.finish(alloc)?, sweeps))
}

/// Same-order copy of a linear 3D mesh: vertices, faces, cells, classification, sets, edge
/// classes and tags (except `sweep.*`).
fn copy_into<B: MeshBuild>(src: &dyn MeshRead, b: &mut B) -> Result<(), SweepError> {
    let (nv, nf, nc) = (src.vertex_count(), src.face_count(), src.cell_count());
    if src.dim() != MeshDim::Three {
        return Err(SweepError::NotThreeD);
    }
    if (0..nc).any(|c| src.high_order_cell(CellIx::new(c)).is_some()) || (0..nf).any(|f| src.face_curve(FaceIx::new(f)).is_some()) {
        return Err(SweepError::HighOrder);
    }
    b.reserve(nv, nc);
    for v in 0..nv {
        let p: Point3 = src.point(v);
        let nvx = b.add_vertex(p)?;
        b.set_class(MeshEntityRef::Vertex(nvx), src.vertex_class(VertexIx::new(v)))?;
    }
    for f in 0..nf {
        let fi = FaceIx::new(f);
        let nfx = b.add_face(src.face_vertices(fi))?;
        b.set_class(MeshEntityRef::Face(nfx), src.face_class(fi))?;
        if !matches!(src.face_kind(fi), FaceKind::Interior | FaceKind::Boundary) {
            b.set_face_kind(nfx, src.face_kind(fi))?;
        }
    }
    for c in 0..nc {
        let ci = CellIx::new(c);
        let ncx = b.add_cell(src.cell_faces(ci), src.cell_corners(ci))?;
        b.set_class(MeshEntityRef::Cell(ncx), src.cell_class(ci))?;
        if let Some(p) = src.cell_parent(ci) {
            b.set_cell_parent(ncx, p)?;
        }
        if !src.cell_active(ci) {
            b.set_cell_active(ncx, false)?;
        }
    }
    if let Some(t) = src.edges() {
        for (e, vs) in t.vertices.iter().enumerate() {
            b.set_class(MeshEntityRef::Edge(vs[0], vs[1]), t.class[e])?;
        }
    }
    for s in src.sets() {
        b.add_set(&s.name, s.members.clone())?;
        if let Some(l) = s.label {
            b.set_label(&s.name, Some(l))?;
        }
    }
    for t in src.tags() {
        if !t.name.starts_with(SWEEP_TAG_PREFIX) {
            b.add_tag(&t.name, t.target, t.values.clone())?;
        }
    }
    Ok(())
}

/// One point of a quadrature: a unit direction and its weight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuadPoint {
    /// Direction cosines `(mu, eta, xi)`, unit length.
    pub direction: [f64; 3],
    /// Weight; the weights of one octant sum to 1.
    pub weight: f64,
}

/// The level-symmetric (LQn) quadrature of order `order` in {2, 4, 6, 8}: `order * (order + 2)`
/// points, `order (order + 2) / 8` per octant.
///
/// Cosines are `mu_i^2 = mu_1^2 + (i - 1) * 2 (1 - 3 mu_1^2) / (order - 2)`, so
/// `mu_i^2 + mu_j^2 + mu_k^2 = 1` whenever `i + j + k = order / 2 + 2` (exact to rounding).
/// `mu_1` is `1/sqrt(3)` for S2, the root of the fourth-moment condition for S4
/// (`0.3500212`), and the published value for S6 (`0.2666355`) and S8 (`0.2182179`). The weights
/// are the published 7-digit class weights renormalised to sum to 1 per octant. Table order:
/// octants `(+,+,+)`, `(-,+,+)`, `(+,-,+)`, `(-,-,+)`, `(+,+,-)`, `(-,+,-)`, `(+,-,-)`,
/// `(-,-,-)` (signs of x, y, z); within an octant `i` ascending, then `j`, with
/// `k = order / 2 + 2 - i - j` kept when in range, and `(mu_i, mu_j, mu_k)` the (x, y, z) cosines.
///
/// # Errors
/// [`SweepError::BadOrder`] for any other order.
pub fn level_symmetric(order: u32) -> Result<Vec<QuadPoint>, SweepError> {
    let h = (order / 2) as usize;
    // mu_1 and the (unnormalised) weight of a sorted index triple.
    let (mu1, class_w): (f64, fn(&[usize; 3]) -> f64) = match order {
        2 => (1.0 / 3f64.sqrt(), |_| 1.0),
        4 => (((4.0 - 6.4f64.sqrt()) / 12.0).sqrt(), |_| 1.0),
        6 => (0.2666355, |t| if t[2] == 3 { 0.1761263 } else { 0.1572071 }),
        8 => (0.2182179, |t| match (t[0], t[1], t[2]) {
            (1, 1, 4) => 0.1209877,
            (2, 2, 2) => 0.0925926,
            _ => 0.0907407,
        }),
        _ => return Err(SweepError::BadOrder(order)),
    };
    let delta = if order > 2 { 2.0 * (1.0 - 3.0 * mu1 * mu1) / f64::from(order - 2) } else { 0.0 };
    let mu = |i: usize| (mu1 * mu1 + (i - 1) as f64 * delta).sqrt();
    let mut octant: Vec<([f64; 3], f64)> = Vec::new();
    for i in 1..=h {
        for j in 1..=h {
            let Some(k) = (h + 2).checked_sub(i + j) else { continue };
            if !(1..=h).contains(&k) {
                continue;
            }
            let mut t = [i, j, k];
            t.sort_unstable();
            octant.push(([mu(i), mu(j), mu(k)], class_w(&t)));
        }
    }
    let total: f64 = octant.iter().map(|p| p.1).sum();
    let mut out = Vec::with_capacity(8 * octant.len());
    for o in 0..8usize {
        let s = |bit: usize| if (o >> bit) & 1 == 1 { -1.0 } else { 1.0 };
        for (d, w) in &octant {
            out.push(QuadPoint { direction: [s(0) * d[0], s(1) * d[1], s(2) * d[2]], weight: w / total });
        }
    }
    Ok(out)
}
