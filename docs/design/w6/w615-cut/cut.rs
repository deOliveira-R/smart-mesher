//! W6-15 PROTOB: the CUT (a mesh of tetrahedra and pyramids made from a mesh with warped faces, for tracking only) and the
//! reference tools of the harness (independent of the tracker). Not a crate file: copied as `w615cut.rs` into the test tree of
//! `sm-rt` and of `sm-mesher` in the cloud checkout only (see `run-*.sh`).
//!
//! THE CUT. A face is FANNED when the tracker treats it as non-planar (its own measure, `core.rs` `derive`:
//! `max |n . (p - apex)| <= planarity_tol * bbox diameter`, `n` the unit area vector of the fan about the vertex mean), or, in
//! `Mode::All` (the control), when it has more than three vertices. A cell is CUT when it has a fanned face. A cut cell is
//! replaced by pieces about its centre `g` (the validator's centre: the centroid of the fan polyhedron):
//!   * a triangle face: one tetrahedron `(face, g)`;
//!   * a fanned face of `n` vertices: `n` tetrahedra `(a_i, a_{i+1}, apex, g)` (the fan the tracker and the validator use);
//!   * a face that is planar for the tracker and has more than three vertices: ONE pyramid `(loop, g)`, the face stays whole.
//! The apex of a fanned face is ONE new vertex per face (`sm_mesh_api::face_apex`), shared by the two cells of the face, so the
//! two neighbours of a face carry the same triangles by construction (the builder finds a face by its vertex set). An uncut cell
//! is kept whole (its faces are all planar for the tracker, so it may share only whole faces with a cut cell).
//! Every piece carries `parent[new cell] = original cell` and the class of the parent.
use sm_core::Point3;
use sm_mesh_api::reference::{ReferenceBuilder, ReferenceMesh};
use sm_mesh_api::{
    CellIx, FaceIx, FaceKind, MeshBuild, MeshEntityRef, MeshRead, SerialAlloc, Side, VertexIx, cell_volume_centroid, face_apex,
};

pub type V3 = [f64; 3];

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn add(a: V3, b: V3, k: f64) -> V3 {
    [a[0] + k * b[0], a[1] + k * b[1], a[2] + k * b[2]]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn unit(a: V3) -> V3 {
    let n = dot(a, a).sqrt();
    [a[0] / n, a[1] / n, a[2] / n]
}
pub fn pt(m: &dyn MeshRead, v: usize) -> V3 {
    let co = m.coords();
    [co.x[v], co.y[v], co.z[v]]
}
pub fn loop_pts(m: &dyn MeshRead, f: FaceIx) -> Vec<V3> {
    m.face_vertices(f).iter().map(|v| pt(m, v.get())).collect()
}

/// The tracker's planarity test on face `f` (a copy of `crates/sm-rt/src/core.rs` `derive`, so that the cut and the tracker
/// agree; the cut mesh is then built and the tracker must report 0 faceted faces on it).
pub fn tracker_nonplanar(m: &dyn MeshRead, f: FaceIx, tol: f64) -> bool {
    let l = loop_pts(m, f);
    let n = l.len();
    if n == 3 {
        return false;
    }
    let s = l.iter().fold([0.0; 3], |a, p| [a[0] + p[0], a[1] + p[1], a[2] + p[2]]);
    let apex = [s[0] * (1.0 / n as f64), s[1] * (1.0 / n as f64), s[2] * (1.0 / n as f64)];
    let mut a = [0.0; 3];
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for i in 0..n {
        let (p, q) = (l[i], l[(i + 1) % n]);
        let c = cross(sub(p, apex), sub(q, apex));
        a = [a[0] + 0.5 * c[0], a[1] + 0.5 * c[1], a[2] + 0.5 * c[2]];
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let len = dot(a, a).sqrt();
    if len == 0.0 || !len.is_finite() {
        return false;
    }
    let nrm = [a[0] / len, a[1] / len, a[2] / len];
    let d = dot(nrm, apex);
    let diam = dot(sub(hi, lo), sub(hi, lo)).sqrt();
    let dev = l.iter().map(|&p| (dot(nrm, p) - d).abs()).fold(0.0, f64::max);
    dev > tol * diam
}

#[derive(Clone, Copy, Debug)]
pub enum Mode {
    /// Fan the faces the tracker treats as non-planar at this tolerance; cut the cells that have one.
    NonPlanar(f64),
    /// CONTROL: fan every face of more than three vertices and cut every cell (a plain tetrahedral mesh with the same vertex
    /// star: on a flat mesh the fans are flat).
    All,
}

#[derive(Clone, Debug, Default)]
pub struct CutStats {
    pub cells: usize,
    pub cut_cells: usize,
    pub uncut_cells: usize,
    pub fanned_faces: usize,
    pub tets: usize,
    pub pyramids: usize,
    pub new_cells: usize,
    pub new_vertices: usize,
    pub nonpositive_pieces: usize,
    /// Largest `|sum of piece volumes - parent volume| / parent volume` over the cut cells.
    pub max_rel_volume_error: f64,
}

pub struct Cut {
    pub mesh: ReferenceMesh,
    /// Parent (original) cell of every cell of `mesh`.
    pub parent: Vec<u32>,
    pub stats: CutStats,
}

fn err<E: std::fmt::Debug>(e: E) -> String {
    format!("{e:?}")
}

/// Outward loop of face `sf` as seen from its cell.
fn outward(l: &[VertexIx], side: Side) -> Vec<VertexIx> {
    if side == Side::Left { l.to_vec() } else { l.iter().rev().copied().collect() }
}

pub fn cut(m: &dyn MeshRead, mode: Mode) -> Result<Cut, String> {
    let (nv, nf, nc) = (m.vertex_count(), m.face_count(), m.cell_count());
    let fanned: Vec<bool> = (0..nf)
        .map(|f| {
            let f = FaceIx::new(f);
            let n = m.face_vertices(f).len();
            match mode {
                Mode::NonPlanar(tol) => n > 3 && tracker_nonplanar(m, f, tol),
                Mode::All => n > 3,
            }
        })
        .collect();
    let mut b = ReferenceBuilder::new();
    let mut vs: Vec<VertexIx> = Vec::with_capacity(nv + nf);
    for v in 0..nv {
        let p = pt(m, v);
        vs.push(b.add_vertex(Point3::new(p[0], p[1], p[2])).map_err(err)?);
    }
    let mut apex_v: Vec<Option<VertexIx>> = vec![None; nf];
    let mut st = CutStats { cells: nc, ..CutStats::default() };
    for f in 0..nf {
        if fanned[f] {
            let a = face_apex(m, FaceIx::new(f));
            apex_v[f] = Some(b.add_vertex(Point3::new(a.x, a.y, a.z)).map_err(err)?);
            st.fanned_faces += 1;
        }
    }
    let mut parent: Vec<u32> = Vec::new();
    let mut centre_v: Vec<(VertexIx, usize)> = Vec::new();
    for c in 0..nc {
        let ci = CellIx::new(c);
        let cut_it = m.cell_faces(ci).iter().any(|sf| fanned[sf.face().get()]);
        if !cut_it {
            let loops: Vec<Vec<VertexIx>> = m.cell_faces(ci).iter().map(|sf| outward(m.face_vertices(sf.face()), sf.side())).collect();
            let refs: Vec<&[VertexIx]> = loops.iter().map(Vec::as_slice).collect();
            let added = b.add_polyhedron(&refs).map_err(err)?;
            b.set_class(MeshEntityRef::Cell(added.cell), m.cell_class(ci)).map_err(err)?;
            parent.push(c as u32);
            st.uncut_cells += 1;
            continue;
        }
        st.cut_cells += 1;
        let (vol, g) = cell_volume_centroid(m, ci);
        let gv = b.add_vertex(Point3::new(g.x, g.y, g.z)).map_err(err)?;
        centre_v.push((gv, c));
        let mut piece_vol = 0.0;
        for sf in m.cell_faces(ci) {
            let l = outward(m.face_vertices(sf.face()), sf.side());
            let n = l.len();
            // Each piece: (outward loops, volume sign check data).
            let mut pieces: Vec<Vec<Vec<VertexIx>>> = Vec::new();
            if n == 3 || fanned[sf.face().get()] {
                for i in 0..n {
                    let (a, bb, cc) = if n == 3 {
                        if i > 0 {
                            break;
                        }
                        (l[0], l[1], l[2])
                    } else {
                        (l[i], l[(i + 1) % n], apex_v[sf.face().get()].expect("apex"))
                    };
                    pieces.push(vec![vec![a, bb, cc], vec![a, cc, gv], vec![cc, bb, gv], vec![a, gv, bb]]);
                    st.tets += 1;
                }
            } else {
                let mut loops = vec![l.clone()];
                for i in 0..n {
                    let (x, y) = (l[i], l[(i + 1) % n]);
                    loops.push(vec![y, x, gv]);
                }
                pieces.push(loops);
                st.pyramids += 1;
            }
            for loops in pieces {
                let refs: Vec<&[VertexIx]> = loops.iter().map(Vec::as_slice).collect();
                let added = b.add_polyhedron(&refs).map_err(err)?;
                b.set_class(MeshEntityRef::Cell(added.cell), m.cell_class(ci)).map_err(err)?;
                parent.push(c as u32);
                // Volume of the piece: base fan about its centroid (the base loop is planar or a triangle) against g.
                let base = &loops[0];
                let pts: Vec<V3> = base.iter().map(|v| pt_of(&b, *v)).collect();
                let gp = pt_of(&b, gv);
                let mean = pts.iter().fold([0.0; 3], |a, p| add(a, *p, 1.0 / pts.len() as f64));
                let mut v6 = 0.0;
                for i in 0..pts.len() {
                    // outward base with g on the inner side: the piece volume is det(mean-g, p_i-g, p_i+1-g)/6 > 0
                    v6 += dot(sub(mean, gp), cross(sub(pts[i], gp), sub(pts[(i + 1) % pts.len()], gp))) / 6.0;
                }
                piece_vol += v6;
                if v6 <= 0.0 {
                    st.nonpositive_pieces += 1;
                }
            }
        }
        st.max_rel_volume_error = st.max_rel_volume_error.max((piece_vol - vol).abs() / vol.abs());
    }
    st.new_cells = parent.len();
    st.new_vertices = apex_v.iter().flatten().count() + centre_v.len();
    // Classes: vertices (originals copied, apexes on their face's class, centres on the parent cell's), faces copied.
    for v in 0..nv {
        b.set_class(MeshEntityRef::Vertex(vs[v]), m.vertex_class(VertexIx::new(v))).map_err(err)?;
    }
    for f in 0..nf {
        if let Some(a) = apex_v[f] {
            b.set_class(MeshEntityRef::Vertex(a), m.face_class(FaceIx::new(f))).map_err(err)?;
        }
    }
    for (g, c) in &centre_v {
        b.set_class(MeshEntityRef::Vertex(*g), m.cell_class(CellIx::new(*c))).map_err(err)?;
    }
    for f in 0..nf {
        let fi = FaceIx::new(f);
        let l = m.face_vertices(fi);
        let mut targets: Vec<Vec<VertexIx>> = Vec::new();
        if fanned[f] {
            let a = apex_v[f].expect("apex");
            for i in 0..l.len() {
                targets.push(vec![l[i], l[(i + 1) % l.len()], a]);
            }
        } else {
            targets.push(l.to_vec());
        }
        for t in targets {
            if let Some((nf_, _)) = b.find_face(&t) {
                // Faces that are only in the interior of one cut cell never come from an original face; these do.
                b.set_class(MeshEntityRef::Face(nf_), m.face_class(fi)).map_err(err)?;
                let k = m.face_kind(fi);
                if k != FaceKind::Interior && k != FaceKind::Boundary {
                    b.set_face_kind(nf_, k).map_err(err)?;
                }
            }
        }
    }
    let mesh = b.finish(&mut SerialAlloc::new()).map_err(err)?.mesh;
    Ok(Cut { mesh, parent, stats: st })
}

fn pt_of(b: &ReferenceBuilder, v: VertexIx) -> V3 {
    let p = b.vertex_point(v);
    [p.x, p.y, p.z]
}

// ------------------------------------------------------------------------------------------------------------------
// Reference tools, independent of the tracker.

/// Fan triangles of a face about the vertex mean (the triangle itself for a triangle): the surface of record.
pub fn fan(l: &[V3]) -> Vec<[V3; 3]> {
    let n = l.len();
    if n == 3 {
        return vec![[l[0], l[1], l[2]]];
    }
    let s = l.iter().fold([0.0; 3], |a, p| [a[0] + p[0], a[1] + p[1], a[2] + p[2]]);
    let ap = [s[0] / n as f64, s[1] / n as f64, s[2] / n as f64];
    (0..n).map(|i| [ap, l[i], l[(i + 1) % n]]).collect()
}

/// Moller-Trumbore, parameter along the line (either sign), inclusive edges (`1e-12`). `None` when parallel.
fn mt(tri: &[V3; 3], o: V3, d: V3) -> Option<f64> {
    let [a, b, c] = *tri;
    let (e1, e2) = (sub(b, a), sub(c, a));
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-18 {
        return None;
    }
    let tv = sub(o, a);
    let u = dot(tv, p) / det;
    let q = cross(tv, e1);
    let v = dot(d, q) / det;
    let e = 1e-12;
    (u >= -e && v >= -e && u + v <= 1.0 + e).then(|| dot(e2, q) / det)
}

struct FaceBox {
    tris: Vec<[V3; 3]>,
    lo: V3,
    hi: V3,
    boundary: bool,
}

/// The fan surface of every face of the ORIGINAL mesh, with a box prefilter and, for a large mesh, a uniform grid of the face boxes
/// (so that a line meets only the faces whose boxes it passes; the result is the same as the brute-force scan, which a test checks).
pub struct Surf {
    faces: Vec<FaceBox>,
    grid: Option<Grid>,
}

struct Grid {
    lo: V3,
    h: V3,
    n: [usize; 3],
    off: Vec<u32>,
    ids: Vec<u32>,
}

thread_local! {
    /// Mailbox of the grid walk: the stamp of the last line that looked at a face.
    static MARK: std::cell::RefCell<(Vec<u32>, u32)> = const { std::cell::RefCell::new((Vec::new(), 0)) };
}

impl Surf {
    /// Brute-force scan for a mesh of at most `GRID_MIN_FACES` faces, a grid above.
    pub fn new(m: &dyn MeshRead) -> Self {
        Self::build(m, GRID_MIN_FACES)
    }

    /// With the grid whatever the size (tests), or never (`usize::MAX`).
    pub fn build(m: &dyn MeshRead, grid_min_faces: usize) -> Self {
        let faces: Vec<FaceBox> = (0..m.face_count())
            .map(|f| {
                let l = loop_pts(m, FaceIx::new(f));
                let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
                for p in &l {
                    for k in 0..3 {
                        lo[k] = lo[k].min(p[k]);
                        hi[k] = hi[k].max(p[k]);
                    }
                }
                FaceBox { tris: fan(&l), lo, hi, boundary: m.face_right(FaceIx::new(f)).is_none() }
            })
            .collect();
        let grid = (faces.len() >= grid_min_faces).then(|| Grid::new(&faces));
        Surf { faces, grid }
    }

    /// Calls `f` once per face whose (padded) box the line may pass: all faces, or those of the grid voxels it walks.
    fn candidates(&self, o: V3, d: V3, f: &mut dyn FnMut(usize)) {
        let Some(g) = &self.grid else {
            (0..self.faces.len()).for_each(f);
            return;
        };
        // clip the line to the grid box
        let hi = [g.lo[0] + g.h[0] * g.n[0] as f64, g.lo[1] + g.h[1] * g.n[1] as f64, g.lo[2] + g.h[2] * g.n[2] as f64];
        let (mut ta, mut tb) = (f64::NEG_INFINITY, f64::INFINITY);
        for k in 0..3 {
            if d[k].abs() < 1e-300 {
                if o[k] < g.lo[k] || o[k] > hi[k] {
                    return;
                }
            } else {
                let (a, b) = ((g.lo[k] - o[k]) / d[k], (hi[k] - o[k]) / d[k]);
                ta = ta.max(a.min(b));
                tb = tb.min(a.max(b));
            }
        }
        if ta > tb {
            return;
        }
        MARK.with(|cell| {
            let (marks, stamp) = &mut *cell.borrow_mut();
            if marks.len() != self.faces.len() {
                *marks = vec![0; self.faces.len()];
                *stamp = 0;
            }
            *stamp += 1;
            let st = *stamp;
            // Amanatides-Woo walk from the entry point
            let p = |t: f64| [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t];
            let p0 = p(ta);
            let mut ix = [0i64; 3];
            let (mut tmax, mut tdel, mut step) = ([f64::INFINITY; 3], [f64::INFINITY; 3], [0i64; 3]);
            for k in 0..3 {
                ix[k] = (((p0[k] - g.lo[k]) / g.h[k]).floor() as i64).clamp(0, g.n[k] as i64 - 1);
                if d[k] > 0.0 {
                    step[k] = 1;
                    tdel[k] = g.h[k] / d[k];
                    tmax[k] = (g.lo[k] + g.h[k] * (ix[k] + 1) as f64 - o[k]) / d[k];
                } else if d[k] < 0.0 {
                    step[k] = -1;
                    tdel[k] = -g.h[k] / d[k];
                    tmax[k] = (g.lo[k] + g.h[k] * ix[k] as f64 - o[k]) / d[k];
                }
            }
            loop {
                let v = (ix[2] as usize * g.n[1] + ix[1] as usize) * g.n[0] + ix[0] as usize;
                for &fi in &g.ids[g.off[v] as usize..g.off[v + 1] as usize] {
                    if marks[fi as usize] != st {
                        marks[fi as usize] = st;
                        f(fi as usize);
                    }
                }
                let k = if tmax[0] <= tmax[1] && tmax[0] <= tmax[2] { 0 } else if tmax[1] <= tmax[2] { 1 } else { 2 };
                if tmax[k] > tb || step[k] == 0 {
                    break;
                }
                ix[k] += step[k];
                if ix[k] < 0 || ix[k] >= g.n[k] as i64 {
                    break;
                }
                tmax[k] += tdel[k];
            }
        });
    }

    /// Sorted crossings of the line with the fan surface: `(parameter, faces met there)`, hits within `1e-9` merged (their face
    /// lists united); `boundary_only` restricts to the faces with one cell. Second value: the line lies in the plane of a fan
    /// triangle (within 1e-9) and meets it, so the reference is ambiguous by construction (such a triangle gives no crossing).
    pub fn crossings(&self, o: V3, d: V3, boundary_only: bool) -> (Vec<(f64, Vec<u32>)>, bool) {
        let mut out: Vec<(f64, u32)> = Vec::new();
        let mut in_surface = false;
        self.candidates(o, d, &mut |fi| {
            let b = &self.faces[fi];
            if boundary_only && !b.boundary {
                return;
            }
            let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
            let mut ok = true;
            for k in 0..3 {
                let (lo, hi) = (b.lo[k] - 1e-9, b.hi[k] + 1e-9);
                if d[k].abs() < 1e-300 {
                    if o[k] < lo || o[k] > hi {
                        ok = false;
                        break;
                    }
                } else {
                    let (a, c) = ((lo - o[k]) / d[k], (hi - o[k]) / d[k]);
                    t0 = t0.max(a.min(c));
                    t1 = t1.min(a.max(c));
                }
            }
            if !ok || t0 > t1 {
                return;
            }
            let mut mine: Vec<f64> = Vec::new();
            for tri in &b.tris {
                // A line that lies in the plane of a fan triangle (within 1e-9) and meets it: the crossing is not defined.
                let n = unit(cross(sub(tri[1], tri[0]), sub(tri[2], tri[0])));
                if dot(n, d).abs() < 1e-6 && dot(n, sub(o, tri[0])).abs() < 1e-9 {
                    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
                    for i in 0..3 {
                        let (a, bq) = (tri[i], tri[(i + 1) % 3]);
                        let mi = cross(n, sub(bq, a)); // inward in the plane for a counter-clockwise triangle about n
                        let (c0, c1) = (dot(sub(o, a), mi), dot(d, mi));
                        let tol = 1e-9 * dot(mi, mi).sqrt();
                        if c1.abs() < 1e-300 {
                            if c0 < -tol {
                                lo = f64::INFINITY;
                            }
                        } else if c1 > 0.0 {
                            lo = lo.max((-c0 - tol) / c1);
                        } else {
                            hi = hi.min((-c0 + tol) / c1);
                        }
                    }
                    if lo <= hi {
                        in_surface = true;
                        continue;
                    }
                }
                if let Some(t) = mt(tri, o, d) {
                    if !mine.iter().any(|x| (x - t).abs() < 1e-9) {
                        mine.push(t);
                    }
                }
            }
            out.extend(mine.into_iter().map(|t| (t, fi as u32)));
        });
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut merged: Vec<(f64, Vec<u32>)> = Vec::new();
        for (t, f) in out {
            match merged.last_mut() {
                Some(last) if (t - last.0).abs() < 1e-9 => {
                    if !last.1.contains(&f) {
                        last.1.push(f);
                    }
                }
                _ => merged.push((t, vec![f])),
            }
        }
        (merged, in_surface)
    }
}

const GRID_MIN_FACES: usize = 20_000;

impl Grid {
    fn new(faces: &[FaceBox]) -> Self {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for b in faces {
            for k in 0..3 {
                lo[k] = lo[k].min(b.lo[k] - 1e-9);
                hi[k] = hi[k].max(b.hi[k] + 1e-9);
            }
        }
        let ext = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
        // about two faces per voxel on average
        let vol = ext[0].max(1e-9) * ext[1].max(1e-9) * ext[2].max(1e-9);
        let hh = (vol / (faces.len() as f64 / 2.0)).cbrt();
        let n = [0, 1, 2].map(|k| ((ext[k] / hh).ceil() as usize).clamp(1, 4096));
        let h = [0, 1, 2].map(|k| (ext[k] / n[k] as f64).max(1e-12));
        let range = |b: &FaceBox| -> ([usize; 3], [usize; 3]) {
            let (mut a, mut z) = ([0usize; 3], [0usize; 3]);
            for k in 0..3 {
                let (l, u) = (b.lo[k] - 1e-9, b.hi[k] + 1e-9);
                a[k] = (((l - lo[k]) / h[k]).floor().max(0.0) as usize).min(n[k] - 1);
                z[k] = (((u - lo[k]) / h[k]).floor().max(0.0) as usize).min(n[k] - 1);
            }
            (a, z)
        };
        let nvox = n[0] * n[1] * n[2];
        let mut cnt = vec![0u32; nvox + 1];
        for b in faces {
            let (a, z) = range(b);
            for iz in a[2]..=z[2] {
                for iy in a[1]..=z[1] {
                    for ix in a[0]..=z[0] {
                        cnt[(iz * n[1] + iy) * n[0] + ix + 1] += 1;
                    }
                }
            }
        }
        for v in 0..nvox {
            cnt[v + 1] += cnt[v];
        }
        let off = cnt.clone();
        let mut fill = cnt;
        let mut ids = vec![0u32; off[nvox] as usize];
        for (fi, b) in faces.iter().enumerate() {
            let (a, z) = range(b);
            for iz in a[2]..=z[2] {
                for iy in a[1]..=z[1] {
                    for ix in a[0]..=z[0] {
                        let v = (iz * n[1] + iy) * n[0] + ix;
                        ids[fill[v] as usize] = fi as u32;
                        fill[v] += 1;
                    }
                }
            }
        }
        Grid { lo, h, n, off, ids }
    }
}

/// Winding number of cell `c` of the original mesh about `p` (solid angles of its fan triangles): 1 inside, 0 outside, 1/2 on a face.
pub fn winding(m: &dyn MeshRead, c: usize, p: V3) -> f64 {
    let mut w = 0.0;
    for s in m.cell_faces(CellIx::new(c)).iter() {
        let f = s.face();
        let left = s.side() == Side::Left;
        for t in fan(&loop_pts(m, f)) {
            let (a, b, cc) = (sub(t[0], p), sub(t[1], p), sub(t[2], p));
            let (la, lb, lc) = (dot(a, a).sqrt(), dot(b, b).sqrt(), dot(cc, cc).sqrt());
            let num = dot(a, cross(b, cc));
            let den = la * lb * lc + dot(a, b) * lc + dot(a, cc) * lb + dot(b, cc) * la;
            let om = 2.0 * num.atan2(den);
            w += if left { om } else { -om };
        }
    }
    w / (4.0 * std::f64::consts::PI)
}

/// Distance from `p` to the triangle `t` (closest point, Ericson).
pub fn point_tri_dist(p: V3, t: &[V3; 3]) -> f64 {
    let [a, b, c] = *t;
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    let q = if d1 <= 0.0 && d2 <= 0.0 {
        a
    } else {
        let bp = sub(p, b);
        let (d3, d4) = (dot(ab, bp), dot(ac, bp));
        if d3 >= 0.0 && d4 <= d3 {
            b
        } else if d1 * d4 - d3 * d2 <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
            add(a, ab, d1 / (d1 - d3))
        } else {
            let cp = sub(p, c);
            let (d5, d6) = (dot(ab, cp), dot(ac, cp));
            if d6 >= 0.0 && d5 <= d6 {
                c
            } else if d5 * d2 - d1 * d6 <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
                add(a, ac, d2 / (d2 - d6))
            } else if d3 * d6 - d5 * d4 <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
                add(b, sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)))
            } else {
                let va = d3 * d6 - d5 * d4;
                let vb = d5 * d2 - d1 * d6;
                let vc = d1 * d4 - d3 * d2;
                let den = 1.0 / (va + vb + vc);
                add(add(a, ab, vb * den), ac, vc * den)
            }
        }
    };
    let r = sub(p, q);
    dot(r, r).sqrt()
}

/// Distance from `p` to the fan surface of the faces of cell `c` of `m`.
pub fn dist_to_cell_surface(m: &dyn MeshRead, c: usize, p: V3) -> f64 {
    let mut best = f64::INFINITY;
    for s in m.cell_faces(CellIx::new(c)) {
        for t in fan(&loop_pts(m, s.face())) {
            best = best.min(point_tri_dist(p, &t));
        }
    }
    best
}

/// Distance between the segments `p1 q1` and `p2 q2` (Ericson).
pub fn seg_seg_dist(p1: V3, q1: V3, p2: V3, q2: V3) -> f64 {
    let (d1, d2, r) = (sub(q1, p1), sub(q2, p2), sub(p1, p2));
    let (a, e, f) = (dot(d1, d1), dot(d2, d2), dot(d2, r));
    let (s, t);
    if a <= 1e-300 && e <= 1e-300 {
        (s, t) = (0.0, 0.0);
    } else if a <= 1e-300 {
        s = 0.0;
        t = (f / e).clamp(0.0, 1.0);
    } else {
        let c = dot(d1, r);
        if e <= 1e-300 {
            t = 0.0;
            s = (-c / a).clamp(0.0, 1.0);
        } else {
            let b = dot(d1, d2);
            let den = a * e - b * b;
            let mut ss = if den > 1e-300 { ((b * f - c * e) / den).clamp(0.0, 1.0) } else { 0.0 };
            let mut tt = (b * ss + f) / e;
            if tt < 0.0 {
                tt = 0.0;
                ss = (-c / a).clamp(0.0, 1.0);
            } else if tt > 1.0 {
                tt = 1.0;
                ss = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t) = (ss, tt);
        }
    }
    let (c1, c2) = (add(p1, d1, s), add(p2, d2, t));
    let w = sub(c1, c2);
    dot(w, w).sqrt()
}

/// Index of the edges of a mesh for `min_dist`: the face boxes padded by `EDGE_CAP`, in the same grid as `Surf`.
pub struct EdgeIdx(Surf);

/// Distances to an edge above this are reported as infinite (the histograms stop at 1e-3).
pub const EDGE_CAP: f64 = 1e-3;

impl EdgeIdx {
    pub fn new(m: &dyn MeshRead) -> Self {
        Self::build(m, GRID_MIN_FACES)
    }

    /// With the grid from `grid_min_faces` faces on (0: always, for the test).
    pub fn build(m: &dyn MeshRead, grid_min_faces: usize) -> Self {
        let mut s = Surf::build(m, usize::MAX);
        for b in &mut s.faces {
            b.tris.clear();
            for k in 0..3 {
                b.lo[k] -= EDGE_CAP;
                b.hi[k] += EDGE_CAP;
            }
        }
        if s.faces.len() >= grid_min_faces {
            s.grid = Some(Grid::new(&s.faces));
        }
        EdgeIdx(s)
    }

    /// Distance of the segment `a`-`b` to the nearest edge of `m` (infinite above `EDGE_CAP`); only faces whose padded box the
    /// line through the segment passes are looked at.
    pub fn min_dist(&self, m: &dyn MeshRead, a: V3, b: V3) -> f64 {
        let d = sub(b, a);
        let len = dot(d, d).sqrt();
        let mut best = f64::INFINITY;
        let mut one = |f: usize| {
            let l = loop_pts(m, FaceIx::new(f));
            for i in 0..l.len() {
                best = best.min(seg_seg_dist(a, b, l[i], l[(i + 1) % l.len()]));
            }
        };
        if len < 1e-12 {
            (0..self.0.faces.len()).for_each(&mut one);
        } else {
            self.0.candidates(a, [d[0] / len, d[1] / len, d[2] / len], &mut one);
        }
        if best > EDGE_CAP { f64::INFINITY } else { best }
    }
}

/// Brute-force distance of the segment to the nearest edge (used by tests of `EdgeIdx`).
pub fn min_edge_dist(m: &dyn MeshRead, a: V3, b: V3) -> f64 {
    let mut best = f64::INFINITY;
    for f in 0..m.face_count() {
        let l = loop_pts(m, FaceIx::new(f));
        for i in 0..l.len() {
            best = best.min(seg_seg_dist(a, b, l[i], l[(i + 1) % l.len()]));
        }
    }
    best
}

// ------------------------------------------------------------------------------------------------------------------
// Tracing a line through the (cut) tracker and comparing it with the reference.

use sm_core::Vector3;
use sm_rt::MeshTracker;
use sm_rt_api::{FaceAction, Scratch, StepEnd, Tracker};

/// One traced line: the steps `(cell, dist)`, whether it was lost, and the counts the harness reports.
pub struct Line {
    pub steps: Vec<(u32, f64)>,
    pub lost: bool,
    pub sum: f64,
}

/// Trace from `p0` along `d` to the end of the model (or a loss), like `mini.rs` and `trace_to_end`.
pub fn trace(t: &MeshTracker, p0: V3, d: V3, sc: &mut Scratch) -> Line {
    let mut r = Line { steps: Vec::new(), lost: false, sum: 0.0 };
    let Ok(mut st) = t.init_state(Point3::new(p0[0], p0[1], p0[2]), Vector3::new(d[0], d[1], d[2]), None, sc) else {
        r.lost = true;
        return r;
    };
    if st.cell.is_none() {
        r.lost = true;
        return r;
    }
    for _ in 0..100_000 {
        let Ok(s) = t.step(&mut st, f64::INFINITY, sc) else {
            r.lost = true;
            return r;
        };
        r.sum += s.dist;
        r.steps.push((s.cell.0, s.dist));
        match s.end {
            StepEnd::Lost(_) => {
                r.lost = true;
                return r;
            }
            StepEnd::RegionBoundary { .. } if st.cell.is_none() => return r,
            StepEnd::Boundary { action: FaceAction::Reflect | FaceAction::Wrap { .. }, .. } => {}
            StepEnd::Boundary { .. } => return r,
            _ => {}
        }
    }
    r.lost = true;
    r
}

/// A start ON the point `o` (no hull entry): init_state at `o`, then step to the boundary. Same result type.
pub fn trace_from(t: &MeshTracker, o: V3, d: V3, sc: &mut Scratch) -> Line {
    trace(t, o, d, sc)
}

/// Consecutive pairs of exactly zero-length steps (the ping-pong signature of `rv_graze.rs`).
pub fn zero_pairs(l: &Line) -> usize {
    l.steps.windows(2).filter(|w| w[0].1 == 0.0 && w[1].1 == 0.0).count()
}

/// Steps of zero length (information: a line through an edge or a vertex may legitimately have some).
pub fn zero_steps(l: &Line) -> usize {
    l.steps.iter().filter(|s| s.1 == 0.0).count()
}

/// The pieces of the line merged by parent: `(parent, length)`; consecutive steps of one parent are one piece; pieces of length at
/// most `res` are removed (their length is added to the preceding piece) and equal neighbours merged again.
pub fn merged(l: &Line, parent: &[u32], res: f64) -> Vec<(u32, f64)> {
    let mut v: Vec<(u32, f64)> = Vec::new();
    for &(c, d) in &l.steps {
        let p = parent[c as usize];
        match v.last_mut() {
            Some(last) if last.0 == p => last.1 += d,
            _ => v.push((p, d)),
        }
    }
    let mut w: Vec<(u32, f64)> = Vec::new();
    for (p, d) in v {
        if d <= res && !w.is_empty() {
            w.last_mut().expect("last").1 += d;
            continue;
        }
        match w.last_mut() {
            Some(last) if last.0 == p => last.1 += d,
            _ => w.push((p, d)),
        }
    }
    w
}

/// Verdict of one line against the reference (the surface of record: the fan triangles of the faces of the uncut mesh).
///
/// The reference sequence of parent cells: the line is cut at its crossings of the fan surface (all faces, `Surf::crossings`);
/// the parent of an interval longer than `PIECE` is the one cell, among the cells of the faces met at its two ends, whose fan
/// winding number at the interval midpoint is 1 (independent of the tracker; a touching hit that does not change the cell is merged
/// away). Both the reference and the tracker pieces are reduced the same way: pieces of length at most `PIECE` are dropped
/// (their length stays between their neighbours as an uncertainty of the boundary), equal neighbours merged.
#[derive(Clone, Debug, Default)]
pub struct Verdict {
    pub lost: bool,
    /// `|sum of chords - (t_out - t_in)| > SUM_TOL`.
    pub sum_off: bool,
    /// `|sum of chords - chord|` (0 for a lost line).
    pub sum_err: f64,
    /// Two consecutive steps of exactly zero length (a line through a vertex or an edge may do it legitimately; see the control).
    pub zero_pairs: bool,
    /// The longest run of consecutive zero-length steps.
    pub max_zero_run: usize,
    /// The reduced sequences have a different number of pieces.
    pub seq_count: bool,
    /// Same number of pieces, a different parent cell somewhere.
    pub seq_parent: bool,
    /// Same parents, a boundary position outside the uncertainty of the reference boundary by more than `pos_tol` (see `judge`).
    pub seq_pos: bool,
    /// The largest such excess over all boundaries (same parents only; 0 otherwise), and whether it exceeds `POS_TOL` = 1e-9.
    pub pos_err: f64,
    pub seq_pos_strict: bool,
    /// The tracker's merged sequence goes A, (piece of at most PIECE), A: a flicker across a surface.
    pub flicker: bool,
    /// The reference could not name the parent of an interval (no or several cells with winding 1): sequence not judged.
    pub ref_unresolved: bool,
    /// The line lies in the fan surface (a triangle plane contains it within 1e-9): the reference is ambiguous by construction.
    pub in_surface: bool,
    /// For a sequence mismatch of cells: the largest distance from the surface of a sample point (1/4, 1/2, 3/4 of every piece of
    /// either sequence longer than `PIECE`) where the tracker's parent differs from the reference parent; 0 if there is none.
    pub mis_depth: f64,
    /// Smallest interval between consecutive reference crossings (and the ends).
    pub min_gap: f64,
    pub detail: String,
}

impl Verdict {
    /// A failure of the kind that does not need the sequence reference.
    pub fn hard(&self) -> bool {
        self.lost || self.sum_off
    }
    pub fn any(&self) -> bool {
        self.lost || self.sum_off || self.seq_count || self.seq_pos || self.seq_parent
    }
}

pub const SUM_TOL: f64 = 1e-9;
pub const POS_TOL: f64 = 1e-9;
/// Pieces at most this long are not judged (both sides).
pub const PIECE: f64 = 1e-6;

/// Reduce a list of `(parent, length)` to `(parent, start, end)`: pieces of length at most `PIECE` dropped, equal neighbours merged.
fn reduce(v: &[(u32, f64)]) -> Vec<(u32, f64, f64)> {
    let mut out: Vec<(u32, f64, f64)> = Vec::new();
    let mut at = 0.0;
    for &(p, len) in v {
        let (s, e) = (at, at + len);
        at = e;
        if len <= PIECE {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.0 == p => last.2 = e,
            _ => out.push((p, s, e)),
        }
    }
    out
}

/// Judge a traced line (steps from parameter `tin` to `tout` of the line `(o, d)`) against the fan surface of the original mesh
/// `m`. `parent` maps the cells of the traced mesh to the cells of `m`.
///
/// `pos_tol` is the tolerance on the position of a boundary between two parents against the reference crossing: `POS_TOL` (1e-9)
/// where the coordinates are of order 1; for the mini BEAVRS mesh the caller passes `max(POS_TOL, 256 (k + 1) eps R)`, the
/// bound of `w613-audit/mini.rs` for the chord sum of a ray of `k` steps (`R` the largest coordinate), written there before any
/// run: the reference crossing (Moller-Trumbore) and the sum of the chords both carry the rounding of coordinates of size `R`.
/// The count at `POS_TOL` is reported next to it (`seq_pos_strict`).
pub fn judge(m: &dyn MeshRead, surf: &Surf, parent: &[u32], line: &Line, o: V3, d: V3, tin: f64, tout: f64, pos_tol: f64) -> Verdict {
    let mut v = Verdict { lost: line.lost, min_gap: f64::INFINITY, ..Verdict::default() };
    v.sum_err = if line.lost { 0.0 } else { (line.sum - (tout - tin)).abs() };
    v.sum_off = !line.lost && v.sum_err > SUM_TOL;
    let mut run = 0usize;
    for s in &line.steps {
        run = if s.1 == 0.0 { run + 1 } else { 0 };
        v.max_zero_run = v.max_zero_run.max(run);
    }
    v.zero_pairs = v.max_zero_run >= 2;
    if line.lost {
        return v;
    }
    let (all, in_surface) = surf.crossings(o, d, false);
    v.in_surface = in_surface;
    // reference points: the entry, the interior crossings, the exit (faces met at each)
    let faces_at = |t: f64| -> Vec<u32> { all.iter().filter(|h| (h.0 - t).abs() <= 1e-9).flat_map(|h| h.1.clone()).collect() };
    let mut pts: Vec<(f64, Vec<u32>)> = vec![(tin, faces_at(tin))];
    for h in &all {
        if h.0 > tin + 1e-9 && h.0 < tout - 1e-9 {
            pts.push(h.clone());
        }
    }
    pts.push((tout, faces_at(tout)));
    let mut rpieces: Vec<(u32, f64)> = Vec::new();
    for w in pts.windows(2) {
        let len = w[1].0 - w[0].0;
        v.min_gap = v.min_gap.min(len);
        if len <= PIECE {
            rpieces.push((u32::MAX, len));
            continue;
        }
        let mid = add(o, d, 0.5 * (w[0].0 + w[1].0));
        let mut cand: Vec<usize> = Vec::new();
        for &f in w[0].1.iter().chain(&w[1].1) {
            let fi = FaceIx::new(f as usize);
            cand.push(m.face_left(fi).get());
            if let Some(r) = m.face_right(fi) {
                cand.push(r.get());
            }
        }
        cand.sort_unstable();
        cand.dedup();
        let inside: Vec<usize> = cand.into_iter().filter(|&c| (winding(m, c, mid) - 1.0).abs() < 1e-6).collect();
        if inside.len() == 1 {
            rpieces.push((inside[0] as u32, len));
        } else {
            v.ref_unresolved = true;
            rpieces.push((u32::MAX - 1, len));
        }
    }
    let trk: Vec<(u32, f64)> = {
        let mut x: Vec<(u32, f64)> = Vec::new();
        for &(c, dd) in &line.steps {
            let p = parent[c as usize];
            match x.last_mut() {
                Some(last) if last.0 == p => last.1 += dd,
                _ => x.push((p, dd)),
            }
        }
        x
    };
    // flicker: A, tiny, A in the tracker's merged sequence
    v.flicker = trk.windows(3).any(|w| w[0].0 == w[2].0 && w[1].1 <= PIECE && w[1].1 > 0.0);
    if v.ref_unresolved {
        return v;
    }
    let (tr, rr) = (reduce(&trk), reduce(&rpieces));
    if tr.len() != rr.len() || tr.iter().zip(&rr).any(|(a, b)| a.0 != b.0) {
        v.seq_count = tr.len() != rr.len();
        v.seq_parent = !v.seq_count;
        v.detail = format!("tracker pieces {tr:?} vs reference {rr:?}");
        // misassigned samples
        let at = |seq: &[(u32, f64, f64)], x: f64| seq.iter().find(|p| x >= p.1 && x <= p.2).map(|p| p.0);
        let rfull: Vec<(u32, f64, f64)> = {
            let mut x = Vec::new();
            let mut a = 0.0;
            for &(p, len) in &rpieces {
                x.push((p, a, a + len));
                a += len;
            }
            x
        };
        let tfull: Vec<(u32, f64, f64)> = {
            let mut x = Vec::new();
            let mut a = 0.0;
            for &(p, len) in &trk {
                x.push((p, a, a + len));
                a += len;
            }
            x
        };
        for (src, _) in [(&rfull, 0), (&tfull, 1)] {
            for &(_, s, e) in src.iter().filter(|p| p.2 - p.1 > PIECE) {
                for fr in [0.25, 0.5, 0.75] {
                    let x = s + fr * (e - s);
                    if let (Some(pr), Some(pt)) = (at(&rfull, x), at(&tfull, x)) {
                        if pr != pt && pr < u32::MAX - 1 {
                            let p = add(o, d, tin + x);
                            v.mis_depth = v.mis_depth.max(dist_to_cell_surface(m, pr as usize, p));
                        }
                    }
                }
            }
        }
        return v;
    }
    for k in 0..tr.len().saturating_sub(1) {
        // the boundary k lies in [end_k, start_k+1] on each side
        let (tl, th) = (tr[k].2, tr[k + 1].1);
        let (rl, rh) = (rr[k].2, rr[k + 1].1);
        let ex = tl.max(rl) - th.min(rh);
        v.pos_err = v.pos_err.max(ex);
        if ex > POS_TOL {
            v.seq_pos_strict = true;
        }
        if ex > pos_tol {
            v.seq_pos = true;
            v.detail = format!("boundary {k}: tracker [{tl}, {th}] vs reference [{rl}, {rh}]");
        }
    }
    v
}

// ------------------------------------------------------------------------------------------------------------------
// Cases and the report (shared by the slanted block and the mini BEAVRS mesh).

#[derive(Clone, Debug)]
pub struct Case {
    pub kind: String,
    pub o: V3,
    pub d: V3,
    /// A start ON the point `o` (no hull entry) instead of a full line from the hull.
    pub start: bool,
    /// A given `(t_in, t_out)` (the stretch to trace), or `None`: the caller's `interval` decides.
    pub span: Option<(f64, f64)>,
}

/// Apex (vertex mean), mean-plane unit normal and the loop of face `f`.
pub fn frame(m: &dyn MeshRead, f: FaceIx) -> (V3, V3, Vec<V3>) {
    let l = loop_pts(m, f);
    let n = l.len() as f64;
    let ap = l.iter().fold([0.0; 3], |a, p| [a[0] + p[0] / n, a[1] + p[1] / n, a[2] + p[2] / n]);
    let mut ar = [0.0; 3];
    for i in 0..l.len() {
        let c = cross(sub(l[i], ap), sub(l[(i + 1) % l.len()], ap));
        ar = [ar[0] + 0.5 * c[0], ar[1] + 0.5 * c[1], ar[2] + 0.5 * c[2]];
    }
    (ap, unit(ar), l)
}

#[derive(Default, Clone)]
pub struct Tally {
    pub n: usize,
    pub lost: usize,
    pub sum_off: usize,
    pub zero_pairs: usize,
    pub flicker: usize,
    pub unresolved: usize,
    pub max_zero_run: usize,
    /// Largest chord-sum error over the lines judged `sum_off`, and over all lines.
    pub max_sum_off_err: f64,
    pub max_sum_err: f64,
    pub seq_count: usize,
    pub seq_pos: usize,
    pub seq_pos_strict: usize,
    pub max_pos_err: f64,
    /// Sequence mismatches (count or parent) whose misassigned samples all lie within `DEEP` of the surface / farther.
    pub seq_shallow: usize,
    pub seq_deep: usize,
    /// Hard failures (lost or sum off) within `NEAR` of an edge of the traced mesh / farther.
    pub hard_near: usize,
    pub hard_far: usize,
    /// Decade histograms (buckets <1e-9, <1e-8, ..., <1e-3, >=1e-3): distance to the nearest edge of the traced mesh of the hard
    /// failures, and the depth of the sequence mismatches (0 when no sample was misassigned).
    pub edge_hist: [usize; 8],
    pub depth_hist: [usize; 8],
    pub max_hard_edge: f64,
    pub max_depth: f64,
    pub ex_far: Vec<String>,
    pub seq_parent: usize,
    pub in_surface: usize,
    /// Failures (any criterion) on lines that do NOT lie in the surface (the reference is unambiguous).
    pub fail_clear: usize,
    /// Failures on lines that lie in the surface (reference ambiguous by construction).
    pub fail_ambiguous: usize,
    /// Failures of the hard kind: lost, sum off, repeated zero steps (these do not depend on the sequence reference).
    pub fail_hard: usize,
    /// Cases for which the reference gave no stretch to trace (odd or no boundary crossings): not traced, counted.
    pub skipped: usize,
    pub first_hard: Option<String>,
    /// Anatomy of the lost lines: decade of the distance of the LAST crossing to the nearest edge of the traced mesh
    /// (<1e-9, <1e-8, ..., <1e-3, >=1e-3 or farther than `EDGE_CAP`), the causes, and up to two examples.
    pub lost_hist: [usize; 8],
    pub lost_causes: std::collections::BTreeMap<String, usize>,
    pub lost_ex: Vec<String>,
    /// The line with the largest chord-sum error among the lines judged `sum_off`.
    pub worst_sum: Option<(f64, String)>,
    pub first_seq: Option<String>,
    /// Up to two examples of failures on unambiguous lines (not lying in the surface).
    pub ex: Vec<String>,
}

/// Depth below which a sequence mismatch is called shallow (the line stays within it of the surface where the cells differ), and
/// the distance to an edge below which a failure is called near an edge. Both are NAMES for the split of the counts, not criteria.
const DEEP: f64 = 1e-6;
const NEAR: f64 = 1e-6;

fn bucket(x: f64) -> usize {
    (0..7).find(|&i| x < 10f64.powi(-9 + i as i32)).unwrap_or(7)
}

pub fn tally(t: &mut Tally, v: &Verdict, edge: f64, what: &str, lost_info: Option<&(String, f64)>) {
    if let Some((cause, last)) = lost_info {
        t.lost_hist[bucket(*last)] += 1;
        *t.lost_causes.entry(cause.clone()).or_default() += 1;
        if t.lost_ex.len() < 2 {
            t.lost_ex.push(format!("{what}: cause {cause}, last crossing {last:.2e} from an edge"));
        }
    }
    if v.sum_off && t.worst_sum.as_ref().is_none_or(|w| v.sum_err > w.0) {
        t.worst_sum = Some((v.sum_err, format!("{what}: sum error {:.3e} {}", v.sum_err, v.detail)));
    }
    if v.seq_count || v.seq_parent {
        t.depth_hist[bucket(v.mis_depth)] += 1;
        t.max_depth = t.max_depth.max(v.mis_depth);
        if v.mis_depth > DEEP {
            t.seq_deep += 1;
        } else {
            t.seq_shallow += 1;
        }
    }
    if v.hard() {
        t.edge_hist[bucket(edge)] += 1;
        t.max_hard_edge = t.max_hard_edge.max(edge);
        if edge <= NEAR {
            t.hard_near += 1;
        } else {
            t.hard_far += 1;
            if t.ex_far.len() < 2 {
                t.ex_far.push(format!("{what}: edge distance {edge:.2e} lost {} sum_off {} {}", v.lost, v.sum_off, v.detail));
            }
        }
    }
    t.n += 1;
    t.lost += usize::from(v.lost);
    t.sum_off += usize::from(v.sum_off);
    t.zero_pairs += usize::from(v.zero_pairs);
    t.flicker += usize::from(v.flicker);
    t.unresolved += usize::from(v.ref_unresolved);
    t.max_zero_run = t.max_zero_run.max(v.max_zero_run);
    t.max_sum_err = t.max_sum_err.max(v.sum_err);
    if v.sum_off {
        t.max_sum_off_err = t.max_sum_off_err.max(v.sum_err);
    }
    t.seq_count += usize::from(v.seq_count);
    t.seq_pos += usize::from(v.seq_pos);
    t.seq_pos_strict += usize::from(v.seq_pos_strict);
    t.max_pos_err = t.max_pos_err.max(v.pos_err);
    t.seq_parent += usize::from(v.seq_parent);
    t.in_surface += usize::from(v.in_surface);
    let hard = v.hard();
    if hard {
        t.fail_hard += 1;
        t.first_hard.get_or_insert_with(|| format!("{what}: lost {} sum_off {} zero_run {} {}", v.lost, v.sum_off, v.max_zero_run, v.detail));
    }
    if v.any() {
        if v.in_surface {
            t.fail_ambiguous += 1;
        } else {
            t.fail_clear += 1;
        }
        if !v.in_surface && t.ex.len() < 2 {
            t.ex.push(format!("{what}: lost {} sum_off {} zero_pairs {} min_gap {:.2e} {}", v.lost, v.sum_off, v.zero_pairs, v.min_gap, v.detail));
        }
        if !hard {
            t.first_seq.get_or_insert_with(|| format!("{what}: min_gap {:.2e} {}", v.min_gap, v.detail));
        }
    }
}

pub fn row(delta: &str, mode: &str, kind: &str, t: &Tally) {
    println!(
        "W615|lines|{delta}|{mode}|{kind}|n {}|lost {}|sum_off {}|zero_pairs {}|max_zero_run {}|max_sum_err {:.2e}|flicker {}|ref_unresolved {}|seq_count {}|seq_pos {}|seq_pos_at_1e-9 {}|max_pos_err {:.2e}|seq_parent {}|seq_shallow {}|seq_deep {}|in_surface {}|fail_hard {}|hard_near_edge {}|hard_far {}|fail_clear {}|fail_ambiguous {}|skipped {}|hard_edge_hist {:?}|max_hard_edge {:.1e}|depth_hist {:?}|max_depth {:.1e}",
        t.n, t.lost, t.sum_off, t.zero_pairs, t.max_zero_run, t.max_sum_err, t.flicker, t.unresolved, t.seq_count, t.seq_pos, t.seq_pos_strict, t.max_pos_err, t.seq_parent, t.seq_shallow, t.seq_deep, t.in_surface, t.fail_hard, t.hard_near, t.hard_far, t.fail_clear, t.fail_ambiguous, t.skipped, t.edge_hist, t.max_hard_edge, t.depth_hist, t.max_depth
    );
    if kind != "ALL" {
        for e in &t.ex {
            println!("W615|example|{delta}|{mode}|{kind}|{e}");
        }
    }
    if t.lost > 0 {
        println!("W615|lost anatomy|{delta}|{mode}|{kind}|last crossing to the nearest edge by decade (<1e-9 ... <1e-3, >=1e-3) {:?}|causes {:?}", t.lost_hist, t.lost_causes);
        for e in &t.lost_ex {
            println!("W615|lost example|{delta}|{mode}|{kind}|{e}");
        }
    }
    if let Some((_, w)) = &t.worst_sum {
        println!("W615|worst sum|{delta}|{mode}|{kind}|{w}");
    }
    for e in &t.ex_far {
        println!("W615|hard far from every edge|{delta}|{mode}|{kind}|{e}");
    }
    if kind == "ALL" {
        if let Some(s) = &t.first_hard {
            println!("W615|first hard|{delta}|{mode}|{s}");
        }
        if let Some(s) = &t.first_seq {
            println!("W615|first sequence|{delta}|{mode}|{s}");
        }
    }
}

/// Everything `run_cases` needs: the original mesh (the reference), the traced mesh, its tracker and the parent map.
pub struct Setup<'a> {
    pub m: &'a dyn MeshRead,
    pub tmesh: &'a dyn MeshRead,
    pub t: &'a MeshTracker,
    pub parent: &'a [u32],
    pub surf: &'a Surf,
    /// `Some(R)`: the position tolerance of a line is `max(POS_TOL, 256 (steps + 1) eps R)` (see `judge`); `None`: `POS_TOL`.
    pub pos_scale: Option<f64>,
    /// Floor of the position tolerance (0 for none): the tracker calls a face planar up to `planarity_tol * diam`, the reference
    /// fans it, so a boundary on such a face differs by up to that much (the mini run passes `1e-9 * bbox diagonal`).
    pub pos_floor: f64,
    /// Edge index of the traced mesh.
    pub edges: &'a EdgeIdx,
}

/// Replay a lost line: the cause the tracker gives and the position of the last face crossing (the start if there was none).
pub fn lost_replay(t: &MeshTracker, p0: V3, d: V3, sc: &mut Scratch) -> (String, V3) {
    let Ok(mut st) = t.init_state(Point3::new(p0[0], p0[1], p0[2]), Vector3::new(d[0], d[1], d[2]), None, sc) else {
        return ("init_state failed".into(), p0);
    };
    let mut last = p0;
    for _ in 0..100_000 {
        let Ok(r) = t.step(&mut st, f64::INFINITY, sc) else { return ("step error".into(), last) };
        match r.end {
            StepEnd::Lost(i) => return (format!("{:?}", i.cause), last),
            StepEnd::CellFace { .. } => last = [st.pos.x, st.pos.y, st.pos.z],
            _ => {}
        }
    }
    ("step cap (100,000 steps)".into(), last)
}

/// Trace and judge every case (in parallel, results tallied in list order). `interval(case)` gives `(t_in, t_out)` of the line
/// `(o, d)`: the stretch inside the model the tracker is started on (for a start on a point, `t_in` is 0).
pub fn run_cases(
    name: &str,
    label: &str,
    s: &Setup,
    list: Vec<(String, Case)>,
    interval: &(dyn Fn(&Case) -> Option<(f64, f64)> + Sync),
) -> Tally {
    use rayon::prelude::*;
    type Res = (String, Option<(Verdict, f64, String, Option<(String, f64)>)>);
    let res: Vec<Res> = list
        .par_iter()
        .map_init(Scratch::new, |sc, (fl, c)| -> Res {
            let Some((tin, tout)) = c.span.or_else(|| interval(c)) else { return (c.kind.clone(), None) };
            let p0 = add(c.o, c.d, tin);
            let line = trace(s.t, p0, c.d, sc);
            let pos_tol = s.pos_scale.map_or(POS_TOL, |r| POS_TOL.max(256.0 * (line.steps.len() as f64 + 1.0) * f64::EPSILON * r)).max(s.pos_floor);
            let v = judge(s.m, s.surf, s.parent, &line, c.o, c.d, tin, tout, pos_tol);
            let edge = if v.any() { s.edges.min_dist(s.tmesh, p0, add(c.o, c.d, tout)) } else { f64::INFINITY };
            let what = if v.any() || v.zero_pairs { format!("{label} {name} {fl} {} o {:?} d {:?}", c.kind, c.o, c.d) } else { String::new() };
            let lost_info = if line.lost {
                let (cause, last) = lost_replay(s.t, p0, c.d, sc);
                Some((cause, s.edges.min_dist(s.tmesh, last, last)))
            } else {
                None
            };
            (c.kind.clone(), Some((v, edge, what, lost_info)))
        })
        .collect();
    let mut by_kind: std::collections::BTreeMap<String, Tally> = std::collections::BTreeMap::new();
    let mut total = Tally::default();
    for (kind, r) in res {
        match r {
            Some((v, edge, what, li)) => {
                tally(by_kind.entry(kind).or_default(), &v, edge, &what, li.as_ref());
                tally(&mut total, &v, edge, &what, li.as_ref());
            }
            None => {
                by_kind.entry(kind).or_default().skipped += 1;
                total.skipped += 1;
            }
        }
    }
    for (k, t) in &by_kind {
        row(label, name, k, t);
    }
    row(label, name, "ALL", &total);
    total
}

// ---- the g family (added after the review): lines through the NEW vertex g, the centre of a cut cell, and along the new edges ----

/// A uniformly random unit vector (SplitMix64::unit is uniform in [-1, 1)).
pub fn rdir(r: &mut sm_testkit::surf3::SplitMix64) -> V3 {
    let z = r.unit();
    let ph = (r.unit() + 1.0) * std::f64::consts::PI;
    let s = (1.0 - z * z).max(0.0).sqrt();
    [s * ph.cos(), s * ph.sin(), z]
}

/// A random unit vector perpendicular to `d`.
pub fn perp(d: V3, r: &mut sm_testkit::surf3::SplitMix64) -> V3 {
    unit(cross(d, rdir(r)))
}

fn push_both(out: &mut Vec<(String, Case)>, fl: &str, kind: &str, o: V3, d: V3, both: bool) {
    let dirs: Vec<V3> = if both { vec![d, [-d[0], -d[1], -d[2]]] } else { vec![d] };
    for dd in dirs {
        out.push((fl.to_owned(), Case { kind: format!("{kind} line"), o, d: dd, start: false, span: None }));
        out.push((fl.to_owned(), Case { kind: format!("{kind} start"), o, d: dd, start: true, span: None }));
    }
}

/// The lines through the centre `g` of the cut cells `pcs` (original cell ids; `parent` maps the pieces of `cm` to them):
/// from `g` toward every vertex of its pieces, the midpoint of every edge of its pieces, the centroid of every face of its
/// pieces and 48 random directions (both signs); from `g` offset 1e-9 and 1e-6 in a random perpendicular direction toward each
/// piece vertex (both signs); and from each piece vertex toward `g` (ONE direction, into the cell: a start on a vertex going
/// away from `g` can leave the model, which is not a tracker question). The lines depend on the cut mesh only, not on a result.
pub fn g_cases(m: &dyn MeshRead, cm: &dyn MeshRead, parent: &[u32], pcs: &[usize], r: &mut sm_testkit::surf3::SplitMix64) -> Vec<(String, Case)> {
    let want: std::collections::BTreeSet<usize> = pcs.iter().copied().collect();
    let mut kids: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for (c, &p) in parent.iter().enumerate() {
        if want.contains(&(p as usize)) {
            kids.entry(p as usize).or_default().push(c);
        }
    }
    let mut out = Vec::new();
    for &pc in pcs {
        let Some(kid) = kids.get(&pc) else { continue };
        if kid.len() < 2 {
            continue; // not cut
        }
        let g = cell_volume_centroid(m, CellIx::new(pc)).1;
        let g = [g.x, g.y, g.z];
        let mut verts: std::collections::BTreeSet<usize> = Default::default();
        let mut edges: std::collections::BTreeSet<(usize, usize)> = Default::default();
        let mut fcent: Vec<V3> = Vec::new();
        for &c in kid {
            for sf in cm.cell_faces(CellIx::new(c)) {
                let l: Vec<usize> = cm.face_vertices(sf.face()).iter().map(|v| v.get()).collect();
                let p: Vec<V3> = l.iter().map(|&v| pt(cm, v)).collect();
                fcent.push(p.iter().fold([0.0; 3], |a, q| add(a, *q, 1.0 / p.len() as f64)));
                for i in 0..l.len() {
                    verts.insert(l[i]);
                    let (a, b) = (l[i], l[(i + 1) % l.len()]);
                    edges.insert((a.min(b), a.max(b)));
                }
            }
        }
        let fl = format!("parent {pc}");
        for &v in &verts {
            let p = pt(cm, v);
            if dot(sub(p, g), sub(p, g)) < 1e-20 {
                continue;
            }
            let d = unit(sub(p, g));
            push_both(&mut out, &fl, "g toward piece vertex", g, d, true);
            for off in [1e-9, 1e-6] {
                push_both(&mut out, &fl, &format!("g+{off:e} toward piece vertex"), add(g, perp(d, r), off), d, true);
            }
            push_both(&mut out, &fl, "piece vertex toward g", p, [-d[0], -d[1], -d[2]], false);
        }
        for &(a, b) in &edges {
            let (pa, pb) = (pt(cm, a), pt(cm, b));
            let mid = add(pa, sub(pb, pa), 0.5);
            if dot(sub(mid, g), sub(mid, g)) < 1e-20 {
                continue;
            }
            push_both(&mut out, &fl, "g toward edge midpoint", g, unit(sub(mid, g)), true);
        }
        for c in &fcent {
            push_both(&mut out, &fl, "g toward face centroid", g, unit(sub(*c, g)), true);
        }
        for _ in 0..48 {
            push_both(&mut out, &fl, "g random dir", g, rdir(r), true);
        }
    }
    out
}

/// Extra lines through the apex of the fanned faces `faces` (interior): along each spoke with a RANDOM perpendicular tilt of 1e-10
/// and 1e-7 (four each), toward the centre `g` of each of its two cells, and 16 random directions.
pub fn apex_cases(m: &dyn MeshRead, faces: &[usize], r: &mut sm_testkit::surf3::SplitMix64) -> Vec<(String, Case)> {
    let mut out = Vec::new();
    for &f in faces {
        let f = FaceIx::new(f);
        let a = face_apex(m, f);
        let ap = [a.x, a.y, a.z];
        let fl = format!("face {}", f.get());
        for v in m.face_vertices(f) {
            let sp = unit(sub(pt(m, v.get()), ap));
            for tilt in [1e-10, 1e-7] {
                for _ in 0..4 {
                    push_both(&mut out, &fl, &format!("apex spoke random tilt {tilt:e}"), ap, unit(add(sp, perp(sp, r), tilt)), true);
                }
            }
        }
        for c in [Some(m.face_left(f).get()), m.face_right(f).map(|x| x.get())].into_iter().flatten() {
            let g = cell_volume_centroid(m, CellIx::new(c)).1;
            push_both(&mut out, &fl, "apex toward g", ap, unit(sub([g.x, g.y, g.z], ap)), true);
        }
        for _ in 0..16 {
            push_both(&mut out, &fl, "apex random dir", ap, rdir(r), true);
        }
    }
    out
}
