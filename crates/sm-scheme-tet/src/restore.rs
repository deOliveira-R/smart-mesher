//! Delaunay restoration (`delaunay: "restore"`, W5-TR-CONFORM-A): after the last node move,
//! flips to a fixed point, then the rebuild fallback. No node moves.

use crate::delaunay::Dt;
use crate::error::TetError;
use crate::geom::{in_sphere, mean_ratio, ori};
use crate::pipeline::{N_FAR, classify};
use crate::recover::Constraints;
use crate::tds::{NONE, sorted3};
use crate::{RestoreMethod, RestoreReport};
use std::collections::BTreeSet;

/// Rounds of `delaunay_flips` (each bounded by its own work budget) before the fixed point is
/// declared unreachable.
const MAX_FLIP_ROUNDS: usize = 24;

/// Unit tests set this to go straight to the rebuild.
#[cfg(test)]
pub(crate) static SKIP_FLIPS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Smallest mean ratio over the live real tets.
pub(crate) fn min_quality(dt: &Dt) -> f64 {
    let mut m = f64::INFINITY;
    for t in 0..dt.tds.slots() as u32 {
        if dt.tds.alive[t as usize] && dt.tds.ghost_slot(t).is_none() {
            let v = dt.tds.verts[t as usize];
            let p = |i: usize| dt.pts[v[i] as usize];
            m = m.min(mean_ratio(p(0), p(1), p(2), p(3)));
        }
    }
    m
}

/// Interior faces whose neighbour apex is strictly inside the circumsphere (exact; cospherical
/// ties are Delaunay): `(tet, slot)` with `tet < neighbour`.
fn non_delaunay(dt: &Dt) -> Vec<(u32, usize)> {
    let mut out = Vec::new();
    for t in 0..dt.tds.slots() as u32 {
        if !dt.tds.alive[t as usize] || dt.tds.ghost_slot(t).is_some() {
            continue;
        }
        let v = dt.tds.verts[t as usize];
        let p = |k: usize| dt.pts[v[k] as usize];
        for i in 0..4 {
            let n = dt.tds.nbr[t as usize][i];
            if n == NONE || n < t || dt.tds.ghost_slot(n).is_some() {
                continue;
            }
            let Some(j) = dt.tds.back_slot(n, t) else { continue };
            if in_sphere(p(0), p(1), p(2), p(3), dt.pts[dt.tds.verts[n as usize][j] as usize]) {
                out.push((t, i));
            }
        }
    }
    out
}

/// Split the non-Delaunay faces into those with an edge on the input surface (a constraint
/// limits the flips there) and the rest (stuck by geometry or by the flip budget).
fn split_remaining(dt: &Dt, edges: &BTreeSet<[u32; 2]>) -> (usize, usize) {
    let (mut stuck, mut blocked) = (0, 0);
    for (t, i) in non_delaunay(dt) {
        let f = dt.tds.face(t, i);
        let on_surface = (0..3).any(|e| {
            let (a, b) = (f[e], f[(e + 1) % 3]);
            edges.contains(&[a.min(b), a.max(b)])
        });
        if on_surface {
            blocked += 1;
        } else {
            stuck += 1;
        }
    }
    (stuck, blocked)
}

/// Delaunay of the live node set, kept only if it conforms to the surface (every input
/// triangle a face), classifies, and has no flat tet. `Ok(None)` when it does not; a failure of the
/// Delaunay build itself, or any error other than the documented "not usable" ones, is returned.
fn rebuild(dt: &Dt, n: usize, tris: &[[u32; 3]], con: &Constraints, guard: &crate::guard::Guard<'_>) -> Result<Option<Dt>, TetError> {
    let mut used = vec![false; dt.pts.len()];
    for t in 0..dt.tds.slots() as u32 {
        if dt.tds.alive[t as usize] && dt.tds.ghost_slot(t).is_none() {
            for &x in &dt.tds.verts[t as usize] {
                used[x as usize] = true;
            }
        }
    }
    let ids: Vec<u32> = (0..dt.pts.len() as u32).filter(|&i| (i as usize) < n || ((i as usize) >= n + N_FAR && used[i as usize])).collect();
    if ids.len() < 4 {
        return Ok(None);
    }
    let mut d = crate::delaunay::build(dt.pts.clone(), None, Some(ids))?;
    let mut faces: Vec<[u32; 3]> = Vec::new();
    for t in 0..d.tds.slots() as u32 {
        if d.tds.alive[t as usize] && d.tds.ghost_slot(t).is_none() {
            for i in 0..4 {
                let f = d.tds.face(t, i);
                faces.push(sorted3(f[0], f[1], f[2]));
            }
        }
    }
    faces.sort_unstable();
    if tris.iter().any(|t| faces.binary_search(&sorted3(t[0], t[1], t[2])).is_err()) {
        return Ok(None);
    }
    // A rebuild that does not classify, or keeps a flat tet, is not usable: fall back.
    let Ok(outside) = classify(&d, con, tris) else { return Ok(None) };
    d.tds.remove(&outside);
    match d.remove_flats(false, guard) {
        Ok(_) => {}
        Err(TetError::Internal(_)) => return Ok(None),
        Err(e) => return Err(e),
    }
    for t in 0..d.tds.slots() as u32 {
        if d.tds.alive[t as usize] {
            let v = d.tds.verts[t as usize];
            let p = |i: usize| d.pts[v[i] as usize];
            if ori(p(0), p(1), p(2), p(3)) <= 0 {
                return Ok(None);
            }
        }
    }
    Ok(Some(d))
}

/// Restore the Delaunay property of the interior faces of `dt` (outside tets already removed,
/// no node moves). `floor` is the mean-ratio floor below which a quality drop is refused.
pub(crate) fn restore_delaunay(
    dt: &mut Dt,
    n: usize,
    tris: &[[u32; 3]],
    con: &Constraints,
    guard: &crate::guard::Guard<'_>,
    floor: f64,
) -> Result<RestoreReport, TetError> {
    let edges: BTreeSet<[u32; 2]> =
        tris.iter().flat_map(|t| (0..3).map(move |k| [t[k].min(t[(k + 1) % 3]), t[k].max(t[(k + 1) % 3])])).collect();
    let saved = dt.tds.clone();
    let q0 = min_quality(dt);
    let mut flips = 0usize;
    #[cfg(test)]
    let rounds = if SKIP_FLIPS.load(std::sync::atomic::Ordering::SeqCst) { 0 } else { MAX_FLIP_ROUNDS };
    #[cfg(not(test))]
    let rounds = MAX_FLIP_ROUNDS;
    for _ in 0..rounds {
        let f = dt.delaunay_flips()?;
        flips += f;
        if f == 0 {
            break;
        }
    }
    let mut method = RestoreMethod::Flips;
    let mut rebuilt: Option<Dt> = None;
    if !non_delaunay(dt).is_empty()
        && let Some(d) = rebuild(dt, n, tris, con, guard)?
        && non_delaunay(&d).is_empty()
    {
        method = RestoreMethod::Rebuild;
        rebuilt = Some(d);
    }
    let q1 = rebuilt.as_ref().map_or_else(|| min_quality(dt), min_quality);
    let blocked_by_quality = q1 < floor && q1 < q0;
    if blocked_by_quality {
        // The attempt is undone: the kept mesh is the input, reached by no flips.
        dt.tds = saved;
        method = RestoreMethod::Flips;
        flips = 0;
    } else if let Some(d) = rebuilt {
        *dt = d;
    }
    let remaining = non_delaunay(dt).len();
    let (stuck, blocked) = split_remaining(dt, &edges);
    debug_assert_eq!(stuck + blocked, remaining);
    Ok(RestoreReport {
        method,
        flips,
        remaining_non_delaunay: remaining,
        stuck_unflippable: stuck,
        blocked_by_constraint: blocked,
        min_quality_before: q0,
        min_quality_after: min_quality(dt),
        delaunay_blocked_by_quality: blocked_by_quality,
        attempted_min_quality: q1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SurfaceInput, TetOptions, tetrahedralize};
    use sm_testkit::surf3;
    use std::sync::atomic::Ordering;

    /// The rebuild path: a convex surface (every boundary triangle is a Delaunay face), flips
    /// skipped, so the Delaunay of the final node set must be what comes out. Compared with the
    /// flip result: same nodes, same surface, same volume, zero non-Delaunay faces.
    #[test]
    fn rebuild_on_a_convex_surface_conforms_and_is_delaunay() {
        let f = surf3::icosphere(1.0, 2);
        let inp = SurfaceInput { points: f.points.clone(), tris: f.oriented_tris(0) };
        let off = tetrahedralize(&inp, &TetOptions::default()).unwrap();
        SKIP_FLIPS.store(true, Ordering::SeqCst);
        let on = tetrahedralize(&inp, &TetOptions { restore_delaunay: true, ..TetOptions::default() });
        SKIP_FLIPS.store(false, Ordering::SeqCst);
        let on = on.unwrap();
        let r = on.stats.restore.unwrap();
        assert_eq!(r.method, crate::RestoreMethod::Rebuild, "{r:?}");
        assert_eq!((r.flips, r.remaining_non_delaunay), (0, 0), "{r:?}");
        assert_eq!(on.points, off.points);
        let vol = |m: &crate::TetMesh| -> f64 {
            m.tets
                .iter()
                .map(|t| {
                    let q = t.map(|i| m.points[i as usize]);
                    let d = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
                    let (u, v, w) = (d(q[1], q[0]), d(q[2], q[0]), d(q[3], q[0]));
                    (u[0] * (v[1] * w[2] - v[2] * w[1]) - u[1] * (v[0] * w[2] - v[2] * w[0]) + u[2] * (v[0] * w[1] - v[1] * w[0])) / 6.0
                })
                .sum()
        };
        assert!((vol(&on) - vol(&off)).abs() < 1e-13 * vol(&off));
        assert!(on.tets.iter().all(|t| {
            let q = t.map(|i| on.points[i as usize]);
            crate::ori(q[0], q[1], q[2], q[3]) > 0
        }));
    }
}
