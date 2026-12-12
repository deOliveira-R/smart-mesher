# W6-0a NEXTEST pilot: cargo-nextest for the default-threads test pass

Start commit `9adcf2cc` (GATE). Result: **proceed**. No file under `crates/*/src` changed; no pin,
golden, census row or `expected.txt` row moved; no test deleted, weakened or ignored.

## Measurement (macOS arm64, 10 cores, warm target, default threads)

Workspace minus sm-py, `--all-features`, `--no-fail-fast`, test run only (the test-profile build
was done before; the nextest run shares its artifacts). `W3B_PYTHON` set from
`tools/ci/w3b_wheel.sh` as ci.sh does. Alternating order nextest, cargo test.

| run | `cargo test` | `cargo nextest run` | faster |
|---|---|---|---|
| 1 | 503 s | 318 s | 36.8 % |
| 2 | 504 s | 312 s | 38.1 % |
| 3 | 517 s | 316 s | 38.9 % |

A fourth nextest run, with `.config/nextest.toml` in place (timing group): 316 s (319 s wall incl.
startup). Machine user CPU 1973 s in 319 s wall: about 6.2 cores busy, against a serial binary
sequence in `cargo test` that leaves cores idle in the tail of each of the 127 binaries.

Sets (compared by test name and status, parsed from the two logs): 4662 pass, 0 fail, 73 ignored
(cargo test) / 73 skipped (nextest) on every run; identical. The only textual difference is that
libtest prints `... - should panic` after three `#[should_panic]` names. No flaky test over the
three pairs plus the fourth nextest run.

Doctests: nextest does not run them. The workspace has exactly 1 (`cargo test --doc`, 9 s), kept
as its own step in ci.sh.

A first attempt without `W3B_PYTHON` failed one test (`milestone_w4_pin::decompose_plan_...`):
`tools/w3b_python.sh` rebuilds a shared venv (`target/tmp/w4-venv`) when the variable is unset, and
under nextest several such tests run at once (it was already a race between threads under
`cargo test`, which ci.sh avoids by building the wheel once). Not a nextest defect; the gate
always sets `W3B_PYTHON`. Anyone running `cargo nextest run` by hand without maturin or the
variable may see that race.

## Hazards checked

- (a) Oversubscription. Each process has a full rayon pool. Tests asserting a wall-clock budget
  are in the serial group `timing` (`.config/nextest.toml`, max-threads 1): binaries `perf`,
  `iia`, `polish0`, `analytic_bench` and sm-cli `milestone_w5_intake` (kept separate by testbin.md
  rule 5; its intake_table kills and fails a row that runs past `budget_s`). The group only
  serialises these tests among themselves: each still runs beside up to N-1 tests outside the
  group, as under `cargo test` (N test threads in one binary, each with a full rayon pool), so the
  load is about the same as before. Giving a test the whole machine would need
  `threads-required = "num-test-threads"`, which would make the 208 s intake_table run alone and
  cost most of the gain. sm-topo-api `reference_only` checks its time only
  in release, so it stays out of the group. Budgets in the `it` binaries and in `src` unit tests
  (sm-scheme-pave, sm-tess, sm-server) are 5 s to 60 s or `cfg!(debug_assertions)`-gated and
  passed on 10 cores; they cannot be selected by binary and are not grouped. Allocation-counting
  tests (`#[global_allocator]`) are per process anyway and are better isolated under nextest.
- Slowest tests (review): sm-cli `platform_pins::identity_hashes_match_expected_on_every_platform`
  (about 266 s, and nextest starts it second to last, 4661/4662) is slower than `intake_table`
  (208 s). On the 4-core runner that late test may set the tail of the pass; follow-up: a nextest
  override `priority` for it, or splitting the test.
- (b) Fixed scratch paths. Every `temp_dir()` path in tests is keyed by `process::id()` (more
  unique now, one pid per test) or a per-test tag. Nothing shared across tests broke in 4 runs.
- (c) Parsers of libtest output. `tools/census`, `tools/platform`, `tools/conformance.sh`,
  `tools/intake/run.sh` and `tools/ci/onethread.py` all run their own `cargo test` /
  test-executable invocations; none reads the output of the default-threads pass. Unchanged.
- (d) `flat_golden:: --nocapture` step: kept on `cargo test` (nextest would also hide the tuples).
- (e) The filtered one-thread pass (`tools/ci/onethread.sh`, non-zero-match guarantee) and the full
  one-thread pass on main stay on `cargo test`, as the task allows. Moving the full pass to
  nextest is the obvious next saving on main (about 15 min there) but is not measured here.
- (f) Tests that pass only after another test in the same process: none seen; all 4662 passed
  one process per test.

## Changes

- `.config/nextest.toml`: new (fail-fast off, `timing` group).
- `tools/ci.sh`: default-threads pass uses `cargo nextest run ...` plus `cargo test ... --doc`
  when `cargo nextest --version` works; otherwise the old `cargo test` line. Prints which one ran.
  The local Mac has no nextest and keeps working unchanged.
- `.github/workflows/ci.yml` job `gate`: `taiki-e/install-action@v2` with
  `tool: cargo-nextest@0.9.152` (prebuilt binary, version pinned; no cargo install). The action
  tag follows the other actions in the file (`@v4`), not a commit SHA. The `default-features` job
  is unchanged (it runs `cargo test`; moving it is a follow-up).
- The nextest run reuses the `cargo test` build (same profile, features and targets): no
  recompile in the gate.

## Expectation for the GitHub runner (4 cores)

Not measured. The gain comes from filling idle cores: `cargo test` runs the 127 binaries one
after another, so cores idle in each binary's long-test tail (here about 40 % of 10 cores).
With 4 cores there are fewer idle cores to fill, so the gain is smaller: I expect roughly
15 to 25 % of the 14.5 min pass 1 (2 to 4 min), and less than the 37 % seen locally. The
oversubscription risk is also higher in relative terms (4 processes, each with a 4-thread pool),
which is why the timing group exists. Pass 2 (one thread) and the build do not change. The
GitHub run on push to main is the first real number; read it from the `Summary [...]` line.
