# W6-16 EDGE: why today's tracker loses lines near edges of ordinary tetrahedral meshes (ruling F29 item 2)

Status: measurement. Cloud job: `20261222-015201-w616-edge-all4` (`run.sh`). No file of `crates/` is changed or committed. Base `a6d8f322`. Public, constructed meshes only
(Kuhn splits of a box, as in `w615-cut.md`). Harness: `docs/design/w6/w616-edge/`.

| stage | content | state |
|---|---|---|
| 1 | counts reproduced, every failing line classified, reproducers, a start rule tried in a replica | done |
| 2 | strata of starts and of lines in flight, the red acceptance tests, cloud runner | done (code) |
| 3 | generic rays and flight strata (10,000,000 lines) | done locally; cloud job queued |

## Verdict

1. **The cause is the START, not the walk, and it is NOT the cause of the warp defect.** `locate` can put a ray that
   starts within `tol.linear` (1e-6) of a face, edge or vertex into a tetrahedron the line never crosses. The walk
   then starts from a cell that is not the line's: it is lost, or ends with a wrong length, or ends with the right
   length after booking a chord in the wrong cell. All 484 + 838 (jitter 0) and 512 + 120 (jitter 0.1) failing lines
   of `w615-cut.md` are of this kind, and so are the failures of 120,000 independent near-start lines.
2. **No line was found that goes wrong in flight**: 0 of 2,000,000 aimed and 0 of 8,000,000 generic rays.
3. **The flight-line rule does not cure it.** As ruled (F29 item 3) it does not run on an all-planar mesh. Forced on
   in every cell, from the cell `locate` returned, it fails the same lines. Keeping the original line fails them too.
4. A change of the choice in `locate` (section 7), tried in a Python replica and NOT in the crate, removes all
   failures on 212,640 lines with no new tolerance.

## 1. How to run

```
job submit --profile smart-mesh --profile gate --backend gce --machine c3d-standard-8 --retry --time-cap 60 \
  --worktree . --name w616-edge-all -- 'bash docs/design/w6/w616-edge/run.sh'
```

Files: `edge.rs` (the line generator of `w615_g_family_control_ordinary_tets` copied without change, counts, ladder,
reproducers, strata; runs inside the `sm-rt` test binary), `model.py` / `validate.py` (today's `exit_convex` of
`w615-flight/today.py` on the dumped meshes), `classify.py` (exact reference, causes, counterfactuals), `accept.rs`
(the red tests), `run.sh`.

The Python copy of the walk equals the compiled tracker on every line: same cells and bit-identical step lengths,
0 mismatches on 92,640 + 120,000 lines (`validate.py`).

## 2. The counts

Kuhn 6x6x4 grid, 864 tetrahedra, 46,320 lines per jitter, recovery off (the options of the W6-15 count):

| jitter | lost | chord sum off by more than 1e-9 | right total, but a chord booked in a cell more than 1e-12 from the line |
|---|---|---|---|
| 0 | 484 | 838 | 3,660 |
| 0.1 | 512 | 120 | 3,421 |

The last column is new: the sum check cannot see it. It is a wrong tally, at most `tol` (1e-6) from the line.

With the client's DEFAULT options (`RecoveryPolicy::Nudge { tries: 3 }`) the lines still fail: jitter 0, 69 lost and
869 sums off (592 nudges); jitter 0.1, 38 and 134 (518 nudges). Recovery turns some losses into wrong sums.

By kind, jitter 0 / jitter 0.1 (every other kind of the 14 has 0 and 0):

| kind | lost | sum off |
|---|---|---|
| g+1e-6 toward piece vertex, line | 143 / 63 | 112 / 0 |
| g+1e-6 toward piece vertex, start | 341 / 449 | 216 / 50 |
| g+1e-9 toward piece vertex, line | 0 / 0 | 187 / 0 |
| g+1e-9 toward piece vertex, start | 0 / 0 | 323 / 70 |

A "line" of the old harness is also a start: it starts on the box hull, and these lines run within 1e-9 or 1e-6 of a
grid edge all the way, the hull point included.

## 3. The reproducers

Cut out of the 6x6x4 grid by dropping tetrahedra while the fate stays (`w616_reproducers`); the line must still have
somewhere to go. Smallest found: lost 3 tetrahedra, sum off 2 (jitter 0 and 0.1 alike). Coordinates are in
`accept.rs` and in the rows `W616|repro|`.

**Sum off, 2 tetrahedra** (line 1252, parallel to a grid edge, 3e-7 and 4e-7 from two faces):
`p0 = (-9.527417436786814e-7, -1, 3.7972681352083093e-7)`, `d = (-0, 0.8, 0.6000000000000001)`.

| cell | face | n.d | slack (negative: outside) |
|---|---|---|---|
| 0 (chosen) | opposite corner 0 | +0 | +9.527e-07 |
| 0 | opposite corner 1 | +5.657e-01 | +2.357e-01 |
| 0 | opposite corner 2 | **-5.551e-17** | **-3.038e-07** |
| 0 | opposite corner 3 | -6.000e-01 | +3.797e-07 |
| 1 (holds the line) | opposite corner 2 | +5.551e-17 | +3.038e-07 |
| 1 | opposite corner 3 | -8.000e-01 | 0 |

The point is outside cell 0 by 3e-7 across a face the line is PARALLEL to; `n.d` is -5.6e-17 from rounding, so the
test "the direction enters" (`md >= 0.0` is the only refusal) passes. Both cells answer "on, entering"; the lowest id
wins. Walk: cell 0, one step of 0.4166654757394869, against 0.4166648428614645 in cell 1: sum off by 6.3e-7.

**Lost, 3 tetrahedra** (line 1238): `p0 = (0.999999557850881, 0.3333318156193601, 1)`,
`d = (-0.6246950475544243, -0.6246950475544241, -0.4685212856658182)`. Cell 1 is chosen (outside by 9.1e-7 across a
face with `n.d = -5.6e-17`), cell 2 holds the line (interval 0 to 0.5335912569249557). Walk: 0.5335936864527374 in
cell 1, a zero step into cell 0, `Outside`: lost.

## 4. Where the decision is made, and the classes

Trace (`crates/sm-rt/src/tracker.rs`):

1. `init_state` calls `locate` -> `locate_inner` -> `locate_mesh`, which probes every cell whose box is within `tol`.
2. `convex_probe` answers `On` for every cell with no face plane further than `tol` outside the point. Only faces
   with `slack <= 0` constrain the direction, and only by the SIGN of `n.d`. Faces with `0 < slack <= tol`
   constrain nothing. No test asks whether the line, going forward, ever is inside the cell.
3. `locate_mesh` takes `In` at once if some cell has no face within `tol`; otherwise the lowest cell id among the
   "entering" ones. Near an edge the right cell is itself only `On`, so the id decides.
4. `walk.rs` `exit_convex` then takes the smallest parameter over the EXIT planes. It does not look at entry planes;
   only a point more than `tol` outside is refused. From a wrong cell the exit planes are those of the wrong cell:
   the walk runs a long chord there, and is lost when the point gets more than `tol` outside a later cell.

Every failing line is classified (`classify.py`); none is left unclassified.

| class | what the wrong start cell passed | jitter 0: lost / sum off / far cell | jitter 0.1 |
|---|---|---|---|
| S1 | outside only faces the line is parallel to (`abs(n.d) <= 1e-9`) | 329 / 405 / 385 | 149 / 8 / 498 |
| S2 | outside a face the line crosses obliquely, too late or never | 155 / 433 / 3,275 | 363 / 112 / 2,923 |

In all 1,954 failing lines the exact line misses the chosen tetrahedron altogether. Start points to the nearest
edge: 1e-12 to 1e-7. Counterfactuals (same lines):

| replay | lost lines | sum-off lines |
|---|---|---|
| the right start cell, today's walk | all correct | all correct |
| the located cell, the ORIGINAL line kept (no rebuild) | all still lost | all still off |
| the located cell, flight2x of `w615-flight` forced on | all still lost | all still off |

**Not the rebuild.** Moving the start of the failing lines by one ulp in each coordinate keeps the fate in 7,813 of
7,932 trials (jitter 0) and 3,792 of 3,792 (jitter 0.1); by 1e-12, 7,927 and 3,792. Fates move at 1e-9 to 1e-5, the
scale of `tol`.

**It is the tolerance.** The same lines with the BUILD OPTION `tol.linear` changed (an experiment, NOT a proposal):

| tol.linear | jitter 0 lost / off | jitter 0.1 lost / off |
|---|---|---|
| 1e-6 (default) | 484 / 838 | 512 / 120 |
| 1e-7 | 7 / 523 | 6 / 72 |
| 1e-9 | 555 / 104 | 487 / 21 |
| 1e-12 | 0 / 0 | 0 / 0 |
| 1e-14 | 21 / 0 | 50 / 0 |
| 1e-16 | 29,470 / 0 | 35,119 / 0 |

The zero at 1e-12 is not a cure: that value is between the offsets of these lines and the rounding of THESE
coordinates. Below the rounding (1e-14 and under) the walk itself fails on the rebuilt point.

`planarity_tol = -1` (no cell classed convex, so every tetrahedron takes `exit_generic` and `generic_probe`) loses
16,814 and 12,541 of 46,320. That path was not analysed; it is NOT a remedy.

## 5. Starts against lines in flight

### 5a. Starts near a face, edge or vertex (`w616_near_starts`, 20,000 random lines per stratum)

Lost / sum off, jitter 0 then 0.1. `delta` is the distance of the start from the feature.

| stratum | 1e-12 | 1e-9 | 1e-7 | 1e-6 | 1e-5 |
|---|---|---|---|---|---|
| face, random direction | 0/0, 0/0 | 0/0, 0/0 | 0/0, 0/0 | 0/0, 0/0 | 0/0, 0/0 |
| face, angle 1e-3 | 0/0, 0/0 | 0/0, 0/0 | 0/0, 0/0 | 0/0, 0/0 | 0/0, 0/0 |
| face, angle 1e-6 | 0/0, 0/0 | 0/0, 0/0 | 0/145, 0/124 | 283/572, 406/62 | 0/0, 0/0 |
| face, angle 0 | 0/0, 0/0 | 0/531, 0/156 | 0/497, 0/188 | 197/5, 886/18 | 0/0, 0/0 |
| edge, random | 0/0, 0/0 | 0/0, 0/0 | 0/0, 0/0 | 395/0, 411/0 | 1/0, 0/0 |
| vertex, random | 0/0, 0/0 | 0/0, 0/0 | 0/0, 0/0 | 890/0, 1,036/0 | 9/0, 15/0 |

Wrong-cell booking with a right total is far more common than a failure: about a quarter of the near-face starts and
a half to three quarters of the near-edge and near-vertex starts at 1e-9 to 1e-6 (rows `W616|near start|`).

So a real calculation meets this when a source point, or any point handed to `locate`/`init_state`, lies within `tol`
of a face, edge or vertex: points on lattice planes, symmetry points, sources on surfaces. A collision site does not
call `locate` again; the state keeps its cell.

### 5b. Lines in flight (`w616_flight`) and generic rays (`w616_generic`)

**Aimed lines in flight.** Lines that START at least 1e-5 (10 `tol`) from every face and edge and then pass at a
distance r from a feature, r in {0, 1e-16, 1e-14, 1e-12, 1e-10, 1e-8, 1e-7, 3e-7, 1e-6, 3e-6}: through an interior
edge (random direction, and at angles 1e-2 and 1e-4 to the edge), an interior vertex, or nearly along a face (angle
1e-4). 100 strata of 20,000 lines on the two 6x6x4 grids: **2,000,000 lines, 0 lost, 0 sums off, 0 far cells.** The
only draw that is rejected (start too near a feature or outside the box) is decided before the tracker runs.

**Generic rays** (start uniform in the box, direction uniform), 2,000,000 per mesh. R is 30x30x30 Kuhn, jitter 0.1,
162,000 tetrahedra (taken for the size of a real model), R100 the same with coordinates times 100.

| mesh | lost | sum off | far cell | far cell, start farther than 2 tol from its cell's faces | rays by closest edge approach (bins of two decades from 1e-12) |
|---|---|---|---|---|---|
| K0 (6x6x4, flat grid) | 0 | 0 | 28 | 0 | 6 below 1e-8, 254 in 1e-8..1e-6, 27,620 in 1e-6..1e-4 |
| K (6x6x4) | 0 | 0 | 26 | 0 | 4, 289, 27,510 |
| R | 0 | 0 | 163 | 0 | 1 below 1e-10, 77 in 1e-10..1e-8, 7,625 in 1e-8..1e-6, 582,752 in 1e-6..1e-4 |
| R100 | 0 | 0 | 1 | 0 | the same as R, relative to the scale |

So the loss rate of rays in flight measured here is 0 of 10,000,000, and every far cell of a generic ray belongs to a
start within `tol` of a face. About 1 generic start in 12,000 on R (163 of 2,000,000) books a chord in the wrong cell;
`tol` is absolute, so the rate falls with the size of the cells in model units (R100: 1 in 2,000,000) and grows as the
mesh is refined.

## 6. Would the flight-line rule cure each class

No for S1 and S2. Its subject is the line rebuilt at each crossing; here the first cell is wrong before any crossing.
It does not run on planar meshes as ruled, and forced on it takes the located cell as given. Its own start rule
(relocation) acts only when the line is outside the cell and the cell has no event behind the start.

## 7. Proposal (NOT made)

**What.** In `locate_mesh` (`crates/sm-rt/src/tracker.rs`), when a direction is given and no cell is `In`: among the
cells that answer `On`, clip the line against each cell's planes (`slack / n.d`, entry parameter `t_in`, exit
`t_out`, a plane with `n.d = 0` and the point outside empties the interval), keep those with `t_out > max(t_in, 0)`,
and take the smallest `max(t_in, 0)`, then the largest `t_out`, then the lowest id. If none is left, today's choice.
No tolerance is added or changed; `tol` still says which cells are candidates.

**Replica** (`classify.py`, "start rule: earliest entry"), on every line, failing or not:

| set | lines | lost | sum off | far cell | lines right today and wrong under the rule |
|---|---|---|---|---|---|
| control, jitter 0 | 46,320 | 0 | 0 | 0 | 0 |
| control, jitter 0.1 | 46,320 | 0 | 0 | 0 | 0 |
| near starts, jitter 0 | 60,000 | 0 | 0 | 0 | 0 |
| near starts, jitter 0.1 | 60,000 | 0 | 0 | 0 | 0 |

Largest distance of a booked chord from its cell: 1.6e-14.

A second rule was tried and rejected: "the cell that holds most of the first `tol` of the line" has no lost and no
off line either, but books a far cell on 3,486 to 11,125 lines per set. History of the rule: its first replica
gathered the candidates by walking across faces from the located cell, which can miss the right cell (17 and 10 lost,
2 off on the control); the candidates were then made the tracker's own (all cells whose box is within `tol`). The
rule itself did not change.

**Pins and contract.** The contract is not touched: `locate`'s signature and `Located` stay. Structure hashes and
cache keys cannot move (nothing built changes). A pinned RESULT can move only if it traces or locates from a point
within `tol` of a face; which rows do is not known, it needs the change to be run.

**Limits of the proposal.** Only measured on tetrahedra, only in Python (float, same operation order), only for the
`hint`-less start. Not measured and to be decided with the change: the hint branch of `locate_mesh` (it returns on the
first `In` and follows `Out`, never `On`), `generic_probe` (non-convex cells and facet inputs, which has the same
"lowest id among entering" shape), the hierarchical `World` (`world.rs`, its own `locate_rec`, not examined), hexes
and pyramids, a start without direction (unchanged by the rule), and cost (the clip reuses the dot products of the
probe, only near faces).

## 8. Acceptance test

`w616-edge/accept.rs`, written as the grazing gate: `#[ignore = "red gate ..."]`, recovery off, criterion the gate's
(the ray ends, and the chord sum equals the length of the line inside the mesh within 1e-9). Self-contained apart
from `tests/common`. Three tests, all RED today on their own assertions: the two reproducers (2 of 2 fail); the lines
through and beside every interior vertex toward each neighbour (jitter 0: 1,376 of 12,600 fail); starts 1e-6 beside
a face moving along it (jitter 0: 110 of 4,000 fail). Jitter 0.1 is not reached while jitter 0 fails.

It does not test the wrong-cell booking with a right total. Whether a chord booked within `tol` of its cell is a
defect is a question of what `tol` means, not for the test: **question to the orchestrator.** The proposed rule
removes it too.

## 9. Not covered

- The mini BEAVRS mesh (mostly non-tetrahedral, non-planar faces): the losses of `w615-cut.md` there with cause
  `RecoveryFailed` and chord errors up to 7.3e-4 are not shown to be of this class.
- The corpus decks; other cell shapes; `World`; facet inputs.
