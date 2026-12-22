# W6-16 EDGE: why today's tracker loses lines near edges of ordinary tetrahedral meshes (ruling F29 item 2)

Status: measurement. No file of `crates/` is changed or committed. Base `a6d8f322`. Public, constructed meshes only
(Kuhn splits of a box, as in `w615-cut.md`). Harness: `docs/design/w6/w616-edge/`. Every number below is from cloud
job `20261222-080048-w616-edge-rev3b` (the whole of `run.sh` at commit `405f8c27`, exit 0, gce c3d-standard-4) unless a
line says otherwise. Rows that job `20261222-044105-w616-edge-two2` also printed are reproduced identically.

| stage | content | state |
|---|---|---|
| 1 | counts reproduced, every failing line classified, reproducers, a start rule tried in a replica | done |
| 2 | strata of starts and of lines in flight, the red acceptance tests, cloud runner | done |
| 3 | generic rays and flight strata (10,200,000 lines) | done |
| 4 | the flight rule really forced on; far-cell definitions; starts against flight | done |
| 5 | second cause (lines in flight along a face, after review): stratum, class, variants, red tests; cloud-run | done |
| 6 | second review: large coordinates and lines along edges (section 5d), class test extended, 7b restated; cloud-run | done |
| 7 | third review: tilts 1e-12 and 1e-13, lines through a vertex, a shifted mesh, isotropic lines at 1e4, near-parallel faces measured, class test for failing lines, flight2x against two references | harness extended, not run |

## Verdict

There are **two causes**.

1. **The START** (all the failures of `w615-cut.md`). `locate` can put a ray that starts within `tol.linear` (1e-6) of
   a face, edge or vertex into a tetrahedron the line never crosses. The walk then starts from a cell that is not the
   line's: it is lost, or ends with a wrong length, or ends with the right length after booking a chord in a wrong cell.
   This one has nothing to do with the warp defect (the line rebuilt from the rounded crossing point).
2. **The walk IN FLIGHT skips the true exit face** (`walk.rs` `exit_convex`). A face with `0 < n.d <= GRAZE_COS` (1e-9)
   and `slack <= tol` is not taken as an exit. A line that runs along a face or an edge at such a direction cosine walks
   on in the wrong tetrahedron. The result is a chord booked in the wrong cell, a chord sum off by more than 1e-9, or,
   when the excess passes the ABSOLUTE `tol`, **a LOST line**: on the 6x6x4 grid times 1e4, 1,832 of 30,000 lines aimed
   along faces and 8,132 to 9,410 of 30,000 aimed along edges are lost; times 1e3, 23 and 25 of 30,000 along edges
   (recovery off). With the default recovery fewer are lost, not none (section 5d).
3. **For cause 2 the rebuild takes part.** The skip is what goes wrong, but on lines along an edge the rebuilt point
   also lands exactly on, or past, the next near-parallel plane (float slack 0 or negative), which a narrower skip then
   still skips (section 7b). Keeping the original line alone cures nothing; together with the narrower skip it is still
   only a partial cure.
4. The statement "no line that starts clear of every face went wrong" (0 of 2,200,000 aimed lines and 0 of 8,000,000
   generic rays) holds **for the strata that were run**, not for flight in general: none of them had a direction within
   1e-9 rad of a face.
5. **The flight-line rule does not run on a planar mesh as ruled.** Forced on in every cell it loses no line of the
   in-flight class, but at coordinates times 1e4 it leaves 16,388 of the failing lines with a chord sum off by more than
   1e-9 AND, in a local probe, puts off the sum of **about a third of the lines that are right today** (13,675 of
   37,510). For the start class it cures the failing lines of the control that start on a point, but not those that start
   on the hull, not all random near starts, and it LOSES about 4 in 10 of the control's hull starts that are right today.
6. **No change tried is clean on every set.** The start rule of section 7 cures the start class alone. For the in-flight
   class, "skip a grazing face only if it is the entry face" cures every dumped in-flight line but loses 7 lines of the
   control that are right today; "skip if entry, or slack <= 0" (the earlier proposal) is only a partial cure and, at
   coordinates times 100 and up, makes lines wrong that are right today.

## 1. How to run

```
job submit --profile smart-mesh --profile gate --backend gce --machine c3d-standard-4 --retry --time-cap 110 \
  --worktree . --name w616-edge-rev3b -- 'bash docs/design/w6/w616-edge/run.sh'
job fetch 20261222-080048-w616-edge-rev3b <dir>
```

Files: `edge.rs` (the line generator of `w615_g_family_control_ordinary_tets` copied without change, counts, ladder,
reproducers, strata, the along-a-face stratum and its reproducer; runs inside the `sm-rt` test binary), `model.py` / `validate.py` (today's `exit_convex` of
`w615-flight/today.py` on the dumped meshes), `classify.py` (exact reference, causes, counterfactuals), `traces.py` (the
traces of sections 4, 5c and 7b, exact reference), `accept.rs`
(the red tests), `run.sh`, `probe.py` (two local probes, sections 6 and 7b).

The Python copy of the walk equals the compiled tracker on every line: same cells and bit-identical step lengths,
0 mismatches on 668,643 lines (`validate.py`, every dump). The replica has recovery off, so the default-recovery counts
of section 5d come from the compiled tracker only.

## 2. The counts

Kuhn 6x6x4 grid, 864 tetrahedra, 46,320 lines per jitter, recovery off (the options of the W6-15 count):

| jitter | lost | chord sum off by more than 1e-9 | right total, but a chord booked in a far cell (section 4) |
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

**What "far cell" means, and a change of definition made after first results.** The harness first counted `W`, the
length booked in a cell outside that cell's EXACT closed parameter interval, and called a line wrong at `W > 1e-9`:
7,972 (jitter 0) and 11,088 (jitter 0.1) lines with a right total. That count included lines that lie in a face or
along an edge to within rounding (1e-17), where two or more cells are right and the exact interval of the one taken is
empty only by the last bit. It was replaced by `dist`: the largest distance outside its cell of the ends of a booked
segment longer than 1e-9, "far" above 1e-12 (3,660 and 3,421). The first count is still printed
(`W616|...|first definition`). Under the first definition the classes are not all starts, and most of what was first left "unclassified" is the second
cause (section 5c) at rounding size (`dist <= 1e-12`):

| jitter | lines | starts | tie | plain minimum | true exit face skipped (cause 2) | other grazing skip | unclassified |
|---|---|---|---|---|---|---|---|
| 0 | 7,972 | 6,071 | 30 | 15 | 1,825 | 9 | 22 |
| 0.1 | 11,088 | 6,120 | 4,258 | 52 | 560 | 0 | 98 |

So of the 1,833 (jitter 0) lines earlier reported unclassified, 1,811 are cause 2 and 22 stay unclassified (cause 2
also takes 14 lines earlier called plain minimum); of the 658 (jitter 0.1), 560 are cause 2 and 98 stay unclassified.
The review asked for the 9 "grazing skip" lines of jitter 0 to be named as instances of cause 2. The trace says
otherwise, so they are NOT counted in it (`traces.py skips`, a local macOS run on the same control lines). Their 12
skipped faces by the sign of the exact `n.d`: 7 negative and 3 zero, all with p0 exactly in the plane (the line lies
in the face or enters; the float `n.d` is positive by rounding), and 2 positive with p0 off the plane. One of those 2
IS an exact exit face: line 34234, cell 162, face 401, a face the line runs in to rounding (float `n.d` 2.8e-16). Its
float parameter would be `8.3e-17 / 2.8e-16 = 0.30`, later than the 0.2667968432 at which the walk takes face 400
there, so the walk takes face 400 with or without the skip. No booking of these lines comes from a skip; what goes off
is the choice at that crossing (the line passes through an edge) and after it, with `dist <= 2.3e-16`.
The 120 unclassified lines have
`dist <= 6e-15`; they are not failing lines under the second definition, and they were not traced further.

Every lost, sum-off and far-cell line (second definition) of the control and the near starts is classified
(`classify.py`), all of them starts.

| class | what the wrong start cell passed | jitter 0: lost / sum off / far cell | jitter 0.1 |
|---|---|---|---|
| S1 | outside only faces the line is parallel to (`abs(n.d) <= 1e-9`) | 329 / 405 / 385 | 149 / 8 / 498 |
| S2 | outside a face the line crosses obliquely, too late or never | 155 / 433 / 3,275 | 363 / 112 / 2,923 |

In all 1,954 lost and sum-off lines the exact line misses the chosen tetrahedron altogether. Start points to the
nearest edge: 1e-12 to 1e-7.

First failing line of each failing kind, jitter 0 (`p0`, `d`, sum minus length; more in `W616|...|first failing`):

| kind | p0 | d | sum - length |
|---|---|---|---|
| g+1e-6, start, lost (line 11) | (-0.6666662864789746, -0.666666385904734, 0.24999911873383365) | (0.6246950475544242, 0.6246950475544242, 0.4685212856658183) | lost |
| g+1e-9, line, sum off (18) | (-0.6666666663275713, -1, 1.175939984277008e-9) | (-0, 0.8, 0.6000000000000001) | 2.0e-9 |
| g+1e-9, start, sum off (19) | (-0.6666666663275713, -0.6666666672311179, 0.2500000007526016) | (-0, 0.8, 0.6000000000000001) | 2.4e-9 |
| g+1e-6, line, sum off (56) | (0.9999998526391058, 1, 0.2499990054436248) | (-0.7071067811865476, -0.7071067811865476, 0) | 2.1e-7 |
| g+1e-6, start, sum off (57) | (-0.6666667403471138, -0.6666665929862197, 0.2499990054436248) | (-0.7071067811865476, -0.7071067811865476, 0) | 2.1e-7 |
| g+1e-6, line, lost (162) | (-0.6666665129634479, -1, 1.2351463227200377e-6) | (0, 0.8, 0.6) | lost |

Counterfactuals on the failing lines of the control:

| replay | result |
|---|---|
| the right start cell, today's walk | all 1,954 correct, no far cell |
| the right start cell, line kept | all correct |
| the located cell, the ORIGINAL line kept (no rebuild) | every lost line still lost, every sum-off line still off |
| the located cell, line kept AND either narrower skip | every lost line of jitter 0 still lost under `slack <= 0` (484); no cure |
| the located cell, the narrower skip of section 7b | no cure: see the table there |
| the located cell, flight2x of `w615-flight` forced on, start on a point | jitter 0: 341 lost and 539 sum-off lines all correct; jitter 0.1: 449 and 120 all correct |
| the same, start on the hull | jitter 0: of 143 lost 56 still lost, of 299 sum-off 116 lost, the rest correct; jitter 0.1: of 63 lost, 25 lost |
| flight2x on every 10th line that is RIGHT today, hull start | jitter 0: 1,482 of 3,561 lost; jitter 0.1: 1,407 of 3,436 |

flight2x on the random near starts (section 5a), all starts on a point: of the lost lines 26 of 184 (jitter 0) and 45
of 272 stay lost; of the sum-off lines 16 of 184 and 1 of 52 are lost; the rest are correct; a sample of 9,226 right
near starts stays right. (The sample is every tenth line with a right total, `dist <= 1e-12` and, since the classifier was extended after the
review, `W <= 1e-9`; before that extension, made after the first results, it held more lines: 1,780 of 4,203 and 1,870
of 4,536 lost.) The every-10th sample of the control holds only hull starts (every tenth index is a "line"
case): point starts of the control that are right today were NOT sampled under flight2x. (A first version of this counterfactual silently ran today's step, because `step_flight` falls back
to it on a mesh with no non-planar face; the replay now fails if it falls back.)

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
| 1e-14 | 21 / 0 | 47 / 0 |
| 1e-16 | 29,452 / 0 | 35,124 / 0 |

The zero at 1e-12 is not a cure: that value is between the offsets of these lines and the rounding of THESE
coordinates. At 1e-14 and below, lines that are right today are lost.

`planarity_tol = -1` (no cell classed convex, so every tetrahedron takes `exit_generic` and `generic_probe`) loses
16,802 and 12,585 of 46,320. That path was not analysed; it is NOT a remedy.

## 5. Starts against lines in flight

**The control's lines split by where they are** (all 46,320 pass within 1e-6 of an edge):

| jitter | start within 1e-6 of an edge: lines, lost, off | start farther, line passes within 1e-6: lines, lost, off |
|---|---|---|
| 0 | 38,234, 484, 838 | 8,086, 0, 0 |
| 0.1 | 24,855, 512, 120 | 21,465, 0, 0 |

Every failure starts within 1e-6 of an edge. The "start farther" lines all aim AT vertices and edges from 1e-6 or more
away, and none fails.

### 5a. Starts near a face, edge or vertex (`w616_near_starts`, 20,000 random lines per stratum)

`classify.py` sees the first 2,000 lines of each stratum (the dump), so the 692 failing near starts that are
classified and replayed are that tenth, not all the failures of this table. Lost / sum off, jitter 0 then 0.1. `delta` is the distance of the start from the feature.

| stratum | 1e-12 | 1e-9 | 1e-7 | 1e-6 | 1e-5 |
|---|---|---|---|---|---|
| face, random direction | 0/0, 0/0 | 0/0, 0/0 | 0/0, 0/0 | 0/0, 0/0 | 0/0, 0/0 |
| face, angle 1e-3 | 0/0, 0/0 | 0/0, 0/0 | 0/0, 0/0 | 0/0, 0/0 | 0/0, 0/0 |
| face, angle 1e-6 | 0/0, 0/0 | 0/0, 0/0 | 0/145, 0/124 | 283/572, 406/62 | 0/0, 0/0 |
| face, angle 0 | 0/0, 0/0 | 0/530, 0/156 | 0/505, 0/188 | 193/5, 887/18 | 0/0, 0/0 |
| edge, random | 0/0, 0/0 | 0/0, 0/0 | 0/0, 0/0 | 395/0, 411/0 | 1/0, 0/0 |
| vertex, random | 0/0, 0/0 | 0/0, 0/0 | 0/0, 0/0 | 890/0, 1,036/0 | 9/0, 15/0 |

Wrong-cell booking with a right total is far more common than a failure: about a quarter of the near-face starts and
a half to three quarters of the near-edge and near-vertex starts at 1e-9 to 1e-6 (rows `W616|near start|`).

So a real calculation meets this when a source point, or any point handed to `locate`/`init_state`, lies within `tol`
of a face, edge or vertex: points on lattice planes, symmetry points, sources on surfaces. By the reading of the
code a collision does not call `locate` again (the state keeps its cell); that was not measured.

### 5b. Lines in flight (`w616_flight`) and generic rays (`w616_generic`)

**Aimed lines in flight** (the strata run first; section 5c has the one they missed). Lines that START at least 1e-5 (10 `tol`) from every face and edge and then pass at a
distance r from a feature, r in {0, 1e-16, 1e-14, 1e-12, 1e-10, 1e-8, 1e-7, 3e-7, 1e-6, 3e-6}: through an interior
edge (random direction, and at angles 1e-2 and 1e-4 to the edge), an interior vertex, or nearly along a face (angle
1e-4). and, on the jittered grid, EXACTLY PARALLEL to an edge (the family that fails at the start; on the flat grid an
edge's line is a grid line and no start on it is clear of the faces). 110 strata of 20,000 lines on the two 6x6x4
grids: **2,200,000 lines, 0 lost, 0 sums off, 0 far cells.** The closest approach to an edge of the traversed cells is
printed per stratum and follows r (for example parallel, r = 1e-10: 9 lines below 1e-14, 1,240 in 1e-14..1e-12,
18,751 in 1e-12..1e-10), so the lines do reach the feature. The
only draw that is rejected (start too near a feature or outside the box) is decided before the tracker runs.

**Generic rays** (start uniform in the box, direction uniform), 2,000,000 per mesh. R is 30x30x30 Kuhn, jitter 0.1,
162,000 tetrahedra (taken for the size of a real model), R100 the same with coordinates times 100.

| mesh | lost | sum off | far cell | far cell, start farther than 2 tol from its cell's faces | rays by closest edge approach (bins of two decades from 1e-12) |
|---|---|---|---|---|---|
| K0 (6x6x4, flat grid) | 0 | 0 | 28 | 0 | 6 below 1e-8, 254 in 1e-8..1e-6, 27,620 in 1e-6..1e-4 |
| K (6x6x4) | 0 | 0 | 26 | 0 | 4, 289, 27,510 |
| R | 0 | 0 | 163 | 0 | 1 below 1e-10, 77 in 1e-10..1e-8, 7,625 in 1e-8..1e-6, 582,752 in 1e-6..1e-4 |
| R100 | 0 | 0 | 1 | 0 | the same as R, relative to the scale |

So on these strata and these generic rays the loss rate of rays in flight is 0 of 10,200,000, and every far cell of a
generic ray belongs to a start within `tol` of a face. It is not a rate for rays in flight in general (sections 5c and 5d). About 1 generic start in 12,000 on R (163 of 2,000,000) books a chord in the wrong cell;
`tol` is absolute, so the rate falls with the size of the cells in model units (R100: 1 in 2,000,000) and grows as the
mesh is refined.

### 5c. Lines in flight along a face (`w616_graze`): the second cause

These are the first strata of this cause (unit box, box times 100, and 20x20x20). Larger coordinates and lines along
edges, where the cause also LOSES lines, are in section 5d. Read the statements below as statements about these strata.

Found by the review's coverage attack; added after it. Lines through a random point of an interior face (also moved
1e-12 across), tilted out of the face by 1e-10, 1e-9, 2e-9 or 1e-8 rad, started 0.15 to 0.3 box half-widths before it
and at least 1e-5 from every face plane (the `clear` test of `w616_flight`). 4,000 lines per row, jittered grids only
(on the flat grid every face plane is tiled by faces, so no such start passes that test). So the flat grid has no stratum here: the review's in-flight failures at jitter 0 (52 sums off, 383 far cells on its own lines) are not covered by one. Meshes: K = 6x6x4, K100 = K with
coordinates times 100, M = 20x20x20. No line of THESE three sets is lost (section 5d loses them). Both offsets give nearly the same numbers; the rows show
offset 0 / offset 1e-12. Far cell as in section 4 (`Field::run`: relative to the scale); max dist is absolute.

| mesh | tilt | sum off | far cell | max dist |
|---|---|---|---|---|
| K | 1e-10 | 0 / 0 | 3,754 / 3,669 | 4.9e-11 |
| K | 1e-9 | 6 / 6 | 2,176 / 2,176 | 4.8e-10 |
| K | 2e-9, 1e-8 | 0 | 0 | 8.9e-16 |
| K100 | 1e-10 | 183 / 183 | 3,753 / 3,755 | 4.8e-9 |
| K100 | 1e-9 | 141 / 141 | 2,150 / 2,150 | 4.5e-8 |
| K100 | 2e-9, 1e-8 | 0 | 0 | 8.5e-14 |
| M | 1e-10 | 0 / 0 | 3,016 / 2,759 | 1.5e-11 |
| M | 1e-9 | 0 / 0 | 2,161 / 2,146 | 1.5e-10 |
| M | 2e-9, 1e-8 | 0 | 0 | 2.0e-15 |

**The zero rows at 2e-9 and 1e-8 hold only for lines aimed along a FACE.** A line aimed along an edge still goes wrong
at tilts up to 1e-7 to the edge (section 5d), because its `n.d` to a face is smaller than that tilt.

The 1e-9 bound on the chord sum is ABSOLUTE, so the sums off depend on the size of the model in its own units: none on
M, 12 of 32,000 lines on K, 648 on K100 (the same mesh). The review measured the same behaviour on its own lines
(2 sums off and 2,208 far cells per 4,000 at tilt 1e-9 on K; 89 to 156 sums off per row on K100).

The distance of a wrong booking from its cell is at most about `GRAZE_COS` times the chord, so it grows with the size
of the model: below `tol` on the unit box, and up to 5.0e-6, ABOVE `tol`, on the grid times 1e4 (section 5d). The LENGTH
booked in the wrong cell is a whole chord.

**Who meets it.** What counts is the direction cosine to a FACE of a cell on the way, at most 1e-9. A line near an edge
can have that while its angle to the edge is larger (section 5d: far cells up to a tilt of 1e-7 to the edge). Isotropic
rays did not meet it (0 failures in 8,000,000 on the generic sets). Rays with structured directions can (axis-aligned or
lattice directions on a mesh whose faces are nearly, not exactly, aligned with them).

**Classes** (`classify.py`; its far-cell threshold is now 1e-12 times the coordinate scale, as in the table above.
Changed after the second review's results: the absolute 1e-12 it had is below one ulp of 1e4. Every lost, sum-off and
far-cell line of the 96,000):

| mesh | sum off: exit skipped | far cell: exit skipped | far cell: ends outside a skipped face |
|---|---|---|---|
| K | 12 | 11,763 | 0 |
| K100 | 648 | 11,160 | 0 |
| M | 0 | 10,079 | 3 |

"Exit skipped" is decided by the walk's own condition at that step (its position and entry face) together with the
exact reference: the face through which the line really leaves the cell is skipped and the walk goes past that
parameter. All of them: skipped by `slack <= tol` (not by the entry-face half), at a step after the first, from a
start clear of every face plane of the start cell. An earlier step of the same line can overshoot its exact interval by
rounding alone (an ill-conditioned crossing), which hid 2 lines until the skip was looked for at every step.

**The class test was extended after the second review's results**, in three steps, each made after seeing what the
step before left over: the second test below; the search widened from "up to the first wrong step" to every step (an
earlier step that overshoots by rounding hid the skip); and its restriction to lines that fail under the second
definition. So the second test shows that the walk ran beyond a face it had skipped SOMEWHERE on the line, not that this
was the first wrong decision. The test above asks that the exact line still be in
the cell and leave it through the skipped face. It misses lines that had already left the cell, or cross two planes
within rounding: on the lines of section 5d it left some "unclassified", "a grazing face skipped that is not the exact
exit" or "plain minimum" (the counts of the first test are still printed, `causes under the first class test`). The
second test, applied only to failing lines the first one does not take: at some step the walk's own condition skipped a
face (`slack <= tol`) that the exact line crosses outward, and the step taken ends MORE than the far threshold beyond
that face's plane. A first form asked only that the step end later in the line parameter than the crossing; 442 to
1,868 lines per set that are RIGHT today meet that form, so it says nothing and was not used. The form used is met by
no right line (by construction: a right line books nothing that far outside). The three M lines classed earlier as
"tie (`tie_width`)" (that was the first decision found wrong, 3.2e-12 from the cell taken) are of this second kind.

**The second review's own lines** (`w616_review_lines`, `accept.rs`), all three reproduce with its numbers: grid times
1e4, lost, sum short by 7,991 (default recovery: right); unit grid along an edge, sum +1.22e-9 (default recovery: the
same); unit grid line 4409, right today.

**Reproducer** (the review's line; `w616_graze_repro`, `accept.rs`): K,
`p0 = (-0.788357121186773, 0.8880806993638567, 0.7391380841330045)`,
`d = (0.9516179671682519, 0.3058466521646662, 0.02968282200582976)`, start cell 617, 6.9e-3 from its nearest face
plane. Steps of the compiled tracker (cell, length): (617, 0.015130981598197597), (616, 0.10219514412071334),
(613, 3.339835008899024e-12), (623, 0.24860660662446557), (621, 0). Chord sum minus hull length: +1.535e-9. In
rationals (`traces.py repro`): up to cell 613 the face taken is the exact exit; in cell 623 the exact exit is face 1391,
at T = 0.11930471621, and the walk takes face 1387 instead. Face 1391 there has float `n.d = 1.000e-9` (just under
`GRAZE_COS`), float slack 1.98e-12, and an exact `n.d` that is positive: skipped, though the line leaves through it.

Smallest sub-mesh that keeps the fate: 4 tetrahedra (cells 613, 616, 617, 623). There face 1391 is a boundary face,
the line leaves the mesh through it (at T = 0.1193046773 in the float clip of `edge.rs`, which is ill-conditioned at this tilt; 0.11930471621 in rationals), and the walk books 0.2466 more. The line is then at most
3e-10 outside the sub-mesh, so whether that length is wrong depends on what `tol` promises (the question of section 8).

### 5d. Large coordinates and lines along edges (`w616_aimed`): added after the second review

Grid K (6x6x4, jitter 0.1) with coordinates times 1, 100, 1e3, 1e4. Ten tilts from 1e-11 to 1e-7 rad, 3,000 lines per
row, starts 0.15 to 0.3 box half-widths back and at least 1e-5 (absolute) from every face plane. Three aims: **face**
(as 5c, offset 0), **edge-in** (through a point of an edge with both ends strictly inside, tilted out of the EDGE),
**edge-all** (the same over every edge that no boundary face holds, so also edges that run to the boundary). Seeds,
sizes and tilts were written before the first run; **edge-all was added after it**: edge-in showed no sum off along an
edge, unlike the review, because it has no edge that runs to the boundary. 360,000 lines. The second review's lines
come from a different generator, so its counts and these are not the same lines.

Lost / chord sum off / **books a far cell, whatever the fate** (so a lost or off line is counted twice and a row can
exceed 3,000; `Field::run`), recovery off. "-" is 0/0/0.

| scale, aim | 1e-11 | 1e-10 | 3e-10 | 7e-10 | 9.9e-10 | 1.01e-9 | 2e-9 | 3e-9 | 1e-8 | 1e-7 |
|---|---|---|---|---|---|---|---|---|---|---|
| 1, face | 0/0/1,406 | 0/0/2,822 | 0/0/2,947 | 0/0/2,980 | 0/9/2,980 | - | - | - | - | - |
| 1, edge-in | 0/0/2,482 | 0/0/3,000 | 0/0/3,000 | 0/0/3,000 | 0/0/3,000 | 0/0/2,951 | 0/0/1,946 | 0/0/1,248 | 0/0/267 | 0/0/25 |
| 1, edge-all | 0/0/2,459 | 0/0/2,998 | 0/0/3,000 | 0/2/3,000 | 0/46/3,000 | 0/48/2,933 | 0/13/1,950 | 0/0/1,246 | 0/0/255 | 0/0/22 |
| 100, face | 0/9/1,406 | 0/137/2,821 | 0/173/2,946 | 0/185/2,979 | 0/187/2,979 | - | - | - | - | - |
| 100, edge-in | 0/0/2,481 | 0/0/3,000 | 0/0/3,000 | 0/0/3,000 | 0/0/3,000 | 0/0/2,949 | 0/0/1,940 | 0/0/1,231 | 0/0/262 | 0/0/31 |
| 100, edge-all | 0/49/2,460 | 0/560/2,998 | 0/678/3,000 | 0/721/3,000 | 0/731/3,000 | 0/688/2,933 | 0/243/1,940 | 0/131/1,262 | 0/23/243 | 0/0/27 |
| 1e3, face | 0/137/1,406 | 0/187/2,821 | 0/187/2,946 | 0/187/2,979 | 0/187/2,979 | - | - | - | - | - |
| 1e3, edge-in | 0/0/2,481 | 0/0/3,000 | 0/0/3,000 | 0/0/3,000 | 5/0/3,000 | 5/0/2,949 | 11/0/1,937 | 4/0/1,245 | 0/0/262 | 0/0/26 |
| 1e3, edge-all | 0/560/2,460 | 0/732/2,998 | 0/740/3,000 | 0/742/3,000 | 7/741/3,000 | 7/695/2,933 | 9/255/1,946 | 0/142/1,251 | 0/27/253 | 0/0/16 |
| 1e4, face | 0/187/1,406 | 0/187/2,821 | 104/175/2,946 | 775/77/2,402 | 953/41/1,833 | - | - | - | - | - |
| 1e4, edge-in | 0/0/2,481 | 6/0/3,000 | 915/0/3,000 | 2,094/0/2,957 | 2,376/0/2,941 | 2,274/0/2,902 | 991/0/1,800 | 625/0/1,133 | 121/0/232 | 8/0/18 |
| 1e4, edge-all | 0/732/2,460 | 7/741/2,998 | 863/494/3,000 | 1,807/210/2,958 | 2,023/161/2,932 | 1,932/158/2,893 | 860/83/1,796 | 534/54/1,163 | 97/4/199 | 9/0/30 |

With the DEFAULT recovery (`Nudge { tries: 3 }`) the sums off stay as they are (three rows at 1e4 have one more: 211,
162, 159) and fewer lines are lost: face at 1e4
13, 64 and 55 lines (tilts 3e-10, 7e-10, 9.9e-10); edge-all at 1e4 up to 439 per row (3, 253, 439, 416, 380, 93, 44, 8,
1 from 1e-10 on); edge-all at 1e3 3 per row at 9.9e-10, 1.01e-9 and 2e-9; edge-in: none.

So, against 5c: cause 2 **loses lines** (from coordinates times 1e3 here), it reaches tilts to an EDGE of 1e-7, and on
the unit box it also gives sums off along edges (up to 48 per 3,000).

**Classes.** Every lost (19,422), sum-off (13,456) and far-cell (184,368) line of these is cause 2: 15,773 / 12,892 /
172,617 by the first test, 3,649 / 564 / 11,751 by the second. None is left unclassified. The largest distance of a
wrong booking is 1.3e-9 (scale 1), 1.3e-7 (100), 9.1e-7 (1e3), 5.0e-6 (1e4, above `tol`).

## 6. Would the flight-line rule cure each class

**Start class:**

- **As ruled (F29 item 3): no.** It does not run on a mesh with only planar faces.
- **Its subject, the rebuilt line: no.** Keeping the line changes nothing here; the first cell is wrong before any
  crossing.
- **Forced on in every cell: partly, through its START rule**, not through the kept line. `decide_v2` reads the exact
  events behind the start and relocates when the located cell has none: all point starts of the control are cured,
  of the random near starts most (88 of 692 failing lines stay lost). Every one of these losses ends `NoCell`. Hull
  starts hit its known gap (no case for a start on a boundary face), which also loses lines that are right today.

**In-flight class:**

- **As ruled (F29 item 3): no**, for the same reason: it does not run on planar meshes.
- **Keeping the line with today's face choice: no.** On 5c every one of the 660 sums off and the far cells stay; on 5d
  the losses, sums off and far cells stay at every scale (within a few tens of lines of today's).
  For lines along an edge the rebuild and the skip act TOGETHER (the rebuilt point lands on or past the next
  near-parallel plane, section 7b), so the statement "not the rebuild" is true of the start class only.
- **Forced on in every cell: it cures the losses, NOT the chord sums at coordinates times 1e4, where it also breaks
  lines that are right today.** On 5c all 660 sums off become right and no far cell remains. On 5d no failing line
  is lost; at scales 1 and 100 every failing line becomes right with no far cell, at 1e3 3 sums stay off, and at 1e4
  **16,388 failing lines end with a sum off by more than 1e-9** and a few book a cell just beyond the threshold (face:
  7 lines, at most 1.35e-8 against 1e-8).
- **Lines right today under flight2x** (`probe.py flight`, a LOCAL run on macOS dumps, not from the job): coordinates
  times 1e4, sum off on 7,309 of 18,500 (face), 3,166 of 9,536 (edge-in), 3,200 of 9,474 (edge-all); none lost. No line
  broken on edge-in and edge-all at 1e3 or edge-all at 100 (other sets not probed). The errors are 1e-9 to 2e-8 on lengths
  of about 1.5e4; the cause was not traced. The 1e-9 bound is the acceptance bound and is not changed here. The job's own
  sample of right lines (every 10th) is empty from scale 100 up: it also asks `W <= 1e-9`, a threshold left ABSOLUTE.

**For F29 item 2:** the flight rule forced on covers the in-flight class on the 5c sets and on 5d up to scale 100 (3
sums at 1e3), and FAILS the chord-sum bound at 1e4, also on lines that are right today. It covers the start class only
partly (boundary start, the 88 remaining near starts, `NoCell`, not traced further). And it does either only if it runs
on planar meshes, which F29 item 3 does not do.

## 7. Proposal for the start class (NOT made)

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

**It does not cure the in-flight class**: on the lines of section 5c it changes nothing (K 12 sums off and 11,763 far
cells, K100 648 and 11,160, M 10,082 far cells, as today; no line right today becomes wrong). The review found the same
on its own lines (52 of 5,807 and 1 of 5,807 sums off stay).

A second rule was tried and rejected: "the cell that holds most of the first `tol` of the line" has no lost and no
off line either, but books a far cell on 3,486 to 11,125 lines per set. History of the rule: its first replica
gathered the candidates by walking across faces from the located cell, which can miss the right cell (17 and 10 lost,
2 off on the control); the candidates were then made the tracker's own (all cells whose box is within `tol`). The
rule itself did not change.

**Pins and contract.** The contract is not touched: `locate`'s signature and `Located` stay. Structure hashes and
cache keys cannot move (nothing built changes). A pinned RESULT can move only if it traces or locates from a point
within `tol` of a face; which rows do is not known, it needs the change to be run.

**Reach.** `locate_inner` is also called in flight: by `step`'s nudge recovery and by `graze_hop`, with the current
cell as hint. So the same choice can be made mid-flight under the default recovery policy (592 and 518 nudges on the
control, section 2); those calls were not traced, and the hint branch is not covered by the rule as tried.

**Limits of the proposal.** Only measured on tetrahedra, only in Python (float, same operation order), only for the
`hint`-less start. Not measured and to be decided with the change: the hint branch of `locate_mesh` (it returns on the
first `In` and follows `Out`, never `On`), `generic_probe` (non-convex cells and facet inputs, which has the same
"lowest id among entering" shape), the hierarchical `World` (`world.rs`, its own `locate_rec`, not examined), hexes
and pyramids, a start without direction (unchanged by the rule), and cost (the clip reuses the dot products of the
probe, only near faces).

## 7b. The in-flight class: two candidates, neither clean (NOT made)

**What the line says today.** Its comment in `walk.rs`: "A face the ray runs along (or the entry face when grazing)
is never an exit." The skip is `md <= GRAZE && (f == entry || slack <= tol)`.

- **A, narrower skip:** `slack <= 0.0` in place of `slack <= tol` (both conditions, the minimum and the face choice).
  This was the proposal of this document before the second review.
- **B, entry face only:** `md <= GRAZE && f == entry`.

Neither adds or changes a tolerance. **A is only a partial cure.** The second review's own numbers for A (first 400 of
each of its strata): K leaves 2 of 8 sums off and 996 of 3,383 far cells; its K100 122 of 491 sums off; grid times 1e4
312 of 963 lost; lines right today and wrong under A: K 1, K100 1, K1000 5, x1e4 40. On the sets here (other
generators, so other counts) A breaks no right line at scale 1. Replica on every dumped line (lost / sum off / far
cell; "broken" = lines with a right total today that are lost or off under the change):

| set | today | A | B |
|---|---|---|---|
| 5c K, K100, M | 0/12/11,763; 0/648/11,160; 0/0/10,082 | 0/0/0; 0/0/0; 0/0/3 | 0/0/0 all three |
| 5d face, scales 1 to 1e4 | 1,832 / 2,252 / 46,852 | 0/0/0, broken 0 | 0/0/0, broken 0 |
| 5d edge-in and edge-all, scale 1 | 0/109/41,673 | 0/9/20,467, broken 0 | 0/0/0, broken 0 |
| 5d edge-in and edge-all, scale 100 | 0/3,824/37,933 | 0/900/19,070, broken 30 | 0/0/0, broken 0 |
| 5d edge-in and edge-all, scale 1e3 | 48/4,634/37,099 | 0/1,153/19,423, broken 36 | 0/0/0, broken 0 |
| 5d edge-in and edge-all, scale 1e4 | 17,542/2,637/20,811 | 7,113/840/13,213, broken 599 (566 lost) | 0/0/0, broken 0 |
| control, jitter 0 | 484/838/3,660 | the same | 430/618/3,893, broken 0 |
| control, jitter 0.1 | 512/120/3,421 | the same | 486/91/3,451, **broken 7 (lost)**; 7 lost even with the start rule |
| near starts, jitter 0 / 0.1 | 184/184 and 272/52 (lost / off) | the same | 184/145 and 272/52, broken 0 |

**Why A fails along an edge** (`traces.py line4409`, the review's line, tilt 1e-11 to an edge): the walk under A takes
face 139 in cell 52, where today's skips it, and in cell 53 the exact exit is face 141, with float `n.d = 8.1e-12` and
float slack **exactly 0.0**: the rebuilt point landed on that second, near-parallel plane, so `slack <= 0` skips the true
exit again. On this line A turns a walk whose booked cells are partly wrong into another one of the same kind.

**With the line kept as well** (the skip and the rebuild act together, so both were replayed together; `line kept` with
slack computed from `p0`):

| set | kept, today's skip | kept, A | kept, B |
|---|---|---|---|
| 5d face, all scales | 1,832 / 2,252 / 46,852 | 0/0/0 | 0/0/0 |
| 5d edge-in and edge-all, all scales | 17,561/11,207/137,524, broken 283 (254 lost) | 5,780/2,477/59,778, broken 655 (575 lost) | 0/0/0, broken 0 |
| control, jitter 0.1 | 512/120/3,421 | the same | 498/91/3,451, broken 19 |

So keeping the line does not repair A, and does not help B. The second review ran B on its own lines and found one
right line on K that B loses; on the 360,000 aimed lines here B loses none, and on the control it loses 7.

**Why B is not a proposal as it stands: it loses 7 control lines that are right today** (traced, `probe.py b7`, local run
on the kuhn-0.1 dump). All 7 run from or to a grid vertex, along faces. At the first step where B differs from today,
the face it takes has float `n.d` between 1e-18 and 1e-16 and float slack within 1.1e-16 of zero (exact `n.d` 7e-18 or
less in size, exact slack at p0 zero or 2e-19): the line lies in that face to rounding, and `n.d` is positive by rounding. Today's
`slack <= tol` skips it; B takes it, mostly with a step of length 0, and all 7 walks then circle until the step cap. So
the `slack <= tol` half protects lines in a face. It dates from the first tracker commit (`0977da37`); no test was found
that states why it reaches as far as `tol`. A fix has to tell a line in a face from a line leaving through it at a tiny
angle. No rule that does was tried. **This item is open.**

**Pins and contract** (A or B). The contract is not touched and nothing built changes (structure hashes, cache keys).
The change is in the path of every convex planar cell, so a pinned RESULT can move wherever a ray runs within 1e-9 of
parallel to a face at a distance between 0 and `tol` inside it. Which rows move is NOT known: the crate tests,
`graze_accept`, `graze_bound` and `hex_graze_mesh` were not run with either, since this task changes no crate file.

## 8. Acceptance test

`w616-edge/accept.rs`, written as the grazing gate: `#[ignore = "red gate ..."]`, recovery off, criterion the gate's
(the ray ends, and the chord sum equals the length of the line inside the mesh within 1e-9). Self-contained apart
from `tests/common`. Seven tests, all RED today on their own assertions (the two newest: the review's lost line on the
grid times 1e4, short by 7,991; and 4,000 draws of lines along interior edges on the grid times 100, 380 of the 1,663
traced fail). Start class: the two reproducers (2 of 2 fail);
the lines through and beside every interior vertex toward each neighbour (jitter 0: 1,376 of 12,600 fail); starts 1e-6
beside a face moving along it (jitter 0: 110 of 4,000 fail; jitter 0.1 is not reached while jitter 0 fails). In-flight
class: the reproducer of 5c (sum +1.5e-9, a thin margin above 1e-9, on fixed inputs); 4,000 draws of lines along
interior faces on K100 from starts at least 1e-5 from every face plane (93 of the 2,672 traced fail, job `20261222-054524-w616-edge-accept`, where all five tests are red; a first version
without that filter failed 128 of 3,179, and so mixed in start-class lines). The reproducer of 5c reports a sum and no loss;
the losses are the 1e4 test.

It does not test the wrong-cell booking with a right total. That would be a new criterion: it is part of the question
below. On the unit box the in-flight class is mostly that.

**Question to the orchestrator:** what does `tol` promise at a start? Test 3 and many lines of test 2 start exactly
`tol` or less from a face, and fail by a length error of that order (test 3's first: 2.3e-6). The tests demand the
correct length, as `graze_accept.rs` does, and the proposed rule meets it without a tolerance; but if attribution and
length within a few `tol` were declared acceptable behaviour, the far-cell bookings (section 2) would be no defect and
test 3 and part of test 2 would be a new criterion rather than the old one. The losses are a defect either way.

## 9. Not covered

- A rule that cures the in-flight class without losing the lines that lie in a face (section 7b): not found, not tried.
- The sums off of flight2x at coordinates times 1e4 (failing and right lines): cause not traced.
- The mini BEAVRS mesh (mostly non-tetrahedral, non-planar faces): the losses of `w615-cut.md` there with cause
  `RecoveryFailed` and chord errors up to 7.3e-4 are not shown to be of this class.
- The corpus decks; other cell shapes; `World`; facet inputs; starts given with a `hint`; starts without direction.
- Lines in flight at tilts below 1e-11 or above 1e-7 rad, through vertices at a tiny tilt, along faces of the boundary
  of a full mesh, on flat grids, on the large grids (M, R) along edges, and at coordinates shifted off the origin rather
  than scaled. An earlier version of this list said
  that a line cannot run within `tol` of a face and start clear of it at under 1e-4 rad: that was wrong (on a jittered
  mesh it is easy, section 5c), and it is why cause 2 was not looked for.
- What `exit_convex`'s `slack <= tol` skip is meant to protect beyond the in-face case; either candidate of 7b against
  the crate's tests and against lines in a face built to have positive rounded slack.
- A new direction after a `Limit` step that ends within `tol` of a face, and entry from the complement
  (`enter_from_outside`): never exercised.
- `tools/cloud/run.sh crates` does not apply: no crate file is committed.

## 10. Where the numbers come from

Job `20261222-080048-w616-edge-rev3b` (`run.sh` at commit `405f8c27`): 10 harness tests pass, `validate.py` gives 0
mismatches on all 21 dumps (668,643 lines), the trace of line 4409 runs, the seven acceptance tests fail on their own
assertions. Earlier jobs: `20261222-044105-w616-edge-two2` (all of its rows are reproduced identically; the classifier
counts for K100 and the class of the three M lines differ by the two changes of section 5c),
`20261222-054524-w616-edge-accept`, `20261222-023021-w616-edge-final`. `20261222-074528-w616-edge-rev3` was removed
from the queue (no room for its machine) and resubmitted as `rev3b`. The right-line flight2x counts of section 6 and
the 7 lines of 7b are from local runs of `probe.py`.

The random draws use `sin` and `cos`, which differ in the last bit between macOS and Linux (`w615-proto-report.md`
3.1): counts of the random and tilted strata differ by a few between a laptop run and the job. The tables are Linux's.
