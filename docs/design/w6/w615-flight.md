# W6-15 PROTOA: an executable prototype of the flight-line rule (ruling F27 item 3b)

Base `50c20311`. Public decks only: constructed meshes (the slanted wedge block of `w613-audit.md`, three more built in
`w615-flight/geoms.py`); nothing from the user's own models. No file of `crates/` is touched: the tracker is NOT changed.
Python 3 standard library only (`fractions`), harness in `docs/design/w6/w615-flight/`.

STATUS (staged commits; each commit updates this table): see section 0.

## 0. Status

| stage | content | state |
|---|---|---|
| 1 | independent reference, today's rule, geometry (a), before-table | done (commit 1) |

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

