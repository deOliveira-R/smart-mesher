# W6-11 ESTIMATE: the cell estimate against the cells generated

Task: the plan's cell estimate was 2.2 to 2.5 times the cells of the BEAVRS decks, and below the cells
for 90 of 359 swept volumes of the 3x3 fixture (264 of 1131 on the 17x17). The budget (1e8) refuses
on the estimate. Everything below was measured in cloud jobs (job ids at the end); the harness is
`docs/design/w6/w611-estimate/` (`measure.sh`, `measure.rs`, `trace.patch`, `mktrace.py`).

## Result

| deck | cells | estimate before | ratio | estimate now | ratio | volumes below their cells (before, now) |
|---|---|---|---|---|---|---|
| 3x3 fixture (371 volumes) | 1,008,957 | 2,292,469 | 2.27 | 1,162,793 | 1.152 | 90 (of the 359 swept), 0 |
| 17x17 assembly (1131) | 3,531,240 | 7,619,869 | 2.16 | 4,112,210 | 1.165 | 264, 0 |
| full BEAVRS (12,043) | 30,639,096 | 75,462,396 | 2.46 | 34,929,545 | 1.140 | not measured per volume, 0 |

End test: within 1.25 on the three decks: met (1.14 to 1.17). Never below: met per plan and per
volume on all three (smallest volume ratio 1.0, the volumes of a `map` source that are exact; largest
1.47 on the 3x3 and the full deck, 1.57 on the 17x17). Mesh hashes: unchanged (the estimate does not
enter the meshing; cells 1,008,957, 3,531,240 and 30,639,096 as before). The plan hash does not
contain the estimate (`plan_hash` is the FNV of the serialized `Plan`; `estimated_cells` is a field of
the report next to it), so no plan hash moves.

IMPORTANT, what the combine must know: the figures above are what `mesh.plan` prints **only with the
commit "mesh.plan prints the estimate with the size field of the plan", which edits
`crates/sm-mesher/src/plan_query.rs`** (outside this task's ownership, kept as its own commit; the tests
of this task need it). The estimate needs the size field, which only the caller has
(`Driver::estimate_cells_sized`). Without that commit `mesh.plan` calls `explain_plan`, which has no
field, and prints the field-free estimate: 2,246,355 (mini, 2.23x) and 8,396,026 (17x17, 2.38x),
never below the cells but higher than before, because of `TRI_FILL` 1.5 and the Euler floor. The
budget check inside the driver (`check_budget`) does use the field of the planning run, so what
`mesh.run` refuses on is the field estimate in any case. Alternatives to the plan_query commit: give
`explain_plan` a field argument (public API of `sm-mesher`), or store the field in the `Plan`
(a `#[serde(skip)]` member, a change to the frozen `Plan`); I took the smallest.

## Where the factor came from

Measured per face and per volume on the 3x3 fixture and the 17x17 (the trace of `SM_EST_TRACE`:
the estimate of each source face, its planned boundary, and the number of triangles the mesh put on
that topology face), then on the full deck.

What the estimate knows at plan time: every boundary node (the interval counts are solved), the
polygon through them (area, perimeter), the layer count of every sweep, which faces are copies or
assemblies of which. A sweep's cells are `source cells x layers` exactly; the layers were never the
error. What it does not know: the interior nodes the triangle mesher adds. A triangulation of a
polygon with `L - 1` holes, `n` boundary nodes and `i` interior nodes has `n + 2 L - 4 + 2 i`
triangles, so `i` is the whole unknown, and it depends on the size field and on the mesher.

| term | before | cause | effect |
|---|---|---|---|
| interior density | `4/sqrt3 area / h^2` with `h` the mean planned **boundary** spacing | the thickness field coarsens inward (`h_max` 0.65 against 0.034 at the circle); a disc of 89 boundary nodes has 443 triangles, the formula says 1,455 (3.3x) | 17x17: the 289 single-loop faces are 3.0x, times 10 layers, 3.5 M of the 4.1 M excess |
| fill factor | `TRI_FILL` 1.4 on the boundary formula | a safety factor on a formula that was already 1.1 to 3x high | ring faces (two loops) 1.26x |
| nested caps | a source whose own vertices carry no linking edge made the whole sweep take the cube-of-the-mean rule | 12 of 371 volumes of the 3x3 (528 of 12,043 of the full deck) estimated 24 times high | 3x3: 341,281 estimated against 14,376 cells, a quarter of the excess; full deck: 15.0 M against 0.63 M |
| thin rings | no boundary term for triangles ("Euler: no boundary term") | a ring of width about `h` has `n + 2` triangles and no interior node: the formula gave 0.3 of them | the volumes below their cells (90 on the 3x3, 264 on the 17x17, 0.30 to 0.40 of the cells) |
| assembled caps | the face was estimated from its own outer boundary | a face assembled by a set copy holds the content of its sources (1,198 triangles for a disc estimated at 367) | volumes with assembled caps below their cells |

## What changed (`Driver::estimate_cells` and what it calls, `crates/sm-scheme-api/src/driver.rs`)

- `estimate_cells_sized(plan, view, targets, size)`; `estimate_cells` is it with `None`. `check_budget`
  passes the field of the planning run (`Driver::size`, else the built-in field of `plan.sizing`).
- The interior density is the mean of `h(p)^-2` over the face (16 x 16 points of the bounding box of the
  planned polygon, even-odd rule, planar faces only) with `h(p)` = the field limited by the growth from the
  planned boundary (`h_b + 0.5 d`, `d` the distance to the nearest boundary point) and never denser than
  the planned boundary spacing (`min` with `1/h_b^2`). The field is sampled once per distinct root face.
- Triangle faces: `max(TRI_FILL * 4/sqrt3 * area * mean(h^-2), nodes + 2 loops - 4)`; the second term is
  exact. `TRI_FILL` 1.5 (was 1.4): the largest ratio of cells over the field integral on the faces of the
  three decks is 1.46 (rings of two loops of 160 nodes, 316 to 320 triangles on a floor of 160); the
  margin is 2.7 %. It is a measured upper end, like the 1.4 before it, not a fit to pass.
- Copies take the estimate of their class root; a face assembled by a set copy takes the sum of its
  sources (`ASSEMBLY_DEPTH` guards a malformed plan).
- One axial count for all the sources of a sweep (every column of a sweep has the same count).
- Quads (`pave`, `ogrid`) keep their density factors; only the field's coarsening lowers their
  interior density (never raises it above the boundary one). An earlier version that also let a finer
  field raise it took `pin deck thickness hex` to 3.38 against its limit 2.5 and `brick-hole default 0.5`
  to 2.94: a criterion, so the change was dropped, not the limit moved.
- Tets and the cube rule: unchanged.

Cost: the thickness field is the expensive part (about 280 us a point); 256 points per distinct root
face. On the full deck the plan stage was 715 to 789 s on c3d-highmem-8 against 707.7 s in W6-10
(different jobs on spot machines; not a controlled timing, the estimate is called three times per plan).
A first version with 32 x 32 points and no root memo added 100 s on the 3x3 fixture; that is why the
grid is 16 and copies are resolved to their root.

## Tests

- `crates/sm-scheme-api/tests/it/estimate.rs`: `a_size_field_lowers_the_interior_density_of_a_paved_source`
  (analytic: a field equal to the planned spacing changes nothing; a finer field changes nothing; a
  coarser field falls between the boundary density and the all-coarse bound).
- `crates/sm-mesher/tests/it/estimate_volumes.rs` (new, reworked after the Opus review): the 3x3
  fixture, plan of all 371 volumes against its mesh (never below, within 1.25: criteria). The kinds
  are the roles of the **source** faces of each sweep (`params.source` of the plan), the faces the
  estimate counts, with a copy read as its root: `assembled` (a source is assembled by a set copy, or
  copies such a face: the term "face = sum of its sources"), `own` (no assembled source, one meshed by
  its own scheme: the density and Euler-floor terms), `copy` (every source copies a non-assembled root).
  Target faces do not decide a kind (the estimate never counts them). Two representatives per kind
  (lowest id, then most cells; a repeat of numbers already kept is skipped), each planned in a fresh
  session and meshed: alone when the volume has its kind alone, else with one partner (the owner of a
  copied root, else a face-adjacent volume; the lowest id that gives the kind), and the test asserts
  that the volume has the kind in that plan, so the assembly is really in the plan. Rows are
  `(volume, volumes planned, estimate, cells)` of that plan (the script API gives no per-volume
  estimate): assembled 434 (with a partner): 2,956/2,464 and 392: 3,063/2,556; copy 849: 16,343/14,640
  and 912: 10,805/7,720 (each with a partner); own 220: 535/416 and 527: 34,304/29,367 (alone). Kinds
  in the plan of all: 89 assembled (142,149 cells), 208 copy (366,493), 74 own (500,315). Criteria
  asserted: never below for the plan and for every row; at most 1.25 for the plan and for the rows of
  each kind together (assembled 1.199, copy 1.214, own 1.170; the plan 1.152). There is no per-volume
  1.25 (Volume#220 is at 1.29). The plan pins are 1,162,793 and 1,008,957.
  **This test pins counts and plans with threads: it belongs in `tools/ci/onethread.txt`** (the combine
  edits that file).

## Pins that move (old to new, cause)

| where | old | new | cause |
|---|---|---|---|
| exit test print `estimated` 17x17 (`sm-cli`, `milestone_w6_exit`) | 7,619,869 | 4,112,210 (with the plan_query commit; 8,396,026 without) | this task |
| W6-10 report / full-deck.md, full deck estimate | 75,462,396 | 34,929,545 | this task |
| 3x3 fixture estimate | 2,292,469 | 1,162,793 | this task |
| `estimate_table.rs` rows | inequalities only (no value pinned) | all rows pass; e.g. `pin deck thickness hex` 2.5 limit now 1.90, `mini 3x3 thickness hex` 1.52, `pin deck thickness wedge` 1.16, `openmc-pin hex default_size 0.05` 2.87 (2.96 before the `min`) | this task |

No plan hash moves, no mesh hash moves, no other pinned value in `tools/platform/expected.txt`,
`census-base.txt` or `tools/intake/manifest.json` contains an estimate (grep). No pinned value inside
`sm-scheme-api` or `sm-mesher` tests moved; no test deleted, weakened or ignored.

## Open

- TRI_FILL has a 2.7 % margin on the measured upper end (1.46). A deck whose rings are thinner could
  exceed it: then `mesh.plan` is below the cells for a volume and the budget is not a bound. The decks
  of the corpus do not.
- Faces that are not planar fall back to the boundary spacing (an upper bound there). A size field finer
  than the planned boundary does not raise the estimate (the boundary spacing is the cap): a face with
  interior refinement is not covered.
- The estimate of a whole deck is not exact: the floor (`nodes + 2 L - 4`) is, the interior is a
  field integral times a measured factor. Exactness would need the triangle mesher's own count, which
  exists only after the face is meshed.

## Jobs

`w611-estimate-measure2` 20261218-140523 (baseline per-face and per-volume, 3x3 and 17x17);
`w611-est-full1` 20261218-141904 (full deck, run, actual cells per volume and per face);
`w611-est-m6` 20261218-152533, `w611-est-m8` 20261218-155017 (3x3 and 17x17, final estimator);
`w611-est-full5` 20261218-161243 (full deck plan, final estimator);
`w611-est-tests2` 20261218-154820 (`estimate_table`, `estimate_volumes`);
`w611-est-crates` 20261218-161112 (`tools/cloud/run.sh crates sm-scheme-api sm-scheme-sweep sm-mesher`:
fmt, build, test at N and 1 thread passed; clippy failed once on a type in the new test, fixed in the
last commits, clippy of sm-mesher and sm-scheme-api passes locally);
`w611-est-down` 20261218-162640 (`downstream`).
