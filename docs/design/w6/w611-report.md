# W6-11 report: planarity by cause, the volume move, the level-layer marks (API and curve only), W6-10 leftovers (combine)

Base: `96d2d3e3` (main `835b4081` plus rulings F19 item 1 and F20). Main did not move. Merged tips, in order:

| Tip | Task(s) | Commit |
|---|---|---|
| API-CHAIN | TIDY `03bb1282`, ESTIMATE `5a73897d`, LDESIGN `0d647119`, MARKS `5b88a31f`, CURVE | `e9bc99dd` |
| PLANAR-CHAIN | PLANAR `b6bf5465`, SHIFT | `155d0e92` |

**Both merges were clean**: no textual conflict. The conflicts the plan expected (`conformance.rs`, the comments and counts
of `beavrs_sweep.rs`, the `mod` lines of `tests/it/main.rs`) came from LAYERS and SMALL, which are left out; the two chains
touch different `mod` lines and different paragraphs.

**Left out (failed, F20 item 6): LAYERS and SMALL.** Both ran out of review rounds; neither is reported as done.
- **LAYERS** (level layers per swept piece through the sweep): blocked. Its END TEST (the levelled mini mesh is valid at
  least as well as without the option) fails on its own branch `1d8a763e`: `geom.planar` 37,811 with the option on against
  37,801 off before the move, 50,409 against 50,367 after it (on its own base, without PLANAR's move). The task returned no
  code. What it asks for: an orchestrator decision, either a task that makes the planarity of a lateral quad independent of
  its height, or a ruling that argues another criterion on its merits (question 1).
- **SMALL** (two-writer seeds, overlay compare): blocked on an accessor `Overlay::next_serial()` in the frozen `sm-topo-api`
  (its `api_change_request`, open item 6). Its branch `51ef4ef3` is not merged, so the conformance seeds still fail as at
  W6-10 (section 5 b).

**Consequence for the title and for the switch:** level layers are **not** an option a user can pick on this tree. The
marks exist in `sm-scheme-api` (MARKS: the closure, slab counts, hard `Fixed` rows, `Plan.levels`) and the `equal` curve
scheme places nodes at them (CURVE), but no op sets `Defaults.layers` (the op `mesh.default_layers` of section 12.1 was
LAYERS' step) and no scheme returns level columns (`sm-scheme-sweep` does not implement `Scheme::level_columns`). Off is
the only state reachable from a script, and off keeps every plan's bytes (pins unchanged, section 6).

Combine commits on top:
1. `d72ecb1b`: one-thread rows for the new 1-vs-N and pinned tests (section 7); three reviewer doc corrections: the
   `MeshBudget` rustdoc names `Driver::estimate_cells_sized` (doc only, `intent_ops.rs`); `beavrs-quality.md` section 14
   says the curve refusal kind is `NotApplicable`, as the code returns (the kind was not changed: F4 item 4); the PLANAR
   report says 116,329 claimed plus 41,895 hung nodes, 158,224 moved in all.
2. `7332ee2b`: the one-thread totals line restated from `onethread.sh --check`.
3. This report (doc only, after the gate).

**For the user before the merge (F4 item 3):** no global pin moves (bless check rc=0, census 0 differing of 300 keys);
intake: section 8.

## 1. Per item: what changed and what was measured

| Item | What changed | Measured (job ids) |
|---|---|---|
| TIDY (F19 item 3, W6-10 leftovers) | `#[non_exhaustive]` on `SlitPos`, `SlitHold`, `CopyMember`, `CopyClass`; `Scheme::takes_carried_cuts` (defaulted, true for the three triangle schemes) replaces the name list `CARRY_SCHEMES`; `copy_across_slits` returns a `Correspondence` error; the floor retry only on a proven infeasibility that names a floor, dropping only the floors named (`set-chain-floor` attempts); `check_fit` refuses a declared `max_shift` above the measured shift; `Assembled` arm in `census.rs` and `plan_query.rs` (prints `Assembled`/`assembled` for an assembled face, was `Other`); morph keeps normalised arc length; the interval search growth measured (face-sets.md 7e) | `20261218-132819-w611-tidy-review-crates` green; effort `20261218-112236-w611-tidy-effort3`, `20261218-115231-w611-tidy-decks`; the `set_keys` clause pinned by a test with a mutation check |
| ESTIMATE (W6-10 leftover) | the estimate reads the size field (`Driver::estimate_cells_sized`), one axial count per sweep, copies resolved to their roots, assembled faces as the sum of their sources; `mesh.plan` prints the sized estimate (commit `382b5b3e`, outside the task's ownership: question 3); `check_budget` refuses on the sized estimate | mini 1,162,793 against 1,008,957 cells (1.152); 17x17 4,112,210 / 3,531,240 (1.165); full deck 34,929,545 / 30,639,096 (1.140, this combine, section 3); never below per volume on all three (review job `20261218-181222-w611-ESTIMATE-rvmeasure`); `20261218-174205-w611-estrev2-crates` green |
| LDESIGN | `beavrs-quality.md` section 12: the switch, the closure over targets, slabs with counts as hard rows, close heights and the weight limiter, the conformance case, end tests; `docs/design/w6/layers/` (closure counter, recount.py) | the counts of 12.0 (section 4 here); jobs in 12.0 and 12.9; nothing built |
| MARKS (step 1 of 3) | `sm-scheme-api/src/levels.rs`: `close_levels`, `slab_count`, the weight limiter, `EdgeSlabs`; `Defaults.layers`, `layers_weight_floor`; `Scheme::level_columns`, `Scheme::honours_slabs` (defaulted); `Plan.levels`, `Origin::Levels`; `GenCtx::edge_slabs`, `edge_marks`; the planner's `level_pass` (entered only in `Level` mode); section 13 | 14 tests in `levels::`, the mini figures of 12.2 reproduced; downstream green at `b33404e4` |
| CURVE (step 2 of 3) | `engine::slab_node_params`; `equal` (and `curvature(0)`) place nodes at the cuts, equal arc length per slab; `bias`, `dualbias`, `stretch`, `curvature(c != 0)` refuse a marked edge (`NotApplicable`); section 14 | 11 tests in `slabs::`; `20261218-221926-w611-curve-crates` and `20261218-222536-w611-curve-down2` green |
| PLANAR (F20 item 1, first two) | classification of the findings by cause (both decks); `volfit.rs` (`surfaces` mode): the columns that hang under a moved node move with it (`hung`, `blocked`, `conflicts` in the move report); the `beavrs_sweep` bound tightened (the move adds no finding) | mini 37,801 / 37,801 before/after the move (was 37,801 / 50,367); full deck 910,824 / 910,824 (was 910,824 / 1,306,402); every volume within 3.8e-12 of CAD; jobs `20261218-080211-w611-planar-mini-old`, `20261218-080220-w611-planar-full-old`, review `20261218-102748-w611-planar-rev-checks`; this combine, sections 2, 3 |
| SHIFT (F20 item 1, the options) | `docs/design/w6/shift-planarity.md` only: options 1 to 5 measured on the mini fixture, the criterion on its merits, a recommendation and questions | job ids in its header; the 2c split rerun by the review `20261218-130916-w611-shift-rev3-split`; nothing built |
| LAYERS | **left out**: no code (above) | its branch's figures above, not on this tree |
| SMALL | **left out**: not merged (above) | none on this tree |

## 2. Planarity findings by cause, and the red gate before and after this wave

By cause (PLANAR's classification, both decks; the same two causes on both):

| Cause | Owner volumes (full / mini) | Findings before the move, full / mini | After the move, W6-10 | After the move, W6-11 |
|---|---|---|---|---|
| Near volumes: the gradual shift slants the lateral quads (every cell of a near volume is slanted) | 578 / 18 | 910,824 / 37,801 | 910,824 / 37,801 | 910,824 / 37,801 |
| Nested volumes: the move shifted a cylinder's nodes and left the hanging column beside it | 1,155 / 35 | 0 / 0 | 395,578 / 12,566 | **0 / 0** |
| Chained, none, none+slit | the rest | 0 | 0 | 0 |
| **Total** | 12,043 / 371 | **910,824 / 37,801** | 1,306,402 / 50,367 | **910,824 / 37,801** |

Size of the near-volume measure before the move (full deck): 605,200 in 1e-6..1e-5, 264,112 in 1e-5..1e-4, 41,512 in
1e-4..1e-3, none above 1e-3. The remaining defect is the shift's (SHIFT, question 2); the move's is fixed.

**The red gate**, `beavrs_sweep::the_mini_beavrs_mesh_is_valid_at_the_default_planarity`, run by this combine in job
`20261219-042345-w611-combine-seams` (c3d-standard-8, the combined tree as a patch on `96d2d3e3`). Command:
`cargo test --release -p sm-mesher --test it -- --ignored --exact beavrs_sweep::the_mini_beavrs_mesh_is_valid_at_the_default_planarity --nocapture`
(`--release` added to the task's literal command; the profile is the only difference). The test prints both lines
before it asserts:

| | before the move | after the move | outcome |
|---|---|---|---|
| W6-10 (main `835b4081`) | 37,801 `geom.planar` | 50,367 `geom.planar` | fails on its own assertion |
| W6-11 combined, N threads | **37,801 `geom.planar`** | **37,801 `geom.planar`** | fails on its own assertion (`beavrs_sweep.rs:171`, `before the move: {geom.planar: 37801}`), rc 101 |
| W6-11 combined, `RAYON_NUM_THREADS=1` | 37,801 `geom.planar` | 37,801 `geom.planar` | the same |

It is still red, as expected; nothing was done to it. With level layers on: **not measurable** (no switch reaches
`mesh.run` on this tree). PLANAR edited the test's doc comment (comment only; body, `ignore` and assertion unchanged):
question 4.

## 3. The full BEAVRS deck on the combined tree

Job `20261219-042315-w611-combine-beavrs`: c3d-highmem-8 (AMD EPYC 9B14, 8 threads on 4 cores, 62 GB), the combined tree
at `f44c70a1` as a patch on `96d2d3e3`, command `FULLCAP=6000 bash docs/design/w6/w610-beavrs/full.sh`, the settings of
`profile-beavrs.md` as in W6-10 (thickness k 0.25, tol 0.00035, h_max 0.65, 10 cm on vertical edges, budget 1e8, strategy
`prism`). Exit 0. One run. Option off only: level layers on is not reachable (LAYERS left out).

| | W6-10 (`20261217-173816-w610-combine-beavrs`) | W6-11 combined |
|---|---|---|
| plan status | `will_run` | `will_run` |
| estimate (`mesh.plan`) | 75,462,396 (2.46x) | **34,929,545 (1.140x)**, never below per volume (ESTIMATE review) |
| cells | 30,639,096 wedges, 15,620,908 vertices | 30,639,096 wedges, 15,620,908 vertices (unchanged) |
| volumes meshed | 12,043 of 12,043 | 12,043 of 12,043 |
| budget 1e8 | not exceeded | not exceeded |
| wall, total | 1,297.8 s | 1,304.3 s (setup + auto + plan 703.2; run + info 207.1; validate 143.9; quality 15.1; conformity 0.7; `preserve_volume` 33.9; validate again 142.3; quality again 14.6; CAD 14.1; info 13.5) |
| CPU | 1,937 s user + 62 s system | 1,947.6 s user + 62.8 s system (153%) |
| peak memory | 31.5 GB | 31.8 GB (RSS high-water mark 31,767,712 kB) |
| conformity | 0 nonconformal faces | 0 nonconformal faces |
| validity at 1e-6, before the move | 910,824, all `geom.planar` | 910,824, all `geom.planar` |
| validity at 1e-6, after the move | 1,306,402, all `geom.planar` | **910,824, all `geom.planar`** |
| at 1e-3 (the bound of the defect) | 0 before and after | 0 before and after |
| interval search (`SM_IIA_STEPS=1`) | 10,393,466 steps per search (guard 5e8) | 10,393,466 steps per search, 3,019 variables, 1,441 rows, 8 searches (4 free, 4 capped), guard 5e8 |

The ten owners with most findings (3,527 to 3,528 each: Volume#12657, #12695, #12771, #12809, #12011, #12049, #12087, ...)
are near volumes, the same before and after the move. The timings are c3d, comparable only with the W6-10 c3d run.

**Quality (openfoam), reported:**

| metric | failing, before the move | worst | failing, after the move | worst |
|---|---|---|---|---|
| non-orthogonality | 10,431,167 faces | 89.902 deg | 10,431,217 | 89.902 deg |
| cell determinant | 3,532,368 cells (11.5%) | 0.344 | 3,534,880 | 0.344 |
| skewness, interpolation weight, face flatness, face concavity | 0 | 2.748, 0.5, 1.0, 0.0 | 0 | 2.734, 0.5, 1.0, 0.0 |

The move adds 50 non-orthogonal faces and 2,512 determinant failures (W6-10 did not report the after-move quality, so no
comparison is possible).

**Volume per material after `preserve_volume`** (every volume meshed):

| Material | volumes | CAD cm3 | relative error of the sum | worst one volume |
|---|---|---|---|---|
| Air | 1 | 8.994260437 | -2.2e-15 | 2.2e-15 |
| Air TH | 2 | 244.6732651 | -3.0e-15 | 3.2e-15 |
| Borated Water | 6,407 | 130,492.0660 | -4.5e-16 | 4.8e-13 |
| Fuel 1.6% | 264 | 46,657.43854 | 1.6e-15 | 1.3e-14 |
| Helium | 528 | 3,786.007473 | -3.7e-13 | 9.5e-13 |
| Inconel 718 | 842 | 241.0440904 | -3.6e-13 | 3.6e-12 |
| SS SPN | 528 | 4,130.813692 | -2.1e-14 | 2.3e-14 |
| Water SPN | 629 | 6,787.595286 | 6.7e-15 | 2.1e-13 |
| Zircaloy 4 | 2,842 | 18,653.31337 | 7.4e-14 | 2.4e-12 |

Equal to W6-10's table to the printed digits. The move's `hung`, `blocked` and `conflicts` counts are not printed by the
full-deck harness (the op returns them in an info string the harness does not read): not measured on the full deck (open
item 3); they are 41,895, 0 and 0 on the mini fixture.

Logs: `/private/tmp/claude-501/s/606246766085/scratchpad/w611-combine/beavrs/20261219-042315-w611-combine-beavrs/out/`.

## 4. Level layers off against on (the table the user decides from)

On this tree only **off** exists. The "on" column is what LDESIGN counted from the plans (12.0, 12.2) and what LAYERS
measured on its own branch before it was left out; neither is a mesh of this tree.

| | off (this tree, measured) | on: LDESIGN counts (closure only) | on: LAYERS branch `1d8a763e` (not merged) |
|---|---|---|---|
| pieces that ask / reached / reached but not asking (mini) | n/a | 35 / 69 / 60 | as LDESIGN |
| the same, full deck | n/a | 1,369 / 2,073 / 1,784 | not measured |
| cells added | 0 | 0 on the mini and the full deck (count rule: exact halves down; halves up would add 17,701 on the mini) | not restated in its last report |
| interval search steps | mini 9,529,479 per search; full 10,393,466 | unchanged (counts enter as hard `Fixed` rows) | not restated |
| smallest interpolation weight (limit 0.05) | 0.0559 | 0.0554 (both decks), 0 failing | n/a |
| `geom.planar` before / after the move, mini | 37,801 / 37,801 | n/a | 37,811 / 50,409 (its base had the old move; off there: 37,801 / 50,367) |
| determinant failures, mini / full | 103,422 / 3,532,368 (W6-10 harness) | 9,372 / 409,800 cells (perfect prisms over thin triangles) | not restated |

The decision the user faces is not yet the cost (LDESIGN: no cell added) but the criterion: LAYERS' levelled mesh had 10
more planarity findings than off (question 1).

## 5. Seams checked after the merge

Job `20261219-042345-w611-combine-seams` (c3d-standard-8, release test binary, `--test-threads=1` for the mini-fixture
modules). Summary: `/private/tmp/claude-501/s/606246766085/scratchpad/w611-combine/seams/20261219-042345-w611-combine-seams/out/summary.txt`.

(a) **The fixed volume move with level layers on, on the mini fixture: not measurable**, since no switch reaches the
mesher (above). With the option off on the combined tree (MARKS' `level_pass` in the planner, CURVE's slab branch in
`equal`, TIDY's floor retry and `check_fit`, PLANAR's move): `planar_move::the_move_adds_no_non_planar_face_on_the_mini_beavrs`
passes: 37,801 non-planar faces before the move, 37,801 after, 0 new, 1,008,957 cells, worst volume against CAD 3.777e-12,
no inverted cell, conformal. The nested stack: 0 before, 0 after, 412 cells. `beavrs_sweep::` (the tightened bound, the
determinism test, no refused volume) passes: 1,008,957 wedges in 371 volumes.

(b) **The two-writer conformance test, everything in:** `conformance::` with the default seeds: 20 of 20 pass. With
`SM_CONF_SEED` 424242, 31337, 777777: 19 of 20 each; `every_declared_op_means_the_same_after_a_perturbation_outside_its_uses`
fails at `conformance.rs:1070` on `model.webcut_plane` with a `delta` violation in cases 41, 19 and 32 (P = `model.create_brick`,
`mesh.size`, and for 777777 a second `model.create_brick`). These are the W6-10 failures exactly (w610-report open item 3);
SMALL's judge fix is not merged, so they stand (open item 6). No new failure.

(c) **The estimate against the generated count with level layers on: not measurable.** Off:
`estimate_volumes::the_mini_beavrs_estimate_is_an_upper_bound_per_volume_kind_and_within_the_factor` passes
(estimate 1,162,793, cells 1,008,957, 1.152); the full deck in section 3 (1.140).

## 6. Pin table

| Pin | Result | Rows moved | Cause |
|---|---|---|---|
| `tools/platform/expected.txt` (120 identity rows, macOS) | unchanged (`tools/bless.sh --check --no-linux all` rc=0) | 0 | none |
| Linux rows of `expected.txt` | not checked locally (`--no-linux`); the GitHub gate asserts x86_64 | n/a | n/a |
| `docs/design/w6/census-base.txt` | unchanged (`census.sh --compare`: 0 differing of 300 keys) | 0 | none |
| goldens, `rtbench`, `flat`, `viewdist` | unchanged (same bless check) | 0 | none |
| `tools/intake/manifest.json` | see section 8 | | |
| pins inside the tasks' crates | none moved (every test diff of the wave adds lines only, except the `beavrs_sweep.rs` comments of section 9) | 0 | none |

TIDY's `Other` to `Assembled` change shows only in `mesh.census` and `plan_query` output for an assembled face; no pinned
row holds that string. ESTIMATE's sized estimate moves no pinned row: no golden or census row prints `estimated_cells`
(the cell counts and hashes are unchanged). Nothing was blessed.

Local, macOS arm64, on the merged tree `f44c70a1` with the `onethread.txt` rows of `d72ecb1b` (the doc-only `intent_ops.rs`
comment of `d72ecb1b` was made while the bless check ran; it is a comment, and the cloud gate ran on the final tree): `CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only CARGO_INCREMENTAL=0`;
`cargo build --workspace --exclude sm-py --all-features` rc=0; bless check rc=0; census rc=0; `tools/ci/onethread.sh --check`
rc=0 (51 packages, 249 filters, 830 of 5,194 runnable tests); `cargo fmt --all -- --check` rc=0. Logs under
`/private/tmp/claude-501/s/606246766085/scratchpad/w611-combine/local-*.log`.

## 7. Combine gate

| Check | Job / where | Machine | Tree | Result |
|---|---|---|---|---|
| `tools/cloud/run.sh gate` (ci, py, intake), first run | `20261219-045516-w611-combine-gate` | c3d-standard-8 | `7332ee2b` | **rc=1**: ci rc=100 (1267 s): 5192 of 5193 passed, `sm-cli warm::cancelling_a_waiting_call_leaves_the_server_and_the_project_consistent` failed at `warm.rs:604` (`warm status` never showed `, 1 waiting` within its 400 polls), so the one-thread pass did not run; py rc=0 (87 s); intake rc=0 (193 s) |
| the warm-server tests alone | `20261219-052749-w611-combine-warm` | c3d-standard-8 | `7332ee2b` | `warm::` 5 rounds, 29 of 29 each (36.8 s a round), the failing test included. No crate of the wave touches sm-cli, sm-server or sm-mcp: a timing flake under load (it ran beside the 600 s `estimate_volumes` and the intake). Not fixed (open item 9) |
| `tools/cloud/run.sh gate`, second run | `20261219-052741-w611-combine-gate2` | c3d-standard-8 | `7332ee2b` | **rc=0**: ci rc=0 (2275 s; nextest 5193 of 5193; `onethread.sh` 829 of 5193, the sm-mesher part 504.7 s), py rc=0 (91 s), intake rc=0 (190 s); 2819 s, AMD EPYC 9B14 |
| `tools/cloud/run.sh exitcaps` | `20261219-045322-w611-combine-exitcaps` | c3-standard-8 | `d72ecb1b` (code equal to `7332ee2b`) | **rc=0**, 3 rounds under every cap (table below); Xeon Platinum 8481C |
| `tools/bless.sh --check --no-linux all`, census compare | local | macOS arm64 | section 6 | rc=0, nothing moved |
| `cargo fmt --all -- --check`, `tools/ci/onethread.sh --check` | local | macOS arm64 | section 6 | rc=0, rc=0 |
| GitHub, all jobs | the PR | GitHub runner | tip | recorded in the PR body (this report is not re-committed for it) |

The gate's ci step grew from 1524 s (W6-10) to 2275 s: `estimate_volumes` takes about 600 s in the default pass and runs
again in the one-thread pass (the sm-mesher part of that pass is 504.7 s).

Exit test on the combined tree (17x17 assembly, wedge route), against the caps of F14 item 2:

| Round | Default pool, wall / CPU / peak (cap 85 s, 7 GB) | One thread, wall / CPU / peak (caps 115 s, 115 s, 7 GB) |
|---|---|---|
| 1 | 50.8 s / 91.5 s / 4716 MB | 72.7 s / 72.7 s / 4658 MB |
| 2 | 51.0 s / 91.8 s / 4725 MB | 73.4 s / 73.4 s / 4658 MB |
| 3 | 51.5 s / 92.8 s / 4716 MB | 72.7 s / 72.7 s / 4658 MB |

Every round: estimate **4,112,210** (W6-10: 7,619,869; ESTIMATE), cells 3,531,240, final hashes
`5f5845765a12fe83 c756d7e30cfdff37` (unchanged). W6-10's combine gave 49.5 to 50.2 s and 71.4 to 71.9 s; two jobs, not one
interleaved comparison, so the 2% difference is not a measured regression.

## 8. Intake

The gate's intake step (`milestone_w5_intake`) passed in both gate runs (193 s, 190 s): every verdict is as in
`tools/intake/manifest.json`. **No intake verdict flips.** The manifest is untouched.

## 9. Assertions that changed in any test (F19 item 1, F20 item 2)

Every test diff of the wave against `96d2d3e3`, compared line by line. Removed or changed lines exist only in
`crates/sm-mesher/tests/it/beavrs_sweep.rs`; every other test change is an addition.

| Test | Old | New | Count or criterion |
|---|---|---|---|
| `beavrs_sweep::the_sweepable_mini_beavrs_volumes_mesh_as_wedges_with_their_cad_volumes` | after the move: only `geom.planar` fires; no face off by 1e-3 | the same, plus `assert_eq!(final_valid, valid)` and `assert_eq!(codes, codes0)`: the move adds no finding | **criterion tightened** (a bound of the defect; F20 item 2 allows tightening) |
| the same test, comments | "the quads next to the circle ... are warped" | "none is added ... since W6-11 the columns that hang under a moved node move with it" | comment |
| `beavrs_sweep::the_mini_beavrs_mesh_is_valid_at_the_default_planarity` (the red gate) | doc comment: "... and, after the move, on the quads next to the circle of a nested cap" | adds "(fixed in W6-11: the move now adds none, and what is left is the 37,801 quads of the near volumes)" | **comment only**: body, `ignore` and assertion unchanged; edited although the task said not to (question 4) |

New criteria (added, not changed): `estimate_volumes` asserts the 1.25 factor **per plan and per kind** (on the two
representatives of each kind together) and never-below **per row**; it does not assert 1.25 per volume. The per-volume
maximum ratio is 1.47 on the mini and the full deck and 1.565 on the 17x17 (ESTIMATE review), which the criterion does not
cover. The never-below margin is thin and empirical: the smallest ratio on a volume whose estimate is not exact is 1.028 on
the 17x17 and 1.038 on the mini and the full deck (the 2.7% `TRI_FILL` margin; `FIELD_GROWTH` 0.5 is an assumption about the
mesher, not a proven bound). `planar_move::` asserts no new non-planar face, no inverted cell, conformity and 1e-9 against
CAD. `levels::` and `slabs::` assert analytic values.

## 10. Additions to the frozen crates (for rulings.md)

`sm-scheme-api` only (F20 item 4: one task at a time). Nothing in `sm-testkit` or another `*-api` crate.

- **TIDY** (F19 item 3, the listed follow-ups): `#[non_exhaustive]` on `SlitPos`, `SlitHold`, `CopyMember`, `CopyClass`; the
  defaulted `Scheme::takes_carried_cuts()` in place of `CARRY_SCHEMES` (a sharpening: another crate's scheme names leave the
  contract); `copy_across_slits` returns `Correspondence` instead of indexing; `check_fit` refuses a `max_shift` above the
  measured shift plus the tolerance.
- **ESTIMATE**: `Driver::estimate_cells_sized(plan, view, targets, size: Option<&dyn SizeField>)`, beside
  `estimate_cells` (kept; it is the no-field figure `explain_plan` still fills, open item 4); `check_budget` in `driver.rs`
  uses the sized one; a W6-11 section in `crates/sm-scheme-api/DESIGN.md`.
- **MARKS** (F19 item 2, F20 item 4): module `levels` (`LayerMode`, `CapSide`, `LevelColumn`, `LevelColumns`, `EdgeSlabs`
  with `total()` and `marks()`, `EdgeTotal`, `LevelConfig`, `LevelStats`, `LevelClosure`, `LevelError`, `close_levels`,
  `slab_count`, `slab_count_ratio`, `DEFAULT_LAYERS_WEIGHT_FLOOR`); `Defaults.layers`, `Defaults.layers_weight_floor`,
  `with_layers`, `layers_floor`; defaulted `Scheme::level_columns` and `Scheme::honours_slabs`; `Plan.levels`;
  `Origin::Levels { asked_by }`; `GenCtx::edge_slabs`, `GenCtx::edge_marks`. Every one is skipped when empty, `Off` or
  `None`, so an off plan keeps its bytes (pins unchanged, section 6). Section 13 of `beavrs-quality.md` records where it
  differs from the task text (slabs, not node-index marks; closure over the targets; counts as `Fixed` rows).
- Not added: a public constructor on `EdgeSlabs` (CURVE builds it through serde in tests; question 6).

## 11. The effort guard (F20 item 7)

Measured, not restated: `DEFAULT_MAX_STEPS`, its rustdoc and its test are untouched.
- Full deck, this combine: 10,393,466 steps per search (3,019 variables, 1,441 rows), guard 5e8: **48 times**. TIDY's
  attribution (face-sets.md 7e, jobs `20261218-112236-w611-tidy-effort3`, `20261218-115231-w611-tidy-decks`, c3-standard-8):
  at W6-9 2,563 variables, 649 rows, 3,901,223 steps in 0.93 s; now 5.74 s per search (1.8 million steps a second, so the guard
  would run about 275 s, not the two to three minutes of the rustdoc). Both searches of the one giant component end on the
  node budget (`max_nodes` 400,000), so the step count is the work of spending that budget. The W6-10 rows and floors are not
  the growth (removing them leaves 10,393,466); the growth is the component made bigger by the volumes that W6-10 made
  sweepable (with the W6-9 passes only, 2,311 volumes are refused again and the plan has 213,613 interval rows, 240,163 now).
- Mini fixture: 9,529,479 steps per search (93 variables, 41 rows): 52 times.
- The claim "100 to 130 times the largest search" no longer holds: question 5.

## 12. Open items

1. **LAYERS left out**: level layers per piece are not reachable; the END TEST failed by 10 findings before the move and 42
   after it on its branch (question 1).
2. **SHIFT reviewer findings not fixed in its document** (should-fix of round 3): (a) "meets the letter of the validator rule
   and not its stated purpose" overstates the case against Option 2c: once split, each cell is a polyhedron with planar
   faces, which is the purpose section 4 states; what is really against 2c is that the diagonal is not canonical (the other
   diagonal gives the opposite volume change of the same size; the fan-about-mean volume lies halfway), 34,048 cells fold
   into concave polyhedra, a cell differs from its wedge by up to 7.006e-3, and libMesh refuses NFACED. (b) Line 139 (Option
   5c) "I do not recommend it for the reason that it was reached by the result" contradicts section 5, which recommends 5c
   when the purpose is wanted. Read the options of question 2 with these corrections.
3. **The move's `blocked` and `conflicts` are not checked by the op** (PLANAR review): a column that stops at a model-edge
   node, or takes the first of two displacements, leaves a non-planar quad and the op returns `Ok` with a count in an info
   string. 0 on the mini fixture; not measured on the full deck (the harness does not print the info string; the full deck's
   0 new findings shows no effect). `ColumnGraph` is built over the whole mesh (about 1.5 GB transient on the full deck,
   `preserve_volume` 28.1 s to 32.6 s in PLANAR's runs, 31.7 s to 33.9 s in the two combine runs, uncontrolled c3d);
   `as u32` truncation in `ColumnGraph` above 2^32 vertices (nit).
4. **ESTIMATE**: `explain_plan` is public and still fills `estimated_cells` with the no-field estimate, which `mesh.plan`
   then overwrites; the full deck computes one wasted no-field estimate per plan, and any other caller gets the no-field
   figure (8,396,026 on the 17x17, higher than before). Pass the field through, or stop computing it there.
5. **MARKS review** (not blocking, for the step that wires the switch): the hard-count refusal is O(totals x rows) (index the
   `Fixed` rows by edge); a user hard count that a largest-remainder split could honour is refused with a misleading
   message (`Count(3)` on a 10-long edge cut at 5); `close_levels` accepts a piece whose columns span different height
   ranges and fails later as a solver conflict; regression tests for a cycle of shared edges, two disagreeing columns at
   the planner level and `GenCtx::edge_marks`; map indexing in `levels.rs` that could use `get()` with a `LevelError`; the
   scheme swap also replaces an `Imposed` curve scheme silently. LDESIGN review: the 12.6 conformance case must say B has a
   fifth column in the middle of its far face and no default sizing; `asked_by` must be defined as the origin carried by
   the closure; the old swapped labels in `layers/logs/*-summary.txt`; the "to be tuned" sentence in 10.3.
6. **SMALL left out**: conformance seeds 424242, 31337, 777777 fail on `model.webcut_plane` (`delta`), as at W6-10; the
   overlay compare still clones through `data().next_serial`. Blocked on `Overlay::next_serial(&self) -> [u64; 3]` in
   `sm-topo-api` (orchestrator's addition).
7. **TIDY review**: `near_excess` parses delta and limit back out of the English message of `discover.rs` (a format change
   would silently return INFINITY); `refusal_code` treats a `mesh.` prefix as "not a proof", and the IIA's other non-proof
   errors carry no code; the real IIA names every row of an interacting component, so all its floors are dropped in
   practice.
8. **CURVE**: the refusal names only the first asker (`s.asked_by.first()`).
9. **Flaky warm-server test**: `sm-cli warm::cancelling_a_waiting_call_leaves_the_server_and_the_project_consistent` failed
   once under the gate's load (section 7) and passed 5 of 5 alone and in the second gate. It polls `warm status` 400 times for
   `, 1 waiting` while a long `mesh.run` holds the server; if the long run ends first, it fails. Not in a crate of this wave.

## 13. Questions for the user

1. **Level layers (LAYERS, blocked).** The levelled mesh had 37,811 / 50,409 `geom.planar` findings against 37,801 / 50,367
   off (its base, old move): a never-worse END TEST failed by 10 and 42. Options: (a) a task that makes the planarity of a
   lateral quad independent of its height (the shift or the move), then LAYERS again; (b) a ruling that argues, on its
   merits, a different validity criterion for a levelled mesh (none is argued today); (c) leave level layers as API only
   (MARKS, CURVE) until the shift is decided (question 2), since the remaining findings are the shift's.
2. **The planarity of the gradual shift** (SHIFT, `shift-planarity.md` sections 3 to 6; read with open item 2). The 37,801 /
   910,824 findings left are all the shift's. Options: **1** spread the shift over all layers (cannot reach 1e-6: about 13,000
   layers; findings double to 77,223); **2c** split each slanted quad into two triangles (the 37,013 cells become polyhedra;
   0 findings, conformal, CAD exact to 4e-15; the diagonal is chosen by index, cell volumes change by up to 7.006e-3, 34,048
   cells fold; libMesh refuses polyhedra in Exodus, so a rejoin at export is needed for wedges); **3** move the cap nodes so
   both caps agree (17,813 findings in neighbours, nodes 3.4e-4 off their curves: not viable); **4** heal the CAD (the ring
   is not sweepable, 33 times the cells in the band); **5c** keep the quad as a bilinear patch and judge it by a flatness or
   twist-angle criterion (a criterion change that must be argued on its merits, never to pass). SHIFT's questions:
   (Q1) what is the planarity for, a contract of the mesh type or a safeguard for consumers; (Q2) do you need wedges at the
   output (libMesh, OpenMC unstructured, MOOSE); (Q3) is a split worth having and where (mesh or export); (Q4) is a cell
   volume off by up to 0.7% with the owner's volume exact acceptable; (Q5) Option 4 as a project.
3. **ESTIMATE's ownership spill** (commit `382b5b3e`, `crates/sm-mesher/src/plan_query.rs`, plus `check_budget` in
   `driver.rs`, the DESIGN.md section and the harness under `docs/design/w6/w611-estimate/`): `mesh.plan` prints the sized
   estimate only through it. Without it `mesh.plan` prints the no-field estimate (2,246,355 on the mini, 2.23x; 8,396,026 on
   the 17x17, 2.38x) while `mesh.run` refuses on the sized one. Accept it as merged (this combine kept it), or ask for an
   `explain_plan` that takes the field, or the field held in the `Plan`.
4. **The red gate's doc comment**, edited by PLANAR (comment only). Keep it (it is accurate: the move adds none, 37,801
   left), or restore the W6-10 text.
5. **The effort guard margin** (F20 item 7): 48 times on the full deck, 52 on the mini, against the "100 to 130" of the
   rustdoc; the growth is the bigger component (section 11). Options: keep 5e8 and restate the rustdoc with the measured
   margin; raise the guard (a search at 5e8 would take about 275 s); or bound the component.
6. **A public constructor on `EdgeSlabs`** (CURVE's request): tests build it through serde today.

## 14. GitHub

Recorded in the pull request body; this report is not re-committed for it.
