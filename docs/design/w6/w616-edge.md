# W6-16 EDGE: why today's tracker loses lines near edges of ordinary tetrahedral meshes (ruling F29 item 2)

Status: measurement. No file of `crates/` is changed or committed. Base `a6d8f322`. Public, constructed meshes only
(Kuhn splits of a box, as in `w615-cut.md`). Harness: `docs/design/w6/w616-edge/`. Every number below is from cloud
job `20261222-140354-w616-edge-rev6` (the whole of `run.sh` at commit `67c174e0`, exit 0, gce c3d-standard-8) unless a
line says otherwise. Every row the previous job `20261222-113823-w616-edge-rev5` printed from the Rust harness and every
line of its classifier outputs is reproduced identically (the classifier rows have one field appended).

| stage | content | state |
|---|---|---|
| 1 | counts reproduced, every failing line classified, reproducers, a start rule tried in a replica | done |
| 2 | strata of starts and of lines in flight, the red acceptance tests, cloud runner | done |
| 3 | generic rays and flight strata (10,200,000 lines) | done |
| 4 | the flight rule really forced on; far-cell definitions; starts against flight | done |
| 5 | second cause (lines in flight along a face, after review): stratum, class, variants, red tests; cloud-run | done |
| 6 | second review: large coordinates and lines along edges (section 5d), class test extended, 7b restated; cloud-run | done |
| 7 | third review: tilts 1e-12 and 1e-13, lines through a vertex, a shifted mesh, isotropic lines at 1e4, near-parallel faces measured, class test for failing lines, flight2x against two references; cloud-run | done |
| 8 | fourth review: generic rays on meshes with small coordinates (5b), near-face starts at large coordinates (5f), the review's lines, the traces of 3 and 5c printed by the one command; cloud-run | done |

## Verdict

There are **two causes**. They are two different wrong decisions; whether a ray needs a start near a face to meet them
is a separate question (item 4).

1. **The START** (all the failures of `w615-cut.md`). `locate` can put a ray that starts within `tol.linear` (1e-6) of
   a face, edge or vertex into a tetrahedron the line never crosses. The walk then starts from a cell that is not the
   line's: it is lost, or ends with a wrong length, or ends with the right length after booking a chord in a wrong cell.
   This one has nothing to do with the warp defect (the line rebuilt from the rounded crossing point).
2. **The walk SKIPS the true exit face** (`walk.rs` `exit_convex`). A face with `0 < n.d <= GRAZE_COS` (1e-9)
   and `slack <= tol` is not taken as an exit. A line that runs along a face or an edge at such a direction cosine walks
   on in the wrong tetrahedron. The result is a chord booked in the wrong cell, a chord sum off by more than 1e-9, or,
   when the excess passes the ABSOLUTE `tol`, **a LOST line**: on the 6x6x4 grid times 1e4, 1,832 of 30,000 lines aimed
   along faces and 8,132 to 9,410 of 30,000 aimed along edges are lost; times 1e3, 23 and 25 of 30,000 along edges
   (recovery off). With the default recovery fewer are lost, not none (section 5d). Lines aimed through a VERTEX do the
   same (section 5e): 579 of 1,000 lost at 1e4 (vertex-edge, tilt 9.9e-10), and sums off at 1e4 down to a tilt of 1e-13.
   It acts on lines that start far from every face (5c to 5e) and also at STEP 0 from a start beside a face in the right
   cell (5f).
3. **For cause 2 the rebuild takes part.** The skip is what goes wrong, but on lines along an edge the rebuilt point
   also lands exactly on, or past, the next near-parallel plane (float slack 0 or negative), which a narrower skip then
   still skips (section 7b). Keeping the original line alone cures nothing; together with the narrower skip it is still
   only a partial cure.
4. **Ordinary rays with no chosen structure ARE lost when the cells are small against `tol`** (section 5b): isotropic
   rays from uniform starts, 2,000,000 per mesh: on the 6x6x4 grid with coordinates times 1e-3, 11 lost and 12 sums off;
   times 1e-4, 813 and 1,243; on the 162,000-tetrahedron grid times 1e-2 (cells of 3.3e-4 model units), 11 lost. All are
   starts within `2 tol` of a face. "0 generic rays lost" holds only for the meshes it was first run on (coordinates times
   1 and 100), and is **not** "a real calculation does not meet this": `tol` is absolute, so it depends on the units of
   the model. For lines that start clear of every face, "none went wrong" (0 of 2,200,000 aimed lines of section 5b) holds
   for **the strata that were run**, and says little about the band where the skip does damage: a direction whose `n.d` to
   a face lies between rounding (about 1e-16) and 1e-9. Measured (section 5b): none of those lines walked a cell with a
   face in that band. Ten of the 110 aimed strata ("edge, parallel", 200,000 lines) are EXACTLY parallel to an edge, hence
   parallel to every face holding it (`abs(n.d) <= 3.1e-16` over the 330 interior edges), and none of them failed: at
   `n.d` of rounding size the skip is harmless, because the overshoot is `n.d` times the chord.
5. **The flight-line rule does not run on a planar mesh as ruled.** Forced on in every cell it loses no line of the
   in-flight class, and its chord sums agree to 3.6e-12 with the exact length of the line it keeps. But it keeps that
   line as two floats, `o` and `fl(o + d)`, which is not quite the true line: at coordinates times 1e4 the sum is off by
   more than 1e-9 against the true line on **1,198 of 3,000 ordinary isotropic rays** that are right today (up to
   5.2e-7), and on aimed lines alike (section 6). That is the representation of the line, not a crossing decision and not
   the grazing class. For the start class it cures the failing lines of the control that start on a point, but not those
   that start on the hull, not all random near starts, and it LOSES about 4 in 10 of the control's hull starts that are
   right today.
6. **No change tried is clean on every set.** The start rule of section 7 cures the start class on the control, the near
   starts and the generic rays, and breaks no right line there. **It is not clean elsewhere:** on starts beside a face it
   turns right lines into lost or wrong ones, 1 of 16,000 at scale 1 already, 155 and 227 of 16,000 at coordinates times
   1e4 (section 7). For the skip, "skip a grazing face only if it is the entry face" cures every dumped line that fails by
   cause 2 but loses 7 lines of the control that are right today; "skip if entry, or slack <= 0" (the earlier proposal) is
   only a partial cure and, at coordinates times 100 and up, makes lines wrong that are right today. The start rule
   TOGETHER with the entry-only skip leaves no failing line and no far cell on any dumped set except those 7 control lines
   (section 7b). It is still not a proposal.

## 1. How to run

```
job submit --profile smart-mesh --profile gate --backend gce --machine c3d-standard-8 --retry --time-cap 240 \
  --worktree . --name w616-edge-rev6 -- 'bash docs/design/w6/w616-edge/run.sh'
job fetch 20261222-140354-w616-edge-rev6 <dir>
```

Files: `edge.rs` (the line generator of `w615_g_family_control_ordinary_tets` copied without change, counts, ladder,
reproducers, strata, the along-a-face stratum and its reproducer; runs inside the `sm-rt` test binary), `model.py` / `validate.py` (today's `exit_convex` of
`w615-flight/today.py` on the dumped meshes), `classify.py` (exact reference, causes, counterfactuals), `traces.py` (the
traces of sections 3, 4, 5c and 7b, exact reference), `accept.rs`
(the red tests), `run.sh`, `probe.py` (the 7 lines of section 7b).

The Python copy of the walk equals the compiled tracker on every line: same cells and bit-identical step lengths,
0 mismatches on every line of every dump (`validate.py`; 1,027,629 lines). The replica has recovery off, so the default-recovery counts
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

The tables are printed by `traces.py starts` (`trace-starts.txt` of the job) with the tracker's own face planes on the
sub-mesh: `n.d` of the float direction and slack at the start (negative: outside). Corner k is that of the
`W616|repro|...|corners` rows. Changed after the fourth review: the sum-off table had `5.551e-17` for the face opposite
corner 2 where the tracker's own plane gives `1.665e-16`. Both are rounding of an exact value of 8.6e-18 in size; where
the old figure came from was not established (the harness's `tet_planes` gives 0 for that face, a local check). Values
at rounding size depend on how the face normal is computed and on the order of the face's vertices: the full 6x6x4 mesh
is printed in the same file and can differ in them. The "exact n.d" column uses UNNORMALISED rational normals: only its
sign compares with "n.d".

**Sum off, 2 tetrahedra** (line 1252, parallel to a grid edge, 3e-7 and 4e-7 from two faces):
`p0 = (-9.527417436786814e-7, -1, 3.7972681352083093e-7)`, `d = (-0, 0.8, 0.6000000000000001)`.

| cell | face opposite corner | n.d | slack | exact n.d | exact interval of the line |
|---|---|---|---|---|---|
| 0 (chosen) | 0 | +0 | +9.527e-07 | 0 | none (misses) |
| 0 | 1 | +5.657e-01 | +2.357e-01 | +6.7e-02 | |
| 0 | 2 | **-1.665e-16** | **-3.038e-07** | -8.6e-18 | |
| 0 | 3 | -6.000e-01 | +3.797e-07 | -6.7e-02 | |
| 1 (holds the line) | 0 | +0 | +9.527e-07 | 0 | 0 to 0.4166648428614645 |
| 1 | 1 | +4.800e-01 | +2.000e-01 | +6.7e-02 | |
| 1 | 2 | +1.665e-16 | +3.038e-07 | +8.6e-18 | |
| 1 | 3 | -8.000e-01 | 0 | -6.7e-02 | |

The point is outside cell 0 by 3e-7 across a face the line is PARALLEL to; `n.d` is negative by rounding, so the
test "the direction enters" (`md >= 0.0` is the only refusal) passes. Both cells answer "on, entering"; the lowest id
wins. Walk: cell 0, one step of 0.4166654757394869, against 0.4166648428614645 in cell 1: sum off by 6.3e-7.

**Lost, 3 tetrahedra** (line 1238): `p0 = (0.999999557850881, 0.3333318156193601, 1)`,
`d = (-0.6246950475544243, -0.6246950475544241, -0.4685212856658182)`.

| cell | face opposite corner | n.d | slack | exact n.d | exact interval of the line |
|---|---|---|---|---|---|
| 0 | 0 | -4.685e-01 | -0.25 | -5.2e-02 | none (misses) |
| 0 | 1 | -1.110e-16 | +2.000e-01 | -1.5e-17 | |
| 0 | 2 | +1.665e-16 | +7.605e-07 | +1.9e-17 | |
| 0 | 3 | +6.247e-01 | +3.333e-01 | +5.2e-02 | |
| 1 (chosen) | 0 | -6.247e-01 | +4.421e-07 | -5.2e-02 | none (misses) |
| 1 | 1 | +1.665e-16 | +7.605e-07 | +1.9e-17 | |
| 1 | 2 | **-5.551e-17** | **-9.106e-07** | -3.9e-18 | |
| 1 | 3 | +4.685e-01 | +0.25 | +5.2e-02 | |
| 2 (holds the line) | 0 | -4.685e-01 | 0 | -5.2e-02 | 0 to 0.5335912569249557 |
| 2 | 1 | -1.110e-16 | +2.653e-07 | -1.5e-17 | |
| 2 | 2 | +1.665e-16 | +7.605e-07 | +1.9e-17 | |
| 2 | 3 | +6.247e-01 | +3.333e-01 | +5.2e-02 | |

Cell 1 is chosen (outside by 9.1e-7 across a face with `n.d` negative by rounding). Walk: 0.5335936864527374 in cell 1,
a zero step into cell 0, `Outside`: lost.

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
otherwise, so they are NOT counted in it (`traces.py skips` on the same control lines). Their 12
skipped faces by the sign of the exact `n.d`: 7 negative and 3 zero, all with p0 exactly in the plane (the line lies
in the face or enters; the float `n.d` is positive by rounding), and 2 positive with p0 off the plane. One of those 2
IS an exact exit face: line 34234, cell 162, face 401, a face the line runs in to rounding (float `n.d` 2.8e-16). Its
float parameter would be `8.3e-17 / 2.8e-16 = 0.30`, later than the 0.2667968432 at which the walk takes face 400
there, so the walk takes face 400 with or without the skip. No booking of these lines comes from a skip; what goes off
is the choice at that crossing (the line passes through an edge) and after it, with `dist <= 2.3e-16`.
The 120 unclassified lines have
`dist <= 6e-15`; they are not failing lines under the second definition, and they were not traced further.

Every lost, sum-off and far-cell line (second definition) of the control and the near starts is classified
(`classify.py`), all of them starts. That is a statement about these two sets, at scale 1: beside a face at large
coordinates the skip takes part too (section 5f).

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
review, `W <= 1e-9` (times the coordinate scale since the third review, which changes nothing at scale 1); before that extension, made after the first results, it held more lines: 1,780 of 4,203 and 1,870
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

The zeros of the `1e-12` to `1e-7` "lost" entries are at scale 1 (section 5f).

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
162,000 tetrahedra (taken for the size of a real model), R100 the same with coordinates times 100. These four meshes have
cells large against `tol`; the table after the next two is for small ones.

| mesh | lost | sum off | far cell | far cell, start farther than 2 tol from its cell's faces | rays by closest edge approach (bins of two decades from 1e-12) |
|---|---|---|---|---|---|
| K0 (6x6x4, flat grid) | 0 | 0 | 28 | 0 | 6 below 1e-8, 254 in 1e-8..1e-6, 27,620 in 1e-6..1e-4 |
| K (6x6x4) | 0 | 0 | 26 | 0 | 4, 289, 27,510 |
| R | 0 | 0 | 163 | 0 | 1 below 1e-10, 77 in 1e-10..1e-8, 7,625 in 1e-8..1e-6, 582,752 in 1e-6..1e-4 |
| R100 | 0 | 0 | 1 | 0 | the same as R, relative to the scale |

**How near to parallel these lines came** (rows `W616|near parallel|`: over the faces of the cells each line walks,
`abs(n.d)` with face normals recomputed by the harness; added after the third review):

| set | smallest `abs(n.d)` | lines with a face at <= 1e-15 | lines with a face in (1e-15, 1e-9] |
|---|---|---|---|
| aimed, flat grid, all strata | 5.8e-6 to 5.5e-5 (by class: the smallest of each) | 0 | 0 |
| aimed, jittered grid, all but "edge, parallel" | 3.5e-9 | 0 | 0 |
| aimed, jittered grid, "edge, parallel" (200,000 lines) | 0 | all 200,000 | 0 |
| generic K0, K, R, R100 | 2.0e-7, 7.0e-9, 8.7e-9, 8.7e-9 | 0 | 0 |

No aimed stratum and no generic ray had a tilt in the band (1e-15, 1e-9], which is where the skip does damage. The
exactly parallel strata are inside 1e-9 of a face and none failed (0 lost, 0 off, 0 far): the skip overshoots by `n.d`
times the chord, nothing at rounding size.

**Small coordinates** (`w616_generic_small`, added after the fourth review; meshes, sizes and the dumped sample written
before its first run). The same rays (same seed and draws), jitter 0.1. "spacing" is the smallest grid spacing of the
unjittered grid, in model units; `tol.linear` stays 1e-6 and the sum bound 1e-9, both absolute. Recovery off, then the
default recovery.

| mesh | spacing / tol | lost | sum off | far cell | default recovery: lost / sum off |
|---|---|---|---|---|---|
| K (for comparison, table above) | 250,000 | 0 | 0 | 26 | not run |
| R (table above) | 33,333 | 0 | 0 | 163 | not run |
| R x1e-1 | 3,333 | 0 | 0 | 1,428 | 0 / 0 |
| K x1e-2 | 2,500 | 0 | 0 | 2,203 | 0 / 0 |
| R x3e-2 | 1,000 | 1 | 1 | 4,969 | 0 / 1 |
| R x1e-2 | 333 | 11 | 0 | 14,846 | 0 / 0 |
| K x1e-3 | 250 | 11 | 12 | 22,226 | 1 / 12 |
| K x1e-4 | 25 | 813 | 1,243 | 214,554 | 44 / 1,249 |

On these meshes the share of rays booking a far cell is about 2.4 to 3.3 times `tol / spacing`, and the share failing
(lost or off) about 0.6 to 1 times its square (read off these rows; not a law, and only for isotropic rays on Kuhn
grids). No far-cell or failing ray of these six meshes starts farther than `2 tol` from the faces of its first cell.
`classify.py` on the dumped rays (every failing one): all 2,092 are the START class S2; the start rule of section 7 cures
all of them and every dumped far cell, and breaks no dumped right line; the entry-only skip alone changes none of them.
flight2x forced on also gets every dumped failing ray right. So a model with cells a few hundred times `tol` across loses
ordinary rays today (for units of metres: cells under about a millimetre).

So on the strata of rays in flight above and the generic rays of the large-cell meshes the loss rate is 0 of 10,200,000,
and every far cell of a generic ray belongs to a start within `tol` of a face. It is not a rate for rays in general
(the small-coordinate table above, and sections 5c to 5f). About 1 generic start in 12,000 on R (163 of 2,000,000) books
a chord in the wrong cell; `tol` is absolute, so the rate falls with the size of the cells in model units (R100: 1 in
2,000,000) and grows as the mesh is refined or the model is written in larger units.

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
can have that while its angle to the edge is larger (section 5d: far cells up to a tilt of 1e-7 to the edge). The
8,000,000 isotropic rays of section 5b never met it: the smallest `abs(n.d)` any of them met is 7.0e-9, so their zero
failures say nothing about what happens inside 1e-9. Rays with structured directions can (axis-aligned or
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

**Fourth change, after the third review's results:** the second test's distance threshold for a line that FAILS (lost,
or sum off) is now `min(far threshold, 1e-10)`, a tenth of the sum bound. The far threshold is 1e-8 on the grid times
1e4 and 2e-9 on the shifted mesh, both above the 1e-9 the sum is judged by, so failing lines on which the skip is plainly
at work were named "tie" or "plain minimum" (the review's own lines: 16 of 788). Every class count of sections 4 to 5d is
unchanged by it. The price: the second test with that distance IS met by lines that are right today at large
coordinates (2,675 of 35,049 right lines of the aim sets at scale 1e3, 2,724 of 37,510 at 1e4, 9,539 of 59,895 on the
shifted mesh; 0 at scales 1 and 100), so there it does not prove the attribution by itself. The corroboration is the
counterfactual: "skip a grazing face only if it is the entry face" turns EVERY lost, sum-off and far-cell line of
sections 5d and 5e right, with no far cell.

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
(`trace-repro.txt` of the job: these face numbers, that T, and the `n.d` and slack of the four faces of cell 623.)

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

### 5e. Vertices, tilts 1e-13 and 1e-12, a shifted mesh, isotropic lines (`w616_aimed_more`, `w616_iso`): third review

Added after the third review, with sizes, tilts, meshes and seeds written before their first run; 1,000 lines per row
(the rows of 5d keep their 3,000 and are unchanged). Meshes: K times 1, 100, 1e3, 1e4, and K moved by
`(1e3, -2e3, 5e2)`. Tilts: the ten of 5d plus 1e-13 and 1e-12. New aims: **vertex-edge** (through an interior vertex,
tilted out of an edge that ends there) and **vertex-face** (through an interior vertex, a random direction in a face that
holds it, tilted out of the face). Starts as in 5d. The far threshold is 1e-12 times the coordinate magnitude, so on the
shifted mesh it is 2e-9, larger than the largest wrong booking there: its far column is empty for that reason.

Lost / chord sum off / books a far cell (whatever the fate), recovery off:

**vertex-edge**

| tilt | x1 | x100 | x1e3 | x1e4 | x1 shifted |
|---|---|---|---|---|---|
| 1e-13 | - | - | - | 0/23/0 | - |
| 1e-12 | - | - | 0/24/0 | 0/110/0 | - |
| 1e-11 | 0/0/687 | 0/25/682 | 0/112/691 | 0/124/691 | - |
| 1e-10 | 0/0/774 | 0/113/777 | 0/124/777 | 6/121/776 | - |
| 3e-10 | 0/0/779 | 0/125/779 | 0/123/779 | 334/49/781 | - |
| 7e-10 | 0/3/785 | 0/127/779 | 0/125/785 | 552/19/785 | 0/3/0 |
| 9.9e-10 | 0/24/785 | 0/125/780 | 5/123/782 | 579/13/783 | 0/23/0 |
| 1.01e-9 | 0/22/755 | 0/115/754 | 6/113/756 | 532/18/757 | 0/22/0 |
| 2e-9 | 0/3/404 | 0/42/408 | 1/44/405 | 247/12/408 | 0/3/0 |
| 3e-9 | 0/4/265 | 0/26/264 | 0/27/262 | 170/8/265 | 0/4/0 |
| 1e-8 | 0/0/80 | 0/7/77 | 0/6/77 | 38/2/61 | - |
| 1e-7 | 0/0/10 | 0/0/9 | 0/0/8 | 4/0/8 | - |

**vertex-face**

| tilt | x1 | x100 | x1e3 | x1e4 | x1 shifted |
|---|---|---|---|---|---|
| 1e-13 | - | - | - | 0/2/0 | - |
| 1e-12 | - | - | 0/2/0 | 0/6/0 | - |
| 1e-11 | 0/0/145 | 0/2/144 | 0/6/141 | 0/6/144 | - |
| 1e-10 | 0/0/143 | 0/6/143 | 0/6/142 | 0/6/142 | - |
| 3e-10 | 0/0/139 | 0/6/141 | 0/6/141 | 54/2/145 | - |
| 7e-10 | 0/1/142 | 0/6/143 | 0/6/141 | 128/1/145 | 0/1/0 |
| 9.9e-10 | 0/2/141 | 0/6/142 | 0/6/143 | 128/1/143 | 0/2/0 |
| 1.01e-9 to 1e-7 | - | - | - | - | - |

With the default recovery fewer are lost, not none: vertex-edge at 1e4 loses 87, 111, 112, 90, 20, 12 and 3 lines (tilts
3e-10 to 1e-8, apart from 2 at 1e-10), vertex-face 4, 5 and 5. A lower tilt does not make a line safe: at scale 1e4 the
sums stay off down to 1e-13.

The face and edge aims of 5d at the new tilts and on the shifted mesh: tilts 1e-13 and 1e-12 give sums off only from
scale 1e3 (face at 1e4: 4 and 44 of 1,000; edge-all at 1e4: 19 and 187). On the shifted mesh: face 4 off (9.9e-10),
edge-all 1, 17, 19 and 6 off (7e-10 to 2e-9), edge-in none, none lost.

**Classes** (`classify.py`), every failing and far-cell line of these sets, all cause 2, none left over:

| | by the first test (true exit skipped) | by the second | total | cured by "skip only the entry face" |
|---|---|---|---|---|
| lost | 682 | 2,102 | 2,784 | 2,784 |
| sum off | 828 | 1,720 | 2,548 | 2,548 |
| right total, far cell | 4,569 | 14,778 | 19,347 | 19,347 |

For comparison the sets of 5d, unchanged: lost 19,422 (15,773 + 3,649), sum off 13,456 (12,892 + 564), far cell 184,368
(172,617 + 11,751), all cured by the same.

**Isotropic lines** (`w616_iso`: start uniform and clear of the faces, direction uniform; 3,000 each) at coordinates
times 1e4 on the jittered and the flat grid, and times 1: today none is lost, off or books a far cell. So are the 3,000
lines 1e-5 rad out of an edge at 1e4.

### 5f. Starts beside a face at large coordinates (`w616_near_scaled`): added after the fourth review

The near-face starts of 5a (same construction) on K (jitter 0.1) and N (the same grid with jitter 1e-9), coordinates
times 1, 100, 1e3, 1e4; distance to the face 1e-9, 1e-7, 9e-7 and 1e-5 (ABSOLUTE), angle to the face 0, 1e-9, 1e-6,
1e-3; 1,000 lines each, 128,000 lines, meshes, sizes and seeds written before the first run. Each entry sums the four
angles (4,000 lines): lost / sum off / books a far cell, recovery off, and in brackets the lost with default recovery.

| mesh, distance | x1 | x100 | x1e3 | x1e4 |
|---|---|---|---|---|
| K, 1e-9 | 0/18/925 (0) | 0/17/1,060 (0) | 0/16/528 (0) | **67**/13/138 (2) |
| K, 1e-7 | 0/26/969 (0) | 0/29/986 (0) | 0/23/1,052 (0) | **56**/19/1,138 (2) |
| K, 9e-7 | 145/20/945 (29) | 125/6/967 (22) | 86/9/952 (19) | 74/11/997 (6) |
| K, 1e-5 | 0/0/0 | 0/0/0 | 0/0/0 | 1/0/1 (0) |
| N, 1e-9 | 0/49/925 (0) | 0/54/1,280 (0) | 1/72/786 (0) | **201**/38/481 (12) |
| N, 1e-7 | 0/144/897 (0) | 0/96/926 (0) | 1/67/1,119 (1) | **193**/47/1,312 (6) |
| N, 9e-7 | 253/137/980 (82) | 218/73/979 (63) | 162/68/1,021 (28) | 214/29/1,207 (31) |
| N, 1e-5 | 0/0/0 | 0/0/0 | 0/0/0 | 8/2/18 (0) |

So the "0 lost at 1e-9 and 1e-7" of 5a holds at scale 1, not at 1e4; and at 1e4 a few lines are lost from starts 10 `tol`
away from the face. (On N, 1e-5 is also the size of the jitter times 1e4: neighbouring faces are tilted by about 1e-9.)

**Classes** (`classify.py`, class tests unchanged; lost / sum off):

| set | start class (S1 + S2) | exit face skipped (cause 2) |
|---|---|---|
| K x1 | 145 / 64 | - |
| K x100 | 125 / 46 | 0 / 6 |
| K x1e3 | 86 / 38 | 0 / 10 |
| K x1e4 | 50 / 32 | 148 / 11 |
| N x1 | 253 / 330 | - |
| N x100 | 218 / 189 | 0 / 34 |
| N x1e3 | 162 / 118 | 2 / 89 |
| N x1e4 | 177 / 56 | 439 / 60 |

On K x1e4 most cause-2 lines skip at step 0 (145 of the 148 lost, all 11 off), from a start that is in the right cell
(the class test requires it). On the jitter-1e-9 grid many skip at a later step (260 of 439 lost at 1e4, 68 of 89 off at
1e3); whether their first cell holds the line is not printed (rows `|split|` of `classify-nearx.txt`).

**The fourth review's own lines** (`w616_review4`, its generator copied; 2,000 per distance 1e-9, 1e-7, 9e-7, angles
cycling; coordinates times 1e4): K lost 60, 56, 51 and sums off 11, 13, 6; jitter 1e-9 lost 125, 122, 104 and off 21, 24,
17 (Linux; the reviewer's and a laptop run differ by one in some rows). Classified: cause 2 takes 138 lost and 20 off (K)
and 293 and 46 (jitter 1e-9); the rest are start class. Its two generic example rays are in the rows
`W616|review4 example|`: R x1e-2 lost (default recovery: right), K x1e-3 sum off by 6.9e-7 (default: the same).

## 6. Would the flight-line rule cure each class

**Start class:**

- **As ruled (F29 item 3): no.** It does not run on a mesh with only planar faces.
- **Its subject, the rebuilt line: no.** Keeping the line changes nothing here; the first cell is wrong before any
  crossing.
- **Forced on in every cell: partly, through its START rule**, not through the kept line. `decide_v2` reads the exact
  events behind the start and relocates when the located cell has none: all point starts of the control are cured,
  of the random near starts most (88 of 692 failing lines stay lost). Every one of these losses ends `NoCell`. Hull
  starts hit its known gap (no case for a start on a boundary face), which also loses lines that are right today.

On the generic small-coordinate rays and the near-face starts of 5f, forced flight2x makes every dumped failing line right
at coordinates up to 100 (at 1e3, 2 stay off and 1 sampled right line becomes off; at 1e4 many are off by its line
representation, below: at x1e4 no sum of the near-face sets is off against the line through `o, fl(o+d)`; on the
jitter-1e-9 grid it also books a far cell on 2 lines).

**In-flight class:**

- **As ruled (F29 item 3): no**, for the same reason: it does not run on planar meshes.
- **Keeping the line with today's face choice: no.** On 5c every one of the 660 sums off and the far cells stay; on 5d
  the losses, sums off and far cells stay at every scale (within a few tens of lines of today's).
  For lines along an edge the rebuild and the skip act TOGETHER (the rebuilt point lands on or past the next
  near-parallel plane, section 7b), so the statement "not the rebuild" is true of the start class only.
- **Forced on in every cell: it cures the in-flight class as far as its decisions go; its chord sums are then off at
  large coordinates for a reason of its own** (below). On 5c all 660 sums off become right and no far cell remains. On
  5d and 5e no failing line is lost. At scales 1 and 100 every line tried becomes right.
  At 1e4 a few flight2x walks also book a cell just beyond the far threshold (1e-8 there): of the lines failing or booking
  a far cell today, 7 of 5d (face aim, at most 1.35e-8) and 1 of 5e (vertex-edge, 1.16e-8); the rows of the
  right-total `first definition` group show a few more (`far cell:` in `classify-aim.txt` and `classify-aimx.txt`).

**The sum errors of flight2x, and their cause** (`classify.py`, rows `flight2x chords`). The rule's line is the pair of
floats `(o, o2 = fl(o + d))` (`w615-flight.md` section 6; `core.Line`). `o2 - o` is not `d`: it differs by the rounding
of `o2`, about one ulp of the coordinates per unit length (1.8e-12 at 1e4), and the far end of a chord of 1.5e4 moves by
that times its length, more where the exit is oblique. So each flight walk was judged against two lengths: the true
line's (the hull clip of `p0 + t d`, which agrees with rationals to 1.1e-11), and the exact length, in rationals, of the
line through `o` and `o2`. **Against the second, no sum of any set is off (largest error 3.6e-12).** Against the first,
which is the criterion (1e-9, unchanged):

| set, lines by what today's walk does with them | lines | flight2x off against the true line | largest error |
|---|---|---|---|
| isotropic, x1e4, jittered: right today | 3,000 | 1,198 | 5.2e-7 |
| isotropic, x1e4, flat grid: right today | 3,000 | 1,198 | 5.2e-7 |
| isotropic, x1: right today | 3,000 | 0 | 7.6e-15 |
| edge tilt 1e-5, x1e4: right today | 3,000 | 1,168 | 2.9e-8 |
| 5d, x1e4: right today (face, edge-in, edge-all: 7,309 of 18,500; 3,166 of 9,536; 3,200 of 9,474) | 37,510 | 13,675 | 2.0e-7 |
| 5d, x1e4: failing or booking a far cell today | 52,490 | 16,388 | 1.7e-7 |
| 5d, x1e3: right today | 35,049 | 2 | 1.1e-9 |
| 5d, x1e3: failing or booking a far cell today | 54,951 | 3 | 1.2e-9 |
| 5d, x1 and x100: failing, far-cell and every 10th right line | 110,678 | 0 | 1.5e-11 |
| 5e, x1e4: right today | 23,564 | 9,417 | 1.4e-7 |
| 5e, x1e4: failing or booking a far cell today | 6,436 | 2,717 | 3.7e-8 |
| 5e, other scales and the shifted mesh: the same selection (every right line at 1e3) | 45,792 | 0 | 5.5e-10 |

So it is not a property of the aimed lines and not of the grazing class: it hits ordinary rays at large coordinates, and
it would apply wherever the rule runs, so also on the non-planar meshes F29 item 3 is meant for (not measured there). A
representation that keeps `d` itself (the pair `(o, d)`) is the obvious thing to try; it was not tried. No line was lost.

**For F29 item 2:** the flight rule forced on covers the in-flight class in its decisions, and FAILS the chord-sum bound
at coordinates times 1e4 through its line representation, also on ordinary lines that are right today. It covers the
start class only partly (boundary start, the 88 remaining near starts, `NoCell`, not traced further). And it does either
only if it runs on planar meshes, which F29 item 3 does not do.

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

**The zero of the last column holds on those sets, not in general** (added after the fourth review). The same replica on
the sets of 5b (small coordinates) and 5f:

| set | lines | today: lost / off | under the rule: lost / off | right today, wrong under the rule | of them with no far cell today |
|---|---|---|---|---|---|
| generic rays, small coordinates (6 meshes, dumped) | 26,986 | 836 / 1,256 | 0 / 0 | 0 | 0 |
| K x1 | 16,000 | 145 / 64 | 0 / 1 | **1** | 0 |
| K x100 | 16,000 | 125 / 52 | 0 / 19 | 13 | 0 |
| K x1e3 | 16,000 | 86 / 48 | 2 / 27 | 19 | 4 |
| K x1e4 | 16,000 | 198 / 43 | 290 / 24 | **155** | 67 |
| N x1 | 16,000 | 253 / 330 | 0 / 0 | 0 | 0 |
| N x100 | 16,000 | 218 / 223 | 0 / 59 | 23 | 0 |
| N x1e3 | 16,000 | 164 / 207 | 3 / 130 | 36 | 9 |
| N x1e4 | 16,000 | 616 / 116 | 671 / 87 | **227** | 83 |
| the review's lines, K x1e4 | 6,000 | 167 / 30 | 138 / 20 | 0 | 0 |
| the review's lines, jitter 1e-9 x1e4 | 6,000 | 351 / 62 | 317 / 55 | 26 | 7 |

The rule picks the right cell; the walk from that cell can then skip its true exit at once (cause 2), where today's wrong
cell happened to give the right total. That reading is supported, not traced line by line: with the entry-only skip added
none of these lines is wrong (section 7b). So **the start rule alone should not be taken on its own at large
coordinates**, and even at scale 1 it is not free of breakage.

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

**Limits of the proposal.** "Breaks no right line" is true of the control, the near starts of 5a and the generic rays
only; beside a face it is false (table above). Only measured on tetrahedra, only in Python (float, same operation order), only for the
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
| 5e, all aims, all meshes | 2,784/2,548/19,347 | 2,222/1,898/15,195, broken 51 (45 lost) | 0/0/0, broken 0 |

**Why A fails along an edge** (`traces.py line4409`, the review's line, tilt 1e-11 to an edge): the walk under A takes
face 139 in cell 52, where today's skips it, and in cell 53 the exact exit is face 141, with float `n.d = 8.1e-12` and
float slack **exactly 0.0**: the rebuilt point landed on that second, near-parallel plane, so `slack <= 0` skips the true
exit again. On this line A turns a walk whose booked cells are partly wrong into another one of the same kind.

**With the line kept as well** (the skip and the rebuild act together, so both were replayed together; `line kept` with
slack computed from `p0`):

| set | kept, today's skip | kept, A | kept, B |
|---|---|---|---|
| 5d face, all scales | 1,832 / 2,252 / 46,852 | 0/0/0 | 0/0/0 |
| 5e, all aims, all meshes | 2,777/2,545/19,360, broken 17 (15 lost) | 1,758/1,521/12,352, broken 50 (41 lost) | 0/0/0, broken 0 |
| 5d edge-in and edge-all, all scales | 17,561/11,207/137,524, broken 283 (254 lost) | 5,780/2,477/59,778, broken 655 (575 lost) | 0/0/0, broken 0 |
| control, jitter 0.1 | 512/120/3,421 | the same | 498/91/3,451, broken 19 |

**With the start rule, on the sets of 5b (small coordinates) and 5f** (added after the fourth review). The entry-only skip
alone breaks no right line there and turns every lost and sum-off line of cause 2 right. It leaves the generic rays and
K x1 exactly as today, but not all of the other start-class lines: on the jitter-1e-9 grid it also turns some of them
right (lost / off, today and under it: x1 253/330 and 238/258, x100 218/223 and 204/122, x1e3 164/207 and 129/75, x1e4
616/116 and 67/33; on K x100 one more line than its 6 of cause 2). The start rule TOGETHER with it leaves no lost
line, no sum off and no far cell on any of these sets, nor on any other dumped set of the job, with ONE exception: the
control at jitter 0.1, where it loses the same 7 right lines (the in-face lines below). So it is the best combination
tried and it is still not clean.

So keeping the line does not repair A, and does not help B. The second review ran B on its own lines and found one
right line on K that B loses; on the 540,000 aimed and the 12,000 isotropic lines here B loses none, and on the control it loses 7.

**Why B is not a proposal as it stands: it loses 7 control lines that are right today** (traced, `probe.py b7` on the kuhn-0.1 dump). All 7 run from or to a grid vertex, along faces. At the first step where B differs from today,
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

**Second part of the question:** `tol.linear` is absolute, and cells a few hundred times `tol` across already lose ordinary
rays (5b). What cell size in model units does the tracker promise to serve with its default? The acceptance tests hold no
small-coordinate case.

## 9. Not covered

- A rule that cures the in-flight class without losing the lines that lie in a face (section 7b): not found, not tried.
- flight2x with a line that keeps `d` itself instead of `fl(o + d)`; flight2x on non-planar meshes at large coordinates.
- The mini BEAVRS mesh (mostly non-tetrahedral, non-planar faces): the losses of `w615-cut.md` there with cause
  `RecoveryFailed` and chord errors up to 7.3e-4 are not shown to be of this class.
- The corpus decks; other cell shapes; `World`; facet inputs; starts given with a `hint`; starts without direction.
- Lines in flight at tilts below 1e-13 or above 1e-7 rad, along faces of the boundary of a full mesh, aimed lines on
  flat grids, on the large grids (M, R) along edges, shifts other than the one of 5e, and a shifted AND scaled mesh.
- Starts near an EDGE or a VERTEX at large coordinates (5f has faces only); non-isotropic directions at small coordinates;
  a mesh both shifted and at small scale; the one right line of K x1 that the start rule breaks, not traced.
- The fourth review's strata with jitter 0.35 and its structured directions: its two tests stop while building the
  jitter 0.35 grid (`InconsistentOrientation`, the reviewer's log), and they were not rerun here.
- Generic rays with a direction within 1e-9 of a face: none of the 8,000,000 of 5b had one, so there is no rate for how
  often a real calculation gets one. An earlier version of this list said
  that a line cannot run within `tol` of a face and start clear of it at under 1e-4 rad: that was wrong (on a jittered
  mesh it is easy, section 5c), and it is why cause 2 was not looked for.
- What `exit_convex`'s `slack <= tol` skip is meant to protect beyond the in-face case; either candidate of 7b against
  the crate's tests and against lines in a face built to have positive rounded slack.
- A new direction after a `Limit` step that ends within `tol` of a face, and entry from the complement
  (`enter_from_outside`): never exercised.
- `tools/cloud/run.sh crates` does not apply: no crate file is committed.

## 10. Where the numbers come from

Job `20261222-140354-w616-edge-rev6` (`run.sh` at commit `67c174e0`): 15 harness tests pass, `validate.py` gives 0
mismatches on every dump, the four traces and the probe run, the seven acceptance tests fail on their own assertions.
After it, one field was removed from the header lines `traces.py starts` prints ("sum - length", which was taken against
the unit box and means nothing on a sub-mesh); no number of this document comes from it.
Job `20261222-113823-w616-edge-rev5` (commit `0cbb08dc`) is the same harness before stage 8; its rows are reproduced
identically. Earlier jobs: `20261222-095858-w616-edge-rev4`, `20261222-080048-w616-edge-rev3b`,
`20261222-044105-w616-edge-two2`, `20261222-054524-w616-edge-accept`, `20261222-023021-w616-edge-final`.
`20261222-074528-w616-edge-rev3` was removed from the queue (no room for its machine) and resubmitted as `rev3b`.

The random draws use `sin` and `cos`, which differ in the last bit between macOS and Linux (`w615-proto-report.md`
3.1): counts of the random and tilted strata differ by a few between a laptop run and the job. The tables are Linux's.
