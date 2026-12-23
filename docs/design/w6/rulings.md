# W6 rulings

## F1 (user, 2026-12-11): cleanup before extending (W6-0)

After W5 the user asked for a look back and approved a cleanup wave before W6 extends the code.
The findings and their evidence are on the Review tab of the concept-graph page and summarised here.

W6-0a, iteration cost (no output change; no pinned hash, golden or census row may move):

1. One integration-test binary per crate instead of one per file (583 test executables at `d473ed90`),
   measured on two crates first.
2. Every crate's determinism test compares 1 thread with N, so the full second test pass with
   `RAYON_NUM_THREADS=1` can become a filtered pass.
3. CI gate: the information-only hash print runs only on failure, one feature set, tests in parallel,
   a default-features test job.
4. One command re-blesses every pin; redundant census rows dropped; the census builds in release.

W6-0b, robustness (typed refusals and located fixes):

5. A code field on errors across the frozen contracts (one change window; closes W6-BL-7, 8, 13).
6. Outcome checks after imprint and import (the W6-BL-9 class).
7. Failures reported under the right kind; caps report when reached.
8. Located fixes: W6-BL-2 (sphere-centre projection), W6-BL-15 (tiny input coordinates), portable math
   in sm-tess sampling and `hashed_direction`, `mesh.info` volume on inactive cells.

Measurement that decides the W6 theme: a stage profile of the lattice mesh run (W6-BL-24), to tell
copy count (instancing) from size-field cost.

Not in W6-0 (decisions for W6 proper): wiring instancing, moving implementations out of the frozen
contract crates, the tolerance policy.

## F2 (orchestrator, 2026-12-12): W6-0a part 1 merged (PR #30, main `e17a03ed`)

- One `it` test binary per crate is the convention (`docs/design/w6/testbin.md`). CI: gate 1h33m to
  1h13m, test compile 29m37s to 15m22s, test executables 5110 MiB to 1016 MiB. No pin, golden or
  census row moved; no `crates/*/src` change.
- **Accepted:** `rayon` as a dev-dependency of `sm-layer-api` (a frozen contract crate) and of
  `sm-model`, added by the determinism audit for their `determinism_threads` tests. It is test-only,
  no public item changed, and the orchestrator owns `*-api`. Neither crate reaches rayon through a
  normal dependency today, so the tests guard against a future one; they are cheap and stay.
- **Constraint for the filtered one-thread pass (F1 item 2):** `sm-modify`'s determinism test
  compares a pool of 1 with the default pool, so it must also run in the default-threads pass; and
  the filtered pass keeps every test that asserts a pinned hash.
- **Not folded into W6-0:** the profile's fix (C), loosening the 1e-10 interval-goal tolerance. It
  changes output, so it goes to the user with `profile-lattice.md` for the W6 theme decision.

## F3 (orchestrator, 2026-12-13): W6-0a part 2 merged (PR #31, main `4e3c9dfc`); W6-0b design

W6-0a part 2: the pull-request gate went from 1h13m to 37m (hash print only on failure, nextest
for pass 1, filtered one-thread pass with the full pass kept on main pushes), a blocking
`default-features` job, `tools/bless.sh`, and the census trimmed to 300 keys
(`docs/design/w6/census-base.txt`, byte-equal to the w5 base on the kept keys). No pin moved.
A test that asserts a pinned hash or compares 1 thread with N must be listed in
`tools/ci/onethread.txt`.

W6-0b follows `docs/design/w6/acr-codes.md` (read-only study at `250e2bfb`), with these rulings on
its section 5:

1. **Design A.** `OpError::Refused(Refusal { kind, code, message })`; `code()` keeps returning the
   legacy kind string; `refusal()` returns the machine code. Display stays byte-identical. The
   combine greps for match sites on `Failed`/`Invalid`/`Unsupported` that a `Refused` would skip.
2. **Codes** are `<area>.<snake>`. The emitting crate owns its codes and lists them in its own
   `ERRORS.md` (new: sm-mesher, sm-modify); the intake test reads those files in place of its
   hard-coded extra list. The tet scheme sets `mesh.non_manifold_surface` itself.
3. **Wire:** coded errors carry `data.refusal`. Uncoded errors are unchanged, so no golden moves.
4. **W6-BL-7 is closed without a contract change:** sm-mesher measures encroachment itself, so a
   report on `Patch` has no reader. It can be reopened with a written request that names one.
5. **W6-BL-8:** the contract gets the cancel slot (`ApplyCtxScope::is_cancelled`, `Driver`/`GenCtx`
   slot, `SchemeError::Cancelled`, no `FailureKind::Cancelled`). The tet hook is part of 0b part 2.
6. **Merge pairs after import:** `Conflict` or `Overlapping` is a `csg.merge` refusal; `Near` is a
   warning note. Any intake row that flips is listed and goes to the user before the merge.
7. `csg.too_large` stays under `Invalid` for now (there is no limit kind); noted for W6.

Order: part 1 = the contract change alone (text and behaviour unchanged), then emitters and
consumers switch to the code; no pin may move. Part 2 = behaviour fixes (F1 items 6-8), where pins
and intake rows may move, each move listed.

## F4 (orchestrator, 2026-12-13): W6-0b part 1 merged (PR #32, main `c25ed674`); part 2 rules

Part 1: typed refusal codes (`docs/design/w6/acr-codes-contract.md`). Error text and `code()` are
unchanged; coded errors carry `data.refusal`. Still uncoded: sm-boolean, sm-poly, sm-model,
sm-diag, sm-fem and the `mesh.run` / `mesh.preserve_volume` / `mesh.smooth` messages.

- **Accepted:** the `plan_hash` of the `mesh.plan` report includes an attempt's code, so it differs
  from before only for a plan made after a coded rejection. The plan is not part of the state hash.
- **Main was red from PR #31 to PR #32** (two runs): allocation-counting tests counted the whole
  process and saw the test harness's own allocations under nextest. Fixed in PR #32 by counting the
  measuring thread only. Rule from now on: after every merge the main push run is checked before
  the next merge.
- **`Attempt`'s `Debug` is hand-written** and omits `code`, because `NoApplicableScheme` prints it.

Part 2 (F1 items 6-8) changes behaviour, so pins may move. Rules:

1. A pin moves only with a named cause. A worker updates pins asserted inside its own crate's
   tests and lists each (old, new, cause). Global pins (`tools/platform/expected.txt`,
   `docs/design/w6/census-base.txt`, `tools/intake/manifest.json`, other crates' tests) are moved
   only by the combine, with `tools/bless.sh`, each moved row attributed to a task.
2. A refusal replaces a silently wrong `Ok`, never a correct one: every new refusal comes with a
   test where it fires and a test on a valid neighbour case where it does not (the W5c lesson).
3. An intake row that flips is listed with its cause; the pull request then waits for the user.
4. Kind changes (`Internal` to a user-fixable kind, `Unsupported` to an internal invariant) change
   `code()` and text for those errors; each is listed in the crate's `ERRORS.md`.

## F5 (user, 2026-12-13): W6-0b part 2 intake flips and the M1 target (PR #33)

Asked under F4 item 3, with the orchestrator's recommendation; the user agreed.

1. **The three flipped intake rows are accepted.** `openmc-triso-lattice` now imports (384
   volumes). `beavrs-assembly` and `fx-ref_beavrs_assembly` are refused with `csg.merge`: the old
   import had 4096 overlapping face pairs and reported success, so the refusal replaces a silently
   wrong `Ok`.
2. **`reuse_lattices: false` is not made a default.** It timed out at 900 s on the 17x17 without
   a verdict, and it gives up lattice reuse.
3. **`m1_target` stays 10, with a new basis.** The honest count went from 9 to 10 of 14 (the old
   10 included the false BEAVRS pass). The deductions are now the startr deck and BEAVRS; TRISO is
   closed. The target is not raised to 11 now because the intake test asserts it, and a gate that
   is red on every pull request stops catching other regressions.
4. **The BEAVRS deduction is a debt, W6-BL-26:** imprint neighbouring lattice elements on each
   other so the assembly imports conformally. It is a committed W6 item, whatever theme W6 takes.
   The change that closes it raises `m1_target` to 11 in the same pull request.

## F6 (user, 2026-12-13): W6 theme, order, and when a contract may change

W6-0 is complete (PR #33, main `8fbd3195`, main run green).

1. **Theme: lattice decks mesh at assembly scale.** Order: (C) the interval-goal integration,
   (B) size-field query cost, W6-BL-26 (lattice-element imprinting, F5), then (A) instancing.
   W6-BL-26 comes before A because imprinting changes which lattice elements are identical.
2. **Contract changes (the user's words, in substance).** CLAUDE.md's frozen-contract rule is
   guidance. A contract change is acceptable on principled grounds. It cannot be an escape hatch
   to evade something hard: the challenge is met directly, and a contract change is proposed when
   it is not the escape but the sharpened version of the contract.
3. **How the orchestrator applies item 2.** Workers still return `blocked_on_api` with an
   `api_change_request`. A request is accepted when the hard problem stays solved under the new
   contract and the new contract is more precise than the old one; a change that only removes an
   obligation is refused. Each accepted change is recorded here with its ground. This does not
   touch the determinism, ownership or worktree rules.
4. **Fix C falls under item 2.** `geom::edge_size_goal` is in `sm-scheme-api` and its rustdoc
   states the `1e-10`. Replacing the constant with a looser one is the escape shape. The sharpened
   contract states the accuracy the planner needs (an error bound in intervals) and reaches it on
   a kinked integrand by local refinement. Candidates are measured first (queries per edge, error
   against a converged reference, pins moved).
5. **Not ruled yet.** The tolerance value and rule, and the pin moves they cause, go to the user
   with the measurements before C merges (F4 item 3 still applies). The exit test for "assembly
   scale" (deck, size setting, cell budget, time cap) is also open: the profile shows that C and B
   turn the 17x17 timeout into a fast typed refusal for the cell budget (7.3e7 cells against 2e7),
   not into a mesh.

## F7 (user, 2026-12-14): speed work added to W6; Colab for heavy runs

1. **No-output-change waste is added to the W6 plan after C and B** (profile-lattice.md section 5,
   item 4, and the stage tables): `mesh.auto` meshes everything as a dry run and `mesh.run` meshes
   it again (up to 2x); faces that passed are meshed again after another face is rejected (3x on
   the failing mini 3x3); the size field is built twice per `mesh.auto`; the planner computes edge
   goals on one thread. None may move a pin.
2. **Build settings are measured before any is adopted:** release profile (link-time
   optimisation, one codegen unit), allocator, profile-guided optimisation, on the profile decks,
   with the session state hash compared between variants. A setting that changes a hash is not
   adopted without a ruling.
3. **Backlog, with their numbers, not in this plan:** every CLI call replays the stored script
   (about 80 CPU s per call on a 2x2 deck); the BEAVRS import grows faster than linearly (13.5x
   the faces cost 49x the time); the tet mesher's own cost (99 % of the volume stage) has not
   been profiled and is profiled after B lands.
4. **Heavy runs may go to Colab through the login node** (measurements, the intake test, the
   gate). Builds and agents stay on the laptop for now; macOS pins and the macOS census can only
   run there. Worktree jobs read the shared build cache and never write it.

## F8 (user, 2026-12-14): PR #35 accepted (interval-goal contract); where the speed work goes

PR #34 (part B) merged at main `3d1357eb`, PR #35 (part C) at main `b85ec0e3`.

1. **The bound is accepted:** `GOAL_TOLERANCE` = 1e-4 intervals, absolute. The nearest goal to a
   rounding tie on any measured deck is 0.0038 away. This is the contract change of F6 item 4:
   a stated error bound reached by local refinement, with a typed error when a cap stops it.
2. **Exception to F4 rule 2, accepted:** a jump in the size field with `L * |1/h1 - 1/h2| / tol`
   of about 4e10 or more reaches the depth cap, and the goal is then a typed error although the
   value was within tolerance in every such case measured at 1e-4. The regime (goals of 6e6
   intervals and more) is far from any deck. It stays a reported cap.
3. **Blind spot, accepted as is and put on the backlog as W6-BL-27:** a size-field feature
   narrower than about 1/100 of an edge can be missed with nothing reported (no misses at
   half-widths of 1/50 to 1/100 of the edge; 1 of 400 at 1/120; 22 % at 1/200, wrong by tens of
   intervals). The old code had the same defect. The fix is to seed the integration from the size
   field's feature positions along the edge.
4. **Speed focus (with F7):** instancing, the repeated dry run, and idle cores; and a survey of
   the rest of the code for significant gains. The survey is a measurement: a candidate enters
   the plan only with a measured share of run time, and is marked bit-identical or pin-moving.
   Build settings are not adopted (best gain 6 %, profile-guided optimisation; all variants give
   identical results; allocators cut peak memory 20 to 25 % with no time gain).
5. **Order unchanged:** W6-BL-26 (lattice-element imprinting) stays before instancing (F6).
   Instancing needs equal interval counts on equal pins first (the solver gives 46 and 48
   divisions on identical pins today), which moves pins: it gets a design step and a ruling.
6. **Still open:** the exit test (hex A, wedge W). Measured since F6: the hex mesh is an o-grid
   on every cross-section face, not paved; the mini passes the quality profile (worst
   non-orthogonality 65.2 against 70); the 17x17's 1,270 failing faces are not located.

## F9 (user, 2026-12-14): the exit test is the wedge route (W); speed comes with it

1. **Exit test for "lattice decks mesh at assembly scale": definition W** of
   `exit-assembly.md` section 4. The real `openmc-assembly-17x17` at full height, on the stock
   binary, as wedges (triangle cross-section swept in z): validator clean, volumes against CAD,
   zero fails on the quality profile, equal hashes for 1 thread and N, inside the cell budget and
   a time cap. The smaller test that passes first is `openmc-mini-3x3` the same way. The caps
   are set from a quiet-machine measurement, not from the loaded-laptop figures.
2. **What W needs** (from the scout): fix C (merged); the interval solver's 512-class cap; a cell
   estimate that is right for swept volumes (a sharpening of `Driver::estimate_cells` in the
   frozen `sm-scheme-api`, accepted under F6 item 2: the estimate becomes source-face cells times
   axial count where a volume is swept); a `mesh.auto` strategy that picks the wedge route; a
   cell budget a script can set.
3. **The hex route's seam** (worst faces at the o-grid diagonal in the moderator, 65.2 on the
   mini, 1,270 fails on the 17x17, not located there) is a separate quality item, W6-BL-28.
4. **"We should work on speeding up the system"** (user): the speed items of F7 and F8 run in
   the same wave as item 2, not after it.

## F10 (user, 2026-12-14): rulings on the speed survey items that change results

The survey is `speed-survey.md` (items S1 to S27). Bit-identical items run without a ruling
(wave W6-3). For the others the user agreed with the orchestrator's recommendations:

1. **S1 (sawtooth in the thin-face polygon; 1.85x on the 9x9 hex run by prototype; the size field
   changes by up to 9.5e-4 relative in a thin band):** a census of what moves first, then the
   user decides between the snap, an exact curve distance in the band, or breakpoints.
2. **S17 (cube root in the tet quality measure; 1.3x on tet meshing; tet pins may move):**
   accepted provided a census shows the changes are in the last digits only; the census result
   goes to the user before it merges (F4 item 3 applies to any intake flip).
3. **S8 (a smaller node budget in the interval solver; pins move):** wait for the W6-2 solver
   work, which may make it moot.
4. **S7 (blame every failing job of a wave at once; the plan sequence can change):** wait;
   probably no gain on the wedge route.
5. **S24 (metadata commands skip the replay):** no. They would stop detecting a diverged
   project, and the warm per-project server (S21) gives most of the gain.
6. **S26 (incremental model digest; the digest format changes):** later, as its own item.
7. **First task of the wave after W6-2:** a span profile of the real 17x17 on the wedge route
   (the exit test), which has never been profiled.

## F11 (user, 2026-12-14): S1, S17, instancing, lattice imprint, wall counts, cell budget

The user accepted the orchestrator's recommendations on the questions left by the S1 and S17
censuses (`s1-census.md`, `s17-census.md`), the instancing study (`instancing.md` section 6) and
the W6-2 final review.

1. **S1: the exact curve distance** (candidate b of `s1-census.md`), not the snap and not
   breakpoints. Before it merges: the platform `hypot` calls replaced by the portable one, a unit
   test against the analytic distance (circles, and the second-order fit on an ellipse and a
   spline with its stated error), and the macOS census.
2. **S17: accepted** although the condition of F10 item 2 was not met: one intake row
   (`fx-ref_mini3x3_h2`) and one of 53 tet cases become a different mesh of equivalent quality
   (worst values and fail counts identical), no verdict flips and no census row moves. The intake
   digest is blessed with that cause.
3. **Instancing on the wedge route: A'**, measured first. The triangle mesher is made
   translation-invariant (the same face gives the same mesh wherever it sits); the wedge and
   triangle pins this moves are accepted as moving once, with the pin table and any intake flip
   going to the user before the merge (F4 item 3). Then the class count is measured before the
   volume copy is built. Variant B (the copy defines the member) is not taken.
4. **W6-BL-26: the shared subdivision of prototype walls first**, the pairwise imprint as the
   fallback.
5. **Equal wall counts per shape (U1): deferred.**
6. **The cell budget is a guard on the estimate, and the estimate must not fall below the actual
   cell count.** The hex and tet estimates are fixed to err high, with a stated upper factor.

## F12 (user, 2026-12-15): W6-5 and W6-6 pin moves, exit-test caps, warm-server waits

1. **PR #40 (W6-BL-26) merges.** The intake rows `beavrs-assembly` and `fx-ref_beavrs_assembly`
   change from `refused:csg.merge` to an import and `m1_target` rises from 10 to 11 (F5 item 4).
   The assembly does not mesh yet; that is the next target.
2. **The translation-invariant triangle mesher is accepted with its pin moves** (`w65-report.md`
   section 2): no intake verdict flips and the wedge route has zero quality fails, but 12 of the
   23 moved tet meshes gain quality fails (worst `fx-ref_mini3x3_h2`, determinant fails 1,580 to
   1,820). Follow-up item W6-BL-29: tet determinant quality on thickness-graded decks, which was
   poor before this change.
3. **The 17x17 on the hex route is refused at the stock budget** (estimate 2.94e7 against a
   budget of 2e7; actual about 1.93e7). Accepted as the consequence of F11 item 6; a script
   raises the budget with `mesh.budget`.
4. **Exit test W caps** (from the quiet-machine run of `profile-w.md`): wall 600 s for the
   one-thread leg and 300 s for the default-pool leg, CPU 400 s for the one-thread leg, peak
   memory 8 GB. Asserted only on a quiet machine (opt-in), and tightened after W6-5 is measured
   there.
5. **Warm server:** a call waits while the server reports it is busy with a command; the bounded
   wait and the `project busy` error apply only to a server that does not answer.

## F13 (user, 2026-12-15): two modes of use, script export, and what the timeline shows

1. **Two distinct modes of use, neither "the default".** Scripted (cold): a script goes in, an
   answer comes out, and a replay does it all again. Interactive (warm): a live session on a
   project. A good interactive session bootstraps a scripted one, so a session must be able to
   return its script and that script must run from cold to the same state.
2. **The timeline serves both, and forking:** the same state can be continued in different ways
   (one decomposition meshed by tets on one fork and by hexes on another).
3. **The MCP server attaches to the project's warm server**, so the user and an agent can
   cooperate on one live mesh: either can look, ask, or run a command.
4. **Undo has two valid views, and the view is selectable.** `path`: undo removes the step, and
   the timeline shows the clean way from A to B. `process`: undo is itself a step, and the
   timeline shows the full history including the decisions that were abandoned. A script
   generated from the process view can be reduced to the lean path script.
5. **Project setting `history = "path" | "process"`, default `path`:** "usually we care about the
   outcome; caring about the process is a deliberate decision itself". With `process` the process
   log is durable and part of the project; with `path` nothing new is written.
6. **Script export (`session.script`)** has the views `path` (default) and `journal`.

## F14 (user, 2026-12-15): answers after W6-7

1. **The volume copy stays off by default.** It was not faster on any deck measured, and turning it
   on would move 22 of the 120 `expected.txt` rows.
2. **Exit-test caps tightened** (quiet machine only): 85 s wall at the default pool, 115 s wall and
   115 s CPU at one thread, 7 GB peak per leg. Confirmed on merged main `ade9ead5` (job
   `20261215-210016-exitcap-main`): 54.0 to 54.8 s, 75.8 to 76.1 s, 4.7 GB.
3. **Two writers on one live mesh must be made safe, not simply refused.** The technique is open.
   Reproduced on `d942079e`: each call is already atomic, but (a) an entity id is reused after an
   undo, so a remembered id can name the other writer's entity with no error; (b) one writer's
   fork or checkout moves where the other's next op lands; (c) undo takes back the other's op, and
   any new op clears the shared redo; (d) a script that fails part-way leaves its first ops applied.
4. **`session.script` moves into sm-server**, so Python and every other client get it; the
   `ScriptingServer` wrapper in sm-cli goes.
5. **Contract record (F6 item 3), W6-7 additions to sm-scheme-api:** accepted as additive:
   `Plan.instances: Option<InstanceStats>` (a deviation from instancing.md C4, "the Plan gains no
   field"; skipped when `None`, so serialization does not change with the mode off),
   `InstanceStats`, `DEFAULT_FIELD_TOL`, `copy_patch_with`, `copy_volume_patches`,
   `Planner::plan_with_stats`, `DriverOptions.instance_field_tol`, and the `OverBudget` message text.

## F15 (user, 2026-12-15): two writers on one live mesh, and BEAVRS meshing (W6-8)

1. **What a writer last saw travels with each command.** The MCP process sends it by itself (no tool
   schema changes); on the command line it is optional, because a typed command means "act on the
   mesh as it is now".
2. **If the mesh moved on, check whether it matters.** When the changes in between do not touch what
   the command uses, it is applied and the reply says what changed in between. When the check
   cannot tell, it is a conflict.
3. **A conflict is saved, not refused:** the command runs on the mesh its writer saw and lands on a
   side branch; the shared branch is untouched; the reply names the conflict and the branch, and the
   user chooses.
4. **Undo and redo follow the writer:** a writer undoes its own last step; if someone built on top of
   it, it is told so.
5. **One writer's fork or checkout does not move another writer.**
6. **A script on a shared mesh is all or nothing.**
7. **No automatic merge of conflicting edits:** replaying on another base renumbers entities (the
   naming problem of ARCHITECTURE.md), so a merge could silently pick the wrong entity.
8. **The BEAVRS assembly is the next meshing target** (12,043 volumes, imports, times out at 240 s).
   It starts with a measurement of where the time goes (F8), then the largest measured cause.
9. **Heavy tests and timings run on cloud machines** (`tools/cloud`), not on the laptop.

### W6-8 contract additions (F6 item 3)

Accepted as the sharpening F15 needs, all additive, as named in two-writers.md 7.1 and 7.2. In
sm-op-api: `Uses`, `UseSet`, `LayerUse`, `TypedOp::reads`, `Registry::uses_of`, `Batch::uses`,
`RowChanges`, `LayerType::changes`, `IdRanges`, `StateChanges`, `State::changes_since`, the `Session`
methods enter, leave, mark, rollback, release and set_writer, `ReflogEntry.writer`,
`TimelineError::{WriterSpan, NotALeaf}`, `Timeline::common_ancestor`. In sm-protocol: the envelope field
`writer`, `WriterContext`, `WriterReply`, `timeline.adopt` and `timeline.delete`. Outside code that builds
`ReflogEntry` literally or matches `TimelineError` exhaustively must be adapted.

## F16 (user, 2026-12-16): answers after W6-8, and the scope of W6-9

The user agreed to items 1 to 3.

1. **The BEAVRS planner fix merges** (`crates/sm-scheme-api/src/classes.rs`, `build_classes`): the redundancy
   check of one copy class reads only that class's constraints. F8: 185 of 237 s of the wedge run,
   bit-identical.
2. **A copy constraint may go from a set of faces to a set of faces** (sm-scheme-api), so that a
   volume whose caps are partitioned differently can be swept. It is a sharpening (F6 item 2): the
   partition is explicit and the caps stay conformal. Plans without such a constraint keep their
   bytes and hashes.
3. **A typed `smesh undo` takes back the latest step of the shared branch, also when an agent made
   it,** and says whose step it was.

Orchestrator decisions for W6-9, not put to the user:

4. The OPS task (two-writers.md 7.4) may edit the frozen `sm-layer-api` for `LayerType::changes` only.
   The face-set task may edit `sm-scheme-api` as its reviewed design names.
5. A declaration that is too narrow is a silent lost update, so the conformance test of two-writers.md
   2.5 must be shown to fail on deliberately narrowed declarations.
6. `smallvec` is allowed as a dev-dependency of sm-csgbrep for the composite-carrier test. It is
   already a dependency of 20 crates of the workspace.
7. The comparison run proposed in `w68-report.md` open item 4 (base `e2ed8358` with the fix) is dropped:
   that tree stops at Volume#277 and never reaches the interval solve. The solver is measured per
   component on the current tree instead.

## F17 (orchestrator, 2026-12-16): record of W6-9

Not put to the user, except that item 1 records additions made under F16 items 2 and 4.

1. **Additions to the frozen crates** (F6 item 3), all additive; no pin moved:
   - `sm-layer-api`: implementations of `LayerType::changes` for the model and the mesh layer. No new
     public type.
   - `sm-scheme-api`: `SetCopy`, `EdgeChain`, `MeshingProblem::set_copies`, `Selection::Assembled`,
     `Requirements::copy_set`, `check_set_copy` (step 1 of `face-sets.md`). Nothing produces a `SetCopy` yet.
2. **Everyday pairs: 7 applied and 9 conflicts is accepted** (two-writers.md section 3 said 9 and 7). Row 16
   is a real conflict. Row 10 is a conservative "cannot tell"; a finer `size_uses` is built only if such
   conflicts get in the way. The vertex rows leave `size_uses`, if the conformance test agrees.
3. **The two rules of the combine stand:** a literal id that the other writer deleted conflicts, and the ids a
   turn creates itself are not counted as changed for its later statements. The final review checked both live.
4. **`all volumes` as a target set stays as it is.** The final review ran its three cases live: each either
   conflicts or gives the same state in both orders, so no update is lost.
5. **The effort guard of the interval solve is to be lowered.** At 2e10 steps it would trip only after an
   estimated 1.5 to 2 hours. The full BEAVRS deck uses 3.9e6 steps per search.

The near volumes, the limit kappa and the carried slits were put to the user: see F18.

## F18 (user, 2026-12-16): the two further interface changes for BEAVRS, and the scope of W6-10

The user agreed to items 1 and 2 (`face-sets.md` section 10, questions 1 to 3).

1. **Near volumes are merged by a gradual shift** (`CopyFit::Morph` in `sm-scheme-api`): each cap's nodes stay on
   their own curves, and `verify_copy` is loosened by a bounded `max_shift` along a morphed path only. The limit
   is kappa = 0.1: the distance between matched vertices is at most 0.1 of the shortest model edge at them, with
   no absolute floor.
2. **Carried slits** (`CopyFit::Morph.carried`): a slit that only one cap has is carried to the other, between
   matched vertices, for the 48 guide-tube volumes of the full deck. Which edges are carried is explicit.

Orchestrator decisions for W6-10, not put to the user or not answered by them:

3. Questions 4 to 6 of `face-sets.md` section 10 go as recommended there: volumes touched by a set copy stay out of
   instancing; a generation failure under `prism` stays an error that names the volume; one record is a set
   of faces to one face.
4. Order: face-set steps 2 to 6, one task per step, each ending in its named test of `face-sets.md` section 7; one
   set of layer heights per swept piece from the tip of step 4; small review items beside them. The order
   was proposed to the user, whose answer named only the interface changes.
5. The face-set tasks may edit `sm-scheme-api`, and step 6 also `sm-scheme-tri`, exactly as the design names. A
   plan that uses no set copy and no morph keeps its bytes and hashes.
6. The step that makes the sweep emit a `SetCopy` also widens what `mesh.run` declares it reads, with a
   conformance case and a narrowed declaration that must fail (F16 item 5).
7. A step whose end test does not pass is not passed by its reviewer, however good the part that landed is.

## F19 (user, 2026-12-17): the BEAVRS validity criterion stays, and stays red; layer heights are an option

W6-10 meshes the full BEAVRS deck (12,043 volumes, 30,639,096 wedges, conformal), but the mesh is not valid at
the default planarity 1e-6: 910,824 `geom.planar` findings, 1,306,402 after `mesh.preserve_volume`; none at 1e-3.
The W6-10 tasks had rewritten the mini-fixture test to accept that. The user's ruling:

1. **The criterion is not moved.** A criterion may change, but never in order to pass: the new one must be
   defended on its merits, as the correct criterion whatever the result at hand (user, 2026-12-17: "otherwise, we
   must face our failures and improve the code"). Nobody argued that 1e-3 is the right planarity for this mesh; it
   was the value the mesh met. So valid means valid at the default planarity. The gate is left red while the
   work is done; it is not made green by changing what it asks. In the tree: the test
   `beavrs_sweep::the_mini_beavrs_mesh_is_valid_at_the_default_planarity` asserts the criterion and fails; the CI
   job `beavrs-validity` runs it and is red, on pull requests and on main. The test carries `ignore` and has its
   own job only so that the gate still shows any other failure (orchestrator's choice of mechanism). The other
   mini-fixture test keeps its assertions (only `geom.planar` fires, no face off by 1e-3) as a bound on the
   defect, not as validity. Until the job is green, "merge only with CI green" reads: every check green but
   this one, which must fail on its own assertion and nothing else.
2. **Marks for layer heights on shared vertical edges** (`Requirements::edge_marks`, `GenCtx::edge_marks`, a closure
   pass over shared edges, marks in the `equal` curve scheme; `beavrs-quality.md` section 10.6) are allowed as an
   **option that can be picked or not**: off, a plan keeps its bytes. Whether a deck uses it is decided on the
   measured cost (layers added in pieces far from the cause).

Orchestrator record for W6-10 (F6 item 3, F18 item 5):

3. Additions to `sm-scheme-api` beyond the design's list stand: `MeshingProblem::set_copy`, `CopyClass.slits`,
   `SlitPos`, `SlitHold`, `SlitMap`, `face_slits`, `GenCtx::{set_keys, carried, carried_count, slit_map}`,
   `copy::edge_map_skipping`, `InstanceStats::excluded_face_sets`. All are skipped when empty, so old plans keep
   their bytes. To follow: `#[non_exhaustive]` on `SlitPos`, `SlitHold`, `CopyMember`, `CopyClass`; a defaulted
   `Scheme::takes_carried_cuts()` in place of the name list `CARRY_SCHEMES` (a sharpening: it takes another
   crate's scheme names out of the contract).
4. Level layers (F18 item 4) were not built in W6-10: blocked on item 2. Not passed (F18 item 7).
5. The effort guard is 5e8 steps (F17 item 5). The full deck now takes 10,393,466 steps per search, so the
   margin is about 48 times, not the 130 the rustdoc says: to be restated.

## F20 (user, 2026-12-18): W6-11, scope and rules

The user approved the scope. Decisions on how it is run are the orchestrator's.

1. **Scope, in priority order:** classify the planarity findings of the full BEAVRS deck by cause; make
   `mesh.preserve_volume` keep the quads next to a nested cap planar; level layers per swept piece through the
   optional edge marks (F19 item 2), with the added cells and solve steps measured on the mini fixture and on the
   full deck; options for the planarity of the gradual shift, brought to the user, not chosen by a task; the
   reviewers' leftovers of W6-10 (`w610-report.md` section 10), the cell estimate among them.
2. **Assertions (F19 item 1, binding for every task and reviewer).** A count that moves by design (cells, refused
   volumes, findings of a defect that became smaller) is restated with its cause. An assertion that is a criterion
   (validity, a tolerance, a quality bound, a margin) is never edited to fit a result: the task stops and reports
   the failure. A reviewer compares every changed assertion with the merge base; a criterion changed without an
   argument on its merits recorded in this file is a must-fix. The loose bounds of `beavrs_sweep.rs` (only
   `geom.planar`, none at 1e-3) may be tightened, never loosened.
3. **The red gate.** `beavrs-validity` is expected to fail on its own assertion, with `geom.planar` only. The combine
   runs the test itself and reports both counts against 37,801 and 50,367. If it passes, the `ignore` and the CI
   job are removed together; nothing else may be done to it.
4. **Delegations.** `sm-scheme-api`: the edge marks as `beavrs-quality.md` section 10.6 names them, and the tidy-ups
   of F19 item 3. `sm-scheme-curve`: marks in `equal`, a refusal in the other curve schemes. One task at a time
   writes `sm-scheme-api`.
5. **The level-layer option is off by default.** Off, every plan keeps its bytes and hashes. On, `mesh.run` reads
   farther (the closure over shared edges): its declaration is widened with a conformance case (F16 item 5).
6. **A task whose end test does not pass is not passed** (F18 item 7), for every task of this wave, a design
   returned in place of an implementation included.
7. **The effort guard.** Its rustdoc and test claim 100 to 130 times the largest search; the full deck now takes
   10,393,466 steps per search, 48 times below the guard. The claim is not restated to fit: the growth is
   measured and explained first, and the margin is then put to the user.


## F21 (orchestrator, 2026-12-19): W6-11, records of the combine

Records under F6 item 3 and F20; the open questions of the wave go to the user and are not decided here.

1. **Additions to the frozen crates** (`sm-scheme-api` only; list in `w611-report.md` section 10). TIDY: the
   follow-ups of F19 item 3, and `Scheme::takes_carried_cuts()` in place of the name list `CARRY_SCHEMES` (a
   sharpening: another crate's scheme names leave the contract). ESTIMATE: `Driver::estimate_cells_sized` beside
   `estimate_cells`, used by `check_budget` (inside its delegation: `estimate_cells` and what it calls). MARKS:
   the module `levels`, `Defaults.layers` and `layers_weight_floor`, `Scheme::level_columns` and
   `Scheme::honours_slabs` (defaulted), `Plan.levels`, `Origin::Levels`, `GenCtx::edge_slabs` and `edge_marks`.
2. **The marks are not the shape F19 item 2 and F20 item 4 named.** `beavrs-quality.md` section 10.6 asked for
   `Requirements::edge_marks` with node-index marks. The design step of the wave replaced it by slabs (a count per
   stretch between two heights), a closure over the plan's targets, and counts as `Fixed` rows; section 13 of that
   document gives the reasons. The purpose is the one the user approved (a height shared by the pieces on an
   edge, as an option); the shape is recorded here as built.
3. **The option cannot be switched on in this tree.** LAYERS did not pass (F20 item 6): no op sets
   `Defaults.layers` and no scheme returns level columns. The additions of item 1 are inert (skipped when empty,
   `Off` or `None`; every off plan keeps its bytes) and `mesh.run`'s declaration is not widened (F20 item 5
   applies when the switch is wired).
4. **The red gate's doc comment was edited by PLANAR**, against its task text. Kept, because the old text said
   the move warps the quads next to a nested cap, which is no longer true. The body, the `ignore` and both
   assertions are byte-identical to main (checked by the final reviewer and by the orchestrator). This is no
   precedent: a task does not touch that test.
5. **ESTIMATE wrote `crates/sm-mesher/src/plan_query.rs`**, outside its ownership (commit `382b5b3e`). Accepted:
   `mesh.plan` has to pass the size field for the sized estimate to reach the user. Open: `explain_plan` itself
   still fills the no-field figure, which `mesh.plan` overwrites; a next wave passes the field through.
6. **ESTIMATE's criterion as built.** The task's end test was 1.25 on each deck, never below, and a per-kind pin
   on the mini fixture. Measured: 1.165 (17x17), 1.152 (mini), 1.140 (full deck), never below on any row. The
   per-kind test asserts 1.25 on two representatives of a kind together, not per volume: one volume alone
   (Volume#220) is at 1.29. A per-volume 1.25 was not in the task; it is not claimed.
7. **SMALL is not merged, and its judge change needs an argument first.** Its branch makes the seeds 424242,
   31337 and 777777 pass by comparing the ids C creates and retires by kind and not literally in the conformance
   judge. That is a change of a criterion (F19 item 1): it goes to the user on its merits before the
   `Overlay::next_serial` accessor is added and the task is rerun.
8. **`shift-planarity.md` corrected at the combine** with the third review's two findings (the wording against
   Option 2c, and the sentence on 5c that contradicted section 5), since the user decides from that document.

## F22 (user, 2026-12-19): after W6-11

The user's decisions on the four questions of `w611-report.md`, and the scope of W6-12 that follows from them.

1. **The gradual shift: explore the second option**, wedges kept and their side faces judged by a twist angle
   (`shift-planarity.md` option 5c). Explore, not adopt: W6-12 writes the criterion and its argument on the merits
   (what the consumers need, independent of this mesh), measures it, and brings it to the user. The validator, the
   red gate and its CI job are not touched by a task; the criterion changes only by a later decision of the user
   (F19 item 1).
2. **Level layers wait for the shift.** The step is rerun on the fixed volume move once the shift is decided. Its
   end test (never worse on validity) stays as written.
3. **The effort guard keeps its value** (`DEFAULT_MAX_STEPS` 5e8). Its rustdoc and test are restated to the
   measured margin with its cause: 48 times the largest search of the full deck (10,393,466 steps; the component
   grew with the 2,311 volumes W6-10 made sweepable), about 275 s at the guard on c3-standard-8.
   The test (`sm-sizing/tests/it/dedup.rs`) asserted `DEFAULT_MAX_STEPS >= 100 * 3_901_223`, a margin over a search
   that is no longer the largest. It is replaced by the exact value (`== 500_000_000`), which is stronger than
   both old bounds and asserts what the user decided (the value); the margin is a measured fact in the rustdoc,
   not an assertion invented to fit 48 (orchestrator).
4. **The conformance judge of the two-writer test** compares the ids a command itself created and retired by kind
   and count, and the ids of the input state literally. Accepted on its merits: such ids are names the allocator
   gives, different between the two states compared, and created ids were already compared by kind; the
   behaviour compared is unchanged. With it, the accessor `Overlay::next_serial(&self) -> [u64; 3]` is added to
   `sm-topo-api` (a read of a `Copy` field; a sharpening, F6 item 3), delegated to the task that needs it.
5. **Delegations of W6-12 (orchestrator).** `sm-topo-api`: the accessor of item 4, to the two-writer task.
   `sm-scheme-api`: to the leftovers task, only a number carried beside the near-limit message (`note_near`) and a
   typed code beside `Infeasible.reason` if the type lives there; anything else is reported as a need.
6. **Exceptions for the reviewers of W6-12.** The two changes of items 3 and 4 are decided by the user and are
   not a must-fix under F20 item 2, exactly as written here and nothing beyond them.

## F23 (orchestrator, 2026-12-20): W6-12, records of the combine

1. **The twist exploration did not pass its review** (four rounds; F20 item 6 applies: it is not reported as a
   passed task). Its document `twist-criterion.md` and its harness are merged all the same, as the exploration
   F22 item 1 asked for, because the user decides from it: the fourth review's three must-fix items were small,
   the worker made them in `4fc437ca`, and the final reviewer read that commit in full, opened three sources,
   recomputed the thresholds and agreed with the conclusion. Two corrections of the final review are applied at
   the merge (VTK's two triangles do not enclose the same volume; OpenMC's limits on wedge meshes are in the
   one-page summary). No crate file, test, tolerance, validator rule or CI job is changed by it.
2. **Its conclusion is not a decision.** The document finds that the twist angle holds as a quality grade and
   not as a validity rule, and that validity of a warped wedge is two cell tests (the fan checks the validator
   has, and the sign of the Jacobian of the mapped element, which the validator does not test). The planarity
   criterion and the red gate stay as they are until the user decides (F19 item 1).
3. **Frozen-crate additions:** `sm-topo-api`, `Overlay::next_serial` only (F22 items 4 and 5). Nothing in
   `sm-scheme-api`.
4. **Assertions changed, both by F22:** the effort guard's test asserts the exact value 500,000,000; the
   conformance judge compares ids a command created and retired itself by kind and count. Nothing else.
5. **Open, for a next wave:** a typed code on `Infeasible` (needs `sm-scheme-api` and `sm-sizing` together); the
   estimate drops `Target::Group` volumes (no production op creates a group today); the near-limit refusal still
   matched by its text at `scheme.rs:185`; the warning of `preserve_volume` counts visits, not nodes.

## F24 (user, 2026-12-20): two validity criteria, and BEAVRS is judged by "sound"

The user read `twist-criterion.md` and the questions of its section C.2. Their words: "both seem like valid
criteria to me"; "for this particular case, we can pick the one that is most suitable". They then agreed to the
plan below ("yes. that is fine for me"). This is a decision under F19 item 1: the criterion changes on an argument
about what is correct, made by the user, and not because a mesh passes.

1. **Two named validity criteria, selectable by the project** (a project setting, with a per-call override on
   `mesh.validate`). The default is `flat`.
   - `flat`: as before, every face planar within the planarity tolerance (default `1e-6`), plus the checks below.
   - `sound`: for the quad faces of wedge and hex cells, planarity is not a validity rule. The cell must pass the
     fan checks the validator already runs (V1: `GeomVolume`, `GeomSideTet`, `GeomNormal`) and the Jacobian-sign
     test of the mapped element (V2). `geom.planar` on those quads is still counted and reported, as information,
     at the same tolerance. Faces of every other cell kind stay under the planarity rule. The surface of record
     of a warped quad stays the vertex-mean fan (`FAN_VERTEX_MEAN_V1`); the tracker is not changed.
2. **The Jacobian-sign test V2 is added to the validator under both criteria** (C.2 question 7): it is what
   mapped-element readers refuse on, and the validator did not test it. If it fires on a mesh that is pinned or in
   the intake, that is an intake flip under F4 item 3: listed for the user, never blessed silently.
3. **Grades.** The twist is a quality grade, not a validity rule. The Transport profile's ratified limits (flatness
   warn 0.9999, fail 0.999; 2.29 and 7.24 degrees on the model quad) stay as they are; 25.84 degrees (libMesh's
   WARP 0.9) is the general grade. No limit is changed.
4. **BEAVRS is judged by `sound`.** The reason given to the user and accepted: the gradual shift twists the side
   faces of the wedges by design; `flat` can then only be met by splitting those faces, which measured worse for
   the consumers (34,048 folded cells, a cell kind libMesh refuses; `shift-planarity.md` section 5); under `sound`
   no cell of 30.6 million folds and the worst twist is 1.14 degrees.
5. **The red gate is restated, by this decision only.** `the_mini_beavrs_mesh_is_valid_at_the_default_planarity`
   becomes a test that is not ignored and asserts: valid under `sound` before and after the volume move, with no
   finding of any error code; the Transport profile grades no face Warn or Fail on flatness; and the `geom.planar`
   information count is a pin (37,801 before and after the move on the mini fixture) that a change may lower with
   a named cause and must not raise without one. A second assertion keeps the `flat` verdict visible: under `flat`
   the mesh is not valid, with `geom.planar` as the only code. The CI job `beavrs-validity` is removed with the
   `ignore`, as its own comment says. From then on a merge needs every check green.
6. **The even spread** (Option 1 of `shift-planarity.md`; `twist-criterion.md` C.2 question 6) follows as the
   default of the gradual shift, to widen the margin to the Transport warn from about 2 times to about 10 times.
   It moves the hashes of meshes with near volumes and raises the planarity information count (77,223 measured on
   the mini): both are restated with this cause. It must not make any other quality metric or the cell count
   worse; if it does, it is left out and reported.
7. **Delegations for W6-13 (F6):** in `sm-mesh-api`, one new `ViolationCode` for V2 and its check inside
   `validate_geometry` (FOLD), nothing else; the criterion itself lives in `sm-diag` (severity of `geom.planar`),
   not in the contract. If the query context cannot reach the project setting, one additive accessor in
   `sm-op-api`, reported with its signature (CRIT). The CI job removal in `.github/workflows` (GATE).
8. **Open, for the user (not decided here):** level layers (tag `archive/w611-layers`). F22 item 2 says that
   step is rerun with its end test unchanged, and that test counts `geom.planar` findings, which level layers
   raise by 274 on the full deck. Whether that test should be read under `sound` (the count as information) is a
   criterion question the user has not been asked. Until they answer, F22 item 2 stands as written.
9. **What is the user's and what is the orchestrator's working-out.** The user's: both criteria are legitimate;
   the suitable one is picked per case; BEAVRS is judged by `sound`; the red check is changed to assert it with
   the flatness count kept as a pinned report; the fold test is added; the twist is graded against the ratified
   transport limits; the even spread follows. The orchestrator's, open to correction: the per-call override of
   the project setting; the second assertion that keeps the `flat` verdict visible; reading "graded against the
   transport limits" as "the Transport profile grades no face Warn or Fail on flatness" (measured before this
   wave: smallest flatness 0.999975 on both decks, against the warn limit 0.9999); the never-worse conditions of
   item 6; and the split of V2: the wedge test first, the hex test as its own task, and until the hex test is
   merged `sound` treats only the quads of wedges as information and keeps hex quads under the planarity rule,
   which is the stricter side.

## F25 (user and orchestrator, 2026-12-21): W6-13 is held for the tracker; records of its combine

1. **The user's decisions** (asked after W6-13; their answer: "Yes. Let's do that."):
   - PR #47 is held. The tracker defect the audit found (`w613-audit.md` section 2a: lines that graze the centre
     of a warped face are lost) is fixed on top of it, so that the BEAVRS check turns green on main only together
     with a tracker that is safe on that mesh. The acceptance check `w613-audit/graze_accept.rs` is the gate of
     that fix and is not weakened.
   - The contract change the fix needs is approved as a sharpening (F6 item 3): "entered through face F" is not a
     well-defined state on a warped face, so the state also records the fan triangle. Delegated for W6-14: whatever
     carrying the entry triangle requires in `sm-rt-api` and `sm-rt-capi`, additive, each item listed in the
     task's report. Known sites: `TrackState` (field, constructor, documentation), `Located` (it feeds the
     state in `segments.rs` and `tracker.rs`), the default methods of `tracker.rs` that set or read
     `entered_via`, `segments.rs`, `stub.rs`; in `sm-rt-capi` the mirrored field appended to `SmrtState`, the
     headers, the Fortran module, `types.rs`, `convert.rs`, the layout test, `DESIGN.md` and the ABI version.
     The C state is allocated by the caller, so a larger `SmrtState` breaks binaries built against the old
     header: the version changes as the header's rule says and the report says what an old client meets.
     What is recorded is decided by the property, not by the name: one crossing for each geometric crossing of
     the fan surface, the same from both cells. If one triangle index does not give that (at the apex and on a
     spoke several triangles meet), the task stops and reports the exact need, and the orchestrator decides
     whether it is still the change approved here.
   - Also delegated (orchestrator, F6): the rule that says which `geom.planar` findings are information under
     `sound` (`is_sound_planar` in `sm-diag`) moves to `sm-mesh-api` next to `jacobian_test_covers`, as one
     public function, so that `sm-poly` can ask the same rule without a copy. No behaviour changes.
   - The even spread stays off. It failed a never-worse condition (Transport `edge_ratio` Fail +5 on the mini,
     +100 on the deck); the condition is not restated to let it pass.
2. **Orchestrator's records of the W6-13 combine:**
   - Frozen-crate additions accepted, all additive: `sm-mesh-api` `ViolationCode::GeomJacobian`,
     `jacobian_test_covers`, `wedge_jacobian_positive`, `JacobianStatus`, `hex_jacobian_status`,
     `hex_jacobian_positive`, `HEX_JAC_DEPTH`, `HEX_JAC_GRACE`, `HEX_JAC_BOXES` and their re-exports (beyond the
     letter of F24 item 7; the criterion and the hex task use them); `sm-op-api` `QueryCtx::setting`,
     `QueryCtx::with_settings`, `Engine::run_query_with_settings` (F24 item 7).
   - A test input changed, accepted: `validate_hash::geometry_checks_report_volume_and_planarity` and its copy in
     `sm-mesh`. The old hex was degenerate (Jacobian zero at a corner, checked in exact arithmetic by the
     reviewer) and now asserts `geom.jacobian`; the planarity, tolerance and volume assertions are unchanged and
     run on a cell that is not degenerate. No assertion is weaker.
   - The BEAVRS gate is restated exactly as F24 item 5 says; `PLANAR_INFORMATION` stays 37,801.
   - Census: three `golden-reviewed` rows of the `sm-diag` schema goldens moved, cause: the parameter `criterion`,
     the field `information` and the severity `info`.
3. **Open after W6-13, taken into W6-14 where small:** `sm-poly` `MeshAgglomerate` judges by `flat`; the setting
   `validity` is not replayed by an exported script; `smesh validate` has no criterion flag and does not name the
   criterion; the full-deck timing of the fold test has two rounds on c3d. Left open: OpenFOAM
   `split_warped_faces` on sound meshes; the two planarity measures (tracker and validator); higher-order cells
   in the Jacobian test; F24 item 8.

## F26 (orchestrator, 2026-12-21): W6-14 stopped on the tracker; nothing in the tracker contract changed

1. **The tracker is not fixed and PR #47 stays held (F25 item 1).** The tracker task stopped at its designed
   stop, with no library code written. Measured in exact arithmetic (`w614-track.md` section 2): with the
   entered fan triangle recorded, 205 to 248 of about 3,700 grazing lines per case still end in the wrong cell.
   The cause is not a missing index: each step rebuilds the line from a rounded point, and the rebuilt line can
   lie on the other side of the warped surface.
2. **No contract change was made, and none is approved beyond F25.** The task's proposal (a "flight line" in
   the state: eight doubles and one word, `SMRT_ABI_VERSION` 10200 to 20000) is not the change the user
   approved, and its own document says the property is not established (two parts open: the order of events
   across faces along the perturbed line, and exact parameters for near-tangent triangles). The delegation of
   F25 item 1 for `sm-rt-api` and `sm-rt-capi` was not used and does not extend to this proposal. It goes to
   the user.
3. **Kept:** `w614-track.md` and `w614-track/` (the exact-arithmetic scripts, and the final reviewer's grazing
   lines `rv_graze.rs` with its log) as the starting point of the next tracker task. The document is a
   proposal, not a rule in force.
4. **Accepted from the leftovers task:** `sm-mesh-api::is_sound_planar` (moved unchanged from `sm-diag`, F25);
   files outside its ownership: `w613-fold/run.sh` (comment), `w610-beavrs/full.rs`, `w613-audit.md`, `w613.md`.
   The spread 20.822 to 20.845 s in `w613.md` was checked against the log of job
   `20261220-220218-w614-smalls-fold` (round 0, 20.820 s, is the warm-up and is not counted).
5. **Open, to fix before PR #47 merges:** a script exported from a `flat` project and run on a project set to
   `sound` is judged by `sound` (no header line means "leave as is", it should mean `flat`); `smesh run` writes
   the validity setting before the script is parsed, so a failing script leaves the project switched; a project
   that `run` creates starts `flat` whatever the header says; `crates/sm-cli/DESIGN.md` does not name the
   criterion flag. Also open: nothing refuses an old C client once `SmrtState` grows (a size or version check in
   an entry point is the orchestrator's to design with the next tracker task); grazing lines have not been run
   on the mini BEAVRS mesh, so the size of the defect on the real mesh is unknown.

## F27 (user, 2026-12-21): the tracker's grazing defect becomes a red gate; PR #47 merges with it

1. **The hold of F25 item 1 is lifted (user).** PR #47 merges once the replay defects of F26 item 5 are fixed
   and every other check is green. The grazing defect is on main already and the PR does not make it worse.
2. **The grazing test is a red gate (user; F19 item 1 applies).** `docs/design/w6/w613-audit/graze_accept.rs`
   moves into `crates/sm-rt/tests/it/` with its cases and bounds exactly as written, ignored in the ordinary
   run and run by its own CI job `tracker-grazing`, which is red and blocking until the tracker is fixed in a
   later wave. Its criterion is not moved. When it passes, the `ignore` and the job are removed together.
   Delegated for this (orchestrator, F6): `.github/workflows/ci.yml`, that one job.
3. **Next, before any contract request (user agreed to the orchestrator's proposal):** (a) the size of the
   defect on the mini BEAVRS mesh is measured with the tracker as it is; (b) the flight-line rule of
   `w614-track.md` is built as an executable prototype and must lose no line on the hard cases; (c) a second
   candidate is tested: for tracking only, a cell with a non-planar face is cut into tetrahedra about its
   centre, so that the tracker walks only cells with flat faces. No crate and no contract changes in (a) to
   (c). Only a candidate that passes comes back to the user, with the exact state fields it needs and a check
   that refuses a C client built against an older header.

## F28 (orchestrator, 2026-12-22): records of W6-15

1. **PR #47 merged (main `0396a207`) as F27 says:** every check green except `tracker-grazing`, red on the
   grazing test's own assertion. The exit-cap job on the PR tip was queued behind other projects at merge time;
   the merge rested on its pass at `e922380e` (no mesher or tracker code changed after it). It ran later and
   passed with the same hashes and estimate (job `20261221-204752-w615-combine-exitcaps`).
2. **Size of the defect on the mini BEAVRS mesh** (`w615-beavrs-graze.md`): 19,009 of 459,200 lines grazing at
   a tilt of 1e-6 are lost on non-planar faces, 0 on the planar control; 0 of 2,000,000 ordinary rays. Lattice
   lines along the axes were not run.
3. **Neither candidate for the fix passes F27 item 3 yet, and no contract request is made**
   (`w615-proto-report.md`). The flight line as proposed in W6-14 fails; a repaired rule loses no line of
   419,987 on the constructed geometries, but loses rays that start on a boundary face of the mesh, is not
   compiled and has no timing. The cut removes the warp defect in the real tracker at no measured cost in time
   (memory 1.68 times) but adds losses near the new centre vertex, and shows that today's tracker also loses
   lines near edges of ordinary tetrahedral meshes (484 of 46,320 on the control). Both would grow `SmrtState`.
4. **Open from the merge run:** the restore of the validity setting after a failed run is silent; a header with
   an unknown value is ignored without a note; a doc comment in `graze_accept.rs` still says the file lives in
   the harness folder.

## F29 (user, 2026-12-22): the next step on the tracker; still no contract change

1. **The flight-line rule is carried forward (user, on the orchestrator's recommendation), with no contract or
   library change yet:** (a) the rule gets its case for a start on a boundary face, for entry from outside and
   for the restart after a reflection, and must then lose no line on the audit lines, on the model of the
   grazing gate's cases and on the full run; (b) the rule is compiled as a prototype that lives in the test
   tree only and is run on the mini BEAVRS mesh with the line sets of the cut task; (c) it is timed against
   today's tracker; (d) the check that refuses a C client built against an older header is designed
   (orchestrator's design, F26 item 5); (e) lattice lines along the axes are run on the mini BEAVRS mesh with
   the tracker as it is.
2. **The losses of today's tracker near edges of ordinary tetrahedral meshes are a separate task (user).** It
   first finds out whether they have the same cause as the warp defect (the line rebuilt from a rounded point
   at every step). If they do, one fix may cover both.
3. **Accepted in principle, conditional on the timing of 1c (user):** in a mesh that has any non-planar face,
   every cell runs the flight rule, the flat ones too, so their results are no longer bit-identical to today's
   and they lose their fast exit. Meshes whose faces are all planar are not affected.
4. **The cut is not built now.** Its harness stays as the test bed of the flight prototype.

## F30 (orchestrator, 2026-12-23): records of W6-16; nothing decided here

1. **PR #49 merged (main `71e9ce1a`).** Checks green except `tracker-grazing`, red on its own assertion (F27).
   ABI and SMALL passed their reviews. BOUND, RUST, EDGE and LATT ran out of review rounds: their documents and
   harnesses are merged because they change no crate file, and **no reviewer has accepted their last version**.
   No tracker code and no contract changed.
2. **F29 item 1a.** The three sets the ruling names show 0 failures of the flight-line rule (audit lines 0 of
   1,728; gate model 0 of 32; full run 0 of 420,196). On the boundary kinds the wave added, 57,399 of 619,814
   lines fail with no error (today's rule: 180,426). The rule is not ready to be built.
3. **The line the rule walks.** The prototype walks `(o, fl(o + d))`. The final reviewer changed the Python
   model to walk the true ray `(o, d)`: on 28,693 lines, 843 fail against 4,440, the largest chord error from
   a start 3e6 away falls from 2.5e-3 to 4.5e-10, and no state field changes. It is not compiled. The script
   and its outputs are saved in `w616-final/` (they existed only in a scratch folder).
4. **Timing (F29 item 3; the user's decision, no threshold set).** Prototype over today's tracker on the mini
   BEAVRS mesh, c3-standard-8, one thread: 2.25 through warped faces, 3.32 from random points, 3.55 in flat
   cells (3.75 and 3.97 in two other jobs). The prototype has no precomputed face data and no flat-cell path.
5. **Near-edge losses on flat tetrahedral meshes (F29 item 2).** Not the warp defect's cause. Two causes: the
   start picks a cell the ray never crosses, and the exit skips a face that is the true exit. The flight rule
   as ruled does not run on flat meshes. Ordinary rays are lost once cells are a few hundred `tol` across.
6. **Lattice rays (F29 item 1e).** Today's tracker loses 99.7% of horizontal tracks lying in z = 40.52 traced
   from a box face, 56% and 66% of plot rows at x = 0 in two height bands, and books up to 388 cm in a wrong
   cell on rays that return no error. The straightened mesh loses none. Whether the rule cures them is not
   tested. The review's sets behind sections 4.1 and 4.13 of `w616-lattice.md` are saved in
   `w616-lattice-review/` (not yet ported into `lattice.rs`).
7. **Old-client check (F29 item 1d), design only.** The 18 struct-taking entry points plus `smrt_open` and
   `smrt_ctx_new` are exported as `<name>_abi2`; the header and the Fortran module map the documented names;
   the 20 old symbols print a message and abort. Not approved; it lands with the tracker change, if any.
8. **A range error in two harness files.** `SplitMix64::unit()` of `sm_testkit::surf3` is in [-1, 1).
   `w615-cut/mini.rs` (seeded generic rays; copied into `w616-flight-rs/s5.rs`) and `w615-cut/slanted.rs`
   (jitter of the Kuhn control) use it as if in [0, 1). Affected: the cut's "generic rays" set (7,040
   intervals, 0 lost) and the time ratios 1.016 and 0.984 measured on it, the ratio 2.44 of W6-16 on the same
   set, and the jitter amplitude of the control. That set is skewed (about half its picks fall on one face and
   many directions are vertical), so those figures describe that sample only. Not affected, by reading the
   code: the grazing sets, and the 2,000,000 ordinary rays of `beavrs_graze.rs` and of stage 3o, which rescale
   the value. The files are not edited yet.
9. **Open for the user:** the ten questions of `w616-report.md` section 9, and whether the near-edge and the
   lattice losses get red gates in CI as the grazing losses did (their tests live under `docs/` today).

