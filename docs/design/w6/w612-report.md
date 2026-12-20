# W6-12 report: two-writer leftovers, the effort guard restated, W6-11 leftovers (combine); the twist-angle criterion as an unpassed exploration

Base: `a069503b` (main `625426a0` plus ruling F22). Main did not move. Merged tips, in order:

| Tip | Task | Commit |
|---|---|---|
| SMALL | two-writer leftovers (F22 item 4): `Overlay::next_serial`, the judge by kind and count | `9fb8315d` (merge `72ca271b`) |
| LEFT | W6-11 leftovers and the effort guard (F22 items 3 and 5) | `bdd09ae2` (merge `3455bf2c`) |

**Both merges were clean**: no textual conflict (the two tips touch disjoint files).

**Orchestrator, after the combine (F23):** the TWIST document below was merged afterwards as an exploration that did
not pass its review; the paragraph that follows is the combine's own, as written.

**Left out (failed): TWIST** (F22 item 1, the twist-angle criterion, option 5c). It ran out of review rounds (four
rounds). It is **not** reported as done and its tip was not given to the combine, so its document is **not merged**:
`docs/design/w6/twist-criterion.md`, `twist-criterion/twist.rs`, `model.py`, `sep.py`, `run.sh` and the logs live only
on the local branch `w612/TWIST-9` at `4fc437ca` (not pushed; `git ls-remote origin 'refs/heads/w612/*'` is empty).
Section 6 summarises it for the user in one page, from that commit, at face value. The reviewer's last objections
were not handed to the combine and are not guessed here.

Combine commit on top (one): the doc-only corrections of the reviewers (`two-writers.md` section 3 seed counts and
W6-12 job ids, `w612-left.md` branch name), the one-thread totals comment of `tools/ci/onethread.txt` (5194 to 5200
runnable tests, from `onethread.sh --check`; a comment, read by nothing), and this report.

**For the user before the merge (F4 item 3):** no global pin moves (bless check rc=0, census 0 differing of 300 keys); no
intake verdict flips (section 8). The red gate is red exactly as expected (section 2).

## 1. Per item: what changed and what was measured

| Item | What changed | Measured (job ids) |
|---|---|---|
| SMALL 1, the accessor (F22 item 4) | `sm-topo-api`: `Overlay::next_serial(&self) -> [u64; 3]` beside `data()` | in the crates job below |
| SMALL 2, `same_overlay` | `sm-layer-api` `model.rs`: the arm compares `ops()`, `host_revision()` and `next_serial()` (the three fields of `OverlayData`, so the same comparison as `data() == data()` without cloning the op vector); `serial_before`/`serial_after` use the accessor. New unit test `comparing_equal_overlays_allocates_nothing` (thread-scoped counting `GlobalAlloc` under `#[cfg(test)]`, SAFETY comments: CLAUDE.md test exception); the worker checked that it fails with `data().next_serial` put back | `20261219-231756-w612-small-crates` (`crates sm-layer-api sm-topo-api sm-mcp sm-server`): fmt, build, tests at N and 1, both clippys rc=0 |
| SMALL 3, the conformance judge (F22 item 4) | `sm-mesher tests/it/conformance.rs`: `removed` split into input ids (literal, in order) and ids C created and retired (by kind and count); `NAMED_SEEDS = [424242, 31337, 777777]` always run through the judge; the non-vacuity checks moved unchanged onto the primary seed | `20261219-231809-w612-small-conf`: `downstream` (mesher 653 s, cli 353 s, intake) rc=0; the default seed and 424242 and 777777 as primary green at N and 1; 31337 as primary red at N and 1 on `mesh.delete: no perturbation ever landed inside the declared uses` (the documented reach of the lab, not the judge: `two-writers.md` section 3). Narrowing (intent rows dropped from `rewrite_uses`, throwaway commit never kept): `20261219-232632-w612-small-narrow`; the reviewer's own narrowing (`scheme_uses` without the INTENT rows) fails as `overwrote` under every seed: `20261219-235746-w612-small-rev-conf`. The worker's narrowing summary was cut off in what the combine received; its per-seed results are in that job, not restated here |
| SMALL 4, review leftovers | `sm-mcp` `together.rs`: one step taken back reads "the user took back your own step (op)", two or more "the user took back N of your own steps (ops)"; new test `two_steps_of_the_reader_taken_back_say_so_in_the_plural`. `sm-server` `writers.rs` row 25 also asserts `moved`. `two-writers.md` section 3: primary-seed counts | crates job above. Seeds: 3 of 12 primary seeds fail the non-vacuity check (2, 31337, 4242; 4242 found by the reviewer, `...-235746-w612-small-rev-conf`), 9 pass (combine corrected the doc from the task's 2 of 10) |
| LEFT 1, the effort guard (F22 item 3) | `sm-sizing` `DEFAULT_MAX_STEPS` stays 500,000,000; rustdoc restated: 48 times the full deck's largest search (10,393,466 steps; 52 times the mini's 9,529,479), about 275 s at the guard on c3-standard-8. Test renamed and asserts the exact value (section 3) | full deck, `20261219-233344-w612-left-fulldeck`: `iia: search of 3019 variables, 1441 rows: 10393466 steps (guard 500000000)` |
| LEFT 2, `explain_plan` takes the size field | `sm-mesher` `plan_query.rs`: `explain_plan(plan, view, mesh, size: Option<&dyn SizeField>)` (a public signature, no other caller); `will_run` uses `Driver::estimate_cells_sized`. Test `plan_explain::explain_plan_with_the_field_is_the_estimate_of_mesh_plan` | `ref_pin_h2`: `mesh.plan` 9,651, `explain_plan` with the field 9,651, without 21,056 |
| LEFT 3, `preserve_volume` blocked and conflicts | `volfit.rs`: a warning `preserve_volume.columns` (counts and the first five nodes) when `blocked` or `conflicts` > 0, not a refusal; typed error instead of a truncating `as u32` for a graph beyond 32 bits. Test `planar_move::a_blocked_column_is_a_warning_naming_the_count_and_the_first_nodes` (2 blocked nodes on the tangent case, none on the wide stack). `ColumnGraph` restriction: not done (needs a lazy graph; `preserve_volume` is 29.2 s of the deck against 143 s of a validate) | full deck `20261219-233344-w612-left-fulldeck` (c3d-highmem-8): `W610|preserve|blocked|0|conflicts|0`; 30,639,096 cells; volumes to 1e-12 of CAD |
| LEFT 4, `note_near` | `sm-scheme-sweep`: `SweepError::NearBeyondLimit { delta, limit, message }` and `NearAmbiguous(String)` (enum `non_exhaustive`); `note_near` ranks by `delta / limit`, no English parsing; message text byte-identical. Tests `near_tests::the_closest_pair_beyond_the_limit_is_the_one_kept` (now also keeps the first of two equal-ranked errors that read differently) and `near_tests::the_numbers_beside_the_message_are_the_numbers_in_it` | local `cargo test -p sm-scheme-sweep --lib near_tests` 2 of 2; the combine gate (section 7) |
| LEFT 5, typed code on `Infeasible` | **not done, blocked**: needs the producer in `sm-sizing/src/iia.rs`, outside the task (exact need in `w612-left.md` section 5; open item 1) | none |

## 2. The red gate (F19 item 1, F20 item 3, F22 item 1)

Job `20261220-024437-w612-combine-redgate` (c3d-standard-8, `--worktree .`, tree `3455bf2c`):
`cargo test -p sm-mesher --test it -- --ignored --exact beavrs_sweep::the_mini_beavrs_mesh_is_valid_at_the_default_planarity --nocapture`.

```
before the move: false 37801 {geom.planar: 37801}
after the move: false 37801 {geom.planar: 37801}
panicked at crates/sm-mesher/tests/it/beavrs_sweep.rs:171:5:
assertion `left == right` failed: before the move: {geom.planar: 37801}
test result: FAILED. 0 passed; 1 failed
```

Red on its own assertion, `geom.planar` only, **37,801 before and 37,801 after** the move: equal to W6-11. (The job's exit
code is 0 only because the command piped the test through `tee`; the test itself failed.) Nothing in this wave touches
the test, its ignore attribute, the CI job `beavrs-validity`, the validator or a tolerance.

## 3. Assertions that changed in any test (F19 item 1, F20 item 2)

| Test | Old | New | Count or criterion |
|---|---|---|---|
| `sm-sizing dedup::the_default_effort_guard_is_a_hundred_times_the_largest_deck_and_no_more_than_a_billion`, renamed `the_default_effort_guard_is_five_hundred_million_steps` | `const { assert!(DEFAULT_MAX_STEPS >= 100 * 3_901_223) }; const { assert!(DEFAULT_MAX_STEPS < 1_000_000_000) }` | `assert_eq!(DEFAULT_MAX_STEPS, 500_000_000)` (the `IiaSolver::default()` line kept) | criterion (a cap): the one change expected, decided by the user (F22 item 3); the exact value implies both old bounds; the margin 48x is a measured fact in the rustdoc |
| `sm-mesher conformance::every_declared_op_means_the_same_after_a_perturbation_outside_its_uses` (`judge`) | `dx.removed == dpx.removed` literally | input ids literally, ids C created and retired by kind and count; three named seeds added; non-vacuity asserts moved unchanged onto the primary seed | criterion: the change decided by the user (F22 item 4), nothing beyond it |
| `sm-mcp together::tests` (two asserts) | `contains("the user took back 1 of your own step (mesh.size)")` | `contains("the user took back your own step (mesh.size)")` | neither: the text of a message whose wording changed (singular/plural), restated with its cause; plus the new plural test |
| `sm-server writers::row_25_a_literal_range_whose_top_member_is_not_live_conflicts` | `w.and_then(\|w\| w.conflict)...`; `w.and_then(\|w\| w.conflict).is_none()` | also asserts `w.moved.is_some()` in the moved case and `w.moved.is_none() && w.conflict.is_none()` in the lone case | stricter (assertions added) |
| `sm-scheme-sweep near_tests::the_closest_pair_beyond_the_limit_is_the_one_kept` | over message strings | the same assertions over typed `SweepError`s, plus `assert_ne!` that the second equal-ranked error reads differently | same meaning, stronger (the type of `note_near` changed) |

No test was deleted, weakened or newly ignored. The loose bounds of `beavrs_sweep.rs` are untouched.

## 4. Additions to the frozen crates (for rulings.md)

- **`sm-topo-api`** (F22 items 4 and 5, to SMALL): `Overlay::next_serial(&self) -> [u64; 3]`, a read of a `Copy` field.
  Nothing else in that crate.
- **`sm-layer-api`** (SMALL; the task's owned files): the `same_overlay` arm and `serial_before`/`serial_after` use the
  accessor; the "Blocked on ..." comment removed; the counting-allocator unit test. No public item added or changed.
- **`sm-scheme-api`: nothing.** LEFT 4 needed no change there (the numbers ride on `SweepError` in `sm-scheme-sweep`);
  LEFT 5 (`Infeasible.code`) was not added because nothing would set it (open item 1).
- Not frozen, but public signatures: `sm-mesher::explain_plan` gained `size: Option<&dyn SizeField>`; `SweepError`
  gained `NearBeyondLimit` and `NearAmbiguous` (non-exhaustive enum).
- Nothing in `sm-testkit` or another `*-api` crate.

## 5. Pin table

| Pin | Result | Rows moved | Cause |
|---|---|---|---|
| `tools/platform/expected.txt` (macOS rows) | unchanged (`tools/bless.sh --check --no-linux all` rc=0) | 0 | none |
| Linux rows of `expected.txt` | NOT CHECKED locally (`--no-linux`); the GitHub gate asserts x86_64 | n/a | n/a |
| `docs/design/w6/census-base.txt` | unchanged (`census.sh --compare`: 0 differing of 300 keys; `census-merge: 0 changed row(s)`) | 0 | none |
| goldens, `rtbench`, `flat`, `viewdist` | unchanged (same bless check) | 0 | none |
| `tools/intake/manifest.json` | no verdict flips (section 8) | 0 | none |
| pins inside the tasks' crates | none moved; the message text of `together.rs` is not a pin (section 3) | 0 | none |
| 17x17 exit hashes (`5f5845765a12fe83 c756d7e30cfdff37`), estimate 4,112,210 | unchanged (section 7) | 0 | none |

Local, macOS arm64, tree `3455bf2c`: `CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only
CARGO_INCREMENTAL=0`; `cargo build --workspace --exclude sm-py --all-features` rc=0; bless check rc=0; census rc=0;
`cargo fmt --all -- --check` rc=0; `tools/ci/onethread.sh --check` rc=0 (51 packages, 249 filters, 830 of 5,200
runnable tests: the six new tests are neither pinned nor 1-vs-N, so no row was added; the totals comment restated).
Nothing was blessed.

## 6. The twist criterion, in one page for the user (long form: `twist-criterion.md`)

**Added by the orchestrator after the combine (ruling F23):** the document is merged as an exploration, not as a passed
task. Its fourth review asked for three small fixes; the worker made them (`4fc437ca`) and no review round was left. The
final reviewer read that commit in full, opened three sources, recomputed the thresholds and agreed with its conclusion.
**OpenMC:** the document also finds (A.a, A.d, C.3) that OpenMC cannot sample sources from, or track-length tally on,
wedge or hex meshes on either route (MOAB takes tetrahedra only; on the libMesh route `sample_element` is tet-only and
`bins_crossed` is a fatal error). So "OpenMC through libMesh reads the bilinear patch" below holds only for what that
route supports (collision tallies); for transport on our wedges the consumer that matters is our own tracker, which
uses the vertex-mean fan.

This task failed its review (rounds exhausted). What follows is the document's own content, summarised; it is not a
reviewed result.

**The argument in plain words.** A quad side face of a wedge or hex whose four corners are not coplanar is not one
surface: every consumer picks its own (libMesh, MOOSE and OpenMC-through-libMesh the bilinear patch; VTK two triangles;
OpenFOAM a fan about the area-weighted centre; our validator, tracker and volumes the fan about the vertex mean). The
document derives that all of them have the **same area vector**, and that the patch, our fan and OpenFOAM's fan enclose
the **same cell volume** (VTK's two triangles do not: each split differs by half the tetrahedron of the four corners), and that they differ only in **position**, by a quarter of the corner deviation for a near-parallelogram
face (more on a distorted base). The twist angle (angle between the normals at opposite corners, libMesh's WARP and
Verdict's warpage) is scale-free and, unlike the present measure `dev/sqrt(area)`, does not change when only the layer
height changes (for layers taller than wide). Its conclusion: **the twist angle is a quality grade, not a validity rule**.
Validity of such cells is two cell tests that do not imply each other: V1, the fan checks our validator already runs,
and V2, the sign of the Jacobian of the mapped element (what libMesh, MOOSE and Gmsh refuse on), which our validator
does not test today.

**Thresholds and where they come from.** 25.84 degrees (`cos = 0.9`, libMesh's suggested WARP range for quads, extended
by us to side faces); 2.29 and 7.24 degrees (your ratified Transport flatness limits 0.9999 / 0.999, Q14, converted);
90 degrees between all corner normals only as a sufficient pre-check (derived; not a validity rule). The present
`1e-6` is 3.2e-4 to 7.2e-3 degrees depending on aspect, and has no recorded source.

**What our meshes measure** (mini and full deck, before and after `preserve_volume`): worst twist **1.14 degrees**
(thin faces of aspect about 455); zero quads above any sourced tier; the margin to the Transport warn is only a
**factor of two**; **no cell folds** (V2 holds on all 30.6 million cells of the deck), V1 holds (only `geom.planar`
fires); mapped volume equals our fan volume to 4e-13. The even spread (option 1) divides the worst twist by 4.95 (margin
to the Transport warn about 10x) but doubles the `1e-6` count (37,801 to 77,223). Level layers add 274 findings on the
deck, none above 1.14 degrees.

**The case against** (the document's, as strongly as it puts it): it is a loosening by three to five orders; planarity
is the one representation on which every consumer agrees (one surface); planarity is a detector (it caught the W6-10
volume-move bug that a Jacobian-plus-25.84 rule would have passed silently); your own Transport profile asks for nearly
flat faces; the consumers' limits are fold limits, not accuracy bounds; MOOSE can be told (opt-in) to refuse any
non-planar side.

**What adopting it would take:** a V2 Jacobian test in `validate_geometry` (frozen `sm-mesh-api`, about 100 to 200
lines), a decision on what `GeomPlanar` becomes, the red gate and CI job restated by your decision, a written statement
that the fan stays the surface of record, `sm-rt` policy for `mesh.nonplanar_face` and its lost convex fast path
(cost not measured), `sm-quality` profile decisions, and an audit of `sm-poly`, `sm-smooth`, `foam`.

**Questions, with the document's recommendation.**
1. Valid = cell sound (V1 and V2) with flatness and twist as graded reports, for wedge and hex only (polyhedra stay
   flat)? Recommend **yes**, on the principle that a gate follows what consumers refuse; it is a change of kind, yours
   to decide.
2. Which surface is the face? Recommend **keep the vertex-mean fan** (no tracker change).
3. Twist grade? Recommend your Transport limits (2.29 / 7.24) for the transport consumer, 25.84 as the general grade.
4. Keep the planarity count? Recommend **yes, as an info count at `1e-6`**, so operation regressions stay visible.
5. The red gate? Recommend, if yes to 1, replace it in the same decision by V1 and V2 plus the chosen tiers, keeping
   planarity as the info count.
6. The even spread? Recommend yes as a follow-up only if yes to 1 and the Transport grade is kept; no otherwise.
7. Add V2 to the validator regardless of 1? Recommend **yes, as a separate task**.

## 7. Combine gate

| Check | Job / where | Machine | Tree | Result |
|---|---|---|---|---|
| `tools/cloud/run.sh gate` (ci, py, intake) | `20261220-024429-w612-combine-gate` | c3d-standard-8 | `3455bf2c` | **rc=0**: ci rc=0 (2378 s; nextest 5199 of 5199 passed, 76 skipped; `onethread.sh` 829 of 5199), py rc=0 (88 s), intake rc=0 (188 s); 2921 s, AMD EPYC 9B14. The warm-server flake did not occur |
| `tools/cloud/run.sh exitcaps` | `20261220-025925-w612-combine-exitcaps` | c3-standard-8, Xeon Platinum 8481C | `3455bf2c` | **rc=0**, 3 rounds under every cap (table below) |
| red gate | `20261220-024437-w612-combine-redgate` | c3d-standard-8 | `3455bf2c` | red as expected (section 2) |
| bless check, census, fmt, onethread check | local | macOS arm64 | `3455bf2c` | rc=0 each (section 5) |
| GitHub, all jobs | the PR | GitHub runner | tip | recorded in the PR body (this report is not re-committed for it) |

The combine commit after the gate changes only documents and the totals comment of `onethread.txt`: no crate, test or
script.

Exit test (17x17 assembly, wedge route), caps of F14 item 2:

| Round | Default pool, wall / CPU / peak (cap 85 s, 7 GB) | One thread, wall / CPU / peak (caps 115 s, 115 s, 7 GB) |
|---|---|---|
| 1 | 50.6 s / 90.7 s / 4716 MB | 72.7 s / 72.7 s / 4658 MB |
| 2 | 50.6 s / 90.7 s / 4716 MB | 72.6 s / 72.6 s / 4658 MB |
| 3 | 50.9 s / 90.9 s / 4715 MB | 72.8 s / 72.8 s / 4658 MB |

Every round: estimate **4,112,210**, cells 3,531,240, final hashes `5f5845765a12fe83 c756d7e30cfdff37` (all as W6-11).

## 8. Intake

The gate's intake step (`milestone_w5_intake`) passed (188 s, 3 of 3): every verdict is as in `tools/intake/manifest.json`.
**No intake verdict flips.** The manifest is untouched.

## 9. Open items

1. **LEFT 5, typed code on `Infeasible`**: blocked on ownership. Needs, landed together: `Infeasible.code` (serde default,
   skip if none) and `with_code` in `sm-scheme-api/src/error.rs`; `planner.rs:418` reading the code first with the prefix
   parse as fallback; `.with_code(CODE_EFFORT)` and `.with_code(CODE_NODE_BUDGET)` in `sm-sizing/src/iia.rs` (about lines
   2252 and 2355); a test in `sm-scheme-api`. The LEFT reviewer suggests delegating all four parts to one task.
2. **TWIST** not merged (section 6); branch `w612/TWIST-9` at `4fc437ca`, local only. Its `theta_sample` rows of the
   full-deck, layers and option-1 logs were not rerun after the determinism fix.
3. `sm-layer-api/src/model.rs:166`: the rustdoc of `overlay_mut` still names `Overlay::data().next_serial`; it should name
   `Overlay::next_serial()` (SMALL reviewer; a crate file, left for the next task so the gate's tree stays the tip's code).
4. `sm-mesher plan_query.rs` `explain_with`: `mesh.plan` now estimates over the `Volume` targets of `plan.problem.targets`,
   so a volume planned as `Target::Group` drops out of the estimate and the budget check. No production op creates a
   `MeshGroup` today, so nothing changes now (LEFT reviewer).
5. `sm-scheme-sweep scheme.rs:185` still picks the given-faces near refusal by `to_string().contains("near limit")`; matching
   the new variants would finish the move off English (behaviour identical today).
6. `volfit.rs hang_columns`: `conflicts` counts edge visits, so the warning "N column nodes were reached ..." can overstate
   nodes; count unique nodes or say "visits".
7. `w612-left.md` still lists the mini fixture hashes (`f167e544e1d512bf d2143661b23abd92`) as not measured. The LEFT reviewer
   notes they are now measured, but that part of the review was cut off in what the combine received; not restated here.
8. The conformance lab reaches `mesh.delete` in about 1 case in 60 per seed, so 3 of 12 primary seeds fail non-vacuity
   (unchanged check; a limit of the lab).
9. The level-layer step waits for the shift decision (F22 item 2).
