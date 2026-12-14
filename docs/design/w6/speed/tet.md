# W6 speed survey, area TET: the tet route end to end

Base: `fab97be8` (main `b85ec0e3` plus the F9 rulings), release build with `CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`.
Scripts, patches and logs: `docs/design/w6/speed/tet/` (see the last section). Nothing here is committed as code; prototypes are `.patch` files.

## 0. Method, and what the numbers are

- **Workload T (the one every figure below refers to).** The generated 2x2 lattice (`exit-assembly/gen_deck.py 2 0.5`, pitch 1.26, z +-0.5,
  one guide tube), `mesh.default_size(function: "thickness", params: {k: 0.25, tol: 0.00035, h_max: 0.65})`, `mesh.auto(strategy: "tet")`,
  `mesh.run`, then `mesh.validate`, `mesh.quality(profile: "openfoam")`, `mesh.to_poly`, validate and quality of the poly mesh, and six
  `session.export` calls (vtu, exo, smsh for the tet mesh and for the poly mesh). Script: `mkscripts.py` -> `s6_export.smesh`.
  Result: 549,078 tets (hashes `82297f21f1412469 ecd13e849e28d90a`, the same on every variant below), 134,187 poly cells.
- **Machine: this laptop (Apple silicon, arm64), not the Colab Xeon of the baseline.** Load average was 60 to 190 on 10 cores for the whole
  survey, so wall time is useless and even user CPU seconds moved by up to 30 % between identical runs (mesh.auto of the same binary: 20.9 s
  and 28.3 s). I therefore read two things: (a) shares of busy samples from macOS `sample` (5 ms, one run, 1 thread, 20,591 busy samples =
  103 s), and (b) for A/B of a change, **instructions retired and cycles from `/usr/bin/time -l`**, which do not move with load. The
  absolute CPU seconds below are Mac seconds (about 1.6x faster than the Xeon per the 100 s baseline for the 59 s of auto + run here), so use
  the shares and the factors, not the seconds, when planning against the Colab numbers.
- **Per-op CPU (1 thread) comes from a throwaway patch** (`instrumentation.patch`: `getrusage` around every op, query and session command in
  `sm-lang/src/interp.rs`; per-volume `TetStats.stage_ms` written to a file in `sm-scheme-tet/src/scheme.rs`). Per-volume lines go to a
  file because an `eprintln!` inside `TetVolume::generate` deadlocked the process (see section 5).
- Ranking is by measured gain = share x measured factor. In-flight W6-2 items (plan reuse, size field built once, parallel edge goals,
  passed faces kept, interval solver, swept estimate, wedge strategy, instancing design) are not re-proposed. Note for reading shares:
  plan reuse will remove one of the two identical meshing passes (auto, then run), which leaves every share *of the remaining mesh
  work* unchanged (both passes do the same work) but makes meshing a smaller part of the whole pipeline.

## 1. Findings, ranked by measured gain

Share = share of the 103 busy CPU s of workload T at 1 thread (sample), unless stated. "Factor" = measured on workload T, 1 thread,
by throwaway prototype unless marked estimate. Owner = crate; none of these touches a frozen contract (`crates/*-api`).

| # | Finding | Measured share (CPU s, % of run) | Change | Factor | Output | Owner / size |
|---|---|---|---|---|---|---|
| 1 | `mean_ratio` calls a software `pow` (`fm_powf(2/3)`) in every quality evaluation of the optimizer | 2,467 samples = 12.3 s = **12.0 %** (self time of libm `pow`); 98 % of it called from `mean_ratio` in `smooth_vertex` (54 %), `plan_edge_removal` (25 %), `flip_optimize` (10 %) | `x^(2/3)` as `cbrt(x)^2` (`fm_cbrt` exists in `sm-fmath`) | **prototype:** instructions -10.9 %, cycles -22.8 %, user CPU 62.8 -> 49.3 s on auto + run (1.27x) | hashes equal on T; mean ratio changes by ulps, so **pins may move** elsewhere (not run) | `sm-scheme-tet` `geom.rs:128`; 2 h + a pin run |
| 2 | `trimesh` smoothing and `min_angle` ask the size field for a size they throw away | `cdt::optimize` = 1,209 samples = 6.0 s = **5.9 %**, of which 1,174 (**5.7 %**) inside `SizeField::size`; `min_angle` another 0.3 % | `Cdt::smooth_sweep` and `min_angle` use only `sin_min`/`cos_min`, which do not depend on `h`: add `measure_angles` that skips `g.size(centroid)` | **prototype:** instructions -14.2 %, cycles -10.7 % on auto + run; mesh.auto CPU 31.4 -> 27.8 s (-11.5 %) | **bit-identical** by construction (angles do not use `h`; the metric branch never queried it); hashes equal on T | `sm-scheme-tri` `cdt/optimize.rs:89-90`, `cdt/refine.rs:90`, `refine.rs:173`; 1 h |
| 3 | `mesh.to_poly` is half serial; `polydata::build` computes every slot path twice and serially | `to_poly` 20.8 s = **21.5 %** of the pipeline; 2,107 of its 3,751 samples are outside rayon (`dualize`: `build` 1,932 = 9.4 %, `slot_path` alone 1,364 = **6.6 %**, the rest of `dualize` 151 = 0.7 %) | (a) call `slot_path` once and keep the path (`polydata.rs:118` and `:439`); (b) compute the paths in a rayon pass into a CSR, then number points serially | (a) **prototype** on the z 0.2 deck: instructions -3.0 % of the whole script (191.3 G -> 185.6 G); to_poly CPU 7.57 -> 6.47 s, noisy; (b) **estimate** 1.7x on to_poly wall at 8 threads (serial part 9.7 s -> about 3 s; baseline shows to_poly scales only 2x on 8 threads: 41 s -> 21 s) | bit-identical (same paths, same order) | `sm-poly`; (a) 1 h, (b) 0.5 day |
| 4 | Size field in the tet refiner: one query per new tet in `Refiner::badness` | 1,376 samples = 6.9 s = **6.7 %** (`SizeField&Refiner::size_at`); `Graded::query` 4.9 % self, `Local::min_with` 3.7 %, `PlanarThin::at` 1.5 %, `Both::size` 1.7 %, libm acos/sincos/atan2 3.3 % self (callers not checked) | no memo (see below: only 7.6 % of queries repeat); cheaper query inside `sm-sizing` (kd-tree walk, feature loop) | **estimate** 1.3x on the query (about -2 % of run); unmeasured | bit-identical if the query stays exact | `sm-sizing`; days. Overlaps the in-flight "queries indexed" work |
| 5 | Optimizer flip sweeps rescan every tet below the threshold on every sweep, serially | `flip_optimize` 2,501 samples = 12.1 % inclusive (sequential by nature; includes its share of finding 1) | worklist of tets touched by the last flip instead of a full sweep | **estimate** 1.3x on this part (about -3 % of run) | **pins move** (flip order changes) | `sm-scheme-tet` `optimize.rs:36`; 1 day |
| 6 | Poly validate, quality, info and the per-op state hash recompute `topology_hash`/`connectivity_hash` and validate serially | poly validate 3.86 s + quality 2.04 s + info 0.81 s = 6.7 s = **6.9 %**; of the `sm_mesh_api` busy samples 1,587 of 2,885 are outside rayon (`validate::validate` 510, `topology_hash` 297, `validate_geometry` 177, `compute_geometry_cache` 168); `topology_hash` is called from the mesh layer, `mesh.info` and validate on the same immutable mesh (433 samples = 2.1 %) | cache the hashes on the immutable mesh; run `validate`'s per-cell passes on rayon | **estimate** 1.5x on this group (about -2.5 % of run, more wall at 8 threads) | bit-identical | `sm-mesh-api`/`sm-mesh`, `sm-diag`; 0.5 day |
| 7 | Exports: SHA-256 of the file is a separate pass after the write, in software on this arm64 build | `finish_file` -> SHA-256 689 samples = 3.4 s = **3.3 %**; exports total 8.2 s = 8.4 % | hash while writing (or on a second thread), or enable the `sha2` asm backend on aarch64 | **estimate** -2.5 % of run on this Mac. On x86 with SHA-NI the `sha2` crate should hash several times faster (not measured), so this one is probably Mac-only | bit-identical | `sm-server` `host.rs:645`; 2 h |
| 8 | Filed as **negative**: skipping smoother attempts whose star did not move | 651,211 attempts, 41,639 skippable (6.4 %) | dirty tracking in `smooth_with` | **prototype:** instructions -1.6 % | bit-identical | not worth doing |
| 9 | Filed as **negative**: memoizing size queries inside the tet volume | 2,209,738 queries, 2,042,733 distinct per volume (7.6 % repeat) | cache | not worth doing | | |

Combined prototype of 1 + 2 (workload T, auto + run, 1 thread): instructions 374.8 G -> 280.8 G (-25.1 %), cycles 136.8 G -> 90.7 G
(-33.7 %, 1.51x), same hashes. Findings 3 to 7 act on the rest of the pipeline (to_poly, validate, quality, export: 47 s of the 97 s).

Not in the table because **unmeasured** (ranked last, nominated by reading): see section 4.

## 2. Where the time goes (1 thread, workload T)

Per op, user + system CPU from `getrusage` (Mac seconds; `data/prof_ops_t1.txt`):

| op | CPU s | % of 97.0 | per million cells |
|---|---|---|---|
| `mesh.auto` (dry run: plan, curves, surfaces, volumes) | 28.3 | 29.2 | |
| `mesh.run` (the same work again) | 31.1 | 32.1 | 56.6 s per M tets, both passes together 108 s |
| `mesh.info` (tet) | 0.27 | 0.3 | 0.5 s |
| `mesh.validate` (tet, 549k) | 1.09 | 1.1 | 2.0 s |
| `mesh.quality` (tet) | 0.52 | 0.5 | 0.9 s |
| `mesh.to_poly` (549k tets -> 134k poly) | 20.8 | 21.5 | 37.9 s per M input tets |
| `mesh.info` (poly) | 0.81 | 0.8 | 6.0 s per M poly cells |
| `mesh.validate` (poly) | 3.86 | 4.0 | 28.8 s per M poly cells |
| `mesh.quality` (poly) | 2.04 | 2.1 | 15.2 s per M poly cells |
| export tet: vtu / exo / smsh | 0.14 / 0.07 / 1.69 | 0.1 / 0.1 / 1.7 | 0.26 / 0.13 / 3.1 s per M tets (files 25.7 / 13.4 / 186.6 MB) |
| export poly: vtu / exo / smsh | 1.06 / 0.75 / 4.46 | 1.1 / 0.8 / 4.6 | 7.9 / 5.6 / 33.2 s per M poly cells (files 172.3 / 167.9 / 493.7 MB) |

The poly `.smsh` is 493 MB for 134k cells (3.7 kB per cell) and 2.7x the size of the tet `.smsh`; it is the one export that is clearly
expensive per cell. Its size, not only its speed, is worth a look by the format owner (unmeasured: what is in it).

**Inside the tet mesher** (`TetStats.stage_ms`, 30 volume calls = 15 volumes x 2 passes, 1,098,156 tets; `data/prof_tet_volumes_t1.txt`):
validate 0.2 %, Delaunay 5.3 %, boundary recovery + classify 2.8 %, refinement 21.1 %, **optimization 67.1 %** of `tetrahedralize` time.
So insertion, point location and boundary recovery are not where the time is (no Delaunay insertion or point-location frame is among the top 25 self frames); the optimizer is, and inside it the quality function (finding 1). Inclusive sample shares of the whole run: `sm-scheme-tet`
52.1 % (`flip_optimize` 12.1 %, `smooth_vertex` 13.4 %, `respace_vertex` 8.7 %, refine 10.8 %), `sm-scheme-tri` 7.2 %, `sm-poly` 18.2 %,
`sm_mesh_api` (validate/hash) 14.0 %, `sm-meshio` 3.6 %, `sm-quality` 3.0 %, planner 0.7 %, SHA-256 3.8 %.

**Surface wave.** `trimesh` is 7.2 % of this run; 96 % of that (1,426 of 1,489 samples) is inside `SizeField::size`, 82 % of it called from
`cdt::optimize` where the size is discarded (finding 2). On decks with thin z (the profile-lattice decks) the surface wave is a larger
share and this finding is worth proportionally more; not measured here.

## 3. What is serial

From the 1-thread sample, busy samples with no `rayon_core` frame in the stack: 4,938 of 20,591 = **24 %** (24.7 s). By area:

| area | serial CPU s | where |
|---|---|---|
| `to_poly` `dualize` | 10.4 | `polydata::build` 9.7 s (slot paths 6.8 s) and the commit into `MeshBuilder` |
| poly + tet validate, info, hashes (overlaps the `to_poly` row by the builder calls, about 1.2 s) | 7.9 | `validate::validate` 2.6, `topology_hash` 1.5, `validate_geometry` 0.9, `compute_geometry_cache` 0.8, per-op state hash |
| export: SHA-256 of the file | 3.4 | one pass over the whole file after the write |
| vtu writer | 1.0 | `write_to` with a counting writer |
| `mesh.auto` and `mesh.run` | about 2.9 (5 % of their 59.4 s) | planner 0.7 s (in flight), merge of patches into the builder |

Inside `mesh.auto` and `mesh.run` everything else is under rayon, but one job per volume or per face: the largest tet volume costs 5.3 s of a
34 s pass (15 volumes), so the volume wave cannot go beyond about 6.4x however many threads; at 4 cores (the baseline's 3.35x on 4 cores, 100 s
-> 30 s) the limit is cores, not the tail. The baseline's "about 9 % serial" for the meshing run agrees with the 5 % here plus the tail;
the serial 24 % of the whole pipeline is almost all to_poly, validate and export, which a mesh-only run never reaches.

## 4. Unmeasured nominations (ranked last)

1. `respace_vertex`: 8.7 % inclusive, of which the size field (`Meter::respace_target`, `Meter::r`) and `Guard` nearest-triangle search
   (`dist2_point_tri` 2.9 % self) are part; every vertex is retried in each of 3 passes. No A/B run.
2. `smooth_with`: 12 + 8 + 8 + 8 passes of Jacobi smoothing, colour classes run on rayon but `base = local_min(x)` is recomputed per vertex per
   pass instead of read from a per-tet quality array (finding 8 shows skipping whole attempts does little; caching `base` is smaller still).
3. `sm-meshio` vtu writer is serial (1.0 s here) and `.smsh` poly is 493 MB (what is in it).
4. `mesh.quality` poly 2.0 s: `sm-quality` is 3.0 % in total; 605 of 612 samples are already under rayon.
5. The sizing queries of finding 4 beyond what W6-2 indexes.
6. `RAYON` nesting: the optimizer's colour-class `par_iter` runs inside a volume job; with 15 volumes on 8 threads the inner and outer
   levels compete. Not measured (needs a quiet 8-thread machine).

## 5. What I could not measure

- **8-thread and 4-core numbers.** The one Colab job (`20261214-121846-w6s-tet-prof`) produced nothing but the build log: my instrumentation
  put an `eprintln!` inside `TetVolume::generate`, a rayon worker, and the run hung there (`sample` showed all workers waiting on a stdio
  mutex) until the 50 minute cap. A second job with the instrumentation fixed (file output, per-step timeouts) was refused by the permission
  classifier, because the brief allows one job per agent, so I did not ask for an exception and measured locally. Consequences: no scaling table,
  no 8-thread sample of the serial fraction (section 3 is derived from a 1-thread sample), and no Xeon numbers for the factors.
  The factors in section 1 are from instructions retired and cycles on Apple silicon; cycles gain (finding 1: 1.3x) is machine-dependent
  because `pow` latency differs; the instruction gain is the portable figure (-10.9 %).
- **Pins.** No variant was run against the pins (`docs/design/w6/pins.md`); only the workload T hashes were compared (equal for the prototypes of findings 1, 2 and 8; finding 3 compared the poly cell count only; 5 was not prototyped).
- **Per-op figures at 8 threads and per-volume imbalance at 8 threads.**
- The 17x17 and BEAVRS tet routes: out of the 2x2 workload, not run.
- The sample is one 1-thread run of 103 s of busy time; shares under about 1 % are within sampling noise.
- `sample` attribution uses mangled names; patterns such as `6refine` match both the tet and the triangle refiner, so inclusive shares for
  generic names were checked against the caller listing (`callers.py`) before use.

## 6. Files

`docs/design/w6/speed/tet/`: `mkscripts.py` (cumulative scripts), `run.sh` (one run with per-op CPU and the sampler), `ab.sh` (paired A/B on
instructions retired), `sampan.py`, `callers.py`, `serial.py` (sample analysis), `colab.sh` (the Colab driver of the failed job; kept for the
retry), `instrumentation.patch`, `prototypes/proto_{cbrt,tri,slot,skip}.patch` (throwaway, never applied to the tree), `data/` (op CPU, per-volume
stage times, counters, A/B logs). The full 5 MB sample is in the scratchpad (`w6s-tet-s6_export_t1.sample.txt`).
