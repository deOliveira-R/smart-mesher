# W6-16 BOUND: the flight-line rule at the boundary of the mesh (ruling F29 item 1a)

Base `a6d8f322`. A measurement on constructed meshes in Python; nothing from the user's own models. No file of
`crates/` is touched: the tracker is NOT changed. Harness: `w615-flight/` (continued).

## VERDICT

**NOT zero on everything, and the rule as it stands loses real track length.** With the boundary rule of section 2:

* **Zero** on the reviewers' scripts (audit 0 of 1,728 at both deltas; gate model 0 of 32 at inset 0 and 1e-12) and on the
  existing full run of the four geometries (420,196 lines libm-free; 419,987 libm).
* **No line returns an error** from `flight2x` on any of the 619,814 new lines, **but 58 reflected rays are dropped with no
  face to mirror on** (class 4; this counts only the lines the harness mirrors: behind a reflective wall the other rays of
  section 2 d2 (iii) would be dropped too), and 57,399 of the lines fail (today's
  rule: 180,426, of which 120,944 lost). Classes (a line may be in the mid-face and the cell-to-cell class: 114 are):
  1. **A visit of length 0 of the perturbed surface at a hull point the line holds exactly** (section 8.1), whether the
     exact line touches or crosses there, on convex hulls too: 23,495 lines (23,118 of the 93,190 exact `touch_hull`
     lines; 16 `start_boundary` lines on (e); 360 `start_boundary` and 1 `reflect` on (f)). The ray is ended at the point.
     **8,819 of these rays end with less length in the mesh than they have, up to 2.30** (the mesh is 2 wide); a ray that
     ENTERS at the point loses its WHOLE chord. A ray that STARTS at a hull vertex or apex holds it exactly for ANY
     direction, unit ones included. Today's rule fails 58,751 of the 185,716 `touch_hull` lines.
  2. **A ray that runs in a face ends, or enters, in the MIDDLE of that face** (section 8.3): 32,596 lines, of the 61,856
     that run in a surface. The judge of the first version of this document did not look at a change to or from the
     outside, so its tables did not count them. Today's rule: 79. At a vacuum face the ray leaks mid-face; at a mirror
     (`d . n == 0`) most of them get no further: of 1,986 sampled, 721 bounce at that point without advancing and 1,066
     are dropped with no face to mirror on.
  3. 967 changes of side from cell to cell in the middle of a face the line runs in (section 8.3).
  4. **Mirrored rays on warped reflective faces** (section 8.2), on (e) and (f): 94 `repeated` (18 and 76; 34 of them make
     20 mirrored legs of length 0 in a row) and 58 `noface` (12 and 46: the reflected ray is dropped). Before stage 8 this class read "130 `repeated`":
     the harness mirrored on the old face where the rule finds none.
  5. **A ray that LEAVES the mesh at its start** (mesh just behind, outside just ahead) ends there; the reference, which
     looks only forward, demands a later re-entry: 303 lines on (f) (section 8.4). Whether that is a failure depends on a
     convention that is not this task's to decide: **57,399 with them, 57,096 without them.** A QUESTION for the orchestrator.

Earlier versions of this document did not run `start_boundary`, `enter_outside` and `reflect` on geometry (f) (a skip in
`bound.py`). Their table showed 0 failing for inward and for outward starts and 6 for tangent + tilt; with (f) these are
13, 14 and 310.

## 0. Status and how to run

| stage | content | state |
|---|---|---|
| 1 | the boundary rule; audit, gate model, new line kinds | done (sections 2 to 4) |
| 2 | clean-ups of the reviews; generators free of libm; lines in a planar face (a rule change) | done (sections 5, 6) |
| 3 | delta jump, resumed state, `locate`'s choice (a rule change) | done (section 7) |
| 4 | full runs in the cloud | done: jobs `20261222-062255-w616-bound-final`, `20261222-062303-w616-bound-ctlfinal` (c3d-standard-8) |
| 5 | the reviewer's two findings: the judge counts mid-face ends and entries; `touch_hull` lines, geometry (f), `mirror0.py` | done: jobs `20261222-090626-w616-BOUNDfix-main`, `20261222-090635-w616-BOUNDfix-control`, `20261222-105858-w616-BOUNDfix-split`, `20261222-110030-w616-BOUNDfix-full` |
| 6 | second review: `graze` contacts on the convex geometries and at warp 0, a `cross` kind (the line enters at a hull point) | done: jobs `20261222-140838-w616-BOUNDrev3-full`, `20261222-140851-w616-BOUNDrev3-rest`. The rule and the judge are unchanged; lines, their generator and one harness length (below) changed |

| 7 | third review: every kind on geometry (f); start lines classed by what is behind and ahead; the leave-at-start case named; section 8.1's filter; diagnosis of the mirror repeats | done: jobs `20261222-184704-w616-BOUND5-abcd`, `20261222-184712-w616-BOUND5-ef` (c3d-standard-8), code `5fa4e252` (rule and judge unchanged; `bound.py` and new `mirrordiag.py`) |
| 8 | fourth review: the face a ray of length 0 reports, the same in text and harness (section 2); a reflected leg with no face fails; sections 8.2 and 8.3 restated | done: jobs `20261222-213449-w616-BOUNDface2-abcd` (c3d-standard-8), `20261222-220540-w616-BOUNDface3-ef` (c3d-standard-4), code `ce38ef5c`. The rule is unchanged: section 2 now states the no-face case and the state after d2; harness and judge changed |

From `docs/design/w6/w615-flight/`: `sh w616.sh <outdir> <jobs> quick` prints every table on the quick set (a few
minutes on a laptop, every kind); `sh w616.sh <outdir> <jobs>` adds the full runs (hours on a laptop; the cloud runs
its parts `main` and `control`); `main` includes `mirror0.py` (section 8.3) and `python3 extra.py` (section 7). The rule is the same as before stage 5: only the harness changed.

Stage 6 in the harness: `graze` lines are made on every geometry and every warp (`inside` and `enter` cannot exist on a
convex hull: a line that is strictly inside before and after a point is nowhere outside at it); `cross` is new. Where a
mesh has no warped boundary face the `apex` point is that of a planar one (no `graze` line can be made there: it would
have to lie in the plane). The lengths of an `exact` line (`d` not a unit vector) are now scaled for `flight2x` on a
planar mesh too, where it IS today's step. Every kind that existed before generates the same lines (checked line by line
against `e997d973` on a sample of 4,219: 3 per case, seed 1; the full line hash cannot show it, since kinds were added), and
every row of
section 4 that existed before is unchanged but the `graze` rows, which gained the lines of (a) to (d) (the (e), (f) part is
equal to the old rows). Commit `W6-16 BOUND 18` alone has a generator defect in `inside` and `enter`, mended in BOUND 19;
no number here comes from it.

Stage 7 in the harness: `bound.py` leaves out only `audit`/`gate` (geometry (b)), the contacts from inside on a convex
hull and `in_face` on a warped (f) (no planar face there). Every other kind runs on every geometry. The lines of (a) to (e)
are the same (the seeds are per case): their per-geometry rows are equal, in every column, to those of BOUND 19.

**The full `bound.py` run, split by geometry** (at stage 8: 5,283 s for the (a) to (d) job with `extra.py` and `mirror0.py`
on c3d-standard-8, 7,882 s for the (e), (f) job with `mirrordiag.py`, warp 0 and quick on c3d-standard-4), then
merged; `--merge` prints what one run would (checked byte for byte on the quick set):

```
python3 bound.py --jobs 8 --n 100 --geoms a,b,c,d --save abcd.pkl > abcd.md
python3 bound.py --jobs 8 --n 100 --geoms e,f     --save ef.pkl   > ef.md
python3 bound.py --merge abcd.pkl ef.pkl > bound.md
```

`--quick` runs 3 lines per case and sub-kind: **a zero in a quick table is not a result** (on (f) it shows 1 failing
`flight2x` line of 168 in `start_boundary`, `enter_outside` and `reflect`; the full run has 788 of 67,141).
`sh w616.sh <outdir> <jobs> main` as one job does not fit a 120-minute cap.

## 1. The defect

`flight2x` (`w615-flight.md` section 6) has no case for a line that is in no cell at its start: a start on a boundary
face, a ray from outside, the restart after a reflection. It raises `NoCell` / `Parity`: 1,340 of the 1,728 audit lines
at delta 0.02 and 1,295 at 0.2 (today's rule: 529 and 630).

## 2. The rule (replaces step 1 of `w615-flight.md` section 6; steps 2 to 4 stand)

Words: a BOUNDARY FACE has no cell on its right. The OUTSIDE is the state "in no cell" (the complement cell of a
tracker that has one). An event `(s, f, j, outward)` and the total order of events are those of section 6; START is the
origin of a fresh line, and an event is BEHIND START if `s < 0`, or `s == 0` and its parameter on the perturbed surface
is negative. `net(c)` = entering minus leaving events of cell `c` behind START.

**The events of the outside** are the crossings of the boundary faces on the line, in the same total order. It is not a
new computation: a boundary event is the same `(s, f, j)`, with the same tie key, in the list of the face's one cell.

**Step 1, a FRESH line** (`o = pos`, `flight_t = 0`, consumed = START), in the cell `c` the state names (`c` may be the
outside):

* a. `c` a cell and `net(c) == 1`: the line is in `c`; go to step 2. (`net` outside {0, 1}: lost `Parity`.)
* c. otherwise: among the cells `locate` can return for the point (a face within `tol`), the one with `net == 1`: a
  zero-length step into it (as in section 6). `tol` only enumerates.
* d. no candidate has `net == 1`: THE LINE IS OUTSIDE AT START. Check `net` of the boundary events behind START: it must
  be 0 (else the candidates missed a cell: lost `Candidates`, never seen). Then:
  * d1. there is a boundary event AHEAD (not behind START): the first one must be entering (else lost `Sense`). Travel
    outside to it (length `max(fl(s), flight_t) - flight_t` times `|u|`), into the face's cell, `entered_via = f`,
    `entered_tri = j`: the line is held and step 2 goes on from that event. If the length exceeds `max_dist`: a Limit
    in the outside (`pos = fl(o + t' uf)`, state cell = outside, `entered_via = entered_tri = NONE`).
  * d2. no boundary event ahead: THE RAY ENDS AT ONCE: a boundary step of length 0. Not a lost ray. The face reported
    (only for the caller's boundary action) is described below.

(There is no case b. Section 6 of W6-15 walked from a wrong cell by a zero step across the last face left behind START.
With starts outside the mesh that walk makes runs of zero steps before the answer: 16 `start_boundary/edge/out` lines
of the full run on (a) to (c) flagged `repeated`. The candidates of c already hold the line's cell, so the walk is gone;
its special case "left the mesh behind START" went with it.)

**A HELD line** (the validity equality of section 6) is used only if it is also usable in the cell the state names:
with a consumed event, that event is `(entered_via, entered_tri)` and is an ENTERING event of the cell; with none, the
cell holds the line at its origin. Otherwise the line is fresh. (Forced by the delta jumps of the full extra run: a
jump shorter than an ulp onto a face leaves `pos` bit for bit, `locate` names the other side, and the walk looked for
the exit of a cell it never entered: 41 rays `lost:NoExit` of 14,350 jumps, 34 onto a surface and 7 random.) No state,
no tolerance.

**Step 1 on a held line whose state is the outside** (after a Limit in the outside): d1 / d2, consumed = START.

**What a ray of length 0 does (d2), exactly.** The tracker's step is a BOUNDARY step of length 0. In every case `pos` is
not rewritten, the cell of the state is not changed, `flight_valid = 0`, `entered_tri` = none, and **`entered_via` is the
face chosen below or NONE, never what it held before.**

* state in the OUTSIDE: `entered_via` = NONE. No face.
* (step 1c, for comparison: the zero-length step into the candidate cell is a FACE step with `entered_via` = NONE,
  `entered_tri` = none, `flight_valid = 0`, `pos = fl(o + 0 uf)`.)
* state in a cell, choose the face. Candidates: the boundary faces that have a fan triangle within `tol` of `pos`. (i) The
  face of the last LEAVING boundary event behind START (last in the total order), if it is a candidate and `d . n > 0` for
  its plane normal `n` (the face's mean plane, pointing out of the mesh: `f_plane`). (ii) Else the candidate with the
  largest `d . n > 0`, the lowest face id on a tie. (iii) Else NONE.
* **what the caller gets with a face:** that face, its surface and its boundary action, as for any boundary step.
* **what the caller gets with NONE:** a ray that has left the mesh with no face, no surface and no boundary action. A
  vacuum ray loses nothing (it has no length left in the mesh). **At a reflective wall the particle is lost: there is no
  face to mirror on, although the ray does leave.** An implementation must not fill in the previous face.

(ii) is needed where the perturbed line passes just outside a hull edge and crosses NEITHER face (forced by
`reflect/edge` on geometry (a), offset, seed 1, line 2: without it the mirrored ray bounced for ever on the edge x = 99.1,
y = 98.7).

**Two ways into (iii)**, that is, no candidate has `d . n > 0`. Start lines that end this way in the full run (lines,
any start cell, the kinds that are not mirrored): 13,575.

* **The line is tangent to, or lies in, a boundary face**, so the ray does not leave through a face in any useful sense.
  This needs no warped face: 11,378 of the 13,575 are on (a) to (d), which have none, all `start_boundary/*/tan` or
  `in_face/start` lines. The other 2,197 are on (e) and (f) (mostly `tan` and `in_face`, also `tantilt` and 11 `in` or
  `out` starts, 4 of them `out`; which of the two ways each takes was not checked).
* **`d` leaves through a fan triangle of a WARPED face whose mean plane says `d . n <= 0`** (the 58 mirrored lines of
  section 8.2). Witness: f/0.05/offset, seed 1, `reflect/edge`, line 80. After the first mirror, on face 2, `d` points
into face 2 (`d . n = -0.35`) and out through triangle 3 of face 99 (+0.020); the mean plane of face 99 gives -0.009
(walked with the harness's mirror; with the mirror about the hit triangle the fourth review measured -0.37, +0.016 and
-0.012, and the outcome is the same).

**A change of the harness, not of the rule** (stage 8). The text above said "else none" before; the harness wrote
`entered_via` only when it found a face, so the OLD face stayed: on the witness that is face 2, the one just mirrored on,
and `bound.py` mirrored on it again, back and forth, for ever (60 legs run). The harness now does what the text says, and
`bound.py` fails a reflected leg that ends with no face (`noface`): without that flag such a line would pass, since its
last leg of length 0 agrees with the reference. Consequences: section 8.2 and section 8.3.

**THIS USES `tol` IN A DECISION, so it is named:** size `tol` = `tol.linear` (1e-6, the same value `locate` already uses
to enumerate). It decides only which face's action is applied to a ray with no length in the mesh. It cannot turn a
failing chord or cell into a passing one: the exact reference has no chord there either, and the next leg is judged
against its own reference.

**Question for the orchestrator:** should (iii) be a typed error (a lost particle with its cause) rather than a boundary
step with no face? Today's `StepEnd::Boundary` carries a face, a surface and an action. An error there would also turn the
vacuum starts above (13,575 lines) into lost rays, among them `out` starts, which must end without a lost ray.

**Why the cell and the outside agree.** On the perturbed surface every event is one object with one place in one order.
An interior event is in two cells' lists with opposite senses, so in the sum of `net(c)` over ALL cells it cancels:
`sum net(c) = net(boundary events)`. Each `net(c)` is 0 or 1 (cells are closed surfaces that do not overlap). So the
boundary events say "inside" exactly when one cell holds the line, and "outside" exactly when none does. At the next
change, the outside leaves through `(f, j)` and the cell of `f` lists that same `(f, j)` as entering, with the same
`s`: there is nothing to agree on, as in step 4. No tolerance enters a to d1 (`tol` enumerates candidates).

**The three cases of the task.** A start on a boundary face: the float point is on the face, or a few ulp to either
side; the perturbed line is inside (a, c) or outside (d1 with a length of 0 or a few ulp over `d . n`; d2 if it goes out).
A ray from outside: the state is the outside; c finds nothing: d1 or d2. A reflection: the direction differs from
`flight_dir`, so the line is fresh, from the rounded point, in the cell the particle was in: a, c or d as for any
boundary start. A corner (two faces at once): the first mirror leaves a ray of length 0 (d2), the second face is
reported, the second mirror sends it in.

**State: unchanged.** The same 64 bytes (`flight_valid`, `flight_o`, `flight_dir`, `flight_t`, `entered_tri`). "Outside"
is the cell field the tracker has (`CellId::COMPLEMENT`).

**Cost.** d needs a ray query over the boundary faces (the face BVH), behind and ahead of the point, only for a fresh
line that its located cell and the cells near it do not hold. The held-line check adds no query: step 2 lists the
events of the cell anyway, and the check is that `entered_via` is a face of the cell and triangle `entered_tri` is an
entering one for it (the harness computes it apart, which is simpler and slower). Not timed.

**An API point for the orchestrator, not decided here.** For a tracker without a complement, d1 from a state that names
a cell travels a length outside the mesh (0 for a point on the face; up to `ulp / |d . n|` for a grazing entry). The
harness reports it as its own step outside; an implementation would add it to the first step's distance or report it.

## 3. The reference and the judge

`reference.py`: exact rational intersections and exact ray casts (no edge sign, no perturbation, no tolerance), now
also the distance travelled outside before the first chord, and it stops at the first exit from the mesh (a vacuum ray;
a no-op on the convex geometries (a) to (d)). A ray fails if it is lost, its cell sequence differs, a chord or the
outside distance differs by more than `B = 8 eps max(R, 1)`, it repeats zero-length steps, or, where the line is never
inside, it does not end at once (total length at most 1e-9). Since stage 8 a reflected leg that ends with no boundary face
also fails (`noface`): there is no wall to mirror on. It is shown as a sixth count.

**The convention at the start (stated, not decided).** The reference looks at the line from parameter 0 FORWARD only:
it cuts the line at the critical parameters above 0, and the first interval begins at 0, so what is behind the start is
never asked. An exit AT parameter 0 (mesh just behind, outside just ahead) is therefore no exit for it: it judges the line
as one that starts outside, travels the outside distance, enters at the next entry, and ends at the first exit after
that. On a convex hull there is no next entry and both conventions agree; on (e) and (f) they need not. These lines are
counted as failing and also apart (`left` in the result tables; section 8.4).

A line that runs INSIDE a fan triangle (a tangent start on a planar boundary face) has no one right answer: the
reference gives, per interval, the set of cells touching it (the cells of 24 points 2^-200 off the line's point); the
walk must stay in them, and **every change of state must lie at a critical point of the line**: cell to cell, outside to
cell (the entry) and cell to outside (the end of the ray). Such lines are counted apart, never skipped. This judge is
weaker than the ordinary one: between two critical points it accepts either side of the surface.

**Until stage 5 the judge did not check entries and ends** (it dropped the outside before comparing), although this
section and section 5 said it did. The column `midend` of the tables is the new check, with the same bound as for a change
of cell. Nothing else in the judge changed.

## 4. Results

Geometry (e) is (a) with warped BOUNDARY faces (saddle bottom and top), because (a) to (d) have none. Geometry (f) is the
reviewer's grid: 3 x 3 x 3 hexes with every vertex jittered, boundary vertices included, so the hull is not convex at
faces, edges and vertices; it carries every kind but `audit`, `gate` and (when warped) `in_face`. On (a) to (d) the `apex` rows use the apex of a planar
boundary face.

### 4a. The audit's lines and the gate model (the reviewers' scripts, unchanged)

`python3 audit1728.py today flight2 flight2x_w615 flight2x` (lines lost):

| delta | lines | today | flight2 | flight2x of W6-15 (`flight2x_w615`) | flight2x |
|---|---|---|---|---|---|
| 0 | 1,632 | 0 | 0 | 0 | 0 |
| 0.02 | 1,728 | 529 | 1,340 | 1,340 | **0** |
| 0.2 | 1,728 | 630 | 1,295 | 1,295 | **0** |

`python3 ../w615-proto/gate_model.py <rule> <inset>` (failing of 32 runs):

| inset | delta | today | flight2x |
|---|---|---|---|
| 0 | 0.02 / 0.2 | 17 / 17 | **0 / 0** |
| 1e-12 | 0.02 / 0.2 | 18 / 17 | **0 / 0** |

### 4b. The existing full run (four geometries, 4 warps, 2 offsets, 3 seeds), libm-free generators

Lines / per kind: wrong / lost / repeated / chords over B. 420,196 lines in all; the libm-free generators make them.
`run.py` skips lines that run in a surface, so the new judge does not touch it: its line hashes are those of the first version.

| kind | lines | today | flight2x |
|---|---|---|---|
| apex | 40,604 | 107 / 23106 / 16995 / 1771 | 0 / 0 / 0 / 0 |
| spoke | 39,802 | 22 / 10351 / 7036 / 7669 | 0 / 0 / 0 / 0 |
| triplane | 40,464 | 0 / 816 / 0 / 27225 | 0 / 0 / 0 / 0 |
| parallel | 39,803 | 16 / 6071 / 5423 / 4564 | 0 / 0 / 0 / 0 |
| touch | 40,597 | 85 / 27447 / 20271 / 1009 | 0 / 0 / 0 / 0 |
| start_apex | 40,608 | 0 / 32753 / 15903 / 386 | 0 / 0 / 0 / 0 |
| start_spoke | 39,364 | 2881 / 1085 / 339 / 9840 | 0 / 0 / 0 / 0 |
| limit | 40,603 | 41 / 26865 / 22172 / 2190 | 0 / 0 / 0 / 0 |
| scatter | 40,607 | 65 / 13257 / 9230 / 2661 | 0 / 0 / 0 / 0 |
| edge | 28,872 | 0 / 8110 / 0 / 0 | 0 / 0 / 0 / 0 |
| start_edge | 28,872 | 0 / 24032 / 0 / 0 | 0 / 0 / 0 / 0 |

Rows are sums over geometries (a) to (d) of the per-geometry rows of `results/w616-run-full.md`, columns `today` and
`flight2x`. With the libm generators of W6-15 (`run.py --libm`): 419,987 lines, `flight2x` 0 wrong, 0 lost, 0 repeated, 0 chords;
`flight2` 305 lost, 218 repeated, 1,143 chords (the cloud totals of W6-15).

### 4c. The new kinds, full run (6 geometries, 4 warps, 2 offsets, 3 seeds, 100 lines per case, seed and sub-kind)

619,814 judged lines on the six geometries. Each cell: **failing lines** (lost / wrong cell / chord or outside distance
off / repeated / ends or enters mid-face, and a sixth, no face to mirror on, shown where it is not zero); a line may be in
more than one. A line fails if ANY candidate start
cell fails. Per sub-kind and per geometry class: `w615-flight/results/w616-bound-full.md` (the merge of the two jobs of
stage 8). `left` = of the failing `flight2x` lines, those that leave the mesh at their start (section 8.4).

| kind | lines | today | flight2x as of W6-15 | flight2x | left |
|---|---|---|---|---|---|
| start_boundary, inward | 57,600 | 15084 (14965 / 37 / 82 / 7 / 0) | 43093 (43065 / 28 / 0 / 0 / 0) | 13 (0 / 13 / 0 / 0 / 0) | 0 |
| start_boundary, tangent | 57,599 | 30622 (27102 / 3364 / 112 / 2 / 79) | 48827 (44412 / 343 / 118 / 3 / 7675) | 18963 (0 / 342 / 233 / 0 / 18502) | 166 |
| start_boundary, tangent + tilt | 57,512 | 17542 (14691 / 1959 / 892 / 1 / 0) | 44403 (44109 / 290 / 0 / 5 / 0) | 310 (0 / 310 / 0 / 0 / 0) | 128 |
| start_boundary, outward | 57,600 | 14228 (14160 / 68 / 0 / 0 / 0) | 45624 (45591 / 16 / 0 / 17 / 0) | 14 (0 / 14 / 0 / 0 / 0) | 9 |
| enter_outside (aim, graze) | 115,197 | 12498 (9795 / 304 / 2399 / 2 / 0) | 115197 (115197 / 0 / 0 / 0 / 0) | 550 (0 / 0 / 0 / 0 / 550) | 0 |
| reflect | 57,600 | 17028 (15674 / 237 / 1015 / 103 / 0) | 53738 (53528 / 117 / 0 / 93 / 0) | 153 (0 / 1 / 0 / 94 / 0 / 58) | 0 |
| in_face | 24,000 | 11009 (7114 / 3895 / 0 / 0 / 0) | 22324 (20776 / 18 / 171 / 0 / 2668) | 14278 (0 / 0 / 734 / 0 / 13544) | 0 |
| audit (judged against the reference) | 6,894 | 3590 (2182 / 2 / 1405 / 566 / 0) | 6265 (6265 / 0 / 0 / 0 / 0) | **0** | 0 |
| gate | 96 | 74 (62 / 0 / 12 / 6 / 0) | 64 (64 / 0 / 0 / 0 / 0) | **0** | 0 |
| touch_hull, inside, exact | 9,818 | 4161 (122 / 2500 / 1538 / 1 / 0) | 3667 (0 / 2401 / 1266 / 0 / 0) | 3667 (0 / 2401 / 1266 / 0 / 0) | |
| touch_hull, inside, near | 9,795 | 3221 (886 / 733 / 1602 / 1 / 0) | 0 | **0** | |
| touch_hull, enter, exact | 7,111 | 4214 (451 / 2723 / 1040 / 0 / 0) | 7111 (7111 / 0 / 0 / 0 / 0) | 3238 (0 / 2547 / 691 / 0 / 0) | |
| touch_hull, enter, near | 7,137 | 4319 (513 / 2000 / 1806 / 0 / 0) | 7137 (7137 / 0 / 0 / 0 / 0) | **0** | |
| touch_hull, graze, exact | 33,138 | 16195 (1709 / 1195 / 13291 / 0 / 0) | 33138 (33135 / 0 / 0 / 3 / 0) | 16144 (0 / 1468 / 14676 / 0 / 0) | |
| touch_hull, graze, near | 32,579 | 8315 (7279 / 771 / 264 / 1 / 0) | 32579 (32577 / 0 / 0 / 2 / 0) | **0** | |
| touch_hull, cross, exact | 43,123 | 1329 (678 / 57 / 594 / 2 / 0) | 43123 (43123 / 0 / 0 / 0 / 0) | 69 (0 / 69 / 0 / 0 / 0) | |
| touch_hull, cross, near | 43,015 | 16997 (3561 / 216 / 13220 / 1 / 0) | 43015 (43015 / 0 / 0 / 0 / 0) | **0** | |
| all | 619,814 | 180426 (120944 / 20061 / 39272 / 693 / 79) | 549305 (539105 / 3213 / 1555 / 123 / 10343) | 57399 (0 / 7165 / 17600 / 94 / 32596 / 58) | 303 |

`start_boundary`, `enter_outside` and `reflect` on geometry (f) alone (the rows above include them):

| kind, (f) | lines | today | flight2x as of W6-15 | flight2x | left |
|---|---|---|---|---|---|
| start_boundary, inward | 9,600 | 3112 (3048 / 25 / 39 / 7 / 0) | 5341 (5328 / 13 / 0 / 0 / 0) | 13 (0 / 13 / 0 / 0 / 0) | 0 |
| start_boundary, tangent | 9,599 | 7259 (5118 / 2055 / 82 / 0 / 4) | 5800 (5495 / 300 / 0 / 3 / 3) | 334 (0 / 332 / 0 / 0 / 2) | 166 |
| start_boundary, tangent + tilt | 9,542 | 5315 (3031 / 1559 / 725 / 1 / 0) | 5701 (5419 / 278 / 0 / 5 / 0) | 304 (0 / 304 / 0 / 0 / 0) | 128 |
| start_boundary, outward | 9,600 | 3124 (3063 / 61 / 0 / 0 / 0) | 5496 (5463 / 16 / 0 / 17 / 0) | 14 (0 / 14 / 0 / 0 / 0) | 9 |
| enter_outside | 19,200 | 2038 (1822 / 35 / 181 / 2 / 0) | 19200 (19200 / 0 / 0 / 0 / 0) | **0** | 0 |
| reflect | 9,600 | 2129 (1670 / 149 / 230 / 81 / 0) | 8998 (8826 / 103 / 0 / 69 / 0) | 123 (0 / 1 / 0 / 76 / 0 / 46) | 0 |

First failing lines of `flight2x` on (f), one per sub-kind (chords as (cell, length); the walk has no chord in all of them
but `edge/tan`). The full data of each is in the result file under `(kind (f), 'flight2x')`:

| sub-kind | case, seed, line | reference |
|---|---|---|
| start_boundary/vertex/in | f/0.05/offset, 3, 56 | (20, 0.593357) |
| start_boundary/vertex/tan | f/0.00775/offset, 1, 4 | (14, 0.107364) (11, 0.326617) (2, 0.497095) |
| start_boundary/vertex/tantilt | f/0.00775/offset, 1, 13 | (26, 0.433581) |
| start_boundary/vertex/out | f/0.2/origin, 1, 54 | (25, 1.0482) (26, 0.204776) |
| start_boundary/apex/in | f/0.2/offset, 3, 8 | (4, 0.481807) (5, 0.360973) |
| start_boundary/apex/tan | f/0.00775/offset, 1, 23 | (2, 0.539274) |
| start_boundary/apex/tantilt | f/0.00775/offset, 1, 28 | (18, 0.691184) |
| start_boundary/apex/out | f/0.05/offset, 2, 38 | (16, 0.152919) (15, 0.343487) (6, 0.673404) |
| start_boundary/edge/tan (mid-face; walk (8, 0.056819)) | f/0.00775/offset, 2, 25 | admissible cells |
| reflect/face, edge (`noface`) | f/0.05/offset,1,87; f/0.00775/offset,2,69 | - |
| reflect/vertex, apex (`repeated`) | f/0.02/offset,1,82; f/0.05/offset,1,96 | - |

The lines in this run that are not judged by the reference (a chord within a factor 2 of 1e-9): 748. 61,856 lines run
inside a surface and are judged by admissible cells. Lines the generator could not make are counted in the result file
(mostly `apex/graze` on (a) to (d), whose boundary faces are planar, so that no such line exists, and `enter` and `inside`
contacts on (e)).

### 4d. Warp 0 (every face planar), full run

| harness | rule | lines | wrong | lost | chord | mid-face end or entry |
|---|---|---|---|---|---|---|
| `run.py` | `today` and `flight2x` (same: a planar mesh takes the planar path) | 31,834 | 334 | 154 | 7,229 | (skipped by `run.py`) |
| `run.py` | `flight2x_forced` | 31,839 | 0 | 0 | 0 | (skipped by `run.py`) |
| `bound.py`, kinds other than `touch_hull` | `today` and `flight2x` | 16,151 | 695 | 770 | 602 | 0 |
| `bound.py`, kinds other than `touch_hull` | `flight2x_forced` | 16,151 | 0 | 0 | 258, all mid-face | 1,355 |

So the mid-face end is a property of the flight rule, not of warped faces: on a PLANAR mesh the forced rule does it on
1,355 lines and today's rule on none. (13,751 of the 16,151 lines are those of (a) to (e), with the numbers of the
earlier versions; (f), at warp 0 a regular convex grid, adds 2,400.)

The same command makes 4,725 `touch_hull` lines at warp 0 (`graze` and `cross`; section 8.1). `today` = `flight2x` fails
1,041 (32 lost, 55 wrong, 954 chord); `flight2x_forced` fails 421, all of them `graze, exact` ended at the point. So class 1
of the verdict exists on a PLANAR mesh under the rule, and today's tracker ends the same exact `graze` rays there.

Which run made which file of `results/`:

| file | made by |
|---|---|
| `w616-bound-full.md` | jobs `20261222-213449-w616-BOUNDface2-abcd` and `20261222-220540-w616-BOUNDface3-ef` (`ce38ef5c`), `bound.py --merge` of their saved results |
| `w616-bound-warp0.md` | job `...-BOUNDface3-ef`: `bound.py --warps 0 --seeds 1 --n 40 --rules today,flight2x,flight2x_forced` |
| `w616-mirrordiag.md` | job `...-BOUNDface3-ef`: `mirrordiag.py` |
| `w616-run-full.md` | job `20261222-090626-w616-BOUNDfix-main` (`6001f4aa`) |
| `w616-run-warp0.md`, `w616-run-full-libm.md` | job `20261222-090635-w616-BOUNDfix-control` (`6001f4aa`) |
| `w616-extra.md` | job `...-BOUNDface2-abcd`: `extra.py` |
| `w616-mirror0.md` | job `...-BOUNDface2-abcd`: `mirror0.py` |

### 4e. Local and cloud

The quick outputs of the libm-free harness are byte-identical between the laptop (macOS, Python 3.15.2) and the cloud
(Linux, Python 3.12.3). At stage 8, `bound.py --quick` at warp 0.02 and at warp 0, with (f): job
`...-BOUNDface3-ef` against the laptop (file sha256 `b7bc6e94...` and `7926a6b0...`). Audit and gate model were rerun on
the laptop at stage 8 (the counts of 4a, unchanged); their local/cloud identity and that of `run.py` rest on job
`20261222-140851-w616-BOUNDrev3-rest`, and `run.py` was not rerun in full (it reads `entered_via` only after a face
crossing, which did not change). `run.py --quick --libm` differs, which is the defect the review of W6-15 found. The other
full runs were made in the cloud only. Line hashes (sha256): new kinds, merged `cabd7dd6...` (the same lines as before
stage 8), results `fbaf7f7e...`; existing full run libm-free `e9bbff9f...`, libm `dab1b878...` (both equal to the first
version's); extra `cedb9f26...` (jumps and resumes only; unchanged).

## 5. A second rule change: a line that runs in a planar face

The reference of W6-15 skipped every line in the plane of a triangle, so such lines were never measured. The new kind
`in_face` (a line running in a planar face, interior or boundary, of a mixed mesh) showed that `flight2x` LOSES some of
them (`lost:Sense`; 4 of 120 on the quick set, and on a flat mesh with the rule forced, audit line 1656 `NoExit`).
Cause: section 6 of `w615-flight.md` gives a triangle with `n_t . u = 0` the parameter of its projected centroid, which
is not in the order of the perturbed line that the edge signs describe.

**The change:** for a triangle the line lies IN (`n_t . u == 0` and `n_t . (A - o) == 0`, both exact) the parameter is
that of the crossing on the perturbed surface (the limit that already orders equal parameters). No tolerance, no state.
It applies to `flight2x` only.

After it: 0 lost and 0 wrong on `in_face`. Walks of that kind still CHANGE STATE IN THE MIDDLE of a face the line runs
in (the perturbed surface crosses the line there): from one cell to the other (`chord`, 734 lines), or between a cell
and the outside (`midend`, 13,544 lines). In the second case the length tallied is NOT the line's length in the closed
mesh: section 8.3. All stay counted.

## 6. The other clean-ups

* **Generators free of libm** (`lines.py`): decades from a table of literals times a uniform mantissa, angles by rejection
  in the disk, `+ - * /` and `sqrt` only. `run.py --libm` makes the lines of W6-15 as before. The audit's and the gate's
  `cos`/`sin` come from `angles.py` (bits of the laptop; `audit1728.py`, `gate_model.py`, `boundary_*.py` use it).
  Results are sorted by task before aggregation (the "first failing line" depended on completion order), times and job
  counts go to stderr, and each output ends with a hash of its lines.
* **Warp 0** runs on every geometry (`M.warped` is now structural); command and numbers in `w615-flight.md` section 4.
* **`reference.py`** returns "skip" (not a crash) for a line that runs in a fan triangle, and locates a point ahead of the
  start when there is no critical parameter.
* **Scatter lines:** each rule is judged on its own reference; a second leg one rule's reference cannot judge no longer
  drops the line for the other rules (counted under the table). The scatter turn is at the line's structural face.
* `--quick` no longer overrides `--warps`, `--seeds`, `--n` given on the command line.
* `dbg.py` removed (stale). `w615-flight.md` sections 4, 6, 7e, 9, 11 and 12 corrected.

## 7. What the reviews listed as not covered (`extra.py`)

Modelled: `locate`'s choice (`locate_mesh` as read: candidate boxes, `convex_probe`, `generic_probe`, the rank of an ON
cell; without the hint walk, facet trackers, the kd leaf path, and with exact containment for the float ray cast); a
delta jump (the flight fields are left as they were, so the validity equality must drop the line; jumps of length 0, a
random length, and onto the next surface); a state resumed after every step from its fields alone with random Limits
(which is what a region boundary or a Limit hands back). **What the next step does after a jump:** `pos` is not
`fl(o + t uf)`, so the line is fresh from the new point in the cell `locate` gave: step 1 of section 2. A jump of length 0,
or one shorter than an ulp of every coordinate, leaves `pos` bit for bit and passes the validity equality; then the
held-line check of section 2 decides: the line stays if the cell is the one its consumed event enters, else it is fresh.

**A change of the judge, to be decided by the orchestrator.** Before BOUND 8 the full run failed 56 of the 14,350
jumps: the 41 lost rays of section 2 (a rule change) and 15 `chord` flags on jumps of length 0 (errors 3e-14 to 2e-12,
above `B`). Those 15 are gone because the REFERENCE changed, not the rule: it was cast from the rounded `pos`, and is
now cast from the original start, the steps before and after the jump judged as one ray. The argument: a jump of length
0 keeps the held line, so the line walked is the original one, and every other multi-step ray of the harness is judged
on its original line. The bound `B` is unchanged. **Question:** accept this reference for a zero jump, or count the 15.

Full run (`python3 extra.py`): **locate** 123,179 lines, 93,634 of them "outside"; in 326 its choice was not among the
start cells of the full run; 11,658 fail: 8,151 end or enter mid-face (8.3), 3,497 are `touch_hull` lines on (a) to (e) (8.1), 4
`start_boundary` lines on (e) (8.1) and 6 `reflect` lines on (e) (8.2; 3 before stage 8). 211 more change side mid-face from cell to cell.
**Jumps** 14,350 lines (7,440 onto a surface, 3,555 random, 3,355 of length 0): 0 failed (56 before BOUND 8, above).
**Resumed** 18,000 lines: 0 failed. These three use (a) to (e); (f) is not run here.

**For the implementation:** `locate` returns no cell for a boundary start whose direction is tangent or outward, and for
a point outside. `step_once` today fails such a state (`NoCellContainsPoint`) before any exit rule; the rule of section 2
needs the outside state to reach step 1 also in a tracker without a complement, or `locate` to return the cell.

## 8. The failures that remain

### 8.1 A visit of length 0 at a hull point the line holds exactly: the ray ends there (23,495 lines, 8,819 short)

**The class:** the line holds a point `q` of the hull exactly (an apex of a boundary face, a hull vertex, a point of a hull
edge or of a fan spoke), and the PERTURBED surface has a visit of length 0 at `q`, whether the exact line touches or
crosses the boundary there. The rule takes the visit, and since a boundary crossing ends a vacuum ray, the ray ends at
`q`. It needs no hull that is not convex: (a) to (d) are convex.

* the line TOUCHES from inside (perturbed: out and back): the rest of the chord is lost. Hull not convex only: (e), (f).
  It happens to rays that start at the point, that start strictly inside, and to rays that enter from outside and then touch.
* the line TOUCHES from outside (perturbed: in and out): any hull. The ray enters and leaves at `q`. If the line runs in
  the mesh later, that chord is lost; if it never does, the ray reports the outside distance to `q` instead of ending at
  once. On the convex (a) to (d) it is always the second: 8,458 of 19,198 exact `graze` lines, none with a lost chord.
* the line CROSSES INTO the mesh at `q` (outside just before, inside just after; perturbed: in, out, in at one
  parameter, or the like): the rule takes the first visit of length 0 and ends, and the WHOLE chord behind `q` is lost.
  69 of the 14,323 exact `cross` lines on (e) and (f) (apex 40, vertex 29, edge 0), up to 2.04; none of the 28,800 on (a) to (d).

The `reflect` and `enter_outside` rows that are zero (or zero but for the other classes) on (a) to (d) aim unit
directions at hull points: they miss the point by a rounding, so they say nothing about this class.

Earlier versions of this document said first that only a ray starting on a boundary vertex does this, then that only a
touch on a hull that is not convex does. Both were wrong. The 16 lines on (e) named at first
(`start_boundary/vertex`, tangent 10 and tangent + tilt 6) are contacts at the start; they are in the class and lose chord
(8,442 `touch_hull` lines and these 16 are 8,458; with the 360 `start_boundary` and 1 `reflect` lines of (f) below, 8,819; that the exact `graze` lines failing on (a) to (d) are also 8,458
is a coincidence). The first of them: e, warp 0.00775, origin, seed 2,
`start_boundary/vertex/tan`, line 70: `P0 = (-1, 1, 2.00775)`,
`d = (0.15696848487243917, -0.9875739545277187, -0.0076536981475898705)`; the line runs 1.747 outside and then 0.2777 in
cell 1, and the rule ends the ray at the start.

First failing or witness lines (`flight2x`; chords as (cell, length), -1 = outside):

| contact | line | P0; d | rule | reference |
|---|---|---|---|---|
| inside | e/0.2/offset, seed 1, `apex/inside/exact`, line 0 | (99.78464031219482, 100.25781154632568, -0.6999998092651367); (0.3153596878051701, -0.5578115463256808, -1.9073486323684108e-07) | (0, 0.640785) | (0, 1.78953) |
| enter | f/0.02/offset, seed 1, `apex/enter/exact`, line 0 | (100.09693717956543, 101.0584135055542, 0.2871561050415039); (0.010387039184564628, 0.315089098612475, 0.3469096501668293) | (-1, 0.0190825) (6, 0.449677) | (6, 0.913347) (7, 0.0385445), after the same outside distance |
| graze, convex | a/0.00775/origin, second review | (-0.744593620300293, -1.347641944885254, 0.05250072479248047); (-0.25540637969970703, 0.3476419448852539, -0.04475072479248047), start outside | (-1, 0.433693) | no chord: end at once |
| graze, convex, first of the run | a/0.00775/offset, seed 1, `edge/graze/exact`, line 0 | (99.59098148345947, 100.1744613647461, 2.3000001907348633); (-0.49098148345947834, 0.025538635253909092, -1.9073486345888568e-07) | (-1, 0.491645) | no chord |
| cross, first of the run | e/0.05/offset, seed 1, `vertex/cross/exact`, line 88 | (98.53492641448975, 98.54903030395508, 2.2217464447021484); (0.5650735855102482, 0.15096969604492472, 0.028253555297851562), start outside | (-1, 0.585575), end | (1, 1.63559) |
| cross, second review | e/0.2/origin | (-0.5574274063110352, 0.653132438659668, -1.1186485290527344); (0.5574274063110352, -0.653132438659668, 0.11864852905273438), start outside | (-1, 0.866825), end | (0, 1.32718) |
| cross, second review | f/0.2/offset | (102.03907775878906, 101.72163772583008, 0.2741432189941406); (0.11756286621093182, -0.13687210083007528, 0.8556093851725259), start outside | (-1, 0.874427), end | (25, 0.454462) (26, 0.0716553); today's rule walks it correctly |

For the witness of the first `cross, second review` row the boundary events at the point are in, out, in on face 1. The
review's own sample of crossing lines (2,400 per row, its script, run on this harness) gives the same counts it reported:
e/apex 13, e/vertex 2, f/apex 3, f/vertex 3, edges 0, up to 2.119 lost. Its script for the outside contacts on (a) to (d)
also reproduces: 810 of 1,920 vertex and 1,121 of 1,920 edge lines, for both rules.

**A start AT the point** is in the class too. A ray that starts at a hull vertex or apex holds it exactly for ANY
direction, unit directions included, so this is not confined to constructed non-unit directions (the statement below
that lines which miss a point by a rounding do not fail is about lines that START elsewhere). An earlier version said here
that a start at the point going into the mesh fails 1 line on e/vertex and 0 on e/apex, e/edge and (f). **That was
wrong:** the sample kept only starts whose backward extension is OUTSIDE (the script's `if aft==NONE or bef!=NONE:
continue`), and did not say so. All four cases of what is just behind and just ahead of the start (`locate_exact` at
2^-30 of the segment; every `start_boundary` line of the full run; `flight2x` judged / failing / short of length; lines
with `surface` on one side, which lie in a face, are in the result file):

| behind, ahead | (a) to (e) | (f) |
|---|---|---|
| cell, cell | 815 / 0 / 0 | 3,477 / 27 / 27 |
| cell, out | 55,924 / 0 / 0 | 13,292 / 303 / 303 (section 8.4) |
| out, cell | 55,825 / 1 / 1 | 13,323 / 4 / 4 |
| out, out | 37,210 / 29 / 15 | 8,240 / 329 / 329 |

`in` and `out` in the names of the sub-kinds are relative to ONE triangle of the point, so at a vertex they do not say
what is behind or ahead: the `vertex/in` witness below is outside on both sides, and one `vertex/out` line has a cell on
both sides. The 360 failures of (f) that are visits of length 0 at the start, by the boundary events at parameter 0
(E entering, L leaving; behind / ahead in the rule's order): 258 E behind and L ahead and 71 E L ahead (touches from
outside: the later chord is lost), 27 L E ahead (a touch from inside), 4 E behind and L E ahead (crossing in). Witness:
f/0.05/offset, `start_boundary/vertex/in`, seed 3, line 56, `P0 = (100.1166015625, 99.68046875, 1.6440755208333333)`,
`d = (0.9997699572189271, 0.021034620931449945, -0.004192536789933004)`: E L at parameter 0, outside on both sides; the walk
ends at once from every start cell; the reference has (20, 0.593357). The `reflect` line: f/0.2/origin, `reflect/vertex`,
seed 2, line 94, the third mirrored leg starts on a touch from outside (E L at 0) and the reference has (17, 0.0609711)
(26, 0.0751569). The 16 lines of (e) named above are 1 `out, cell` and 15 `out, out`; the other 14 `out, out` failures
there are `edge/tan` lines in a face with a mid-face end or entry (section 8.3), none short.

`python3 bound.py --jobs 8 --n 100`, `flight2x` and today's rule (failing / rays with a shorter chord than the reference
(most missing); apex, vertex and edge summed):

| contact, how, geometries | lines | today | flight2x |
|---|---|---|---|
| inside, exact, e,f | 9,818 | 4,161 / 3,901 (2.302) | 3,667 / 3,667 (2.302) |
| inside, near, e,f | 9,795 | 3,221 / 609 (1.673) | 0 / 0 |
| enter, exact, e,f | 7,111 | 4,214 / 3,577 (2.273) | 3,238 / 3,238 (2.242) |
| enter, near, e,f | 7,137 | 4,319 / 1,468 (2.127) | 0 / 0 |
| graze, exact, a-d | 19,198 | 8,458 / 0 | 8,458 / 0 |
| graze, exact, e,f | 13,940 | 7,737 / 1,192 (2.065) | 7,686 / 1,468 (2.224) |
| graze, near, a-d | 18,902 | 4,200 / 483 (2.8e-8) | 0 / 0 |
| graze, near, e,f | 13,677 | 4,115 / 251 (0.51) | 0 / 0 |
| cross, exact, a-d | 28,800 | 486 / 0 | 0 / 0 |
| cross, exact, e,f | 14,323 | 843 / 58 (2.036) | 69 / 69 (2.036) |
| cross, near, a-d | 28,732 | 13,084 / 1,449 (3.0e-8) | 0 / 0 |
| cross, near, e,f | 14,283 | 3,913 / 202 (2.029) | 0 / 0 |
| all | 185,716 | 58,751 / 13,190 (2.302) | 23,118 / 8,442 (2.302) |

`exact`: `fl(P0 + d) == q` and `d == q - P0` in rationals, so the float line holds `q` (`d` is not a unit vector; today's
lengths are scaled by `|d|`). `near`: `d = unit3(q - P0)`, which misses `q` by about a rounding. **Every one of the 23,118
failures of `flight2x` is an exact line and ends at `q`; no near line fails.** A unit direction can hold a point exactly:
the first reviewer's lines at the origin apex with `P0 = -d/2` do (his 185 of 1,920 reproduce, and all 61 of its
unit-direction failures were checked in rationals). The size of the warp and the offset do not protect: the class is
decided by exact equality, not by size. Whether the visit exists depends on the perturbation, which is seeded by ids: the
outcome is decided by the numbering of the mesh. A contact from inside is not new with the boundary rule
(`flight2x_w615` fails the same lines). The first reviewer's case on the grid (hull vertex 57 at jitter 0.1, not one of the
four warps) also fails: `python3 bound.py --geoms f --warps 0.1` runs that grid.

**A remedy that uses only the NET of the events at the point still ends the rays of section 8.4**, whose net is one
LEAVE.

**The next task needs to know:** this is real track length lost, in a vacuum and at any boundary action (at a mirror the
ray is reflected at a point it only touches or should pass). The rule was NOT changed for it. A remedy must cover the
TOUCH and the CROSSING case: it may not act on a boundary crossing before it has the whole net of the events at that point.
Remedies to design and measure, none chosen: go on after a boundary visit of total length 0 (a new rule: in the crossing
case the visits at `q` net to inside, in the touch case to the side before `q`); or, with a complement cell, continue in
the outside to the next entering event (helps only where there is a complement). **Question for the orchestrator:** which
is wanted.

### 8.2 Geometries (e) and (f): mirrored rays on a warped reflective face (94 `repeated`, 58 `noface`)

**The counts, and why they changed** (stage 8, section 2). Before: 130 lines `repeated` (24 on (e), 106 on (f)). 58 lines of
the `reflect` set reach d2 with no face (12 on (e), 46 on (f)); the harness then mirrored them on the OLD face: 36 of them
were among the 130 and 22 were not flagged at all. With the harness doing what section 2 says they end at once with
`noface`: **94 `repeated` (18 on (e), 76 on (f)) and 58 `noface` (12, 46)**, 152 failing lines, the 130 and the 22.

**Two causes.**

1. `step_once` mirrors about the face's mean plane (`f_plane`), the surface is the fan. A grazing ray that hits a triangle
   tilted against the mean plane can be mirrored to a direction that still points OUT through that triangle: the next leg
   has length 0, is mirrored back, and so on. First: e/0.00775/offset, seed 3, `reflect/apex`, line 86. Today's tracker has the same mirror (103 lines flagged `repeated` under
   today's rule: 22 on (e), 81 on (f)).
2. **This rule's own choice of face (d2) is part of it:** it tests the mean plane (`d . n > 0`), not the triangle, and so
   reports NONE where `d` leaves through a fan triangle. That is so in all 58: with the face chosen by the triangles none
   of them is without a face (on (e), for one: e/0.05/offset, seed 2, `reflect/apex`, line 53).

**The judge's flag (three mirrored legs of length 0 in a row, unchanged) is not proof of a loop.** `mirrordiag.py`
continues the flagged lines for up to 60 legs, "stuck" meaning 20 legs of length 0 in a row. Of the 94 `repeated`, with
the harness's own mirror: 32 advance and then pass (21 after exactly 3 legs of length 0, 11 after 4 to 19), 1 advances
into another failure, 27 end with no face, **34 are stuck** (4 on (e), 30 on (f)).

**A diagnosis, not a rule** (`mirrordiag.py`; `results/w616-mirrordiag.md`, with every line that some variant neither
passes nor ends with no face). The 152 lines, walked with one or two changes:

| variant | passes | exactly 3 zero legs, then advances | 4 to 19, then advances | advances into another failure | ends with no face | stuck |
|---|---|---|---|---|---|---|
| the harness (rule d2, mean-plane mirror) | 0 | 21 | 11 | 1 | 85 (58 at once, 27 later) | 34 |
| mirror about the hit triangle | 141 | 8 | 0 | 0 | 2 | 1 |
| face chosen by the triangles, mean-plane mirror | 22 | 14 | 11 | 1 | 0 | 104 |
| both | 142 | 8 | 0 | 0 | 0 | 2 |

* **The triangle mirror alone is not a cure.** At `69459d14` (stale face) 11 lines still repeated with it: 8 are true
  corners, exactly 3 legs of length 0 and then the ray advances (1 on (e), 7 on (f); for them the flag is a false alarm
  once the triangle mirror is used), and 3 never advance (59 legs of length 0 in a row): f/0.05/origin seed 1
  `reflect/vertex` line 5, f/0.05/offset seed 1 `reflect/edge` line 80, f/0.2/origin seed 1 `reflect/vertex` line 56.
  With the harness corrected the 8 are unchanged, line 56 is still stuck, and lines 5 and 80 end with no face instead of
  looping: the ray is dropped, which is no cure either.
* **The face choice of d2 is part of the cause.** With the triangle mirror AND the face chosen by the triangles, line 80
  passes; lines 5 and 56 are stuck (repeats on (f) with the triangle mirror: 10 at `69459d14`, 9 with the triangle choice).
* **The triangle choice alone is much worse** under the tracker's mirror (104 stuck against 34): it gives a face to mirror
  on whose mean plane does not turn the ray back. So it is not proposed as a change of the rule: a change of the choice
  and of the mirror go together, and they are not designed or measured here beyond this table. Two stuck lines remain
  with both; they are a result.

### 8.3 Lines that run in a face: the state changes mid-face

A line lying in a face of the mesh is in the interface over a stretch: between two cells, or between a cell and the
outside. The perturbed surface crosses such a line somewhere in the face.

* **Cell to cell** (967 lines): the first part goes to one cell, the rest to the other. Both cells are admissible and the
  split is arbitrary. At least 853 of them carry no end or entry flag, and only for those is the total length right: up to
  114 (`start_boundary`, `edge/tan` and `vertex/tan`) also change to or from the outside mid-face.
* **Cell to outside or back** (32,596 lines; END mid-face on 19,995, ENTER mid-face on 16,567, some on both): the ray ends, or starts to
  count, at a point of the face that is no feature of the line. Both sides are admissible there, so neither is a wrong
  cell; but the length tallied for a line in a boundary face is arbitrary, anywhere from nothing to the whole stretch.

Per kind, the lines that run in a surface ((a) to (e); (f) has 6 such lines and 2 mid-face ends, both in the `tan` sub-kinds of
`flight2x`; failing lines, of which mid-face end or entry):

| kind | in a surface / judged | today: failing (mid-face) | flight2x: failing (mid-face) |
|---|---|---|---|
| start_boundary/face/tan | 11,514 / 12,000 | 5,280 (0) | 5,385 (5,385) |
| start_boundary/edge/tan | 8,990 / 12,000 | 6,372 (36) | 4,172 (4,114) |
| start_boundary/vertex/tan | 5,805 / 12,000 | 8,392 (39) | 3,506 (3,435) |
| start_boundary/apex/tan | 9,600 / 12,000 | 3,319 (0) | 5,566 (5,566) |
| enter_outside/apex/graze | 746 / 11,997 | 3,268 (0) | 550 (550) |
| in_face/start | 12,000 / 12,000 | 5,322 (0) | 5,571 (5,277) |
| in_face/through | 12,000 / 12,000 | 5,687 (0) | 8,707 (8,267) |

(The `failing` of these rows is of all lines of the kind, in a surface or not.) Over these seven kinds today's rule fails
37,640 lines, in another way (lost rays and wrong cells; it almost never ends mid-face), and `flight2x` 33,457. Kind by
kind `flight2x` fails MORE lines than today's rule on `face/tan`, `apex/tan`, `in_face/start` and `in_face/through`.
The flight rule does this
on planar meshes too (section 4d). Example: `a/0.00775/origin`, `start_boundary/edge/tan`, seed 1, line 0:
`P0 = (1, -0.4435, -1)`, `d = (0, 1, 0)` ends at 0.1595; the only critical points are 0 and 1.4435.

**Consequences.** At a VACUUM face the particle leaks in the middle of the face: the stretch from there to the next
feature of the line (up to 1.85 in the sample) is tallied in no cell. At a MIRROR the line is in the face, so
`d . n == 0` exactly (all 1,986 sampled), the mirrored direction is the old one, and the fresh line from the same point
finds the same perturbed crossing. `python3 mirror0.py` (10 lines per case, seed and kind; 1,986 mid-face ends): **721
make five mirrored legs of length 0 (stuck)**, **1,066 are dropped after a mirror with no boundary face** (the next leg is
a ray of length 0 and `d . n > 0` holds for no face, section 2 d2 (iii)), 43 advance after one leg of length 0, 156
advance at once. Earlier versions said 1,674 stuck and 237 and 75 advancing: the harness then mirrored on the old face
where it found none (stage 8). In a transport code the stuck ones are an endless loop of zero steps until a step limit.

**Question for the orchestrator:** is an arbitrary point of a face the line runs in an acceptable place to change state?
If not (and the mirror loop says at least the outside case is not), the rule needs a tie-break that puts a whole in-face
stretch on one side: a new rule to design and measure.

### 8.4 A ray that leaves the mesh at its start (303 lines, all on (f))

The mesh is just behind the start and the outside just ahead, and there is ONE boundary event at parameter 0, a LEAVE.
`flight2x` ends the ray at once, which is what the task asks of an outward start. The reference (section 3) does not see
an exit at parameter 0 and demands the chord of a later re-entry, so the line is counted as failing. On the witness today's
rule, in a state naming the OUTSIDE, travels on to the re-entry; `flight2x` ends it also from the outside: traced from start -1, step 1c of
section 2 finds the candidate cell 15 with `net == 1` (a zero step into it, step kind `face`), and the next step leaves it
at parameter 0 (step kind `boundary`, length 0). Witness: f/0.00775/origin, `start_boundary/apex/tan`, seed 1, line 0: from the
start cell -1 today's rule gives (-1, 0.899149) (6, 0.100947), equal to the reference; `flight2x` ends with length 0.

**Question for the orchestrator, not decided here: does a ray that leaves at its start end there, (a) for a state naming
a cell, and (b) for a state outside?** For (a): of the same 3,681 lines of (f) with one LEAVE ahead, today's rule fails 1,157 and is short of length on 296.
(The `start_boundary` lines of (f) are 38,400 generated; 38,341 are judged, 59 skipped by the reference.)

If yes to both, these 303 lines are not failures (and the reference needs that
convention, argued on its merits, not to make them pass); if no to (b), the rule needs a case for it.

## 9. What is NOT covered

* Python only: nothing compiled, no timing; the exact parameter and the tie order are not `sm-math`'s (section 2 of
  `w615-flight.md`). The boundary events need a BVH ray query over the boundary faces.
* Meshes: constructed, one-quad fans, warped faces with 4 vertices; no BEAVRS, no T-junctions, no multi-volume or
  complement region with holes.
* **A ray that leaves the mesh and comes back is judged only up to its first exit** (a vacuum ray). On a hull that is not
  convex the later chords of a tracker with a complement cell are not judged, and the continuation in the outside after a
  boundary crossing is not modelled.
* `touch_hull`: apexes, vertices, and points of ring edges and spokes at 1/4, 1/2, 3/4 where representable. Lines that
  hold two such points, or run along a hull edge, are only met through the other kinds. Point contacts between two cells
  inside the mesh were not made a kind. `cross` is made only as entry from outside (a line leaving at the point ends there
  rightly) and only with the start outside; a start AT the point is measured through `start_boundary` and its split by what is behind and ahead (section 8.1), not through a kind of its own. Lines that lie in a surface are not made here. Each
  `touch_hull` line is started from the one cell that exactly holds its start (for `graze` and `cross`: the outside), not
  from the cells within `tol` of it.
* Reflection with the mean plane normal of the face, as the tracker; periodic (`Wrap`) faces, albedo and white boundaries,
  segment replay (`segments.rs`), `C_BVH` cells, instanced worlds (`world.rs`), `smrt_set_state` with a foreign struct:
  not modelled. `mirror0.py` measures the mirror for `flight2x` only.
* `run.py`, `extra.py` and `mirror0.py` were not run on geometry (f). `in_face` runs on it at warp 0 only.
* The class of a start by what is behind and ahead is made for `start_boundary` only, at 2^-30 of the segment. `extra.py` (locate's choice) does now include the `graze` and `cross` kinds on (a) to (e). On the `exact` rows today's rule runs with a direction that is not a unit vector (its lengths scaled by `|d|`).
* WHICH face is reported for a ray of length 0 is not judged by a reference: only that the mirrored legs are right and,
  since stage 8, that a reflected leg has a face at all. On lines that are not mirrored a ray with no face fails nothing
  (vacuum); `bound-full` lists them by kind (mostly lines tangent to or in a boundary face), and behind a reflective wall
  each would be lost. The face choice by triangles is measured only on the 152 flagged lines (section 8.2), not as a rule.
* Lines in surfaces are judged by admissible cells between critical points (weaker, section 3). Lines with a chord within a
  factor 2 of 1e-9 are not judged.
