# W6-9 report: independent commands of two writers land, face-set copies, BEAVRS interval solve (combine)

Base: `f258746a` (main `493c1567` plus the BEAVRS planner fix and ruling F16). Main did not move. Merged tips, in order:

| Tip | Task(s) | Commit |
|---|---|---|
| OPS2 | OPS1 `42951497`..`420aaf2f`, OPS2 `d20cc822`..`9386c54a` | `9386c54a` |
| SOLVE-FIX | SOLVE-PROFILE (docs, `ef4579b5`), SOLVE-FIX | `be6f2779` |
| FACESET | DESIGN-1/2 `e5077ba0`..`8c4dd62b`, step 1 `008862f3`..`5e384821` | `5e384821` |
| TALK | `59748156`, `3d24bb96`, `44fd3ab1` | `44fd3ab1` |
| QUALITY | report, harness, tests | `6494a02c` |

**All five merges were clean.** None had a textual conflict. The expected ones did not appear because:
- FACESET is step 1 of its design only. It touches `sm-scheme-api` and only the `Columns` type of
  `sm-scheme-sweep`, and neither `mesh_ops.rs` nor the interval rows.
- `Cargo.lock` gained one line (QUALITY's `smallvec` dev-dependency of sm-csgbrep, F16 item 6).
- The `mod` lines of `tests/it/main.rs` in sm-server and sm-mesher merged without overlap.
The workspace compiles with all targets (`cargo check --workspace --exclude sm-py --all-features --tests`). No task was left out.

Combine commits on top:
1. `3f7f7207`: the full BEAVRS deck probe (`docs/design/w6/w69-beavrs/`) and the one-thread rows of SOLVE-FIX.
2. `4c2f399a`: **the seam fix between TALK and OPS** (section 6), with three tests.
3. `776a4b80`: doc fixes the reviewers asked for (reproducer hash, warm socket fallback) and the onethread totals.
4. `370f2f7c`: the second seam fix, for a member the other writer deleted (section 6 b 3).
5. Later: this report.

**For the user before the merge (F4 item 3):** no global pin moves on macOS (bless check rc=0, census 0 differing of 300 keys), and GitHub's gate asserts the 120 identity rows on Linux x86_64. **No intake verdict flips**: the cloud gate's intake step (`milestone_w5_intake`) passed, so every verdict is as in `tools/intake/manifest.json`. The BEAVRS rows stay refused: the deck gets past `plan.solve` now, but `mesh.auto` refuses it at Volume#253 (section 7).

## 1. OPS: ops declare what they read (two-writers.md 7.4, F16 items 4 and 5)

**What changed.**
- `LayerType::changes` for the intent, mesh and fem layers (OPS1) and for the model layer (OPS2,
  `crates/sm-layer-api/src/model.rs`).
  - The model hook works per cell. A cell's row is its flags, tolerance override, carrier, boundary,
    coboundary, the pcurves of a face and the shell kinds of a volume. It also covers the shape handles,
    the coincident face pairs, the lineage tail and the id-keyed tables.
  - It returns "cannot tell" when the overlay, symmetry, provenance, recorded cuts, instancing,
    decomposition or lattice frames differ.
- `reads` declarations:
  - OPS1: the mesh and intent ops, among them `mesh.size`, `mesh.intervals`, `mesh.run`,
    `mesh.auto` with targets and `mesh.interval_relation`.
  - OPS2: `model.create_*`, the transforms, `model.delete` and the three webcuts.
  - Every other op keeps `Everything`.
- **Deviation from the design table 2.2 (OPS1).** `IntentLayer::changes` reports a global row
  whenever groups, transforms or interval relations differ. So `mesh.interval_relation` conflicts with
  an unrelated `mesh.default_size` or `mesh.budget` of the other writer. It is safe but coarse.
- The conformance test of section 2.5: 16 tests in `crates/sm-mesher/tests/it/conformance.rs`. F16
  item 5 asks that it fail on narrowed declarations, and it does: the directed narrowings fail, as do the
  OPS1 reviewer's two further narrowings R1 and R2.
- The two-writer property test, with real ops and random interleavings:
  `crates/sm-mesher/tests/it/two_writers.rs` (120 cases of 24 steps).

**The 16 everyday pairs** (design section 3, `crates/sm-server/tests/it/everyday_pairs.rs`, run on the combined tree:
18 of 18 pass, log `w69-combine/pairs.log`):

| Row | Pair | Outcome |
|---|---|---|
| 1 | size V1 / size V9 | applied |
| 2 | size V1 / size V1 | conflict |
| 3 | size V1 / run V9 | applied |
| 4 | size V5 / run V9 | conflict |
| 5 | run V1 / size V9 | applied |
| 6 | run V1 / run V2 | conflict |
| 7 | run V1 / run V9 | applied |
| 8 | create brick / `mesh.auto` (all) | conflict |
| 9 | new body after the other writer's auto meshing | applied |
| 10 | webcut V5 / size V1 | **conflict** (the design said applied) |
| 11 | webcut V1 / size V1 | conflict |
| 12 | size V1 taken back / size V9 | applied |
| 13 | default size / size V9 | applied |
| 14 | default size / run V9 | conflict |
| 15 | budget / run V9 | conflict |
| 16 | merge / size V1 | **conflict** (the design said applied) |

**Count: 7 applied, 9 conflicts.** The design said 9 and 7. Rows 10 and 16 differ, and both are
recorded in `two-writers.md` section 3 (question 1).
- Row 16 is a real difference. After the merge V1's edges are other cells, and `resolve_latest_wins`
  writes the interval rows on V1's edges. So the result at N differs from the result at S.
- Row 10 is a conservative "cannot tell". The webcut of V5 carries V5's size row to its pieces. V5's
  intent row is one `mesh.size V1` declares, because V5's size can win the tie on the edge it shares
  with V1. Here the tie could not actually differ (equal firmness, higher ids).
- Rows 18 and 24 also behave as designed.

Cloud checks of the tasks: OPS1 `20261216-154301-w69-ops1-crates2` rc=0 and `20261216-170631-w69-ops1-down3` rc=0.
The later `20261216-170640-w69-ops1-crates9` failed on `fmt` only (fixed in `420aaf2f`). OPS2's `crates` job
(`20261216-183312-w69-ops2-crates`) was cancelled in the queue. Its BEAVRS timing job `20261216-183321-w69-ops2-beavrs`
(c3-standard-8) ran late, and the combine collected it (log `w69-combine/ops2-beavrs.txt`). `ModelLayer::changes` on the full deck
(12,043 volumes, 46,186 faces) costs:
- 0.000 ms with a shared `Arc`;
- 30.8 ms for equal content in distinct `Arc`s (no rows);
- 33.0 ms after one body is deleted (47 rows).
The combine gate covers every crate (section 9).

## 2. SOLVE: the interval solve of the full BEAVRS deck

**Profile (SOLVE-PROFILE, `docs/design/w6/profile-solve.md`).**
- 98.5 to 99.9% of the solve was `Search::row_extra`. Its cost per call is quadratic in the number of
  identical goal terms of a class. A hub class has one goal term per pin copy: 1,769 on the full deck.
- The full deck has one giant component: 2,563 classes, 649 sum rows and 61 hub classes.
- Both phases spend the whole 400,000-node budget. Time grows as N^4 in pins per side.
- Estimate for the stock full deck: about 16,000 s.

**Fix (SOLVE-FIX, `crates/sm-sizing/src/iia.rs`).**
- Identical goal terms are merged into (goal, multiplicity). The integers are the same, so the answers
  are bit-identical by construction.
- A new effort guard `IiaSolver::max_steps` (default 2e10 goal-term evaluations, a deterministic count,
  never time). Past it the solve is refused with `mesh.iia_effort`.
- New tests:
  - `reproducer.rs`: the real mini giant component, with the stock answer pinned (FNV-1a `1d8871bc2aa9c4c9`), at 1 and 4 threads.
  - `dedup.rs`: analytic optima, the guard and its blame.

Measured (SOLVE-PROFILE job `20261216-170523-w69-solve-profile-6`, c3-standard-4 because the
c3-standard-8 quota was full, stock and dedup interleaved, 3 rounds, one thread; equal hashes wherever stock finishes):

| deck | stock | merged terms |
|---|---|---|
| mini | 18.6 s | 0.263 s |
| 4x4 | 58.7 s | 0.36 s |
| 5x5 | 126.5 s | 0.40 s |
| 7x7 | 438 s | 0.575 s |
| 9x9 | 1,322 s | 0.877 s |
| 13x13 | not finished | 1.6 s |
| full deck | not finished (estimate 16,000 s) | 2.6 s |

**On the combined tree** (section 7, c3-standard-8): the full deck's two searches (free and capped, 3.9e6 steps each)
run inside `mesh.auto`, which takes 18.8 s in all. The solve is not timed on its own. In W6-8 it was stopped after 3000 s.

The 16,000 s and 2.6 s of the table come from the profile's prototype patch on c3-standard-4,
with no stock hash to compare; they are not a run of the merged code on the combined tree. The merged code's
own legs (job `20261216-183601-w69-solvefix-legs`: the full-deck plan with `SM_IIA_STEPS=1`, and the 17x17
exit test old against new, 3 rounds) and its `crates` job (`20261216-192247-w69-solvefix-crates4`) were
cancelled in the full gce queue. The margin of `DEFAULT_MAX_STEPS` (2e10) on the full deck is measured by the combine's own
run: 3,901,223 steps per search, 5,100x below the guard (section 7), and the 17x17 hashes after the merge are unchanged in the
exit-cap run (section 9). Local: the reproducer gives the stock answer in 0.13 s (stock 7.67 s), and the
reviewer ran the brute-force optimality, preference and lattice modules (18 tests) at `be6f2779`.

## 3. FACESET: copies from a set of faces to one face (F16 item 2)

**What landed is step 1 of the design (`docs/design/w6/face-sets.md` section 7), not face-set meshing.**
- New in the frozen `sm-scheme-api`: `SetCopy`, `EdgeChain`, `MeshingProblem.set_copies`,
  `Selection::Assembled`, `Requirements::copy_set`, and the plan-time check `check_set_copy` (section 4.2).
- New in `sm-scheme-sweep`: the `Columns` fields `sets` and `inner` (empty and absent from the
  serialised form today).
- Plans without a set copy keep their bytes: the identity pins do not move (section 8). The 17x17 hashes are unchanged in the exit-cap run (section 9).
- **Nothing produces a `SetCopy` yet.** The sweep does not emit one (steps 2 to 4). So the 53 many-to-one
  volumes of the mini fixture and the 1,733 of the full deck are still refused by the sweep and fall back
  to tets that are not conformal with their neighbours on the mini fixture. On the full deck one such volume stops `mesh.auto` (section 7).
- The design's questions 1 to 6 (morph for the near volumes, carried slits, κ, instancing, generation
  failures, one target per record) are open for the user (question 3).

Checks: local `cargo test -p sm-scheme-api` (145 + 3 tests), clippy and rustdoc. The FACESET cloud jobs
(`20261216-183435-w69-faceset-both`, `20261216-203705-w69-faceset-fix2`) were cancelled in the full gce queue. The combine gate covers both crates.

## 4. TALK: plain words in the two-writer replies

1. **Literal ids (design 2.4, rows 25 and 27).**
   - The interpreter marks every entity value as bound (from a reply) or literal.
   - A literal id in the range where S and N number differently conflicts at statement 0.
   - A literal id that is not live asks the host (`Host::literal_not_live`, a new sm-lang trait method
     with a default). The script then conflicts instead of failing with `entity-not-found`.
2. **A typed `smesh undo` that takes back another writer's step says whose it was** (F16 item 3):
   `note: this undid agent's mesh.size on Volume 1 (smesh redo puts it back).`, and `--json` carries `undid`.
3. **A rolled-back script leads with one line saying nothing was kept**, and lists its statements under
   `undone_events`, not `events`. This also holds when a conflicting script then fails on the retry.
4. **Warm socket:** a `/tmp` fallback when the temp-dir path would not fit in `sun_path`.

A lone writer sees no change in any reply. The TALK cloud jobs `20261216-175214-w69-talk-fix-crates` and `-down` were cancelled in the full gce queue;
the reviewer's job `20261216-170815-w69-talk-review-crates` (on the pre-fix tip) was rc=0.

## 5. QUALITY: BEAVRS mesh quality and volume per material

From `docs/design/w6/beavrs-quality.md`, on the mini fixture (300 swept volumes, 511,624 wedges):
- **The 277,343 non-orthogonality failures are faces, not cells.** They are 22.9% of 1,209,294
  internal faces. 159,665 cells (31.2%) touch one. The "54%" of the W6-8 report divided faces by cells.
- **Cause 1: staggered layers in 17 of the 300 swept volumes** (6 claddings, 6 plugs, 3 guide tubes
  and 2 water plates). Columns of one piece have equal vertex counts but different z lists. 111,356 cells
  are slanted, and every failing face has a slanted cell on one side. 99.1% of the determinant failures
  are slanted cells.
- **Remedy (computed on today's mesh, not a remesh):** one set of layer heights per piece. Failing faces go
  from 277,343 to 14,784, and determinant failures from 97,171 to 865.
- **Cause 2:** obtuse in-plane triangle pairs in the cladding and guide-tube rings (14,784 faces). Its cause is not established.
- **Cause 3:** 865 horizontal helium-gap cells at 10 cm axial fail the determinant, an aspect limit. At 5 cm there are none.
- **The criterion does not misjudge swept layers.**
- **Volume per material** (test `beavrs_materials.rs`):
  - CAD totals equal the analytic values.
  - Before `mesh.preserve_volume`, each material's mesh volume lies within a derived faceting bound.
  - After it, the mesh volume equals CAD to rounding.
- **A composite wall edge is refused** (test `walls.rs`).

Cloud: `20261216-163143-w69-quality-crates4` rc=0, `20261216-170404-w69-quality-time`.

## 6. Seams checked after the merge

**(a) OPS declarations against what FACESET made `mesh.run` read.**
- FACESET changed nothing `mesh.run` reads: no producer of `SetCopy` exists outside `sm-scheme-api`
  (grep of `crates/*/src`), and `set_copies` is always empty.
- The conformance test was rerun on the combined tree: 16 of 16 pass (`w69-combine/conformance.log`).
- When step 3 makes the sweep emit set copies, a copy reaches farther than one face neighbour. The
  declaration of `mesh.run` (the star of the targets) must then widen to the faces of the set and its
  class roots, and the conformance test needs a case for it (open item 3).

**(b) The literal-id rule of TALK with the OPS declarations (rows 25 and 27). Three defects were found and fixed.**
1. **A literal range dropped a member that was not live, silently.**
   - Example: `mesh.size(targets: Volume#1..2)` after the user took back the agent's V2 (S next 3, N next 2).
     The range kept only V1, which is below the ambiguous range.
   - Before OPS that statement conflicted anyway, because it used everything. After OPS it was **applied
     on V1 alone**: a silent lost update (F16 item 5).
   - Fix (`crates/sm-lang/src/interp.rs`, the Range branch of `resolve_entities`): when the top member of
     the range is not live, it goes to `Host::literal_not_live`. Ambiguity rises with the serial, and a
     live member goes through the gate's literal check, so the top member is the only one to test. A lone
     writer is unchanged.
2. **The bound spelling of row 25 conflicted.**
   - The script `let b = model.create_brick(..)`, then `mesh.size(targets: b.volume)`, makes its brick
     V2 at N: the number of the brick that was taken back, an id in `gone`.
   - The second statement's uses named V2, so the check met `gone`. That was safe, but the design says
     bound ids follow the mesh they run on.
   - Fix (`crates/sm-engine/src/workspace/writer.rs`, `admit`): for later statements of a turn, ids at or
     above N's counters are not counted as changed. Those are the turn's own new entities.
   - Why this is sound: such an id is the image of an entity the script creates at S too, and it is not
     the entity of S with the same number. A literal id in that range conflicts at statement 0 already.
     Old entities (below N's counters) are still checked.
   - Tests (`crates/sm-server/tests/it/writers.rs`):
     - rows 25 and 27 now assert that the bound spelling is **applied**;
     - `row_25_a_literal_range_whose_top_member_is_not_live_conflicts` (fails before fix 1);
     - `a_later_statement_that_uses_what_changed_still_conflicts`: a script that creates a brick, sizes
       it, then sizes V1, which the other writer sized in between, still conflicts on V1.
   - Both of TALK's row tests failed on the merged tree before the fixes.
3. **A literal range dropped a member the other writer deleted.**
   - `model.delete` leaves the counters equal, so no id is ambiguous and fix 1 does not see it. The script
     `mesh.size(targets: Volume#1..3)` after the user deleted V2 was applied on V1 and V3.
   - A command that names the deleted id directly conflicts through `gone`.
   - Fix:
     - `Workspace::literal_id_gone` (sm-engine): the gate's `literal_not_live` also answers a conflict for an id
       in `gone(S, N)`.
     - The range asks the host about every member that is not live below the counter, plus the top member.
       The walk stops at the counter, so a huge range costs no more than `live_range`.
     - A single deleted literal id now conflicts too, where it used to fail with `entity-not-found`.
       A lone writer is unchanged.
   - Test: `a_literal_range_with_a_member_deleted_in_between_conflicts` (middle, top and stepped member, and
     a single id). It failed before the fix.
   - `all volumes` has the same asymmetry: a whole-kind query is "uses everything" by the design's rule
     only when it is a query; as a target set it drops a deleted volume. That is question 6, not fixed here.

**(c) The solver against FACESET's rows.** FACESET adds no row to the interval problem yet (no
producer). The chain rows of step 4 are `Linear` sum rows of the same kind as the 649 that the merged-term
solve handles. They come with step 4.

## 7. Full BEAVRS deck on the combined tree

Job `20261216-212011-w69-combine-beavrs` (c3-standard-8, `--time-cap 120`, carries `3f7f7207`; the
later combine commits change no meshing code): `docs/design/w6/w69-beavrs/full.sh` runs the probe
`full.rs` on the deck `beavrs-assembly` with the script of `profile-beavrs/mk.py` (thickness field k 0.25,
tol 3.5e-4, h_max 0.65; 10 cm axial; `mesh.auto(strategy: "prism")`; budget 1e8). It reports the plan status
and estimate, the stage seconds, cells by shape, `mesh.validate`, the `openfoam` quality metrics, wall, CPU
and peak memory (`/usr/bin/time -v`), the `iia:` step counts of the interval solve, and per material the
CAD volume and the mesh volume of the meshed volumes.

**Result: the deck still does not mesh, but the interval solve is no longer what stops it.** Job
`20261216-212011-w69-combine-beavrs`, Xeon Platinum 8481C, 8 threads (log copied to `w69-combine/beavrs-out/`):

| | W6-8 (job `20261216-065605-w68-beavrsfix-full`) | W6-9 combined tree |
|---|---|---|
| Stops in | `plan.solve`, past the 3000 s leg cap | `mesh.auto` (`prism`), resolve phase, at 52 s |
| Interval solve | not finished | finished inside `mesh.auto` (not timed on its own): two searches (free, then capped), each over 2,563 variables and 649 rows, 3,901,223 goal-term steps each (guard 2e10: margin 5,100x) |
| Wall / CPU / peak memory | over 3000 s | 52.5 s / 53.4 s / 3.29 GB |
| Cells, validity, quality, volume per material | none | none (no mesh) |

Stage times (`SM_MESHER_TIMERS`, probe rows):
- import: 12.6 s;
- `mesh.default_size` (thickness field build): 18.6 s;
- `mesh.auto`: 18.8 s (36% of the 52.5 s wall), the stage that stops the run.
  - The timer's `plan` step is 3.7 s. The two interval searches are printed before it.
  - The other 15.1 s, which hold the searches, are not attributed by the timers.
- the vertical-edge loop of the script and the server: the remaining 2.1 s of the 39.5 s script.

The stage that stops it:
- **Volume#253 has no applicable scheme.**
  - `map`: "4 faces; map needs exactly 6".
  - `sweep`: "no pair of faces gives columns (last: source and target share a vertex)".
  - `tetmesh` is rejected because its face Face#454 cannot be meshed. The triangle schemes are overridden by
    the cap imposition of the swept neighbour Volume#269 (`Caps(1026)`). The quad schemes are overridden by
    Volume#253's own imposition (`Caps(1)`).
- A failure of one volume fails the whole `mesh.auto`.
- No cell budget was reached: the plan never gets to the estimate.
- **What Volume#253 is** (job `20261217-020420-w69-combine-inspect253b`, `mk.py --inspect 253,269`, log
  `w69-combine/inspect253.txt`):
  - A fuel pellet column: a cylinder of radius 0.392 cm at x, y about -10.08 cm, from z 36.748 to 402.508 cm.
  - Its bottom cap is one disc (Face#453, 0.483 cm^2).
  - Its top cap is split into a small disc of radius about 0.065 cm (Face#502, 0.0131 cm^2) and the ring
    around it (Face#501, 0.470 cm^2). **So it is a many-to-one cap pair: the case FACESET steps 2 to 4 are for.**
  - Its lateral face Face#454 is also the inner wall of Volume#269, the thin ring around the column (caps of
    0.0196 cm^2, the gap), which is swept.
  - My reading of the attempt messages, not measured further: the sweep of Volume#269 asks for a structured
    lateral face, and tets need a triangulated one, so the tet fallback of the column cannot be placed there.
  - This differs from the mini fixture, where the 71 refused volumes fall back to tets that are not
    conformal with their swept neighbours (W6-8). Why the full deck refuses here instead is not understood.

Whether more volumes stop the same way is not known: `mesh.auto` stops at the first. This is the next
measured cause (open item 6, question 7).

Before this wave (W6-8, job `20261216-065605-w68-beavrsfix-full`): the plan stages take seconds, then
`plan.solve` runs past the 3000 s leg cap.

## 8. Pin table

`tools/bless.sh --check --no-linux all` on macOS arm64 at `4c2f399a` (log `w69-combine/bless-check-1.log`), rc=0:

| Kind | Result | Moved rows | Task and cause |
|---|---|---|---|
| `expected` (`tools/platform/expected.txt`, 120 identity rows) | unchanged | 0 | none |
| `census` (`docs/design/w6/census-base.txt`) | unchanged (`census-merge: 0 changed row(s)`; `census.sh --compare`: 0 differing of 300 keys) | 0 | none |
| `golden` (test switches of kind 13) | every golden test passes | 0 | none |
| `rtbench`, `flat`, `viewdist` | unchanged | 0 | none |
| Linux rows | not checked locally (`--no-linux`); the GitHub gate asserts the 120 rows on Linux x86_64 | | |

Nothing was blessed. No hash literal in a test moved. `tools/intake/manifest.json` is unchanged. **Intake: no verdict flips** (cloud gate, intake step rc=0, section 9).

One-thread rows (`tools/ci/onethread.txt`):
- sm-sizing `reproducer::` (a pinned hash, and 1 against 4 threads) and
  `dedup::the_effort_refusal_is_the_same_on_one_and_many_threads` (SOLVE-FIX).
- No other new test compares thread counts or asserts a pinned value.
- `tools/ci/onethread.sh --check`: rc=0, 51 packages, 238 filters, 819 of 5095 runnable tests.

## 9. Combine gate

| Check | Job | Machine | Commit | Result |
|---|---|---|---|---|
| `tools/cloud/run.sh gate` (ci, py, intake) | `20261217-010121-w69-combine-gate3` | c3d-standard-4 (no c3d-standard-8 fit beside the full c3 quota; `gate2` on c3d-standard-8 was cancelled after 3 h in line) | `c41b1250` | **rc=0**: ci rc=0 (2439 s, `onethread.sh` included), py rc=0 (111 s), intake rc=0 (323 s, every verdict as in the manifest) |
| `tools/cloud/run.sh default-features` | `20261217-015708-w69-combine-defeat` | c3d-standard-4 | `c41b1250` | **rc=0**, 1604 s |
| `tools/cloud/run.sh exitcaps` | `20261217-000305-w69-combine-exitcaps` (not submitted by this agent) | c3-standard-8, Xeon Platinum 8481C | `370f2f7c` | **rc=0**, 3 rounds under every cap (table below) |
| GitHub `gate` (`tools/ci.sh`, Linux x86_64, identity rows) | PR #43 | GitHub runner | `776a4b80` | pass, 51m45s |
| GitHub `default-features` | PR #43 | GitHub runner | `776a4b80` | pass, 33m58s |
| GitHub `python`, `web` | PR #43 | GitHub runner | `776a4b80` | pass |
| GitHub, all four | PR #43 | GitHub runner | `370f2f7c` | pass (gate 49m52s, default-features 32m37s, python, web) |
| GitHub, all four | PR #43 | GitHub runner | `c41b1250` | pass (gate 41m39s, default-features 26m26s, python, web) |
| `cargo fmt --all -- --check` | local | macOS arm64 | `370f2f7c` | rc=0 |
| `tools/ci/onethread.sh --check` | local | macOS arm64 | `4c2f399a` | rc=0 |
| `tools/bless.sh --check --no-linux all`, census compare | local | macOS arm64 | `4c2f399a` | rc=0, nothing moved |
| Local named tests | local | macOS arm64 | `370f2f7c` | sm-server `writers::` 15/15, `everyday_pairs` 18/18; sm-mesher `conformance::` 16/16; sm-lang all; sm-engine `two_writers` 32/32; clippy of sm-lang, sm-engine, sm-server clean |

Exit test on the combined tree (17x17 assembly, wedge route), against the caps of F14 item 2:

| Round | Default pool, wall / CPU / peak (cap 85 s, 7 GB) | One thread, wall / CPU / peak (caps 115 s, 115 s, 7 GB) |
|---|---|---|
| 1 | 49.0 s / 88.8 s / 4715 MB | 70.6 s / 70.6 s / 4654 MB |
| 2 | 48.8 s / 88.5 s / 4708 MB | 70.3 s / 70.3 s / 4653 MB |
| 3 | 48.2 s / 87.8 s / 4717 MB | 70.0 s / 70.0 s / 4653 MB |

Every round: 3,531,240 cells (estimate 7,619,869), final hashes `5f5845765a12fe83 c756d7e30cfdff37`, the same as
W6-8 and the base. The base tree `f258746a` ran at 48.2 s (default pool) and 69.6 s (one thread)
(job `20261216-140535-w69-base-exitcaps`). The combined tree is within 1% of that: these are two jobs on the same CPU
model, not interleaved, so the difference is noise. The drop from W6-8 (54 s, 76 s) came with the base, which
holds the planner fix of F16 item 1. SOLVE-FIX's interleaved old-against-new timing never ran.

The cloud gate ran on `c41b1250`, which holds every code commit of the combine; later commits change only this report.

## 10. Additions to the frozen crates (for rulings.md)

- **sm-layer-api** (F16 item 4): implementations of `LayerType::changes` for the model layer
  (`model.rs`) and the mesh layer (`mesh.rs`). No new public type.
- **sm-scheme-api** (F16 items 2 and 4, FACESET step 1): `SetCopy` (`new`, `with_vertex_map`,
  `with_chains`, `with_inner`, `check_shape`), `EdgeChain` (`new`), `MeshingProblem::set_copies`,
  `Selection::Assembled`, `Requirements::copy_set`, `check_set_copy`. The planner checks set copies at plan time.
- Outside the frozen crates, additive:
  - sm-engine `Workspace::literal_id_gone` (combine);
  - sm-lang `Host::literal_not_live` (default `Ok`);
  - sm-server `Gate::literal_not_live` (default `None`);
  - sm-sizing `IiaSolver::max_steps`, `with_max_steps`, `DEFAULT_MAX_STEPS`, `CODE_EFFORT`, `iia::peak_steps`, `reset_peak_steps`.

## 11. Open items

1. **Face-set copies stop at step 1.** Steps 2 to 6 remain. The design's six questions need answers first (question 3).
2. **The layer-height remedy of QUALITY** (one set of heights per piece) is computed, not implemented (question 4).
3. When the sweep emits set copies, widen `mesh.run`'s declaration to the set and add a conformance case (seam a).
   Also missing: a valid-neighbour test for seam fix 3. A range member retired before the writer looked, while the
   other writer acts elsewhere, should still be applied.
4. Reviewer items not done in this wave:
   - OPS1:
     - drop the vertex rows from `size_uses`;
     - state the "standard hook" assumption of `mesh.size {auto}` and of `mesh.auto` (the `default` strategy) in the docs, or widen the declaration;
     - the item-3 audit list (only `sm-poly/src/mixed.rs:55-61`, reached through paths kept at `Everything`).
   - OPS2:
     - a unit test of the coboundary clause of `ModelLayer::changes`, which no test covers today;
     - directed narrowings for four untested parts of `rewrite_uses` (each is safe because it makes the declaration wider);
     - the stated cause in the comments of rows 10 and 24;
     - compare overlays by content, not by `Arc` pointer;
     - `handles_of` allocates in a per-cell loop;
     - the property test lives in sm-mesher, not in sm-server (orchestrator to confirm).
   - SOLVE-FIX: `max_steps` rustdoc "approximately". The full-deck margin of `DEFAULT_MAX_STEPS` is measured on the combined tree: 3.9e6 steps against 2e10 (section 7).
   - FACESET: check every `inner` entry, and add a test that only rule 4 catches.
   - TALK: a set derived by `in` from a bound set loses the bound mark (a needless conflict, never a lost update); `Volume#*` and gone ids.
   - QUALITY:
     - a signed faceting bound (tighter);
     - say in the doc comments that `t_max` is read from the mesh;
     - describe `sweepable()` as it filters;
     - the three BEAVRS tests run over 60 s inside the full binary.
5. **Cloud capacity.** The gce queue was full most of the day: 8 of 8 slots, 20 to 39 jobs in line.
   - Three runs of another project held slots while only waiting for CPU quota, past their own 240-minute cap.
   - The queue was reworked during the combine. After that, jobs wait for CPUs and no longer hold slots.
   - These task jobs were cancelled in the queue: OPS2's `crates`, SOLVE-FIX's legs and `crates`, and the
     FACESET and TALK fix jobs. The combine gate covers their crates.
   - OPS2's BEAVRS timing ran late and is in section 1.
   - Not measured: SOLVE-FIX's interleaved old-against-new 17x17 timing. The exit caps and the base run give
     both sides, from two jobs.
6. **The full deck stops in `mesh.auto` at Volume#253** (section 7): a volume that is neither sweepable nor
   tet-meshable under the cap imposition of a swept neighbour. Next measured cause; the count of such volumes is unknown.

## 12. Questions for the user

1. **Rows 10 and 16:** 7 applied and 9 conflicts instead of the design's 9 and 7.
   - Accept as is?
   - Or ask for a finer `size_uses` that declares only the cells able to beat the request (firmer ones,
     or equal firmness with a winning level or id)? That would admit row 10. Row 16 stays a conflict.
2. **The combine's two rule changes (section 6 b):** (i) a single literal id that the other writer deleted now
   lands the script on a side branch instead of failing with `entity-not-found` (beyond design 2.4); (ii) a turn's own new ids are not counted as changed for
   its later statements, so the bound spelling of row 25 is applied. Accept?
3. **Face sets:** answer questions 1 to 6 of `face-sets.md` section 10 before steps 2 to 6. The
   recommended answers there are (a), (a), κ = 0.1, accept, (a), yes.
4. **QUALITY remedy:** implement one set of layer heights per swept piece? It removes 94.7% of the
   failing faces at an extra-layer cost not yet measured.
5. **Machine of the cloud gate.** It ran on c3d-standard-4 instead of c3d-standard-8: no 8-CPU c3d fit beside the full c3 quota. Every step passed. Accept?
6. **`all volumes` as a target set** drops a volume the other writer deleted, while a literal range now conflicts (section 6 b 3). Should a whole-kind target set conflict whenever that kind's ids are `born` or `gone`?
7. **The next BEAVRS step.** The deck now stops at a many-to-one pellet column (Volume#253) whose tet fallback
   would face a swept neighbour.
   - (a) FACESET steps 2 to 4 next. They make such columns sweepable, and they are the designed fix.
   - (b) Let `prism` demote a refused volume's swept neighbours to tets as well. This is quicker, but gives
     more tets and is not conformal with the rest.
   - (c) First count how many volumes stop this way (a probe of the whole deck).
   - Recommended: (a), with (c) as its first measurement.
