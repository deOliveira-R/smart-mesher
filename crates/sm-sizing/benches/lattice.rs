#![allow(missing_docs)]
//! Cost of the interval solver on a pin lattice (one coupled component of `3 n^2 + 2 n` classes).
//! Usage: `lattice <n> [<n> ...]`; prints classes, seconds, and the constraint check.
#[path = "../tests/common/pin_lattice.rs"]
mod pin_lattice;

use sm_scheme_api::{IntervalConstraint, IntervalSolver};
use sm_sizing::{IiaSolver, first_violation};
use std::collections::BTreeMap;
use std::time::Instant;

fn main() {
    for a in std::env::args().skip(1).filter(|a| a.parse::<usize>().is_ok()) {
        let n: usize = a.parse().expect("n");
        let (edges, cs) = pin_lattice::pin_lattice(n, true);
        let solver = IiaSolver::default().with_max_search_classes(1 << 20);
        let t = Instant::now();
        let out = solver.solve(&edges, &cs);
        let dt = t.elapsed().as_secs_f64();
        let classes = pin_lattice::pin_lattice_classes(n);
        match out {
            Ok(o) => {
                let counts: Vec<u32> = o.iter().map(|x| x.1).collect();
                // Quality: the relative deviation of each edge from its worst goal, and the counts the
                // circle edges (the parity rows) got: ordinary pins should agree with each other.
                let mut dev: BTreeMap<_, f64> = BTreeMap::new();
                for r in &cs {
                    if let IntervalConstraint::Goal { edge, goal } = &r.item {
                        let c = o.iter().find(|x| x.0 == *edge).map_or(0, |x| x.1);
                        let d = (f64::from(c) - goal).abs() / goal;
                        let e = dev.entry(*edge).or_insert(0.0);
                        *e = e.max(d);
                    }
                }
                let max = dev.values().fold(0.0f64, |a, &b| a.max(b));
                let mean = dev.values().sum::<f64>() / dev.len() as f64;
                let mut circles: BTreeMap<u32, usize> = BTreeMap::new();
                for r in &cs {
                    if let IntervalConstraint::EvenSum { edges: es } = &r.item {
                        *circles.entry(o.iter().find(|x| x.0 == es[0]).map_or(0, |x| x.1)).or_default() += 1;
                    }
                }
                println!(
                    "n={n} classes={classes} solve={dt:.3}s violation={:?} max_dev={max:.4} mean_dev={mean:.4} circle_counts={circles:?}",
                    first_violation(&edges, &cs, &counts)
                );
            }
            Err(e) => println!("n={n} classes={classes} refused after {dt:.3}s: {}", e.reason),
        }
    }
}
