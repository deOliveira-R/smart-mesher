//! Protection of the input triangles from interior points (W5-TR-CONFORM-C, opt-in).
//!
//! An interior point *encroaches* an input triangle when it lies strictly inside the triangle's
//! diametral ball (the ball centred at its circumcentre through its corners: the Gabriel test of
//! `sm-poly`'s `encroached_wall_triangles`). [`Balls`] indexes those balls; the pass that removes
//! or moves the encroaching points is `Dt::protect_interior` (`relocate.rs`), built on the S4
//! relocation machinery.

use crate::geom::{V3, cross, dot, sub};

/// Relative slack of the count test: a point within `1e-12 r^2` of the ball surface is a tie, not
/// an encroacher (the `sm-poly` test).
pub(crate) const COUNT_TOL: f64 = -1e-12;
/// Relative slack of the clearance test: a relocated point must be at least `1e-6 r^2` outside.
pub(crate) const CLEAR_TOL: f64 = 1e-6;
/// Balls whose box spans more cells than this per axis go in the linear list.
const BIG_CELLS: usize = 4;
/// Relative growth of the ball boxes (covers both slacks).
const GROW: f64 = 1e-3;

/// A ball that holds the point: ratio `d^2 / r^2`, the triangle, its circumcentre and radius.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hit {
    pub ratio: f64,
    pub tri: u32,
    pub centre: V3,
    pub radius: f64,
}

/// Uniform grid over the diametral balls of the input triangles.
pub(crate) struct Balls {
    tris: Vec<[u32; 3]>,
    centre: Vec<V3>,
    r2: Vec<f64>,
    lo: V3,
    inv: V3,
    dim: [usize; 3],
    start: Vec<u32>,
    items: Vec<u32>,
    big: Vec<u32>,
}

/// Circumcentre and squared circumradius of a triangle; `None` if it is degenerate.
fn circle(a: V3, b: V3, c: V3) -> Option<(V3, f64)> {
    let (u, v) = (sub(b, a), sub(c, a));
    let n = cross(u, v);
    let nn = dot(n, n);
    if !(nn > 0.0 && nn.is_finite()) {
        return None;
    }
    let (uu, vv) = (dot(u, u), dot(v, v));
    let w = cross([uu * v[0] - vv * u[0], uu * v[1] - vv * u[1], uu * v[2] - vv * u[2]], n);
    let o = [w[0] / (2.0 * nn), w[1] / (2.0 * nn), w[2] / (2.0 * nn)];
    Some(([a[0] + o[0], a[1] + o[1], a[2] + o[2]], dot(o, o)))
}

impl Balls {
    /// Index the diametral balls of `tris` over `pts` (degenerate triangles have no ball).
    pub fn new(pts: &[V3], tris: &[[u32; 3]]) -> Self {
        let mut centre = Vec::with_capacity(tris.len());
        let mut r2 = Vec::with_capacity(tris.len());
        for t in tris {
            match circle(pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]) {
                Some((c, r)) if r.is_finite() => {
                    centre.push(c);
                    r2.push(r);
                }
                _ => {
                    centre.push([0.0; 3]);
                    r2.push(-1.0);
                }
            }
        }
        let rho = |i: usize| r2[i].sqrt() * (1.0 + GROW);
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        let mut rhos: Vec<f64> = Vec::new();
        for i in (0..tris.len()).filter(|&i| r2[i] >= 0.0) {
            rhos.push(rho(i));
            for k in 0..3 {
                lo[k] = lo[k].min(centre[i][k] - rho(i));
                hi[k] = hi[k].max(centre[i][k] + rho(i));
            }
        }
        if rhos.is_empty() {
            lo = [0.0; 3];
            hi = [1.0; 3];
            rhos.push(1.0);
        }
        rhos.sort_unstable_by(f64::total_cmp);
        let med = rhos[rhos.len() / 2].max(f64::MIN_POSITIVE);
        let ext = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
        let span = ext[0].max(ext[1]).max(ext[2]).max(f64::MIN_POSITIVE);
        let cell = (2.0 * med).max(span / 48.0);
        let dim = ext.map(|e| ((e / cell).ceil() as usize).clamp(1, 48));
        let inv = [0, 1, 2].map(|k| dim[k] as f64 / ext[k].max(f64::MIN_POSITIVE));
        let mut b = Self { tris: tris.to_vec(), centre, r2, lo, inv, dim, start: Vec::new(), items: Vec::new(), big: Vec::new() };
        let ncell = dim[0] * dim[1] * dim[2];
        let mut count = vec![0u32; ncell + 1];
        for pass in 0..2 {
            let mut fill = count.clone();
            for i in (0..tris.len()).filter(|&i| b.r2[i] >= 0.0) {
                let (r0, r1) = b.range(i);
                if (0..3).any(|k| r1[k] - r0[k] + 1 > BIG_CELLS) {
                    if pass == 0 {
                        b.big.push(i as u32);
                    }
                    continue;
                }
                for z in r0[2]..=r1[2] {
                    for y in r0[1]..=r1[1] {
                        for x in r0[0]..=r1[0] {
                            let c = (z * dim[1] + y) * dim[0] + x;
                            if pass == 0 {
                                count[c + 1] += 1;
                            } else {
                                b.items[fill[c] as usize] = i as u32;
                                fill[c] += 1;
                            }
                        }
                    }
                }
            }
            if pass == 0 {
                for i in 0..ncell {
                    count[i + 1] += count[i];
                }
                b.items = vec![0; count[ncell] as usize];
                b.start = count.clone();
            }
        }
        b
    }

    fn cell_of(&self, p: V3) -> [usize; 3] {
        let mut c = [0usize; 3];
        for k in 0..3 {
            let f = ((p[k] - self.lo[k]) * self.inv[k]).floor();
            c[k] = if f <= 0.0 { 0 } else { (f as usize).min(self.dim[k] - 1) };
        }
        c
    }

    fn range(&self, i: usize) -> ([usize; 3], [usize; 3]) {
        let rho = self.r2[i].sqrt() * (1.0 + GROW);
        let c = self.centre[i];
        (self.cell_of([c[0] - rho, c[1] - rho, c[2] - rho]), self.cell_of([c[0] + rho, c[1] + rho, c[2] + rho]))
    }

    fn in_grid(&self, p: V3) -> bool {
        (0..3).all(|k| p[k] >= self.lo[k] && p[k] <= self.lo[k] + self.dim[k] as f64 / self.inv[k])
    }

    /// The balls with `d^2 < r^2 (1 + tol)` around `p`, skipping triangles that have `p_index` as
    /// a corner; most deeply encroached first (ties by triangle index).
    pub fn hits(&self, p: V3, tol: f64, p_index: Option<u32>) -> Vec<Hit> {
        let mut out = Vec::new();
        let mut test = |i: u32| {
            if p_index.is_some_and(|v| self.tris[i as usize].contains(&v)) {
                return;
            }
            let c = self.centre[i as usize];
            let d = sub(p, c);
            let (d2, r2) = (dot(d, d), self.r2[i as usize]);
            if d2 < r2 * (1.0 + tol) {
                out.push(Hit { ratio: d2 / r2, tri: i, centre: c, radius: r2.sqrt() });
            }
        };
        if self.in_grid(p) {
            let c = self.cell_of(p);
            let ci = (c[2] * self.dim[1] + c[1]) * self.dim[0] + c[0];
            for &i in &self.items[self.start[ci] as usize..self.start[ci + 1] as usize] {
                test(i);
            }
        }
        for &i in &self.big {
            test(i);
        }
        out.sort_by(|a, b| a.ratio.total_cmp(&b.ratio).then(a.tri.cmp(&b.tri)));
        out
    }

    /// Is `p` outside every ball, with the clearance [`CLEAR_TOL`]?
    pub fn clear(&self, p: V3) -> bool {
        self.hits(p, CLEAR_TOL, None).is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Right triangle with legs 1 in z = 0: circumcentre (1/2, 1/2, 0), radius^2 = 1/2 (analytic).
    #[test]
    fn right_triangle_ball_is_the_hypotenuse_disc() {
        let pts = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let b = Balls::new(&pts, &[[0, 1, 2]]);
        let h = b.hits([0.5, 0.5, 0.7], COUNT_TOL, None);
        assert_eq!(h.len(), 1);
        assert!((h[0].ratio - 0.49 / 0.5).abs() < 1e-14 && (h[0].radius - 0.5f64.sqrt()).abs() < 1e-14);
        assert_eq!(h[0].centre, [0.5, 0.5, 0.0]);
        assert!(b.hits([0.5, 0.5, 0.71], COUNT_TOL, None).is_empty(), "0.71 > sqrt(1/2) = 0.7071");
        // A corner lies on the sphere: a tie, not a hit.
        assert!(b.hits(pts[1], COUNT_TOL, None).is_empty());
        assert!(!b.clear([0.5, 0.5, 0.7070]));
        assert!(b.clear([0.5, 0.5, 0.72]) && b.clear([5.0, 5.0, 5.0]));
    }

    /// A needle triangle's huge ball goes in the linear list and is still found.
    #[test]
    fn huge_balls_are_found() {
        let pts = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [50.0, 0.001, 0.0], [0.0, 0.0, 1.0], [0.1, 0.0, 1.0], [0.0, 0.1, 1.0]];
        // Three copies of the small triangle keep the median ball small.
        let b = Balls::new(&pts, &[[0, 1, 2], [3, 4, 5], [3, 4, 5], [3, 4, 5]]);
        assert!(!b.big.is_empty());
        assert_eq!(b.hits([50.0, 0.0, 10.0], COUNT_TOL, None).len(), 1);
        // Inside the small triangle's ball (centre (0.05, 0.05, 1), r = 0.0707) only.
        assert_eq!(b.hits([0.05, 0.05, 1.0], COUNT_TOL, None).len(), 3);
    }
}
