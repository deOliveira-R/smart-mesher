//! TEMPORARY measurement hook (never committed; see docs/design/w6/goal-integration/).
use crate::error::Result;
use crate::geom;
use crate::sizing::SizeField;
use sm_core::{EntityId, Point3};
use sm_topo_api::TopologyView;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

pub static NANOS: AtomicU64 = AtomicU64::new(0);
pub static CALLS: AtomicU64 = AtomicU64::new(0);
pub static EVALS: AtomicU64 = AtomicU64::new(0);
/// 0 = converged, 1 = capped but converged, 2 = not converged (last `new:`/`ref` call).
pub static FLAG: AtomicU64 = AtomicU64::new(0);
pub static UNCONV: AtomicU64 = AtomicU64::new(0);

struct Counting<'a>(&'a dyn SizeField, AtomicU64);
impl SizeField for Counting<'_> {
    fn size(&self, p: Point3) -> f64 {
        self.1.fetch_add(1, Relaxed);
        self.0.size(p)
    }
}

/// The old integrator (doubling, global), for comparison. Returns (goal, evaluations).
pub fn old(t: &dyn TopologyView, e: EntityId, f: &dyn SizeField, tol: f64) -> Result<(f64, u64)> {
    const X: [f64; 5] = [0.0, -0.538_469_310_105_683_1, 0.538_469_310_105_683_1, -0.906_179_845_938_664, 0.906_179_845_938_664];
    const W: [f64; 5] =
        [0.568_888_888_888_888_9, 0.478_628_670_499_366_5, 0.478_628_670_499_366_5, 0.236_926_885_056_189_1, 0.236_926_885_056_189_1];
    let (c, cc) = geom::edge_curve(t, e)?;
    let (lo, hi) = (cc.range.lo, cc.range.hi);
    let mut q = 0u64;
    let mut estimate = |panels: u32| -> Result<f64> {
        let w = (hi - lo) / f64::from(panels);
        let mut sum = 0.0;
        for k in 0..panels {
            let mid = lo + (f64::from(k) + 0.5) * w;
            for (x, wt) in X.iter().zip(W) {
                let j = c.jet(mid + 0.5 * w * x);
                q += 1;
                sum += wt * j.d1.norm() / f.size(j.p);
            }
        }
        Ok(sum * 0.5 * w)
    };
    let mut panels = 4u32;
    let mut prev = estimate(panels)?;
    while panels < (1 << 14) {
        panels *= 2;
        let next = estimate(panels)?;
        if (next - prev).abs() <= tol * next.abs() {
            return Ok((next, q));
        }
        prev = next;
    }
    Ok((prev, q))
}

/// Uniform composite 5-point Gauss with `panels` panels (cuts at curve breakpoints are not used).
pub fn dense(t: &dyn TopologyView, e: EntityId, f: &dyn SizeField, panels: u32) -> Result<(f64, u64)> {
    const X: [f64; 5] = [0.0, -0.538_469_310_105_683_1, 0.538_469_310_105_683_1, -0.906_179_845_938_664, 0.906_179_845_938_664];
    const W: [f64; 5] =
        [0.568_888_888_888_888_9, 0.478_628_670_499_366_5, 0.478_628_670_499_366_5, 0.236_926_885_056_189_1, 0.236_926_885_056_189_1];
    let (c, cc) = geom::edge_curve(t, e)?;
    let (lo, hi) = (cc.range.lo, cc.range.hi);
    let w = (hi - lo) / f64::from(panels);
    let mut sum = 0.0;
    for k in 0..panels {
        let mid = lo + (f64::from(k) + 0.5) * w;
        for (x, wt) in X.iter().zip(W) {
            let j = c.jet(mid + 0.5 * w * x);
            sum += wt * j.d1.norm() / f.size(j.p);
        }
    }
    Ok((sum * 0.5 * w, 5 * u64::from(panels)))
}

/// One method by name: `ref`, `old:<rel tol>`, `new:<abs tol>`. Returns (goal, evaluations).
pub fn by(name: &str, t: &dyn TopologyView, e: EntityId, f: &dyn SizeField) -> Result<(f64, u64)> {
    if let Some(x) = name.strip_prefix("old:") {
        return old(t, e, f, x.parse().unwrap());
    }
    if let Some(x) = name.strip_prefix("pertalt:") {
        // sign alternates with the edge number (probes pairwise ties)
        let (g, q) = by("ref", t, e, f)?;
        let n: u64 = format!("{e}").rsplit('#').next().unwrap().parse().unwrap();
        let sg = if n % 2 == 0 { 1.0 } else { -1.0 };
        return Ok((g + sg * x.parse::<f64>().unwrap(), q));
    }
    if let Some(x) = name.strip_prefix("dense:") {
        // uniform composite Gauss, independent of the adaptive code; only for SM_DENSE_EDGES
        let want = std::env::var("SM_DENSE_EDGES").unwrap_or_default();
        if !want.split(',').any(|w| w == format!("{e}")) {
            return Ok((f64::NAN, 0));
        }
        return dense(t, e, f, x.parse().unwrap());
    }
    if let Some(x) = name.strip_prefix("pert:") {
        // reference goal shifted by a fixed amount (sensitivity of the plan to goal error)
        let (g, q) = by("ref", t, e, f)?;
        return Ok((g + x.parse::<f64>().unwrap(), q));
    }
    let tol = if name == "ref" { 1e-9 } else { name.strip_prefix("new:").unwrap().parse().unwrap() };
    let c = Counting(f, AtomicU64::new(0));
    let g = geom::edge_size_goal_within(t, e, &c, tol)?;
    FLAG.store(if !g.is_converged() { 2 } else if g.capped { 1 } else { 0 }, Relaxed);
    if !g.is_converged() && name != "ref" {
        UNCONV.fetch_add(1, Relaxed);
    }
    Ok((g.goal, c.1.load(Relaxed)))
}

/// The goal the planner uses: `SM_GOAL_SEL` picks the method; `SM_GOAL_DUMP` (a file) gets every
/// method of `SM_GOAL_ALL` (comma separated) for the edge.
pub fn goal(t: &dyn TopologyView, e: EntityId, f: &dyn SizeField) -> Result<f64> {
    if std::env::var("SM_GOAL_TRACE").ok().as_deref() == Some(&format!("{e}")) {
        let (c, cc) = geom::edge_curve(t, e)?;
        for k in 0..=2000 {
            let u = cc.range.lo + (cc.range.hi - cc.range.lo) * f64::from(k) / 2000.0;
            let j = c.jet(u);
            eprintln!("TRACE {u:.9} {:.9e} {:.9e}", j.d1.norm() / f.size(j.p), f.size(j.p));
        }
    }
    let t0 = std::time::Instant::now();
    let sel = std::env::var("SM_GOAL_SEL").unwrap_or_else(|_| "new:1e-3".into());
    let (g, q) = by(&sel, t, e, f)?;
    FLAG.store(0, Relaxed);
    NANOS.fetch_add(t0.elapsed().as_nanos() as u64, Relaxed);
    CALLS.fetch_add(1, Relaxed);
    EVALS.fetch_add(q, Relaxed);
    if let (Ok(path), Ok(all)) = (std::env::var("SM_GOAL_DUMP"), std::env::var("SM_GOAL_ALL")) {
        let mut out = String::new();
        for m in all.split(',') {
            let (g, q) = by(m, t, e, f)?;
            out += &format!("G {e} {m} {g:.17e} {q} {}\n", FLAG.swap(0, Relaxed));
        }
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        file.write_all(out.as_bytes()).unwrap();
    }
    Ok(g)
}

pub fn solved(out: &[(EntityId, u32)]) {
    if let Ok(path) = std::env::var("SM_SOLVE_DUMP") {
        let mut s = String::from("SOLVE\n");
        for (e, n) in out {
            s += &format!("S {e} {n}\n");
        }
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        file.write_all(s.as_bytes()).unwrap();
    }
}

pub fn report() {
    eprintln!("GOALTIME ns {} calls {} evals {} unconverged {}", NANOS.load(Relaxed), CALLS.load(Relaxed), EVALS.load(Relaxed), UNCONV.load(Relaxed));
}
