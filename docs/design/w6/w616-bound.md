# W6-16 BOUND: the flight-line rule at the boundary of the mesh (ruling F29 item 1a)

Base `a6d8f322`. A measurement on constructed meshes in Python; nothing from the user's own models. No file of
`crates/` is touched: the tracker is NOT changed. Harness: `w615-flight/` (continued).

## 0. Status (each commit updates this table)

| stage | content | state |
|---|---|---|
| 1 | the boundary rule, implemented; audit, gate model, new line kinds (quick set) | done: zero failures (sections 3, 4) |
| 2 | full run in the cloud (legacy four geometries, new kinds) | job `20261222-013723-w616-bound-full`, not yet read |
| 3 | clean-ups of the reviews; generators free of libm | open |
| 4 | delta jump, region boundary, `locate`'s choice | open |

## 1. The defect

`flight2x` (`w615-flight.md` section 6) has no case for a line that is in no cell at its start: a start on a boundary
face, a ray from outside, the restart after a reflection. It raises `NoCell` / `Parity`: 1,340 of the 1,728 audit lines
at delta 0.02 and 1,295 at 0.2 (today's rule: 529 and 630).

## 2. The rule (replaces step 1 of `w615-flight.md` section 6; steps 2 to 4 stand, with 4' below)

Words: a BOUNDARY FACE has no cell on its right. The OUTSIDE is the state "in no cell" (the complement cell of a
tracker that has one). An event `(s, f, j, outward)` and the total order of events are those of section 6; START is the
origin of a fresh line, and an event is BEHIND START if `s < 0`, or `s == 0` and its parameter on the perturbed surface
is negative. `net(c)` = entering minus leaving events of cell `c` behind START.

**The events of the outside** are the crossings of the boundary faces on the line, in the same total order. It is not a
new computation: a boundary event is the same `(s, f, j)`, with the same tie key, in the list of the face's one cell.

**Step 1, a FRESH line** (`o = pos`, `flight_t = 0`, consumed = START), in the cell `c` the state names (`c` may be the
outside):

* a. `c` a cell and `net(c) == 1`: the line is in `c`; go to step 2. (`net` outside {0, 1}: lost `Parity`.)
* b. `net(c) == 0`, the last event of `c` behind START leaves through an INTERIOR face: a zero-length step into the
  neighbour, entered through that event (as in section 6).
* c. otherwise: among the cells `locate` can return for the point (a face within `tol`), the one with `net == 1`: a
  zero-length step into it (as in section 6).
* d. no candidate has `net == 1`: THE LINE IS OUTSIDE AT START. Check `net` of the boundary events behind START: it must
  be 0 (else the candidates missed a cell: lost `Candidates`, never seen). Then:
  * d1. there is a boundary event AHEAD (not behind START): the first one must be entering (else lost `Sense`). Travel
    outside to it (length `max(fl(s), flight_t) - flight_t` times `|u|`), into the face's cell, `entered_via = f`,
    `entered_tri = j`: the line is held and step 2 goes on from that event. If the length exceeds `max_dist`: a Limit
    in the outside (`pos = fl(o + t' uf)`, state cell = outside, `entered_via = entered_tri = NONE`).
  * d2. no boundary event ahead: THE RAY ENDS AT ONCE: a boundary step of length 0. Not a lost ray. The face reported
    (only for the caller's boundary action) is described below.

**Step 1 on a held line whose state is the outside** (after a Limit in the outside): d1 / d2, consumed = START.

**Step 4', leaving through a boundary face at an event BEHIND START** (a fresh line that walked forward from a wrong
cell by zero steps): not a boundary crossing of the particle. State = outside, line held, continue with d.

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
`s`: there is nothing to agree on, as in step 4. No tolerance enters a to d1.

**The three cases of the task.** A start on a boundary face: the float point is on the face, or a few ulp to either
side; the perturbed line is inside (a) or outside (d1 with a length of 0 or a few ulp over `d . n`; d2 if it goes out).
A ray from outside: the state is the outside; c finds nothing, d1 or d2. A reflection: the direction differs from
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
