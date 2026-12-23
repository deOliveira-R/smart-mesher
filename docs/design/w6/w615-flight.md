# W6-15 PROTOA: an executable prototype of the flight-line rule (ruling F27 item 3b)

Base `50c20311`. Public decks only: constructed meshes (the slanted wedge block of `w613-audit.md`, three more built in
`w615-flight/geoms.py`); nothing from the user's own models. No file of `crates/` is touched: the tracker is NOT changed.
Python 3 standard library only (`fractions`), harness in `docs/design/w6/w615-flight/`.

STATUS (staged commits; each commit updates this table): see section 0.

W6-16 (`w616-bound.md`) continues this document: it gives the rule its boundary cases (section 6 step 1 is replaced
there), changes the parameter of a triangle the line lies in, and corrects sections 4, 7e, 9, 11 and 12 here. The
tables of sections 5 and 7 are those of W6-15, from the libm generators (`run.py --libm` makes the same lines).

## 0. Status

| stage | content | state |
|---|---|---|
| 1 | independent reference, today's rule, geometry (a), before-table | done (commit 1) |
| 2 | the flight-line rule (as written, repaired, repaired in every cell) on geometry (a) | done (section 7a) |
| 3 | geometry (b), the slanted wedge block | done (section 7b) |
| 4 | geometry (c), four cells around an edge, A to B to C | done (section 7c) |
| 5 | geometry (d), planar convex cell next to a warped face | done (section 7d) |
| 6 | cloud full run (4 geometries x 4 warps x 2 offsets x 3 seeds) | job ids in section 7e |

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

THE WARP-0 CONTROL (restated by W6-16). At warp 0 every face is planar, so `flight2x` runs today's code by
construction, and the control measures TODAY's tracker on planar meshes; `flight2x_forced` runs the rule there anyway.
Command: `python3 run.py --quick --warps 0 --rules today,flight2x,flight2x_forced` (all four geometries, both offsets,
seed 1; `touch` is not generated: a flat face has nothing to touch). Result: today 1,811 lines, 21 wrong, 8 lost, 413
chords over B; `flight2x` identical; `flight2x_forced` 1,812 lines, 0 wrong, 0 lost, 0 repeated, 0 chords. The failures
of today's column are the planar policy of `exit_convex` / `exit_generic` (a face within `tol` of the line is skipped,
`w613-audit.md` 2a) and are outside this task.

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

**State** (section 9 gives sizes): `flight_valid`, `flight_o[3]`, `flight_dir[3]`, `flight_t`, `entered_tri`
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
| `smrt_set_state` / `state_in` | the equality decides for a struct of the RIGHT SIZE; it does not protect against an old C client (section 9) |
| boundary face (leaves the mesh) | the ray ends, `flight_valid = 0`; starts, entry and reflection: `w616-bound.md` |
| delta jump to a point inside the cell, replay of segment ends, region boundaries and reflection | NOT modelled (open, section 11) |

## 7. Results

Rules in the columns: `today` (section 4); `flight1` (the proposal AS WRITTEN: clusters and nets, validity needs `entered_via`,
cells with only planar faces run today's code); `flight2` (the exact total order of events, relocation of a located start,
relaxed validity at a start, cells with only planar faces still run today's code); `flight2x` (= section 6: `flight2` with
the line and the events in every cell of a mesh that has a non-planar face). Each cell of a table is
`lines / wrong cell / lost / repeated / chord > B / (info) chord > B/sin(alpha) / worst chord error`.

### 7a. Geometry (a): one warped quad between two cells

Command: `python3 run.py --geoms a --jobs 9 --out results/a-all.json` (`results/a-all.md`, 432 s on a 10-core laptop;
the full run on the cloud is section 7e). 4 warps x 2 offsets x 3 seeds, 104,715 judged lines.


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

### 7d. Geometry (d): planar convex cell below, a warped face meeting two flat faces along an edge (mixed mesh)

Command: `python3 run.py --geoms d --jobs 9 --out results/d-all.json` (`results/d-all.md`, about 6 min on a 10-core laptop). Cell A is an all-planar convex box; B and C above it are split by the warped face x = w y z, which meets the flat faces G1 and G2 (the top of A, split in two) along the edge. 105,154 judged lines. THIS is the geometry that tells `flight2` (all-planar cells keep today's code) from `flight2x` (the line and the events are held in every cell).


Columns: lines / wrong cell / lost / repeated (more consecutive sub-1e-9 crossings than the line has fan events there, +1) / chord error over B=8 eps R / INFO only: chord error over B/sin(alpha_min) / worst chord error (right sequences only). A start_* line fails if ANY candidate start cell fails

| geom | kind | today | flight1 | flight2 | flight2x |
|---|---|---|---|---|---|
| d | apex | 9619 / 87 / 5164 / 3621 / 409 / 9 / 6.36e-10 | 9619 / 190 / 552 / 0 / 824 / 0 / 1.45e-12 | 9619 / 0 / 1 / 19 / 181 / 28 / 2.00e-10 | 9619 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 |
| d | spoke | 9436 / 5 / 2395 / 1691 / 1889 / 2 / 5.98e-04 | 9436 / 0 / 0 / 0 / 313 / 0 / 4.47e-11 | 9436 / 0 / 0 / 0 / 0 / 0 / 8.23e-15 | 9436 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 |
| d | triplane | 9596 / 0 / 823 / 0 / 6189 / 0 / 8.16e-06 | 9596 / 823 / 0 / 0 / 0 / 0 / 8.12e-14 | 9596 / 0 / 107 / 146 / 429 / 0 / 5.06e-06 | 9596 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 |
| d | parallel | 9387 / 14 / 2026 / 1430 / 1183 / 0 / 7.01e-10 | 9387 / 433 / 287 / 0 / 0 / 0 / 2.13e-14 | 9387 / 0 / 2 / 15 / 168 / 0 / 4.21e-10 | 9387 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 |
| d | touch | 9621 / 95 / 5962 / 4332 / 244 / 10 / 1.52e-10 | 9621 / 104 / 616 / 0 / 988 / 0 / 1.44e-12 | 9621 / 0 / 0 / 14 / 187 / 32 / 2.89e-10 | 9621 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 |
| d | edge | 9624 / 0 / 818 / 0 / 0 / 0 / 5.60e-14 | 9624 / 0 / 2410 / 0 / 0 / 0 / 4.33e-14 | 9624 / 0 / 0 / 0 / 0 / 0 / 4.33e-14 | 9624 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 |
| d | start_apex | 9624 / 0 / 8180 / 4120 / 0 / 0 / 2.75e-14 | 9624 / 0 / 8180 / 0 / 0 / 0 / 1.87e-14 | 9624 / 0 / 0 / 0 / 0 / 0 / 1.89e-14 | 9624 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 |
| d | start_spoke | 9378 / 613 / 347 / 83 / 1872 / 61 / 3.82e-07 | 9378 / 733 / 165 / 0 / 1595 / 0 / 4.96e-10 | 9378 / 0 / 0 / 0 / 0 / 0 / 8.35e-15 | 9378 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 |
| d | start_edge | 9624 / 0 / 4791 / 0 / 0 / 0 / 2.33e-14 | 9624 / 0 / 9624 / 0 / 0 / 0 / 0.00e+00 | 9624 / 0 / 0 / 0 / 0 / 0 / 2.95e-14 | 9624 / 0 / 0 / 0 / 0 / 0 / 4.44e-16 |
| d | limit | 9621 / 33 / 6363 / 5186 / 558 / 50 / 1.52e-10 | 9621 / 191 / 540 / 177 / 1179 / 36 / 1.22e-10 | 9621 / 0 / 2 / 29 / 177 / 24 / 7.13e-11 | 9621 / 0 / 0 / 0 / 0 / 0 / 8.88e-16 |
| d | scatter | 9624 / 23 / 3096 / 1905 / 532 / 1 / 6.90e-11 | 9624 / 37 / 2191 / 0 / 657 / 0 / 4.51e-11 | 9624 / 0 / 195 / 0 / 0 / 0 / 2.78e-14 | 9624 / 0 / 0 / 0 / 0 / 0 / 6.66e-16 |

Cost of the decisions (all steps of all runs, per step): edge-sign calls / exact-arithmetic fallbacks / fallbacks that hit an exact zero (perturbed) / exact crossing parameters / tie-break parameters on the perturbed surface
- today: 7554206 steps; 36.34 / 1.60 / 1.57 / 0.00 / 0.00 (totals [274531602, 12071293, 11887454, 0, 0])
- flight1: 235360 steps; 27.70 / 1.10 / 0.58 / 1.69 / 0.16 (totals [6518642, 258552, 136366, 397792, 38236])
- flight2: 386888 steps; 20.56 / 0.71 / 0.39 / 1.06 / 0.39 (totals [7955162, 273358, 149371, 410973, 150720])
- flight2x: 358949 steps; 27.90 / 0.82 / 0.46 / 1.31 / 0.41 (totals [10014592, 295665, 165273, 468520, 145486])

Starts on the surface (start_*): lines on which EVERY candidate start cell fails (the others fail only from the wrong located cell): d/start_apex/today: 4120; d/start_spoke/today: 1920; d/start_spoke/flight1: 340

Judged lines per (geometry, warp, offset, seed): min 4371, max 4398, cases x seeds 24

Totals: today: lines 105154, wrong 870, lost 39965, repeated 22368, chord 12876, chord(info, conditioned bound) 133; flight1: lines 105154, wrong 2511, lost 24565, repeated 177, chord 5556, chord(info, conditioned bound) 36; flight2: lines 105154, wrong 0, lost 307, repeated 223, chord 1142, chord(info, conditioned bound) 84; flight2x: lines 105154, wrong 0, lost 0, repeated 0, chord 0, chord(info, conditioned bound) 0
Skipped before judging (reference-only reasons: line runs in a fan triangle, chord within a factor 2 of 1e-9, or a generator without a line): d: 682 ref-skipped, 28 not generated


Reading. `flight2x`: zero failures on all 105,154 lines, worst chord error 8.9e-16. `flight2` (the proposal's cell-level exception: an all-planar cell runs today's code) FAILS: 307 lost, 223 repeated, 1,142 chords over B (84 over the info bound) in apex, triplane, parallel, touch, limit and scatter, worst chord 5.1e-6. Cause (traced on `d/apex/9` and `d/triplane/13`): the float Cyrus-Beck exit of the convex cell A picks the lowest-id face (G1) at the G1/G2 coplanar tie while the line really crosses G2; the warped neighbour starts a fresh line from the rounded position, which is not the line A decided on, and relocates; A leaves again through G1; the two ping-pong with zero steps. I did not verify that every one of the `flight2` failures lies within about 1e-13 of the G1/G2 edge. `flight1` is worst here: 2,511 wrong cells, 24,565 lost, 177 repeated.

### 7e. The full run and how it was made

The full run is: 4 geometries x 4 warps (0.00775, 0.02, 0.05, 0.2) x 2 offsets x 3 seeds, 4,000 lines asked per case and seed,
every rule, every kind. The judged lines per case and seed are at least 4,344 (a), 4,361 (b), 4,361 (c), 4,371 (d). The tables
in 7a to 7d ARE that run (same code, same commit of the harness), done locally on a laptop, one geometry at a time
(432 s, about 230 s, 330 s, 360 s). The same two commands were submitted to the cloud (c3d-standard-8, `--time-cap 120`):

| job id | command |
|---|---|
| `20261221-175719-w615-protoa-ab` | `python3 docs/design/w6/w615-flight/run.py --geoms a,b --jobs 8 --out $JOB_OUT/ab.json > $JOB_OUT/ab.md` |
| `20261221-175732-w615-protoa-cd` | `python3 docs/design/w6/w615-flight/run.py --geoms c,d --jobs 8 --out $JOB_OUT/cd.json > $JOB_OUT/cd.md` |

The jobs finished later (both exit 0) and are NOT equal to `results/*-all.json` line for line (final review of W6-15).
Cloud totals: a and b together 209,699 lines, `flight2` and `flight2x` 0 failures; c and d together 210,288 lines,
`flight2` 305 lost, 218 repeated, 1,143 chords (local: 307 / 223 / 1,142), `flight2x` 0. The line counts per case and
rule are equal; `today`, `flight1` and `flight2` move by a few in 55 of 128 cells. Cause: the generators called `sin`,
`cos`, `log10` and `10 **` (and `gauss`), whose last bit differs between macOS and Linux libm, so some lines differ in
the last bit. W6-16 made the generators free of libm (`w616-bound.md` section 5).

Quick mode for a reviewer: `python3 run.py --quick` (warp 0.02, seed 1, 220 lines per kind, both offsets, all four geometries and
all rules; about 6 s on 9 cores; 1,990 lines: flight2x 0 failures, flight2 11). Ablation seen only in quick mode (not a full run): `flight1rl` (the clusters and nets of `flight1`
with the exact start and the relaxed validity of `flight2`) removes the `start_*` losses and most `limit`/`scatter` failures but
keeps the chord errors of `apex`/`touch`/`limit` and the (d) failures: the start handling and the exact order are both needed.

## 8. Changes to the proposal, each with the case that forced it

1. VALIDITY AT A START. The proposal makes a line valid only if `entered_via` is a face of the cell. A located start has none, so
   the line from a start is rebuilt every step, and after a Limit at a start it is a case-C start again. Forced by `limit`
   in (b): `flight1` 513 repeated zero-length steps; `start_*` kinds. Change: a line may be held with `entered_via` = NONE and
   `entered_tri` = NONE (consumed = the start).
2. EXACT TOTAL ORDER REPLACES CLUSTERS, NETS AND `tie_width`. Forced by the chord column of `flight1`: 4,369 lines in (a), 10,986
   in (b), 2,944 in (c), 5,556 in (d), a chord wrong by up to the cluster width (a gap of 64 eps (1 + |t| + |o|)) because the cluster
   is entered at its first member, and by the wrong-cell/`lost` counts in `triplane` of (d) (823 wrong, a net decided by tolerance).
   The exact order needs exact parameters (section 10).
3. EVENTS BEHIND THE START AND RELOCATION. Forced by `start_apex` (8,000 to 10,000 lost per geometry), `start_edge` (all
   lost in (b), (c), (d)) and `start_spoke` (about 900 wrong cells per geometry): `locate` may return a cell the line is not in,
   and a cell that the line never touches has no event to say so. Change: the parity of the events behind the start, and the
   cells with a face within `tol` of the start as the candidates for a relocation (chosen exactly). `tol` only enumerates; it is
   not a decision tolerance.
4. THE CONSUMED EVENT IS AN IDENTITY `(entered_via, entered_tri)`, NOT A PARAMETER `flight_s`. With an exact order a
   parameter in a float cannot name an event among events that are equal in float but ordered exactly; the identity can.
5. THE LINE IN EVERY CELL OF A MIXED MESH (`flight2x`), the proposal's all-planar-cell exception dropped. Forced by (d):
   `flight2` has 307 lost, 223 repeated and 1,142 chords over B (section 7d). Cost: all-planar cells of a mesh with one
   non-planar face lose bit identity with today's tracker (meshes with no non-planar face keep it); the Cyrus-Beck exit of those
   cells is replaced by edge signs and exact parameters; section 10 item 4 gives the numbers (17 to 28 edge-sign calls per
   step instead of 6 dot products; of the order of 37 per step for today's own rule, which rebuilds the line every step).
6. NOT A CHANGE BUT A DEVIATION: the tie order uses a NUMERIC perturbation (id-seeded vector times 2^-400, evaluated in exact
   rationals), not `sm-math`'s SoS. Equal in effect (a consistent total order), not equal in value.
7. NO NEW TOLERANCE. `tie_width` is gone from the decision; `tol` (1e-6, `sm-geom-api` default) only enumerates the relocation
   candidates; `GRAZE_COS` is not used by the flight rule; the judge's bound B = 8 eps max(R, 1) is the judge's, not the rule's.

## 9. The exact state the rule needs

`TrackState` (and `SmrtState`, appended after the existing fields so no offset moves; contract and ABI change as in
`w614-track.md` section 4, major version bump of the C ABI):

| field | type | size | note |
|---|---|---|---|
| `flight_valid` | u32 | 4 | 1 = a line is held; any other value is "no line" |
| `flight_o` | [f64; 3] | 24 | origin of the held line |
| `flight_dir` | [f64; 3] | 24 | the direction the pair was made with (`o2 = fl(o + dir)`) |
| `flight_t` | f64 | 8 | parameter of `pos` on the line (validity, length of a step) |
| `entered_tri` | u32 | 4 | the fan triangle crossed to enter (`NONE` at the start of a line); with `entered_via` it names the consumed event |

Total 64 bytes with padding (7 f64 + 2 u32).

AN OLD C CLIENT (corrected by W6-16): `SmrtState` is allocated by the caller. A library that writes the larger state into
an old client's struct writes OUT OF BOUNDS; it does not merely fail the validity equality. The refusal (a version or
size argument checked before any write) is a separate design (F29 item 1d). Differences from `w614-track.md` section 4: `flight_s` (the end of the consumed
cluster, a parameter) is not needed, because the consumed event is an identity, not a parameter; `entered_tri` is needed
(the proposal had dropped it). `|u|` is recomputed from `flight_o` and `flight_dir` (one `sqrt` per step) or kept as a
ninth double. `entered_via` may be `NONE` while a line is held (the start of a line, after a Limit).

## 10. The extra exactness the rule needs, and its cost

What the tracker has today: exact edge signs (`orient3d`, SoS). What `flight2x` needs on top:

1. EXACT CROSSING PARAMETERS. `s = n_t.(A - o) / (n_t.u)` of every crossed triangle, to compare two events. `n_t` is a cross
   product of two differences of floats (exact in expansion arithmetic), `n_t.(A - o)` a dot product of that with a
   difference: a rational whose numerator and denominator are expansions; two parameters are compared by cross
   multiplication. With a float filter (the float quotient and its error bound `eps |o| / (|n_t| |n_t.u|)`, as for the
   edge signs) the exact comparison is needed only when two events are closer than that error: the prototype counts it
   (section 7e: exact parameters per step) on lines made to graze, which is its worst case. Today's `tri_t` is a float
   with no bound; near-tangent triangles (`|n_t.u|` small) can have a parameter wrong by far more than `tie_width`.
2. THE ORDER OF EQUAL PARAMETERS. Two events with exactly equal `s` (a line through a vertex, an edge or an apex, at the
   origin geometries: starts and lines placed exactly on them) are ordered by the perturbed surface, i.e. by the sign of the
   first order term of `s` in the perturbation. `sm-math` has this for predicates (`orient3d_sos`) but not for parameters:
   a new function of the size of one SoS predicate. The prototype counts these (section 7e).
3. THE EVENTS BEHIND THE START at a fresh line (parity, relocation): the crossings of the cell's faces with `s < 0`, which
   today's code discards (`t >= -tol`). For a cell with many faces (`C_BVH`) this is a ray query over the whole line, once per
   fresh start (a locate, a change of direction), not per step.
4. THE LINE AND THE EVENTS IN EVERY CELL of a mesh that has a non-planar face (section 7 change 5): the Cyrus-Beck exit of
   a convex all-planar cell (6 dot products) is replaced by the fan edge signs of all its faces (prototype: 17 to 24 edge-sign
   calls per step) plus the exact parameters of the crossed triangles. Meshes with only planar faces are untouched
   (bit identity holds, checked by the warp-0 control: `flight2x` and `today` give identical counts).
5. NOTHING ELSE: no new tolerance (`tie_width` is not used by the decision; `tol` enumerates the cells of a fresh start;
   `GRAZE_COS`, `planarity_tol` and the quality limits are not touched).

Rough size in the tracker: the event list, the exact parameter and the tie order about 250 to 400 lines in `core.rs`/`walk.rs`
(a new `exit_flight`), the state, validity and position writing about 100 lines in `tracker.rs`, `smrt` ABI as in
`w614-track.md`; the proof obligation moves from "a rule that cannot be shown to be exact" to "exact arithmetic that can be
tested against this reference".

## 11. What is NOT covered

* Only the constructed meshes (a) to (d); the mini BEAVRS fixture was not run (no reader in standard-library Python; geometry
  (b) at warp 0.00775 has the flatness of BEAVRS faces). One-quad fans only (warped quads with 4 ring vertices, apex = vertex
  mean); warped faces with more than 4 vertices, triangles with a non-planar neighbour fan, and meshes with T-junctions were
  not built.
* `locate` is not modelled: a located start is run from EVERY cell with a face within 1e-9 of the point, and a line fails if any
  of them fails (the number of lines on which every candidate fails is printed under the tables). The tracker's own `locate` of a
  point on a face may be better or worse.
* (W6-15) Rays start inside the mesh; entry from outside, starts on a boundary face and reflection were not covered, and
  `flight2x` as written here FAILS them (1,340 of the 1,728 audit lines at delta 0.02). Covered by `w616-bound.md`.
* (W6-15) Lines that run inside a planar face were skipped by the reference, and `flight2x` as written here loses some of
  them; `w616-bound.md` section 2 changes the parameter of such a triangle.
* The delta-tracking jump to a point inside a cell, the replay of segment ends (`segments.rs`), region boundaries and
  reflection, `C_BVH` cells and `smrt_set_state` with a foreign struct are not modelled (listed in the entry-point table).
* Lines whose exact reference runs inside a fan triangle over a stretch, or has a chord within a factor 2 of 1e-9, are not
  judged (counted under each table: a few hundred of about 100,000 per geometry).
* The floats are Python's and the operation order is that of the Rust, but nothing was compiled: the prototype shows that
  the RULE with exact parameters and an exact order is complete, not that an implementation of the exact comparisons in
  `sm-math` is correct, fast or numerically as cheap as the counts suggest. The simulation of simplicity is a numeric
  perturbation of the surface (section 2), not `sm-math`'s.
* Timings: none (Python); the cost is given in operation counts.

## 12. VERDICT

**The proposal as written (`flight1`) FAILS, on every geometry.** On 419,987 judged lines: 5,344 wrong cells, 76,782 lost, 699 repeated
zero steps, 23,855 chords off by more than 8 eps R. The causes are the located start (a cell with no event cannot say the
line is elsewhere), the tolerance width of the clusters (chords wrong by the width), and, in (d), the net of a cluster across
a planar and a warped face.

**The repaired rule, `flight2x` (section 6, changes in section 8), has ZERO failures on EVERYTHING that was run:** 4 geometries, 4 warps, 2 offsets, 3 seeds, 11 line kinds (9 on (a)), 419,987 judged lines (min 4,344 per case and seed): wrong 0, lost 0, repeated 0, chord error over B 0, worst chord
error 8.9e-16 (a few ulp of 1), also the INFO column 0. The repair has a price and it is stated: exact crossing parameters
and an exact order of events including a perturbation tie-break (section 10), the line held in every cell of a mixed mesh
(section 8 change 5), and a 64 byte state (section 9). `flight2` (all-planar cells keep today's code) is NOT zero: it fails
in (d), so the proposal's cell-level exception does not survive.

The zero does NOT extend to rays that start on a boundary face, come from outside or are reflected, nor to lines in the
plane of a face (section 11); `w616-bound.md` measures those with the repaired rule, **and it is NOT zero on them**: where a
line holds a point of the hull exactly and the perturbed surface has a visit of length 0 there, the ray is ended at that
point, whether the exact line touches or crosses the boundary there, on convex hulls too (a ray that only touches from
outside reports a distance to the point; a ray that touches from inside, or enters there, loses chord, up to 2.30 on a
mesh 2 wide); and a ray that runs in a face can end or enter in the middle of it (at a mirror it then stays at that
point or is dropped with no face to mirror on). Mirrored rays on warped reflective faces can likewise bounce without
advancing or be dropped with no face (`w616-bound.md` sections 2 and 8.2). A ray that STARTS at a hull vertex or apex holds it for any direction, and on a hull that is not convex it can be
ended there with chord lost; and a ray that leaves the mesh at its start ends there, where the reference expects a later
re-entry (a convention not decided). `w616-bound.md` sections 8.1, 8.3 and 8.4.

This is a measurement of the rule on 4 constructed geometries in Python; section 11 lists what it does not cover. It does not show that an implementation in the tracker is correct or fast. The 'zero on everything' is a statement about the lines judged; lines skipped (reference-only reasons) are counted under each table.
