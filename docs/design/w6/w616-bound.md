# W6-16 BOUND: the flight-line rule at the boundary of the mesh (ruling F29 item 1a)

Base `a6d8f322`. A measurement on constructed meshes in Python; nothing from the user's own models. No file of
`crates/` is touched: the tracker is NOT changed. Harness: `w615-flight/` (continued).

## VERDICT

**NOT zero on everything.** With the boundary rule of section 2:

* **Zero** on the reviewers' scripts (audit 0 of 1,728 at both deltas; gate model 0 of 32 at inset 0 and 1e-12), on
  the existing full run of the four geometries (420,196 lines libm-free; 419,987 libm), and, on geometries (a) to (d),
  zero lost, zero wrong cell and zero repeated on every new kind.
* **Not zero, three classes** (366,957 new lines):
  1. 16 wrong on geometry (e) (warped boundary faces, hull not convex): a ray that starts on a boundary VERTEX. The
     perturbed surface gives it a visit of length 0 there and the rule ends the ray; the exact line enters only further
     on. Section 8.1.
  2. 24 `repeated` on geometry (e): a REFLECTIVE warped boundary face mirrored about its mean plane can send a
     grazing ray straight out again, for ever. Every leg agrees with the reference; the loop is in the mirror, not in
     the flight rule. Section 8.2.
  3. 967 chord flags, all on lines that RUN IN a face (kinds `in_face` and `tangent`; (b), (c), (d)): the walk changes
     side in the middle of the face. All 967 are of this sort. No lost ray, no wrong cell. Section 8.3.

## 0. Status and how to run

| stage | content | state |
|---|---|---|
| 1 | the boundary rule; audit, gate model, new line kinds | done (sections 2 to 4) |
| 2 | clean-ups of the reviews; generators free of libm; lines in a planar face (a rule change) | done (sections 5, 6) |
| 3 | delta jump, resumed state, `locate`'s choice (a rule change) | done (section 7) |
| 4 | full runs in the cloud | done: jobs `20261222-062255-w616-bound-final`, `20261222-062303-w616-bound-ctlfinal` (c3d-standard-8) |

From `docs/design/w6/w615-flight/`: `sh w616.sh <outdir> <jobs> quick` prints every table on the quick set (about two
minutes on a laptop, every kind); `sh w616.sh <outdir> <jobs>` adds the full runs (hours on a laptop; the cloud runs
its parts `main` and `control`); `python3 extra.py` (`--quick`) for section 7.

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

**Which face a ray of length 0 reports** (d2, state in a cell). Only the caller's action (mirror, vacuum) reads it; no
chord and no cell depends on it. Among the boundary faces within `tol` of `pos`: the face of the last leaving event
behind START if `d . n > 0` for its plane normal `n`; else the face with the largest `d . n > 0` (lowest id on a tie);
else none. The second choice is needed where the perturbed line passes just outside a hull edge and crosses NEITHER
face (forced by `reflect/edge` on geometry (a), offset, seed 1, line 2: without it the mirrored ray bounced for ever
on the edge x = 99.1, y = 98.7).

**THIS USES `tol` IN A DECISION, so it is named:** size `tol` = `tol.linear` (1e-6, the same value `locate` already uses
to enumerate). It decides only which face's action is applied to a ray with no length in the mesh. It cannot turn a
failing chord or cell into a passing one: the exact reference has no chord there either, and the next leg is judged
against its own reference.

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
inside, it does not end at once (total length at most 1e-9).

A line that runs INSIDE a fan triangle (a tangent start on a planar boundary face) has no one right answer: the
reference gives, per interval, the set of cells touching it (the cells of 24 points 2^-200 off the line's point); the
walk must stay in them and change cell only at a critical point of the line. Such lines are counted apart, never
skipped. This judge is weaker than the ordinary one: it accepts either side of the surface.

## 4. Results

Geometry (e) is new: (a) with warped BOUNDARY faces (saddle bottom and top), because (a) to (d) have none. It is the
only geometry where "the apex of a warped boundary face" exists; on (a) to (d) the `apex` rows use the apex of a planar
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

### 4c. The new kinds, full run (5 geometries, 4 warps, 2 offsets, 3 seeds, 100 lines per case, seed and sub-kind)

366,957 judged lines. Cells: lost / wrong cell / chord or outside distance off / repeated. A line fails if ANY
candidate start cell fails (every cell with a face within 1e-6 of the start, and "outside"). Per sub-kind (where: face,
edge, vertex, apex): `w615-flight/results/w616-bound-full.md`.

| kind | lines | today | flight2x as of W6-15 | flight2x |
|---|---|---|---|---|
| start_boundary, inward | 48,000 | 11917 / 12 / 43 / 0 | 37737 / 15 / 0 / 0 | **0 / 0 / 0 / 0** |
| start_boundary, tangent | 48,000 | 21984 / 1309 / 30 / 2 | 38917 / 43 / 118 / 0 | 0 / 10 / 233 / 0 |
| start_boundary, tangent + tilt | 47,970 | 11660 / 400 / 167 / 0 | 38690 / 12 / 0 / 0 | 0 / 6 / 0 / 0 |
| start_boundary, outward | 48,000 | 11097 / 7 / 0 / 0 | 40128 / 0 / 0 / 0 | **0 / 0 / 0 / 0** |
| enter_outside (aim, graze) | 95,997 | 7973 / 269 / 2218 / 0 | 95997 / 0 / 0 / 0 | **0 / 0 / 0 / 0** |
| reflect | 48,000 | 14004 / 88 / 785 / 22 | 44702 / 14 / 0 / 24 | 0 / 0 / 0 / 24 |
| in_face | 24,000 | 7114 / 3895 / 0 / 0 | 20776 / 18 / 171 / 0 | 0 / 0 / 734 / 0 |
| audit (judged against the reference) | 6,894 | 2182 / 2 / 1405 / 566 | 6265 / 0 / 0 / 0 | **0 / 0 / 0 / 0** |
| gate | 96 | 62 / 0 / 12 / 6 | 64 / 0 / 0 / 0 | **0 / 0 / 0 / 0** |

Rows are sums of the rows of `w616-bound-full.md` over the places (face, edge, vertex, apex) and, for
`enter_outside` and `in_face`, over their two forms. Not judged, by the reference only: 51 lines (a chord within a factor 2 of 1e-9). 60,655 lines run inside a surface
and are judged by admissible cells.

### 4d. Warp 0 (every face planar), full run, job `20261222-062303-w616-bound-ctlfinal`

| harness | rule | lines | wrong | lost | chord |
|---|---|---|---|---|---|
| `run.py` | `today` and `flight2x` (same: a planar mesh takes the planar path) | 31,834 | 334 | 154 | 7,229 |
| `run.py` | `flight2x_forced` | 31,839 | 0 | 0 | 0 |
| `bound.py` | `today` and `flight2x` | 13,751 | 654 | 597 | 587 |
| `bound.py` | `flight2x_forced` | 13,751 | 0 | 0 | 190, all mid-face |

Files: `results/w616-run-warp0.md`, `w616-bound-warp0.md`, `w616-run-full-libm.md`, `w616-extra.md`.

### 4e. Local and cloud

The quick outputs of the libm-free harness (audit, gate model, `bound.py`, `run.py`, both at warp 0.02 and 0) are
byte-identical between the laptop (macOS, Python 3.15.2) and the cloud (Linux, Python 3.12.3). `run.py --quick --libm`
differs, which is the defect the review found. The full run of `extra.py` was made on both and prints the same line
hash and counts. The other full runs were made in the cloud only. Two cloud runs of the full tables
(before and after BOUND 8) gave identical `bound.md` and `run-full.md`. Line hashes (sha256): boundary run
`84edee53...`, results `07ec0068...`; existing full run libm-free `e9bbff9f...`, libm `dab1b878...`; extra `cedb9f26...`.

## 5. A second rule change: a line that runs in a planar face

The reference of W6-15 skipped every line in the plane of a triangle, so such lines were never measured. The new kind
`in_face` (a line running in a planar face, interior or boundary, of a mixed mesh) showed that `flight2x` LOSES some of
them (`lost:Sense`; 4 of 120 on the quick set, and on a flat mesh with the rule forced, audit line 1656 `NoExit`).
Cause: section 6 of `w615-flight.md` gives a triangle with `n_t . u = 0` the parameter of its projected centroid, which
is not in the order of the perturbed line that the edge signs describe.

**The change:** for a triangle the line lies IN (`n_t . u == 0` and `n_t . (A - o) == 0`, both exact) the parameter is
that of the crossing on the perturbed surface (the limit that already orders equal parameters). No tolerance, no state.
It applies to `flight2x` only.

After it: 0 lost and 0 wrong on `in_face`. The remaining `chord` flags of that kind are walks that CHANGE SIDES IN THE
MIDDLE of a face the line runs in (the perturbed surface crosses the line there): the line is in the interface, both
cells are admissible, the total length is right, but the chord of each of the two cells is not defined by the geometry.
The judge counts them as chord failures and they stay counted (its criterion was not changed); a diagnosis line under
each table says how many of the chord failures are of this sort. Whether they are failures is a question for the
orchestrator: a tracker with exact predicates cannot prefer a side without a rule about surfaces that the mesh does not
have.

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

Full run (`python3 extra.py`): **locate** 89,990 lines, 62,635 of them "outside"; in 9 its choice was not among the
start cells of the full run; 7 fail, all on (e) and of the classes 8.1 and 8.2; 242 mid-face side changes (`extra.py`
counts these apart; `bound.py` counts them as chord failures, section 8.3). **Jumps**
14,350 lines (7,440 onto a surface, 3,555 random, 3,355 of length 0): 0 failed (56 before BOUND 8, above). **Resumed** 18,000 lines: 0 failed.

**For the implementation:** `locate` returns no cell for a boundary start whose direction is tangent or outward, and for
a point outside. `step_once` today fails such a state (`NoCellContainsPoint`) before any exit rule; the rule of section 2
needs the outside state to reach step 1 also in a tracker without a complement, or `locate` to return the cell.

## 8. The failures that remain

### 8.1 Geometry (e): a zero-length visit at a boundary vertex hides the later chord (16 wrong)

First line: e, warp 0.00775, origin, seed 2, `start_boundary/vertex/tan`, line 70: `P0 = (-1, 1, 2.00775)`,
`d = (0.15696848487243917, -0.9875739545277187, -0.0076536981475898705)`. The EXACT line is not inside the mesh at the
start: it travels 1.747 outside and then runs 0.2777 in cell 1, which is what the reference says (it stops at the first
exit after that). The PERTURBED surface has one more thing the exact line lacks: a visit of length 0 to cell 1 at the
start vertex. The rule enters and leaves it, and in a vacuum the ray ends there. It does so from both start states, cell
1 and outside (from outside, d1 takes the vertex entry first), so classing the start differently does not help. Whether
such a visit exists depends on the perturbation, which is seeded by ids: the outcome of this ray is decided by the
numbering of the mesh. **The next task needs to know:** with a complement cell the outside state must go on after the
consumed exit to the next entering boundary event, which gives the later chord (not modelled; the harness is a vacuum).
In a vacuum a remedy would be to go on after a visit of total length 0, which is a new rule to design and measure.
**Question for the orchestrator:** which is wanted. Convex hulls (a) to (d) have no such line.

### 8.2 Geometry (e): the mirror on a warped reflective face (24 repeated)

`step_once` mirrors about the face's mean plane (`f_plane`), the surface is the fan. A grazing ray that hits a triangle
tilted against the mean plane can be mirrored to a direction that still points OUT through that triangle: the next leg
has length 0, is mirrored back, and so on (first: e, 0.00775, offset, seed 3, `reflect/apex`, line 86). The rule's
answer on every leg is the reference's. Today's tracker has the same mirror (1 to 11 lines per `reflect` sub-kind are
flagged `repeated` for every rule). Cure, outside this task: mirror about the normal of the entered triangle, which the state now
names (`entered_tri`). Some of the 24 may be true corners of three faces (three mirrors of length 0 are correct there
and the harness flags three in a row); it was not split on the full run.

### 8.3 Lines that run in a face: the side changes mid-face (967 chord flags)

A line lying in a face of the mesh is in the interface of two cells over a stretch. The perturbed surface crosses such a
line somewhere in the face, so the walk may give the first part to one cell and the rest to the other. Total length and
both cells are right; the split is arbitrary. The judge counts it (its criterion was not changed). Today's tracker shows
none of these flags on the same lines, but loses or mis-places 11,009 of the 24,000
`in_face` lines instead. **Question for the orchestrator:** is an arbitrary split of a chord inside an interface a
failure? If yes, the rule needs a tie-break that prefers one side for a whole face, which is a new rule to design and
measure.

## 9. What is NOT covered

* Python only: nothing compiled, no timing; the exact parameter and the tie order are not `sm-math`'s (section 2 of
  `w615-flight.md`). The boundary events need a BVH ray query over the boundary faces.
* Meshes: constructed, one-quad fans, warped faces with 4 vertices; no BEAVRS, no T-junctions, no multi-volume or
  complement region with holes; a line that leaves and re-enters is judged only up to its first exit.
* Reflection with the mean plane normal of the face, as the tracker; periodic (`Wrap`) faces, albedo and white boundaries,
  segment replay (`segments.rs`), `C_BVH` cells, instanced worlds (`world.rs`), `smrt_set_state` with a foreign struct:
  not modelled.
* The faces reported for a ray of length 0 are not judged by a reference (only that the mirrored legs are right).
* Lines in surfaces are judged by admissible cells (weaker, section 3). Lines with a chord within a factor 2 of 1e-9 are
  not judged.
