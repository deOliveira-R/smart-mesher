# W6-4 PROFILE: the real 17x17 on the wedge route (exit test W), span profile and caps

Base `ff9045dc` (main with the size-field index and the interval-goal integration). No crate code is committed; the instrumentation is a
throwaway patch in `profile-w/`. Ruling F10 item 7 (profile), F9 item 1 (caps from a quiet machine).

**Short answer.** The exit script on the stock binary takes **174 s wall at 1 thread and 82 s (79 to 84) at the default pool** on a quiet
4-core Colab runtime, **4.73 to 4.85 GB** peak (decimal GB, from `time -v` KiB), with identical hashes at 1, 4 and 8 threads and every row W1 to W6 clean. At 1 thread half of it
(52 %) is the edge-goal integral, computed **twice** (once in `mesh.auto`, once again by the script's `mesh.plan` line). At 8 threads the goals
are parallel (18.2 s) and the serial `mesh.validate` (18.5 s, two calls) is as big. Nothing on this route replans and the interval solver is idle,
so survey items S3, S4, S7, S8 do not apply; S1, S5, S9 and a plan-reuse item that is not in the survey do. Proposed caps: section 5.

## 0. Method and what was run

- Stock binary: `cargo build --release -p sm-cli` (default release profile on Colab), the script is `SCRIPT_HEAD` of
  `crates/sm-cli/tests/it/milestone_w6_exit.rs` byte for byte (the job extracts it from the file), one `smesh --json run w.smesh` process per
  leg, `/usr/bin/time -v` around it. Deck: `openmc-assembly-17x17` from the reference corpus (`gs://.../smart-mesh/refcorpus`).
- Instrumented binary: `profile-w/instrumentation.patch` (applies to `ff9045dc`; new `sm-op-api/src/prof.rs`; spans with wall and **process CPU**
  on the serial driver thread, thread-CPU sums per job kind inside waves and goals; `sm-mesher/src/timing.rs` also feeds the spans). Spans per op
  (`engine.rs`), per query, per planner phase, per wave, merge, commit, size-field build. The instrumented binary's hashes equal the stock ones (table 1).
  `profile-w/instrumentation-full-unrun.patch` adds a goal-cost histogram per edge and an `export` span in `sm-server/src/host.rs`; it **builds
  but did not run to the end** (section 6), so no number below comes from it.
- **One Colab job** (`20261214-230747-w64-profile-quiet`, `profile-w/colab.sh`, `--high-mem`, AMD EPYC 7B12, 4 cores x 2 threads, 52 GB, load
  0.3 at start, exit 0, 20 min): mini deck first (script check), then stock legs 8, 4, 1, 8, 8 threads, then the instrumented binary (patch applied
  after the stock legs, rebuilt) at 8 and 1 threads with two exports added (`session.export` of `.exo` and an OpenFOAM case). Logs:
  `profile-w/colab/` (`time-<leg>.txt` hold `time -v` and the `PROFS` rows; `result.json`; `machine.txt`; the job's own log is left out because it names the bucket). Provenance: the job cloned the newest pushed revision `0af639dd` and applied the worktree as a patch; the resulting tree is `ff9045dc` plus `profile-w/`, and the hashes equal those of the laptop binary built from `ff9045dc` (table 1). Judge: `profile-w/judge.py OUTDIR`.
- Laptop (shared, load 100 to 430): only the instrumented 1-thread leg finished (`profile-w/laptop-1thread-instrumented.err`): user 147.3 s,
  sys 2.8 s, wall 247 s, maxrss 5.76 GB (macOS counts differently; peak footprint 4.72 GB). Same shares as Colab (goals 77.0 of 147 s = 52 %).
  Its hashes equal the Colab ones. Wall on the laptop is not used anywhere below.

## 1. Table 1: whole-run legs (stock binary, Colab, exit script without exports)

| leg | wall s | user s | sys s | peak RSS GB (KiB x 1024 / 1e9) | final hashes (topology geometry) | state hash |
|---|---:|---:|---:|---:|---|---|
| 1 thread | 173.91 | 168.50 | 5.02 | 4.734 | `ef05c4498fc51634 0e74ba9b81aef51c` | `bbb449a0...e6` |
| 4 threads | 93.88 | 171.10 | 8.89 | 4.803 | same | same |
| 8 threads, repeat a | 79.43 | 236.01 | 3.38 | 4.836 | same | same |
| 8 threads, repeat b | 83.67 | 241.91 | 4.35 | 4.845 | same | same |
| 8 threads, repeat c | 81.79 | 239.21 | 3.54 | 4.848 | same | same |
| instrumented 1 thread (with exports) | 190.83 | 179.42 | 11.31 | 4.933 | same | same |
| instrumented 8 threads (with exports) | 89.83 | 246.13 | 6.86 | 4.993 | same | same |

- Speed-up from 1 thread: 1.85x at 4 threads, 2.13x at 8 (mean wall 81.6 s). The user time at 8 threads is 240 s against 168 s of work: the 8
  logical CPUs are 4 cores, so each busy thread runs about 1.6x slower (goals: 88 s of CPU at 1 thread, 142 s at 8; wall 18.2 s). It is SMT, not waste.
- `judge.py` on all eight legs (mini included): `mesh.auto` reports no diagnostics (W1), `{Wedge: 3524680}` (W2), `valid true 0` before and after (W3),
  volumes against CAD max 2.8e-13, 264 fuel pins against pi r^2 h max 2.4e-15, total 4.0e-16 (W4), zero fails in the six `openfoam` metrics before and
  after (W5), hashes and state equal at 1, 4 and 8 threads, three repeats (W6). Estimated cells 5,442,764 against 3,524,680 meshed (1.54x over, budget 2e7).
  The mini hashes on Linux (`910a6bbe643a1b18 5c4063396b6ef92d`) equal the macOS ones, and so do the 17x17 ones: no platform pin differs.
- No replan happened (no `PROFR` line), no `ogrid` failure, no interval equation (`plan.solve` 0.008 s).

## 2. Table 2: the span profile (Colab, instrumented, exit script; seconds)

"1 thr" is wall (= process CPU); "8 thr" is wall, with the process CPU of the span in brackets. Nested rows are indented and are **inside** the row above:
read the top-level rows (the ones with a bold name) as the sum.

| span | 1 thr | 8 thr (CPU) | serial at 8 threads? |
|---|---:|---:|---|
| **model.import_openmc** | 0.36 | 0.39 (0.41) | serial |
| **mesh.default_size** (one size-field build; the later builds are cache hits) | 6.78 | 6.88 (6.88) | serial |
| **mesh.auto** (strategy `prism`) | 77.50 | 24.63 (101.55) | |
| &nbsp;&nbsp;strategy front: sweep applicability, probe plan (no field, no goals) | 2.7 | 1.7 | serial |
| &nbsp;&nbsp;scratch plan (`plan_with_blame`) | 48.80 | 10.83 (72.54) | |
| &nbsp;&nbsp;&nbsp;&nbsp;edge goals, pass 1 of 2 (2,908 edges; the split of the total into two passes is approximate, 46 and 42 s if the non-goal plan phases are 2.4 s each) | about 44 | about 9.1 (70.9) | parallel (rayon) |
| &nbsp;&nbsp;&nbsp;&nbsp;rest of the plan (refresh copies, plan faces, plan edges, corners, schedule), by difference | about 4.7 | about 1.7 | serial |
| &nbsp;&nbsp;generate (`mesh_from_plan`) | 26.01 | 12.13 (27.34) | |
| &nbsp;&nbsp;&nbsp;&nbsp;4 job waves (trimesh 8.83 CPU on 1,131 caps, sweep 1.82, map 0.46, equal 0.12, copies 0.05) | 11.32 | 2.39 (15.62) | parallel, 6.5x CPU |
| &nbsp;&nbsp;&nbsp;&nbsp;merge of patches (serial, in order) | 2.38 | 1.74 | serial |
| &nbsp;&nbsp;&nbsp;&nbsp;`commit` into the mesh store | 12.18 | 7.86 (9.84) | serial (internal rayon only a little) |
| &nbsp;&nbsp;&nbsp;&nbsp;job keys | 0.07 | 0.07 | serial |
| **mesh.intervals** (10 on every vertical edge) | 0.00 | 0.00 | |
| **mesh.plan** (query, in the script to print `estimated`) | 44.89 | 11.62 (73.56) | goals pass 2 of 2 (about 44 / 9.1); rest serial, about 0.8 at 1 thr, 2.5 at 8 (by difference; the split is approximate) |
| **mesh.run** (scratch mesh of `mesh.auto` reused; insert 0.44) | 0.47 | 0.48 (0.48) | serial |
| **mesh.info** (2 calls) | 4.49 | 3.44 (5.38) | mostly serial |
| **mesh.validate** (2 calls) | 21.48 | 18.50 (22.18) | **serial** |
| **mesh.quality** (2 calls, `openfoam`) | 10.99 | 2.65 (17.35) | parallel, 6.5x CPU |
| **mesh.preserve_volume** | 1.96 | 1.94 (1.94) | serial |
| **model.measure** (8,921 queries in script loops) | 1.47 | 1.47 | serial |
| **sum of the rows above** | **170.39** | **72.00** | |
| stock wall of the 1-thread leg and the mean of the three 8-thread legs (different processes) | 173.91 | 81.63 | |
| not in a span: that stock wall minus the sum | 3.5 | 9.6 | |

- `plan.edge_goals_wall` summed over the two plans: 88.15 s at 1 thread (52 % of the span sum) and 18.21 s wall at 8 (25 %). `plan.run_total`
  has n = 3: the **probe plan** of strategy `prism` (no size field, no goals, about 2 s), the **scratch plan** of `mesh.auto` (reused by `mesh.run`,
  so the run pays no plan) and the plan inside the script's `mesh.plan` query, which calls `Driver::plan` again with an identical field and intent and so
  repeats all 2,908 goals. The "third plan" of the mini run is the same one.
- **Serial spans at 8 threads:** import, `default_size`, strategy front, plan rest (1.7 + 2.5), merge, commit, job keys, run, info, validate, preserve, measure =
  0.39 + 6.88 + 1.7 + 4.2 + 1.74 + 7.86 + 0.07 + 0.48 + 3.44 + 18.50 + 1.94 + 1.47 = 48.7 s of the 72.0 (68 %). Parallel: goals 18.2 (both passes),
  waves 2.39, quality 2.65 = 23.2 s. (`mesh.info` has some rayon: its CPU is 5.4 s for 3.4 s of wall.)
- **Not in a span** (3.5 s at 1 thread, 9.6 s at 8): process start, session hashing, JSON output, teardown of 4.7 GB, and the sampler was not run
  (section 6). One cause is visible in the output: the `mesh.run` event of `--json` carries `delta.created` with **14.6 million entity ids, 293 MB of JSON**
  (the whole `out.json` is 287 MB per leg, nearly all of it this one event). Why the gap grows at 8 threads (3.5 to 9.6 s) was not isolated.
- **Export** (two exports, `.exo` and OpenFOAM case, only in the instrumented legs): the instrumented leg minus the span sum is 20.4 s at 1 thread and
  17.8 s at 8; subtracting the not-in-a-span time of the stock legs gives about **17 s at 1 thread and 8 s at 8 threads**. That is a difference of two
  runs, not a timer (the `export` span is in the unrun patch): +-3 s. The exit script itself has no export.
  **Superseded by the review (section 9):** measured with the export span, `.exo` 0.67 s and OpenFOAM case 10.59 s at 1 thread (11.3 s), `.exo` 0.59 s
  and case 7.15 s at 8 threads (7.7 s). The 1-thread estimate above was 5.7 s high.
- Peak memory per stage was not recorded; the whole-run peak is 4.73 to 4.85 GB at any thread count (spread 2.4 %, so the store, not the pool, dominates).

## 3. Which spans are serial, in one line

At the default pool the wall is 82 s of which about 49 s (two thirds of the spans) is serial code and 23 s parallel work; plus 10 s outside spans.
The five largest serial items: `mesh.validate` 18.5 s, `commit` 7.9 s, `default_size` 6.9 s, the planner's serial phases 4.2 s (two plans), `mesh.info` 3.4 s.

## 4. (a) What is left to gain, ranked, and which survey items apply

Gains are wall seconds at 8 threads on the quiet machine (percent of the 72.0 s span sum) and, in brackets, at 1 thread (of 170.4 s). "Est" = arithmetic
from the spans above, not a prototype; nothing here was prototyped (this task changes no code).

| rank | item | applies how | gain at 8 thr (1 thr) | basis, Amdahl bound | output |
|---|---|---|---|---|---|
| 1 | **P1, new, not in the survey: the `mesh.plan` query plans again.** The query rebuilds the field and plans from scratch although `mesh.auto` just made the plan for the same state; pass 2 of the goals and all of the query | `sm-mesher` (`plan_query.rs`, `reuse.rs`; not frozen), or a goal cache in the derived cache | **11.6 s (16 %)** (44.9 s, 26 %) | measured span; whole query removable if the kept plan is served; the same share on every script that prints a plan after `mesh.auto` | bit-identical by construction (plan is pure in field, intent, rejections) |
| 2 | **S1, sawtooth in the goal quadrature.** This script plans the same 2,908 edges with the same size function as the hex 17x17 of `speed/hex.md` (there 17,448 = 6 x 2,908 goal calls, 38.1 s per plan on the laptop against 38.5 s per pass on the laptop here, 44 s on the EPYC), whose prototype took the real 17x17 goal time from 21.3 to 3.8 s (-82 %, hex.md F2, with the other snap items) | goals are 88 s of the span sum, 18.2 s wall at 8 thr | with the -82 %: two passes 18.2 to 3.3 s = 14.9 s (21 %); with P1 first, the one remaining pass saves 7.5 s (10 %); at 1 thr 72 s (42 %) and 36 s | the factor is the hex prototype's, not measured here. **Histogram (review, section 9):** 528 edges, the circles of the 264 thin gap annuli, carry 88 % of the goal CPU (74.4 of 84.1 s at 1 thread), consistent with S1 but not a proof of the mechanism. Amdahl: goals are 25 % of the 8-thread spans, so 1.33x at most for S1 alone, 1.12x after P1 | **unknown**: census and ruling pending (F10 item 1) |
| 3 | **S9, `mesh.validate` serial** (two calls in this script, 9.2 s each at 8 thr) | the largest serial span at 8 thr (26 %), and it does not shrink with threads | est. 13 s (18 %) at 4 cores with a fixed-order reduction (18.5 to about 5.5) | factor unmeasured (S9 in the survey); one call alone is 9.3 s | bit-identical if the reduction order is fixed; `sm-diag`, `sm-mesh-api` validate is frozen |
| 4 | **S5, size-field build** (`mesh.default_size` builds the whole field only to validate it; the build is 6.8 s, once) | serial, 9.6 % at 8 thr | est. 5.3 s (7 %) at the survey's 4.5x (6.8 to 1.5) | prototype factor from hex.md F4, not measured on this deck | bit-identical; needs the additive `classify_points_on_face` in frozen `sm-topo-api` |
| 5 | commit 7.9 + merge 1.7 + job keys 0.1 | serial by contract (builder order) | none proposed | 13 % of the 8-thr spans; the only way down is a different builder contract | n/a |
| 6 | instancing (`instancing.md` section 5: classes after the interval solve, each meshed once; goals and the size field come before the solve and are not shared) | acts on the waves only: the 1,131 trimesh caps (8.8 s CPU) and sweeps (1.8 s) | at most 2.4 s wall (3 %) at 8 thr, 10 s (6 %) at 1 thr, if all but one in nine are shared; **commit, memory and the output mesh are unchanged** | waves are 3 % of the 8-thr spans; the mesh must still be built cell by cell | bit-identical only if the instances copy the source mesh exactly |
| 7 | S2 (trimesh asks the field for a value it discards) | trimesh CPU 8.8 s (13.4 s at 8 thr, SMT) | est. 0.6 s wall (1 %), 2.9 s (1.7 %) at 1 thr | survey factor 1.33x on trimesh only | bit-identical |
| 8 | S6 (nearest-segment hint in `PlanarThin::at`), S19 (size-query cost) | inside goals and trimesh; shares not measured on this deck | small once S1 is in (survey: 3.3 % of N5 after S1) | unmeasured | S6 bit-identical |
| - | S3, S7 (replans), S4, S8 (interval solver), S10 to S16 (import 0.36 s), S17 to S20 (tet), S21 to S27 (session) | **do not apply**: `PROFR` is empty, `plan.solve` is 0.008 s, the import is 0.4 s, no tet | 0 | measured | |

**Amdahl bounds on this workload (8 threads, spans 72.0 s, stock wall 81.6 s).** If every parallel span (goals, waves, quality = 23.2 s) were free, the
spans would still take 48.8 s: **1.48x at most from threading**; the serial floor today is 48 s. With P1, S1 (one pass at 90 %), S9 and S5 in
(est. 11.6 + 7.5 + 13.5 + 5.3 = 37.9 s) the spans fall to about 34.1 s (2.1x on the spans; wall about 44 s with the 10 s outside them), and the largest
rows are then commit + merge 9.7 s, `mesh.info` 3.4, the planner's serial phases 3.4, the strategy front 1.7, preserve 1.9: all small and serial. Items P1 and S9
need no ruling (bit-identical); S1 does. The 10 s outside the spans at 8 threads (12 % of the wall, of which a 293 MB `delta.created` is one visible part)
is itself the next unknown after those. `instancing.md` section 5 extrapolated this run to 115 to 135 CPU s with a generation share of 45 to 65 s; measured now: 170 s of spans with generation 26 s, so its saving bound on the job part (10 to 20x of 11 s) is about 10 s, as in row 6.

## 5. (b) Caps for the exit test (F9), from the quiet machine

Quiet 4-core Colab runtime, stock release binary, the exit script, process per leg (table 1). The test runs the default-pool leg and the 1-thread leg one
after the other in separate processes.

| quantity | measured | proposed cap | margin |
|---|---|---|---|
| wall, 1 thread leg | 173.9 s | **600 s** | 3.5x |
| wall, default-pool leg (8 threads here; on a 2-core runner expect about 125 s, estimate, so the cap leaves 2.4x there) | 79.4 to 83.7 s | **300 s** | 3.6x |
| wall, the whole test (both legs, mini excluded) | about 256 s | **900 s** | 3.5x |
| CPU (user+sys), 1 thread leg | 173.5 s | **400 s** | 2.3x |
| CPU, default-pool leg | 239 to 246 s | **none** (it grows with the thread count: SMT and rayon wait) | |
| peak RSS, any leg (decimal GB) | 4.73 to 4.85 GB (Linux, `time -v`); macOS `ru_maxrss` 5.76 GB (peak footprint 4.72 GB) | **8 GB** (6.5 GB if only Linux) | 1.65x Linux, 1.39x macOS (6.5 GB: 1.34x Linux) |

- The current `kill` of 7,200 s per leg stays as the harness's last resort; the caps above are assertions. Pool-independent memory (4.73 to 4.85 GB over 1 to 8
  threads, spread 2.4 %) is why the memory margin can be smaller than the time margin.
- Under load the laptop gives 147 s of user CPU at 1 thread (M-series about 15 % faster than the EPYC at 1 thread), so a CPU cap measured on Colab is safe on the laptop;
  **wall on a loaded laptop is not** (247 s at load 100 to 200, over 40 minutes at load 430 for the same work): the wall caps belong to a quiet run (CI or Colab), as F9 says.
- Earlier figures (`exit-assembly.md`: 472 CPU s, 6 GB, 272 s wall under load, with `VOLFIT` and quality) are now 174 s and 4.8 GB: the interval-goal, class-cap and plan-reuse work cut it.
- Measuring RSS in the test: `ru_maxrss` of the child (`getrusage(RUSAGE_CHILDREN)`) is kilobytes on Linux and bytes on macOS.

## 6. What was not measured, and why

- **Per-edge goal histogram (whether S1 hits this workload)** and **the export span**: built (`instrumentation-full-unrun.patch`), but the laptop was at load 430 to 490 and
  the runs stalled (state `S`, CPU time frozen at 22.5 s for a 17x17 run; 0.7 CPU s in 15 minutes for the 3 s mini run), so both were killed. **Whether that was starvation or a hang of the added code was not established** (**the review established it: a deadlock in the patch, section 9**) (the known-good `smesh-instr` binary was not re-run beside it). No second Colab job was allowed. The export figures above are therefore a
  difference of runs, and the S1 share is an inference from the hex route, not a measurement here. A reviewer with a quiet machine: apply the patch, **first replace its `eprintln!("PROFX ...")` with a `prof::add` row (it deadlocks otherwise, section 9)**, build, run the
  script with `SM_MESHER_TIMERS=1` and read `PROFS goalhist.*`, `PROFX` lines and `PROFS export:*`.
- The sampler (`sample`) was not run: it needs a laptop that gets CPU. So the split of the 10 s outside the spans at 8 threads (JSON output, hashing, teardown) is open.
- Peak memory per stage. **Unexplained:** `commit` (12.18 s at 1 thread, 7.86 s at 8 threads, CPU 9.84 s inside the 8-thread leg: so some internal parallelism, 1.25x), merge (2.38 / 1.74), plan faces, plan edges and refresh copies ran 25 to 55 % slower in the 1-thread leg, while `default_size`, `preserve_volume` and `model.measure` matched to 2 %. A reviewer re-measuring `commit` should expect that spread.
- All Colab figures come from one runtime and one CPU model (EPYC 7B12); the three 8-thread repeats are within 5.4 % of each other. The 1-thread and 4-thread legs ran once.

## 7. Reproduce

- Stock legs and instrumented legs: `JOB_OWNER=smart-mesh job submit --worktree . --name w64-profile-quiet --high-mem --time-cap 150 --checkpoint 5 --cache smart-mesh --cache-path src --cache-path '~/.cargo/registry' -- '<rustup line>; <gcloud corpus line>; export SM_REFCORPUS_DIR=...; bash docs/design/w6/profile-w/colab.sh'` (the exact one-liner is in the job's `meta`; `job fetch ID DIR`), then `python3 docs/design/w6/profile-w/judge.py DIR/ID/out`.
- A span table locally: `git apply docs/design/w6/profile-w/instrumentation.patch`, `cargo build --release -p sm-cli`, then in a directory holding the deck's two XML files and the script `SM_MESHER_TIMERS=1 RAYON_NUM_THREADS=1 smesh --json run w.smesh 2> err.txt; grep PROFS err.txt`.
- The three largest spans for a reviewer to re-measure: `plan.edge_goals_wall` (88.15 s at 1 thread, 18.21 s at 8), `query:mesh.validate` (21.48 / 18.50), `loop.commit` (12.18 / 7.86); and `query:mesh.plan` (44.89 / 11.62) for the P1 claim.

## 8. For the combine

- No code, no pin, no test changed; `tools/ci/onethread.txt` and the global rows need nothing from this task. No downstream test was run (nothing changed in any crate).
- The exit test's caps (section 5) are for F9; the test file is not edited here.
- Proposed new items for the survey: P1 (plan query reuse) is not S3 (S3 is replans); a grep of `speed-survey.md` and `speed/*.md` for `mesh.plan` and `plan_query` finds nothing, and the W6-2 plan reuse is `mesh.auto` to `mesh.run` only. It is a small change with a large share on this script.

## 9. Review corrections (W6-4 combine, from the PROFILE reviewer)

- **The unrun patch hangs; it is a deadlock, not starvation.** `crates/sm-cli/src/main.rs` holds `stderr().lock()` on the main thread for the whole
  run. The `eprintln!("PROFX ...")` that `instrumentation-full-unrun.patch` adds inside the rayon goal job runs on a pool thread (also at
  `RAYON_NUM_THREADS=1`, where the job still runs on a pool thread), blocks on that lock, and the main thread waits for the job. Reproduced on Colab:
  the 8-thread leg froze after its first stderr line for 8 minutes (the run normally takes 90 s). Replacing that `eprintln` with a `prof::add` row
  fixes it. The patch now carries this warning in a preamble; the reproduce line of section 6 needs the same edit before it is applied.
- **Export, measured** (export span, reviewer run): `.exo` 0.67 s and OpenFOAM case 10.59 s at 1 thread (11.3 s in all); `.exo` 0.59 s and case
  7.15 s at 8 threads (7.7 s).
- **S1 goal histogram** (reviewer run, 1 thread): of the 5,816 goal jobs (2 passes x 2,908 edges), 1,056 take 50 ms or more and account for 74.4 of the
  84.1 CPU s (88 %). They are 528 edges, all of length 2.6264 (2 pi x 0.418): the top and bottom circles of the 264 thin gap annuli. At 8 threads the
  same bucket is 124.8 of 141.0 CPU s. This is consistent with S1 (cost concentrated on thin-face edges) but does not prove the sawtooth is the mechanism.
- **Stock binary re-measured** (reviewer, Colab job `20261215-004207`, same CPU model): 8 threads 78.7 s wall, 234.1 s user, 4,730,980 KiB; 1 thread
  174.8 s wall, 165.6 s user, 4,623,160 KiB; hashes `ef05c4498fc51634 0e74ba9b81aef51c` in every leg.
