# W6-7 report: session script and history setting, MCP on the warm server, volume copy (default off), `mesh.plan` from the kept plan, exit-test caps (combine)

Base: `3aed0bbe` (main `304efc41` with ruling F13 and the job profiles). Main did not move. Merged
tips, in order: WARM `7e5fca75` (contains SCRIPT `fb5d2a33`), MESH `d7788815`, FIX `c5e874da`. All
three merges were clean: no conflict, `Cargo.lock` merged without one (the workspace builds with
`--locked`), and `crates/sm-cli/tests/it/milestone_w6_exit.rs` is edited by FIX only. No task was
left out.

Combine commits on top: the census bless (five `golden-reviewed` rows, section 6), the
`tools/ci/onethread.txt` rows for the new pinned and 1-vs-N tests, a rustdoc link fix in sm-scheme-api (section 7), this report.

**For the user before the merge (F4 item 3): no intake row flips and no mesh, model or state hash
moves.** The only global pins that move are the census guard rows of the five goldens that list
protocol methods and MCP tools (section 6). The volume copy is off by default and the history
setting defaults to `path`, so neither changes an existing project or deck.

## 1. SCRIPT: `session.script` and the project setting `history` (F13 items 4 to 6)

What changed (`5dca26eb`, review fixes `fb5d2a33`):
- `sm-protocol`: one additive method `session.script` with `view` (`path` default, or `journal`),
  `branch`, `check` and `verify`. Result `SessionScriptResult{text, view, nodes, statements, refs,
  inputs, notes, complete, source?, verified?}`. The goldens gain it: `requests.json` (+2 fixtures),
  `lenient.json` (+1 case).
- `sm-engine`: `Workspace::export_script`, new modules `script.rs` and `journal.rs`.
- `sm-cli`: `smesh script [--view path|journal] [--branch name] [--check ...] [--verify] [-o file]`.
  Staged inputs are written as `session.stage("inputs/<sha>.stp")` plus an assert on the sha256;
  a missing or changed input is a typed error.
- Project setting `history = "path" | "process"` in `project.toml`. `path` is the default and is
  not written. `smesh new --history process` sets it at creation and `smesh history <value>` changes
  it later; the switch is recorded. With `process` one immutable TOML file per step is written
  under `timeline/journal/<seq>-<hash12>.toml`, after nodes, refs and redo and before the cache
  log. With `path` nothing new is written: a project made by the old code (a committed fixture,
  `crates/sm-engine/tests/data/pre_f13_project`) opens byte-identical.
- The journal view on a `path` project is served from the cache log when there is one, otherwise
  it fails with `process-not-recorded`. The journal never carries a node hash: a node it has to
  address is bound with `let jnK = timeline.head().node` where the replay stands on it, so a
  replay under another author or time still runs. A durable journal is non-strict: a clone that
  stands elsewhere than the origin ended gets implied checkouts (`// implied checkout`) and only
  the refs must end equal.
- `--verify` replays the way `smesh run` does (one author and time) and compares the state after
  every op, every ref's tip state, HEAD and the position's state.

Round-trip properties and how they are tested:
- **The path view reproduces the state.** `sm-cli tests/it/script_export.rs` (9 tests) exports,
  runs the script cold on a fresh project and compares the state hash, for model-only, meshed,
  staged-input, undo-plus-abandoned-branch and OpenMC-deck projects.
- **The journal reproduces the process.** Same file: the journal run on a fresh project gives the
  same `ops/` file names (node hashes), byte-equal `refs/`, and the same head, node, state and
  branches. The rebuilt project's path view is byte-equal to the source's, and its journal equals
  the source's journal. `a_journal_does_not_depend_on_who_ran_it_or_when`.
- **Path is the reduction of the process.** `sm-engine tests/it/history.rs`
  `the_path_view_is_the_lean_chain_and_checks_its_branch`.
- **Nothing new under `path`.** `history::a_project_from_before_the_setting_opens_unchanged`: a
  real op adds exactly one ops file and moves only `refs/heads/main`.
- **Crash safety and determinism.** `history::a_crash_at_any_write_leaves_a_project_that_opens_and_a_journal_that_is_whole_or_refused`
  (a crash sweep at every write point under `process`);
  `history::journal_is_bit_identical_across_thread_counts` (1, 4 and 1 threads).
- The reviewer rebuilt the round trip by hand with separate `smesh` processes (stage, import,
  undos, redo, fork with an op, checkout, `mesh.size`, `mesh.scheme map`, `mesh.run`) under both
  settings. The path export gives the same state hash (`bca090bf...`), the journal export the same
  node hashes and refs, and `--verify` passed on every export.

Known limits (documented in `crates/sm-engine/DESIGN.md` and `crates/sm-cli/DESIGN.md`):
`timeline.reset`, branch delete and rename, and a branch that does not switch HEAD have no sm-lang
statement, so a journal with them exports with `complete=false`. A late switch to `process` in a
clone without a cache log is refused as `journal-incomplete` (section 7).

## 2. WARM: wait behaviour, MCP and `serve` on the warm server, modes (F12 item 5, F13 items 1 to 3)

What changed (`7e5fca75`, only `crates/sm-cli` and `crates/sm-mcp`):
- **Waits (F12 item 5).** The warm server answers each connection on its own thread. `ping`
  (`warm status`) is answered at once from an activity record. A `hello` or `retire` that has to
  queue gets a heartbeat every 250 ms (`{"wait":{state,op,client,elapsed_ms,pid,queued}}`). While
  the beats say `running`, including the replay inside `session.open` and a reply still being
  sent, the client waits without a bound and prints `smesh: the warm server pid N is busy (...);
  waiting for it` at the first beat and every 10 s after it. `SMESH_WARM_WAIT_SECS` and the
  `project busy` error now apply only to a server that sends no beat or reply (stopped, wedged) or
  is held by a client that is silent between its requests. Ctrl-C of a waiting call closes its
  socket; nothing had been sent, so nothing is applied. A `retire` from a requester that has gone
  is no longer obeyed (a bug the full suite showed).
- **MCP and `serve` attach (F13 item 3).** `smesh mcp` and `smesh serve` (stdio, `--ws`, viewer)
  on an existing project attach to its warm server and start it on demand. The private session is
  kept, unchanged, without a project, with `--memory`, with `SMESH_WARM=0` and on platforms without
  Unix sockets. Each call is one atomic connection (`session.open`, the request, `session.save` if
  it can change the project, a stamp). Every MCP reply, and the `data` of every application error,
  gains an additive `session` field `{server, rev, state, position, nodes}`. Two writers: each op is
  atomic against every other client; the side that loses a conflicting expectation gets the op's
  own error against the current state. There is no compare-and-set (section 7).
- **Modes (F13 item 1).** `crates/sm-cli/DESIGN.md` has "MCP and the viewer on the warm server" and
  "Which mode (F13)". The MCP tool `session_script` is added. Through this change it is
  `tools.standard.txt` +1 line, line 2 (`tools/list`) of both session transcripts, and the tool-count
  asserts of `sm-mcp tests/it/mcp.rs` go from 20 to 21. The `serve` test is rewritten for F13:
  `SMESH_WARM=0` still steps the server aside, and the default `serve` now attaches.

Measured: behaviour only, no timings. `cargo test -p sm-cli --all-features --test it warm` passes
16 tests in 130 s, including the queued-behind-replay, SIGSTOP, SIGINT-cancel, MCP-and-CLI
one-session, conflicting-writer and attached `session_script` tests.

## 3. MESH: `mesh.plan` from the kept plan (P1), the estimate wording, the volume copy (default off)

### 3.1 `mesh.plan` served from the kept plan (P1)

The plan that `mesh.auto` keeps now carries the key of the query: the model and intent hashes,
the sorted targets, the mode and the budget. `mesh.plan` reads it without emptying the slot, and
the answer is byte-equal to a fresh plan. Tests cover the query after auto, the fallback case,
face runs and five invalidations: size, intervals, face size, model change, and a `mesh.run` in
between.

The kept plan is used only when every imposed target's log is in the order the run's planner
would give. On the real mini 3x3 the orders differ, so the kept plan is declined there and the gain
is zero. On the pin deck and the mini, the answer text and the state hash are equal with and
without the kept plan (`sm-mesher tests/it/plan_p1_deck.rs`).

Measured (job `20261215-174435-w67-mesh-measure3`, gce c3-standard-8, release, 3 interleaved
rounds), `mesh.auto` then `mesh.plan`:

| deck | base `3aed0bbe` | head | head, kept plan not used |
|---|---|---|---|
| mini 3x3 | 2.42 to 2.46 s | 2.43 to 2.45 s | 2.43 to 2.46 s |
| generated 5x5 | 8.28 to 8.46 s | 8.27 to 8.30 s | 8.28 to 8.31 s |

The answers are byte-equal in every column. The gain on the real 17x17 (11.6 s of 72 s at 8
threads in `profile-w.md`) was **not measured on the combined tip**.

### 3.2 Estimate wording

`SchemeError::OverBudget` used to say "the plan needs about N cells". It now says "the plan's cell
estimate", calls the estimate upper-leaning and names `mesh.budget`. The upper factor is stated as
measured: at most 2.5 on structured in-repo shapes and 2.0 on uniform tets, against a table
maximum of 2.91. Only the text changes; `code()` and the kind are the same, and no golden carries
the message (the golden check is clean).

### 3.3 Volume copy (F11 item 3, variant A'), default off

`MesherConfig::with_instances(InstanceMode::Detect)` or `SM_MESHER_INSTANCES=detect` turns it on.
The planner then finds strong volume classes (`sm_scheme_api::instances`) and copies each member
from its root. The field tolerance (`SM_MESHER_INSTANCE_FIELD_TOL`) defaults to 0. With the mode
off, `mesh.plan` has no `instances` section and the output is byte-identical. The off-mode hashes
measured below confirm this: 5x5 hex `899150455de5f896`, mini hex `5d85000f4ebca9ec`, 5x5 wedge
`6b5d64b77197f9f2`, mini wedge `264c2f3be0cdd4f2`, real 17x17 wedge `5f5845765a12fe83`, each equal
at base and head. No op switches it on, because a new op would change the generated `ops.pyi`
stubs.

Class counts (from the `mesh.plan` instances section):

| deck, route | tol | weak classes | strong classes | copied classes | copied volumes | generated volumes | candidates |
|---|---|---|---|---|---|---|---|
| mini 3x3, hex | 0 | 17 | 17 | 6 | 18 | 17 | 35 |
| mini 3x3, hex | 1e-12 | 17 | 17 | 6 | 18 | 17 | 35 |
| mini 3x3, wedge | 0 | 14 | 35 | 0 | 0 | 35 | 35 |
| mini 3x3, wedge | 1e-12 | 14 | 14 | 3 | 21 | 14 | 35 |
| generated 5x5, hex | 0 | 31 | 31 | 4 | 21 | 31 | 52 |
| generated 5x5, hex | 1e-12 | 31 | 31 | 4 | 21 | 31 | 52 |
| generated 5x5, wedge | 0 | 29 | 44 | 7 | 8 | 44 | 52 |
| generated 5x5, wedge | 1e-12 | 29 | 29 | 2 | 23 | 29 | 52 |
| real 17x17, wedge | 0 | 76 | 577 | 185 | 554 | 577 | 1131 |
| real 17x17, wedge | 1e-12 | 76 | 80 | 47 | 1051 | 80 | 1131 |

`excluded_curved` is 0 everywhere. The 17x17 hex route was not measured, because at the stock
budget it is refused (F12 item 3).

Equality with a fresh generation was checked by comparing canonical cells per entity in the VTU,
off against on:
- **Tolerance 0:** equal on every deck. Mini hex 55,030 cells and mini wedge 109,480, all 35
  entities; 5x5 hex 114,420 and 5x5 wedge 209,320, all 52 entities; 17x17 wedge on a sample of 41
  of 1131 entities, 167,410 cells.
- **Tolerance 1e-12:** equal on the mini (hex and wedge) and on 5x5 hex. **Not equal on 5x5 wedge
  and on the 17x17 wedge sample.** Cell counts per entity are equal, but the triangle mesher
  decides on size-field noise of about 2e-15 relative, so a member's fresh mesh is not the
  translated root.

With the mode on, coordinates differ by at most 4e-15 (they are translated, not computed) and
vertex and cell numbering differ, so `topology_hash` and `geometry_hash` move. Tests:
`sm-mesher tests/it/instances.rs`, `instances_deck.rs` (mini hex, mini wedge at 1e-12 and at 0)
and `sm-scheme-api tests/it/instances.rs`.

Timings, the whole mesh run (same job, wall in s, 3 rounds, 17x17 2 rounds):

| deck, route | base | off | on, tol 0 | on, tol 1e-12 |
|---|---|---|---|---|
| mini 3x3, hex | 0.50 | 0.51 | 0.73 to 0.74 | 0.73 |
| mini 3x3, wedge | 0.61 to 0.62 | 0.61 to 0.62 | 0.63 | 0.61 to 0.62 |
| generated 5x5, hex | 1.99 | 1.99 | 3.45 to 3.46 | 3.45 to 3.49 |
| generated 5x5, wedge | 1.08 to 1.09 | 1.08 to 1.09 | 1.10 to 1.11 | 1.09 to 1.10 |
| real 17x17, wedge | 22.58 to 22.68 (CPU 39.9 to 40.0) | 22.76 to 22.83 (CPU 40.0) | 24.22 to 24.27 (CPU 37.7) | 22.74 to 23.12 (CPU 31.9 to 32.1) |

The plan stage alone on the 17x17 wedge takes 6.03 s off, 8.11 s on at tol 0 and 7.12 s on at
1e-12. **The volume copy is not a speedup on any deck measured.** The hex route is 1.45 to 1.73
times slower. On the 17x17 wedge the copy saves CPU (20 percent at 1e-12), but the detector costs
more wall time than that saves.

**What switching the default on would move** (measured by the combine with
`SM_MESHER_INSTANCES=detect PLATFORM_PINS_EMIT=<scratch>` through
`platform_pins::identity_hashes_match_expected_on_every_platform`; written to scratch and never
blessed): **22 of the 120 `tools/platform/expected.txt` rows, in 4 of the 14 scripts.** Each
script moves its `state`, `mem.state`, `branch.main`, `print.h_mesh` and `layer.meshes` rows:
- `w3b_milestone`: 5 rows.
- `w3c_pin`: 5 rows.
- `w4_pin_ogrid`: 5 rows plus `print.h_linear`.
- `w4_regions`: 5 rows plus `print.h_linear`.

The hash literals mirrored in sm-cli milestone tests and the viewer fixture would follow, as would
every mesh hash of a deck where a class is found. At tolerance 1e-12 the wedge meshes themselves
change. The recommendation is to keep the default off.

## 4. FIX: exit-test caps and the review fixes

1. **Exit-test caps (F12 item 4).** `milestone_w6_exit.rs` asserts the F12 caps on the 17x17 only
   when `SM_QUIET_MACHINE=1`:
   - wall at most 600 s at one thread and 300 s at the default pool;
   - user plus sys CPU at most 400 s at one thread;
   - peak memory at most 8 GB per leg.

   Wall, CPU and peak memory are always printed. CPU and peak memory are sampled from
   `/proc/<pid>` every 20 ms, so they are Linux only, and an unmeasurable value fails under the
   variable. The mini 3x3 is never capped.
2. **sm-sizing:** the S4 `key_of` conversion is reverted (6 percent slower on Linux), and its two
   tests go with it.
3. **sm-scheme-tri `chart.rs`:** the translation guarantee is narrowed to plane-carrier faces. A
   translated tilted carrierless polygon still meshes differently (126 against 131 vertices). The
   new test `translation::translated_carrierless_faces_stay_valid_meshes` asserts validity, the
   exact area and a 20 degree minimum angle at five offsets.
4. **sm-csgbrep `walls.rs`:**
   - a carrierless wall edge is split at the linear fraction;
   - any other non-curve carrier is `CsgbrepError::Invalid`;
   - a non-finite bound is a typed error.
5. **Documents:**
   - pin rows of `w65-report.md`;
   - the closing line of `s17-census.md`;
   - test names in `PARITY.md`;
   - W6-BL-29;
   - the `m1_target_basis` wording in `tools/intake/manifest.json`. The `m1_target` value stays 11,
     and no digest or census row covers the manifest.

Quiet-machine exit-test numbers (job `20261215-154005-w67-fix-exitcap3`, gce c3-standard-8, release,
3 interleaved rounds, `SM_QUIET_MACHINE=1`). **Provenance: the tree measured was `3aed0bbe` plus
FIX item 1 only.** It did not include the S4 revert, which is bit-identical (the tip hashes
`5f5845765a12fe83 c756d7e30cfdff37` hold), or the MESH P1 change. It is not the combined tip.

| leg | wall | user+sys CPU | peak memory |
|---|---|---|---|
| W6-7 tree, default pool | 54.7, 55.1, 55.2 s | 94.8, 95.3, 95.5 s | 4716, 4707, 4713 MB |
| W6-7 tree, 1 thread | 76.2, 76.3, 76.5 s | 76.2, 76.3, 76.5 s | 4600, 4600, 4601 MB |
| `3d00406c` (before W6-5), default pool | 76.3, 76.2, 76.4 s | 229.0, 228.6, 229.4 s | 4627, 4621 MB |
| `3d00406c`, 1 thread | 152.6, 153.3, 152.6 s | 152.6, 153.3, 152.6 s | 4564 MB |

Compared with `3d00406c`, the W6-7 tree is 1.40 times faster in wall time at the default pool and
2.0 times faster at one thread. It uses 2.4 times less CPU at the default pool and 2.0 times less
at one thread. Peak memory is about 2 percent higher.

Margins against the ruled caps:

| cap | margin |
|---|---|
| default-pool wall | 5.5x |
| one-thread wall | 7.9x |
| one-thread CPU | 5.2x |
| peak memory | 1.7x |

**Proposed tightened caps (not applied; about 1.5 times the measurement):**
- default-pool wall: 85 s;
- one-thread wall: 115 s;
- one-thread CPU: 115 s;
- peak memory: 7 GB per leg.

Peak memory and wall time vary by less than 1 percent between rounds.

The exit test was not run with the volume copy on. The MESH logs `w67-exit-on0.log` and
`w67-exit-on12.log` ran only the mini, and there the 17x17 test is reported ignored.

## 5. Determinism rows added to `tools/ci/onethread.txt`

- **sm-engine:**
  - `history::journal_is_bit_identical_across_thread_counts`
  - `history::a_project_from_before_the_setting_opens_unchanged`
  - `history::process_projects_write_one_small_file_per_step_and_it_is_deterministic`
- **sm-cli:**
  - `script_export::`
  - `warm::mcp_and_warm_calls_act_on_one_live_session`
- **sm-mesher:**
  - `instances::the_copy_is_deterministic`
  - `instances_deck::`
  - `plan_p1_deck::`
- **sm-scheme-api:** `instances::`

Totals: 51 packages, 234 filters, 813 of 4,910 runnable tests.

## 6. Pin table

Recomputed at the merge commit before any edit: `tools/bless.sh --check all --no-linux` exit 1,
with only the census differing:

| pin | before | after | cause |
|---|---|---|---|
| `tools/platform/expected.txt` (120 rows) | - | unchanged | none |
| census `golden-reviewed` `crates/sm-protocol/golden/requests.json` | `a0a66b3d...` | `1f605c8f...` | SCRIPT: `session.script` method, +2 fixtures |
| census `golden-reviewed` `crates/sm-protocol/golden/lenient.json` | `104ca833...` | `5fb0008a...` | SCRIPT: +1 lenient case |
| census `golden-reviewed` `crates/sm-mcp/tests/golden/tools.standard.txt` | `c1ee3e41...` | `279bd362...` | WARM: `session_script` tool |
| census `golden-reviewed` `crates/sm-mcp/tests/golden/session.out.jsonl` | `54de7040...` | `fa1e9160...` | WARM: `session_script` in `tools/list` (line 2 only) |
| census `golden-reviewed` `crates/sm-mcp/tests/golden/session.out.respell.jsonl` | `3ea8d6a0...` | `230e3faf...` | WARM: same, respell transcript |
| other 295 census keys | - | unchanged | none |
| golden files, `hexbox.json` | - | goldens moved in-crate by their tasks (above); every golden test passes | SCRIPT, WARM |
| `crates/sm-rt-bench/expected_sha256.txt`, `flat_golden.rs`, `dist.sha256` | - | unchanged | none |
| Linux rows of `expected.txt` | - | not re-run (macOS rows did not move, so no Linux bless; the GitHub gate asserts x86_64) | none |
| intake (80 rows) | - | no verdict flips; `milestone_w5_intake` 3 passed | none |
| intake `m1_target_basis` (string) | - | reworded; `m1_target` stays 11 | FIX item 5 |
| in-crate test changes | - | sm-mcp tool count 20 to 21; `serve` test rewritten for F13; SCRIPT's own new test renamed to `..._still_exports`; sm-sizing `key_of` tests removed with the reverted code | WARM, SCRIPT, FIX item 2 |

No mesh, model or state hash of an existing project or deck moved. `bless.py follow` rewrote no
test literal. The census was blessed in its own commit with a `# note:` line.

## 7. Combine gate

Local runs on a shared macOS arm64 laptop:

**Before the bless.** `tools/bless.sh --check all --no-linux` exited 1. The census was the only
kind that differed (the five rows in section 6). The intake test
(`SM_REFCORPUS_DIR=... cargo test -p sm-cli --all-features --test milestone_w5_intake`) passed 3
of 3, so no verdict flipped.

**First `tools/ci.sh` run.** It failed at `cargo doc -D warnings`: the rustdoc of `volume_maps_for`
in `sm-scheme-api/src/copy.rs` (MESH) linked the private `face_congruent`. The combine made the
link plain code in its own commit. Every test of that run had passed (5,925 passed, 0 failed), as
had the one-thread pass and clippy.

**Rerun after the fix:**
- `cargo fmt --all -- --check`: rc 0.
- `tools/ci.sh`, with PyYAML 6.0.3 through a `--system-site-packages` venv made from the `moose`
  env python: **rc 0** in 1075 s.
  - 5,925 passed, 0 failed, 78 ignored over all `test result` lines.
  - Run with cargo test, since nextest is not installed.
- The `SM_CI_DEFAULT_FEATURES=1` step (`cargo test --workspace --exclude sm-py --no-fail-fast`
  with `W3B_PYTHON`): rc 0 in 633 s, 4,875 passed, 0 failed, 74 ignored.
- `crates/sm-py/ci/py.sh`: rc 0 (`py.sh: ok`). No stub was regenerated, because `session.script`
  is a protocol method, not an op.

**After the gate:**
- `tools/census/census.sh --no-linux --compare docs/design/w6/census-base.txt`: **0 differing of
  300 keys**.
- `tools/bless.sh --check all --no-linux`: rc 0, every kind unchanged. The Linux rows were not
  checked under `--no-linux`; the macOS rows did not move, so the Linux rows were not blessed.
- `tools/ci/onethread.sh --check`: rc 0.

Logs are in `/private/tmp/claude-501/s/606246766085/scratchpad/`:
- `ci-w67.log`, `py-w67.log`, `census-w67.txt`
- `w67-combine-ci-run1.log`, `w67-combine-default-features.log`
- `w67-combine-bless-check.log`, `w67-combine-bless-check2.log`
- `w67-combine-intake.log`, `w67-combine-detect-emit.log`

## 8. Open items and questions for the user

Questions:
1. **Volume copy default.** Keep it off (recommended)? It is not faster on any deck measured. At
   tolerance 1e-12 it is not equal to a fresh generation on the wedge route. Switching it on moves
   22 `expected.txt` rows and the mesh hashes of every deck where a class is found. A safe 1e-12
   needs `sm-scheme-tri` to be insensitive to size-field noise.
2. **Tighten the exit-test caps** to 85 s, 115 s and 115 s and 7 GB? They were measured on
   `3aed0bbe` plus FIX item 1. A confirming run on the merged tip would make them final.
3. **Compare-and-set for two writers on MCP:** an `expect` argument on mutating tools changes every
   tool schema, so it was left out. Add it?
4. **sm-server `Request::Script`.** sm-server has no dispatch arm for the new method. Only sm-cli's
   `ScriptingServer` wrapper answers it, which covers cold runs, `--warm` and `serve`. `sm-py`
   `Host::call`, other in-process servers and the private MCP session do not get it. The fix is an
   arm in sm-server, after which the wrapper is deleted.

Open items, from the reviews and not fixed in this wave:
- **SCRIPT:**
  - `set_project_history` reads `project.toml` before it takes `ProjectLock`, so a concurrent
    writer can lose its update. Take the lock first.
  - `ReplayHost` in `sm-engine/src/script.rs` duplicates sm-lang's private replay host. sm-lang
    should expose it, with `timeline.reset`, branch delete and rename, and a branch that does not
    switch HEAD, so those journals export with `complete=true`.
  - A late switch to `process` in a clone without a cache log is refused as `journal-incomplete`.
    A baseline entry would make it exportable.
- **WARM:**
  - The idle exit ignores attached MCP and viewer clients. After `SMESH_WARM_IDLE_SECS` (600 s)
    of quiet, the next call pays a full replay; no state is lost.
  - `session_stage` with a relative path resolves against the project root on the warm path, not
    the agent's working directory.
  - `rev` counts every mutating request, including failed ones; the doc says "state changes".
- **MESH:**
  - The P1 gain on the real 17x17 is not measured on the combined tip.
  - The kept plan is declined on the mini because the candidate orders differ.
  - The `DESIGN.md` estimate paragraph is dense (cosmetic).
- **FIX:**
  - The composite-carrier refusal in `walls.rs` has no test. `set_carrier` refuses a composite,
    so the branch cannot be reached today.
  - The comments of `a_carrierless_wall_edge_is_split_at_the_point` claim it distinguishes the old
    code, but it passes on the old code too.
  - `w65-report.md` names `estimate::swept_estimate` where the test is
    `swept_paved_source_is_bulk_plus_boundary_term`, and its open item 10 should point to
    rulings.md F12, not to `backlog-w6.md`.

## 9. Closing: confirming run on merged main, and the F14 answers

The exit-test caps were confirmed on merged main `ade9ead5` (job `20261215-210016-exitcap-main`,
c3-standard-8): the default-pool leg took 54.0 to 54.8 s, the one-thread leg 75.8 to 76.1 s, and the
peak was 4.7 GB. Ruling F14 answered the questions of section 8:

1. The volume copy stays off by default (it was not faster on any deck; on would move 22 of the 120
   `expected.txt` rows).
2. The caps are now 85 s wall at the default pool, 115 s wall and 115 s CPU at one thread, 7 GB peak
   per leg, on a quiet machine only. They are in `crates/sm-cli/tests/it/milestone_w6_exit.rs`, and
   `tools/cloud/run.sh exitcaps` runs them three times.
3. Two writers on one live mesh are made safe, not refused (W6-8, F15). The compare-and-set
   `expect` argument was not added; what a writer last saw travels with each command instead.
4. `session.script` moves into sm-server and the `ScriptingServer` wrapper in sm-cli goes.
5. The W6-7 additions to sm-scheme-api are accepted as additive (F14 item 5).

The two FIX open items about `walls.rs` comments and the reports are closed in W6-8 SMALL, except
the composite-carrier test, which needs a dev-dependency (see the W6-8 SMALL report).
