//! Splitting of dual faces that are not star-shaped about their vertex mean.
//!
//! `validate_geometry` fans every face about the mean of its loop, so a non-convex planar face
//! whose mean lies outside its kernel fails the side-tetrahedron rule of both cells that share
//! it. That is what the wall faces of a circumcentric dual look like at a reflex edge: the
//! bisector face between two reflex-edge nodes is an L-shaped polygon. The wedge repair of
//! [`crate::concave`] rebuilds cells from centroid kites and cannot serve a circumcentric dual,
//! so the failure path (see `dual.rs`) cuts such a face along internal diagonals into pieces that
//! each pass the rule. No point is added, every piece keeps the face's classification and its
//! pair of cells, so both cells still close and the volume is unchanged.

use crate::geom::{self, V3};
use crate::polydata::PolyData;
use sm_mesh_api::{FaceIx, SignedFace};

/// A fan triangle of a piece must exceed this fraction of the piece's area.
const MARGIN: f64 = 1e-9;

fn mean_of(d: &PolyData, l: &[u32]) -> V3 {
    let ps: Vec<V3> = l.iter().map(|&p| d.pts[p as usize]).collect();
    geom::mean(&ps)
}

/// Every fan triangle about the loop mean has the loop's orientation (the validator's rule).
fn star_ok(d: &PolyData, l: &[u32]) -> bool {
    let n = l.len();
    if n <= 3 {
        return true;
    }
    let ap = mean_of(d, l);
    let tri = |i: usize| geom::cross(geom::sub(d.pts[l[i] as usize], ap), geom::sub(d.pts[l[(i + 1) % n] as usize], ap));
    let mut total = [0.0; 3];
    for i in 0..n {
        let c = tri(i);
        total = [total[0] + c[0], total[1] + c[1], total[2] + c[2]];
    }
    let len = geom::norm(total);
    if len == 0.0 {
        return false;
    }
    (0..n).all(|i| geom::dot(tri(i), total) > MARGIN * len * len)
}

/// 2-D coordinates of `p` in the plane of normal `nrm` (drop the dominant axis, keep winding).
fn proj(nrm: V3, p: V3) -> [f64; 2] {
    let a = [nrm[0].abs(), nrm[1].abs(), nrm[2].abs()];
    if a[2] >= a[0] && a[2] >= a[1] {
        if nrm[2] > 0.0 { [p[0], p[1]] } else { [p[1], p[0]] }
    } else if a[0] >= a[1] {
        if nrm[0] > 0.0 { [p[1], p[2]] } else { [p[2], p[1]] }
    } else if nrm[1] > 0.0 {
        [p[2], p[0]]
    } else {
        [p[0], p[2]]
    }
}

fn orient(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// The open segment `p q` is inside the counter-clockwise polygon `poly` and touches no vertex
/// or edge other than at its ends (`i`, `j` are the loop positions of `p` and `q`).
fn diagonal_inside(poly: &[[f64; 2]], i: usize, j: usize) -> bool {
    let n = poly.len();
    let (p, q) = (poly[i], poly[j]);
    let scale = poly.iter().fold(0.0f64, |m, v| m.max(v[0].abs()).max(v[1].abs())).max(1e-300);
    let eps = 1e-12 * scale * scale;
    for k in 0..n {
        let (a, b) = (poly[k], poly[(k + 1) % n]);
        let on_end = k == i || k == j || (k + 1) % n == i || (k + 1) % n == j;
        if !on_end {
            let (o1, o2, o3, o4) = (orient(p, q, a), orient(p, q, b), orient(a, b, p), orient(a, b, q));
            if o1 * o2 <= eps && o3 * o4 <= eps {
                return false;
            }
        }
        // another vertex lying on the open diagonal blocks it
        if k != i && k != j && orient(p, q, a).abs() <= eps {
            let t = ((a[0] - p[0]) * (q[0] - p[0]) + (a[1] - p[1]) * (q[1] - p[1])) / ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2));
            if t > 0.0 && t < 1.0 {
                return false;
            }
        }
    }
    // the midpoint is inside: even-odd ray cast to +x
    let m = [(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5];
    let mut inside = false;
    for k in 0..n {
        let (a, b) = (poly[k], poly[(k + 1) % n]);
        if (a[1] > m[1]) != (b[1] > m[1]) && m[0] < a[0] + (m[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) {
            inside = !inside;
        }
    }
    inside
}

/// Pieces of `l` (outward winding kept) that each pass [`star_ok`]. A loop that cannot be cut
/// (no internal diagonal, degenerate) is returned whole.
fn pieces(d: &PolyData, l: &[u32], out: &mut Vec<Vec<u32>>) {
    if star_ok(d, l) {
        out.push(l.to_vec());
        return;
    }
    let n = l.len();
    let ap = mean_of(d, l);
    let mut nrm = [0.0; 3];
    for i in 0..n {
        let c = geom::cross(geom::sub(d.pts[l[i] as usize], ap), geom::sub(d.pts[l[(i + 1) % n] as usize], ap));
        nrm = [nrm[0] + c[0], nrm[1] + c[1], nrm[2] + c[2]];
    }
    let poly: Vec<[f64; 2]> = l.iter().map(|&p| proj(nrm, d.pts[p as usize])).collect();
    // choose the diagonal with the fewest failing halves, then the most balanced, then lowest
    let mut best: Option<((usize, usize, usize), usize, usize)> = None;
    for i in 0..n {
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if !diagonal_inside(&poly, i, j) {
                continue;
            }
            let a: Vec<u32> = l[i..=j].to_vec();
            let b: Vec<u32> = l[j..].iter().chain(l[..=i].iter()).copied().collect();
            let failing = usize::from(!star_ok(d, &a)) + usize::from(!star_ok(d, &b));
            let skew = a.len().abs_diff(b.len());
            let key = (failing, skew, 0);
            if best.is_none_or(|(k, _, _)| key < k) {
                best = Some((key, i, j));
            }
        }
    }
    let Some((_, i, j)) = best else {
        out.push(l.to_vec());
        return;
    };
    let a: Vec<u32> = l[i..=j].to_vec();
    let b: Vec<u32> = l[j..].iter().chain(l[..=i].iter()).copied().collect();
    pieces(d, &a, out);
    pieces(d, &b, out);
}

/// Split every alive face that is not star-shaped about its vertex mean into pieces. Returns
/// the number of faces split. Cells are unchanged except that each lists the pieces of a split
/// face (same side) where it listed the face.
pub(crate) fn split_non_star_faces(d: &mut PolyData) -> usize {
    let nf = d.n_faces();
    let cuts: Vec<Option<Vec<Vec<u32>>>> = (0..nf)
        .map(|f| {
            let l = d.face_loop(f);
            if !d.f_alive[f] || star_ok(d, l) {
                return None;
            }
            let mut out = Vec::new();
            pieces(d, l, &mut out);
            (out.len() > 1).then_some(out)
        })
        .collect();
    let split = cuts.iter().filter(|c| c.is_some()).count();
    if split == 0 {
        return 0;
    }
    // new face numbering: the pieces of a face are consecutive
    let (mut f_off, mut f_pts) = (vec![0u32], Vec::new());
    let (mut f_cls, mut f_cells, mut f_alive) = (Vec::new(), Vec::new(), Vec::new());
    let mut first = Vec::with_capacity(nf + 1);
    for (f, cut) in cuts.iter().enumerate() {
        first.push(f_cls.len() as u32);
        let one;
        let parts: &[Vec<u32>] = match cut {
            Some(p) => p,
            None => {
                one = [d.face_loop(f).to_vec()];
                &one
            }
        };
        for p in parts {
            f_pts.extend_from_slice(p);
            f_off.push(f_pts.len() as u32);
            f_cls.push(d.f_cls[f]);
            f_cells.push(d.f_cells[f]);
            f_alive.push(d.f_alive[f]);
        }
    }
    first.push(f_cls.len() as u32);
    let (mut c_off, mut c_faces) = (vec![0u32], Vec::new());
    for c in 0..d.n_cells() {
        for sf in d.cell_faces(c) {
            let f = sf.face().get();
            for g in first[f]..first[f + 1] {
                c_faces.push(SignedFace::new(FaceIx::new(g as usize), sf.side()));
            }
        }
        c_off.push(c_faces.len() as u32);
    }
    d.f_off = f_off;
    d.f_pts = f_pts;
    d.f_cls = f_cls;
    d.f_cells = f_cells;
    d.f_alive = f_alive;
    d.c_off = c_off;
    d.c_faces = c_faces;
    split
}
