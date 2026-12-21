# W6-14 report: the SMALLS leftovers merged; the tracker NOT fixed, PR #47 still held

Ruling F25. Combined on top of the held PR #47: base `facc537b` (the tip of `w6/13-combined` plus F25). Neither
`origin/w6/13-combined` nor `origin/main` (`e217897a`) had moved, so neither was merged again. Merged tips:

| Tip | Task | Commit | Merge |
|---|---|---|---|
| SMALLS | the leftovers of W6-13 (F25 item 3) | `c58f6845` | `f6660b6b` |

**Conflicts: none.**

**Left out (failed): TRACK** (the tracker fix of F25 item 1), review rounds exhausted. Its last commit is `5e3e4515`
(branch `w614/TRACK-5`, document `docs/design/w6/w614-track.md` on that branch only); it is **not merged** and changes
no code. **The tracker is not fixed. PR #47 stays held and stays a draft** (section 2).

## 1. Per task: what changed and what was measured

| Task | What changed | Measured (job ids) |
|---|---|---|
| SMALLS item 1 | The rule of `sound` moved unchanged from `sm-diag` to `sm-mesh-api` as `pub fn is_sound_planar(m, code, entity)` next to `jacobian_test_covers` (re-exported; `sm-diag` and `sm-poly` call it). `sm-poly` `mesh.agglomerate` takes `criterion` (`flat` default, `sound`) through a new `AggCriterion`; under `sound` it drops the findings the rule calls information before it refuses; the message under `flat` is unchanged. The project setting `validity` does not reach an op (`ApplyCtx` has no settings); the SMALLS reviewer judged the per-call parameter the better design, since it is journaled. A warped quad next to a merged (polyhedral) coarse cell is still refused under `sound`. Tests: `agg_op::a_sound_coarse_mesh_with_warped_side_quads_agglomerates_under_sound_and_is_refused_under_flat` (deltas 0.02, 0.2), `agg_op::a_folded_cell_is_refused_under_both_criteria`; helper `warped_wedges::block_with_cap_at` | `20261220-220422-w614-smalls-crates` (crates `sm-mesh-api sm-diag sm-poly sm-engine sm-cli`, c3d-standard-8): build, test, test-1thread, both clippys rc=0; fmt rc=1 on one line, fixed in `b981ad4b`; `20261220-222117-w614-smalls-down` (downstream, after the fmt fix) rc=0 |
| SMALLS item 2 | The exported script's header line `// project setting: validity "sound"` is read back (`sm_engine::script::script_validity`, leading comments only) and `smesh run` sets the project's validity from it before running (stderr note). Not covered: a project that `run` creates itself (`smesh -p <new dir> run ...`) still judges by `flat`; the setting is written before the script is parsed, so a script that fails leaves the project switched. `history` is not replayed either (`sm-lang` has no statement for a setting). Tests: `sm-engine validity::the_header_line_of_an_export_is_read_back`, `sm-cli script_export::a_replay_judges_by_the_validity_of_the_source` (its mesh has no warped quad: it checks that the criterion travels, not that a verdict differs; the combine added that sentence to its doc comment) | same jobs |
| SMALLS item 3 | `smesh validate --criterion flat\|sound`; the text line ends `; criterion <name>, <n> information`. The JSON is unchanged. Test `w3_commands::validate_takes_a_criterion_and_the_text_names_it` | same jobs |
| SMALLS item 4 | `w610-beavrs/full.rs` prints `missing` for an absent `geom.jacobian` row; `w613-audit.md` section 7 marked as history, a row for the tracker's `planarity_tol` | docs and harness only |
| SMALLS item 5 | Fold test, full deck, c3-highmem-8: 4 counted rounds after a warm-up, before 20.837 s, after 26.104 s, adds 5.267 s (172 ns per wedge), 20.2 % of `validate_geometry` | `20261220-220218-w614-smalls-fold` |
| TRACK (failed) | Nothing merged. Its document (on `5e3e4515` only) measures, in exact arithmetic, that one triangle index in the state does not give the property (one crossing per geometric crossing, the same from both cells): a rule with `entered_tri` alone still ends 205 to 248 of about 3,700 grazing lines per case in the wrong cell (`w614-track/sim.py` on that branch). It proposes a flight line in the state instead (section 3) and leaves two parts of the argument open | none: no code, so no end test was run by the task |
| combine | `crates/sm-py/python/smartmesh/ops.pyi` regenerated (`mesh.agglomerate` gains `criterion: Literal['flat', 'sound'] \| None`); the SMALLS reviewer's corrections: `w613.md` full-deck spread `20.820` -> `20.822` (round 0 is the uncounted warm-up), `w614-smalls.md` items 1 and 2 (the two-enum follow-up, the uncovered replay path, the setting written before the parse, what the replay test proves), one doc-comment sentence on the replay test; `docs/ARCHITECTURE.md` one sentence (below); this report | `20261220-225309-w614-combine-stubs` (c3d-standard-8): `py.sh` with the stub written instead of checked, rc=0 (pytest, mypy --strict, clippy with `python`, the wheel checks) |

`docs/ARCHITECTURE.md`, paragraph "The surface of record of a warped quad" of the validity criteria: one sentence that the
tracker follows the fan for transversal lines but today loses lines that graze the centre of a warped face (598 of 1,728
at delta 0.02, `graze_accept.rs` still red).

## 2. The grazing test and the BEAVRS test, measured

Job `20261220-225204-w614-combine-redgate` (c3d-standard-8, AMD EPYC 9B14, `--worktree .`, tree: the merge `f6660b6b`
plus the uncommitted combine edits of that moment, docs only): `docs/design/w6/w613-audit/graze-run.sh` (copies
`graze_accept.rs` and the probe into the cloud checkout's `sm-rt` tests), then
`cargo test -p sm-mesher --all-features --test it -- --exact beavrs_sweep::the_mini_beavrs_mesh_is_sound_with_its_planarity_findings_as_information --nocapture`.
Log: `/private/tmp/claude-501/s/606246766085/scratchpad/w614-combine-redgate.log`.

**The grazing acceptance check is red, as written** (exit 101):

```
graze_accept::rays_grazing_the_centre_of_a_warped_face_are_not_lost panicked at graze_accept.rs:108:9:
9 grazing cases failed, first: ["delta 0.02 face 0 B': parallel to the mean plane, -1e-3 off the apex: lost true chord 1.2110004988623608 vs 2.4353072119300623",
 "delta 0.02 face 0 in the mean plane through the apex: lost true chord 1.6919735578176944 vs 2.434249270044918",
 "delta 0.02 face 1 A: through the apex, tilt 1e-3: lost true chord 0.7356183604101211 vs 2.4275529234265343",
 "delta 0.02 face 1 B': parallel to the mean plane, -1e-3 off the apex: lost true chord 0.25973309877560385 vs 2.4278953551253055"]
test result: FAILED. 0 passed; 1 failed
```

The probe:

```
SUMMARY delta 0: 0 BAD-FROM-APEX of 24, 0 LOST, 0 WRONG-CELL chords, 1728 grazing lines, ... max chord-sum error 8.88e-16
SUMMARY delta 0.02: 1 BAD-FROM-APEX of 24, 598 LOST, 0 WRONG-CELL chords, 1130 grazing lines, ... max chord-sum error 8.88e-16
SUMMARY delta 0.2: 5 BAD-FROM-APEX of 24, 658 LOST, 0 WRONG-CELL chords, 1070 grazing lines, ... max chord-sum error 4.44e-16
```

The same as W6-13 (598 at 0.02; 658 at 0.2 as in the W6-13 AUDIT cloud rerun, where the committed log says 655: the
count at the finest offsets is not bit-stable across machines). The check's cases and bounds are untouched.

**The BEAVRS test passes** (exit 0, unedited):

```
before the move: sound true 37801 37801 {geom.planar: 37801} flat false 37801 {geom.planar: 37801}
before the move: face flatness under the transport profile: warn 0, fail 0, smallest 0.9999753665581878
after the move: sound true 37801 37801 {geom.planar: 37801} flat false 37801 {geom.planar: 37801}
after the move: face flatness under the transport profile: warn 0, fail 0, smallest 0.9999753665581878
test result: ok. 1 passed
```

**STILL HELD.** F25 item 1 holds PR #47 until the tracker is fixed. The BEAVRS check is green, but the tracker is not
safe on that mesh for grazing lines, so the PR stays a draft. What is missing:

1. The property is not established. Two parts of TRACK's argument stay open (`w614-track.md` section 8 on
   `5e3e4515`): the total order of events across faces along the perturbed line `L_eps`, ties broken by the
   perturbation (the straddling cluster, `A -> B -> C` across an edge); and exact parameters for near-tangent triangles
   (its section 3 item 4). Closing them needs a proof or an exact-arithmetic prototype of `A -> B -> C` on the
   constructed pair at tilts 1e-9 to 1e-1, checked against `w614-track/sim.py`.
2. The state need is larger than the approved change. The user approved `entered_tri`; TRACK measures that one triangle
   index does not give the property and asks instead for a flight line in `TrackState` and `SmrtState` (section 3).
   Whether that is still the change approved in F25 is for the orchestrator and the user.
3. Old C clients: nothing in the library refuses a client built against an older header (no entry point takes a size
   or version). A check needs such an argument in an entry point, outside TRACK's ownership.

## 3. The contract and the C ABI

**No change in this PR.** `git diff facc537b..HEAD -- crates/sm-rt-api crates/sm-rt-capi crates/sm-rt` is empty;
`SMRT_ABI_VERSION` stays `10200`; `TrackState` and `SmrtState` are as before. A program built against the current C
header needs no rebuild for this PR.

What the fix would need, as TRACK's unmerged proposal states it (not done): in `TrackState` the fields `flight_o: [f64; 3]`,
`flight_dir: [f64; 3]`, `flight_s: f64`, `flight_t: f64`, `flight_valid: u32` (eight doubles and one word; `entered_tri`
would no longer be needed by the rule); the same appended to `SmrtState` with no offset moved; a layout change, so
`SMRT_ABI_VERSION` 10200 -> 20000 (major), with `smrt.h`, `smrt.f90`, `types.rs`, `abi.rs`, `header.rs`, `chords.c`,
`convert.rs`, the layout test and `DESIGN.md` following. Appending any field, `entered_tri` alone included, is such a
layout change. A program built against the old header would then have to be rebuilt; if it is not, `smrt_get_state`
writes past the caller's buffer and `smrt_set_state` reads past its end, and nothing refuses it (item 3 above).

**The one frozen-crate change in this PR** (delegated by F25 item 1, "No behaviour changes"): `sm-mesh-api`
`pub fn is_sound_planar(m, code, entity) -> bool` in `validate.rs`, re-exported from `lib.rs`; its body is the rule
that was in `sm-diag`, whose outputs are byte-identical (no golden or census row moved).

## 4. Assertions that changed in any test (F19 item 1, F20 item 2)

None. `git diff facc537b..HEAD -- crates | grep '^-.*assert'` is empty: every test change is an addition (the five
tests of section 1). `block_with_cap` now delegates to `block_with_cap_at(delta, 1.0, false)`, which builds the same mesh
(the SMALLS reviewer checked it); its tests pass unchanged. The combine changed one doc comment. `graze_accept.rs` and the
BEAVRS test are unchanged. No tolerance, quality limit or profile changed.

## 5. Pin table

| Pin | State | Moved | Cause |
|---|---|---|---|
| `tools/platform/expected.txt` (macOS rows) | `unchanged` (`tools/bless.sh --check --no-linux all` rc=0; Linux rows NOT CHECKED, `--no-linux`; the GitHub gate checks x86_64) | 0 | none |
| `docs/design/w6/census-base.txt` | `census-merge: 0 changed row(s)`; `census.sh --compare`: **0 differing of 300 keys** | 0 | none: `is_sound_planar` moved unchanged, the `sm-diag` schema goldens did not change |
| goldens (`bless.sh golden`) | every golden test passes | 0 | the new op parameter `criterion` of `mesh.agglomerate` is listed by no golden (`sm-mcp tools.standard.txt` holds op names only); the `smesh validate` text change is after the pinned prefix |
| `crates/sm-py/python/smartmesh/ops.pyi` (the stub golden) | regenerated | 1 line | `mesh.agglomerate` takes `criterion` (SMALLS item 1); job `20261220-225309-w614-combine-stubs` |
| `rtbench` (`expected_sha256.txt`), `flat` (`flat_golden.rs`), `viewdist` | `unchanged` | 0 | none: no tracker code changed |
| `PLANAR_INFORMATION` (`beavrs_sweep.rs`) | 37,801 | 0 | none |
| `tools/intake/manifest.json` | no verdict flips (the gate's intake step, 3 of 3) | 0 | none |
| 17x17 exit hashes (`5f5845765a12fe83 c756d7e30cfdff37`), estimate 4,112,210 | unchanged in all 6 runs (section 6) | 0 | none |

No pinned value inside a test was edited by the combine or by SMALLS.

Local, macOS arm64, tree `d614a18c`: `CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only
CARGO_INCREMENTAL=0`; `cargo build --workspace --exclude sm-py --all-features` rc=0; `tools/bless.sh --check --no-linux all`
rc=0 (every kind `unchanged`, every golden test passes); `tools/census/census.sh --compare docs/design/w6/census-base.txt`
rc=0, 0 differing of 300 keys; `cargo fmt --all -- --check` rc=0; `tools/ci/onethread.sh --check` rc=0 (51 packages, 251
filters, 834 of 5,268 runnable tests; the totals comment of `onethread.txt` restated from 833 of 5,263). No row added:
the one new selected test is SMALLS's `script_export::a_replay_judges_by_the_validity_of_the_source`, picked up by the
existing `script_export::` filter; the other new tests assert no pinned hash, golden or 1-vs-N comparison (the two
`agg_op` tests compare the state hash before and after a refused call within one run).

## 6. Combine gate

| Check | Job / where | Machine | Tree | Result |
|---|---|---|---|---|
| `tools/cloud/run.sh gate` (ci, py, intake) | `20261220-234858-w614-combine-gate` | c3d-standard-8, AMD EPYC 9B14 | `d614a18c` | **rc=0**: ci rc=0 (2474 s; nextest 5267 of 5267 passed, 75 skipped; `onethread.sh` 833 of 5267), py rc=0 (91 s, `py.sh: ok`), intake rc=0 (194 s, 3 of 3). The warm-server flake did not occur |
| `tools/cloud/run.sh exitcaps` | `20261220-234907-w614-combine-exitcaps` | c3-standard-8, Xeon Platinum 8481C | `d614a18c` | **rc=0**, 3 rounds under every cap (table below) |
| grazing check and BEAVRS test by name | `20261220-225204-w614-combine-redgate` | c3d-standard-8 | `f6660b6b` + docs | grazing red as written, BEAVRS passes (section 2) |
| stub regeneration and `py.sh` | `20261220-225309-w614-combine-stubs` | c3d-standard-8 | `f6660b6b` + docs | rc=0 |
| bless check, census, fmt, onethread check | local | macOS arm64 | `d614a18c` | section 5 |
| GitHub, all jobs | the PR | GitHub runner | tip | recorded in the PR body |

The commits after `d614a18c` change this report, one doc comment of a test and the totals comment of `onethread.txt`.

Exit test (17x17 assembly, wedge route), caps of F14 item 2:

| Round | Default pool, wall / CPU / peak (cap 85 s, 7 GB) | One thread, wall / CPU / peak (caps 115 s, 115 s, 7 GB) |
|---|---|---|
| 1 | 51.8 s / 92.3 s / 4718 MB | 74.1 s / 74.1 s / 4659 MB |
| 2 | 52.3 s / 92.9 s / 4718 MB | 74.3 s / 74.2 s / 4659 MB |
| 3 | 52.2 s / 92.9 s / 4717 MB | 74.2 s / 74.1 s / 4659 MB |

Every round: estimate **4,112,210**, cells 3,531,240, final hashes `5f5845765a12fe83 c756d7e30cfdff37` (as W6-13).

## 7. Files outside the stated ownership

SMALLS, disclosed by the worker or its reviewer, for the orchestrator to accept: `docs/design/w6/w613-fold/run.sh` (a
comment only: c3-highmem-8, `W613_ROUNDS=4`), `docs/design/w6/w610-beavrs/full.rs` (item 4), `docs/design/w6/w613-audit.md`
(item 4), `docs/design/w6/w613.md` (item 5), and `crates/sm-mesh-api` (`is_sound_planar`, delegated by F25).

## 8. Open items, for the user and the orchestrator

1. **STILL HELD: the tracker loses grazing lines on warped faces** (section 2: the two open parts of the argument, the
   state need beyond `entered_tri`, no refusal of old C clients).
2. TRACK's replay note: a replay that must be bit-identical to the live run on a warped mesh would need the flight line
   of each segment end recorded (planar meshes are not affected).
3. SMALLS item 2, reviewer's should-fix not applied in code: `smesh -p <new dir> run export.smesh` (run creates the
   project) still judges by `flat`; the header's setting is written before the script is parsed, so a failing script
   leaves the project switched. Either apply the setting after the run succeeds (and create the project with it), or
   say so in the `run` help (a help-golden change).
4. SMALLS item 2: the replay test's mesh has 0 information findings, so it does not show a differing verdict; a public
   deck a script can build cheaply would make it a real verdict test.
5. `AggCriterion` (`sm-poly`) and the criterion of `mesh.validate` (`sm-diag`) are two enums with the same spelling; one
   `Criterion` next to `is_sound_planar` in `sm-mesh-api` would be a later sharpening.
6. Settings in `ApplyCtx` are **not** requested: the SMALLS reviewer argued that an op whose result depends on a mutable
   project setting would change what a replay of the same journal rebuilds; the criterion is a journaled parameter.
7. Left open from F25 item 3: OpenFOAM `split_warped_faces` on sound meshes; the two planarity measures (tracker and
   validator); higher-order cells in the Jacobian test; F24 item 8. The even spread stays off (F25 item 1).
