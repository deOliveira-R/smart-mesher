//! Round 4 (ruling INT-7): the spacing statistic, the quality floor as located diagnostics, and
//! bounded work on tiled relief. Counters, not wall clock; timings are in `#[ignore]` records.

use crate::common;
use common::*;
use sm_scheme_tet::{MIN_DIHEDRAL_DEG, MIN_MEAN_RATIO, QualityMetric, SurfaceInput, TetMesh, TetOptions, tetrahedralize};
use sm_testkit::surf3::{self, SplitMix64};
use std::time::Instant;

fn mesh(inp: &SurfaceInput, label: &str) -> TetMesh {
    let m = tetrahedralize(inp, &TetOptions::default()).unwrap_or_else(|e| panic!("{label}: {e}"));
    check_boundary(&m, &inp.tris).unwrap_or_else(|e| panic!("{label}: {e}"));
    assert!(all_exact_positive(&m), "{label}: non-positive tet");
    m
}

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

/// The in-crate statistic agrees with an independent implementation (bucket grid, brute-force
/// nearest triangle) on meshes with interior points.
#[test]
fn spacing_stats_match_an_independent_measure() {
    let cases = [
        ("cube 6", input_of(&surf3::tri_cube(6), 0)),
        ("ico", input_of(&surf3::icosphere(1.0, 2), 0)),
        ("relief n6", relief_cube(6, 2, 0.9)),
    ];
    for (label, inp) in &cases {
        let m = mesh(inp, label);
        let s = m.stats.spacing;
        let r = spacing_r(&m, inp);
        let (c, mean, sd, p01, min) = r_summary(&r);
        eprintln!("{label}: r n={c} mean={mean:.4} sd={sd:.4} p01={p01:.4} min={min:.4}; in-crate {s:?}");
        assert_eq!(s.count, c, "{label}");
        assert_eq!(s.count, m.stats.n_steiner, "{label}");
        assert!(c > 0, "{label}: no interior points to measure");
        for (name, a, b) in [("mean", s.mean, mean), ("sd", s.std_dev, sd), ("p01", s.p01, p01), ("min", s.min, min)] {
            assert!((a - b).abs() <= 1e-9, "{label}: {name} {a} vs {b}");
        }
        assert!(s.min <= s.p01 && s.p01 <= s.mean + 1e-12 && s.mean <= s.cap + 1e-12, "{label}: order {s:?}");
        assert!((s.target - sm_scheme_tet::TARGET_R).abs() < 1e-15);
        assert!(s.rms_dev >= 0.0 && s.rms_dev.is_finite());
    }
}

/// No interior points: all-zero statistic.
#[test]
fn spacing_stats_without_steiner_points_are_zero() {
    let inp = SurfaceInput {
        points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        tris: vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]],
    };
    let m = mesh(&inp, "single tet");
    assert_eq!(m.stats.n_steiner, 0);
    assert_eq!(m.stats.spacing.count, 0);
    assert_eq!(m.stats.spacing.mean, 0.0);
    assert_eq!(m.stats.n_quality_violations, 0);
    assert!(m.stats.quality_diagnostics.is_empty());
}

/// A clean mesh has no quality violation; a hard relief mesh has located ones, worst first.
#[test]
fn quality_floor_violations_are_located_and_sorted() {
    let clean = mesh(&input_of(&surf3::icosphere(1.0, 2), 0), "ico");
    assert_eq!(clean.stats.n_quality_violations, 0, "{:?}", clean.stats.quality_diagnostics.first());
    let inp = relief_cube(6, 3, 0.9);
    let m = mesh(&inp, "relief n6 seed3 d0.9");
    let st = &m.stats;
    assert!(st.n_quality_violations > 0, "min dihedral {}", st.min_dihedral_deg);
    assert!(!st.quality_diagnostics.is_empty());
    assert!(st.quality_diagnostics.len() <= st.n_quality_violations);
    let lo = [0.0; 3];
    let hi = [1.0; 3];
    for d in &st.quality_diagnostics {
        assert!(d.value < d.threshold, "{d:?}");
        let want = match d.metric {
            QualityMetric::MinDihedral => MIN_DIHEDRAL_DEG,
            QualityMetric::MeanRatio => MIN_MEAN_RATIO,
        };
        assert_eq!(d.threshold, want);
        assert!(!d.triangles.is_empty() && d.triangles.len() <= 6, "{d:?}");
        assert!(d.triangles.windows(2).all(|w| w[0] < w[1]), "ids sorted and distinct: {d:?}");
        assert!(d.triangles.iter().all(|&t| (t as usize) < inp.tris.len()), "{d:?}");
        assert!((0..3).all(|k| d.position[k] >= lo[k] && d.position[k] <= hi[k]), "{d:?}");
        // The listed triangles are near the position (a few local sizes).
        let near = d.triangles.iter().map(|&t| {
            let [a, b, c] = inp.tris[t as usize].map(|i| inp.points[i as usize]);
            point_tri_dist(d.position, a, b, c)
        });
        assert!(near.fold(f64::INFINITY, f64::min) < 1.0, "{d:?}");
    }
    // Worst first within each metric; the very worst dihedral is the mesh minimum.
    for metric in [QualityMetric::MinDihedral, QualityMetric::MeanRatio] {
        let v: Vec<f64> = st.quality_diagnostics.iter().filter(|d| d.metric == metric).map(|d| d.value).collect();
        assert!(v.windows(2).all(|w| w[0] <= w[1]), "{metric:?} not sorted: {v:?}");
    }
    let worst =
        st.quality_diagnostics.iter().filter(|d| d.metric == QualityMetric::MinDihedral).map(|d| d.value).fold(f64::INFINITY, f64::min);
    assert!((worst - st.min_dihedral_deg).abs() < 1e-9, "{worst} vs {}", st.min_dihedral_deg);
}

/// Triangle ids in the diagnostics are the caller's: listing the input triangles in another
/// order changes the ids, but each id still names the same triangle (owner), and everything
/// else is unchanged.
#[test]
fn diagnostic_triangle_ids_follow_the_callers_order() {
    let inp = relief_cube(6, 2, 0.9);
    let a = mesh(&inp, "ordered");
    // Reverse the triangle list.
    let rev = SurfaceInput { points: inp.points.clone(), tris: inp.tris.iter().rev().copied().collect() };
    let b = mesh(&rev, "reversed");
    let nt = inp.tris.len() as u32;
    assert_eq!(a.tets, b.tets);
    assert_eq!(a.stats.quality_diagnostics.len(), b.stats.quality_diagnostics.len());
    for (x, y) in a.stats.quality_diagnostics.iter().zip(&b.stats.quality_diagnostics) {
        assert_eq!(x.position.map(f64::to_bits), y.position.map(f64::to_bits));
        assert_eq!(x.value.to_bits(), y.value.to_bits());
        let tris_of = |ids: &[u32], from: &SurfaceInput| -> Vec<[u32; 3]> {
            let mut v: Vec<[u32; 3]> = ids.iter().map(|&i| sm_scheme_tet_canon(from.tris[i as usize])).collect();
            v.sort_unstable();
            v
        };
        assert_eq!(tris_of(&x.triangles, &inp), tris_of(&y.triangles, &rev));
        assert!(y.triangles.iter().all(|&t| t < nt));
    }
}

fn sm_scheme_tet_canon(t: [u32; 3]) -> [u32; 3] {
    let r = (0..3).min_by_key(|&i| t[i]).unwrap();
    [t[r], t[(r + 1) % 3], t[(r + 2) % 3]]
}

/// Bit-identical statistics (spacing and diagnostics included) over runs and thread counts.
#[test]
fn int7_statistics_are_deterministic() {
    let inp = relief_cube(6, 2, 0.9);
    let h = sm_testkit::determinism::check(2, 4, |threads| {
        rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap().install(|| {
            use core::hash::Hasher;
            let m = tetrahedralize(&inp, &TetOptions::default()).unwrap();
            let mut h = sm_testkit::determinism::Fnv::default();
            let s = &m.stats;
            for x in [s.spacing.mean, s.spacing.std_dev, s.spacing.p01, s.spacing.min, s.spacing.rms_dev] {
                h.write(&x.to_bits().to_le_bytes());
            }
            h.write(&(s.n_quality_violations as u64).to_le_bytes());
            for d in &s.quality_diagnostics {
                for c in d.position {
                    h.write(&c.to_bits().to_le_bytes());
                }
                h.write(&d.value.to_bits().to_le_bytes());
                for t in &d.triangles {
                    h.write(&t.to_le_bytes());
                }
            }
            h.write(&(s.n_removal_deferred as u64).to_le_bytes());
            h.finish()
        })
    })
    .unwrap_or_else(|e| panic!("int7 statistics: {e}"));
    assert_ne!(h, 0);
}

/// Tiled relief (`(n/8)^2` hard patches on the top face): the work counters per input triangle
/// stay bounded as the mesh grows (review round 4; the patches are independent, so the work per
/// triangle must not depend on how many there are).
#[test]
fn tiled_relief_work_per_triangle_is_bounded() {
    let mut per_tri: Vec<(f64, f64)> = Vec::new();
    // Debug builds are slow (n = 32 takes minutes unoptimized): they run n = 16 and 24 (4 and 9
    // patches); release runs n = 16 and 32 (4 and 16 patches).
    let sizes = if cfg!(debug_assertions) { [16u32, 24] } else { [16u32, 32] };
    for n in sizes {
        let inp = tiled_cube(n, 8, 2, 0.9);
        let t = Instant::now();
        let m = mesh(&inp, &format!("tiled n{n}"));
        let st = &m.stats;
        let tris = inp.tris.len() as f64;
        eprintln!(
            "tiled n{n}: {} tris, {:.2}s, boundary Steiner {}, updates {}, flips {}, deferred {}, rebuilds {}, steiner {}, min dihedral {:.3}",
            inp.tris.len(),
            t.elapsed().as_secs_f64(),
            st.n_boundary_steiner,
            st.n_constraint_updates,
            st.flips,
            st.n_removal_deferred,
            st.n_lookup_rebuilds,
            st.n_steiner,
            st.min_dihedral_deg
        );
        assert!(st.n_boundary_steiner > 0, "tiled n{n}: complete recovery did not run");
        assert_eq!(st.n_lookup_rebuilds, 0, "tiled n{n}");
        // Round 5: no whole-build restart (a restart repeats all the recovery and is the cause of
        // the n = 64 cliff, see DESIGN.md); the discarded work is zero with it.
        assert_eq!((st.n_recovery_restarts, st.n_boundary_steiner_discarded), (0, 0), "tiled n{n}");
        assert!(st.n_constraint_updates as f64 <= 7.0 * tris + 64.0 * st.n_boundary_steiner as f64, "tiled n{n}");
        per_tri.push((st.n_constraint_updates as f64 / tris, st.flips as f64 / tris));
    }
    // 2.25 .. 4 times the triangles and patches: per-triangle work within 25 % for constraint
    // updates and 50 % for flips.
    assert!(per_tri[1].0 <= 1.25 * per_tri[0].0, "updates per triangle {per_tri:?}");
    assert!(per_tri[1].1 <= 1.5 * per_tri[0].1 + 0.05, "flips per triangle {per_tri:?}");
}

/// The 64 x 64 tiled relief (64 hard patches): complete boundary recovery tiles every triangle
/// at once, with no whole-build restart (a restart flooded the triangulation with hint points,
/// 2 643 temporary boundary points and 28 s at the time). Work counters, not wall clock; release
/// builds only (debug takes hours).
#[test]
#[cfg_attr(debug_assertions, ignore = "release only")]
fn tiled_relief_n64_recovers_without_restarts() {
    let inp = tiled_cube(64, 8, 2, 0.9);
    let m = mesh(&inp, "tiled n64");
    let st = &m.stats;
    eprintln!(
        "tiled n64: boundary Steiner {}, restarts {}, hole rounds {}",
        st.n_boundary_steiner, st.n_recovery_restarts, st.n_facet_hole_rounds
    );
    assert_eq!((st.n_recovery_restarts, st.n_boundary_steiner_discarded), (0, 0));
    assert!(st.n_facet_hole_rounds > 0, "the hole-triangle stage was not reached: the test no longer guards the cliff");
    assert!(st.n_boundary_steiner > 0 && st.n_boundary_steiner < 1000, "{}", st.n_boundary_steiner);
    assert_eq!(st.n_lookup_rebuilds, 0);
}

/// Ring vertices `(cos a, sin a)` for `a = TAU * i / 3 + rot` with `rot` = 0 or 20 degrees, as
/// bit patterns: libm `cos` differs by one ulp between macOS and glibc (cos(TAU/3)), which flips
/// whether the k = 3 tower restarts. Pinned bits give every platform the same input.
const RING_BITS: [[(u64, u64); 3]; 2] = [
    [
        (0x3FF0_0000_0000_0000, 0x0000_0000_0000_0000),
        (0xBFDF_FFFF_FFFF_FFFD, 0x3FEB_B67A_E858_4CAB),
        (0xBFE0_0000_0000_0004, 0xBFEB_B67A_E858_4CA8),
    ],
    [
        (0x3FEE_11F6_4252_2D1C, 0x3FD5_E3A8_748A_0BF5),
        (0xBFE8_836F_A2CF_5038, 0x3FE4_91B7_523C_161E),
        (0xBFC6_3A1A_7E0B_73A8, 0xBFEF_838B_8C81_1C16),
    ],
];

/// Stacked twisted prisms (ring `k` at height `z`, rotated by `rot` degrees, 0 or 20): the towers
/// need interior points, so their builds restart with a pocket point and hints.
fn tower(rings: &[(f64, f64)]) -> SurfaceInput {
    let mut points = Vec::new();
    for &(z, rot) in rings {
        let ring = if rot == 0.0 {
            &RING_BITS[0]
        } else {
            assert_eq!(rot, 20.0);
            &RING_BITS[1]
        };
        for &(c, s) in ring {
            points.push([f64::from_bits(c), f64::from_bits(s), z]);
        }
    }
    let top = 3 * (rings.len() as u32 - 1);
    let mut tris: Vec<[u32; 3]> = vec![[0, 2, 1], [top, top + 1, top + 2]];
    for l in 0..rings.len() as u32 - 1 {
        let (lo, hi) = (3 * l, 3 * l + 3);
        for i in 0..3u32 {
            let j = (i + 1) % 3;
            tris.push([lo + i, lo + j, hi + j]);
            tris.push([lo + i, hi + j, hi + i]);
        }
    }
    SurfaceInput { points, tris }
}

/// Alternating twisted towers of `k` rings (twist 20 degrees): each restarts once with a few
/// to a few dozen hint candidates (measured 8, 15, 29 for k = 3, 6, 8).
fn alt_tower(k: usize) -> SurfaceInput {
    let rings: Vec<(f64, f64)> = (0..k).map(|i| (0.3 * i as f64, if i % 2 == 1 { 20.0 } else { 0.0 })).collect();
    tower(&rings)
}

/// Hint index (restart hint selection through `BTreeSet`s of coordinates): work counters, not
/// wall clock. The lookups are counted inside the sets (`contains` and `insert`), so a linear
/// scan in place of the index leaves them below one per candidate. Every case must restart, with
/// strictly more candidates as the tower grows, and the lookups per candidate stay within a
/// fixed band (one query plus at most one insertion, so about 2) at every size: O(1) index
/// operations per candidate.
#[test]
fn restart_hint_index_work_is_linear_in_candidates() {
    let mut per_cand = Vec::new();
    let mut cands = Vec::new();
    for k in [3usize, 6, 8] {
        let name = format!("tower k{k}");
        let m = mesh(&alt_tower(k), &name);
        let st = &m.stats;
        eprintln!("{name}: restarts {}, hint candidates {}, lookups {}", st.n_recovery_restarts, st.n_hint_candidates, st.n_hint_lookups);
        assert!(st.n_recovery_restarts > 0 && st.n_hint_candidates > 0, "{name}: no restart, the hint index is not exercised");
        // Each candidate is queried once; at most one insertion each; one per fallback point.
        assert!(st.n_hint_lookups >= st.n_hint_candidates, "{name}: index bypassed ({} lookups)", st.n_hint_lookups);
        assert!(st.n_hint_lookups <= 2 * st.n_hint_candidates + st.n_recovery_restarts as u64, "{name}: {} lookups", st.n_hint_lookups);
        per_cand.push(st.n_hint_lookups as f64 / st.n_hint_candidates as f64);
        cands.push(st.n_hint_candidates);
    }
    assert_eq!(per_cand.len(), 3);
    assert!(cands.windows(2).all(|w| w[0] < w[1]), "candidate counts must grow with the tower: {cands:?}");
    let (lo, hi) = per_cand.iter().fold((f64::INFINITY, 0.0f64), |(l, h), &x| (l.min(x), h.max(x)));
    assert!(hi - lo <= 0.25, "lookups per candidate changed with size: {per_cand:?}");
}

/// Release timings of tiled relief (record only): `n = 16 .. 64`.
#[test]
#[ignore = "performance record"]
fn record_tiled_relief() {
    let ns: Vec<u32> =
        std::env::var("TILED_N").map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_else(|_| vec![16, 32, 48, 64]);
    for n in ns {
        let inp = tiled_cube(n, 8, 2, 0.9);
        let t = Instant::now();
        let m = mesh(&inp, &format!("tiled n{n}"));
        let s = t.elapsed().as_secs_f64();
        let st = &m.stats;
        let sp = st.spacing;
        eprintln!(
            "tiled n{n}: {} tris, {} tets in {s:.2} s; stage ms {:?}; temporary boundary {} (+{} discarded in {} restarts); updates {}; flips {}; deferred {}; r mean {:.3} sd {:.3} p01 {:.3} min {:.3}; min dihedral {:.3}; {} quality violations; S4 {} violations (worst {:.4})",
            inp.tris.len(),
            m.tets.len(),
            st.stage_ms.map(|x| x.round()),
            st.n_boundary_steiner,
            st.n_boundary_steiner_discarded,
            st.n_recovery_restarts,
            st.n_constraint_updates,
            st.flips,
            st.n_removal_deferred,
            sp.mean,
            sp.std_dev,
            sp.p01,
            sp.min,
            st.min_dihedral_deg,
            st.n_quality_violations,
            st.n_s4_violations,
            st.worst_s4_margin
        );
    }
}
