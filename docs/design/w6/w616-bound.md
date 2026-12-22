# W6-16 BOUND: the flight-line rule at the boundary of the mesh (ruling F29 item 1a)

Base `a6d8f322`. A measurement on constructed meshes in Python; nothing from the user's own models. No file of
`crates/` is touched: the tracker is NOT changed. Harness: `w615-flight/` (continued).

## 0. Status (each commit updates this table)

| stage | content | state |
|---|---|---|
| 1 | the boundary rule, implemented; audit, gate model, new line kinds (quick set) | done (sections 2 to 4) |
| 2 | clean-ups of the reviews; generators free of libm; lines in a planar face (a rule change) | done (sections 5, 6) |
| 3 | delta jump, resumed state, `locate`'s choice | done, quick set (section 7) |
| 4 | full run in the cloud | jobs `20261222-014531-w616-bound-main`, `20261222-014540-w616-bound-control`; not yet read |

How to run (from `docs/design/w6/w615-flight/`): `sh w616.sh <outdir> <jobs> quick` prints every table on the quick set
in about two minutes on a laptop; `sh w616.sh <outdir> <jobs>` adds the full runs (the cloud: parts `main` and
`control`); `python3 extra.py --quick` for section 7.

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
line that its located cell and the cells near it do not hold. Not timed.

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

### 4b. The new kinds, quick set

(warp 0.02, 2 offsets, seed 1, 5 geometries. Full run: section 8.)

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
`fl(o + t uf)`, so the line is fresh from the new point in the cell `locate` gave: step 1 of section 2. A jump of length 0
keeps the line.

`python3 extra.py --quick`: locate 600 lines, 0 failed (1 mid-face side switch), 415 of them "outside"; its choice was
always among the start cells the full run uses. Jumps 90 lines, 0 failed. Resumed 120 lines, 0 failed.

**For the implementation:** `locate` returns no cell for a boundary start whose direction is tangent or outward, and for
a point outside. `step_once` today fails such a state (`NoCellContainsPoint`) before any exit rule; the rule of section 2
needs the outside state to reach step 1 also in a tracker without a complement, or `locate` to return the cell.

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
