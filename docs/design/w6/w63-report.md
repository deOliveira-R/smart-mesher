# W6-3 report: speed, bit-identical items of the survey (combine)

Base: `0af639dd` (the speed survey, `speed-survey.md`; rulings F7 to F9). Merged tips, in order:
TRI `366d7d87`, TOPO `2673632d`, BOOL `50dc5ae6`, POLY `e6e11646`, SESSION `9d6ccb0c`. The tasks
own disjoint crates and every merge was clean; `Cargo.lock` did not change. No task was left out.
One commit of BOOL is reverted on top of the merges: S12 (`75667413`), see section 2.
Platform of every measurement: macOS arm64 laptop, shared with other agents, so the figures below
are user CPU seconds or retired instructions, not wall time, unless stated.

Every item is meant to be bit-identical: no pin is blessed in this wave. The combine gate checks
that (section 3).

## 1. Items

"Worker" is the task's own before/after; "review" is the reviewer's independent re-measurement on
its own release binaries built at the base and at the tip. Hashes compare the base binary with the
new one and 1 thread with 4.

| Item | Survey claim | Worker, before to after | Review re-measurement | Identity evidence |
|---|---|---|---|---|
| **S2** trimesh skips the size query it discards (`sm-scheme-tri`) | N5 wedge 146.0 G to 109.2 G instructions (1.34x); tet n2z0.05 1.27x | N5 wedge 146.5 G to 109.3 G instructions, user 17.2 to 12.8 s at 1 thread (1.34x); same ratio at 4 threads | N5 wedge 145.9 G to 109.1 G instructions at 1 thread, 146.0 G to 109.2 G at 4 (1.34x); tet n2z0.05 75.5 G to 59.5 G (1.27x) | `driver_hashes` and `kernel_hash` dump byte-identical (1 and 4 threads); end-to-end N5 wedge `efd08d01997dde37 1ab173975f1f071f` and tet n2z0.05 `17e5504633aaefb7 0da9126325602d2a`, equal to the survey, old and new, 1 and 4 threads |
| **S10** lattice copy, `sm-topo` half: handle-to-users index (`sm-topo`) | BEAVRS 1.95x for the whole fix (Amdahl cap about 2.4x) | BEAVRS import to the refusal 36.90 to 16.87 s at 1 thread (2.19x); 17x17 1.61 to 1.44 s; hex decks unchanged | BEAVRS 33.97 to 16.12 s at 1 thread (2.11x), 36.28 to 16.25 s at 4 (2.23x) | whole `--json run` stdout hash equal on BEAVRS (`f0249300dba5beac`), 17x17, hex-x, hex-y, hex-y-mixed, at 1 and 4 threads |
| **S11** box reject before the curve-curve solver (`sm-boolean`) | hex 7-ring 1.90 to 1.93x | hex-y-7ring 19.62 to 10.43 s at 1 thread (1.88x), 19.54 to 10.87 s at 4 (1.80x) | hex-y-7ring 18.8 to 9.9 s at 1 thread (1.89x), about 1.8x at 4; hex-x-7ring 19.35 to 10.32 s (1.87x) | whole JSON stdout hash (with entity ids) equal base vs tip and 1 vs 4 threads: hex-y `13768223bec0`, hex-x `73b0822f8f20`; property test: the reject never drops a pair the full test intersects |
| **S12** imprint measures only touched volumes (`sm-boolean`). **Reverted in the combine** | cube ceiling 1.7x (measures skipped entirely) | no gain: cube 16.7 to 17.0 s for both binaries; on current main every measured volume was already a touched one (938 imprints measured 394 volumes) | no gain attributable to S12 | cube whole-output hash `fd0af96877` equal |
| **S14** BEAVRS merge phase: `merge_check_until`, no per-pair allocation in the overlap analysis (`sm-boolean`, `sm-csgbrep`) | factor unmeasured; about 39 % of BEAVRS | not in the worker's report as handed to the combine (the text was cut) | BEAVRS (BOOL tip alone, S11+S12+S14) 36.16 to 31.32 s at 1 thread (1.15x), 36.14 to 30.33 s at 4 (1.19x); cube 16.28 to 14.16 s (1.15x) | BEAVRS output `e51eb011559d`, cube `fd0af9687754` equal; poly2 proptest compares against the allocating reference |
| **S18 (b, path half)** `polydata::build` computes each slot path once, in a fixed-chunk rayon pass (`sm-poly`) | (b) about 1.5x on `to_poly` wall at 4 cores (estimate) | (worker's figures, from its timing probe) dualize 5.14 to 3.60 s at 1 thread, 3.08 to 1.79 s at 4 (1.7x); whole s4_poly script user 26.5 to 23.9 s; peak RSS 1 to 2 % lower | the reviewer re-ran the identity checks, not the timing. The worker's A/B logs of the s4_poly script (`/usr/bin/time -l`) give 233.8 G to 228.2 G instructions at 1 thread (-2.4 %; the script is dominated by meshing) | whole-session `state` digest `1e03c897...` equal for old and new at 1, 4 and 8 threads; 40^3 Kuhn lattice Planar and Keep hashes equal; new test `acc7b_determinism_across_path_chunks` (several chunks, 1 vs 4 threads) |
| **S22** one save per CLI command, parents-first node writes (`sm-engine`, `sm-cli`) | 12 to 15x on op-loop scripts | not in the worker's report; the worker measured S21 only | op-loop script 6.08 to 3.25 s wall at 1 thread (1.9x), 6.37 to 2.70 s at 4 (2.4x) | state hash `c11449d1...` equal and the project trees equal file by file (206 files); one-save vs per-op tree equality test at 1 and 4 threads; crash sweep of a batch save |
| **S21** warm per-project server behind `--warm` (`sm-cli`) | per extra call hex 1.7 to 0.04 s, tet 28 to 0.13 s | per extra `apply`: tet N2 8.01 s (25.6 CPU s) to 0.06 s; hex 1.39 to 0.04 s | per extra call: tet N2 7.0 s (23.8 CPU s) to 0.02 s; hex 1.10 to 0.02 s | cold and warm state hash equal (tet `dd0211c0...`, hex `6e40850a...`); cold-vs-warm oracle test at 1 and N threads |

Notes on the factors:
- **BEAVRS** gains from both TOPO (S10) and BOOL (S11, S14). Each figure above is one task's tip
  against the base; the combined tree was not timed on BEAVRS, so do not multiply the factors.
- **S22** gives about 2x, not the survey's 12 to 15x. A chain of nodes still syncs the file and
  the directory once per node, so a parent is durable before its child: `Timeline` (frozen
  `sm-op-api`) refuses to load an orphan node (`UnknownParent`). One barrier per script needs
  either an `sm-op-api` change (load tolerates orphans no ref names) or a ruling on relying on
  rename order. Open item.
- **S10** is the `sm-topo` half only. The `sm-model` half (`transform_cells` scans per copy) is not
  done. 2.1 to 2.2x is measured against the survey's cap of about 2.4x for the whole fix.
- **S18** is the path half of (b). The per-cell emit stage stays serial: a probe measured it at
  about 0.085 s per build round against 0.23 s for the paths.

## 2. Left out, and open

Left out of the combine: no task. One commit is reverted: S12 (below).

Not done, or open, from the task and review reports:
- **S10, `sm-model` half.** The worker asked for a frozen `handle_users` on `TopoView`/`TopoHost`.
  The reviewer showed it is not needed for the hot path: `build_copy` makes fresh curve and
  surface handles per copy, so the shared-shape check in `transform_cells` (`xform.rs:454-466`)
  cannot fail there and can be skipped for internal callers, in `sm-model` alone. About 9 % of
  BEAVRS is left there.
- **S12, reverted** (commit `d3a53926` on top of the BOOL merge). It brought no measured gain, and
  it narrowed the `bool.imprint_incomplete` outcome check: a volume in an active group that owns
  no cut face but shares an edge that `arrange::apply` splits was no longer measured, so an edit
  bug that corrupts that neighbour would not fire. The BOOL worker said the combine may drop it
  with no loss and its reviewer recommended dropping it. Undo the revert to restore it.
- **S15** (parallel per-piece moments) was not done.
- **S18** per-cell emit (above); peak memory of `to_poly` alone not measured (SlotPaths lives for
  the whole build; about 4 bytes per path point and 1 per slot).
- **S21 liveness.** A warm client that stalls mid-command (Ctrl-Z, `smesh log | less` with a full
  pipe) blocks every later call on the project with no message and no end: the server reads with
  no timeout after hello, and the client's hello and `retire` wait with no timeout. Reproduced by
  the reviewer. Needs bounded waits with a "project busy" error, or a ruling and a line in
  `crates/sm-cli/DESIGN.md`.
- **SESSION doc nits:** `crates/sm-cli/DESIGN.md` line 178 has a broken sentence and "about
  640 MB" against 343 to 347 MB measured; line 52 "Read-only commands never save" is no longer
  true under S22. The engine identity test with 70 chained ops does not reach the parallel
  per-level write path; a case with at least `PAR_MIN` siblings at one depth is missing.
- **S2 nit:** `measure_angles` returns a `Measure` whose `r_over_h` is the raw circumradius;
  no caller reads it. The pop-time re-measure in `refine` (about line 234) is a later candidate.
- **TOPO nit:** `alloc`, `set_carrier_raw` and the carrier undo clone the carrier for the index.
- **BOOL nit:** `merge.rs` `analyze` clones the vertex pairs for nothing.

## 3. Gate on the combined tree

Run twice, macOS arm64, nothing blessed: on the combine with the S12 revert, and again after
main (W6-2, PR #36, `e2cab859`) was merged in (the only conflict was the totals comment of
`tools/ci/onethread.txt`). Both runs gave the same results; the figures below are from the second,
and its census compares against main's `census-base.txt`:

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | clean |
| `tools/ci.sh` | rc 0; 5782 tests passed, 0 failed (cargo test; nextest not installed); one-thread pass 51 packages, 225 filters, 787 of 4822 runnable tests |
| default features (`cargo test --workspace --exclude sm-py --no-fail-fast`) | rc 0 |
| `crates/sm-py/ci/py.sh` | rc 0 |
| `tools/census/census.sh --no-linux --compare docs/design/w6/census-base.txt` | **0 differing of 300 keys** |
| `tools/bless.sh --check all --no-linux` | rc 0; every pin file unchanged (expected.txt, census-base.txt, golden files, rt-bench, flat_golden, view dist); Linux rows not checked here |
| intake (`milestone_w5_intake`, `SM_REFCORPUS_DIR` set) | 3 passed; table equal to `tools/intake/manifest.json` |

The W6-3 tips change none of `Cargo.lock`, `tools/platform/expected.txt`,
`docs/design/w6/census-base.txt` or `tools/intake/manifest.json`.

Pins: **none moved**, inside any crate or global. No test was deleted, weakened or ignored by any
task (reviewers' checks; SESSION rewrote one unit test's fake client to send `session.open` as the
real client does, with the same assertions).

`tools/ci/onethread.txt`: the combine added `acceptance::acc7b_determinism_across_path_chunks`
(POLY's new 1-vs-4-thread test) to the `sm-poly` line, which the existing `acc7_determinism` filter
did not match, and updated the totals line. The SESSION 1-vs-4-thread tree test is in
`sm-engine` `determinism::`, already listed. The cold-vs-warm oracles set `RAYON_NUM_THREADS` on
their child processes themselves, so a second run in a one-thread process adds nothing.
