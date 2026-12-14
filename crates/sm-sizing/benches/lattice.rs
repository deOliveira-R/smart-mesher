#![allow(missing_docs)]
//! Cost of the interval solver on a pin lattice (one coupled component of `3 n^2 + 2 n` classes).
//! Usage: `lattice <n> [<n> ...]`; prints classes, seconds, and the constraint check.
#[path = "../tests/common/pin_lattice.rs"]
mod pin_lattice;

use sm_scheme_api::IntervalSolver;
use sm_sizing::{IiaSolver, first_violation};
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
                println!("n={n} classes={classes} solve={dt:.3}s violation={:?}", first_violation(&edges, &cs, &counts));
            }
            Err(e) => println!("n={n} classes={classes} refused after {dt:.3}s: {}", e.reason),
        }
    }
}
