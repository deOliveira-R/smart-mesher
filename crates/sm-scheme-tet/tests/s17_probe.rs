//! S17 census probe (docs/design/w6/s17-census.md): an `#[ignore]` record of the exact output of
//! `tetrahedralize` on the INT-7 case sets, to compare two builds (before and after the `mean_ratio`
//! change). One `CASE|` line per case with counts, FNV-1a hashes of the tets and of the point bits,
//! and the full-precision quality statistics; with `S17_DUMP=<dir>` it also writes every case's
//! points (hex bits) and tets to `<dir>/<label>.txt`.
//!
//! `cargo test -p sm-scheme-tet --release --test s17_probe -- --ignored --nocapture`

mod common;
use common::*;
use sm_scheme_tet::{SizeSpec, SurfaceInput, TetOptions, tetrahedralize};
use sm_testkit::surf3::{self, SplitMix64};
use std::fmt::Write as _;

fn relief_cube(n: u32, seed: u64, depth: f64) -> SurfaceInput {
    let f = surf3::tri_cube(n);
    let mut inp = input_of(&f, 0);
    let mut rng = SplitMix64(seed);
    for p in &mut inp.points {
        if p[2] == 1.0 && p[0] > 0.0 && p[0] < 1.0 && p[1] > 0.0 && p[1] < 1.0 {
            p[2] = 1.0 - depth * rng.unit().abs();
        }
    }
    inp
}

fn fnv(h: &mut u64, x: u64) {
    for b in x.to_le_bytes() {
        *h ^= u64::from(b);
        *h = h.wrapping_mul(0x100_0000_01b3);
    }
}

fn case(label: &str, inp: &SurfaceInput, opts: &TetOptions<'_>) {
    let m = match tetrahedralize(inp, opts) {
        Ok(m) => m,
        Err(e) => {
            println!("CASE|{label}|error {e}");
            return;
        }
    };
    let (mut ht, mut hp) = (0xcbf2_9ce4_8422_2325u64, 0xcbf2_9ce4_8422_2325u64);
    for t in &m.tets {
        for &v in t {
            fnv(&mut ht, u64::from(v));
        }
    }
    for p in &m.points {
        for c in p {
            fnv(&mut hp, c.to_bits());
        }
    }
    println!(
        "CASE|{label}|points {}|steiner {}|tets {}|tet_hash {ht:016x}|point_hash {hp:016x}|min_ratio {:e} {:016x}|mean_ratio {:e} {:016x}|min_dihedral {:e}|max_re {:e}",
        m.points.len(),
        m.stats.n_steiner,
        m.tets.len(),
        m.stats.min_mean_ratio,
        m.stats.min_mean_ratio.to_bits(),
        m.stats.mean_mean_ratio,
        m.stats.mean_mean_ratio.to_bits(),
        m.stats.min_dihedral_deg,
        m.stats.max_radius_edge
    );
    if let Some(dir) = std::env::var_os("S17_DUMP") {
        let mut s = String::new();
        for p in &m.points {
            let _ = writeln!(s, "P {:016x} {:016x} {:016x}", p[0].to_bits(), p[1].to_bits(), p[2].to_bits());
        }
        for t in &m.tets {
            let _ = writeln!(s, "T {} {} {} {}", t[0], t[1], t[2], t[3]);
        }
        let name = label.replace([' ', '(', ')', ',', '/'], "_");
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}.txt")), s).expect("dump");
    }
}

#[test]
#[ignore = "S17 census probe"]
fn s17_probe() {
    let d = TetOptions::default();
    case(
        "ball icosphere(1,4) h0.1",
        &input_of(&surf3::icosphere(1.0, 4), 0),
        &TetOptions { size: SizeSpec::Constant(0.1), ..TetOptions::default() },
    );
    let nan_field = |p: [f64; 3]| if p[2] > 0.5 { f64::NAN } else { 0.08 };
    case(
        "cube(4) NaN/0.08 field",
        &input_of(&surf3::tri_cube(4), 0),
        &TetOptions { size: SizeSpec::Field(&nan_field), ..TetOptions::default() },
    );
    case("cube_with_cavity(4)", &input_of(&surf3::cube_with_cavity(4), 0), &d);
    case(
        "ball icosphere(1,3) gradation 1",
        &input_of(&surf3::icosphere(1.0, 3), 0),
        &TetOptions { gradation: 1.0, ..TetOptions::default() },
    );
    let mut cases: Vec<(u32, u64, f64)> = vec![(12, 7, 0.995)];
    for n in [6u32, 8, 10, 12] {
        for seed in 1..=4u64 {
            for depth in [0.6, 0.9, 0.97] {
                cases.push((n, seed, depth));
            }
        }
    }
    for (n, seed, depth) in cases {
        case(&format!("relief n{n} seed{seed} d{depth}"), &relief_cube(n, seed, depth), &d);
    }
}
