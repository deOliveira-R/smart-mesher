# W6-4 report: wedge 17x17 profile, session and import follow-ups (combine)

Base: `ff9045dc` (main `e3e31cac` plus ruling F10 and the S1 census document, `s1-census.md`).
Merged tips, in order: PROFILE `0fe0e172`, SESSION `b9b62f01`, MODEL `7d768089`. The tasks own
disjoint paths (PROFILE `docs/design/w6/profile-w*`, SESSION `crates/sm-cli` and an
`sm-engine` test, MODEL `crates/sm-model`); every merge was clean and `Cargo.lock` did not change.
No task was left out.

One combine commit on top (`a166361f`) applies the reviewers' doc fixes (no code):
- `crates/sm-model/DESIGN.md`: the copy op runs `transform_fresh_cells`, and why (MODEL review).
- `crates/sm-engine/tests/it/determinism.rs`: the S22 test's doc comment no longer claims the
  batched directory sync, which only the siblings test reaches (SESSION review).
- `crates/sm-cli/DESIGN.md`: the liveness heading says "every wait outside a request is bounded";
  the unbounded wait for a request's reply and the slow-pager drop of a read-only command are
  stated (SESSION review).
- `docs/design/w6/profile-w.md` section 9 and a preamble in
  `profile-w/instrumentation-full-unrun.patch`: the unrun patch deadlocks (cause below), and the
  reviewer's measured export spans and S1 goal histogram (PROFILE review).

Every item is meant to be bit-identical: nothing is blessed in this wave. The combine gate checks
that (section 3).

## 1. Items

| Item | Survey claim | Worker, before to after | Review re-measurement | Identity evidence |
|---|---|---|---|---|
| **PROFILE** span profile of the real 17x17 on the wedge route (exit test W), F10 item 7 | never profiled | measurement only, no code. Colab EPYC 7B12, 4 cores x 2: 173.9 s wall at 1 thread, 93.9 s at 4, 79.4 / 83.7 / 81.8 s at 8; peak RSS 4.73 to 4.85 GB. Spans: edge goals 88.2 s (1 thr) / 18.2 s (8 thr), `mesh.validate` 21.5 / 18.5, `commit` 12.2 / 7.9, `default_size` 6.8 / 6.9, `mesh.plan` query 44.9 / 11.6 | stock binary, same CPU model: 174.8 s wall, 165.6 s user at 1 thread; 78.7 s wall, 234.1 s user at 8; RSS 4.73 GB (1 thr) and 4.84 GB (8 thr) (4,623,160 and 4,730,980 KiB x 1024 / 1e9). Export measured: 11.3 s at 1 thread, 7.7 s at 8 (worker's estimate was 17 / 8). Goal histogram: 528 edges (the 264 thin gap annuli's circles) take 88 % of goal CPU | every leg (1, 4, 8 threads, instrumented and stock, worker and reviewer) `ef05c4498fc51634 0e74ba9b81aef51c`, state `bbb449a0...e6`, equal to macOS; rows W1 to W6 pass |
| **S10, `sm-model` half**: `transform_fresh_cells` for the lattice copy skips the whole-model shared-shape scan (`sm-model`) | BEAVRS: about 9 % left after the `sm-topo` half (W6-3 report) | BEAVRS import to the refusal 7.10-7.15 s to 5.71-5.75 s user at 1 thread (1.24x), 8.09 to 6.47 s at 4 (1.25x); 17x17 import 1.40 to 1.13 s (1 thr), 1.07 to 0.89 s (4 thr); hex decks unchanged | the reviewer checked identity by construction (the skipped check cannot fire on fresh handles: every handle comes from `add_curve`/`add_surface`, which append) and by the tests; no separate timing in the report as handed over | whole `--json run` stdout hash equal base vs tip, 1 and 4 threads: BEAVRS `e51eb011559d99f8`, 17x17 `112ae2028e551a5c`, hex-y-7ring `13768223bec0e8d2`, hex-x-7ring `73b0822f8f20e087`, hex-y-mixed `8aa4b7042a42f9cd`; unit test: the checked public path still refuses a shared shape, the fresh path gives the same store hash on an unshared move |
| **S15** parallel per-piece moments (`sm-csgbrep`) | about 1.05x at 4 cores, 1.1x after S11 | **dropped**: measured nil (worker). hex-y-7ring at 4 threads, user CPU, S10 alone against S10 + S15, three pairs: 12.74 / 12.96, 12.86 / 13.07, 12.48 / 11.91 s (logs `scratchpad/w64-model/hex4b.log`) | not applicable | nothing from it is in the tip; the S15 build gave the same stdout hashes |
| **S21 follow-ups**: bounded warm waits, typed `project busy: warm server pid N`, stdin params read before connecting (`sm-cli`) | (W6-3: per extra call tet 7 s to 0.02 s) | robustness only, no speed claim; 10 warm tests pass, incl. a slow-stdin test (stdin 5 s late, read bound 2 s: exit 0, state hash equal to cold) and the stalled-client bound | reviewer: fmt, clippy `-D warnings` and `disallowed_methods` clean; no pin moved | warm-vs-cold state hash equal at 1 thread and the default pool |
| **S22 test**: 70 sibling nodes at one depth (parallel level write, batched directory sync) (`sm-engine` test) | (W6-3: about 2x on op-loop scripts) | test only: one save equals a save per op, files and state hash, at 1 and 4 threads | reviewer ran `determinism::` | the test itself; it runs in the one-thread list (`sm-engine determinism::`) |

## 2. What the profile says (for the next wave)

At the default pool the exit script is 82 s wall (Colab, 4 cores); 49 s of the 72 s of spans are
serial. Ranked remaining gains at 8 threads (profile-w.md section 4):
1. **P1 (new, not in the survey)**: the script's `mesh.plan` query re-plans what `mesh.auto` just
   planned; serving the kept plan saves 11.6 s (16 %), bit-identical by construction.
2. **S1**: about 7.5 s after P1 (15 s without it), from the hex prototype; the reviewer's
   histogram puts 88 % of goal CPU on the 528 thin-annulus circles, consistent with S1. Needs the
   F10 item 1 ruling (census in `s1-census.md`).
3. **S9** parallel `mesh.validate`: est. 13 s (18 %).
4. **S5** size-field build: est. 5.3 s (7 %), needs an additive `sm-topo-api` method.
Threading alone gives at most 1.48x; P1 + S1 + S9 + S5 bring the spans from 72 to about 34 s.

**Proposed caps for exit test W (F9), for the user to rule on; not added to the test:**

| quantity | measured (Colab, quiet) | proposed cap | margin |
|---|---|---|---|
| wall, 1-thread leg | 173.9 s | 600 s | 3.5x |
| wall, default-pool leg | 79.4 to 83.7 s | 300 s | 3.6x |
| wall, whole test (both legs) | about 256 s | 900 s | 3.5x |
| CPU (user+sys), 1-thread leg | 173.5 s | 400 s | 2.3x |
| CPU, default-pool leg | 239 to 246 s | none (grows with thread count) | |
| peak RSS, any leg | 4.73 to 4.85 GB Linux; 5.76 GB macOS `ru_maxrss` | 8 GB (6.5 GB Linux only) | 1.65x Linux, 1.39x macOS |

Wall caps belong to a quiet machine (CI or Colab), not the shared laptop.

## 3. Combine gate

Local, macOS arm64, shared laptop under load 270 to 380, on the combine tree (merges plus the doc
commits; no crate code beyond the three tips):
- `cargo fmt --all -- --check`: rc 0.
- `tools/ci.sh` (PyYAML through a `--system-site-packages` venv): **rc 0**, no FAILED line;
  5,791 passed, 0 failed, 77 ignored over all `test result` lines (cargo test, nextest not
  installed). shellcheck, ruff and mypy not installed locally (skipped with the script's message).
- One-thread list: 51 packages, 225 filters, 788 of 4,830 runnable tests (was 787 of 4,822: the
  new sm-engine siblings test is picked up by the existing `determinism::` filter). No new filter
  is needed: the new tests are a slow-stdin warm test and two `xform` unit tests, none pinned or
  1-vs-N. The totals comment in `tools/ci/onethread.txt` is updated.
- `SM_CI_DEFAULT_FEATURES=1` step (`cargo test --workspace --exclude sm-py --no-fail-fast`): rc 0.
- `crates/sm-py/ci/py.sh`: rc 0 (`py.sh: ok`).
- `tools/census/census.sh --no-linux --compare docs/design/w6/census-base.txt`:
  **0 differing of 300 keys**.
- `tools/bless.sh --check all --no-linux`: rc 0; `expected.txt`, `census-base.txt`,
  `expected_sha256.txt`, `flat_golden.rs`, `dist.sha256` unchanged, census-merge 0 changed rows.
- Intake (`milestone_w5_intake`, `SM_REFCORPUS_DIR` set): 3 passed, table unchanged, no bless.
- `viewer_live_smoke`, which timed out in the SESSION worker's run under load 575, passed here.

## 4. Left out, and open

Left out of the combine: no task. Left out within a task: **S15** (parallel per-piece moments),
dropped by the MODEL worker because the gain measured nil (section 1).

Open:
- **The unrun instrumentation patch deadlocks** (`profile-w/instrumentation-full-unrun.patch`):
  `sm-cli/src/main.rs` holds `stderr().lock()` for the whole run, and the patch's `eprintln!`
  inside the rayon goal job blocks on it. Replace it with a `prof::add` row before use.
- **P1** (plan query reuse) is a new survey item; not ruled, not scheduled.
- **S1** waits for the user's choice (F10 item 1).
- **The 10 s outside spans at 8 threads** (part is a 293 MB `delta.created` in the `mesh.run`
  JSON event) is not split; the sampler did not run.
- **SESSION**: the worker did not run the full one-thread crate pass, the intake test or the
  downstream crates under load; the combine gate covers them. `viewer_live_smoke` timed out once
  in the worker's run under load 575 (Playwright `page.goto`); see section 3.
- **Exit-test caps**: proposed above, for the user.
