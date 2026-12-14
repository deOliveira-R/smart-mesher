#![allow(missing_docs, dead_code)]
//! Per-query cost of the size fields on a pin lattice: `size_field <n> <field> <mode> <queries>`
//! with `field` one of `local`, `graded`, `thickness`, `mode` one of `build` (only build the
//! field), `indexed`, `linear`. Run it under `/usr/bin/time` for CPU time and subtract the
//! `build` run. The lattice is `n x n` pins of three rings (about 9 curved features per pin).

#[path = "../tests/common/lattice.rs"]
mod lattice;

use serde_json::json;
use sm_core::Point3;
use sm_scheme_api::{Params, SizingSpec};
use sm_sizing::curvature::size_field_geo_linear;
use sm_sizing::size_field_geo;
use std::hint::black_box;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 5 {
        eprintln!("usage: size_field <n> <local|graded|thickness> <build|indexed|linear> <queries>");
        return;
    }
    let n: usize = a[1].parse().expect("n");
    let queries: usize = a[4].parse().expect("queries");
    let l = lattice::lattice(n, n, 3, 0.40, 0.018, 1.0, 1.26);
    // The scout setting of the lattice profile: a reach that covers the assembly (h_max 4.54 on
    // 21 cm) and a fine tolerance.
    let (tol, h_max) = (0.005, 4.54);
    let params = match a[2].as_str() {
        "local" => json!({ "tol": tol, "h_max": h_max, "grade": "off" }),
        _ => json!({ "tol": tol, "h_max": h_max }),
    };
    let name = if a[2] == "thickness" { "thickness" } else { "curvature" };
    let spec = SizingSpec::Function { name: name.into(), params: Params(params) };
    let build = if a[3] == "linear" { size_field_geo_linear } else { size_field_geo };
    let f = build(&l.topo, &[], &spec).expect("field").expect("some");
    if a[3] == "build" {
        return;
    }
    // A fixed pseudo-random sequence of points in the lattice box.
    let mut s = 0x1234_5678_9ABC_DEF0_u64;
    let mut acc = 0.0;
    let b = l.bbox;
    for _ in 0..queries {
        let mut u = || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (s >> 11) as f64 / (1_u64 << 53) as f64
        };
        let p = Point3::new(b[0] + (b[3] - b[0]) * u(), b[1] + (b[4] - b[1]) * u(), b[2] + (b[5] - b[2]) * u());
        acc += f.size(black_box(p));
    }
    println!("checksum {acc:e}");
}
