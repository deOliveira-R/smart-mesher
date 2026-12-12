# W6-0a TESTBIN pilot: one integration-test binary per crate (ruling F1, item 1)

Pilot crates: `sm-boolean`, `sm-rt`. Start commit `d3f5e011`. No file under `crates/*/src` changed;
no pin, golden or census row moved.

## Convention

Layout of a converted crate:

```
crates/<c>/tests/
  it/main.rs          one `mod <name>;` per moved file (sorted) and the support modules
  it/<name>.rs        the former tests/<name>.rs (git mv, history kept)
  common/ dcommon/    support directories stay where they are (fixtures/, data/ too)
  <name>.rs           only files that must stay their own process (see the rule)
```

Cargo discovers `tests/it/main.rs` as the test target `it`. The test names become
`it`-binary names `<file>::<test>`.

Support modules. `it/main.rs` declares each one once with an explicit path:

```rust
#[path = "../common/mod.rs"]
mod common;
#[path = "../common/csg.rs"]
mod csg;
```

and each moved file replaces its own `mod common;` or `#[path = "common/csg.rs"] mod csg;` by
`use crate::common;` or `use crate::csg;` (drop the `use` if the module turns out unused: clippy
`-D warnings` flags it). `common/hex.rs` keeps its `use super::csg::*;`, because `super` is now
the crate root where `csg` lives. Files that stay separate keep their old `mod common;` /
`#[path]` lines unchanged and still reach `tests/common/` (so the support directories must not move).

Data paths. Paths built from `env!("CARGO_MANIFEST_DIR")` need no change. `include_str!` is
relative to the file: one more `../` (only `defeature.rs`: `../../../../tools/refcorpus/manifest.toml`).
Inner attributes (`#![allow(..)]`) stay at the top of the module file. Each former file's `//!`
header stays as the module doc.

### Rule: a file stays its own binary (`tests/<name>.rs`) when

1. it defines a `#[global_allocator]` (allocation counting),
2. it has `harness = false` or a `[[test]]` entry with `required-features`,
3. it calls `std::env::set_var`/`remove_var` or builds the global rayon pool (`build_global`),
4. it re-executes `current_exe` with a test-name filter (or adapt the filter and prove the child runs),
5. it measures time or allocations that other threads of the same process would disturb.

In the pilot, in-process rayon pools (`ThreadPoolBuilder::new().num_threads(n).build()`) are fine
and used everywhere; no file used `set_var` or `current_exe`. Kept separate:

| crate | file | reason |
|---|---|---|
| sm-rt | `alloc.rs` | counting `#[global_allocator]` (rule 1) |
| sm-rt | `analytic_alloc.rs` | counting `#[global_allocator]` (rule 1) |
| sm-rt | `delta_alloc.rs` | counting `#[global_allocator]` (rule 1) |
| sm-rt | `analytic_bench.rs` | wall-clock timing of chords per second (rule 5), `--ignored` release bench |
| sm-boolean | none | |

Shared-process checks done: the one fixed temp path (`sm_rt cache.rs`, `temp_dir()/sm_rt_acc10_<pid>.smrt`)
is used by one test only, so no clash; the `SMRT_CELLINDEX_N` / `SM_REFCORPUS_DIR` env vars are only read.
No statics shared between modules.

### Test-list check (copy-paste)

`cargo test -- --list` hides which binary a name came from, so list per executable.
Run once before the change and once after, then compare. The names must map `old <name>` to
`it`-binary `<file>::<name>`; the counts (tests and benchmarks, ignored included) must be equal.

```sh
D="$SCRATCH/testlist"; mkdir -p "$D"      # SCRATCH = your session scratchpad, never /tmp
cat > "$D/exes.py" <<'EOF'
import sys,json
for l in sys.stdin:
    m=json.loads(l)
    if m.get("reason")=="compiler-artifact" and m.get("executable") and m["profile"]["test"]:
        for c in sys.argv[1:]:
            if "/crates/%s/"%c in m["target"]["src_path"]: print(c, m["target"]["name"], m["executable"])
EOF
cat > "$D/unmap.py" <<'EOF'
# Rewrites `crate it <file>::<name> kind` back to `crate <file> <name> kind`; other targets pass through.
import sys
for l in sys.stdin:
    c,t,rest=l.rstrip("\n").split(" ",2); name,kind=rest.rsplit(" ",1)
    if t=="it" and "::" in name: t,name=name.split("::",1)
    print(c,t,name,kind)
EOF
list() {  # list <tag>: one line per test, `crate target name kind`
  cargo test -p sm-rt --all-features --no-run --message-format=json 2>/dev/null | python3 -I "$D/exes.py" sm-rt > "$D/exes-$1.txt"
  while read c n e; do "$e" --list 2>/dev/null | awk -v c="$c" -v n="$n" '/: (test|benchmark)$/ {k=$NF; sub(/: (test|benchmark)$/,""); print c, n, $0, k}'; done < "$D/exes-$1.txt" > "$D/pairs-$1.txt"
}
list before                 # at the base commit
list after                  # at your commit
sort "$D/pairs-before.txt" > "$D/b.sorted"
python3 -I "$D/unmap.py" < "$D/pairs-after.txt" | sort > "$D/a.sorted"
diff "$D/b.sorted" "$D/a.sorted"   # must be empty apart from tests you added on purpose
```

(Ignored tests are in the same list, flagged only by `--ignored`; counts: sm-boolean 1, sm-rt 10.)

## Results

| crate | tests before | tests after | benchmarks | ignored | separate files |
|---|---|---|---|---|---|
| sm-boolean | 227 (35 integration files + lib unit tests) | 227 | 0 | 1 | 0 |
| sm-rt | 221 (34 integration files + lib unit tests) | 221 | 0 | 10 | 4 |

Every old name appears as `it`::`<file>::<name>` (448 of 448 pairs checked by script). Passed:
`cargo test -p sm-boolean -p sm-rt --all-features` three times in a row (437 passed, 11 ignored per
run), once with `RAYON_NUM_THREADS=1`, and once with default features (neither crate has its own
features; `--all-features` only reaches dependencies). `cargo fmt --all -- --check` and
`cargo clippy -p sm-boolean -p sm-rt --all-targets --all-features -- -D warnings` clean.

### Measurements (clean `target`, `CARGO_PROFILE_*_DEBUG=line-tables-only`, `CARGO_INCREMENTAL=0`)

| measure | before (71 executables) | after (8 executables) | change |
|---|---|---|---|
| `cargo test -p sm-boolean -p sm-rt --all-features --no-run`, wall | 18:33.6 | 4:49.2 | -74% (load-inflated; the review's clean re-measure is 6:36.8 to 4:44.5, -28%) |
| same, CPU user time | 3458 s | 1596 s | -54% (review re-measure: 2265 s to 1579 s, -30%) |
| test executables under `target/debug/deps` (these two crates), total size | 531.1 MiB | 79.9 MiB | -85% |
| whole `target` after the build | 2564 MB | 1779 MB | -31% (includes dependencies) |
| `cargo test ... --all-features` (run only, warm) | 1:32.3 | 0:22.8 | -75% |

Notes. The host load average was above 300 during every build (other agents building), so the wall
times carry noise. The pilot review re-measured from a clean target under lower load: -28% wall,
-30% CPU and the same -85% in size. Expect about -30% for a build, not 4x; the CI figures are in
the Workspace result section. Both builds compiled the same
dependency graph, so the dependency share is constant. Before: 69 integration + 2 unit executables.
After: 2 unit + `it` x2 + the 4 files kept separate. Verdict: proceed (build at least 25% faster
and executables at least 40% smaller).

## Determinism audit (CLAUDE.md: run twice, 1 thread vs N, compare hashes)

Both crates use rayon in `src` (`grep -rl "rayon\|par_iter" crates/sm-boolean/src crates/sm-rt/src`),
and both already have the comparison, in-process (no `set_var`, no child process): a pool of 1
against a pool of 4, with `sm_testkit::determinism::check(runs, threads, f)` (runs `f(1)` and
`f(threads)` repeatedly, plus `threads` concurrent `f(1)`) or a hand-built pool pair.

| crate | test (file) | how |
|---|---|---|
| sm-boolean | `determinism::scenario_is_deterministic_across_runs_threads_and_hosts` | testkit `check(2, 4, ..)`, both cell-complex and topo-store hosts, hashes |
| sm-boolean | `webcut_tools::native_tools_are_deterministic_across_runs_threads_and_hosts`, `heal::heal_is_bit_identical_for_one_and_many_threads`, `defeature::defeature_is_deterministic_across_runs_and_thread_counts`, `slab_pins`, `arrange_slab`, `subdivide`, `candidates`, `heal_check` | pool of 1 against pool of 4 or testkit `check` |
| sm-rt | `delta::acc10_determinism_partition_bytes_and_batch`, `delta_world::determinism_world_partition_and_a_batch_are_bit_equal_for_one_and_n_threads` | testkit `check` with pools 1 and 4 |
| sm-rt | `analytic_world::determinism_and_handle_permutation_invariance`, `csg_world::p2_determinism_one_thread_against_many`, `hex_world::hex_traces_are_bit_identical_for_one_thread_and_many`, `cellindex::index_is_bit_identical_across_builds_and_thread_counts`, `cache`, `plugin`, `bridge_op`, `world::acc7_world_bundle_is_thread_count_independent`, `semantics`, `locate` | same |

No `determinism_threads` test was needed, none was added, and no existing test was weakened.
The `RAYON_NUM_THREADS=1` run of the whole suite additionally covers the default global pool.

## Pitfalls hit

- `cargo test -- --list` merges all binaries: the before/after comparison needs the per-executable
  list above (and old-name -> `file::name` mapping), not a diff of the merged list.
- `use crate::common;` in a file that never used `common` triggers `unused_imports`
  (it was an unused `mod common;` before, which does not warn): delete the line.
- `cargo fmt` removes the blank line left after a deleted `mod` line; run it before committing.
- The `-- --nocapture` CI/census/hash lines for `flat_golden` name the target: they became
  `--test it flat_golden:: -- --nocapture` in `tools/ci.sh`, `tools/census/census.sh`,
  `tools/platform/hashes.sh` (the printed hash tuple lines are unchanged; checked by running it).
  The CI-gate and census users must use the `it` form for any later converted crate.
- The `--ignored` hints inside `#[ignore = ".."]` and doc comments, and the path mentions in
  `crates/sm-rt/DESIGN.md`, moved to `--test it <file>::` / `tests/it/<file>.rs`.
- Left unchanged (history or another crate): `crates/*/W3_REPORT.md`, and one comment in
  `crates/sm-csgbrep/tests/errors_catalogue.rs` naming `sm-boolean/tests/kernel_repro.rs`
  (now `tests/it/kernel_repro.rs`; that crate is owned by its own sub-task).
- Tests in one binary share a process: any `static`, fixed temp name or env var that was safe per
  file needs a second look; the pilot found none that clashed.
- Parsers of libtest output: grep `tools/` for regexes on `test <name> ... ok` lines, not only for
  `--test <name>`. The libtest line becomes `test <file>::<name> ... ok`, and a `\w+` name pattern
  stops at `::`. `tools/census/census.py` (`cmd_linux`, TESTS list) used `\btest (\w+) \.\.\. (\w+)`:
  it would have written `missing: log states no result line` for `flat_inputs_keep_their_w3a_hashes`
  (a moved census row, breaking C3). Fixed to `\btest (?:\w+::)*(\w+) \.\.\. (\w+)` (keeps the last
  segment; matches old and new forms). Later conversions in the same TESTS list: `acc7_determinism`
  (sm-poly), `milestone_w3c_pin` and `identity_hashes_match_expected_on_every_platform` (sm-cli),
  `each_format_is_byte_identical_in_process_cli_and_mcp` (sm-server).

## TESTBIN-G4 (sm-scheme-api, sm-cadio, sm-server, sm-diag, sm-engine, sm-topo-api, sm-decomp, sm-fmath, sm-scheme-submap, sm-core)

No file under `crates/*/src` changed; no pin, golden or census row moved. No `tools/`, `.github/` or
current-doc line named these crates' test targets (`--test <name>`); `docs/PARITY.md` still names
`tests/<file>.rs` of sm-cadio and sm-server in prose (orchestrator-owned history rows, not edited).

| crate | tests before | tests after | separate files | notes |
|---|---|---|---|---|
| sm-scheme-api | 106 | 106 | 0 | 22 files |
| sm-cadio | 158 | 158 | `memory.rs` (rule 5: reads `VmHWM`/`VmRSS` of the process, other threads would disturb it) | 17 files moved; `harness = false` bench `perf` untouched |
| sm-server | 156 | 156 | 0 | 16 files; `dagmc_model` shells out to python (no `current_exe`) |
| sm-diag | 55 | 55 | 0 | 8 files; `golden/` stays |
| sm-engine | 73 | 73 | 0 | 8 files; temp dirs are pid+counter, `property` has its own mutex |
| sm-topo-api | 55 | 56 (+1 new) | `reference_only.rs` (rule 5: wall-clock assertion in release builds) | 6 files moved |
| sm-decomp | 25 | 25 | 0 | 2 files |
| sm-fmath | 3 | 3 | 0 | 1 file |
| sm-scheme-submap | 39 | 39 | 0 | 1 file |
| sm-core | 12 | 13 (+1 new) | n/a | had no `tests/`; new `it` with `determinism` |

Every old name maps to `it`::`<file>::<name>` (682 of 682; script in the scratchpad), plus the two new
tests. Fixed temp name check: `sm-cadio inputs.rs` uses `temp_dir()/sm-cadio-<name>-<pid>` with four
distinct names, so no clash in one process.
Passed: `cargo test` of the ten crates with `--all-features` three times, once with
`RAYON_NUM_THREADS=1`, once with default features; fmt and `clippy --all-targets --all-features -D warnings` clean.

### Determinism audit (1 thread vs N)

| crate | rayon reachable | 1 vs N test | how |
|---|---|---|---|
| sm-cadio | yes | `determinism::read_step_is_bit_identical_across_runs_and_thread_counts`, `the_import_state_hash_...`; also `sew`, `export`, `attributes` | pool of 1 vs N inside the test, testkit `check` |
| sm-server | yes | `determinism` (request log), `export_wire`, `regions_split`, `auto_select`, `script_record` | testkit `check` and pool of 1 vs default |
| sm-diag | yes | `determinism::quality_and_validate_json_are_bit_identical_across_threads`, `flagged_cells_...`, `volume` | `with_threads(t)` pool vs pool, testkit `check` |
| sm-engine | yes (`src/fs.rs`) | `determinism::sessions_are_bit_identical_across_runs_and_thread_counts` | `in_pool(threads)` and testkit |
| sm-decomp | via `sm-server` (dev-dep, calls the ops) | `model::plans_are_bit_identical_across_runs_and_thread_counts` | pool 1 against pool 4 |
| sm-scheme-submap | no direct use | `submap::case11_output_is_bit_identical_across_executors_runs_and_threads`, `periodic_cylinder_is_deterministic_...` | testkit `check(3, 4, ..)` with Sequential vs `ScopedThreads` executor |
| sm-scheme-api | no (`grep rayon` hits only a doc comment in `src/exec.rs`; `cargo tree -p sm-scheme-api -e normal` has no rayon) | `determinism` | run twice, Sequential vs `ScopedThreads` (std threads) vs 4 concurrent threads |
| sm-fmath | no (no dependencies) | `fmath::determinism` | run twice and 4 threads |
| sm-topo-api | no (`cargo tree` has no rayon) | NEW `determinism::the_canonical_hash_is_identical_across_runs_and_concurrent_builds` | run twice and 4 concurrent builds, canonical hash |
| sm-core | no (only `sm-fmath`) | NEW `determinism::ids_and_transforms_are_bit_identical_across_runs_and_threads` | run twice and 4 threads |

No `determinism_threads` test was needed: every crate with a rayon path already compares 1 thread with N.

## Workspace result (W6-0a part 1 combine)

Combined on the pilot `4404555e`: TESTBIN-G1 to G6, TESTBIN-CLI, PROFILE-LATTICE (no group left out,
no merge conflict). Against `d3f5e011`, no file under `crates/*/src`, no pinned hash or golden, no
`tools/platform/expected.txt` row and no `docs/design/w5/census-base.txt` row changed.
`tools/census/census.sh --no-linux --compare docs/design/w5/census-base.txt`: 0 differing of 561 keys.

### Test list and executables (`cargo test --workspace --exclude sm-py --all-features`)

| measure | `d3f5e011` | combined | change |
|---|---|---|---|
| `-- --list`, `: test` lines | 4732 | 4736 | +4 (the four new determinism tests below) |
| `: benchmark` lines | 0 | 0 | |
| test executables (`--no-run --message-format=json`, `profile.test`) | 636 (582 integration + 54 unit/bin) | 127 (73 integration + 54 unit/bin) | -80% |
| their total size under `target/debug/deps` | 5110.3 MiB | 1016.2 MiB | -80% |

Per-executable lists, old `tests/<f>.rs` name mapped to `it`::`<f>::<name>`: 4731 of 4731 found,
no test lost. New names: sm-core `determinism::ids_and_transforms_are_bit_identical_across_runs_and_threads`,
sm-topo-api `determinism::the_canonical_hash_is_identical_across_runs_and_concurrent_builds`,
sm-model `replay::determinism_threads`, sm-layer-api `sketches::determinism_threads`. sm-py (outside the
workspace list) adds `host.rs` `determinism_threads` and its child half `determinism_threads_child`.

Local gate (macOS arm64, `CARGO_PROFILE_{DEV,TEST}_DEBUG=line-tables-only`, `CARGO_INCREMENTAL=0`, host
shared with other agents): `tools/ci.sh` rc 0 in 25:33 wall, on a warm `target` (the `--no-run` builds
above came first, so its own test-profile compile is near zero). Test pass 1 (all features) 9:55, pass 2
(`RAYON_NUM_THREADS=1`) 9:52. The test-profile build itself: 12:37 from an empty `target` at `d3f5e011`
(dependencies included), then 3:03 at the combined tip on top of it (same libraries, only the test
targets rebuilt), so these two are not a before/after pair; the CI gate timings in the PR are.
`crates/sm-py/ci/py.sh` rc 0 (1:29).

### Files kept as their own binary

| crate | file | reason (rule) |
|---|---|---|
| sm-rt | `alloc.rs`, `analytic_alloc.rs`, `delta_alloc.rs` | counting `#[global_allocator]` (1) |
| sm-rt | `analytic_bench.rs` | wall-clock record (5) |
| sm-math | `sos_noalloc.rs` | counting `#[global_allocator]` (1) |
| sm-mesh | `contract_alloc.rs` | counting `#[global_allocator]` (1) |
| sm-mesh-api | `alloc.rs` | counting `#[global_allocator]` (1) |
| sm-meshio | `select_alloc.rs` | counting `#[global_allocator]` (1) |
| sm-rt-api | `alloc.rs` | counting `#[global_allocator]` (1) |
| sm-rt-capi | `alloc.rs`, `alloc_flight.rs` | counting `#[global_allocator]` (1) |
| sm-cadio | `memory.rs` | process peak RSS (`VmHWM`) (5) |
| sm-cli | `milestone_w5_intake.rs` | wall-clock budgets per model (5) |
| sm-lang | `polish0.rs` | timing budgets (5) |
| sm-sizing | `iia.rs` | timing budget (`elapsed() < 5 s`) (5) |
| sm-topo | `perf.rs` | timing budgets (5) |
| sm-topo-api | `reference_only.rs` | timing budget in release (5) |
| sm-poly, sm-scheme-sweep, sm-scheme-tri, sm-scheme-tet | `perf.rs` (and sm-scheme-tet `int7_table.rs`) | `#[ignore]` release timing records (5) |
| sm-py | `host.rs` | not converted (one file; re-executes `current_exe` with `RAYON_NUM_THREADS`, rules 3 and 4) |

`harness = false` benches (`benches/`) are untouched.

### Determinism audit, whole workspace

Merged from the pilot and TESTBIN-G4 tables above, the group commit messages and the tree (`grep` of
the converted tests for `determinism::check`, `ThreadPoolBuilder::num_threads`, `Sequential`/`ScopedThreads`);
the per-crate task reports of G1, G2, G3, G5, G6 and CLI were not available to the combine. Pools: an
in-process rayon pool of 1 against N. testkit: `sm_testkit::determinism::check(runs, threads, f)`.
Executors: `Sequential` against `ScopedThreads`.

| crate | test (module::name) | method | added or existing |
|---|---|---|---|
| sm-core | `determinism::ids_and_transforms_are_bit_identical_across_runs_and_threads` | run twice and 4 std threads (no rayon) | added (G4) |
| sm-topo-api | `determinism::the_canonical_hash_is_identical_across_runs_and_concurrent_builds` | run twice and 4 concurrent builds (no rayon) | added (G4) |
| sm-model | `replay::determinism_threads` | testkit `check(2, 4)` with pools of 1 and 4, both hosts | added (G6) |
| sm-layer-api | `sketches::determinism_threads` | testkit `check(2, 4)` with pools of 1 and 4, both hosts | added (G6) |
| sm-py | `host.rs` `determinism_threads` (+ `_child`) | child processes with `RAYON_NUM_THREADS=1` and `4` against the parent | added (G1) |
| sm-boolean, sm-rt | see the pilot table | pools, testkit | existing |
| sm-cadio, sm-server, sm-diag, sm-engine, sm-decomp, sm-scheme-submap, sm-scheme-api, sm-fmath | see the G4 table | pools, testkit, executors | existing |
| sm-scheme-tet | `a11_determinism::schonhardt_family_is_bit_identical_across_runs_and_threads` (+10) | testkit, pools, executors | existing |
| sm-scheme-sweep | `determinism::l_prism_is_bit_identical_across_executors_and_pools` (+3) | pools, executors | existing |
| sm-math | `determinism::bit_identical_across_runs_threads_and_concurrent_callers` | pools | existing |
| sm-quality | `determinism::every_fixture_is_bit_identical_across_thread_counts` (+11) | pools | existing |
| sm-sizing | `curvature::bit_identical_across_runs_and_thread_counts` (+4) | testkit, pools | existing |
| sm-exodus | `exodus_write::acc8_determinism_with_and_without_sets` | testkit, pools | existing |
| sm-mcp | `mcp::determinism_same_bytes_across_runs_and_threads` | runs and threads (no rayon in `src`) | existing |
| sm-mesh | `contract_determinism::hashes_do_not_depend_on_threads` (+15) | pools | existing |
| sm-model-api | `determinism::two_runs_and_four_threads_agree` | run twice and 4 threads (no rayon in `src`) | existing |
| sm-scheme-tri | `determinism::acc9_driver_sequential_vs_scoped_threads_is_bit_identical` (+5) | executors (no rayon in `src`) | existing |
| sm-rt-capi | `determinism::step_streams_are_bit_identical_across_runs_and_thread_counts` (+4) | testkit, pools | existing |
| sm-fem | `determinism::state_and_exports_are_identical_across_threads_and_runs` (+7) | pools | existing |
| sm-scheme-pave | `determinism::the_scheme_is_bit_identical_under_both_executors_and_concurrent_callers` (+6) | testkit, executors | existing |
| sm-view | `view::acc8_determinism_bytes` (+1) | testkit, pools | existing |
| sm-scheme-map | `map::output_is_bit_identical_across_executors_runs_and_threads` | testkit, executors | existing |
| sm-poly | `acceptance::acc7_determinism`, `agg_op::determinism_one_thread_vs_default` (+10) | testkit, pools | existing |
| sm-mesh-api | `determinism::hashes_do_not_depend_on_threads` (+4) | threads (no rayon in `src`) | existing |
| sm-csgio | `determinism::imports_are_identical_across_runs_and_thread_counts` (+5) | pools | existing |
| sm-smooth | `determinism::a8_geometry_hash_and_state_hash_do_not_depend_on_threads` (+6) | testkit, pools | existing |
| sm-op-api | `api::state_hash_is_identical_for_one_thread_and_many_and_across_runs` (+2) | threads (no rayon in `src`) | existing |
| sm-geom-api | `determinism::repeated_runs_and_threads_are_bit_identical` | threads (no rayon in `src`) | existing |
| sm-scheme-ogrid | `acceptance::acc8_output_is_bit_identical_across_runs_and_threads` (+2) | pools | existing |
| sm-scheme-mapvol | `volmap::determinism_over_threads_and_repeats` (+2) | testkit, pools, executors | existing |
| sm-lang | `determinism::large_entity_lists_lower_identically_on_every_run_and_thread_count` (+6) | pools | existing |
| sm-csgbrep | `determinism::` (7 tests; the 1-vs-4 comparison is the one over 8 decks with `in_pool(1)` and `in_pool(4)`, not `renumbering_and_reordering...`) | pools | existing |
| sm-geom | `determinism::repeated_runs_one_thread_vs_many_and_concurrent_callers_are_bit_identical` (+2) | pools | existing |
| sm-testkit | `determinism::*` (13, the harness's own tests) | testkit | existing |
| sm-topo | `determinism::one_op_refinement_is_identical_for_1_and_n_threads_and_across_runs` (+3) | testkit, pools | existing |
| sm-rt-api | `determinism::builds_and_bundles_are_bit_identical_across_runs_and_thread_counts` (+4) | pools | existing |
| sm-tess | `geometry::output_is_identical_for_one_and_many_threads_and_repeats` (+3) | testkit, pools | existing |
| sm-mesher | `auto::a9_mesh_auto_is_deterministic_across_runs_and_threads` (+8) | testkit, pools | existing |
| sm-meshio | `abaqus::bytes_are_identical_across_runs_and_thread_counts` (+18) | testkit, pools | existing |
| sm-modify | `op_htet::the_ops_are_deterministic_across_runs_and_thread_counts` (+5) | pool of 1 against the **default** pool, so it compares 1 with N only when the process default is above 1 | existing |
| sm-rt-bench | `cases::recorded_hashes_match_twice_and_across_thread_counts` (+7) | testkit, pools | existing |
| sm-scheme-curve | `engine::node_params_are_bit_identical_for_1_and_n_threads` | testkit, pools, executors | existing |
| sm-protocol | `wire::deterministic_encoding` | run twice (no rayon in `src`) | existing |
| sm-cli | `binary::output_is_identical_across_runs_and_thread_counts`, `milestone_w4_regions::the_exports_are_identical_across_front_ends_runs_and_thread_counts` | `RAYON_NUM_THREADS` on the `smesh` child, pools | existing |

`(+n)`: further tests of that crate whose name says determinism or threads. `tools/ci.sh` also runs the
whole suite a second time under `RAYON_NUM_THREADS=1`.

### References fixed in the combine

`--test <file>` names the groups left: `crates/sm-poly/W4_POLY_MEASURE.md` (`measure`),
`crates/sm-math/W1_REPORT.md` (`polish0`), `crates/sm-topo/W1_REPORT.md` (`random`), now
`--test it <file>::`. Left on purpose (C3): prose `tests/<file>.rs` mentions in `tools/*.smesh`,
`tools/platform/expected.txt` (pinned by sha256 in the census base) and `tools/intake/manifest.json`.
