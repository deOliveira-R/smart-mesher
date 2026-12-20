# W6-12 LEFT: leftovers of W6-11 (section 12 of `w611-report.md`; rulings F21, F22)

Items 1 to 4 done, item 5 open (it needs a producer outside this task's ownership). Commits on `w612/LEFT-1` and `w612/LEFT-2` (tip `bdd09ae2`).

## 1. The effort guard (F22 item 3)

`DEFAULT_MAX_STEPS` keeps 500_000_000. Rustdoc restated to the measured margin: 48 times the full deck's
largest search (10,393,466 steps; 52 times the mini fixture's 9,529,479), about 275 s at the guard on
c3-standard-8 (1.8 million steps a second); the search grew from 3,901,223 steps because W6-10 made 2,311 more
volumes sweepable (face-sets.md 7e). Old text: "about 130 times the largest search of any deck measured so far
(3.9 million steps on the full BEAVRS deck, 3.3 million on its 3x3 fixture ...) ... two to three minutes on a c3
machine (c3-standard-8, about 3 million steps a second)". The full-deck run of this task prints the search again:
`iia: search of 3019 variables, 1441 rows: 10393466 steps (guard 500000000)`.

Test: the two const assertions (`>= 100 * 3_901_223`, `< 1_000_000_000`) are replaced by
`assert_eq!(DEFAULT_MAX_STEPS, 500_000_000)` (renamed `the_default_effort_guard_is_five_hundred_million_steps`);
the line on `IiaSolver::default()` stays. Nothing else changed.

## 2. `explain_plan` takes the size field

`explain_plan(plan, view, mesh, size: Option<&dyn SizeField>)`: the `will_run` estimate of a volume run uses
`Driver::estimate_cells_sized` with the field, so every caller gets the sized estimate; `mesh.plan` no longer
overwrites it (it uses the unrounded estimate for the budget check, as before). The signature of a public function
changed (no other caller in the workspace, only the re-export). Test `plan_explain::explain_plan_with_the_field_is_the_estimate_of_mesh_plan`
(`ref_pin_h2`, thickness field, prism route): `mesh.plan` 9,651, `explain_plan` with the field 9,651, without it 21,056
(the field is what makes the difference, so the test can fail). The stored plan of a run is not byte-equal to a fresh
plan (its `plan_hash` differs: records of the run), so the test compares the estimates, not the hashes.

## 3. `mesh.preserve_volume`: blocked columns and conflicts

* A warning `preserve_volume.columns` in the diagnostics of the op, when `blocked` or `conflicts` is above 0: both
  counts and the first five nodes (mesh vertex indices) of each. Not a refusal: a node on a model curve, vertex or
  wall must not leave it (blocked), and a node reached from two displacements takes the first one; the op already
  refuses a move that inverts a cell, every volume is kept by the cap polygons, and `validate` judges the planarity
  of the result. A refusal would stop meshes whose only fault is a quad `validate` will name anyway. The JSON report
  is unchanged (the nodes are not serialised).
* Test on a constructed case (`planar_move::a_blocked_column_is_a_warning_naming_the_count_and_the_first_nodes`): a
  cylinder of radius 0.5 between two bricks of side 1.0 (tangent to the circle): the columns of the tangent nodes run
  up the brick walls and are blocked (2 nodes, 71 and 90 in that mesh); the wide stack (side 3.0) has none and no
  warning. A unit test covers the text (`volfit::tests`).
* Typed errors: a mesh of 2^32 - 2 vertices or more, or a column graph with more than 2^32 - 1 adjacency entries, is
  `mesh.preserve_volume: ... do not fit the 32-bit column graph` and not a truncating `as u32`.
* `ColumnGraph` restricted to the cells that touch claimed nodes: NOT done, and it cannot be done bit-identically
  that simply. A column runs from a claimed node through the unclaimed nodes above it (every cell of the stack), so
  the cells that touch claimed nodes are only the first layer of each column; the rest is reached by walking.
  Restricting needs a lazy graph built along the walk. Cost today, measured on the full deck: `preserve_volume`
  takes 29.2 s in all (graph, walk, move, checks) on c3d-highmem-8, against 143 s of a `validate` and 202 s of the
  run, so the graph is not worth the risk.
* Harness: `docs/design/w6/w610-beavrs/full.rs` applies the op directly and prints
  `W610|preserve|blocked|N|conflicts|M` (from the warning; 0 and 0 when there is none) and the warning text.

**Measured on the full deck** (job `20261219-233344-w612-left-fulldeck`, `FULLCAP=6000 bash docs/design/w6/w610-beavrs/full.sh`,
c3d-highmem-8, 22 min): `W610|preserve|blocked|0|conflicts|0`. No column of the full deck is blocked or in conflict,
so the planar defect of the deck (910,824 `geom.planar` findings, the same before and after the move) does not come
from `hang_columns`. 30,639,096 cells, 15,620,908 vertices; volumes of every material to 1e-12 of CAD; 0 non-conformal faces.

## 4. `note_near`

`SweepError` has two new variants: `NearBeyondLimit { delta, limit, message }` and `NearAmbiguous(String)`
(the enum is `non_exhaustive`). `discover` builds them (`SweepError::near_beyond_limit` formats the message from the
same two numbers, so they cannot disagree); the message text is byte-identical to the old one, including the rewrap
for a finer set against a coarse face. `note_near` ranks by `delta / limit` and no longer parses English. Tests:
`near_tests::the_closest_pair_beyond_the_limit_is_the_one_kept` (as before, over typed errors; an unrelated
`NoColumns` is not kept even when it says "near limit") and
`near_tests::the_numbers_beside_the_message_are_the_numbers_in_it` (fails when the two disagree). No change in
`sm-scheme-api` was needed.

## 5. `refusal_code`: OPEN, needs a producer outside this task

The type lives in `sm-scheme-api` (`Infeasible`, `error.rs`), delegated by F22 item 5, but a typed code is useless
until the producer sets it, and the producer is `sm-sizing` (`iia.rs`, two places), outside this task's ownership
(rustdoc of `DEFAULT_MAX_STEPS` only). Nothing was added. The exact need, a small additive change:

1. `sm-scheme-api/src/error.rs`: `Infeasible` gains `#[serde(default, skip_serializing_if = "Option::is_none")] pub code: Option<String>`
   (`None` in `Infeasible::new`, so the serialisation of every existing value is unchanged) and
   `pub fn with_code(mut self, code: &str) -> Self`.
2. `sm-scheme-api/src/planner.rs` line 418: `inf.code.as_deref().or_else(|| refusal_code(&inf.reason)).is_some()`
   (keep the prefix parse as the fallback for producers that do not set it).
3. `sm-sizing/src/iia.rs`: the two refusals at `CODE_EFFORT` (about line 2252) and `CODE_NODE_BUDGET` (about line 2355)
   add `.with_code(CODE_EFFORT)` / `.with_code(CODE_NODE_BUDGET)` and keep the message text.
4. A test in `sm-scheme-api` that a solver refusal with the code and a reason that does not start with it is not
   a proof of infeasibility.

## Pins and global rows

No pin of any crate moved. Expected to move: none. Hashes: no test pins the 17x17 or the mini fixture hashes (`milestone_w6_exit` compares 1 thread with N and
`beavrs_sweep`'s determinism test compares runs; neither asserts a fixed value), so `downstream` does not check them.
Measured by the reviewer, job 20261220-003457-w612-left-rev-exitcaps (c3-standard-8, Xeon 8481C, tree 4b2cf5cf), 3
rounds, default pool and 1 thread: 17x17 final hashes `5f5845765a12fe83 c756d7e30cfdff37`, estimate 4,112,210, all
equal. The mini fixture hashes (`f167e544e1d512bf d2143661b23abd92`) were NOT measured. Why this tree cannot move
them: the changes touch the effort guard's rustdoc and test only, `explain_plan` (no caller in the plan path),
`mesh.preserve_volume`'s report (a warning, no change of the op's output) and which near-limit refusal message
`note_near` keeps (ranking by the carried numbers; ties still keep the first). This is an argument, not a measurement.
