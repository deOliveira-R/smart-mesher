//! Mesh optimization: quality flips (maximize the minimum mean ratio) and constrained smoothing.
//!
//! Flips never remove a boundary face or edge (boundary faces have no neighbour and boundary
//! edges have open rings). Smoothing moves interior (Steiner) vertices only, by colour class:
//! vertices of one class share no tet, so their updates are independent and written back in
//! index order; the result is bit-identical for any thread count.

use crate::delaunay::Dt;
use crate::error::TetError;
use crate::flips::{FlipScratch, Plan};
use crate::geom::{V3, add, mean_ratio, ori, scale, sub};
use crate::guard::Guard;
use crate::protect::Balls;
use crate::spacing::{MIN_DIHEDRAL_DEG, MIN_MEAN_RATIO, Meter};
use rayon::prelude::*;

/// A spacing move may lower the local minimum mean ratio / dihedral angle by at most these
/// factors (the passes are few, so the loss cannot cascade far), and only down to the absolute
/// levels below: a neighbourhood better than that may trade the excess for spacing.
const RESPACE_KEEP_MR: f64 = 0.99;
/// See [`RESPACE_KEEP_MR`].
const RESPACE_KEEP_DIHEDRAL: f64 = 0.97;
/// A spacing move keeps the ratio of mean edge lengths of adjacent tets below this (or what it was).
const RESPACE_GRADING: f64 = 1.4;
/// Mean ratio down to which a good neighbourhood may be traded for spacing.
const RESPACE_GOOD_MR: f64 = 0.5;
/// Dihedral angle (degrees) down to which a good neighbourhood may be traded for spacing.
const RESPACE_GOOD_DIHEDRAL: f64 = 20.0;

impl Dt {
    /// One sweep of quality flips over tets with mean ratio below `threshold`. Returns the
    /// number of flips applied.
    pub(crate) fn flip_pass(&mut self, threshold: f64, sc: &mut FlipScratch) -> Result<usize, TetError> {
        let mut flips = 0;
        let n_slots = self.tds.slots() as u32;
        for t in 0..n_slots {
            if !self.tds.alive[t as usize] {
                continue;
            }
            let cur = self.min_quality(&[t]);
            if cur >= threshold {
                continue;
            }
            let v = self.tds.verts[t as usize];
            let mut best: Option<(f64, Plan)> = None;
            let consider = |plan: Plan, this: &Dt, best: &mut Option<(f64, Plan)>| {
                let old_q = this.min_quality(&plan.old);
                if plan.min_q > old_q + 1e-9 && best.as_ref().is_none_or(|b| plan.min_q > b.1.min_q) {
                    *best = Some((old_q, plan));
                }
            };
            for i in 0..4 {
                for j in i + 1..4 {
                    if let Some(plan) = self.plan_edge_removal(v[i], v[j], t, 12, sc) {
                        consider(plan, self, &mut best);
                    }
                }
                if let Some(plan) = self.plan_flip23(t, i) {
                    consider(plan, self, &mut best);
                }
            }
            if let Some((_, plan)) = best {
                self.apply(&plan)?;
                flips += 1;
            }
        }
        Ok(flips)
    }

    /// Repeated flip sweeps; returns the total number of flips.
    pub(crate) fn flip_optimize(&mut self, threshold: f64, max_sweeps: usize) -> Result<usize, TetError> {
        let mut sc = FlipScratch::default();
        let mut total = 0;
        for _ in 0..max_sweeps {
            let n = self.flip_pass(threshold, &mut sc)?;
            total += n;
            if n == 0 {
                break;
            }
        }
        Ok(total)
    }

    /// Laplacian smoothing of the vertices `>= first_movable` that are used by a tet, with a
    /// backtracking line search that only accepts moves that raise the local minimum mean ratio
    /// and keep every incident tet strictly positive. Stops early when a pass gains less than
    /// `1e-4` per movable vertex on average. Moves respect the S4 guard. Returns the number of passes performed.
    pub(crate) fn smooth(&mut self, first_movable: usize, max_passes: usize, guard: &Guard<'_>) -> usize {
        self.smooth_with(first_movable, max_passes, guard, None, None)
    }

    /// [`Dt::smooth`] where a point also stays out of every diametral ball (a protected mesh
    /// keeps its protection).
    pub(crate) fn smooth_protected(&mut self, first_movable: usize, max_passes: usize, guard: &Guard<'_>, balls: &Balls) -> usize {
        self.smooth_with(first_movable, max_passes, guard, None, Some(balls))
    }

    /// Spacing pass (ruling INT-7): vertices `>= first_movable` that are too close to the
    /// surface (`r` below [`crate::spacing::TARGET_R`]) move away from it towards the point whose
    /// spacing is the target, as far as no incident tet is inverted, the local minimum mean
    /// ratio and dihedral angle stay above `RESPACE_KEEP_MR` / `RESPACE_KEEP_DIHEDRAL` times
    /// their values now or above `RESPACE_GOOD_MR` / `RESPACE_GOOD_DIHEDRAL`, whichever is
    /// lower, the incident tets stay at or above the mesh's minimum mean ratio and dihedral
    /// and scaled Jacobian from before the pass (and the quality floor), the S4 margin does not shrink and the
    /// deviation of `r` falls.
    /// Points deeper than the target are left alone (pulling them towards the surface would
    /// serve no purpose). Same
    /// colouring and ordering as [`Dt::smooth`]. Returns the number of passes performed.
    pub(crate) fn respace(&mut self, first_movable: usize, max_passes: usize, guard: &Guard<'_>, meter: &Meter<'_, '_>) -> usize {
        // Global floors: the mesh minima now, never below the quality floor of INT-7. A move
        // changes only the tets of its vertex, so keeping each of them above these keeps the
        // mesh minima (mean ratio and dihedral) from falling.
        let (mut gmr, mut gdih, mut gsj) = (f64::INFINITY, f64::INFINITY, f64::INFINITY);
        for t in 0..self.tds.slots() as u32 {
            if self.tds.alive[t as usize] && self.tds.ghost_slot(t).is_none() {
                let v = self.tds.verts[t as usize];
                let q = crate::quality::tet_quality(v.map(|i| self.pts[i as usize]));
                gmr = gmr.min(q.mean_ratio);
                gdih = gdih.min(q.min_dihedral);
                gsj = gsj.min(crate::quality::scaled_jacobian(v.map(|i| self.pts[i as usize])));
            }
        }
        let floors = (gmr.max(MIN_MEAN_RATIO), gdih.max(MIN_DIHEDRAL_DEG), gsj);
        self.smooth_with(first_movable, max_passes, guard, Some((meter, floors)), None)
    }

    fn smooth_with(
        &mut self,
        first_movable: usize,
        max_passes: usize,
        guard: &Guard<'_>,
        meter: Option<(&Meter<'_, '_>, (f64, f64, f64))>,
        balls: Option<&Balls>,
    ) -> usize {
        let np = self.pts.len();
        // Vertex -> tets (CSR). The topology does not change while smoothing.
        let mut count = vec![0u32; np + 1];
        let mut live: Vec<u32> = Vec::new();
        for t in 0..self.tds.slots() as u32 {
            if self.tds.alive[t as usize] {
                live.push(t);
                for &x in &self.tds.verts[t as usize] {
                    count[x as usize + 1] += 1;
                }
            }
        }
        for i in 0..np {
            count[i + 1] += count[i];
        }
        let mut fill = count.clone();
        let mut inc = vec![0u32; count[np] as usize];
        for &t in &live {
            for &x in &self.tds.verts[t as usize] {
                inc[fill[x as usize] as usize] = t;
                fill[x as usize] += 1;
            }
        }
        let movable: Vec<u32> = (first_movable..np).filter(|&v| count[v + 1] > count[v]).map(|v| v as u32).collect();
        if movable.is_empty() {
            return 0;
        }
        // Greedy colouring in index order over the vertex adjacency.
        let mut color = vec![u32::MAX; np];
        let mut classes: Vec<Vec<u32>> = Vec::new();
        let mut forbidden: Vec<u32> = Vec::new();
        for &v in &movable {
            forbidden.clear();
            for &t in &inc[count[v as usize] as usize..count[v as usize + 1] as usize] {
                for &x in &self.tds.verts[t as usize] {
                    if x != v && color[x as usize] != u32::MAX {
                        forbidden.push(color[x as usize]);
                    }
                }
            }
            forbidden.sort_unstable();
            forbidden.dedup();
            let mut c = 0;
            for &f in &forbidden {
                if f == c {
                    c += 1;
                } else if f > c {
                    break;
                }
            }
            color[v as usize] = c;
            if classes.len() <= c as usize {
                classes.resize(c as usize + 1, Vec::new());
            }
            classes[c as usize].push(v);
        }
        let mut passes = 0;
        for _ in 0..max_passes {
            let mut gain = 0.0;
            let mut moved_total = 0usize;
            for class in &classes {
                let updates: Vec<Option<(V3, f64)>> = {
                    let this = &*self;
                    class
                        .par_iter()
                        .map(|&v| {
                            let inc = &inc[count[v as usize] as usize..count[v as usize + 1] as usize];
                            match meter {
                                None => this.smooth_vertex(v, guard, inc, balls),
                                Some((m, floors)) => this.respace_vertex(v, guard, m, floors, inc),
                            }
                        })
                        .collect()
                };
                for (&v, u) in class.iter().zip(updates) {
                    if let Some((p, g)) = u {
                        self.pts[v as usize] = p;
                        gain += g;
                        moved_total += 1;
                    }
                }
            }
            passes += 1;
            if moved_total == 0 || gain < 1e-4 * movable.len() as f64 {
                break;
            }
        }
        passes
    }

    fn smooth_vertex(&self, v: u32, guard: &Guard<'_>, inc: &[u32], balls: Option<&Balls>) -> Option<(V3, f64)> {
        let x = self.pts[v as usize];
        // Neighbour centroid (each neighbour counted once per incident tet; stable and cheap).
        let mut c = [0.0; 3];
        let mut n = 0.0;
        for &t in inc {
            for &y in &self.tds.verts[t as usize] {
                if y != v {
                    c = add(c, self.pts[y as usize]);
                    n += 1.0;
                }
            }
        }
        if n == 0.0 {
            return None;
        }
        let target = scale(c, 1.0 / n);
        let local_min = |pos: V3| -> Option<f64> {
            let mut m = f64::INFINITY;
            for &t in inc {
                let w = self.tds.verts[t as usize];
                let p = |i: usize| if w[i] == v { pos } else { self.pts[w[i] as usize] };
                if ori(p(0), p(1), p(2), p(3)) <= 0 {
                    return None;
                }
                m = m.min(mean_ratio(p(0), p(1), p(2), p(3)));
            }
            Some(m)
        };
        let base = local_min(x)?;
        // Ruling S4: a move may not bring the vertex closer (relative to the triangle size) to an
        // input triangle than the bound, or than it already is.
        let floor = guard.margin(x);
        let mut alpha = 1.0;
        for _ in 0..5 {
            let cand = add(x, scale(sub(target, x), alpha));
            if let Some(m) = local_min(cand)
                && m > base + 1e-12
                && guard.margin(cand) >= floor
                && balls.is_none_or(|b| b.clear(cand))
            {
                return Some((cand, m - base));
            }
            alpha *= 0.5;
        }
        None
    }

    /// One vertex of the spacing pass: step towards the spacing target.
    fn respace_vertex(&self, v: u32, guard: &Guard<'_>, meter: &Meter<'_, '_>, floors: (f64, f64, f64), inc: &[u32]) -> Option<(V3, f64)> {
        let x = self.pts[v as usize];
        let (target, dev0) = meter.respace_target(x)?;
        if dev0 < 0.02 {
            return None;
        }
        // (smallest mean ratio, smallest dihedral) of the incident tets with `v` at `pos`.
        let local = |pos: V3| -> Option<(f64, f64, f64)> {
            let (mut mr, mut dih, mut sj) = (f64::INFINITY, f64::INFINITY, f64::INFINITY);
            for &t in inc {
                let w = self.tds.verts[t as usize];
                let p = |i: usize| if w[i] == v { pos } else { self.pts[w[i] as usize] };
                if ori(p(0), p(1), p(2), p(3)) <= 0 {
                    return None;
                }
                let q = crate::quality::tet_quality([p(0), p(1), p(2), p(3)]);
                mr = mr.min(q.mean_ratio);
                dih = dih.min(q.min_dihedral);
                sj = sj.min(crate::quality::scaled_jacobian([p(0), p(1), p(2), p(3)]));
            }
            Some((mr, dih, sj))
        };
        // Size grading: the worst ratio of mean edge lengths between an incident tet and its
        // neighbour, with `v` at `pos`. A move may not make it worse than it is or than 1.4.
        let mean_edge = |t: u32, pos: V3| -> f64 {
            let w = self.tds.verts[t as usize].map(|i| if i == v { pos } else { self.pts[i as usize] });
            let mut s = 0.0;
            for i in 0..4 {
                for j in i + 1..4 {
                    s += crate::geom::dist(w[i], w[j]);
                }
            }
            s / 6.0
        };
        let grading = |pos: V3| -> f64 {
            let mut worst = 1.0f64;
            for &t in inc {
                let a = mean_edge(t, pos);
                for k in 0..4 {
                    let n = self.tds.nbr[t as usize][k];
                    if n != crate::tds::NONE && self.tds.ghost_slot(n).is_none() {
                        let b = mean_edge(n, pos);
                        worst = worst.max((a / b).max(b / a));
                    }
                }
            }
            worst
        };
        let base_grading = grading(x).max(RESPACE_GRADING);
        let (base_mr, base_dih, _) = local(x)?;
        let floor = guard.margin(x);
        // Half, quarter, eighth of the way: short steps keep the size grading of the mesh.
        let mut alpha = 0.5;
        for _ in 0..3 {
            let cand = add(x, scale(sub(target, x), alpha));
            if let Some((mr, dih, sj)) = local(cand)
                && mr >= (RESPACE_KEEP_MR * base_mr).min(RESPACE_GOOD_MR).max(floors.0)
                && dih >= (RESPACE_KEEP_DIHEDRAL * base_dih).min(RESPACE_GOOD_DIHEDRAL).max(floors.1)
                && sj >= floors.2
                && guard.margin(cand) >= floor
                && grading(cand) <= base_grading
            {
                let dev = meter.deviation(cand);
                if dev < dev0 - 1e-9 {
                    return Some((cand, dev0 - dev));
                }
            }
            alpha *= 0.5;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TetOptions;
    use sm_testkit::surf3;

    /// Minimum (mean ratio, dihedral, scaled Jacobian) over the live tets.
    fn minima(dt: &Dt) -> (f64, f64, f64) {
        let (mut mr, mut dih, mut sj) = (f64::INFINITY, f64::INFINITY, f64::INFINITY);
        for t in 0..dt.tds.slots() as u32 {
            if dt.tds.alive[t as usize] && dt.tds.ghost_slot(t).is_none() {
                let p = dt.tds.verts[t as usize].map(|i| dt.pts[i as usize]);
                let q = crate::quality::tet_quality(p);
                mr = mr.min(q.mean_ratio);
                dih = dih.min(q.min_dihedral);
                sj = sj.min(crate::quality::scaled_jacobian(p));
            }
        }
        (mr, dih, sj)
    }

    /// The spacing pass alone, on the Delaunay tetrahedralization of an icosphere with interior
    /// points too close to the surface: the spacing deviation of those points falls, the
    /// surface points stay, every tet stays positive and the mesh minima (mean ratio, dihedral,
    /// scaled Jacobian) never drop.
    #[test]
    fn respace_pass_improves_spacing_and_keeps_the_minima() {
        let f = surf3::icosphere(1.0, 2);
        let n = f.points.len();
        let mut pts = f.points.clone();
        // Interior points (deterministic): the centre and points at radius 0.86 below every 9th
        // surface vertex, nudged off the radial line.
        pts.push([1e-3, -2e-3, 3e-3]);
        for (k, p) in f.points.iter().enumerate().filter(|(k, _)| k % 9 == 0) {
            let j = 1e-2 * ((k % 7) as f64 - 3.0);
            pts.push([0.86 * p[0] + j, 0.86 * p[1] - j, 0.86 * p[2] + 0.5 * j]);
        }
        let tris = f.oriented_tris(0);
        let opts = TetOptions::default();
        let guard = Guard::new(&f.points, &tris);
        let meter = Meter::new(&f.points, &tris, &opts);
        let mut dt = crate::delaunay::build(pts, None, None).unwrap();
        // Drop the ghost tets (outside the hull), as the pipeline drops the exterior.
        let ghosts: Vec<u32> = (0..dt.tds.slots() as u32).filter(|&t| dt.tds.alive[t as usize] && dt.tds.ghost_slot(t).is_some()).collect();
        dt.tds.remove(&ghosts);
        let before = dt.pts.clone();
        let (mr0, dih0, sj0) = minima(&dt);
        let dev = |dt: &Dt| -> f64 { dt.pts[n..].iter().map(|&p| meter.deviation(p)).sum() };
        let dev0 = dev(&dt);
        let passes = dt.respace(n, 3, &guard, &meter);
        let (mr1, dih1, sj1) = minima(&dt);
        assert!(passes >= 1);
        assert!(dt.pts[n..] != before[n..], "no point moved");
        assert_eq!(dt.pts[..n], before[..n], "surface points moved");
        assert!(dev(&dt) < dev0, "spacing deviation did not improve: {dev0} -> {}", dev(&dt));
        // Spacing statistic over the interior points improves as well.
        let s0 = meter.stats(&before[n..]);
        let s1 = meter.stats(&dt.pts[n..]);
        assert!(s1.rms_dev < s0.rms_dev, "rms deviation {} -> {}", s0.rms_dev, s1.rms_dev);
        assert!(
            mr1 >= mr0 && dih1 >= dih0 && sj1 >= sj0,
            "minima dropped: mr {mr0} -> {mr1}, dihedral {dih0} -> {dih1}, sj {sj0} -> {sj1}"
        );
        for t in 0..dt.tds.slots() as u32 {
            if dt.tds.alive[t as usize] && dt.tds.ghost_slot(t).is_none() {
                let p = dt.tds.verts[t as usize].map(|i| dt.pts[i as usize]);
                assert!(ori(p[0], p[1], p[2], p[3]) > 0, "inverted tet {t}");
            }
        }
    }
}
