# W6 speed survey, area HEX: the hex and wedge routes at full height

Base `fab97be8` (main `b85ec0e3` plus the rulings). Workloads: the lattice decks of `exit-assembly/` (mini 3x3 from the corpus, generated N x N
with `gen_deck.py`, the real `openmc-assembly-17x17`), scripts `size_thick_z.txt` (hex) and `size_thick_z_wedge.txt` (wedge), strategy
`default`, then the `post.txt` tail (`mesh.run`, `mesh.info`, `mesh.validate`, `mesh.quality`, CAD volumes). Rule F8 item 4: every finding below has a
measured share on a named workload; things I could only read are in section 4 as `unmeasured`.

## 0. Method

- Release build with `CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`. Three binaries, all in the scratchpad, all built from this tree: the stock binary;
  the instrumented binary (thread-CPU spans, counters; **numbers are thread CPU seconds from `clock_gettime(CLOCK_THREAD_CPUTIME_ID)`, so they do not
  depend on load, but they move +-20 % with the machine state**); the prototype binary (instrumentation plus the changes of section 3). Instrumentation
  and prototypes are one uncommitted patch, saved as `speed/hex/instrumentation-and-prototypes.patch`; the tree is clean.
- Spans: `prof.rs` (new, `sm-op-api`), planner phases, `edge_size_goal` per edge with the evaluation count, `generate_with` per job and per wave,
  `commit`, size-field builds, per-op totals in `Engine::apply_canonical`. IIA components print their class count and node exhaustion.
  Stage rows below are span sums; "unattributed" is user CPU minus the spans (post-run queries, session hashing, teardown).
- macOS `sample <pid> 600 1` on the stock binary (N5 hex 4 threads, N9 hex 4 threads) and on the real 17x17 while it ran; `sampan.py`, `sampree.py`,
  `selft.py` read the sample files (Rust v0 names shortened). Wall-clock sample shares are only used inside one run; absolute seconds come from spans or `getrusage`.
- Machine: the shared 10-core laptop, load average 70 to 360 (`uptime` in each log). Ratios between binaries were taken in one session, back to back
  (N9 hex: stock 33.5 s, prototype 19.8 s, prototype plus ripple snap 10.8 s user; wall within 10 % of user, load 70 to 100). Everything else is
  `RAYON_NUM_THREADS=1` (so span time is the whole cost) unless it says otherwise. No Colab job was used.
- Logs (scratchpad, `w6s-hex-*.log`): `instr-{mini,n5,n9,n11,n13}-{hex,wedge}-t1`, `instr-n15-auto-t1`, `instr-a17-auto-t1`, `proto-n9-hex-t1`,
  `proto-n9-hex-snap-t1`, `proto-a17-*`, `proto-n5-snap*`, three sample files. Scripts: `runall.sh`, `samp.sh`, `env.sh.example`.
- Pins checked: the prototype with the bit-identical changes prints the same `topology_hash geometry_hash` as the stock binary on mini (`5d85000f4ebca9ec
  0faa4e3816471818`, the pin of `exit-assembly.md` m6a), N5 (`21527858318e713d 1fbbe8977c4b8c78`) and N9 (`1e966efd1b2fff12 c078c10a93086ec7`), at one thread.

## 1. Where the seconds go

### 1.1 Hex route, N9 (81 cells, 447,490 hexes), stock, 1 thread: 36.9 s user (instrumented), 33.5 s (stock binary)

| stage | CPU s | % | what it is |
|---|---:|---:|---|
| edge size goals (`Planner::sizing_constraints`, 2 plans) | 18.77 | 51 | 1,688 integrals of `ds/h` (3.82 M size queries), one thread |
| interval solve (`IiaSolver`, 2 plans) | 5.72 | 15.5 | one component of 261 classes; both searches exhaust the 400k-node budget |
| size-field builds (`mesh.default_size` 1.83, `mesh.auto` 1.81, `mesh.run` 1.62) | 5.26 | 14.3 | three builds of the same field |
| commit into the mesh store (2 passes) + patch merge | 1.65 | 4.5 | serial, fixed order |
| generation jobs: curves 0.04, map 0.07, ogrid 0.24, sweep 0.25 | 0.60 | 1.6 | the only parallel work; 646 face and 646 volume jobs in 4 waves |
| rest of the planner (copy refresh, faces, edges, corners, schedule, sink assembly) | 0.2 | 0.5 | |
| import | 0.09 | 0.2 | |
| unattributed (info, validate, quality, CAD volumes, session hashing, teardown of 840 MB) | 4.6 | 12.5 | the sample puts the queries at 6 % and the exit at about 8 % |

So the hex route is not slow in meshing: the generation jobs are 1.6 % of the run and the whole generate-and-commit stage is 6 %. It is slow in the
plan (66 % with the interval solve) and in the size field (14 %), all single-threaded. With 4 rayon threads the stock binary's main thread is busy
12,558 of 12,936 samples (N5 sample) and each of the 4 workers 331 to 412: 97 % of the run is one thread. This agrees with the baseline (hash and wall equal at 1, 2, 4, 8 threads).

N5: 12.6 s = goals 5.98 (47 %), solve 2.71 (22 %), builds 1.78 (14 %), commit and merge 0.48, jobs 0.19, unattributed 1.4. Mini 3x3: 3.6 s = goals 1.95 (54 %), builds 0.64, solve 0.18.
Goals per plan are linear in pin cells: 0.120, 0.116, 0.129, 0.140 s per cell at N5, N9, N13, N15 (all 1 guide tube).

### 1.2 Wedge route, N9 (894,980 wedges), stock, 1 thread: 58.6 s user

| stage | CPU s | % |
|---|---:|---:|
| edge size goals (2 plans; no interval equations, so the solve is 0.001 s) | 21.04 | 35.9 |
| `trimesh` on the 646 source caps (job sum over both passes) | 20.03 | 34.2 |
| three size-field builds | 5.72 | 9.8 |
| commit (2.49) and merge (0.50) | 2.99 | 5.1 |
| other jobs (map 0.11, equal 0.04, sweep 0.47) | 0.64 | 1.1 |
| post-run queries (prototype binary: info 1.3, validate 3.3, quality plus CAD volumes 1.2) | 5.8 | 9.9 |
| rest | 2.4 | 4.0 |

The wedge route is the only one with real parallel work (34 %). Wave of 233 face jobs at N5, 4 threads, machine loaded: wall 1.09 to 1.32 s for 2.77 to 2.79 s of job CPU, that is
2.1x to 2.5x (job sizes are even: the longest is 2 % of the wave sum, so 10 cores would be job-count limited only above about 50 threads).

### 1.3 Real `openmc-assembly-17x17`, hex, `mesh.auto` only, stock plus instrumentation, class cap lifted, 1 thread: 308 s user

`mesh.auto` ends in the cell-budget refusal after the plan, as in the baseline. The plan is run **six times**: five generation failures (10 `pave` jobs, `Surface:pave` attempts) each
reject one scheme and re-plan the whole problem (`PROFI` shows the interval system growing by 2 rows per replan: 1420, 1422, ... 1430 rows).

| stage | CPU s | % |
|---|---:|---:|
| edge size goals (17,448 calls = 6 x 2,908 edges; 38.7 M size queries) | 228.6 | 74 |
| interval solve (6 solves, 901 classes each, all exhausted) | 45.6 | 15 |
| size-field builds (default_size 6.9, auto 7.0) | 13.9 | 4.5 |
| copy refresh, plan faces, plan edges (nested; 4.4 each, same time counted three times) | 4.4 | 1.4 |
| generation of the failed attempts (pave 4.5, ogrid 2.4, curves 0.4) | 7.3 | 2.4 |
| rest | 8 | 2.6 |

This has the shape of the baseline's 528 s (Colab, plan only): the generated N=15 deck has one guide tube and plans once (55.8 s for the whole `mesh.auto`), the real deck has 25 guide tubes and replans five times.

### 1.4 Scaling, generated decks, hex, 1 thread (per plan unless stated)

| N | cells | goals | solve (classes) | one size-field build | commit of the pass | total user, mesh.auto + run |
|---|---:|---:|---:|---:|---:|---:|
| 5 | 25 | 2.99 | 1.36 (85) | 0.60 | 0.18 | 12.6 |
| 7 | 49 | 6.36 | 2.11 (161) | 1.18 | 0.39 | 24.8 |
| 9 | 81 | 9.39 | 2.86 (261) | 1.81 | 0.62 | 36.9 |
| 11 | 121 | 16.0 | 4.24 (385) | 2.92 | 0.94 | 59.9 |
| 13 | 169 | 21.8 | 5.42 (533) | 4.02 | 1.50 | 82.6 |
| 15 | 225 | 31.5 | 7.54 (705) | 5.42 | (auto only) | 55.8 (auto only) |
| 17 real | 289 | 38.1 | 7.6 (901) | 6.9 to 7.0 | | 308 (auto only, 6 plans) |

What grows faster than the cell count: (1) **the number of plans**, from 1 to 6 on the real deck, which multiplies goals and solve; (2) the planner's copy refresh (`plan.refresh_copies`
0.005, 0.044, 0.24, 0.73 s per plan at N5, N9, N13 and the 17x17: 5.5x for 2.1x the cells from N9 to N13, 3.0x for 1.7x from N13 to the 17x17, exponent 2.1 to 2.3 in cells); it is 1.4 % at 289 cells and the first thing to
dominate at core scale. Goals, builds and commit are linear. The solve is bounded by its node budget, so it grows only 2.6x from N9 to N17 (cost per node rises with the rows).
Memory is 0.84 GB at N9 and 1.66 GB at N13 (hex, 1 thread).

## 2. Why nothing is parallel, and what each loop would give (estimates from section 1; no prototype)

The driver's waves are parallel (`RayonExec`, one rayon task per job) and correct, but on the hex route they hold 0.6 s of 36.9 s. What runs on one thread:

| serial loop | where | N9 hex CPU s | 4 cores | 10 cores |
|---|---|---:|---:|---:|
| edge goals, independent per edge (48 big jobs of 40 ms per plan, the rest 0.2 ms) | `planner.rs:1307` loop, `geom.rs:233` | 18.8 | saves 13.6 s (1.6x on the run) | saves 16.7 s (1.8x) |
| size-field build, per face (`face_width`, `planar_thin`, feature sampling) | `thickness.rs` face loop, `curvature.rs:505` | 5.3 (3 builds) | saves 3.8 s | saves 4.7 s |
| interval solve: one connected component, depth-first branch and bound | `iia.rs:1972` (parallel only across components) | 5.7 | none | none |
| commit and patch merge | `driver.rs:333`, merge loop in `generate_with` | 1.65 | not attempted (builder order is part of the contract) | |
| post-run `mesh.info`, `mesh.validate` | `sm-mesh-api` validate, `sm-diag` | 0.7 hex, 4.6 wedge | wedge saves about 3.4 s | about 4.1 s |

Parallel goals (in flight) alone take N9 hex from 36.9 to 23.3 s at 4 cores and to 20.2 s at 10; add a parallel build and it is 19.5 and 15.5. The wedge route at 4 cores:
58.6 now means 44.1 s with the trimesh wave parallel as it is; parallel goals and builds bring it to 24.8 (2.4x). **Finding F2 below makes the parallel goals nearly moot** (goals 18.8 to 1.4 s on one thread),
so the order of work matters: F2 first, then parallel goals buy about 1 s.

## 3. Findings, ranked by measured gain

Percent of the named workload's run. "Proto" = measured with a throwaway change in the prototype binary. All rows are thread-CPU or user seconds at 1 thread.

| # | finding | workload | measured share | gain, basis | output | owner |
|---|---|---|---|---|---|---|
| F1 | every replan recomputes every edge goal (the goals do not depend on the rejections) | real 17x17 hex, `mesh.auto` | goals 228.6 of 308 s (74 %); 190 s of that is repeat (5 of 6 plans) | 62 % of the run; cache plus F3 to F5 below: 308 s to 63 s (4.9x); cache alone 2.6x by accounting (proto, combined) | bit-identical (same field, same edge) | `sm-scheme-api` (frozen crate, internal state of `Driver`, no signature change) |
| F2 | 18 % of the goals take 90 % of the goal time: the 48 circles of radius 0.418 (the outer gap circle at z = +-10, one per fuel pin and end) need 11,245 evaluations each against 128 to 511 for every other edge | N9 hex; N5 hex; real 17x17 | N5 3.83 of 4.13 s goal time; N9 goals 51 % of the run, 90 % of it in these edges | N9 hex 19.8 s to 10.8 s (1.8x); N5 goals 4.13 to 0.47 s (8.7x), evaluations 1.16 M to 95 k; N9 14.5 to 1.4 s; real 17x17 goals 21.3 to 3.8 s (proto) | field value changes by at most 3.2e-5 cm (9.5e-4 relative) in a thin band; goals about 0.02 intervals; hash equal on mini, N5, N9; not census-checked: pins may move | `sm-sizing` (`thickness.rs`) |
| F3 | `PlanarThin::at` scans all 518 segments of the face polygon on every query (every query reaches the exact loop: 1,157,689 calls, 1,157,689 exact, 5.99e8 segments scanned at N5) | N9 hex | planar term 43 % of main-thread self time on the 17x17 sample, 23 % at N5 | goals 18.8 to 14.5 s (1.3x), N5 5.98 to 4.04; 11.6 % of the N9 run (proto: last-nearest-segment hint, block boxes, bit-identical) | bit-identical (hash equal) | `sm-sizing` |
| F4 | `classify_point_on_face` re-samples the whole face boundary for every call; the size-field build calls it (n+1)^2 times per curved face; `mesh.default_size` also builds the whole field only to validate it | N9 hex | builds 5.26 s (14.3 %) = 3 x 1.8 s; 79 % of a build is the classification | one build 1.81 to 0.40 s (4.5x), N5 0.60 to 0.12 (5x): -4.0 s (11 % of N9) now, -1.4 s (3.8 %) once W6-2 builds once (proto: batch call) | bit-identical (hash equal) | `sm-topo-api` (frozen: new function `classify_points_on_face`, additive), `sm-sizing` |
| F5 | the interval solver converts f64 to u128 with the soft-float `__fixunsdfti` in its inner loop (`key_f`, `Local::lower`) | N9 hex; real 17x17 | 9.3 % of N5 main-thread self time, 5.4 % at N9; IIA 15.5 % of the N9 run, 15 % of the 17x17 | solve N5 2.71 to 1.66 s, N9 5.72 to 3.39 s (1.7x): -6.3 % of the N9 run; 17x17 45.6 to 22.7 s over 6 plans (proto: convert through u64 when it fits) | bit-identical (hash equal) | `sm-sizing` (`iia.rs:118`, `:408`) |
| F6 | `mesh.validate` and `mesh.info` are single-threaded | N9 wedge | info 1.3 s, validate 3.3 s = 7.8 % of the run; hex N9 below 1.5 s | about 3.4 s at 4 cores (estimate, no prototype) | bit-identical if order-independent | `sm-mesh-api` validate (frozen crate), `sm-diag` |
| F7 | every lattice component exhausts its 400k-node budget in the interval solver and returns the polished heuristic answer; the budget is paid per plan | N5, N9, 17x17 (all `exhausted true`) | solve 15.5 % of N9, 15 % of 17x17 | N5 solve 2.5 s at 400k nodes, 0.7 at 100k, 0.17 at 20k, 0.06 at 2k (proto: `SM_PROF_IIA_NODES`) | **pins move** (N5 hash differs at every budget below 400k; cells equal at 142,050) | `sm-sizing`; needs a ruling |
| F8 | the copy-class refresh in the planner grows as cells^2 | 17x17 plan | 4.4 s of 308 (1.4 %) at 289 cells; 0.73 s per plan against 0.044 at N9 | not prototyped; at 4 times the cells about 16x | bit-identical if done as an index | `sm-scheme-api` (`planner.rs:573`) |
| F9 | size queries after F2 to F4 still cost: `Local::min_with` 14.8 %, `PlanarThin::at` 11.4 %, `Graded::query` 8.2 %, `sincos` 3.6 % of main-thread self time (N5, prototype binary) | N5 hex | 38 % together | unmeasured | | `sm-sizing` |

Sizes: F1 hours (a `BTreeMap<EntityId, f64>` in `Driver`, keyed with the identity of the field and invalidated when the field or the model changes); F2 hours for the change, one to two days for the principled
version and the census (see below); F3 hours; F4 hours plus the contract line; F5 an hour; F6 half a day; F7 an hour plus a ruling; F8 half a day.
The size column reads: F1 and F2 move the 17x17 and the lattice route most; F3, F4, F5 are small independent bit-identical wins that together take N9 hex from 33.5 to 19.8 s (1.69x, measured).

### Evidence per finding

**F1.** `instr-a17-auto-t1` (stock plus spans): `plan.mesh_loop_plan_with 238.1 s over 6 calls`, `plan.edge_goal 228.6 s over 17,448 calls`, `plan.solve 45.6 s over 6`. 17,448 = 6 x 2,908. The goal depends on the
edge and on the size field only (`geom.rs:196`); a replan changes the rejections (`Rejections`), not the field. Prototype (`SM_PROF_GOALCACHE`, a process-wide map edge to goal): `proto-a17-cache-t1b`
`plan.edge_goal 21.3 s over 17,448 calls` (computed once: 2,908), whole run 63.2 s; with the ripple snap 3.8 s and 56.1 s. The cache-only figure (308 s to 118 s, 2.6x) is accounting
from the per-plan goal time (38 s), not a run. The same holds for `mesh.run` after `mesh.auto` today (two plans, the second recomputes all goals): that is the in-flight plan reuse; F1 is what is left when a replan happens.
Why the real deck replans and a 17x17 of one guide tube does not (generated N=15, one plan): the attempts are in the refusal, which I did not print (section 5).

**F2.** `PROFX` lines in the N5 run list every edge above 2,048 evaluations: 48 edges per plan, all with goal 78.1414 and 11,245 evaluations, at y = -2.52, -1.26, 0, 1.26, 2.52, circles of radius 0.418 at z = -10 and +10 (the outer circle of the fuel gap, centres 1.26 apart).
Histogram of evaluations per goal (N5, 2 plans): 128 to 255: 392 goals, 0.27 s; 256 to 511: 48 goals, 0.13 s; 8192 to 16383: 96 goals, 3.83 s. Cause: the planar thin-face term measures the distance to a 256-chord polygon
(`thickness.rs:61`, `:212`), and a point on the true circle lies up to the sagitta r(1 - cos(pi/256)) = 3.1e-5 cm outside the inscribed polygon, so `h = cap + grade * d` is a sawtooth of 256 teeth of relative height 5e-4 along the circle. The quadrature
(`geom.rs:233`, local refinement to 1e-4 intervals absolute) must resolve every tooth. The tolerance is not the lever: at `SM_PROF_GOAL_TOL` 1e-3 the evaluations are 1,155,640 (the same), at 1e-2 610,744. Prototype: treat a polygon distance below 6.4e-5 (twice the sagitta) as zero: evaluations 95,416,
goals 0.47 s, all 536 goals under 512 evaluations. Hash unchanged on mini, N5, N9. N9 hex user 19.8 s to 10.8 s (with F3 to F5 in); `proto-n9-hex-snap-t1`: goals 1.15 s of 10.6 s.
The change alters the field by up to 9.5e-4 relative in a band of 6.4e-5 cm around the polygon (the mean change on the sawtooth is 7.7e-6 cm, so goals move by about 0.02 intervals, at most 0.07); integer counts did not change on three decks. Options for the principled version: use the exact curve distance for points within the band
(sagitta-aware distance `max(d - s, 0)`), or give the quadrature the polygon vertices as breakpoints (bit-identical, but only about 3x by arithmetic: 256 smooth panels cost about 3,000 evaluations; not measured).

**F3.** `cnt.planar_at` equals `cnt.planar_exact` in every run (the box bound never rejects at these sizes) and `cnt.planar_segs / cnt.planar_exact` = 518. Sample on the 17x17 while the goals ran (`w6s-hex-a17-goals.sample.txt`): `PlanarThin::at` 43.1 %,
`Local::min_with` 19.4 %, `SizeField::size` 13.2 %, `Graded::query` 11.1 % of main-thread self time, nothing else above 4 %. Prototype keeps the distance expression and the `min`, tests a block box (16 segments) before the exact distance, starts from the previous
nearest segment (a hint in an atomic, the result does not depend on it): N5 goals 5.98 to 4.04 s, N9 18.8 to 14.5 s, hashes equal.

**F4.** Sample N9 hex (`w6s-hex-s9hex-n9.sample.txt`): `size_field` 6.9 % and 5.6 % of the main thread in two of the three builds, of which `classify_point_on_face` 5.4 % and 4.4 % (`geometry.rs:476` calls `sample_face` per call; callers `curvature.rs:365` and `:505`).
`intent_ops.rs:536` builds the field for `mesh.default_size` (`op.apply:mesh.default_size 1.83 s` at N9, 6.9 s on the 17x17, 2.2 %). Prototype: `classify_points_on_face(view, f, &[Uv])` samples once; `surface_feature` classifies all (n+1)^2 points in one call. The additive function
is the contract change; the rest is `sm-sizing`.

**F5.** `selft.py` on the N5 sample: `__fixunsdfti` 9.3 %, `Search::dfs` 11.6 %, `row_extra` 5.0 %, `le_row` 3.3 % of the main thread. `f64 as u128` calls compiler-rt; the keys are below 2^64 almost always (`KEY_SCALE` 2^40 times a relative deviation).
Prototype `f2u`: round, then `as u64 as u128` below 1.8e19, else `as u128`: same values, same hashes.

**F6.** `w44` against `w36`, `w36` against `w33`, `w33` against `w27` (wedge N9, prototype binary, user CPU): 24.1 s through `mesh.run`, +1.3 info, +3.3 validate, +1.2 quality and CAD volumes. Hex N9 prefixes differ by less than the noise (37.7 s through `mesh.run`, 37.4 s through quality).

**F7.** `SM_PROF_IIA_NODES` 400,000 / 100,000 / 20,000 / 2,000 on N5: solve 2.54 / 0.69 / 0.17 / 0.06 s, hash `21527858...` / `5c5a7e...` / `b243ca...` / `6c496b...`, cells 142,050 in all. `PROFI`: every component is `exhausted true` on N5 to N15 and the 17x17 (classes 85 to 901).
The answer after exhaustion is the polished heuristic, not the proven optimum (module doc of `iia.rs`), so the pins already depend on this budget.

**F8.** `plan.refresh_copies` is nested in `plan_all` (the three rows are equal in every log).

## 4. What is left after the in-flight W6-2 items (hex N9, 1 thread, ideal case)

Taking plan reuse (one plan, one build, one generation pass in `mesh.run`), parallel goals at 4 cores, and the instancing design as done: remaining CPU is the solve once (2.9 s), one build (1.8 s), goals once over 3.6 threads (2.6 s), commit and merge once (0.8 s), post queries (about 2 s):
about 10.5 s of 36.9. On that, F5 takes 1.2 s, F4 takes 1.4 s, F2 takes 2.2 s; with F2 to F5 in, the same configuration is about 6 s, and the largest remaining items are the post-run queries (2 s) and the solve at 1.7 s (the node budget, F7).
The real 17x17 needs F1 on top: plan reuse does not touch replans.

## 5. What I could not measure

- A quiet machine: all runs were at load 70 to 360 on 10 cores; spans are thread CPU but still move +-20 % between runs of one script (N9 hex prototype: 26.7, 19.8, 13.6 and 10.8 s in different moments for the same configurations; only the same-session pairs are used for ratios).
  No Colab job was run; 4-core and 10-core figures are Amdahl estimates from 1-thread spans, not runs. Only the wedge wave (N5, 4 threads) and the hex N5 sample were run with more than one thread.
- The real 17x17 only through the plan of `mesh.auto` (it ends in the cell-budget refusal; the baseline does the same); no `mesh.run`, no quality. The cause of the five replans (which faces fail in `pave`, and why 25 guide tubes and not one) was not read: the attempts are not printed on a budget refusal.
- F2 output: three equal hashes, no census; the field change is proved small by arithmetic (sagitta), not by a bound on integer counts. F7: one deck only.
- Prototypes were run at 1 thread against the stock hash; not at N threads. F3 and F5 touch no ordering, F4 no ordering; F2 and F1 neither, but that is argued, not run.
- F6 (validate parallel), commit parallel, the `Graded` kd-tree (8 to 11 % of main-thread self time), `Local::min_with` (15 to 19 %): shares measured, no change tried (F9 is `unmeasured` as a gain).
- The N17 generated deck, and any real 17x17 at the stock 512-class cap past its refusal (the baseline had it).
