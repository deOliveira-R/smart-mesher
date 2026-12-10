//! Failure-path repairs of circumcentric dual faces (W5 OR-am), in the order `dual.rs` runs them,
//! each only when the first build has a failing cell:
//!
//! 1. [`weld_near_points`]: merge face-loop neighbours that differ in the last bits (the one
//!    place the dual uses a tolerance; the default path keeps its exact welding);
//! 2. [`remove_spike_points`]: drop wall-midpoint points that make a zero-width spike (the wall
//!    cap and bisector faces at an edge whose boundary triangle is obtuse opposite it);
//! 3. [`split_non_star_faces`]: cut faces that are not star-shaped about their vertex mean.
//!
//! The third pass is described here.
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

/// Distance, relative to the bounding box diagonal of the dual points, below which two points
/// that are neighbours in a face loop count as one.
const WELD_REL: f64 = 1e-12;

/// Merge the neighbouring loop points of any alive face that lie within `WELD_REL` of each
/// other (the point on the lower-dimensional model entity is kept, then the lower point
/// number; it keeps its coordinates). The exact welding of
/// `circum.rs` leaves two circumcentres apart that differ in the last bits (a near-cospherical
/// wall configuration), so a face between them is a sliver of zero area that no fan about its
/// mean can cover. After the merge, consecutive repeats are dropped and a loop that keeps fewer
/// than three points is removed from its cells (it had no area). Returns the number of points
/// merged away.
pub(crate) fn weld_near_points(d: &mut PolyData) -> usize {
    let np = d.pts.len();
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for f in (0..d.n_faces()).filter(|&f| d.f_alive[f]) {
        for &p in d.face_loop(f) {
            for k in 0..3 {
                lo[k] = lo[k].min(d.pts[p as usize][k]);
                hi[k] = hi[k].max(d.pts[p as usize][k]);
            }
        }
    }
    let tol = WELD_REL * geom::norm(geom::sub(hi, lo));
    if !tol.is_finite() || tol <= 0.0 {
        return 0;
    }
    let mut root: Vec<u32> = (0..np as u32).collect();
    fn find(root: &mut [u32], mut x: u32) -> u32 {
        while root[x as usize] != x {
            root[x as usize] = root[root[x as usize] as usize];
            x = root[x as usize];
        }
        x
    }
    let mut merged = 0;
    for f in (0..d.n_faces()).filter(|&f| d.f_alive[f]) {
        let l = d.face_loop(f);
        for i in 0..l.len() {
            let (p, q) = (l[i], l[(i + 1) % l.len()]);
            if geom::norm(geom::sub(d.pts[p as usize], d.pts[q as usize])) <= tol {
                let (rp, rq) = (find(&mut root, p), find(&mut root, q));
                if rp != rq {
                    // the point on the lower-dimensional model entity stays (a wall point
                    // beats a volume point), then the lower number
                    let key = |x: u32| (d.pcls[x as usize].dim().unwrap_or(9), x);
                    let (keep, gone) = if key(rp) <= key(rq) { (rp, rq) } else { (rq, rp) };
                    root[gone as usize] = keep;
                    merged += 1;
                }
            }
        }
    }
    if merged == 0 {
        return 0;
    }
    let (mut f_off, mut f_pts) = (vec![0u32], Vec::with_capacity(d.f_pts.len()));
    let mut dropped = Vec::with_capacity(d.n_faces());
    for f in 0..d.n_faces() {
        let start = f_pts.len();
        let mut gone = false;
        if d.f_alive[f] {
            for &p in d.face_loop(f) {
                let r = find(&mut root, p);
                if f_pts.len() == start || f_pts[f_pts.len() - 1] != r {
                    f_pts.push(r);
                }
            }
            while f_pts.len() - start > 1 && f_pts[start] == f_pts[f_pts.len() - 1] {
                f_pts.pop();
            }
            if f_pts.len() - start < 3 {
                f_pts.truncate(start);
                gone = true;
            }
        } else {
            f_pts.extend_from_slice(d.face_loop(f));
        }
        f_off.push(f_pts.len() as u32);
        dropped.push(gone);
    }
    if dropped.iter().any(|&x| x) {
        let (mut c_off, mut c_faces) = (vec![0u32], Vec::with_capacity(d.c_faces.len()));
        for c in 0..d.n_cells() {
            c_faces.extend(d.cell_faces(c).iter().filter(|sf| !dropped[sf.face().get()]).copied());
            c_off.push(c_faces.len() as u32);
        }
        d.c_off = c_off;
        d.c_faces = c_faces;
        for (f, &x) in dropped.iter().enumerate() {
            if x {
                d.f_alive[f] = false;
            }
        }
    }
    d.f_off = f_off;
    d.f_pts = f_pts;
    merged
}

/// Sine of the largest angle at which a doubling-back vertex still counts as collinear.
const SPIKE_SIN: f64 = 1e-9;

/// A loop vertex `p` between `u` and `w` that doubles back along the segment `u p`: `u p w`
/// is collinear (to `SPIKE_SIN`) and the two segments point opposite ways.
fn is_spike(u: V3, p: V3, w: V3) -> bool {
    let (e1, e2) = (geom::sub(p, u), geom::sub(w, p));
    let (n1, n2) = (geom::dot(e1, e1), geom::dot(e2, e2));
    let c = geom::cross(e1, e2);
    geom::dot(e1, e2) < 0.0 && geom::dot(c, c) <= SPIKE_SIN * SPIKE_SIN * n1 * n2
}

/// Remove the points that are a doubling-back spike in every loop that contains them. At a wall
/// edge whose two boundary triangles have circumcentres on the same side of the edge midpoint
/// (an obtuse triangle opposite the edge), the open path `c_in .. c_out, midpoint` of the
/// circumcentric dual runs out to the midpoint and back over itself, so the bisector face and
/// both wall caps carry a zero-width spike that breaks their fan about the vertex mean. The
/// spike encloses no area: dropping the point from all loops that hold it keeps every edge
/// matched and the volumes unchanged. A point that is not a spike in all its loops, a loop that
/// would drop below three points, and neighbouring spikes are left alone. Returns the number of
/// points removed.
pub(crate) fn remove_spike_points(d: &mut PolyData) -> usize {
    let np = d.pts.len();
    let (mut spikes, mut total) = (vec![0u32; np], vec![0u32; np]);
    let mut short = vec![false; np];
    for f in (0..d.n_faces()).filter(|&f| d.f_alive[f]) {
        let l = d.face_loop(f);
        let n = l.len();
        for i in 0..n {
            let p = l[i] as usize;
            total[p] += 1;
            short[p] |= n <= 3;
            spikes[p] += u32::from(n > 3 && is_spike(d.pts[l[(i + n - 1) % n] as usize], d.pts[p], d.pts[l[(i + 1) % n] as usize]));
        }
    }
    // only points on the model boundary (wall midpoints), never a volume point
    let on_wall = |p: usize| d.pcls[p].dim().is_some_and(|k| k <= 2);
    let mut kill: Vec<bool> = (0..np).map(|p| total[p] > 0 && spikes[p] == total[p] && !short[p] && on_wall(p)).collect();
    // two adjacent spikes change each other's neighbours, and a loop must keep three points:
    // keep every candidate of such a loop (a kept point can only leave more loops to check)
    loop {
        let mut changed = false;
        for f in (0..d.n_faces()).filter(|&f| d.f_alive[f]) {
            let l = d.face_loop(f);
            let n = l.len();
            let adjacent = (0..n).any(|i| kill[l[i] as usize] && kill[l[(i + 1) % n] as usize]);
            let too_few = n - l.iter().filter(|&&p| kill[p as usize]).count() < 3;
            if adjacent || too_few {
                for &p in l {
                    changed |= kill[p as usize];
                    kill[p as usize] = false;
                }
            }
        }
        if !changed {
            break;
        }
    }
    let removed = kill.iter().filter(|&&k| k).count();
    if removed > 0 {
        let (mut f_off, mut f_pts) = (vec![0u32], Vec::with_capacity(d.f_pts.len()));
        for f in 0..d.n_faces() {
            f_pts.extend(d.face_loop(f).iter().copied().filter(|&p| !kill[p as usize]));
            f_off.push(f_pts.len() as u32);
        }
        d.f_off = f_off;
        d.f_pts = f_pts;
    }
    removed
}
