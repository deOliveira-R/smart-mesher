# W6-16 report: the flight-line rule at the boundary, compiled and timed; near-edge losses on tets; lattice rays; the old-client check

Ruling F29. Nothing here changes the tracker, a contract, a tolerance or a gate. **The tracker is not fixed**, and the
CI job `tracker-grazing` stays red by the user's decision (F27).

**Four of the six tasks did not pass their review: BOUND, RUST, EDGE and LATT.** In each case the last review asked for
corrections, the worker made them, and the allowed rounds were used up, so **no reviewer has checked the last version**.
They are merged because they change documents and harnesses only (no file under `crates/`). Their numbers are
measurements that earlier rounds largely reproduced; read them as not finally reviewed.

## 0. What was merged

Base: `origin/main` `88f466e1`, then `a6d8f322` (ruling F29).

| Tip | Task | Commit | Review | Merge |
|---|---|---|---|---|
| BOUND | the rule at the boundary of the mesh (F29 item 1a) | `8c7c3b98` | **not passed** | `f7d4d8da` |
| RUST | the compiled prototype, run and timed (1b, 1c) | `da6299dd` | **not passed** | `b2643bf5` |
| EDGE | the near-edge losses on tet meshes (item 2) | `7897eb3e` | **not passed** | `ddfeb83a` |
| LATT | structured rays on the mini BEAVRS mesh (1e) | `f7a7305d` | **not passed** | `a323b423` |
| ABI | the old-client check, design (1d) | `26a8f667` | passed | `218adb1e` |
| SMALL | the leftovers of W6-15 (F28 item 4) | `e17fba39` | passed | `9218a48f` |

**Conflicts: none.** Left out: none.

What each last review asked for, and what the worker then did (not checked by a reviewer):

| Task | Asked for by the last review | Answer in the merged tip |
|---|---|---|
| BOUND | The text and the harness disagreed on which face a ray of length 0 reports; the cause and cure given for the repeated mirror steps were incomplete | Harness now does what the text says, `reflect` rerun; failing lines 57,377 become 57,399. Section 8.2 rewritten |
| RUST | Kinds shown as failure-free fail when more lines are run | Zeros now called zeros of a sample; new section 1.2 with a larger run (5 of 43 such kinds fail) |
| EDGE | Ordinary rays are lost on meshes with small coordinates; starts beside a face are lost at large coordinates; two traces not printed by the command | All three added (sections 5b, 5f, 3), one new job |
| LATT | Two sentences wider than the data (the plane z = 40.52, the upper height band); tilted lines in vertical planes were in no table | Text corrected, section 4.13 added from the review's job. No harness change |

## 1. Per task: what was found

### BOUND (`w616-bound.md`; not passed)

- A rule was written for a start on a boundary face, an entry from outside and the restart after a reflection. It adds
  no state. With it the audit lines go from 1,340 and 1,295 lost to **0 of 1,728**, the model of the red gate's cases
  from 12 of 32 failing to **0 of 32**, and the existing full run stays at 0 of 420,196.
- **The three sets F29 item 1a names (audit lines, the model of the gate's cases, the full run) show 0 failures; the wider set of boundary kinds this wave added shows the rule is not good enough (corrected by F30).** On 619,814 new boundary lines **57,399 fail** (today's rule: 180,426, of which
  120,944 lost). None ends in an error: the rule loses track length without saying so. 58 mirrored rays are dropped.
- What fails: rays that touch or cross the hull exactly at a vertex, apex or edge point end there (23,495 lines, 8,819
  of them short, by up to 2.30 in a mesh 2 wide); rays that run in a face end or enter in the middle of it (32,596);
  mirrored rays on warped faces (94 repeat, 58 dropped); rays that leave the mesh at their start (303, which are
  failures only under one of two conventions).
- Two further rule changes were forced by the measurement: a line lying in a planar face, and a check that a held line
  is usable in the cell the state names.
- Jobs: `20261222-213449-w616-BOUNDface2-abcd`, `20261222-220540-w616-BOUNDface3-ef`,
  `20261222-090626-w616-BOUNDfix-main`, `20261222-090635-w616-BOUNDfix-control`.

### RUST (`w616-flight-rs.md`; not passed)

- The compiled rule equals the Python model on 78,379 lines and 321,521 steps, bit for bit
  (`20261223-005956-w616-rust-s1`). So it also has the model's failures.
- On the slanted block the cases of `graze_accept.rs` give 0 failures (today 9 and 11), judged by a copy of its lines
  and bounds; the test itself is unchanged and red. No allocation in 41,645 steps (`20261223-011028-w616-rust-s2`).
- On the mini BEAVRS mesh no line is lost where today's tracker loses 24,502 and 5,670 (`20261223-010006-w616-rust-s3mini`)
  and 40,553 and 2,067 (`20261223-020209-w616-rust-s3g`). Not clean: 111 chord sums over the bound, more zero-length
  steps, and 1,336 clear differences from the reference that nobody has explained.
- **New: the rule does not walk the ray it is given.** It walks the line through `o` and the rounded point `fl(o + d)`.
  Against the true ray, 11,586 of 78,123 lines fail instead of 2,052 (`20261223-090217-w616-RUST-truth`), and a start
  3e6 away gives chords wrong by 2.5e-3 (`20261223-090226-w616-RUST-far2`). EDGE found the same independently.
- Time: section 2.

### EDGE (`w616-edge.md`; not passed)

Section 3. Job `20261222-140354-w616-edge-rev6`.

### LATT (`w616-lattice.md`; not passed)

Section 4. Jobs `20261222-120923-w616-latt-fix4`, `20261222-095116-w616-latt-fix3`, and the review's
`20261222-124458-w616-latt-rev6`.

### ABI (`w616-abi.md`; passed)

Section 5. The reviewer's three notes were put into the document by this combine (sections 4.5, 4.6, 5 and 6).

### SMALL (passed)

- `smesh run` now says on stderr when a failed run put the validity setting back, or when it could not.
- A script header with an unknown validity (`"bogus"`, `"Sound"`) gives a note; the setting is left alone, as before.
  New public `sm_engine::script::{HeaderValidity, header_validity}`; `script_validity` behaves as before.
- One doc comment in `graze_accept.rs` (where the test lives); no case, bound or assertion. Corrections in
  `w614-smalls.md`, `w615-beavrs-graze.md` and `w615-cut.md`.
- The combine added one clause to `crates/sm-cli/DESIGN.md` on the reviewer's note: a value without quotes counts as no
  line, without a note.
- Jobs `20261222-014701-w616-SMALL-crates`, `20261222-014709-w616-SMALL-down`: all steps rc=0.

## 2. The flight-line rule side by side

How to read the table:

- `flight2x` is the rule. It walks the line through `o` and `fl(o + d)` ("own line"); the ray it is given is `(o, d)` ("true
  ray"). "Lost" is an error return. A ray that ends too early without an error counts as failing, not as lost.
- Constructed meshes: **failing / judged**. The model columns are `w616-bound.md` section 4 (100 lines per case, warped
  meshes, own line). The compiled columns are lines the compiled rule replays bit for bit (8 per case; flat
  meshes with the rule forced on are included), summed here from `w616-flight-rs/results/w616-truth.txt`. Today's tracker on
  these lines is its Python model.
- **A zero is a zero of that sample.** With more lines, 5 of the 43 kinds that show 0 on the own line do fail (a run of the
  Python model, `20261223-100844-w616-rust-s1z`, not replayed by the compiled rule).
- Other meshes: the compiled rule in the test tree beside the real tracker. "Pairs" are lines or traces with two zero-length
  steps in a row; **the judges of those sets count them as failures**, the judge of the constructed meshes mostly does not.

| Mesh, lines | Today, same lines as the model | Rule, model | Today, same lines as compiled (constructed: true ray) | Rule compiled, own line | Rule compiled, true ray | What remains with the rule |
|---|---|---|---|---|---|---|
| Constructed: 11 kinds of the W6-15 full run | see `w616-bound.md` 4b | 0 / 420,196 | 23,158 / 49,193 | 0 / 49,192 | 6,882 / 49,192 | only the true-ray failures |
| Constructed: audit lines | 3,590 / 6,894 | 0 / 6,894 | 4,652 / 8,622 | 83 / 8,622 (all flat, forced) | 1,428 / 8,622 |  |
| Constructed: gate cases | 74 / 96 | 0 / 96 | 86 / 120 | 10 / 120 (all flat, forced) | 10 / 120 |  |
| Constructed: start on the boundary, inward | 15,084 / 57,600 | 13 / 57,600 | 429 / 1,920 | 0 / 1,920 | 1 / 1,920 | silent losses at hull points |
| Constructed: start on the boundary, outward | 14,228 / 57,600 | 14 / 57,600 | 387 / 1,920 | 0 / 1,920 | 0 / 1,920 |  |
| Constructed: start on the boundary, tangent | 30,622 / 57,599 | 18,963 / 57,599 | 888 / 1,920 | 685 / 1,920 | 730 / 1,920 | mid-face ends and entries |
| Constructed: start on the boundary, tangent + tilt | 17,542 / 57,512 | 310 / 57,512 | 480 / 1,917 | 10 / 1,917 | 21 / 1,917 |  |
| Constructed: entry from outside | 12,498 / 115,197 | 550 / 115,197 | 402 / 3,840 | 18 / 3,840 | 272 / 3,840 |  |
| Constructed: reflection | 17,028 / 57,600 | 153 / 57,600 | 480 / 1,920 | 7 / 1,920 | 34 / 1,920 | 94 repeat, 58 dropped (model) |
| Constructed: line in a planar face | 11,009 / 24,000 | **14,278** / 24,000 | 379 / 832 | **504** / 832 | **504** / 832 | fails more than today |
| Constructed: hull contact, exact: inside | 4,161 / 9,818 | 3,667 / 9,818 | 116 / 259 | 109 / 259 | 109 / 259 | ray ends at the point |
| Constructed: hull contact, exact: enter | 4,214 / 7,111 | 3,238 / 7,111 | 101 / 193 | 86 / 193 | 86 / 193 |  |
| Constructed: hull contact, exact: graze | 16,195 / 33,138 | 16,144 / 33,138 | 539 / 1,074 | 539 / 1,074 | 539 / 1,074 |  |
| Constructed: hull contact, exact: cross | 1,329 / 43,123 | 69 / 43,123 | 44 / 1,437 | 1 / 1,437 | 1 / 1,437 |  |
| Constructed: hull contact, near miss: inside, enter, graze | 15,855 / 49,511 | 0 / 49,511 | 594 / 1,518 | 0 / 1,490 | 501 / 1,518 |  |
| Constructed: hull contact, near miss: cross | 16,997 / 43,015 | 0 / 43,015 | 133 / 1,439 | 0 / 1,436 | **468** / 1,439 | fails more than today on the true ray |
| **Constructed, all** (model: boundary kinds; compiled: whole dump) | 180,426 / 619,814 | **57,399** / 619,814 | 32,868 / 78,124 | **2,052** / 78,092 | **11,586** / 78,123 |  |
| of the row above: lost (error return) | 120,944 | 0 | 22,255 | 0 | 0 |  |
| Slanted block: `graze_accept` cases, delta 0.02 / 0.2 (24 each) | - | not run | 9 / 11 failed | 0 / 0 failed | - |  |
| Slanted block: `graze.rs` probe, 0.02 / 0.2 (1,728 each) | - | not run | 598 / 658 lost | 0 / 0 lost | - |  |
| Slanted block: `rv_graze` (2,160) | - | not run | 327 bad | 6 bad | - | the 6 are pairs |
| Mini BEAVRS: grazing set (459,600) | - | not run | 24,502 lost; 5 sums off; 18,957 pairs | 0 lost; 0 sums off; **56,082 pairs** | - | 1,336 clear differences from the reference; no sequence verdict on 88,122 lines; a boundary position off by 2.40, unexplained |
| Mini BEAVRS: g family (411,968) | - | not run | 5,670 lost; 15 sums off; 8,809 pairs | 0 lost; 0 sums off; **28,457 pairs** | - | a boundary position off by 1.32, unexplained |
| Mini BEAVRS: W6-15 traces on warped faces (1,377,600) | - | not run | 40,553 lost; 37 sums off; 6,225 pairs; 11,886 wrong cells | 0 lost; **111 sums off**; **125,717 pairs**; 0 wrong cells | - | one sum explained (own line against true ray), 110 not classified |
| Mini BEAVRS: the same, planar control (1,377,600) | - | not run | 2,067 lost; 104 sums off; 65,278 pairs; 21,782 wrong cells | 0 lost; 0 sums off; **153,094 pairs**; 1 wrong cell | - | the wrong cell is a chord riding a face |
| Mini BEAVRS: ordinary rays (2,000,000) | - | not run | 0 | 0 | - |  |
| Tet control (Kuhn, rule forced on): g family, jitter 0 / 0.1 (46,320 each) | - | not run | 484 / 512 lost; 838 / 120 sums off; 23,958 / 24,355 pairs | 0 / 0 lost; 0 / 0 sums off; **35,460 / 33,203 pairs** | - | a boundary position off by 0.463, unexplained |
| Tet control: `rv` edge lines (42,000 each) | - | not run | 236 / 396 lost; 664 / 83 sums off; 13,739 / 17,564 pairs | **45 / 107 lost**; 0 / 0 sums off; 24,838 / 23,768 pairs | - | the rule's candidate cells are not the set `locate` accepts from |
| State it needs | - | 64 bytes in `TrackState` and `SmrtState`: `flight_valid`, `flight_o`, `flight_dir`, `flight_t`, `entered_tri` | - | the same | - | the boundary rule adds none; `SmrtState` grows, so the C interface breaks; walking the true ray `(o, d)` needs no other field (F30) |
| Time per ray, mini BEAVRS, rays from random points | - | - | 1 | **3.32** (3.46 in `20261223-042313-w616-RUSTrev-time`) | - | see below |
| Time per ray, rays through a warped face | - | - | 1 | **2.25** | - | |
| Time per ray, rays that stay in flat cells | - | - | 1 | **3.55** (3.75 in `20261223-042313-w616-RUSTrev-time`, 3.97 in `20261223-024934-w616-rust-s5`) | - | the number F29 item 3 asks for |
| Error of a start at distance `L` from the mesh | - | - | up to 9.1e-10 at 3e6 | 4.4e-10 at 3e6 | **2.5e-3** at 3e6 (about `eps L^2`) | a design choice of the line, open |

The slanted-block, mini BEAVRS and tet-control results are in the "own line" column because that is the line the rule walks; the references of the
W6-15 traces are on the true ray, and which line the other sets' references are on was not re-examined.

**The rule was not run** on the mini BEAVRS mesh with the line kinds that fail on the constructed meshes, nor with the lattice
rays of section 4.

**The time** is from job `20261223-065540-w616-rust-s5b`: c3-standard-8, one thread, medians of 7 interleaved rounds.

- It says that this prototype is about 2 to 4 times slower per ray on ordinary rays, and that the exact arithmetic of the
  crossing parameters is not the reason (needed about 4 to 5 times per 1,000 steps, never on flat cells).
- It cannot say what the rule costs inside `sm-rt`. The prototype has no precomputed face data and no fast path for flat
  cells, so its cost is overstated; it lacks regions, actions and the API, so its cost is understated.
- RUST's range of 1.3 to 3.5 (ordinary rays) and 1.5 to 4 (flat cells) is judgment, not measurement. The ratio moves
  between jobs by more than the spread inside one.

## 3. Near-edge losses on flat tetrahedral meshes

**There are two causes, and neither is the warp defect on its own.**

1. **The start.** `locate` may put a ray that starts within `tol.linear` (1e-6) of a face, edge or vertex into a cell the
   ray never crosses. All failures of the W6-15 control are of this kind (484 and 512 lost, 838 and 120 sums off).
   Keeping the original line cures none of them.
2. **The skipped exit.** `exit_convex` ignores a true exit face when the ray leaves it at a direction cosine of at most
   1e-9 and is within `tol` of it. The ray runs on in the wrong cell. Here the rebuilt point takes part. On the unit
   grid it gives wrong cells and few wrong sums; with coordinates times 1e4 up to 2,376 of 3,000 aimed lines are lost.

**Ordinary rays are affected when cells are small against `tol`**, which is absolute: 2,000,000 random rays lose 0 at a
grid spacing of 2,500 `tol` or more, 11 at about 300 `tol`, 813 at 25 `tol`. With metres as the unit, that starts at
cells near a millimetre. The default recovery hides most losses, not the wrong sums. Wrong cells with a right total are
more frequent and give no sign.

**Would the flight-line rule cure them?**

| | Start | Skipped exit |
|---|---|---|
| As ruled (F29 item 3) | No: it does not run on a flat mesh | No, same reason |
| Forced on in every cell | Partly. EDGE used the W6-15 rule, without BOUND's boundary case: 88 of 692 failing near starts stay lost, and about 4 in 10 hull starts that are right today are lost. RUST ran the rule **with** the boundary case: 0 lost on the control's named set, 45 and 107 on the `rv` edge lines | Yes in its decisions. But with coordinates times 1e4, 1,198 of 3,000 ordinary rays that are right today get a chord sum off by more than 1e-9, because of the line it walks |

Two small changes to today's code were tried in a replica, not proposed: a start rule (earliest entry among the
candidate cells) and skipping only the entry face. Together they leave no failing line on any dumped set except 7 lines of
the control that are right today and would be lost. The start rule alone breaks right lines at large coordinates (155
and 227 of 16,000 at 1e4). Seven red tests are in `w616-edge/accept.rs`; they are not in the crate.

## 4. Structured rays on the mini BEAVRS mesh today

The tracker is unchanged. The same mesh with its columns made exactly vertical loses 0 in every set.

| Rays | Lost |
|---|---|
| Axis-parallel grids (1,445,364) | 686 (0.047%); at pitch P/2 exactly on the lattice, vertical, 16 of 50 |
| Characteristic tracks at 16 random heights (2,989,056) | 445 (0.015%) |
| Characteristic tracks lying in the plane z = 40.52, from a box face | **46,544 of 46,704 (99.7%)**; from random points inside the plane 47%; other warped planes 0 to 0.74% |
| Plot rows in the plane x = 0 through the pin centres | **56%** for z 40 to 99, **66%** for z 364 to 403; 0 between |
| Tilted lines in the vertical lattice planes (87,120) | 3,221 (3.7%); 55% in the plane x = 0 in the two bands |
| Vertical lines at mesh features (2,065,932) | 4,999 (0.24%) |
| Starts at vertices, face centres, edge midpoints of the 11 heavily warped planes | 3.3% to 28%, by plane |
| Lines along cap edges of those planes | 19% to 99.8%, by plane |
| Lines tangent to a warped face at its centre (37,964) | 4,651 (12%) |

- **Some rays that are not lost book length in a cell they are not in**, with a correct total and no error: up to 388 cm
  of a 460 cm chord. Only a check of each step against its cell finds them. None was found on characteristic tracks.
- A step can be far too long (up to 9.4e17 cm) and is returned as a normal step; `Lost` comes one step later.
- Whether these losses have the cause of the red gate was not traced. **It is not known that the flight-line rule cures them.**
- From the review, not in the document: the levels between the planes lose too (column edges 13,079 of 60,532, face
  diagonals 4,907 of 30,266, vertical lines through vertices 2,384 of 30,266; job `20261222-105048-w616-latt-rev4`).
  Safe in its run, 0 lost: vertical lines on pin radii (6,912), vertical pixel-centred rasters (83,610), rows tangent to
  the pin cylinders (87,120), isotropic or vertical starts at random points of the warped planes (60,000)
  (job `20261222-124458-w616-latt-rev6`).

## 5. The old-client check (design)

- **Recommended: change the symbol, not the source.** The 18 C functions that take a struct the caller allocates, plus
  `smrt_open` and `smrt_ctx_new`, are exported as `<name>_abi2`. `smrt.h` and `smrt.f90` map the old name onto it, so C,
  C++ and Fortran sources only recompile.
- The 20 old symbols stay as stubs that read no argument, print what to do, and end the process.
- A size argument, a size field or a handshake cannot refuse the programs that exist today: a 10200 program passes none
  of them. Nothing is added per call.
- Not protected: hand-written bindings that declare an old struct, objects of one program built against different
  headers, struct bytes stored in files.
- Checked by the reviewer with a mock library on macOS: all 20 old symbols end with the message and `SIGABRT`. Not built
  in the crate; x86-64 and Windows not run.

## 6. Assertions that changed

**No existing assertion was edited, removed or weakened, and no test was newly ignored.** Added, all by SMALL:

| Test | Old form | New form |
|---|---|---|
| `sm-cli script_export::a_failed_run_leaves_the_validity_of_the_project` | setting only | also: stderr contains `note: the run failed; validity put back to flat` / `sound` |
| `sm-cli script_export::a_project_created_by_run_starts_with_the_validity_of_the_header` | setting only | also: the same note |
| `sm-cli script_export::a_restore_that_fails_is_reported` | - | new |
| `sm-cli script_export::an_unknown_validity_in_the_header_is_noted` | - | new |
| `sm-engine validity::an_unknown_value_in_the_header_is_told_apart_from_no_line` | - | new |

In the harnesses (not tests of the crates) two judges changed and are named in the documents: BOUND's judge now also
fails an end or entry in the middle of a face and a mirrored ray with no face (both stricter), and it judges a jump of
length 0 against the original line, which removes 15 flags (a question below). EDGE changed its definition of a
"far cell" and its class tests after first results; both counts are printed.

## 7. Pin table

**No pin moved.** Nothing was blessed.

| Pin | State | Moved | Cause |
|---|---|---|---|
| `tools/platform/expected.txt` (macOS rows) | `unchanged` (Linux rows NOT CHECKED locally, `--no-linux`; the GitHub gate checks x86-64) | 0 | none |
| `docs/design/w6/census-base.txt` | `0 changed row(s)`; compare: **0 differing of 300 keys** | 0 | none |
| goldens | every golden test passes | 0 | none: no golden holds the new notes of `run` |
| `rtbench` (`expected_sha256.txt`), `flat` (`flat_golden.rs`), `viewdist` | `unchanged` | 0 | none: no tracker code changed |
| `tools/intake/manifest.json` | no verdict flips (the gate's intake step, rc=0) | 0 | none |

Local, macOS arm64, at the last merge `9218a48f` plus the document edits of this combine, with `CARGO_PROFILE_DEV_DEBUG=line-tables-only
CARGO_PROFILE_TEST_DEBUG=line-tables-only CARGO_INCREMENTAL=0`: `tools/bless.sh --check --no-linux all` rc=0,
`tools/census/census.sh --compare docs/design/w6/census-base.txt` rc=0.

## 8. Checks

- `cargo fmt --all -- --check` rc=0. `tools/ci/onethread.sh --check` rc=0: 51 packages, 251 filters, 839 of 5,274 runnable
  tests (the totals comment of `onethread.txt` restated from 837 of 5,271). No row was needed for the new tests.
- Cloud gate: job `20261223-113244-w616-combine-gate4` (c3d-standard-4, tree `53aafcde`), exit 0: ci rc=0 (2,982 s), py rc=0 (111 s), intake rc=0 (326 s). It ran on the
  4-core machine with a cap of 200 minutes instead of c3d-standard-8 with 120, because that one had no room; the first submission
  (`20261223-111212-w616-combine-gate`) was cancelled in the queue. The commits after that tree change documents and one
  comment line of `onethread.txt`.
- **The exit-cap job was not run and is not needed.** `git diff --stat origin/main -- crates` touches only `sm-cli`,
  `sm-engine` and one `///` line in `crates/sm-rt/tests/it/graze_accept.rs`: no mesher and no tracker code.
- `tracker-grazing` is red on GitHub by decision (F27).

## 9. What the user must decide

No recommendation is made here on whether to build the tracker change now.

1. **Does the flight-line rule go on, and with what next step?** For: it loses no line on the grazing sets on warped faces,
   where today's tracker loses tens of thousands on the mini BEAVRS mesh, and it needs 64 bytes of state. Against: it does not
   meet F29 item 1a (57,399 of 619,814 boundary lines fail, silently); on lines that lie in a face it fails more than
   today; and RUST and BOUND did not pass review.
2. **Which line should the rule walk?** Today's prototype walks `(o, fl(o + d))`. Judged against the
   true ray the failures rise from 2,052 to 11,586, and it hits ordinary rays at large coordinates. Keeping `(o, d)` was tried by the final reviewer in the Python model only (28,693 lines, not compiled; `w616-final/`): 843 lines fail against 4,440, and no state field changes (F30). It was first thought to change the state
   fields, so it comes before any contract request.
3. **Is the timing acceptable for F29 item 3** (every cell of a mixed mesh runs the rule)? Measured 3.55 to 3.97 times
   for flat cells with a prototype that has no fast path. The production cost is not known.
4. **How should the rule treat these cases?** (a) A hull point held exactly: act only on the net of all events there, or go on in
   the outside. (b) A line running in a face: may the state change in the middle of it? At a mirror 721 of 1,986 sampled rays get
   stuck and 1,066 are dropped. (c) A ray that leaves the mesh at its start: does it end there (303 lines)? (d) A ray of
   length 0 with no face: a boundary step or an error? BOUND's last reviewer advises: (a) use the net; (b) not between a
   cell and the outside; (c) end if the state names a cell, go on if it is outside.
5. **What does `tol` promise?** It is absolute (1e-6). Is a wrong cell within `tol` of a start a defect, and what is the
   smallest cell the tracker promises to serve? On this depends whether the start losses on tets are fixed on their own
   (section 3), before or together with the warp defect.
6. **Is the start defect fixed separately from the flight-line rule?** As ruled, the rule does not run on flat meshes, so it cures
   neither cause there.
7. **What do users get told meanwhile about structured rays?** Plot rows, r-z tallies and tracks in a layer plane lose rays
   today, and some wrong tallies carry no error.
8. **The old-client stub ends the process.** The alternative, an error status, relies on the client checking it. A size
   argument as well makes sense only if hand-written bindings are supported.
9. **The zero-length jump** (BOUND): accept the original line as reference, or count the 15 flags as failures? The
   reviewer advises to accept.

10. **Does a pair of zero-length steps count as a failure?** The rule makes more of them than today's tracker, and the
    judges differ. It must be settled before the acceptance test of a library change is written.

## 10. Not covered

- The failing line kinds of the constructed meshes and the lattice rays of section 4 under the compiled rule on the mini BEAVRS mesh.
- The rule with mirrors, regions, complement, instances or the C interface; faces with more than 4 vertices in the model
  (RUST's reviewer replayed 2,892 lines on 3- to 8-sided prisms: compiled equals model).
- Coordinates beyond about 100 for the compiled rule. RUST's reviewer measured an error of 6.9e-11 to 8.5e-5 at offset 1e4
  against the true ray, and up to 0.995 for near misses of a warped hull; neither is in RUST's document.
- The full BEAVRS deck and the 17x17; other cell shapes and strongly distorted tets for the near-edge losses.
- A rule that cures the skipped exit without losing lines that lie in a face.
- The Linux rows of `expected.txt` locally (`--no-linux`); the GitHub gate checks x86-64.

## 11. Open items

1. BOUND, RUST, EDGE and LATT have no passing review of their last version.
2. Unexplained: 1,336 clear and 4,587 deep sequence differences, 110 chord sums, and position errors of 2.40, 1.32 and
   0.463 (RUST sections 3 and 4); why z = 40.52 is so much worse than other planes (LATT).
3. The rule's candidate cells must be the set `locate` accepts from (RUST section 4); not built.
4. `w615-cut/mini.rs` and `w615-cut/slanted.rs` use `SplitMix64::unit()` as if it were in [0, 1); it is in [-1, 1). The
   "generic" rays and the jitter of W6-15 are therefore not what their names say. Not edited.
5. The tracker implementation, if chosen, should land with the renamed C symbols, so that the interface breaks once.
