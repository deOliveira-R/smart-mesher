# W6-16 LATT: structured lines on the mini BEAVRS mesh, the tracker unchanged

Ruling F29 item 1e. A measurement: no crate and no contract is changed, no tolerance moves. Only the public fixture
`crates/sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3`. Harness: `w615-beavrs-graze/lattice.rs` (appended to `beavrs_graze.rs`
by `run-lattice.sh` in the cloud checkout only).

## 1. The sets, fixed before any tracing run

Two rules (c, d) were restated after the first survey job (no ray traced): job `20261222-013452-w616-latt-survey` showed 6,611
distinct vertex z levels, 5,995 of them with 10 vertices or fewer, so "layer" and "plane" could not mean "any level".

The list below, up to "Added after the review", is in the commit that precedes the first job. Nothing is filtered after a run.

- Mesh: as W6-15 (prism strategy, all volumes, then `mesh.preserve_volume` on the cylinder faces). Tracker at planarity 1e-9.
- Seed `0x6160000000000001` (only the 16 heights of set b and the reference self-check draw from it).
- P = 1.25984 (pin pitch). A grid position `c` is used when `|c| < half width - 0.01`: no line on or beside a box face.
- Offsets (9): 0, +-1e-12, +-1e-9, +-1e-6, +-1e-3, added to BOTH transverse coordinates (to z alone in set d).
- Every line is traced from both ends (entry of the box along `d`, exit along `-d`) to the next boundary.
- (a) axis-parallel: for each axis, transverse grids `j h` with h = P/2, P/4, P/8, P/16, P/64 and 0.1; for x- and y-parallel
  lines the z positions are `460 j / 64`, j = 1..63.
- (b) characteristic rays: 4, 8, 16, 32 azimuthal angles per octant (`phi_j = (j + 1/2) pi / (4 n)`, then corrected to the
  cyclic laydown of spacing 0.05 in the 3.77952 square, both mirror images, starts at the mid points of the laydown); polar
  sin = 1 (exactly horizontal, dz = 0), 0.932954, 0.537707, 0.166648; 16 seeded heights.
- (c) exactly vertical lines through the vertices, the cap face centres, the cap edge midpoints and the side face centres
  (vertex means) of two vertex levels: level 0 (bottom) and the level that is the lowest level of the most non-planar faces
  (lowest such). Side faces are the faces whose lowest vertex is on the level and that do not lie in it. Positions are taken from the coordinates of the mesh that is traced.
- (d) lines in every interior axial plane (a vertex z level with at least 1,000 vertices): x- and y-parallel at P/8, and 4 angles per octant at spacing
  0.2, horizontal; z shifted by the 9 offsets.
- Reference: the box (checked: every boundary face lies exactly in a box plane), clipped analytically; compared with the
  fan-triangle crossings of the 48,227 boundary faces on 2,000 seeded lines.
- Counted per (set, offset): rays, lost (of them lost at the start, before any step), rays with two consecutive steps of
  length exactly 0, chord sum off by more than `256 (steps + 1) eps R` (R = 460; the W6-15 bound, not widened; judged only on
  rays not lost), and the same for the rays whose line meets no box of a cell with a non-planar face ("flat part").
- Where a ray was lost: the cause the tracker gives; the position class at the point reached (vertex, edge, warped face,
  flat face within 1e-6, in that order; else off all faces; a harness resolution, not a tracker tolerance), the warp of the
  last cell and the decade of the distance to the nearest edge. For vertical lines through vertices the distance to an edge
  is zero along the whole line, so the cause and the control, not the edge distance, separate the classes there.
- Not judged: the cell of each chord (W6-15 showed the check is noise on lines riding faces).

**Added after the review of sets a to d** (the review ran its own lines, job `20261222-065617-w616-latt-rev-own4`, and found
kinds that lose lines and were in no set). The definitions are in `lattice.rs` and in the commit that precedes their first
job; they are ported from the review's harness, with each line taken once (the review repeated shared edges). All use the
warped level of set c, points and edges of the mesh being traced, and leave out what lies within 0.01 of an x or y box face.

- (e) rays that start INSIDE, traced one way: from the vertices, cap face centres, side face centres and edge midpoints of
  the level, along +z, -z, +x, -y, 45 degrees and one generic direction (0.3, -0.5, 0.7).
- (f) lines along edges, both ways: every distinct cap edge, column edge and side face diagonal (both).
- (g) vertical lines in the grid-wall planes x or y = +-0.61015 and their pin shifts, at P/64.
- (h) horizontal rows of side face centres: in the plane of the face, x-parallel, y-parallel.
- (i) vertical lines through the vertices with independent offsets 1e-12, 1e-9, 1e-6, 1e-3: x only, y only, (x, -y),
  (0.8, 0.6) times the offset.

New records for every set: rays that walk more than 1 cm past their reference chord (a harness reporting threshold), the
longest step of such a ray and how it ended, the step that took it past the chord and what followed, the largest step and
walk per row, and the first 60 such rays of a row.

## 2. The control

**The mesher cannot produce an all-flat mesh of this fixture** as far as we know: the warp comes from near-coincident cap
pairs of the CAD, taken up by the sweep as a gradual shift (`CopyFit::Morph`); the sweep parameter `spread` only moves the
shift between layers, and before `mesh.preserve_volume` there are already 91,233 non-planar faces. (Not tried: a
tetrahedral strategy.) So two controls, both used:

1. **The straightened mesh (made by the harness, not by the mesher).** Same vertices, faces and cells; every face edge that
   changes z and runs less than 1e-3 horizontally is a column edge, and a column takes the x, y of its lowest vertex. Result
   (survey job `20261222-014314-w616-latt-survey2`): **0 non-planar faces**, 0 cells with volume not positive, the same box
   (total volume within 4.2e-13), largest vertex move 4.84e-4 cm, 323,262 vertices moved. The limit is a harness choice,
   taken from the survey before any ray: 1e-6 leaves 61,322 non-planar faces, 1e-2 inverts 1,825 cells, 6e-2 inverts 519,130.
2. **The flat part of the unmodified mesh:** the lines that meet no axis box of a cell with a non-planar face (79,359 of
   1,008,957 cells), by a slab test with no tracker involved. Conservative: a line may meet the box and not the cell.

Sets a, b, d are the same lines on both meshes; set c takes its points from the mesh it traces.

## 3. Survey

Jobs `20261222-013452-w616-latt-survey` (stopped at the first control attempt, which joined every edge and was not a mesh)
and `20261222-014314-w616-latt-survey2` (command `W616_MODE=survey bash docs/design/w6/w615-beavrs-graze/run-lattice.sh`).

- Mesh: 1,008,957 cells, 91,201 non-planar faces (the W6-15 numbers), all between z = 40.52 and 402.51.
- 6,611 distinct vertex z, 106 of them with at least 1,000 vertices (104 interior planes). Most warped level: 88.440833.
- The deck's positions are met by vertex coordinates bit for bit (pin centres, pin boundaries, the grid wall 0.61015):
  an offset-0 line there is exactly on the mesh, not beside it.
- Box: every boundary face within 2.8e-14 of a box plane; the analytic reference agrees with the fan triangles of the
  boundary faces to 4.1e-14 on 2,000 seeded lines.
- Lines of sets a, b, d: 722,682 / 1,494,528 / 413,712 (each traced from both ends), of them in the flat part 458,470 /
  1,293,504 / 318,240.

## 4. Results

Jobs (all `W616_MODE=run`, `W616_SETS=a,b,c,d` unless said, command
`bash docs/design/w6/w615-beavrs-graze/run-lattice.sh`; all 536 count rows are equal in every run that has all four sets and
in the two first runs together, on 4 and on 8 threads):

| job | machine | harness commit | what it gave |
|---|---|---|---|
| `20261222-054136-w616-latt-final4` | c3d-standard-4 | `30a4e81a` (submitted at `6caeb42f`; the harness folder is identical) | where along the chord |
| `20261222-060430-w616-latt-records` | c3d-standard-8 | `3240b4b6` | first-step losses, sign of the difference |
| `20261222-061301-w616-latt-records2` | c3d-standard-8 | `e0bfd25e` | the rays that walked more than twice their chord |

The job summaries print the base commit `a6d8f322`, because unpushed commits travel as a patch; the commit of the harness is
the one above. The records were added after the counts were known; they filter and change nothing.

First jobs `20261222-015300-w616-latt-ab` (sets a, b) and `20261222-015308-w616-latt-cd` (c, d), harness `f246f93a`, command
`W616_MODE=run W616_SETS=a,b|c,d bash docs/design/w6/w615-beavrs-graze/run-lattice.sh`; tables by
`lattice_tables.py <summary.txt>...`. A "ray" below is one trace (each line is traced from both ends).

### 4.1 In plain words

A user who runs axis-parallel rays or characteristic tracks on this mesh today loses rays. It is the lines that sit
exactly on the lattice that suffer. The worst case measured is vertical tallies or plot rays at pin centres and pin
boundaries: on a grid of half the pin pitch 16 of the 50 vertical rays are lost (32%); 32 of the 50 pass the box of a
warped cell, and half of those die. Finer grids dilute the rate (P/8: 4.4%, P/64: 0.38% of the vertical rays at offset 0),
and a generic pitch of 0.1 cm loses none of the vertical ones. A lost ray is a step that ends `Lost`: the rest of the line is
missing from the tally.

Worse than a missing rest: **11 vertical rays returned a step thousands of cm long**, out of the mesh (the box is 460 cm
high; positions reached z = -3,999 and +2,601), and then ended `Lost(RecoveryFailed)`. Whether the long step is the one that
carries `Lost` or an earlier one was not recorded. A tally that adds step lengths as they come can take such a length.

Characteristic tracks at generic angles lose about 1.5 traces in 10,000, and **not in the middle**: 403 of the 445 have
walked their whole chord and report `Lost` instead of the boundary, the other 42 are within 1e-6 cm of the far side. The
track lengths are there; the boundary event is not, so a sweep cannot reflect or finish the track there.

The vertical losses (set c) are mid-flight: every one walked something first, and they start in levels without any
non-planar face. Among the horizontal ones (a x/y and d), many die on the **first step**, at the entry point on the box face
(194 of a's 686, 1,344 of d's 2,589).

None of these lines is lost on the same mesh with its columns made vertical (section 2): 0 of 7,327,776 rays.

### 4.2 Totals per set

| set | rays | lost | rays with two zero-length steps in a row | chord sum over the bound | flat part: rays / lost | straightened mesh: lost / zero / sum |
|---|---|---|---|---|---|---|
| a axis-parallel | 1,445,364 | 686 (0.047%) | 12,898 | 836 | 916,940 / 0 | 0 / 12,890 / 0 |
| b characteristic | 2,989,056 | 445 (0.015%) | 36,624 | 657 | 2,587,008 / 0 | 0 / 39,454 / 0 |
| c vertical at features | 2,065,932 | 4,999 (0.24%) | 6,635 | 0 | 854,810 / 1 | 0 / 0 / 0 |
| d in axial planes | 827,424 | 2,589 (0.31%) | 70,108 | 1,330 | 636,480 / 1 | 0 / 83,924 / 0 |

Every start point was located (`init_state` gave a cell). Losses on the first step from the entry point do exist and are
counted in section 4.5. Reference intervals were never ambiguous by construction.

Reading of the columns. **Lost** and **chord sum** follow the warp: 0 on the straightened mesh, and the chord-sum
failures are also 0 in the flat part. **Zero-length step pairs** do not follow the warp (they are as frequent, or more, on the
straightened and flat meshes): a ray through an edge or vertex crosses several cells at one point. They are not a defect count.

### 4.3 By offset

Rays lost, of the rays of one offset (a: 160,596; c: 229,548; d: 91,936).

| offset | a | c | d (z shift only) |
|---|---|---|---|
| 0 | 680 | 2,533 | 1,094 |
| +1e-12 / -1e-12 | 2 / 0 | 563 / 773 | 184 / 190 |
| +1e-9 / -1e-9 | 4 / 0 | 475 / 621 | 201 / 198 |
| +1e-6 / -1e-6 | 0 / 0 | 14 / 6 | 160 / 183 |
| +1e-3 / -1e-3 | 0 / 0 | 11 / 3 | 202 / 177 |

- a: the loss window is within 1e-9 of the lattice.
- c: the window is wider. The offsets 1e-6 and 1e-3 still lose a few rays; the first such ray of the warped layer at +1e-3 is
  again within 7.1e-15 of a mesh edge (at z = 40.52). The offset is diagonal (the same on x and y), so it can slide along a
  mesh edge that runs at 45 degrees; whether that is the reason was not checked. So these rows are not evidence that generic
  rays 1e-3 from a vertex are lost.
- d: the shift moves only z, and the losses hardly change from 1e-12 to 1e-3 (they fall from 1,094 at 0 to about 200 and stay).
  So in these sets what matters is where the line is in x, y, not how close it is to the axial plane.

### 4.4 By set

**a, offset 0** (lost / rays). The pitch grids are nested, so rows do not add.

| pitch | z | x | y |
|---|---|---|---|
| P/2 | 16 / 50 | 7 / 630 | 35 / 630 |
| P/4 | 26 / 242 | 7 / 1,386 | 35 / 1,386 |
| P/8 | 46 / 1,058 | 7 / 2,898 | 35 / 2,898 |
| P/16 | 82 / 4,418 | 7 / 5,922 | 35 / 5,922 |
| P/64 | 280 / 72,962 | 7 / 24,066 | 35 / 24,066 |
| 0.1 | 0 / 2,738 | 0 / 4,662 | 20 / 4,662 |

x and y differ (7 against 35). The deck's lattice is symmetric under the swap of x and y, the mesh is not quite (the survey:
8,493 non-planar faces in the pin at (-P, 0), 8,242 in the pin at (0, -P)). Whether that is the cause was not examined.

**b.** 37, 84, 123, 201 lost at 4, 8, 16, 32 angles per octant (0.019%, 0.021%, 0.015%, 0.013%). The polar angle does not
matter (98 to 123 lost each; exactly horizontal 110). All 445 are at an edge.

**c** (all offsets): vertex lines 3,552 of 230,040 (1.5%; at offset 0: 1,376 of 25,560, 5.4%), edge midpoints 746 of
666,882 (599 of 74,098 at offset 0), side face centres 701 of 723,582 (558 of 80,398), cap face centres **0** of 445,428.
Bottom level 2,734, warped level 2,265 (a vertical line runs the whole height, so the level only chooses the x, y).

**d.** x- and y-parallel 682 of 86,112 (0.79%), 4 angles per octant 1,907 of 741,312 (0.26%).

### 4.5 Where the rays are lost

| set | cause | class at the point reached (vertex / edge / warped face / flat face / off all faces) | warp of the last cell (none = flat cell) | lost on the first step |
|---|---|---|---|---|
| a | RecoveryFailed 686 | 102 / 548 / 0 / 0 / 36 | 1e-9: 202, 1e-8: 95, 1e-7: 80, 1e-6: 233, 1e-5: 76 | 194 |
| b | RecoveryFailed 445 | 0 / 445 / 0 / 0 / 0 | 1e-9: 219, 1e-8: 18, 1e-6: 137, 1e-5: 71 | 0 |
| c | RecoveryFailed 4,985, step cap 14 | 2,087 / 2,836 / 4 / 26 / 46 | none: 65, 1e-9: 2,279, 1e-8: 837, 1e-7: 490, 1e-6: 874, 1e-5: 454 | 0 |
| d | RecoveryFailed 2,589 | 699 / 1,777 / 0 / 0 / 113 | none: 1, 1e-9: 1,490, 1e-8: 585, 1e-7: 100, 1e-6: 270, 1e-5: 143 | 1,344 |

The warp class and the near-edge class, separated:
- **On the straightened (all-flat) mesh: none**, 0 of 7,327,776 (the same faces and vertices; a, b, d the same lines; c
  built from its own coordinates).
- **In the flat part of the real mesh: 2 of 4,995,238**, and only one of them is a flat-mesh loss:
  - d, +1e-6: start (-0.7874000000000001, -1.88976, 340.4172009999999), +y, in a flat cell, lost on a vertex of the far box
    face after the whole chord (sum 3.77951999999999755 of 3.77952). This is the near-edge class on a flat cell.
  - c, vertex line at -1e-9: start (0.16108609133181634, 0.580179668617763, 0), lost at z = 40.52 on a vertex. Its last cell
    has a face of warp 1.2e-9: the line passes within rounding of the padded box, so the split is not clean for this one.
  So the near-edge losses that `w615-cut.md` shows on a Kuhn tet mesh hardly appear on these flat prism and hexahedron
  cells with these lines (they do not show on the straightened mesh at all).
  The straightened mesh is exactly flat, but it also straightens the slightly slanted column edges, and the "flat" cells of
  the real mesh are flat only to 1e-9. So its 0 does not tell "the cell is on the non-planar path" apart from "the line is
  beside a slanted edge".
- **On the warped mesh: at edges and vertices, not in face interiors.** The loss is `RecoveryFailed`, and in c 14 rays
  reach the cap of 100,000 steps (10 to 999 cm short of their chord; all on lines through vertices at offset 0). So the
  lattice losses go with the warp, on lines along or through edges of warped cells, not through the face centres that
  `tracker-grazing` holds. Whether the mechanism is that of the red gate, and whether its fix removes these, is open.
- The warp that suffices is tiny: every decade from 1e-9 (the planarity tolerance) to 1e-5 loses.

Chord sums: over the bound on rays that were not lost 836 (a), 657 (b), 1,330 (d), none on the straightened mesh. The first
ones are errors of 6.0e-9, 4.9e-9 and 1.1e-8 cm on chords of 2 to 4 cm; by decade the errors run from 1e-10 to 1e-7 cm.
They are small, and they are over the bound.

**Where along the chord.** The absolute difference between the chord and the length walked when the ray was lost:

| set | chord complete (within the sum bound) | differs by less than 1e-6 | by 1e-6 to 1 cm | by 1 cm or more | of the incomplete: walked less / more than the chord |
|---|---|---|---|---|---|
| a | 0 | 0 | 36 | 650 | 650 / 36 |
| b | 403 | 42 | 0 | 0 | 13 / 29 |
| c | 0 | 0 | 1 | 4,998 | 4,953 / 46 |
| d | 1,057 | 46 | 238 | 1,248 | 1,393 / 139 |

**The long steps.** 11 rays of set c (all vertical, offset 0; lines through edge midpoints, vertices and side face centres)
walked more than twice their chord, all `RecoveryFailed`. The first one: start (-0.5392312496786071, -0.26743406081258825,
460), -z, 10 steps, 2,564 cm walked of 460, the longest single step 2,515 cm, position reached z = -2,104, off all faces.
Others: up to 4,097 cm in one step (start (0.6012441395342385, 0.03259851003104746, 460), -z) and, going up, 1,280 and
2,560 cm. No ray that was not lost differs from its chord by 1e-6 cm or more.

### 4.6 First failing ray of each kind (mesh as it is)

| set | kind | ray (start; direction) | numbers |
|---|---|---|---|
| a | lost | (-1.25984, -0.62992, 0); +z | RecoveryFailed at z = 40.52 after 8 steps, on a vertex (distance 7e-15), warp 3.6e-9 |
| a | zero | (1.25984, 0.62992, 0); +z | 1 pair, 61 steps |
| a | sum | (0, -1.88976, 57.5); +y | error 6.0e-9, 173 steps |
| b | lost | (-1.88976, 1.6162421052631581, 61.9987129564438); (0.994505452921406, 0.10468478451804274, 0) | RecoveryFailed at (0.70866, 1.88976), on an edge of the far box face, sum equal to the chord to 2.2e-15. 0.70866 is 9P/16: the cyclic laydown ends its tracks at rational fractions of the box, where mesh edges are; this looks like the mechanism, from one example |
| b | zero | (-1.88976, -0.671362105263158, 216.83476043975932); same direction | 1 pair |
| b | sum | (-1.88976, -0.9589826865671642, 61.9987129564438); (0.8808929232684737, -0.47331560056216493, -0) | error 4.9e-9 |
| c | lost | (0, 0.62992, 0); +z | RecoveryFailed at z = 88.440833 after 13 steps, on a vertex, warp 7.9e-6 |
| c | zero | (0.01819721927636264, -0.7632828952237909, 0); +z | 1 pair |
| c | sum | none | |
| d | lost | (-1.88976, -1.73228, 40.52); +x | RecoveryFailed at the first step, on an edge of the near box face, warp of the cell 2.5e-8 |
| d | zero | (-1.73228, 1.88976, 9.999999999999972); -y | 1 pair |
| d | sum | (0, -1.88976, 50.10416666666666); +y | error 1.1e-8 |

The summaries of the jobs carry the first ray of each kind per (set, subset, offset), with 17 digits.

### 4.7 What a user meets today

- **Axis-parallel tallies, plots, ray-traced volumes on a regular grid** that lands on pin centres, pin boundaries or the
  mesh vertices: rays abort with `Lost`. At pitch P/2 about one vertical ray in three; at P/64 one in 260. A few vertical
  rays report path far outside the mesh first (section 4.5).
- **A method-of-characteristics sweep** with cyclic tracking: about 1 trace in 6,700 (445 of 2,989,056), at every angle
  count tried, ends `Lost` at the far boundary instead of reaching it. A sweep that treats that as an error stops; one that
  drops the track biases the flux; one that keeps the segments still has no boundary event to reflect from.
- Shifting a grid off the lattice by 1e-6 removes the losses of set a, but it is not a repair: c shows that some positions
  stay bad, and a user has no way to know which.

## 5. Not covered

- The cell of each chord was not judged.
- Offsets were the same on both transverse coordinates (set d: z alone). Independent offsets were not run, so the width of the
  loss window in an arbitrary direction is not measured.
- Lines on or beside the box faces (within 0.01): excluded by rule (set c, per level: 225 vertex points, 225 cap face
  centres, 692 edge midpoints, 692 side face centres). Reflection and periodic restarts: each line ends at the
  first boundary.
- One mesh (the prism strategy of the mini 3x3 deck, after `preserve_volume`); not the 17x17 deck, not a tet strategy.
- Set c uses two levels only. Characteristic tracks: one spacing (0.05; 0.2 in set d), starts at the laydown's mid points.
- No timing. No second platform (x86 only).
- The x/y asymmetry of set a and the reason for the diagonal-offset losses in c.
- Whether `RecoveryFailed` here has the cause of the grazing defect (the line rebuilt from a rounded point): not traced in
  exact arithmetic.

## 6. Harness changes and the case that forced each

- "plane" and "layer" restated (section 1): 6,611 distinct vertex z.
- The straightening joins only column edges running less than 1e-3: joining every edge that changes z moved vertices by
  3.98 cm and inverted 556,768 cells.
- After the first runs, records were added, no line and no count changed: where along its chord a lost ray was, the first
  lost ray of the flat part, first-step losses, the sign of the difference, the first ray walking more than twice its chord.

Nothing was filtered or re-weighted after a run. No tolerance of the tracker moved. No crate file is committed, so
`run.sh crates` and `downstream` have nothing to check; no pin and no expected row moves.
