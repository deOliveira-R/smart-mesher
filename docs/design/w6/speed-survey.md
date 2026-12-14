# W6 speed survey: synthesis

Six area surveys (HEX, IMPORT, TET, DECKS, SESSION, CODE; reports in `docs/design/w6/speed/*.md`). Each was checked by an adversarial
verifier that re-ran the largest measurements. Rule F8 item 4 applies: a candidate enters the plan only with a **measured share** of run time
on a named workload. A nomination that was only read is listed as unmeasured (section 5).

**What the synthesis received, plainly.** The verifier verdicts for **HEX, IMPORT and TET** reached this synthesis in full. For **DECKS,
SESSION and CODE** the verdict text was cut off by the workflow before it arrived (the area results were sliced at 60,000 characters).
For those three areas the synthesis read the verifiers' own logs in the scratchpad (`w6s-decksv-ab.log`, `w6s-sessv-*.log`,
`w6s-codev-time-*.log`, `w6s-codev/*.out`). Where those logs reproduce a finding, the table says "verifier log reproduces". Where a HEX,
IMPORT or TET verdict covers the same cause, that verdict is cited. No DECKS, SESSION or CODE item is marked "held" on the authority of a
verdict this synthesis did not see.

**Machines.** Absolute seconds come from two machines that must not be mixed:
- **Colab:** the quiet baseline, a 4-core Broadwell Xeon (`speed/baseline-colab.txt`).
- **Laptop:** the shared 10-core Apple silicon laptop, at load 60 to 360. Every area measured here.

The laptop figures are user CPU seconds or thread-CPU spans at 1 thread, sample shares, or instructions retired. Gains are ratios taken
back to back in one session. The 4-core and 10-core figures below are Amdahl estimates from 1-thread spans, not runs.

## 1. Baseline (Colab, quiet, main `b85ec0e3`, release)

| workload | 1 thread wall s | 8 threads wall s | scales? | what it says |
|---|---:|---:|---|---|
| hex mini 3x3, full script | 5.93 | 5.74 | no | wall = CPU at 1, 2, 4, 8 threads; hashes equal |
| hex N5 (25 pin cells) | 20.68 | 20.69 | no | `mesh.auto` 9.6 s + `mesh.run` 9.9 s + queries 1.4 s (prefix runs) |
| hex N7 / N9 | 39.45 / 63.90 | 38.73 / 62.54 | no | **linear in cells: about 0.8 s per pin cell** |
| hex 17x17 real, plan only (class cap lifted) | 534 | 528 | no | ends in the cell-budget refusal; plan stage only |
| wedge mini 3x3 | 9.12 | 6.57 | 1.4x | only the `trimesh` cap wave is parallel |
| wedge N5 | 27.72 | 18.43 | 1.5x | |
| wedge 17x17 real, plan only | 90.3 | 90.6 | no | ends in the cell-budget refusal |
| tet N2 (2x2, 549k tets) | 100.5 | 29.9 | **3.35x on 4 cores** | the only route that uses the cores |
| tet N2 + `mesh.to_poly` | 141.4 | 51.3 | 2.8x | `to_poly` adds 41 s at 1 thread, 21 s at 8 |
| import `openmc-assembly-17x17` | 1.00 | 1.02 | no | small |
| import `beavrs-assembly` | 64.8 | 66.4 | no | ends in the expected `csg.merge` refusal |
| intake table (80 decks, 4 row jobs) | 199 | 192 | n/a | throughput-bound: 4 row processes already fill 4 cores |

So the hex route and all imports are serial. The wedge route is parallel only in its cap wave, and only the tet route scales. On the hex
route the cost is the plan (goals and interval solve) and the size field, not the meshing. On N9 hex the generation jobs are 1.6 % of the
run (`speed/hex.md` 1.1).

## 2. Ranked findings that held

The order follows the workloads that matter, in this sequence:
1. The exit test. W (wedge, ruling F9) and the hex route come first.
2. Imports.
3. The tet route.
4. The session path.

Within each group, the order is by end-to-end gain. A prototype-measured factor ranks above an estimate. "Proto" means a throwaway
change, measured A/B and not committed. Shares are of the named run at 1 thread. Where a verifier gave a corrected share or factor,
that figure is used, and the worker's own figure is kept in brackets where it differs.

### 2a. Exit-test routes (wedge W and hex)

| # | finding (merged sources) | workload | measured share | change | factor and basis | output | owner; frozen contract? | size |
|---|---|---|---|---|---|---|---|---|
| **S1** | **Sawtooth from the 256-chord polygon.** The planar thin-face term measures distance to an inscribed polygon, so `h` has 256 teeth along each gap circle and the goal quadrature (`geom.rs:233`) resolves every one. `thickness.rs:61`, `:212`. (HEX F2) | N9 and N5 hex; real 17x17 hex `mesh.auto`; N9 wedge (hash only) | goals 53.5 % of N9 hex stock (verifier); 48 % of N5; 73.5 % of the real 17x17 (most of it this sawtooth); on wedge, goals are 36 % of N9 and 37.4 % of N5 (CODE sample) | treat a polygon distance below twice the sagitta as on the boundary; the principled version uses the exact curve distance inside the band | **proto, re-measured by the verifier:** N9 hex 1.85x on the whole run with nothing else in; N5 goals about 8x; real 17x17 `mesh.auto` 301.8 s to 86.1 s (3.5x, together with S4). **Wedge: estimate** about 1.5x on N9 (goals 21 s of 58.6 s fall by about 90 %); only the hashes were checked on wedge | **unknown**: the field changes by up to 9.5e-4 relative in a 6.4e-5 cm band; hashes equal on mini, N5, N9 hex and on mini, N9 wedge; no census. **Needs census and ruling** | `sm-sizing`; no contract | hours; 1-2 days with census and principled version |
| **S2** | **`trimesh` asks the size field for a value it discards.** `Cdt::optimize` smoothing and `min_angle` call `measure()`, which evaluates `g.size(centroid)` for `r_over_h`; only `sin_min`/`cos_min` are read. `cdt/optimize.rs:89-90`, `cdt/refine.rs:90`, `:173`, `front.rs:242`. (CODE F1 = TET 2) | N5 wedge; mini wedge; tet T and tet n2z0.05 | N5 wedge: 27.4 % of busy samples are size calls under `optimize`; 820k of 2.2 M size calls thrown away. Tet T: 6.3 % + 0.35 % (TET verifier) | `measure_angles()` that skips the size call | **proto:** N5 wedge 146.0 G to 109.2 G instructions (1.34x), cycles 1.33x; mini wedge 1.31x; tet n2z0.05 1.27x; tet T auto+run instructions -14.3 %, cycles -11.4 % (TET verifier, re-measured). **CODE verifier log reproduces:** N5 wedge 146.2 G to 109.1 G, the same at 4 threads (109.2 G). Hex route: 1.0x (no `trimesh`) | **bit-identical**: hashes equal on N5 wedge at 1 and 4 threads, mini wedge, both tet decks; by construction (`h` feeds only `r_over_h`; `size()` is pure) | `sm-scheme-tri`; no contract | 2 h with a bit-equality test |
| **S3** | **Every replan recomputes every edge goal.** The goals depend on edge and field only; `mesh_loop` (`driver.rs:606`) re-plans after each rejection. (HEX F1) | real 17x17 hex `mesh.auto`, 1 thread, class cap lifted | 73.5 % of 301.8 s user (about 222 CPU s), at least 70 % of it in replans (verifier); after S1+S4: 24.4 of 86.1 s, 87 % in replans | cache goals per edge in `Driver`, keyed by field identity, invalidated on field or model change | **accounting from measured per-plan goal time** (consistent with Amdahl): 2.6x alone; **about 1.3x (21 s) once S1 is in** (verifier). Not additive with S1. Gain shrinks if S7 removes replans | bit-identical **argued, not hash-checked** (the workload ends in the budget refusal; no 17x17 mesh hash exists) | `sm-scheme-api`: **frozen crate**, internal state, no signature change | hours |
| **S4** | **Soft-float `__fixunsdfti` in the interval solver.** `(x).round() as u128` in `iia.rs:118` `key_f` and `:408` `Local::lower`. (HEX F5; CODE nomination 9) | N5 and N9 hex; real 17x17 | solve 14.6 % of N9 hex (libcall 4.5 %); 12.2 % of the 17x17 stock (verifier) | round, then `as u64 as u128` below 1.8e19 | **proto, re-measured A/B/A by the verifier:** solve 1.7-1.9x; about 6 % of the N9 run. Wedge: none (the wedge solve takes 0.001 s) | **bit-identical** by construction; hashes equal | `sm-sizing` (`iia.rs`), **collides with the W6-2 interval-solver work**: land with it or rebase | an hour |
| **S5** | **`classify_point_on_face` re-samples the face boundary per call; `mesh.default_size` builds the whole field only to validate.** `sm-topo-api geometry.rs:476`; callers `curvature.rs:365`, `:505`; `intent_ops.rs:536`. (HEX F4; CODE nomination 10, 20) | N9 hex; 17x17; N9 wedge (builds 9.8 %) | size-field builds 14.5 % of N9 hex (3 builds), 91 % of it classification (verifier); `default_size` alone 5.5 % at N9; 17x17: about 6 % stock, 14 % after S1+S4 | additive `classify_points_on_face(view, f, &[Uv])` that samples once; `default_size` validates without building | **proto** (worker, not re-measured): one build 4.5x (1.81 to 0.40 s). Verifier: about 2-3 s left at N9 after the W6-2 build-once | **bit-identical** (hashes equal; `sample_face` is pure) | `sm-topo-api`: **frozen**, one additive function; `sm-sizing`; `sm-mesher` | hours plus the contract line |
| **S6** | **`PlanarThin::at` scans all 518 segments per query.** The box bound never rejects at these sizes. `thickness.rs:168-186`. (HEX F3; CODE nomination 5; DECKS F6, index part) | N9 and N5 hex; 17x17; N5 wedge; tet `fx-ref_mini3x3_h2` | 23.7 % of N9 hex stock (inclusive); 32.6 % self on N5 wedge (CODE); 16.6 % self on `mini3x3_h2` tet (DECKS); after S1: 3.3 % of N5, but 11.8 % of the 17x17 (the replans remain) | start from the last nearest segment; test 16-segment block boxes before the exact distance; keep the hint per thread | **proto** (worker, not re-measured): goals 1.3x at N9 (18.8 to 14.5 s). After S1, a few % on hex; more on the tet and wedge refinement queries (not measured after S1) | **bit-identical** (same expression and `min`, conservative margin; hashes equal) | `sm-sizing`; no contract | hours |
| **S7** | **The driver blames one failing job per replan.** On the real 17x17, five guide-tube faces fail `ogrid` ("no valid O-grid for the circle-in-square annulus"); each costs one whole replan. `driver.rs:207`/`:227-233` returns the first error of a wave. (HEX F10) | real 17x17 hex | replans 66.5 % of the 17x17 stock samples (about 200 s) | blame every failing job of a wave at once | **estimate**: 5 replans to 1; overlaps S3, and whichever lands first takes most of the gain | **not bit-identical even in principle**: the plan sequence and rejection set can differ (verifier). **Ruling** | `sm-scheme-api`: **frozen** | a day |
| **S8** | **Every lattice interval component exhausts its 400k-node budget** and returns the polished heuristic answer, once per plan. (HEX F7) | N5, N9 hex, 17x17 (85 to 901 classes, all `exhausted true`) | solve 14.6 % of N9; **35 % of the 17x17 after S1+S4: the largest item then** | lower node budget or stop earlier | **proto** (worker, not re-measured): N5 solve 2.5 s at 400k nodes, 0.7 at 100k, 0.17 at 20k | **pins move** (the hash differs at every budget below 400k; cell count equal). **Ruling** | `sm-sizing` (`iia.rs`); overlaps W6-2 interval work | an hour plus ruling |
| **S9** | **`mesh.validate` has no parallel loop.** (HEX F6 = CODE F3) | N9 hex; N5 wedge | 3.7 % of N9 hex (verifier); N5 wedge 5.0 % stock, 7.7 % after S2 (CODE); `quality` 1.6 to 3.6 % | parallel per-cell checks with a fixed-order reduction | **factor unmeasured**; estimate 1.06x at 4 cores on wedge after S2 | bit-identical if the reduction order is fixed | `sm-diag` (`validate_with`); `sm-mesh-api` validate is **frozen** and has no `rayon` | half a day |

### 2b. Imports

| # | finding | workload | measured share | change | factor and basis | output | owner; contract? | size |
|---|---|---|---|---|---|---|---|---|
| **S10** | **Lattice copy scans the whole model per shape handle.** `replace_curve` (`sm-topo/src/ops.rs:1634`) filters every edge per curve; `replace_surface` (`:1657`) every face and volume; `transform_cells` (`sm-model/src/xform.rs:454-466`) walks all edges and faces per call, once per copy. (IMPORT 1 = DECKS F1) | `beavrs-assembly` import, 1 thread; cube-with-detectors lattice | **57.8 % of the whole BEAVRS run** (verifier, sampled from process start; the worker's 94 % was a copy-phase window); cube 31 % | handle-to-users reverse index inside `TopoStore` (kept by `set_carrier_raw` and the undo journal); `transform_cells` uses it | **proto, re-measured:** BEAVRS **1.95x** (29.8 to 15.3 s, hash equal); the worker measured 2.27x. The Amdahl cap for the whole `transform_cells` fix is **about 2.4x**. DECKS's prototype gave 2.5-3x, but it also dropped dirty marking, so read it as an upper bound that was not reconciled. Cube 1.3x (DECKS) | **bit-identical**, if dirty marking also covers `Carrier::Csg` volumes with a half-space on the handle (verifier caveat) | `sm-topo`, `sm-model`; no contract if the index is internal | about 1 day |
| **S11** | **Coplanar face pairs run the numeric curve-curve solver on every edge pair** with no box test. `sm-boolean/src/pieces.rs:502-530`. (IMPORT 2) | `openmc-hex-{x,y}-7ring`, `hex-y-mixed` import | 47.2 % of busy samples over a whole run (verifier; 52.6 % with the rayon yield spin excluded from the worker's sample) | conservative box reject before `cc::curve_curve` (line ends, analytic arc extremes, NURBS control box) | **proto, re-measured: 1.90-1.93x** (18.9 to 9.8 s); 97.3 % of pairs skipped, 0 wrong of 689k | **bit-identical**, if the box is conservative (the prototype's sampled box is not) | `sm-boolean`; no contract | hours |
| **S12** | **Imprint conservation measures every body of every active group, before and after each imprint.** `sm-boolean/src/imprint.rs:213`, `:224`, `:260`. (DECKS F2) | cube-with-detectors import, after S10 | `Measures` 41.8 % inclusive after S10, `check_volumes` 20.7 % | measure only bodies that own a split face, or reuse moments of untouched bodies; keep the check | **proto ceiling:** cube 10.0-10.4 s to 5.9-6.1 s (1.7x), with the measures skipped entirely; the real change gets part of it. **DECKS verdict not received**; no verifier log covers it | bit-identical by design (the check stays) | `sm-boolean`; no contract | half a day |
| **S13** | **`LineageLog::cut_outcome` is quadratic** (`replaced()` scans every record for each Deleted record). `sm-topo-api/src/lineage.rs:204-209`. (IMPORT 3 = DECKS F5) | `openmc-hex-y-7ring` import | 7.8 % of busy samples (verifier) | one `BTreeSet` of replaced entities | **proto, re-measured: about 1.10x** (IMPORT verifier). The DECKS verifier's A/B (same binary as the cbrt change) is inside the noise on this deck | **bit-identical** | `sm-topo-api`: **frozen file**, no signature change; orchestrator edits | under an hour |
| **S14** | **BEAVRS merge phase: `judge_merge` re-runs the full merge analysis** whenever any pair is non-mergeable; `overlap_of` builds a fresh `FaceCache` per call; `poly2` clipping grows `Vec`s without capacity. `merge.rs:548`, `op.rs:337`, `poly2.rs:77`. (IMPORT verifier, missed by the worker; DECKS F8) | `beavrs-assembly`, whole-run sample; cube after S10 | **about 39 % of the BEAVRS run**: `merge` 19.8 % + `merge_check` 18.8 %; `overlap_of` 21.2 %; on the cube after S10 `overlap_of` 26.9 %, `RawVec::grow_one` 10 % | reuse merge's analysis in `judge_merge`; one `FaceCache` per face; preallocate in `poly2` | **factor unmeasured** (share measured); after S10 this is about 80-90 % of what is left on BEAVRS | bit-identical expected | `sm-boolean`, `sm-csgbrep`; no contract. Its value depends on whether BEAVRS keeps refusing (W6-BL-26) | a day (estimate) |
| **S15** | **Serial per-piece `volume_moments`/`face_moments`.** `partition.rs:582`, `op.rs:865`. (IMPORT 4) | `openmc-hex-y-7ring` | 6-9 % of busy samples (overlapping counts; the parallelisable part is below 9 %) | `par_iter` over pieces; keep each inner sum serial and in order | **estimate**: about 1.05x at 4 cores now, about 1.1x after S11 | bit-identical | `sm-csgbrep`; no contract (`TopoHost` is `Send + Sync`) | hours |
| **S16** | **The intake table imports the same deck up to three times** (duplicate manifest rows; the pair leg; the volumes-then-mesh double import). `milestone_w5_intake.rs:500`, `:588`, `:605`. (DECKS F3) | full intake table, per-row CPU | 71 of 381 row CPU s (19 %), from per-row arithmetic, not a profile | memoize one import by sha256 of inputs and options inside the harness | **estimate** about 1.2x on table CPU, less after S10 (test-time only, not a user path). **DECKS verdict not received** | table text identical if memoized; dropping rows moves the table digest | `crates/sm-cli/tests`, `tools/intake`; no contract | hours |

### 2c. Tet route

| # | finding | workload | measured share | change | factor and basis | output | owner; contract? | size |
|---|---|---|---|---|---|---|---|---|
| **S17** | **`mean_ratio` uses a software `pow(x, 2/3)`** in every optimizer quality evaluation. `sm-scheme-tet/src/geom.rs:128`. (TET 1 = DECKS F4; CODE nomination 11) | tet T (2x2, 549k tets, 1 thread); `fx-pin`, `fx-ref_pin`, `fx-ref_mini3x3_h2` | `pow` self 10.7 % of T, `mean_ratio` 13.9 % inclusive (TET verifier); 11.4-13.1 % self on intake tet rows (DECKS) | `cbrt(x)^2` via `fm_cbrt` | **proto, re-measured: 1.30x on auto+run CPU** (instructions -10.9 %, cycles -23 %); about 1.15x on all of T. DECKS verifier log: `fx-pin` mesh 12.3-12.9 s to 8.6-10.0 s with the output hash equal (that binary also carried S13). With S2: auto+run cycles -33.7 % (1.51x) | **pins may move**: `cbrt(x)^2` rounds differently from `pow`. T hashes happen to agree, but `TetStats` min and mean ratio change by ulps and are compared bitwise (`lib.rs:442`). **Ruling plus pin run** | `sm-scheme-tet`; no contract | 2 h plus pins |
| **S18** | **`mesh.to_poly` is half serial; `polydata::build` computes every slot path twice.** `sm-poly/src/polydata.rs:118`, `:439`. (TET 3; CODE nomination 19; DECKS F7, to_poly part) | tet T; tet n2z0.2 | `to_poly` 17-21 % of T; serial `dualize` 9.1 %; `slot_path` self 6.3 % (TET verifier) | (a) keep the path from the first call (as a CSR, not a `SmallVec` per slot); (b) compute paths in a rayon pass, then number points serially | (a) **proto, re-measured:** -2.9 % instructions, with **+125 MB peak RSS** in the `SmallVec` form; (b) **estimate** about 1.5x on `to_poly` wall at 4 cores (verifier's Amdahl; the worker's 1.7x is optimistic) | **bit-identical** (same paths, same order) | `sm-poly`; no contract | (a) 1 h, (b) half a day |
| **S19** | **Size-query cost itself** (kd-tree `Graded::query`, `Local::min_with` BVH, `Both::size` planar BVH visit, `sincos`). This is what is left after W6-2, since nothing in flight lowers the cost per query. (HEX F9; TET 4; DECKS F6, query part; TET verifier, missed item 1) | tet T; real 17x17; N5 hex | **16.1 % of T** over all callers, about 9.8 % after S2 (refiner 6.6 %); real 17x17 stock: `min_with` 13.8 %, `Both::size` 9.3 %, `Graded::query` 9.2 % self; after S1+S4 `min_with` 9.4 %, `Graded` 4.5 % | cheaper exact query in `sm-sizing` (not specified); **not** memoization (measured negative, section 4) | **factor unmeasured**; TET estimate about 1.3x on the query | bit-identical only if the query stays exact (badness sets heap priority) | `sm-sizing`; no contract | days |
| **S20** | **Flip sweeps rescan every tet below threshold on every sweep.** `sm-scheme-tet/src/optimize.rs:36`. (TET 5) | tet T | `flip_optimize` 11.0 % inclusive: `plan_edge_removal` 7.3 %, rescan `mean_ratio` 2.0 % | worklist: skip tets whose edge rings did not change since their last failed attempt | **estimate** 1.3x on this part, about -2.5 % of T | **can stay bit-identical** if sweeps keep slot order and skip only unchanged failed tets (verifier; the worker said pins move) | `sm-scheme-tet`; no contract | a day |

### 2d. Session path

The SESSION verdict text was not received. Every factor below is the worker's figure; the verifier logs (`w6s-sessv-*.log`) reproduce
the numbers quoted.

| # | finding | workload | measured share | change | factor and basis | output | owner; contract? | size |
|---|---|---|---|---|---|---|---|---|
| **S21** | **Every CLI call replays the stored script** (one full `mesh.run`), because the CLI builds a `Server` per invocation. (SESSION 1) | hex mini project; tet N2 project (4 threads) | 100 % of every state-needing call: hex 1.2-1.7 s of 1.7 s; tet 21-31 CPU s per call | a warm per-project server process; the one-shot CLI becomes a client | **proto proxy** (`smesh serve --stdio`): per extra call hex 1.7 s to about 0.04 s, tet about 28 s to 0.13 s. Verifier log: open 31.3 s, then +9 queries for +2.3 s | bit-identical | `sm-cli` (and `sm-server`); no contract | days (lifecycle: spawn, lock, stale socket, versions) |
| **S22** | **`fsync` per op** with full durability on every node, ref, HEAD and reflog write. `sm-engine/src/fsio.rs:87`, `:103`. (SESSION 3) | 400 `mesh.size` ops in a `-p` project | 99 % of wall of an op-loop script; 3 % of a 5-op exit script | one durability barrier at the end of a script (and on error) | **proto:** 12-15x on op-loop scripts. Verifier log: 20.0 / 28.1 s to 1.37 / 1.87 s wall, state hash equal | bit-identical | `sm-engine`; no contract | hours |
| **S23** | **SHA-256 runs the portable software path.** It hashes every export (`sm-server/src/host.rs:645-655`) and every model-layer digest. (SESSION 4 = CODE F2 = TET 7) | 400 `model.move` ops; N5 ops (six exports); tet T | model-op loops: 94 % under `Check::of` + digest; exports: 5.9 % of N5 ops, 4.2 % of T (TET verifier); exit workloads unchanged | `sha2` `asm` feature (aarch64 hardware SHA), or another accelerated hash | **proto:** model-op loops 3.3x; verifier log 4.69 s to 1.35 s, output equal. Exports: microbench 6x on the hash, about 1.05x on the script. **x86 unmeasured**: the Colab Xeon (Broadwell) has no `sha_ni`, so it also takes the software path; the gain of the asm fallback there is unknown. Hashing while writing saves wall time only, not CPU | bit-identical (same digest) | `Hash256` is in **frozen** `sm-op-api` (its `Cargo.toml`); turning the feature on from another crate through feature unification would be a workaround and is not allowed | an hour |
| **S24** | **`status`, `log`, `hash`, `record` replay although they need no state.** (SESSION 2) | hex mini; tet N2 | same 100 % as S21; floor 0.02-0.09 s. Verifier log: `status` at early nodes 0.03-0.23 s against 1.5-1.7 s at HEAD | open timeline-only for these commands; replay on first state access | **proxy** (HEAD at an early node): hex 50x, tet 300x on these commands | these commands stop detecting a diverged node. **Ruling** | `sm-cli` / `sm-engine` | hours |
| **S25** | **`undo` and `checkout`/`query --at` replay twice.** (SESSION 5) | tet N2 project | `undo` 49.9 CPU s against `status` 21-28. Verifier log: 57.5 against 29-31 | keep the state before the last op in the `recent` cache | **2x measured; fix estimated** (one `Arc`-shared `State` clone) | bit-identical | `Session::replay` is in **frozen** `sm-op-api` | hours |
| **S26** | **The model-layer digest is O(model + lineage log) per op**, so N ops cost O(N^2). (SESSION 6) | `model.move` x N on the mini model | 93 % under `Check::of` at N = 800; x3.7 per doubling (50 ops 0.16 s, 800 ops 16.6 s); RSS 574 MB | incremental hash: per-cell hashes plus a chained lineage prefix | **estimate**: up to about 8x at 800 ops beyond S23 | **pins move** (`DIGEST_VERSION`, every recorded node check). **Ruling** | `sm-layer-api` (**frozen**), `sm-topo` hash | days |
| **S27** | **No persisted layer state**: `ModelLayer` and `MeshLayer` do not implement `snapshot`/`restore`, so a cold call always replays `mesh.run`. (SESSION 7) | tet N2 | replay of `mesh.run` = 100 % of S21 | layer snapshot and restore, or a per-node `mesh.run` store keyed by node hash, falling back to replay on mismatch | **estimate**: tet N2 about 28 CPU s to 1-2 s per cold call; reader cost not measured | bit-identical with the fallback | **frozen** `sm-op-api`, `sm-layer-api` | days to a week |

## 3. W6-2 in flight, and what each finding adds on top of it

| W6-2 item in flight | what it removes | what is LEFT for the findings above |
|---|---|---|
| plan reuse `mesh.auto` -> `mesh.run` | the second plan on the same field (the 35-44 % "auto scratch plan" of the intake mesh rows; half of N9 hex goals and solve) | **S3** (replans inside one `mesh.auto` are untouched); **S2** keeps its full -25 % on wedge only if plan reuse keeps just the plan. If it also keeps the dry run's generated mesh, the trimesh pass runs once and S2's absolute saving halves (about -12 % of today's N5 wedge instructions), with the same ratio on what is left. The same holds for **S17** on the tet route. **S21/S27**: a replay still re-plans in `mesh.run`. |
| size field built once | the auto/run duplicate build | **S5**: the classification cost of the build that remains, and the `mesh.default_size` validation build if W6-2 keeps it (not stated). About 2-3 s at N9 hex. |
| edge goals in parallel | wall time of goals (CPU unchanged) | **S1** removes about 90 % of goal CPU, which makes parallel goals nearly moot (N9 hex: goals 18.8 to 1.4 s at 1 thread). **S3** removes the repeat CPU across replans. |
| passed faces kept across a replan | regeneration of faces that passed | **S3** (goals and **S7**) are still paid per replan. |
| interval solver at lattice scale (512-class cap) | the refusal at 901 classes | **S4** and **S8** touch the same `iia.rs`: land them together or rebase. The solve is 35 % of the 17x17 hex after S1+S4. |
| swept cell estimate; wedge strategy | correctness of the exit test W | nothing here; but **no finding was measured on the real 17x17 wedge run** (see 6.4). |
| instancing (design) | repeated meshing of equal lattice elements | changes the imports only if `model.copy` stops copying; **S10** stays until then. |
| none of W6-2 | | imports (S10-S16), tet (S17-S20), session (S21-S27), size-query cost (S19), validate (S9) |

## 4. Did not hold, or measured negative (do not re-propose)

| claim | area | why it did not hold |
|---|---|---|
| "Three `refresh_copies`/`rebuild_classes` per plan; skip two of them" (F8 as written) | HEX | `plan_all` also refreshes inside its loop (`planner.rs:669`). One `build_classes` is itself super-linear (`pu.path.clone()` per member in `classes.rs` `build_one`; two `BTreeMap`s per non-tree copy). A skip caps at 3x and is not obviously bit-identical (`resolved` feeds `root_key`). The share is real: 4.75 % of the 17x17 stock, **13.6 % after S1+S4**. Recast as "make `build_classes` linear" in section 5. |
| "Cache topology/connectivity hashes on the immutable mesh; run validate on rayon: half a day, no frozen contract" | TET 6 | `validate`, `topology_hash` and `connectivity_hash` live in frozen `sm-mesh-api` (no `rayon`; `topology_hash` is a free function over `&dyn MeshRead`); the per-op digest caller is in frozen `sm-layer-api`. It needs an `api_change_request`. The share is real (topology_hash 2.2 % of T). Section 5. |
| "BEAVRS: 94 % in the lattice copy; the full fix gives 3-4x" | IMPORT 1 | The sample window started 3 s in and saw only the copy phase. Over the whole run the share is 57.8 %, so the Amdahl cap is about 2.4x. |
| "The merge phase is not slow" | IMPORT | Only the pair search is cheap. The overlap analysis and the second analysis in `judge_merge` take about 39 % of BEAVRS (S14). |
| "N9 hex: 12.5 % unattributed" | HEX | Does not reproduce: the named ops cover 95 % of the stock N9 sample. |
| "Memoize the size per tet in the refiner" | DECKS F6 | Measured negative by TET: only 7.6 % of 2.2 M size queries repeat. |
| "The 17x17 assembly import gains most from S10" | DECKS F1 | The 17x17 import takes 0.55-1.0 s in total. The gain is on BEAVRS and the lattice-cube decks. |
| "Exports: hash while writing saves CPU"; "no gain on x86 because of SHA-NI" | TET 7 | Overlapping the hash with the write saves wall time, not CPU. The Colab Xeon has no `sha_ni` (S23). |
| "The tet refiner's size cost overlaps in-flight indexed-query work" | TET 4 | No such item is in W6-2. The per-query cost is left (S19). |
| Skipping smoother attempts whose star did not move | TET 8 | Measured: -1.6 % instructions. |
| Scaled-hypot reject in `live()` (`index.rs:172`) | CODE | Measured: 113.1 G vs 114.3 G instructions, i.e. no gain. |
| Pass the parent's `box_d2` down in `Graded::query` (`grade.rs:56`) | CODE | Measured: 0.6 %; the compiler already shares it. |
| The six export writers apart from the hash; `mesh.smooth`; `MeshBuilder::find_face`; `NodeKey` `RandomState`; `server::event_json` | CODE | Measured 0.4-5.9 %, proportionate, or already indexed. |
| STEP import + defeature; the merge pair search; `candidate_pairs` BVH | IMPORT | Measured: 0.02-0.04 s per STEP deck; 5-10 samples; 843 of 19,703 samples. |
| Build settings (PGO, allocators) | ruling F8 item 4 | Not adopted: best gain 6 %. |

## 5. Nominated, unmeasured (ranked last)

These have no measured gain. Some have a measured share (noted); none has a prototype.

1. **Make `build_classes` linear** (parent pointers instead of cloned paths, incremental index). The share is measured: 13.6 % of the
   17x17 after S1+S4, 23 % of the worker's 56 s configuration. This is the second-largest item on the 17x17 hex once S1, S3 and S4 are in.
   `sm-scheme-api`, **frozen**. Half a day to a day.
2. **Hex prism union as a fold** (`op.rs:910`, `fuse2` per prism). The share is measured: 7.5 % of `hex-y-7ring`. Pins move with a tree
   order. `sm-boolean`/`sm-csgbrep`. Days. (IMPORT 5)
3. **Mesh-hash cache and parallel `validate` in `sm-mesh-api`** (TET 6 recast): needs a `MeshRead` method and `rayon` in a frozen crate.
   Shares: `sm_mesh_api` 14.7 % of T, 8.3 % serial. With S9.
4. **`Tds::replace` sorts cavity faces** (`tds.rs:181`): 2.4 % of T (TET verifier). Bit-identical if the matching stays the same.
5. **`to_poly` peak memory**: 2.2 GB for 549k tets (a memory item, not time).
6. **Hex import does not scale** although it enters the pool (the main thread waits 72 % on a latch, yet wall = CPU at 1-8 threads). Cause
   unknown; the guess is granularity (DECKS).
7. Tet: `respace_vertex` (7.9 % inclusive), `smooth_with` base recompute, the serial vtu writer, the 493 MB poly `.smsh`, nested rayon
   levels (TET section 4).
8. Import: `FaceCache` per pair (`build_model` 1.5 %), `build_subset` through `&mut topo` (structural), and splitting `coplanar_pieces`
   over source edges once S11 is in (IMPORT).
9. Hex: parallel size-field build per face (estimate: saves 3.8 s of 5.3 at 4 cores today, much less after S5); parallel commit (the
   builder order is part of the contract) (HEX section 2).
10. CODE read-only list: `webcut.rs:193/209/351/363` scans inside a loop; `state.clone()` per op (`engine.rs:71`, `session.rs`);
    `Check::of_with` map rebuilt per commit (0.9 % on N5 hex).
11. Intake: schedule the longest rows first (DECKS F9). No gain is expected on a CPU-bound table.

## 6. Proposed next wave

### 6.1 What fits together (disjoint crates)

| lane | items | crates | notes |
|---|---|---|---|
| A, trimesh | S2 | `sm-scheme-tri` | bit-identical, 2 h; the safest large win on wedge W and the tet route |
| B, size field | S6, then S1 after its ruling and census; S19 exploration | `sm-sizing` (`thickness.rs`, `grade.rs`, `curvature.rs`) | one agent: S1 and S6 edit the same function |
| C, interval solver | S4; S8 after its ruling | `sm-sizing` (`iia.rs`) | **runs with or after the W6-2 interval-solver item**, not beside it |
| D, orchestrator contract edits | S3, S7 (after ruling), linear `build_classes` (`sm-scheme-api`); S5's additive function and S13 (`sm-topo-api`); S23 (`sm-op-api` `Cargo.toml`); S25 (`sm-op-api`) | frozen `*-api` crates | the orchestrator's own lane; S5's `sm-sizing`/`sm-mesher` half then goes to lane B |
| E, import store | S10 | `sm-topo`, `sm-model` | bit-identical; mind the `Carrier::Csg` caveat |
| F, boolean | S11, S12, then S14 | `sm-boolean` (and `sm-csgbrep` for S14, S15) | one agent: same crate |
| G, tet | S17 (after ruling), S20 | `sm-scheme-tet` | |
| H, poly | S18 (CSR form) | `sm-poly` | |
| I, session | S22, S24 (after ruling), then S21 | `sm-engine`, `sm-cli` (`src/`) | S16 also touches `sm-cli` (tests): give it to the same agent or run it after |
| J, diag | S9 (`sm-diag` half) | `sm-diag` | the `sm-mesh-api` half goes in lane D |

Lanes A, B, E, F, G, H, I and J share no crate. Lane C shares `sm-sizing` with lane B (a different file) and the W6-2 interval work, so
it is sequenced. Lane D is the orchestrator's.

### 6.2 Needs a ruling from the user

- **S1 (sawtooth snap)**: the size field changes by up to 9.5e-4 relative in a thin band. Equal hashes on 5 decks are not a census. The
  ruling should choose between the snap, the exact curve distance in the band, and breakpoints at the polygon vertices (bit-identical,
  about 3x by arithmetic, unmeasured).
- **S8 (node budget)**: pins move at every budget below 400k.
- **S17 (`cbrt` in `mean_ratio`)**: ulp changes in quality; tet pins may move.
- **S7 (blame all failing jobs)**: the plan sequence and rejection set can change.
- **S24** (metadata commands skip strict replay) and **S26** (digest format, `DIGEST_VERSION`).
- **Contract changes**, all through the orchestrator:
  - `sm-scheme-api`: S3, S7, `build_classes`.
  - `sm-topo-api`: S5 (additive), S13 (internal).
  - `sm-op-api`: S23 (dependency feature), S25, S27.
  - `sm-mesh-api`: S9, section 5 item 3.
  - `sm-layer-api`: S26, S27.

### 6.3 Amdahl ceiling for the hex route if the top items land (estimate)

These are laptop thread-CPU spans at 1 thread (`speed/hex.md` 1.1, 4; verifier `w6s-hexv-summary.log`), split into serial and parallel
parts. Cores only shorten the parallel part. They are estimates, not runs.

**Hex N9, full script (36.9 s today at 1 thread).** Assumed landed: W6-2 (one plan, one build, one generation pass, parallel goals), S1,
S4, S5, S6.

| part | s at 1 thread | serial or parallel |
|---|---:|---|
| interval solve, one plan, with S4 | 1.7 | serial |
| one size-field build, with S5 | 0.4 | serial |
| commit and merge, one pass | 0.8 | serial |
| planner rest, import | 0.3 | serial |
| `mesh.validate` | 1.4 | serial (parallel with S9) |
| goals, one plan, with S1+S6 | 0.7 | parallel |
| generation jobs | 0.3 | parallel |
| `info`, `quality` | 0.6 | parallel |
| **total** | **6.2** | serial 4.6, parallel 1.6 |

- **4 cores:** 4.6 + 1.6/4 = **5.0 s**.
- **10 cores:** 4.6 + 0.16 = **4.8 s**.
- **Ceiling:** 4.6 s, i.e. **1.35x from cores**, against about 6x from the algorithmic items (36.9 s to 6.2 s).
- **With S9:** serial 3.2 s, parallel 3.0 s; 4 cores 3.95 s, 10 cores 3.5 s (1.8x from cores).
- The remaining serial work is the interval solve (S8 needs a ruling), commit, and validate.

**Real 17x17 hex, `mesh.auto` only (301.8 s stock, 86.1 s with S1+S4 measured by the verifier).** Add S3 (goals 24.4 s to 3.2 s) and S5
(builds 12.0 s to about 1.2 s).

| part | s at 1 thread | serial or parallel |
|---|---:|---|
| solve, 6 plans | 29.8 | serial |
| `build_classes` | 11.7 | serial |
| builds | 1.2 | serial |
| rest | 1.0 | serial |
| goals | 3.2 | parallel |
| generation of the failed attempts | 7.2 | parallel |
| **total** | **about 54 s** (5.6x on stock) | serial 43.7, parallel 10.4 |

- **4 cores:** 43.7 + 2.6 = **46 s** (1.17x).
- **10 cores:** **44.7 s** (1.21x).
- **With the ruling items S7 (6 plans to 2) and a linear `build_classes`:** serial about 16 s (solve about 9.9, classes about 3.9, builds
  and rest 2.2), parallel about 11 s. That is about 27 s at 1 thread, 18.8 s at 4 cores and 17.1 s at 10.
- **Ceiling:** the interval solve. S8 and the W6-2 solver decide it.

**Wedge N9, full script (58.6 s today), for the exit test W.** Assumed landed: W6-2 (best case, one generation pass), S1, S2, S5.

| part | s at 1 thread | serial or parallel |
|---|---:|---|
| build | 0.45 | serial |
| commit and merge | 1.5 | serial |
| validate | 2.1 | serial |
| CAD volumes | 1.2 | serial |
| rest | 2.4 | serial |
| goals | 0.8 | parallel |
| `trimesh` with S2 (about 4x on its part) | 2.5 | parallel |
| other jobs | 0.3 | parallel |
| `info`, `quality` | 2.5 | parallel |
| **total** | **about 13.8 s** | serial 7.7, parallel 6.1 |

- **4 cores:** **9.2 s**.
- **10 cores:** **8.3 s**.
- **Ceiling:** 7.7 s (1.8x from cores; 4.3x from the algorithmic items).
- If plan reuse keeps only the plan, add about 2.5 s of parallel `trimesh` and 1.5 s of serial commit.

### 6.4 What nobody measured, and what the wave should measure first

- **The real 17x17 on the wedge route (the exit test W) has no profile.** Its 90 s Colab plan is not broken down. Every wedge figure above
  comes from N5, N9 and the mini. Whether W replans (S3, S7) is unknown. The first task of the wave should be a span profile of W on the
  17x17 at 1 thread.
- Every 17x17 figure is plan-only and ends in the cell-budget refusal. No 17x17 mesh hash exists, so S3's "bit-identical" is argued, not
  checked.
- No factor was measured on a quiet machine or on the Colab Xeon. Cycle gains for `pow` and SHA are machine-dependent; instructions
  retired are the portable figure.
- No prototype was run against the pin suite. Bit-identical means equal topology and geometry hashes on the named decks at 1 thread
  (S2 also at 4 threads).
- The DECKS, SESSION and CODE verdict texts did not reach this synthesis (see the top of this document). Their items rest on the worker reports and on the
  verifier logs quoted above.
