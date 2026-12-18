# W6-10 report: BEAVRS sweeps volumes with different caps; the full deck meshes (combine)

Base: `676b3d30` (main `5f6f2ee0` plus ruling F18). Main did not move. Merged tips, in order:

| Tip | Task(s) | Commit |
|---|---|---|
| FULLDECK | SET-DRIVER `91fbbca0`, SET-SWEEP `90cf4a79`, SET-CHAINS `e2f8d45d`, MORPH `832e9db0`, SLITS `6ff1b136`, FULLDECK | `8ca85cb2` |
| LAYERS | design (beavrs-quality.md section 10) and a test comment; **no implementation** | `addb9369` |
| SMALL | small review items (sm-lang, sm-layer-api, sm-mcp, sm-server, two-writers.md) | `42e0cede` |

**All three merges were clean**: no textual conflict. The expected ones did not appear because LAYERS changed no
code (only a comment in `beavrs_sweep.rs` that does not overlap the face-set edits), SMALL's two-writers.md lines are
in different paragraphs of section 3 from SET-SWEEP's, and no task added a `mod` line beside another's.
`cargo check --workspace --exclude sm-py --all-features --tests` is clean after the merges.

**Left out: LAYERS (one set of layer heights per piece).** Its task returned `ok` but it is a design and a blocker,
not an implementation (F18 item 7: a step whose end test does not pass is not done). The PR title says so. Its
`api_change_request` is in section 10 and question 1.

Combine commits on top:
1. `cad1b447`: one-thread rows for the five new 1-vs-N tests; reviewer corrections in `two-writers.md` section 3
   (the random seeds that fail, the untested "cut of S" sentence, the unclear closing sentence); the `GenCtx::set_keys`
   rustdoc names `SchemeError::Input` for a set copy missing from the plan (as the code returns).
2. `2cd5d876`: the quality figures restated on the combined tree (beavrs-quality.md section 11, the comment in
   `beavrs_sweep.rs` that LAYERS had written with the W6-9 figures).
3. This report, and the full-deck generation line in face-sets.md section 7d (doc only).

**For the user before the merge (F4 item 3):** no global pin moves (bless check rc=0, census 0 differing of 300
keys); **no intake verdict flips** (section 8). The BEAVRS intake rows are `expect: import` with `mesh.assert: false`,
so the deck meshing now does not change their verdict.

## 1. Per item: what changed and what was measured

| Item | What changed | Measured (job ids) |
|---|---|---|
| SET-DRIVER (face-sets step 2) | `assemble.rs` key table; the driver generates `Selection::Assembled`; the planner vets set copies, derives the chain-edge curve copies, plans assembled faces, caps, producer rules, refusals as `NoApplicableScheme` on the volume; volumes with a set copy leave instancing | disc + ring assembled onto the disc: elements = sum, area = polygon within 1e-12, 1/2/4/8 threads identical; `20261217-071604-w610-setdriver-crates2` green, downstream `20261217-064853-w610-setdriver-downstream` green |
| SET-SWEEP (step 3) | the sweep emits set copies (nested caps); `mesh.run` declares the stack it may read (two-writers.md 3) | mini fixture refused 71 -> 36; 849,965 wedges in 335 volumes; `nonconformal_faces` empty; `nested_caps` analytic; `20261217-092701-w610-sweeprev2-checks` green |
| SET-CHAINS (step 4) | chains of source edges (joints, `Linear` rows, assembled curves); fine-edge floors (`keep_fine_edges`) dropped when infeasible; `DEFAULT_MAX_STEPS` lowered to 5e8 (F17 item 5) | mini refused 36 -> 18; `20261217-122624-w610-set-chains-fix2` and downstream `20261217-122631-w610-set-chains-down` green |
| MORPH (step 5, F18 item 1) | `CopyFit::Morph { max_shift }`, the near rule kappa = 0.1 of the shortest model edge, morphed curves and faces, `verify_copy` loosened along a morphed path only; `prism.rs` forces a class root to trimesh unless assembled | mini refused 18 -> 0: 371 volumes, 1,008,957 wedges; 37,801 `geom.planar` findings at 1e-6, all in the 18 near volumes; valid at 1e-3; nodes on their own curves within 2.8e-14 |
| SLITS (step 6, F18 item 2) | carried slits: `CopyFit::Morph.carried`, class-wide `SlitPos`, `SlitMap`, `GenCtx::{carried, carried_count, slit_map}`, trimesh numbering from the carried count, `sum_equal` rows per slit position | synthetic strip valid, conformal, exact volume; full-deck classification 48 -> 0 of 12,043 (`20261217-143752-w610-slits-classify`) |
| FULLDECK | the probe harness (`docs/design/w6/w610-beavrs/`), with the `pl.failure` line of the W6-9 harness removed; no code | full deck meshes (`20261217-170004-w610-fulldeck-probe3`); repeated on the combined tree, section 3 |
| LAYERS | beavrs-quality.md section 10 (design: rows of the interval problem, marks on shared edges, close heights, test plan) and a test comment | nothing implemented; nothing measured |
| SMALL | the ids warning only when ids moved, and its own wording when no list is kept; "the user took back ... of your own step"; the deleted-member valid-neighbour test; the webcut intent note; `in` keeps a bound set bound; `ModelLayer::changes` coboundary test, overlay compare by content without per-cell allocation | `20261217-080434-w610-small-fix` green |

## 2. Refused volumes, before and after

| Deck | W6-9 (main `5f6f2ee0`) | after step 3 | after step 4 | after step 5 | after step 6 / combined |
|---|---|---|---|---|---|
| mini fixture (371 volumes), `beavrs_sweep` | 71 | 36 | 18 | 0 | **0** (seam job: 371 of 371 sweepable) |
| full deck (12,043 volumes) | `mesh.auto` stopped at Volume#253 | | | 48 by classification | **0**: every volume meshed (section 3) |

## 3. The full BEAVRS deck on the combined tree

Job `20261217-173816-w610-combine-beavrs`: c3d-highmem-8 (AMD EPYC 9B14, 8 threads on 4 cores, 62 GB), carrying
`cad1b447` (plus two scratch test files of section 5, unused by the deck run), command
`FULLCAP=6000 bash docs/design/w6/w610-beavrs/full.sh`, the settings of `profile-beavrs.md`: thickness k 0.25,
tol 0.00035, h_max 0.65, 10 cm on vertical edges, budget 1e8, strategy `prism`. Exit 0. One run.

- **It meshes.** Plan status `will_run`, estimate 75,462,396 cells (budget 1e8, not exceeded; the estimate is 2.5x the
  generated count). `mesh.run`: **30,639,096 cells, all wedges, 15,620,908 vertices**. All 12,043 volumes are meshed
  (per-material meshed count equals the volume count). The counts equal FULLDECK's probe3 exactly.
- **Wall per stage:** setup + `mesh.auto` + `mesh.plan` 696.8 s; `mesh.run` + info 205.1 s; validate (twice) 144.6 s;
  quality 15.1 s; conformity 0.7 s; `preserve_volume` 31.7 s; validate again 145.3 s; quality again 14.5 s; CAD volumes
  14.2 s; `mesh.info` 13.7 s; **total 1,297.8 s** (21 min 40 s); CPU 1,937 s user + 62 s system. The interval search takes
  10,393,466 steps per search (guard 5e8). c3d, so not comparable with W6-9's c3 timings.
- **Peak memory 31.5 GB** (RSS high-water mark 31,491,540 kB).
- **Conformity:** 0 nonconformal topology faces.
- **Validity:** at the default planarity 1e-6 **not valid**: 910,824 findings, all `geom.planar`; 1,306,402 after
  `preserve_volume`. **At planarity 1e-3 valid, 0 findings**, before and after. The ten owners with most findings
  (3,526 to 3,528 each) include Volume#397; the findings were not classified by owner type on the full deck.
- **Quality (openfoam), reported:** non-orthogonality fails on 10,431,167 faces (max 89.90 deg); cell determinant on
  3,532,368 cells (11.5%); skewness, interpolation weight, face flatness and concavity on none.
- **Volume per material after `preserve_volume`:**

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

Fuel against the analytic value (264 pellets, r = 0.39218 cm, H = 365.76 cm): 46,657.438539 cm3, as in FULLDECK's
review. Before `preserve_volume` the sums are off by 3e-4 to 1.5e-3 (full-deck.md).

## 4. Cell quality, before and after (mini fixture)

`probe.rs` of beavrs-quality.md, base setting, on the combined tree (job `20261217-173828-w610-combine-seams`),
against the W6-9 figures of beavrs-quality.md section 0 (base `f258746a`). Also in beavrs-quality.md section 11.

| tree | volumes swept | cells | non-orth failing faces | of which with a slanted cell | cells with a failing face | determinant fails | slanted cells | failing faces if layers were horizontal |
|---|---|---|---|---|---|---|---|---|
| W6-9 | 300 | 511,624 | 277,343 | 277,343 | 159,665 (31.2%) | 97,171 (19.0%) | 111,356 | 14,784 |
| W6-10 combined | 371 | 1,008,957 | 308,329 | 308,329 | 188,942 (18.7%) | 103,422 (10.3%) | 228,880 | 19,523 |

Every failing face still touches a slanted cell, and the slanted cells now sit in 35 volumes (17 at W6-9; z-spread count). LAYERS is the remedy and is not built, so the quality did not
improve per slanted volume; the share fell only because the added cells are mostly in horizontal layers.

## 5. Seams checked after the merge

Job `20261217-173828-w610-combine-seams` (c3d-standard-8, carrying `cad1b447` plus two uncommitted test files:
`qprobe.rs` = beavrs-quality `probe.rs`, and `w610_seam.rs`, the MORPH reviewer's check extended with a slanted-cell
count; the files are kept in `/private/tmp/claude-501/s/606246766085/scratchpad/w610-combine/probe/`).

(a) **LAYERS with the chains, the shift and the carried slits** on the mini fixture (all 371 volumes, many-to-one
volumes whose columns have different imprint heights included):
- 0 refused (371 of 371 sweepable); wedges only (1,008,957).
- Valid at planarity 1e-3 (0 findings); at 1e-6, 37,801 `geom.planar` (the near volumes, as MORPH measured).
- Conformal: every mesh face on a topology face has exactly the cells of the volumes next to it, 0 failures;
  `nonconformal_faces` empty; the boundary area equals the box within 3.2e-14 relative.
- Nodes on their own faces and curves within 2.8e-14.
- **Slanted cells: not 0.** 153,566 wedges in 35 volumes have bottom or top corners at different heights (228,880 by the
  probe's pairing). At W6-9 the slanted cells were in 17 volumes; **now 35 volumes have staggered layers**, among them
  volumes the face-set steps made sweepable (Volume#236, #947, #989, #1031, #1073, #1115 of the 18 near volumes; the
  per-volume list is in the seam log, `/private/tmp/claude-501/s/606246766085/scratchpad/w610-combine-seams.log`). This part of the seam fails because LAYERS is not implemented: it cannot pass until section 10 of
  beavrs-quality.md is built. No test was written or weakened to hide it.
- Smallest in-plane triangle angle: 13.97 deg in the near volumes, 0.073 deg elsewhere (the thin rings; not
  attributed further).

(b) **The conformance test of the two writers with everything in:** `cargo test -p sm-mesher --test it conformance::`,
20 passed at N threads and 20 passed with `RAYON_NUM_THREADS=1`. With the default seeds only: seeds 424242, 31337 and
777777 fail (open item 3).

## 6. Pin table

| Pin | Result | Moved rows | Cause |
|---|---|---|---|
| `tools/platform/expected.txt` (120 identity rows, macOS) | unchanged (`bless.sh --check --no-linux all` rc=0) | 0 | none |
| `docs/design/w6/census-base.txt` | unchanged (`census.sh --compare`: 0 differing of 300 keys) | 0 | none |
| golden files, `rtbench`, `flat`, `viewdist` | unchanged (same check) | 0 | none |
| `tools/intake/manifest.json` | unchanged; no verdict flips (gate intake step) | 0 | none |
| Linux rows | not checked locally (`--no-linux`); the GitHub gate asserts them on Linux x86_64 | | |
| Pins inside crates (task-moved) | `beavrs_sweep` REFUSED 71 -> 0 and its pre-move validity (`true 0` or only `geom.planar`, plus `early_loose`); 17x17 `5f5845765a12fe83 c756d7e30cfdff37`, freeze goldens, w3b hashes unchanged | | SET-SWEEP, SET-CHAINS, MORPH |

Nothing was blessed. One-thread rows added (`tools/ci/onethread.txt`): sm-mesher
`face_sets_driver::the_assembled_disc_is_bit_identical_for_one_thread_and_many`,
`nested_caps::the_nested_stack_mesh_is_the_same_for_one_thread_and_four`; sm-scheme-api
`set_driver::an_assembled_face_is_bit_identical_for_one_thread_and_many`; sm-scheme-sweep
`near_caps::the_morph_is_the_same_on_one_thread_and_on_four`, `slit_caps::the_mesh_is_the_same_on_one_thread_and_on_four`.
`beavrs_sweep::the_mini_beavrs_sweep_is_deterministic_across_runs_and_threads` already had one. `onethread.sh --check` rc=0.

## 7. Combine gate

| Check | Job / where | Machine | Tree | Result |
|---|---|---|---|---|
| `tools/cloud/run.sh gate` (ci, py, intake) | `20261217-175526-w610-combine-gate` | c3d-standard-8 | `2cd5d876` | **rc=0**: ci rc=0 (1524 s, `onethread.sh` included), py rc=0 (93 s), intake rc=0 (187 s, every verdict as in the manifest); 2076 s, AMD EPYC 9B14 |
| `tools/cloud/run.sh exitcaps` | `20261217-181535-w610-combine-exitcaps` | c3-standard-8 | `2cd5d876` | **rc=0**, 3 rounds under every cap (table below); Xeon Platinum 8481C |
| `tools/bless.sh --check --no-linux all`, census compare | local | macOS arm64 | `cad1b447` | rc=0, nothing moved |
| `cargo fmt --all -- --check`, `tools/ci/onethread.sh --check` | local | macOS arm64 | `2cd5d876` | rc=0, rc=0 |
| GitHub, all jobs (gate on Linux x86_64 with the identity rows, default-features, python, web) | the PR | GitHub runner | tip | recorded in the PR body (this report is not re-committed for it) |

Exit test on the combined tree (17x17 assembly, wedge route), against the caps of F14 item 2:

| Round | Default pool, wall / CPU / peak (cap 85 s, 7 GB) | One thread, wall / CPU / peak (caps 115 s, 115 s, 7 GB) |
|---|---|---|
| 1 | 49.5 s / 89.8 s / 4709 MB | 71.4 s / 71.4 s / 4652 MB |
| 2 | 49.9 s / 90.2 s / 4709 MB | 71.7 s / 71.7 s / 4652 MB |
| 3 | 50.2 s / 90.5 s / 4700 MB | 71.9 s / 71.9 s / 4652 MB |

Every round: estimate 7,619,869, cells 3,531,240, final hashes `5f5845765a12fe83 c756d7e30cfdff37` (unchanged). The W6-9
combine's run (`20261217-000305-w69-combine-exitcaps`) gave 48.2 to 49.0 s and 70.0 to 70.6 s; these are two jobs, not
one interleaved comparison, so the 2% difference is not a measured regression.

## 8. Intake

The gate's intake step (`milestone_w5_intake`) passed: every verdict is as in `tools/intake/manifest.json`. No row
flips. The BEAVRS rows (`beavrs-assembly`, `beavrs-pin`, `beavrs-core-2d`) are judged on import, with the mesh
attempt printed and not asserted (`mesh.assert: false`); `m1_target` stays 11.

## 9. Additions to the frozen crates (for rulings.md)

From `git diff 676b3d30 HEAD` on `crates/*-api`, all under F16 item 2, F18 items 1, 2 and 5:

- `sm-scheme-api`, public:
  - `SetKeys` (`pub use assemble::SetKeys`, with `key`), `GenCtx::set_keys` (step 3).
  - `MeshingProblem::set_copy(id)` (step 2; not named in face-sets.md 1.2).
  - `InstanceStats::excluded_face_sets` (serde-skipped when 0).
  - `CopyFit` (`#[non_exhaustive]`: `Exact`, `Morph { max_shift, carried }`) with `is_exact`, `max_shift`, `morph`,
    `with_carried`, `carried`; `CopyConstraint::fit` and `with_fit`; `CopyMember::max_shift` (skipped when 0).
  - Module `slits`: `SlitPos`, `SlitHold`, `SlitMap` (`new`, `carried_from`, `carried_to`, `changes_ownership`,
    `skip_edges`, `map`, `is_slit_key`), `face_slits`; `CopyClass::slits`; `GenCtx::{carried, carried_count, slit_map}`;
    `copy::edge_map_skipping`.
  - Crate-private: `ClassInput::assembled`, `Facts::face_sets` (instancing), `same_direction` and `orientation_flip` made `pub(crate)`.
- **Not purely additive:** `CopyMember`, `CopyClass` and `InstanceStats` have public fields and no
  `#[non_exhaustive]`, so a new field breaks a struct literal outside the crate (none exists in the workspace).
  `SlitPos` and `SlitHold` are new public types with public fields and no `#[non_exhaustive]`, unlike the other
  contract types.
- **A scheme-name list in the frozen crate:** the planner hard-codes `CARRY_SCHEMES = ["trimesh", "tridelaunay",
  "triadvance"]`. The reviewer proposes a defaulted `Scheme::takes_carried_cuts()` instead (question 3).
- `sm-layer-api`: `ModelLayer::changes` (coboundary test) and the overlay compare by content; no new public type.
- Plans without a set copy or a morph keep their bytes: no identity pin moved.

## 10. Open items

1. **LAYERS is not implemented** (beavrs-quality.md 10.6). `api_change_request`:
   - `sm-scheme-api`: `Requirements::edge_marks(edge, Vec<EdgeMark>)`, `EdgeMark { fraction: f64, below: Vec<EntityId> }`
     (node index = sum of the solved counts of `below`, `#[serde(default)]`), records merged by union, disagreeing
     records refused with both origins; `GenCtx::edge_marks(edge)` resolved.
   - A model-level closure pass over shared vertical edges (planner or sm-mesher), since one piece plans alone.
   - `sm-scheme-curve`: `equal` honours the marks; `bias`, `dualbias`, `stretch`, `curvature` refuse a marked edge.
   - Then sm-scheme-sweep rows (`column_equalities`) and a test (box with four imprints; mini fixture with 0 slanted cells).
   - The merge threshold for close heights (10.3) is untuned.
2. **Planarity at 1e-6.** The full deck and the mini fixture are valid only at 1e-3 (`geom.planar`). On the mini
   fixture all findings are in the near volumes (MORPH); on the full deck they were not classified by owner type.
3. **Random conformance seeds** 424242, 31337, 777777 fail on `model.webcut_plane` (`delta`), also at `91fbbca0` (before SET-SWEEP; not run at main);
   suspected cause the judge comparing `Delta.removed` literally. `model.move` and `model.delete` are unchecked with them.
4. **SET-CHAINS floors:** the retry without floors runs on any solver error, including the effort and node-budget
   codes (then a second full budget, and floors lost silently), and it drops every floor of the region. A tighter
   retry (proven infeasibility naming a floor; drop only the conflicting floors) and a test of the scope are open.
5. **Reviewer items not done here:** `copy_across_slits` indexes `img[&k]` (no-panic rule); `CARRY_SCHEMES` displaced
   `size_count`'s doc line; the emit slit branch with 2+ intervals has no test; closed curves refused when morphed
   (face-sets.md section 5 still states the old rule); `note_near` keeps the first message, not the closest pair;
   `morph_curve` keeps the parameter fraction, not arc length (equal on BEAVRS lines and circles); the cycle through an
   assembled face and a generation-time failure of an assembly have no test; `census.rs:selection_name` and
   `plan_query.rs:how_of` show an assembled face as "Other"/"other" (no `Assembled` arm).
6. **SMALL wording:** "the user took back 1 of your own step (...)" is not grammatical; the overlay compare clones
   both op vectors (`a.data() == b.data()`); the range-member test could assert `moved`.
7. **Full-deck wall time:** about 475 s of the 697 s first stage is the harness's `model.measure` loop, not split.
8. **Plan estimate** 75.5M against 30.6M generated: a deck about 1.3x larger would be refused against the 1e8 budget.

## 11. Questions for the user

1. **LAYERS interface change.** The relayed request "Yes, I agree to the interface changes" reached this combine.
   If it answers LAYERS' request (`Requirements::edge_marks`, `GenCtx::edge_marks`, a closure pass, marks in the
   `equal` curve scheme), LAYERS can be built as the next task; this combine did not build it. Confirm that is what
   it answers.
2. **BEAVRS validity criterion.** Accept valid at planarity 1e-3 as the BEAVRS criterion (as `beavrs_sweep` already
   asserts), with the 1e-6 `geom.planar` findings reported?
3. **`Scheme::takes_carried_cuts()`** (a defaulted trait method, overridden by sm-scheme-tri) instead of the name list
   `CARRY_SCHEMES` in sm-scheme-api: a sharpening under F6 item 2. Agree?
4. **`#[non_exhaustive]`** on `SlitPos`, `SlitHold` (and on `CopyMember`, `CopyClass`), as on the other contract types?
