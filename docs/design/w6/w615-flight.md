# W6-15 PROTOA: an executable prototype of the flight-line rule (ruling F27 item 3b)

Base `50c20311`. Public decks only: constructed meshes (the slanted wedge block of `w613-audit.md`, three more built in
`w615-flight/geoms.py`); nothing from the user's own models. No file of `crates/` is touched: the tracker is NOT changed.
Python 3 standard library only (`fractions`), harness in `docs/design/w6/w615-flight/`.

STATUS (staged commits; each commit updates this table): see section 0.

## 0. Status

| stage | content | state |
|---|---|---|
| 1 | independent reference, today's rule, geometry (a), before-table | done (commit 1) |
| 2 | the flight-line rule (as written, repaired, repaired in every cell) on geometry (a) | done (section 7a) |
| 3 | geometry (b), the slanted wedge block | done (section 7b) |
| 4 | geometry (c), four cells around an edge, A to B to C | done (section 7c) |

## 1. How to run

```
cd docs/design/w6/w615-flight
python3 run.py --quick                  # fixed subset: warp 0.02, seed 1, 220 lines per case, both offsets; a few minutes on a laptop
python3 run.py --geoms a --rules today  # one geometry, one rule (the stage-1 table)
python3 run.py --jobs 8 --out full.json > full.md     # the FULL run: 4 warps x 2 offsets x 3 seeds x 4 geometries, >= 4,000 judged lines per case and seed
python3 audit1728.py today              # today's rule against the W6-13 audit's 1,728 lines per delta (check of the harness)
```

Files: `core.py` (exact arithmetic, line pair, edge signs, mesh model, fan crossings), `geoms.py` (the geometries),
`reference.py` (the independent reference), `today.py` (today's rule, line by line), `lines.py` (seeded line generators),
`run.py` (driver, judge, tables), `audit1728.py`; later stages add `flight.py` (the rule). Every line is generated from
`random.Random(crc32("seed/case/kind/index"))`; one run is reproducible bit for bit (the tables below are the output of
exactly these commands).

## 2. What is float and what is exact in the prototype

FLOAT, as the tracker holds it (Python floats are IEEE doubles, no FMA, same operation order as the Rust): vertex
coordinates, the apex (`sum / n` of the ring), `pos`, `dir`, the rebuilt pair `(o, o2 = fl(o + d))`, today's crossing
parameter (`tri_t`), `tie_width`, `tol` (1e-6, `sm-geom-api` default), `GRAZE_COS` (1e-9), the planarity flag
(`planarity_tol` 1e-9), the plane of a face (area-weighted normal about the apex) and the Cyrus-Beck exit of a convex
all-planar cell.

EXACT (rationals), what the tracker decides with exact predicates: the edge signs `orient3d(o, o2, a, b)` of the fan
(the sign of `d . ((a - o) x (b - o))`, float filter with a conservative bound, exact on the rest), hence the set of
fan triangles a line pair crosses and their sense. An exact zero is resolved by a symbolic perturbation. DEVIATION FROM
THE TRACKER, said plainly: `sm-math`'s `orient3d_sos_noalloc` is not ported; the prototype displaces every vertex `v`
by `EPSIL * w(v)` with `EPSIL = 2^-400` and `w(v)` a fixed integer vector that depends on the vertex id only, and takes
the sign of the exact determinant. Both are a consistent symbolic displacement of the SURFACE, with the two line points
the unperturbed ones; the rule needs only that property (one perturbed line, the same for every caller). The two
orders of events at an exact tie are not the same as sm-math's.

The flight rule (stage 2) additionally needs EXACT crossing parameters and an exact order of events, which the tracker
does not have today (section 5 of the later stages).

## 3. The reference (independent of every rule under test)

`reference.py` uses no edge sign of a line pair, no perturbation, no cluster, no tolerance and no tracker code. For the
exact line through the two floats `P0` and `P1 = fl(P0 + dir)` (the pair the tracker is given at the start of a ray):

* every fan triangle of every face is intersected exactly (rational plane intersection, closed barycentric test); the
  parameters of the intersections are the critical parameters (a closed triangle: a touch at an edge or the apex counts);
* between two consecutive critical parameters the line meets no surface; the cell there is `locate_exact` of the
  midpoint: an exact ray cast from the midpoint along an axis (then along generic rational directions when a cast
  meets an edge or a vertex of the fan), the cell on the near side of the FIRST fan triangle hit (the loop normal runs from `left` to
  `right`); no hit means outside. The orientation of every face and the consistency of the cells are self-checked at
  build time (apex +- 1e-4 along the normal returns `left` and `right`, all geometries, both offsets);
* the chord of a cell is the exact length of its intervals; the cell sequence keeps chords above 1e-9 and merges equal
  neighbours.

A ray is correct when: the cell sequence (chords > 1e-9) equals the reference's; each chord agrees within
`B = 8 eps R` (eps = 2^-52, R the largest coordinate of the mesh, at least 1: 3.5e-15 at the origin, 1.8e-13 at the
offset (100.1, 99.7, 0.3); a few eps times the coordinate size, derived from one rounding per position and the rounding
of the direction pair, never tuned); the ray ends where the reference ends (the total length is the sum of the chords);
no run of zero-length steps repeats (judged as: the run of consecutive crossing steps of length <= 1e-9 between two kept
chords is longer than the number of fan-triangle events of the exact line in that stretch, plus one; a ping-pong has more
steps than the line has triangles). A ray that stops (no exit, a sense error, 300 steps) is `lost`. As information only
(it was added after the first results and is NOT used in the verdict) the harness also counts the chord errors over
`B / sin(alpha_min)`, the position rounding propagated through the grazing angle of the line to the surfaces it crosses.

A reference line that runs inside a fan triangle over a stretch, or has a chord within a factor 2 of 1e-9 (0.5e-9 to
2e-9: the threshold would decide), is not judged; the decision uses the reference only, never a rule's result, and
the number skipped is printed under every table.

The located start (`start_*` kinds): the start point is ON a fan surface (the apex, a point of a spoke, a point of an edge
shared by faces). The cells a `locate` may return for such a point are the cells with a face within 1e-9 (`near_cells`);
the prototype does NOT model `locate`'s choice, it starts every candidate cell, and a line FAILS if ANY candidate fails
(the hardest reading). The number of lines where EVERY candidate fails is printed separately.

## 4. Today's rule and the check of the harness

`today.py` copies `Core::exit_generic`, `decide_exit`, `exit_convex`, `face_crossings` (with the float `tri_t`) and the
position update `madd` of `step_once`: the line is rebuilt from the rounded position in every step, the entry face is
dropped when the crossing is entering or the face is grazed against its mean plane.

Check against the W6-13 audit (`audit1728.py today`, `results/audit1728-today.txt`): the same 1,728 lines per delta on the
slanted block (4 interior faces x 24 angles x 3 tilts x 6 offsets), started on the box boundary:
today's rule loses 529 of 1,728 at delta 0.02 and 630 at 0.2, and 0 on the planar control; the audit's Rust tracker lost
598 and 655 and 0. The two agree in kind and size; the difference is the start (the audit starts a point of the boundary
through `locate`, here the exact cell just inside) and the exact tie rule. The harness therefore reproduces the defect
that the acceptance test `graze_accept.rs` fails on.

The warp-0 control of geometry (a) is not clean in the harness (a few wrong cells and chord errors on lines that run at 1e-9 to
the plane): that is `exit_convex`'s `GRAZE_COS` skip of a face within `tol` of the line, a designed policy of planar faces
(the cell of (a) is convex and planar at warp 0), not a defect of the prototype; it is the same policy that
`w613-audit.md` 2a describes and it is outside this task.

## 5. Stage 1 result: today's rule on geometry (a), the before-table

Geometry (a): one warped quad between two cells (A below, B above, box [-1,1]^2 x [-1,2]), warps 0.00775 (flatness cos
0.99997, the size of BEAVRS faces), 0.02, 0.05, 0.2, each at the origin and at the offset (100.1, 99.7, 0.3), 3 seeds, 4,000+
judged lines per case and seed. Command: `python3 run.py --geoms a --rules today --jobs 9 --out results/a-today.json`
(`results/a-today.md`, 408 s on a 10-core laptop). Line kinds as in `lines.py`: `apex` (through the apex, in-plane direction
plus a tilt 1e-9 to 1e-1), `spoke` (along a spoke, tilt in a random perpendicular direction), `triplane` (in the plane of one
fan triangle, tilt out of it), `parallel` (parallel to the mean plane at an offset 1e-12 to 1e-3), `touch` (through the apex,
in the mean plane, tilt smaller than the surface slope in that direction: touches without crossing), `start_apex` /
`start_spoke` (the ray starts ON the apex / on a spoke), `limit` (an apex line with two Limit steps, the first landing
1e-16 to 1e-9 before or after the apex cluster), `scatter` (a generic ray reaches the warped face, the direction changes
there to a tangent plus a tilt, the second ray is judged from the position the rule wrote). (a) has no shared edge.


Results header: (408s, jobs 9, seeds 1,2,3, n/case/seed 4000, warps 0.00775,0.02,0.05,0.2)

Columns per rule: lines / wrong cell / lost / repeated (more consecutive sub-1e-9 crossings than the line has fan events there, +1) / chord error over B=8 eps R / INFO only: chord error over B/sin(alpha_min) / worst chord error (right sequences only). A start_* line fails if ANY candidate start cell fails

| geom | kind | today |
|---|---|---|
| a | apex | 11736 / 0 / 9444 / 7318 / 52 / 0 / 8.74e-12 |
| a | spoke | 11499 / 13 / 3597 / 2442 / 1496 / 0 / 1.82e-06 |
| a | triplane | 11700 / 0 / 0 / 0 / 8052 / 0 / 1.31e-06 |
| a | parallel | 11424 / 0 / 1857 / 1857 / 165 / 0 / 7.98e-12 |
| a | touch | 11736 / 0 / 10651 / 8189 / 17 / 0 / 2.90e-11 |
| a | edge | - |
| a | start_apex | 11736 / 0 / 10308 / 5122 / 0 / 0 / 1.13e-14 |
| a | start_spoke | 11412 / 813 / 305 / 117 / 3115 / 90 / 7.71e-07 |
| a | start_edge | - |
| a | limit | 11736 / 0 / 10011 / 8462 / 30 / 1 / 8.72e-12 |
| a | scatter | 11736 / 16 / 4325 / 3232 / 230 / 0 / 2.10e-11 |

Starts on the surface (start_*): lines on which EVERY candidate start cell fails (the others fail only from the wrong located cell): a/start_apex/today: 5122; a/start_spoke/today: 3133

Judged lines per (geometry, warp, offset, seed): min 4344, max 4389, cases x seeds 24

Totals: today: lines 104715, wrong 842, lost 50498, repeated 36739, chord 13157, chord(info, conditioned bound) 91
Skipped before judging (reference-only reasons: line runs in a fan triangle, chord within a factor 2 of 1e-9, or a generator without a line): a: 873 ref-skipped, 36 not generated


Reading (today's rule, before-number): the lines through or along the centre of the warped face are lost or ping-pong
(`apex` 9,444 lost of 11,736, 7,318 of them repeated zero-length steps; `touch` 10,651; `start_apex` 10,308, 5,122 of them
from every candidate start cell). The chord errors above B on `triplane`, `spoke` and `start_spoke` are the rebuilt line
(one rounding of the position per step moves a nearly parallel crossing by eps R / sin(alpha)); the information column
shows they are inside the propagated bound except 91. `wrong` (a right-looking walk that ends in the wrong cell): 842, almost
all of them `start_spoke` (a start on a spoke in a located cell the line has already left).


## 6. The rule as finally run (`flight.py`, rule `flight2x`; implementable from this section)

Notation. A line is the pair of floats `(o, o2 = fl(o + dir))`, the exact vector `u = o2 - o` (a rational: what the
predicates see), its float `uf = fl(o2 - o)` and `|u|` (float norm of `uf`). A point of the line is `p(s) = o + s u`, `s`
the PARAMETER. Float `t` means `fl(s)` stored in the state. Positions are never chained: while a line is held,
`pos = fl(o + t uf)` component-wise (`o[i] + t * uf[i]`, two roundings), `flight_t = t`; the length of a step is
`(t2 - t1) |u|`, the difference of two parameters.

**State** (section 8 gives sizes): `flight_valid`, `flight_o[3]`, `flight_dir[3]`, `flight_t`, `entered_tri`
(`NONE` = no consumed event: the start of the line), plus the existing `entered_via`. The consumed event of a cell is
the pair (`entered_via`, `entered_tri`), the crossing through which it was entered.

**Which cells.** If the mesh has no non-planar face the tracker is today's tracker, bit for bit (the rule never runs).
If it has one, EVERY cell of the mesh runs this rule (`flight2x`). The proposal's variant "a cell whose faces are all planar
runs today's code" (`flight2`) was run as well and is reported: it fails (section 7, change 5).

**Validity (an equality).** The held line is used only if `flight_valid == 1`, all seven doubles are finite, `dir` is
bit-identical to `flight_dir`, `entered_via` is a face of the cell (or `NONE` with `entered_tri == NONE`), and `pos` is
bit-identical to `fl(flight_o + flight_t uf)` of the line. Anything else is a FRESH line.

**Events of a cell on a line.** For every face of the cell and every fan triangle (a_i, a_j, apex) (a 3-ring: its one
triangle) crossed by the line pair (exact edge signs `orient3d(o, o2, a, b)`, exact zeros by simulation of simplicity, as
today): `(s, face, tri, outward)` with `s = n_t . (A - o) / (n_t . u)` EXACT (rational; `n_t.u = 0`: the parameter of the
projected centroid), `outward` = (the line runs with the loop normal) == (the cell is the left cell of the face). The
events are put in a TOTAL ORDER: by `s`; events with exactly equal `s` by their parameter on the symbolically perturbed
surface (the order of the perturbed line L_eps that the edge signs already describe).

**Step.**

1. FRESH line (a located start, a change of direction, an old or foreign state): `o = pos`, `flight_t = 0`, consumed =
   START (the point `s = 0`; an event with `s = 0` is behind it if it is on the negative side of the perturbation).
   Let B be the events of the cell behind START and `net = #entering - #outward` over B (the line is inside the cell iff
   `net == 1`, by alternation along L_eps).
   * `net == 1`: the cell is the cell of the line; continue with 2.
   * `net == 0` and B not empty: the last event of B is an outward crossing: take a zero-length step into the neighbour
     across that face, entered through that very event (the neighbour holds the line, consumed = that event), and
     decide there as in 2.
   * `net == 0` and B empty: the located cell never contains the line (it has no event behind START): the cell of the
     line is one of the cells `locate` can return for the point (the cells with a face within `tol` of it: the cell BVH
     `visit_point(p, tol)` the tracker already has): take the one other than this with `net == 1` for ITS events on the
     same line, a zero-length step into it (no consumed event, `entered_via` NONE); the next step is fresh again. `tol`
     only enumerates the candidates; the choice is exact.
   * otherwise (`net` not in {0, 1}): lost (`Parity`; impossible on a consistent surface, never seen).
2. HELD or fresh-and-inside: the next event after the consumed one in the total order must be outward (else lost,
   `Sense`); that is the EXIT: parameter `s`, face `f`, triangle `j`. `t = max(fl(s), flight_t)`. No event after: lost
   (`NoExit`). No cluster, no net, no `tie_width`, no tolerance.
3. `length = (t - flight_t) |u|`. If `length > max_dist`: a LIMIT step: `t' = flight_t + max_dist / |u|`,
   `pos = fl(o + t' uf)`, `flight_t = t'`, the line and the consumed event stay (a fresh line becomes held, consumed =
   START).
4. Otherwise cross: `pos = fl(o + t uf)`, `flight_t = t`, `entered_via = f`, `entered_tri = j`, cell = the other cell of
   `f`; `flight_o`, `flight_dir` stay (INHERITED, also when the crossed face is planar); `valid = 1`. If `f` has no other
   cell the ray ends (valid cleared). The cell entered finds the same triangle `(f, j)` as an entering event in its own list
   with the same `s`: there is nothing to estimate and nothing to agree on.

**Entry points.**

| entry point | what the rule does |
|---|---|
| `init` / `locate` | `flight_valid = 0`; the start is a fresh line (step 1) |
| generic step through any face | the line is inherited (step 4) |
| Limit step | line and consumed event kept, `pos = fl(o + t' uf)` (step 3) |
| change of direction (scatter, `smrt_set_direction`) | `dir != flight_dir`: not valid by the equality; a fresh line from `pos` in the cell the particle is in (step 1; the cell may be corrected by a zero step) |
| `smrt_set_state` / `state_in` | the equality decides; an old client's struct is garbage and fails it |
| boundary face (leaves the mesh) | the ray ends, `flight_valid = 0` |
| delta jump to a point inside the cell, replay of segment ends, region boundaries and reflection | NOT modelled (open, section 10) |

## 7. Results

Rules in the columns: `today` (section 4); `flight1` (the proposal AS WRITTEN: clusters and nets, validity needs `entered_via`,
cells with only planar faces run today's code); `flight2` (the exact total order of events, relocation of a located start,
relaxed validity at a start, cells with only planar faces still run today's code); `flight2x` (= section 6: `flight2` with
the line and the events in every cell of a mesh that has a non-planar face). Each cell of a table is
`lines / wrong cell / lost / repeated / chord > B / (info) chord > B/sin(alpha) / worst chord error`.

### 7a. Geometry (a): one warped quad between two cells

Command: `python3 run.py --geoms a --jobs 9 --out results/a-all.json` (`results/a-all.md`, 432 s on a 10-core laptop;
the same command on the cloud is part of the full run, section 7e). 4 warps x 2 offsets x 3 seeds, 104,715 judged lines.


Columns: lines / wrong cell / lost / repeated (more consecutive sub-1e-9 crossings than the line has fan events there, +1) / chord error over B=8 eps R / INFO only: chord error over B/sin(alpha_min) / worst chord error (right sequences only). A start_* line fails if ANY candidate start cell fails

| geom | kind | today | flight1 | flight2 | flight2x |
|---|---|---|---|---|---|
| a | apex | 11736 / 0 / 9444 / 7318 / 52 / 0 / 8.74e-12 | 11736 / 0 / 0 / 0 / 150 / 0 / 6.35e-12 | 11736 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 | 11736 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 |
| a | spoke | 11499 / 13 / 3597 / 2442 / 1496 / 0 / 1.82e-06 | 11499 / 0 / 0 / 0 / 459 / 0 / 2.33e-12 | 11499 / 0 / 0 / 0 / 0 / 0 / 1.33e-15 | 11499 / 0 / 0 / 0 / 0 / 0 / 1.33e-15 |
| a | triplane | 11700 / 0 / 0 / 0 / 8052 / 0 / 1.31e-06 | 11700 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 | 11700 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 | 11700 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 |
| a | parallel | 11424 / 0 / 1857 / 1857 / 165 / 0 / 7.98e-12 | 11424 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 | 11424 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 | 11424 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 |
| a | touch | 11736 / 0 / 10651 / 8189 / 17 / 0 / 2.90e-11 | 11736 / 0 / 0 / 0 / 152 / 0 / 1.39e-12 | 11736 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 | 11736 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 |
| a | edge | - | - | - | - |
| a | start_apex | 11736 / 0 / 10308 / 5122 / 0 / 0 / 1.13e-14 | 11736 / 0 / 10308 / 0 / 0 / 0 / 4.44e-16 | 11736 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 | 11736 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 |
| a | start_spoke | 11412 / 813 / 305 / 117 / 3115 / 90 / 7.71e-07 | 11412 / 875 / 101 / 0 / 2963 / 0 / 4.98e-10 | 11412 / 0 / 0 / 0 / 0 / 0 / 1.33e-15 | 11412 / 0 / 0 / 0 / 0 / 0 / 1.33e-15 |
| a | start_edge | - | - | - | - |
| a | limit | 11736 / 0 / 10011 / 8462 / 30 / 1 / 8.72e-12 | 11736 / 0 / 0 / 4 / 226 / 2 / 1.20e-11 | 11736 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 | 11736 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 |
| a | scatter | 11736 / 16 / 4325 / 3232 / 230 / 0 / 2.10e-11 | 11736 / 25 / 2598 / 0 / 419 / 0 / 4.92e-12 | 11736 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 | 11736 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 |

Cost of the decisions (all steps of all runs, per step): edge-sign calls / exact-arithmetic fallbacks / fallbacks that hit an exact zero (perturbed) / exact crossing parameters / tie-break parameters on the perturbed surface
- today: 11748339 steps; 36.93 / 1.86 / 1.83 / 0.00 / 0.00 (totals [433843538, 21853422, 21542528, 0, 0])
- flight1: 190102 steps; 33.71 / 1.45 / 0.51 / 2.37 / 0.11 (totals [6407906, 274942, 97572, 451280, 21464])
- flight2: 298460 steps; 24.08 / 0.91 / 0.31 / 1.32 / 0.15 (totals [7187678, 271144, 93888, 394834, 45222])
- flight2x: 298460 steps; 24.08 / 0.91 / 0.31 / 1.32 / 0.15 (totals [7187678, 271144, 93888, 394834, 45222])

Starts on the surface (start_*): lines on which EVERY candidate start cell fails (the others fail only from the wrong located cell): a/start_apex/today: 5122; a/start_spoke/today: 3133; a/start_spoke/flight1: 626

Judged lines per (geometry, warp, offset, seed): min 4344, max 4389, cases x seeds 24

Totals: today: lines 104715, wrong 842, lost 50498, repeated 36739, chord 13157, chord(info, conditioned bound) 91; flight1: lines 104715, wrong 900, lost 13007, repeated 4, chord 4369, chord(info, conditioned bound) 2; flight2: lines 104715, wrong 0, lost 0, repeated 0, chord 0, chord(info, conditioned bound) 0; flight2x: lines 104715, wrong 0, lost 0, repeated 0, chord 0, chord(info, conditioned bound) 0
Skipped before judging (reference-only reasons: line runs in a fan triangle, chord within a factor 2 of 1e-9, or a generator without a line): a: 873 ref-skipped, 36 not generated


Reading. Today's rule: the lost, repeated and wrong counts of section 5. `flight1`, the proposal as written: no ping-pong
(repeated 4 of 104,715), the lines through the centre are no longer lost, BUT 13,007 lines are lost and 900 end in the wrong
cell, almost all of them starts on the apex or on a spoke from the located cell that the line is not in (`start_apex`:
10,308 of 11,736 lost, and no line is lost from EVERY candidate: the rule is right when `locate` returns the cell of the
line and has no way to leave the other one), and 4,369 chords differ by more than B: the chord of a rule that takes the
first member of a cluster is wrong by up to the `tie_width` (1.4e-12 at the offset). `flight2` and `flight2x` (identical
on (a): it has no all-planar cell): zero failures on all 104,715 lines, worst chord error 1.3e-15 (a few ulp of 1).

### 7b. Geometry (b): the slanted wedge block (four cells, four warped faces)

Command: `python3 run.py --geoms b --jobs 9 --out results/b-all.json` (`results/b-all.md`, about 4 min on a 10-core laptop). The block of `w613-audit.md` (delta = the warp: 0.00775, 0.02, 0.05, 0.2), core edge shared by the four faces, 104,984 judged lines. `edge` = lines through the core edge going from a cell to the opposite one or sideways; `start_edge` = starts on the core edge.


Columns: lines / wrong cell / lost / repeated (more consecutive sub-1e-9 crossings than the line has fan events there, +1) / chord error over B=8 eps R / INFO only: chord error over B/sin(alpha_min) / worst chord error (right sequences only). A start_* line fails if ANY candidate start cell fails

| geom | kind | today | flight1 | flight2 | flight2x |
|---|---|---|---|---|---|
| b | apex | 9617 / 0 / 3409 / 2404 / 1299 / 4 / 1.38e-09 | 9617 / 0 / 0 / 0 / 1706 / 0 / 1.44e-12 | 9617 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 | 9617 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 |
| b | spoke | 9407 / 9 / 1616 / 1075 / 3460 / 4 / 1.19e-04 | 9407 / 0 / 0 / 0 / 249 / 0 / 1.44e-12 | 9407 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 | 9407 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 |
| b | triplane | 9566 / 0 / 0 / 0 / 8064 / 0 / 9.07e-06 | 9566 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 | 9566 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 | 9566 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 |
| b | parallel | 9439 / 0 / 1164 / 1164 / 2993 / 0 / 3.85e-09 | 9439 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 | 9439 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 | 9439 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 |
| b | touch | 9618 / 0 / 4232 / 2838 / 722 / 3 / 1.01e-10 | 9618 / 0 / 0 / 0 / 2059 / 0 / 1.45e-12 | 9618 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 | 9618 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 |
| b | edge | 9624 / 0 / 3312 / 0 / 0 / 0 / 2.36e-14 | 9624 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 | 9624 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 | 9624 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 |
| b | start_apex | 9624 / 0 / 6918 / 3051 / 401 / 159 / 4.64e-11 | 9624 / 0 / 7739 / 0 / 0 / 0 / 4.44e-16 | 9624 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 | 9624 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 |
| b | start_spoke | 9218 / 1335 / 330 / 29 / 3311 / 245 / 1.37e-01 | 9218 / 1412 / 160 / 0 / 2667 / 0 / 5.00e-10 | 9218 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 | 9218 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 |
| b | start_edge | 9624 / 0 / 9624 / 0 / 0 / 0 / 0.00e+00 | 9624 / 0 / 9624 / 0 / 0 / 0 / 0.00e+00 | 9624 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 | 9624 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 |
| b | limit | 9624 / 0 / 4571 / 3705 / 1564 / 93 / 7.82e-09 | 9624 / 0 / 0 / 513 / 2775 / 152 / 4.79e-09 | 9624 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 | 9624 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 |
| b | scatter | 9623 / 16 / 2667 / 1690 / 1647 / 23 / 4.28e-10 | 9623 / 23 / 1653 / 0 / 1530 / 0 / 4.28e-10 | 9623 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 | 9623 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 |

Cost of the decisions (all steps of all runs, per step): edge-sign calls / exact-arithmetic fallbacks / fallbacks that hit an exact zero (perturbed) / exact crossing parameters / tie-break parameters on the perturbed surface
- today: 5262568 steps; 23.23 / 1.16 / 1.10 / 0.00 / 0.00 (totals [122237469, 6099044, 5786800, 0, 0])
- flight1: 263101 steps; 20.56 / 1.13 / 0.29 / 1.73 / 0.06 (totals [5408926, 298385, 77148, 454120, 16998])
- flight2: 383929 steps; 16.66 / 0.84 / 0.20 / 1.30 / 0.10 (totals [6395337, 320959, 76992, 500939, 40140])
- flight2x: 383929 steps; 16.66 / 0.84 / 0.20 / 1.30 / 0.10 (totals [6395337, 320959, 76992, 500939, 40140])

Starts on the surface (start_*): lines on which EVERY candidate start cell fails (the others fail only from the wrong located cell): b/start_apex/today: 3600; b/start_spoke/today: 3546; b/start_spoke/flight1: 565

Judged lines per (geometry, warp, offset, seed): min 4361, max 4395, cases x seeds 24

Totals: today: lines 104984, wrong 1360, lost 37843, repeated 15956, chord 23461, chord(info, conditioned bound) 531; flight1: lines 104984, wrong 1435, lost 19176, repeated 513, chord 10986, chord(info, conditioned bound) 152; flight2: lines 104984, wrong 0, lost 0, repeated 0, chord 0, chord(info, conditioned bound) 0; flight2x: lines 104984, wrong 0, lost 0, repeated 0, chord 0, chord(info, conditioned bound) 0
Skipped before judging (reference-only reasons: line runs in a fan triangle, chord within a factor 2 of 1e-9, or a generator without a line): b: 830 ref-skipped, 50 not generated


Reading. `flight2` and `flight2x` (identical: no all-planar cell): zero failures on all 104,984 lines, worst chord error 6.7e-16. `flight1` as written: 19,176 lost, 1,435 wrong cells, 10,986 chords over B, and in `limit` 513 repeated zero-length steps (a Limit step at a located start drops the line by the validity rule, section 8 change 1, and the next step is a case-C start from the rounded position). The lines through the core edge (`edge`, A to C diagonally) are handled by `flight1` (0 failures) when they start away from it; the starts ON the edge (`start_edge`) are lost by `flight1` and by today's rule from at least one of the candidate start cells in every one of the 9,624 lines, and from all of them in none (the edge is shared by four cells; the rule works from the cell the line is in and cannot leave a located cell that has no event to say the line is elsewhere).

### 7c. Geometry (c): four cells around a shared edge, two warped faces meeting there (the open case A to B to C)

Command: `python3 run.py --geoms c --jobs 9 --out results/c-all.json` (`results/c-all.md`, about 6 min on a 10-core laptop). Cells A (x>0, above), B (x<0, above), C (x<0, below), D (x>0, below) around the edge (0,-1,0)-(0,1,0); the surface z = w x y (two warped faces, x>0 and x<0) crossed by the plane x = 0 (two planar faces). `edge` and `start_edge`: lines through the edge from A to C and C to A (diagonal: through B or D with a zero-length step) and from D to B and B to D, at tilts 1e-9 to 1e-1; at the origin the edge points are exactly on the edge (exact ties between events of different faces). 105,134 judged lines.


Columns: lines / wrong cell / lost / repeated (more consecutive sub-1e-9 crossings than the line has fan events there, +1) / chord error over B=8 eps R / INFO only: chord error over B/sin(alpha_min) / worst chord error (right sequences only). A start_* line fails if ANY candidate start cell fails

| geom | kind | today | flight1 | flight2 | flight2x |
|---|---|---|---|---|---|
| c | apex | 9624 / 0 / 5820 / 4268 / 42 / 0 / 7.78e-11 | 9624 / 0 / 0 / 0 / 186 / 0 / 7.81e-11 | 9624 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 | 9624 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 |
| c | spoke | 9410 / 6 / 2823 / 1939 / 958 / 0 / 2.94e-06 | 9410 / 0 / 0 / 0 / 425 / 0 / 2.26e-10 | 9410 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 | 9410 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 |
| c | triplane | 9594 / 0 / 0 / 0 / 5689 / 0 / 1.92e-06 | 9594 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 | 9594 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 | 9594 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 |
| c | parallel | 9381 / 0 / 1350 / 1350 / 161 / 0 / 5.42e-12 | 9381 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 | 9381 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 | 9381 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 |
| c | touch | 9624 / 0 / 6774 / 4959 / 18 / 0 / 2.19e-12 | 9624 / 0 / 0 / 0 / 190 / 0 / 1.36e-12 | 9624 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 | 9624 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 |
| c | edge | 9624 / 0 / 4031 / 0 / 0 / 0 / 5.20e-14 | 9624 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 | 9624 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 | 9624 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 |
| c | start_apex | 9624 / 0 / 8185 / 4056 / 0 / 0 / 2.98e-14 | 9624 / 0 / 8185 / 0 / 0 / 0 / 4.44e-16 | 9624 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 | 9624 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 |
| c | start_spoke | 9381 / 405 / 221 / 94 / 1654 / 76 / 3.99e-07 | 9381 / 474 / 89 / 2 / 1543 / 0 / 4.98e-10 | 9381 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 | 9381 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 |
| c | start_edge | 9624 / 0 / 9624 / 0 / 0 / 0 / 0.00e+00 | 9624 / 0 / 9624 / 0 / 0 / 0 / 0.00e+00 | 9624 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 | 9624 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 |
| c | limit | 9624 / 0 / 6766 / 5581 / 55 / 2 / 3.79e-12 | 9624 / 0 / 0 / 3 / 246 / 0 / 5.05e-12 | 9624 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 | 9624 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 |
| c | scatter | 9624 / 8 / 3457 / 2588 / 190 / 0 / 8.26e-12 | 9624 / 24 / 2136 / 0 / 354 / 0 / 8.26e-12 | 9624 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 | 9624 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 |

Cost of the decisions (all steps of all runs, per step): edge-sign calls / exact-arithmetic fallbacks / fallbacks that hit an exact zero (perturbed) / exact crossing parameters / tie-break parameters on the perturbed surface
- today: 8132183 steps; 36.75 / 1.83 / 1.81 / 0.00 / 0.00 (totals [298868242, 14899587, 14681849, 0, 0])
- flight1: 240621 steps; 36.59 / 1.48 / 0.71 / 2.01 / 0.23 (totals [8803500, 356182, 171350, 484483, 55242])
- flight2: 410706 steps; 28.05 / 1.00 / 0.55 / 1.29 / 0.59 (totals [11519542, 410056, 225265, 529483, 241547])
- flight2x: 410706 steps; 28.05 / 1.00 / 0.55 / 1.29 / 0.59 (totals [11519542, 410056, 225265, 529483, 241547])

Starts on the surface (start_*): lines on which EVERY candidate start cell fails (the others fail only from the wrong located cell): c/start_apex/today: 4056; c/start_spoke/today: 1558; c/start_spoke/flight1: 347

Judged lines per (geometry, warp, offset, seed): min 4361, max 4394, cases x seeds 24

Totals: today: lines 105134, wrong 419, lost 49051, repeated 24835, chord 8767, chord(info, conditioned bound) 78; flight1: lines 105134, wrong 498, lost 20034, repeated 5, chord 2944, chord(info, conditioned bound) 0; flight2: lines 105134, wrong 0, lost 0, repeated 0, chord 0, chord(info, conditioned bound) 0; flight2x: lines 105134, wrong 0, lost 0, repeated 0, chord 0, chord(info, conditioned bound) 0
Skipped before judging (reference-only reasons: line runs in a fan triangle, chord within a factor 2 of 1e-9, or a generator without a line): c: 700 ref-skipped, 30 not generated


Reading. `flight2` and `flight2x` (identical): zero failures on all 105,134 lines, including the diagonal lines through the edge and the starts on it (the zero-length step through B or D is made by the event order: one step of length 0, not repeated). `flight1` as written handles the diagonal lines that START away from the edge (0 failures in `edge`: the merged cluster across the faces of the cell and the consumed-cluster rule work there), but loses 20,034 lines and ends 498 in the wrong cell, mostly starts on the surface from a located cell that holds no event, and its chords are off by up to the `tie_width`.
