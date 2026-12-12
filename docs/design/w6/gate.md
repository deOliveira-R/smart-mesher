# W6-0a GATE: CI gate cost (ruling F1 items 2 and 3, F2)

Start `250e2bfb` (main `e17a03ed` + F2). Files: `tools/ci.sh`, `.github/workflows/ci.yml`,
`tools/ci/onethread.{sh,py,txt}` (new). No file under `crates/*/src` changed; no pin, golden,
`tools/platform/expected.txt` row or `docs/design/w5/census-base.txt` row touched (C3). No test was
deleted, weakened or newly ignored. `tools/platform/ci_print.sh` itself is unchanged (only its step
condition changed).

## Items and commits

| item | commit subject | change |
|---|---|---|
| 1 | hash print only on failure | step `Platform hashes` runs with `if: failure()` |
| 2 | filtered one-thread pass | `tools/ci/onethread.txt` + runner; `SM_CI_FULL=1` keeps the full pass |
| 3 | feature sets | the `flat_golden --nocapture` step uses the workspace feature set (no recompile) |
| 4 | default-features job | ci.yml job `default-features`; `SM_CI_DEFAULT_FEATURES=1` in `tools/ci.sh` |

## Item 1: hash print only on failure

`ci_print.sh` costs 14m50s on GitHub and its output is read only to learn the Linux value of a row
that moved. The step now has `if: ${{ failure() }}` (a cancelled run does not print either). How a
later sub-wave reads the values: it edits the pins, the pin tests of the gate fail on the old
`expected.txt` rows (`platform_pins`, `flat_golden`, the milestone pins), the step then runs in the
same job and prints the recomputed lines and their diff. The step comment in ci.yml says so.
`grep -rn ci_print tools docs/design/w5 docs/design/w6 .github`: readers are `tools/ci.sh` (a
comment, updated), `docs/design/w5/rulings.md` (OR-w, waiver text), `w5-report.md` (history rows)
and `census-base.txt` (a note line). Nothing parses its output on a green run. Not changed on
purpose: the step stays in the `gate` job (it needs the built `target`).

## Item 2: filtered one-thread pass

Before: pass 2 repeated the whole suite under `RAYON_NUM_THREADS=1`. After
(`tools/ci.sh`): `SM_CI_FULL=1` runs that full pass; otherwise `tools/ci/onethread.sh`. `ci.yml`
sets `SM_CI_FULL` to `1` on `push` (main keeps the full backstop and the cache it saves) and `0` on
pull requests.

Runner (`tools/ci/onethread.py`, started by `onethread.sh`):

1. `cargo test --workspace --exclude sm-py --all-features --no-run --message-format=json` gives the
   test executables per package; each is listed with `--list` and `--list --ignored`, so a filter is
   checked against the tests that will actually run (a filter that only matches `#[ignore]` tests
   fails too).
2. It FAILS (rc 1, message on stderr) when a filter of a line matches no runnable test of that
   package, when a package with runnable tests has no line, when a line names an unknown package
   or has no filter. Checked by hand: an added `sm-view nosuchtest` line and a deleted `sm-fmath`
   line gave `rc=1` with both messages.
3. It runs ONE `cargo test --workspace --exclude sm-py --all-features --no-fail-fast -- <all
   filters>` under `RAYON_NUM_THREADS=1`. Not one `cargo test -p <pkg>` per line: `-p sm-rt
   --all-features` unifies features differently from the workspace run and recompiled 39 units in
   the test profile (measured, see item 3). Consequence: a filter also runs in other packages when
   it matches there (`cli::`, `pin::`, `fmath::`, `freeze::`); that only adds tests.
   `--check` verifies the list without running; `--dump FILE` writes `package<TAB>test`.
4. `sm-py` is outside the workspace run (as in pass 1); its own `RAYON_NUM_THREADS=1 cargo test -p
   sm-py` step stays, and so does its `host.rs` child-process determinism test.

How the entries were chosen (51 packages, every package with runnable tests has a line, 214
distinct filters (215 after review 3, 217 at the combine), 772 of 4662 runnable tests; `onethread.sh --check` at the combine):

- (a) Determinism: every test named in the audit tables of `testbin.md`, found by listing the tests
  of each package and grepping for `determinis`, `thread`, `bit_identical`, `identical_across`,
  `one_thread`, `1_and_n`; irregular names are explicit (`a11_determinism::`, sm-sizing's root
  tests `exhausted_path_is_identical...` and `identical_across_threads_runs...`, `cellindex::...`,
  `world::acc7_world_bundle...`, sm-scheme-tet `a15`/`a16`/`a17`, sm-poly `voro::acc7`). Every
  entry was verified by the runner (zero matches fail).
- (b) Pins and goldens, found by grepping `crates/*/tests` and `crates/*/src` for hash literals
  (about 130 files; most hits are RNG and FNV constants; the hits were triaged by name, not each read in full, and the review found three pins this missed, listed below), `golden`, `expected`,
  `include_str!`, `const ...HASH|GOLDEN|PIN|EXPECTED`, and the `golden/` directories:

| crate | what pins | entry |
|---|---|---|
| sm-cli | `identity_hashes_match_expected_on_every_platform` (`platform_pins`), `milestone::milestone` (W2, compares Threads::One with Default), milestone pins w3a, w3b, w3c, w4_pin, w4_poly, w4_regions, w5_transport, `binary::output_is_identical`, `table_is_deterministic` (intake binary) | whole files |
| sm-rt | `flat_golden`, `keys` (PINNED), `hex_graze_mesh`, `w4_0_3::plain_cell_sets_smrt_bytes_are_unchanged` (ContentHasher of the .smrt bytes and structure_hash), determinism tests incl. `bridge_op::seed_defaults_to_zero` (pools 1 and 4) and `analytic_world::check_overlaps_is_deterministic_across_threads_and_runs` | files and names |
| sm-rt-bench | `cases` (`expected_sha256.txt`), `bench`, `smrt` hashes | `cases::` and names |
| sm-mesh, sm-mesh-api | `contract_w0f`/`w0f` GOLDEN_*, freeze, validate_hash | whole files |
| sm-op-api, sm-model-api, sm-geom-api, sm-scheme-api, sm-rt-api | `freeze`, `api` GOLDEN_NODE, `hash::tests` | `freeze::`, `api::` |
| sm-exodus | `REGRESSION_HASH_20_CUBED` and the writer tests | `exodus_write::` |
| sm-meshio | format goldens and byte-identical writers (`include_str!` in cgns, fluent, smsh11) | the format files |
| sm-csgio, sm-diag, sm-lang, sm-mcp, sm-protocol, sm-testkit | `golden/` directories (`content_hash_golden`, `golden`, `parse_golden`, `run_golden`, `session.out.jsonl`, `wire`, `validate_golden`) | the golden modules |
| sm-fmath, sm-geom-api `fmath::tests` | pinned function values | whole |
| sm-model | `vtopo::an_overlay_state_hash_is_pinned` (`Hash256(83cf0a9aba4e)`, added in review 3) | name |
| sm-core | `geom::tests::rotation_in_range_bits_unchanged` (ROT_BITS_A/B f64 bit pins) | name |
| sm-rt-api (also in the row above) | `world::tests::hex_y_rows_centres_and_hashes` (Rect and Hex world content_hash pins) | `world::tests::hex_y_rows` |
| sm-poly | PIN_* tuples (`htet_closure`, `mixed`), `sweep`, `star_cyl`, `dual_wall` | whole files |
| sm-modify | `local_bytes` digest, `op_level` pin decks | whole files |
| sm-server | `regions_split` (pin.smsh, pin.smrt sha), `export_wire`, `auto_select` pins | names and files |
| sm-scheme-tet | `int7` constants, `near_flat`, `non_manifold_fixture` | whole files |
| sm-boolean | `defeature` (`include_str!` manifest) | whole file |

Second review additions: sm-rt `w4_0_3::plain_cell_sets_smrt_bytes_are_unchanged`, sm-rt-api `world::tests::hex_y_rows`, sm-core `geom::tests::rotation_in_range_bits_unchanged` (`onethread.sh --check`: 51 packages, 214 filters, 769 of 4662 tests; sm-core 2 of 13, sm-rt 28 of 211, sm-rt-api 13 of 100).

Third review additions: sm-model `vtopo::an_overlay_state_hash_is_pinned` (hash literal in `crates/sm-model/tests/it/vtopo.rs`; the sm-model line had only `vtopo::virtual_ops_are_deterministic`). `onethread.sh --check` now: 51 packages, 215 filters, 770 of 4662 tests. Run after the fix: rc=0, 874 passed, 0 failed, 3 ignored (the sum of the `test result` lines; log `/private/tmp/claude-501/s/606246766085/scratchpad/w60a2-GATE-rev3-run.keep.log`).

Review additions (Opus review): the audit table's "(+n)" 1-vs-N tests that no earlier filter matched (sm-smooth `set_select::`, sm-poly `robust::split_cells...` and `agglomerate::s2_...`, sm-meshio `foam_split::...`, sm-fem `select_export::...`, sm-testkit `w3_fixtures::surface_fixtures...`, sm-mesher `volfit::`/`voltet::same_input_same_state_hash_and_node_bits`, sm-math `deterministic_across_threads`; at the combine, after the GATE review: sm-testkit `w3_fixtures::lattice_construction_is_deterministic` and sm-quality `stats::histogram_matches_a_naive_count_for_any_thread_count`, neither asserting a pinned value), and the sm-view golden `fixtures::hexbox_fixture_is_current` (filter widened to `fixtures::`).

Not listed on purpose (checked at the combine against the "checked by" column of `pins.md` with
`onethread.sh --dump`): the OpenMC oracle tests (sm-csgio `openmc_oracle`, most of `openmc_hex`;
sm-csgbrep `oracle`, `oracle_mesh` except its one-thread test; sm-rt `openmc_hex`) compare with
external OpenMC values (cell membership, chords within a tolerance), not with a pinned bit pattern
of our output; sm-view `assets` hashes committed bytes of `web/dist`, which no thread count can
change; sm-cli `milestone_w5_intake` checks manifest counts and verdicts (no hash) and costs about
208 s. All of them run in pass 1, and on main in the full one-thread pass.

Rule used: a file with any asserted hash, golden or pin is included whole (cheap, one process);
a determinism test is included by name. sm-modify (F2): its determinism tests compare a pool of 1
with the DEFAULT pool, so they are meaningful only in pass 1; they are not listed by name (the
pin files are, and `op_level` contains one of them, which passes trivially with a default pool of
1). The list file says so.

Local measurement (macOS arm64, 10 cores, shared host, warm `target`, same machine, run one after
the other):

| pass | wall | tests passed | ignored |
|---|---|---|---|
| full `RAYON_NUM_THREADS=1 cargo test --workspace --exclude sm-py --all-features` | 13m17s | 4663 | 73 |
| `tools/ci/onethread.sh` (listing 38 s + run), **pre-review** (750 listed; not comparable to the current list, see "Combined result") | 4m30s | 822 | 3 |

Expected on GitHub: pass 2 was about 15.1 min; at the same ratio (0.34) the filtered pass is about
5 min, a saving of about 10 min on pull requests (none on push to main, which keeps the full pass).
The combine measures the real one.

Why the full pass can shrink: the audit shows every crate compares 1 thread with N in process, so
the full pass 2 only adds (i) the pin tests in a one-thread process, which the list keeps, (ii)
the default pool of 1 for tests that hit rayon without a pool of their own, which main's full
backstop keeps.

## Item 3: feature sets

Step list of `tools/ci.sh` and what each step guards (before; the column "units" is the number of
workspace-crate units cargo (re)built when the step ran after the previous ones in this order, from
a warm `target` that already held the all-features test-profile build; local, dev profile for the
non-test steps, `steps.sh` in the scratchpad):

| # | step | guards | workspace units, time (local) |
|---|---|---|---|
| 1 | `cargo fmt --all -- --check` | formatting | n/a |
| 2 | `cargo build --workspace --exclude sm-py --all-features` | normal-build feature set (no dev-dependency features) compiles | 51, 30 s |
| 3 | `cargo build -p sm-py` | sm-py without `python`, normal features | 46, 25 s |
| 4 | sm-rt-capi `--no-default-features --features stubs` tests, own target dir | `smrt_open` unsupported path | own directory |
| 5 | `cargo test --workspace ... --all-features` (pass 1) | the suite | test profile, 15m22s on GitHub |
| 6 | `cargo test -p sm-rt --all-features --test it flat_golden:: -- --nocapture` | prints the flat_golden tuples into the log | **39 test-profile units recompiled** (measured: `-p sm-rt --all-features --no-run` on a warm all-features build) |
| 7 | `cargo test -p sm-py` | sm-py tests with dev-dependency features | 47, 130 s (no-run) |
| 8 | pass 2 (full) | one-thread | now item 2 |
| 9 | `RAYON_NUM_THREADS=1 cargo test -p sm-py` | `host.rs` determinism_threads | none |
| 10 | clippy `--workspace --exclude sm-py --all-targets --all-features -D warnings` | lints incl. tests | 51 checks |
| 11 | clippy `--workspace --lib --bins --all-features -- -D clippy::disallowed_methods` | C12: no platform libm in lib/bin code | 52 checks + the third-party crates |
| 12 | clippy sm-rt-capi stubs (own target dir) | stubs configuration lints | own directory |
| 13 | clippy `-p sm-py --all-targets` | sm-py lints | 48 checks |
| 14 | `cargo doc` workspace and sm-py | rustdoc `-D warnings` | 101 and 46 docs |
| 15 | graph.py, shellcheck, refcorpus unittest, ruff, mypy | tooling | n/a |

Counting method: each cargo step ran in order, output captured, lines `Compiling|Checking|
Documenting` ending in a path under `crates/` counted; a second run of step 10 right after step 11
rechecked all 51 units again (the clippy `-- -D ...` arguments are part of the fingerprint), which
shows the alternation.

Findings.

- Steps 2, 3, 5, 7, 10, 11, 13, 14 each compile or check the workspace under their own feature set
  or flags. Cargo keeps one artifact set per feature set, so running each once costs its own
  compile and nothing is thrown away between them. The sets differ for real reasons:
  - 2 vs 5 (`build` vs `test`): dev-dependency features are unified only into the test build. A
    feature a dev-dependency turns on can hide a missing feature in the normal build (the resolver
    2 problem), so step 2 is NOT covered by step 5. Kept.
  - 3 vs 7: the same reason for sm-py. Kept. (46 of the 47 units of step 7 are rebuilt for exactly
    that.)
  - 10 vs 11: different clippy arguments; a test exempt from `disallowed_methods` cannot share the
    run; step 11 also includes sm-py with `--all-features` (the only lint of the `python` feature
    code), which changes the feature set of the third-party crates (`ndarray`, `rayon`, `serde`
    are rechecked). Making step 11 `--exclude sm-py` saves only those crates (the 51 workspace
    units are rechecked anyway, measured: step 10 then 11 `--exclude sm-py` rechecked 51 units, 13 s)
    and drops the sm-py lint, so it is kept as is.
  - 14: doc units are separate from check units. Kept.
- **Step 6 is the only redundant recompile.** `-p sm-rt --all-features` selects a different package
  set than the workspace run, so cargo unifies features of the dependencies differently (sm-rt-api
  `stubs` and others) and rebuilds 39 units in the test profile for one test whose binary pass 1
  already built and ran. Changed to the workspace flags:

  `cargo test --workspace --exclude sm-py --all-features -- flat_golden:: --nocapture`

  Proof the check is unchanged: same test binary as pass 1 (0 units compiled, 16 s including the
  doc-test run, which filters to 0 tests); same output: the four `name: (structure hash, bundle
  hash) = (...)` lines and `test flat_golden::flat_inputs_keep_their_w3a_hashes ... ok` are
  byte-identical to the old command's output (diffed, logs `w60a2-gate-fg-ws.log` and
  `w60a2-gate-fg-p.log`). The pin test itself already ran in pass 1; this step only prints.
  `tools/platform/hashes.sh` and `tools/bless.sh flat` use the old `-p sm-rt --test it` form;
  they are outside this task's files (the first runs after the gate only on failure, where an
  extra build matters little). The trimmed census (BLESS-CENSUS) no longer runs `flat_golden`.
- Step 4 and 12 (own target dir) are required by the cdylib naming (comment in `ci.sh`) and are
  unchanged.
- milestone_w3b / `cargo build --workspace`: untouched. `tests/it/milestone_w3b.rs` builds its own
  `libsm_rt_capi` into `target/w3b-capi` and the wheel with maturin; the sm-cli tests get `smesh`
  from `CARGO_BIN_EXE_smesh` of the test build. Step 2 is therefore not needed by the milestone
  tests, but it is kept for the reason above (normal-build feature set).

No step was removed. Step 6 changed; everything else is kept because its feature set or flags
differ from every other step.

## Item 4: default-features job

Workspace crates with a `[features]` table and what their defaults leave out:

| crate | default | left out by default |
|---|---|---|
| sm-core, sm-geom-api, sm-geom, sm-mesh-api, sm-model-api, sm-topo-api | none | `serde`, `schemars`, (mesh-api) `bytemuck` |
| sm-mesh | none | `serde` (its serde round-trip tests) |
| sm-scheme-api | none | `schemars`, `stubs` (stub schemes and fixtures) |
| sm-rt-api | none | `stubs` (the reference `AnalyticWorld`) |
| sm-scheme-sweep | none | `test-hooks` |
| sm-poly | none | `test-hooks` (not a default; enabled for the crate's own tests) |
| sm-meshio | none | `mmap`, `testing` (self dev-dependency enables it for tests) |
| sm-mcp | none | `respell` |
| sm-rt-capi | `sm-rt` (loader) | `stubs`; `--no-default-features` is its own step 4 |
| sm-cli | `ws` | nothing (default is on) |
| sm-server | none (`ws` forwarded) | `ws` |
| sm-py | none | `python`, `test-hooks` (gated by `crates/sm-py/ci/py.sh`) |

New: ci.yml job `default-features` (blocking, not `continue-on-error`): same `env`, free-disk step,
`Swatinem/rust-cache@v2` with `key: default-features` (own cache), then
`cargo test --workspace --exclude sm-py --no-fail-fast`. `tools/ci.sh` runs the same command when
`SM_CI_DEFAULT_FEATURES=1` (last step; off by default so the local gate stays the same length).

Local run (macOS, warm all-features target, 29 workspace units recompiled): 18m11s wall, 4626
passed, 73 ignored, 1 failed: `sm-cli` `milestone_w5_transport::milestone_w5_transport`, row 7
`Python leg: w3b_python.sh failed (exit status: 1)` (stderr empty in the message). **Not a
default-features finding**: the same test passes alone with default features (4 passed, 26 s), and
again in a rerun of all `milestone_` tests with default features (21 passed, 0 recompiled), and it
passed in the full all-features pass 2. Four sm-cli tests (`milestone_w3b`,
`w3c_pin`, `w4_poly`, `w5_transport`; `w4_pin` too) each run `tools/w3b_python.sh`, i.e. `pip install`
and `maturin build` of the same `crates/sm-py` into the same `CARGO_TARGET_DIR`
concurrently in one process, and the filtered pass starts them almost together.

**Race found and fixed (review 3).** The review's filtered run (warm target, 7m55s) failed once:
`milestone_w3b::milestone_w3b` row M8 `w3b_python.sh failed (exit status: 1)`, maturin `Failed to
open file target/maturin/lib_native.dylib`: the concurrent `maturin build` runs share
`target/maturin`. This contradicts the earlier claim that the filtered pass is reliably green. Fix,
no crate source touched: new `tools/ci/w3b_wheel.sh` builds the wheel once (`tools/w3b_python.sh
target/ci-w3b-venv`) and prints the absolute python; `tools/ci.sh` runs it after `cargo build -p
sm-py` and exports `W3B_PYTHON` (skipped when already set); the `default-features` job runs it as a
step and appends `W3B_PYTHON` to `$GITHUB_ENV`. Every milestone reads `W3B_PYTHON`/`W3C_PYTHON`
first, so no test runs maturin. Exit 3 (no maturin) leaves `W3B_PYTHON` unset and the milestones
skip their Python row as before. The `gate` job is covered through `tools/ci.sh`; the same race
could also hit pass 1 and the full pass, so this fixes them too. Re-test: wheel build, then
`tools/ci/onethread.sh` with `W3B_PYTHON` exported, cold target: rc=0, 874 passed, 0 failed, 3
ignored (includes `milestone_w3b`, `w3c_pin`, `w4_poly`, `w5_transport` and the new vtopo pin). One
green run does not prove a race gone; the argument is that no test starts maturin any more.
No crate failed to compile or to pass because of default features.

## Expected effect on the GitHub gate (to be measured by the combine)

Baseline from F2: gate 1h13m (free disk 1m27s, ci.sh 56m29s of which test compile 15m22s, pass 1
about 14.5 min, pass 2 about 15.1 min), then ci_print 14m50s.

| change | pull request | push to main |
|---|---|---|
| ci_print only on failure | -14m50s | -14m50s |
| filtered pass 2 (local ratio 0.34) | about -10 min | 0 (full backstop) |
| step 6 without recompile | about -3 to -6 min (39 units of test profile, the sm-rt tree is among the slowest) | same |
| expected `gate` job | about 45 min | about 58 min |
| new job `default-features` | runs in parallel, about the test compile plus one pass (30 min or more) | same |

The `default-features` job adds a parallel job, not wall time to `gate`, but doubles the runner
minutes of a PR for the compile. The pull-request cache comes from the base branch: the
`default-features` cache key only exists after the first push to main with this change.

## Pitfalls

- `cargo test -p X --all-features` is not the workspace feature set: anything that runs a single
  crate after the workspace pass recompiles it (the reason for the one-invocation runner).
- libtest exit code 0 for a filter that matches nothing: the runner lists tests first.
- `cargo clippy -- <args>` arguments are part of the fingerprint: two clippy runs with different
  `--` arguments recheck the workspace each time.
- Python for the runner: `python3 -I` only needs the standard library.

## Combined result (W6-0a part 2 combine)

Tree: NEXTEST line `8945a93f` (contains GATE) merged with BLESS-CENSUS `917290f1`, plus one commit
of cross-task fixes. Local, macOS arm64, 10 cores, `CARGO_PROFILE_{DEV,TEST}_DEBUG=line-tables-only`,
`CARGO_INCREMENTAL=0`, no cargo-nextest, shellcheck, ruff or mypy installed (ci.sh skips them and says
so; the default-threads pass ran on `cargo test`). The test-profile build was pre-warmed by
`onethread.sh --check` (cold, 5m53s) right before `ci.sh`, so the `ci.sh` wall time excludes most of the
test compile.

| run | rc | wall | tests (passed / failed / ignored) |
|---|---|---|---|
| `cargo fmt --all -- --check` | 0 | 3 s | n/a |
| `tools/ci.sh` as a pull request runs it (filtered one-thread pass) | 0 | 19m42s | 5600 / 0 / 76 (all `test result` lines) |
| `tools/ci/onethread.sh` alone, warm (217 filters, 772 listed) | 0 | 5m06s | 875 / 0 / 3 |
| full one-thread pass (`SM_CI_FULL=1` command) alone, warm | 0 | 10m53s | 4663 / 0 / 73 |
| default features (`SM_CI_DEFAULT_FEATURES=1` command) alone, recompiles | 0 | 14m35s | 4627 / 0 / 73 |
| `crates/sm-py/ci/py.sh` | 0 | 1m47s | `py.sh: ok` |

Filtered against full one-thread pass, same warm target, run one after the other: 306 s against
653 s (ratio 0.47; the filtered figure includes its test listing; the pre-review ratio was 0.34 at 750 listed
tests). The standalone runs exported `W3B_PYTHON` from the wheel `ci.sh` built.

Census (run after the gate, nothing else building in this worktree):

| | before (BLESS-CENSUS worker, pins.md section 3) | combine |
|---|---|---|
| tool and base | w5 script, `docs/design/w5/census-base.txt`, 561 keys | trimmed script, `docs/design/w6/census-base.txt` |
| result | 0 differing of 561 | `census compare: 0 differing of 300 keys`, no row refreshed |
| wall | 461 s warm release (54 s warm after the trim) | 742 s, release artefacts absent: release build 3m51s, and `cargo test -p sm-cli --test it` rebuilt sm-cli tests in 5m27s (its feature set differs from the workspace all-features build, the item 3 pitfall) |

The old check on the kept keys: the w5 base restricted to the 300 keys of the w6 base is byte-equal to
the w6 data rows (`cmp`, the snippet in pins.md section 4). `tools/bless.sh all --no-linux`: rc 0,
every kind `unchanged` (`census-merge: 0 changed row(s)`), `NOT CHECKED: expected: Linux rows
(--no-linux)`, 926 s, `git status` clean afterwards.
