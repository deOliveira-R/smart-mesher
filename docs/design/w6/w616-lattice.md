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

**Added after the second review** (commit `ee1039b9`, before its first job `20261222-095116-w616-latt-fix3`; nothing
filtered, no earlier line or count changed). The review ran its own jobs `20261222-090720-w616-latt-rev2` and
`20261222-093838-w616-latt-rev3c`.

- **Cell check, a column of every set and both meshes.** For every step, the length of its part of the reference line
  (`start + t dir`, `t` from the sum before the step to the sum after it) that lies outside the box of the vertices of the
  cell the step names, the box grown by 1e-6 cm; a step counts when more than 1e-5 cm of it is outside. Both numbers are
  harness reporting thresholds taken from the review, not tracker tolerances. "Wrong cell" below means such a length; "over
  1 cm" and "over 1e-3 of the chord" add it over the ray. A lost ray is counted apart. The check can only miss: a wrong
  cell whose box still holds the segment passes it. **It cannot judge the rows shifted by 1e-6 cm** (a, c, d, i): such a
  line runs on the margin of the box of the cell across the face, so rounding decides; those rows are reported apart.
- (j) lines in the tangent plane of a non-planar face through its centre, the kind of the red gate: the review's 20,000
  seeded draws over the non-planar faces of all levels, random in-plane direction, same seed and lines.
- (el, fl, hl, il) sets e, f, h, i again on **every warped axial plane**: the vertex levels with at least 1,000 vertices
  from which at least one non-planar face starts. There are 15 (11 with 4,356 to 9,794 such faces, 4 with 53 to 60).
- For the class "warped face" the measured distance to the nearest edge is recorded beside it. The class limit (1e-6) is
  unchanged.

**Added after the third review** (committed before its first job here). The review split set d by plane, ran the box
laydown inside the warped planes and ran plot rows (job `20261222-112950-w616-latt-rev5b`, and `20261222-105048-w616-latt-rev4`
for the mid heights). Its sets are ported into `lattice.rs` so that they run from the commands given; their definitions were
chosen by the review after it had seen losses, and no line of them is left out here.

- (dp) the lines of set d, one row per warped plane (the other 89 planes together) and per offset. No new lines.
- (kp) set b's box laydown (spacing 0.05, horizontal) at the height of each of the 15 warped planes, 4, 8, 16, 32 angles.
- (km) at layer mid heights (40 < z < 403): the box laydown (8 angles) at every second one, and a laydown cyclic in one pin
  cell (4, 8, 16 angles, sin 1, 0.798184, 0.166648) at every fourth, in the three pins of the row y = -P.
- (pr) plot slice rows: x- and y-parallel, z = 40 + 0.1 i (i < 3630), at 0, +-P/2, +-P and +-0.61015.
- (ap) set a's x- and y-parallel lines at offset 0 (grids P/64 and 0.1), one row per position and z zone. No new lines.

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

- Mesh: 1,008,957 cells, 91,201 non-planar faces (the W6-15 numbers). Their **lowest vertices** lie between z = 40.52 and
  402.51; the cells that hold them reach higher (above the plane z = 402.39, to z = 411.81).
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
| `20261222-083013-w616-latt-fix2` | c3d-standard-4 | `38c2ae66` | all nine sets, both meshes, the long-walk records (`W616_MODE=run`, no `W616_SETS`) |
| `20261222-095116-w616-latt-fix3` | c3d-standard-8 | `ee1039b9` | sets a to j and el to il, both meshes, the cell check (same command) |
| `20261222-120923-w616-latt-fix4` | c3d-standard-8 | `3dc3ada8` | **everything**: the sets of `fix3` and dp, kp, km, pr, ap (same command) |

In `fix4` all 2,034 count rows (all columns) of the sets of `fix3`, both meshes, are byte-equal to `fix3`. The numbers of
sets dp, kp, km, pr, ap are from `fix4`.

The job summaries print the base commit `a6d8f322`, because unpushed commits travel as a patch; the commit of the harness is
the one above. The records were added after the counts were known; they filter and change nothing. In `fix2` the 536 count
rows of sets a to d are byte-equal to the earlier ones. In `fix3` all 652 count rows of `fix2` (its first nine columns:
rays to flat sum) are byte-equal, on another thread count. Numbers of the long walks of sets a to i are from `fix2`; every number
of the long walks of el to il, of the
cell check, of set j, of the warped axial planes and of the edge distances is from `20261222-095116-w616-latt-fix3`.

First jobs `20261222-015300-w616-latt-ab` (sets a, b) and `20261222-015308-w616-latt-cd` (c, d), harness `f246f93a`, command
`W616_MODE=run W616_SETS=a,b|c,d bash docs/design/w6/w615-beavrs-graze/run-lattice.sh`; tables by
`lattice_tables.py <summary.txt>...`. A "ray" below is one trace (each line is traced from both ends).

**Fourth review.** Numbers marked `rev6` are from the review's job `20261222-124458-w616-latt-rev6` (its own sets N1, N2,
N3, N5 on the same mesh and the straightened one). Those sets are **not** in `lattice.rs`: they do not reproduce from
`run-lattice.sh`.

### 4.1 In plain words

A user who runs axis-parallel rays or characteristic tracks on this mesh today loses rays, **and on many rays that are not
lost the tracker names a cell the ray is not in**. No error is raised for those: the step lengths add up to the chord.

- **Silent wrong cells** (section 4.8). Rays that are not lost, with more than 1 cm of their length given to a cell whose box
  does not hold it: axis tallies (set a) 7; vertical lines at mesh features (c) 1,761 of 1,601,857; rays that start inside
  (e) 359; along edges (f) 54; grid-wall planes (g) 13; independent offsets (i) 1,054. More than 1e-3 of the chord wrong:
  c 2,289, e 6,547 of 327,128 (2.0%), f 2,912 of 65,328, h 141, i 1,462. The largest at z = 88.44: 272 cm of a
  vertical line (c), 260 cm of a ray from inside (e), 358 cm along a column edge (f). Over all warped planes: 388 cm of a 460 cm
  chord along a column edge, and from inside 370 cm, a first step of 379.3 cm given to one cell (z = 59.69). Characteristic tracks: none
  found (sets b, kp, km: at the 16 heights of set b, in the 15 warped planes, or at layer mid heights). x- and y-parallel plot
  slice rows (set pr): 69, none over 1 cm. **Tilted** lines in the vertical lattice planes (section 4.13, `rev6`): 234, 5 over
  1 cm, largest 9.67 cm. On the straightened mesh: none (outside the rows shifted by 1e-6).
- **A horizontal line lying in the plane z = 40.52** (the lowest warped plane) **and traced from a box face** is lost almost
  always, wherever it is in x, y: the box laydown of characteristic tracks there loses **46,544 of 46,704 (99.7%)**, at 4, 8,
  16 and 32 angles alike, and in set d at offset 0 the plane loses 882 of 884 rays (867 on the first step). The review's
  pixel-centred xy rows (200 and 378 pixels) lose 788 of 792 and 1,496 of 1,504, and its lattice diagonals 156 of 156
  (`rev6`, N1, N2). Moved off the plane by 1e-12 to 1e-3 cm, set d loses 26 of 7,072 there (0.37%). **On this plane closeness
  to the plane decides.** On the other 14 warped planes the same laydown loses 0% (z = 364.73) to 0.74% (z = 59.69) (sections
  4.3 and 4.11).
- **The same plane from a start inside it loses 47%, not 99.7%.** From 2,000 seeded random points of z = 40.52, each in a
  random horizontal direction, **943 are lost**: 902 on the first step on a flat face, 41 later on an edge (`rev6`, N5). First
  failing ray: start (-1.1025648866031692, 0.640540533964967, 40.52), direction (0.9969769150794853, 0.07769833201937411, 0).
  The straightened mesh loses 0. In the other 14 warped planes the same draw loses 0 to 8 of 2,000. These are random points;
  starts at vertices, face centres and edge midpoints are set e (sections 4.4 and 4.9, up to 99.8% along +x on this plane).
- **Horizontal rows of a plot or a tally** (x- or y-parallel) lose only at a few x, y positions and only in two height bands
  (z 40 to 99, and from 364 to at least 409.7), and there the rates are large. Rows every 0.1 cm in z (up to z = 402.9),
  y-parallel in the plane x = 0 through the pin centres: **664 of
  1,180 (56%)** for z 40 to 99 and **514 of 778 (66%)** for z 364 to 403; x = +-P lose 11% to 20%, x = +P/2 16% to 17%,
  y = -P/2 15% to 17%; between z = 99 and 364 every such row loses 0 (section 4.12). Pooled figures such as 35 of 630 (set a,
  y) hide this. Above 402.9 the loss by position is known from set ap, at one height: at z = 409.6875 its y-parallel rows lose 2 of 2
  at x = 0 and 1 of 2 at x = -1.25984 (first ray (0, -1.88976, 409.6875) along +y, first step, warp of the cell 9.0e-6).
- **Tilted lines lying in the vertical lattice planes** x = c or y = c (oblique rows of a vertical plot slice, r-z tracks
  through pin centres and pin boundaries) lose too, so this is not a matter of horizontal rows: **3,221 of 87,120** (3.7%), in
  the plane x = 0 **55%** of the lines centred in z 40 to 99 or 364 to 403; the straightened mesh loses 0 (section 4.13,
  `rev6`).
- **Lost rays, by where they run.** The rates depend strongly on the axial plane, and the most warped plane (z = 88.44, the
  one sets e, f, h, i used at first) is **not** the worst: it is the mildest of the 11 heavily warped planes for set e.
  Over those 11 planes (section 4.9): rays starting inside at vertices, face centres and edge midpoints lose **3.3% to 28%**;
  lines along cap edges **19% to 99.8%** (22,087 of 22,142 at z = 40.52); along column edges 12% to 28%; along side face
  diagonals 10% to 21%; rays along +x from cap face centres up to 99.8%. The 4 planes with only 53 to 60 non-planar faces
  lose 0.2% to 0.3% of set e.
- **Lines tangent to a warped face at its centre** (set j, the red gate's kind) lose **4,651 of 37,964 (12%)**, in the face
  interior: 4,419 walk until the cap of 100,000 steps, 232 stop with `RecoveryFailed` (section 4.10).
- **Vertical lines.** In the grid-wall planes 510 of 4,584 (11%); vertical tallies on a coarse lattice grid (pitch P/2, at
  offset 0) 16 of 50.
- **The tracker also hands the caller steps that are wildly too long, as successful steps.** The largest single step is
  **9.4e17 cm** (a line along a side face diagonal at z = 383.56; 4.3e16 along a column edge at z = 88.44; the box is 460 cm
  high). In every one of the 1,592 rays of sets a to i (e, f, h, i at z = 88.44) and of the 10,981 of el to il that walked
  more than 1 cm past their reference chord, the excess arrives in ordinary steps (`CellFace` or `RegionBoundary`); the
  `Lost(RecoveryFailed)` comes on the **next** step, with dist 0. Tilted lines in the vertical lattice planes have such steps
  too (26.6 cm on a chord of 4.05 cm, section 4.13).
- **Moving off the lattice helps less than the equal shifts suggested.** A vertical line through a vertex of z = 88.44 moved
  by 1e-3 cm in y alone is still lost in 201 of 8,082 cases (2.5%); moved in a general direction, in none.
- **Characteristic tracks away from the planes** lose little, and the rate depends on the heights chosen. At the 16 seeded
  heights of set b (none in a mesh plane; 2 below z = 40.52, 1 between 40.52 and 99, 8 between 99 and 364, 1 at 410.4, 4 above
  412) about 1.5 traces in 10,000: 403 of the 445 have walked
  their whole chord and report `Lost` instead of the boundary, the other 42 are within 1e-6 cm of the far side. Over the
  rays of set b that meet a warped cell that is 445 of 402,048 (0.11%). At layer mid heights of the warped range the same
  box laydown loses 120 of 267,976 (0.045%) and a laydown cyclic in one pin 926 of 1,469,952 (0.063%). **In** a warped plane:
  the bullet on z = 40.52 above.

None of these lines is lost on the same mesh with its columns made vertical (section 2).

### 4.2 Totals per set

| set | rays | lost | rays with two zero-length steps in a row | chord sum over the bound | flat part: rays / lost | straightened mesh: lost / zero / sum |
|---|---|---|---|---|---|---|
| a axis-parallel | 1,445,364 | 686 (0.047%) | 12,898 | 836 | 916,940 / 0 | 0 / 12,890 / 0 |
| b characteristic | 2,989,056 | 445 (0.015%) | 36,624 | 657 | 2,587,008 / 0 | 0 / 39,454 / 0 |
| c vertical at features | 2,065,932 | 4,999 (0.24%) | 6,635 | 0 | 854,810 / 1 | 0 / 0 / 0 |
| d in axial planes | 827,424 | 2,589 (0.31%) | 70,108 | 1,330 | 636,480 / 1 | 0 / 83,924 / 0 |
| e starts inside | 338,262 | 11,134 (3.3%) | 4,560 | 2 | 23,498 / 0 | 0 / 7,526 / 0 |
| f along edges | 80,808 | 15,480 (19%) | 12,324 | 5 | none | 0 / 39,728 / 0 |
| g vertical in grid-wall planes | 4,584 | 510 (11%) | 16 | 0 | none | 0 / 0 / 0 |
| h rows of side face centres | 85,362 | 409 (0.48%) | 2,711 | 0 | 1,764 / 0 | 0 / 10,736 / 0 |
| i independent offsets | 129,312 | 2,787 (2.2%) | 2,555 | 0 | 1,608 / 0 | 0 / 0 / 0 |
| j tangent to a warped face | 37,964 | 4,651 (12%) | 5,169 | 0 | none | 0 / 12,660 / 0 |
| el: e on 15 warped planes | 4,400,610 | 441,921 (10%) | 66,970 | 37 | 555,244 / 0 | 0 / 101,237 / 0 |
| fl: f on 15 planes | 1,081,072 | 200,795 (19%) | 269,835 | 19 | 117,214 / 0 | 0 / 515,844 / 0 |
| hl: h on 15 planes | 1,069,638 | 1,930 (0.18%) | 60,184 | 2 | 1,764 / 0 | 0 / 134,020 / 0 |
| il: i on 15 planes | 1,767,136 | 32,824 (1.9%) | 21,842 | 0 | 555,288 / 0 | 0 / 0 / 0 |
| kp box laydown in warped planes | 700,560 | 47,909 (6.8%) | 3,578 | 1,262 | none | 0 / 25,647 / 0 |
| km laydowns at mid heights | 1,737,928 | 1,046 (0.060%) | 50,150 | 794 | 1,255,696 / 0 | 0 / 60,267 / 0 |
| pr plot slice rows | 101,640 | 2,508 (2.5%) | 71,013 | 100 | 74,844 / 0 | 0 / 97,906 / 0 |

Sets dp and ap are the lines of d and of a's horizontal rows at offset 0, keyed otherwise; they are not added again.

**A total is an average over its planes, positions and offsets and can hide a concentration.** Set d's 0.31% is over 104
planes and 9 offsets, while the plane z = 40.52 at offset 0 alone loses 882 of 884 (table in section 4.3). Set a's rate is
mostly rays that meet no warped cell (section 4.4).

These columns do not show the rays that are not lost and name a wrong cell: section 4.8.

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

- These rows are **equal shifts** of both transverse coordinates. In set a, with that shift, nothing is lost from 1e-6 on;
  that says nothing about a shift in one coordinate.
- c: with the equal shift, 1e-6 and 1e-3 still lose a few rays.
- d: the shift moves only z. **The plane z = 40.52 alone gives 882 of the 1,094 losses at offset 0**, and there the shift
  decides: 882 of 884 at 0, 26 of 7,072 over the eight shifts (0 for every downward one; 2, 4, 8 and 12 of 884 upward). Over the
  other 103 planes the losses hardly change with the shift (212 of 91,052 at 0, 152 to 198 at each shift): there what matters
  is where the line is in x, y.

**Set d by plane** (job `fix4`, set dp; lost / rays; the straightened mesh loses 0 of 827,424):

| plane | offset 0: x and y rows | offset 0: 4 angles | the eight shifts together |
|---|---|---|---|
| z 40.5200 | 92 / 92 | 790 / 792 | 26 / 7,072 (0.37%) |
| z 50.1042 | 2 / 92 | 6 / 792 | 57 / 7,072 (0.81%) |
| z 59.6883 | 6 / 92 | 18 / 792 | 65 / 7,072 (0.92%) |
| z 69.2725 | 4 / 92 | 3 / 792 | 56 / 7,072 (0.79%) |
| z 78.8567 | 4 / 92 | 7 / 792 | 71 / 7,072 (1.0%) |
| z 88.4408 | 1 / 92 | 8 / 792 | 71 / 7,072 (1.0%) |
| z 364.7250 | 0 / 92 | 0 / 792 | 42 / 7,072 (0.59%) |
| z 374.1412 | 4 / 92 | 12 / 792 | 76 / 7,072 (1.1%) |
| z 374.1707 | 3 / 92 | 7 / 792 | 72 / 7,072 (1.0%) |
| z 383.5574 | 4 / 92 | 4 / 792 | 58 / 7,072 (0.82%) |
| z 383.6165 | 1 / 92 | 4 / 792 | 57 / 7,072 (0.81%) |
| z 392.9736 | 2 / 92 | 9 / 792 | 73 / 7,072 (1.0%) |
| z 393.0622 | 3 / 92 | 5 / 792 | 61 / 7,072 (0.86%) |
| z 402.3898 | 4 / 92 | 6 / 792 | 70 / 7,072 (0.99%) |
| z 402.5080 | 3 / 92 | 5 / 792 | 83 / 7,072 (1.2%) |
| the other 89 planes together | 25 / 8,188 | 52 / 70,488 | 557 / 629,408 (0.089%) |

First failing ray of the plane z = 40.52 in set d: x and y rows, (-1.88976, -1.73228, 40.52) along +x, on an edge; 4 angles,
(-0.94488, -1.88976, 40.52) along (0.99451, 0.10468, 0), on a vertex. Both on the first step with nothing walked.

**Independent offsets (set i):** vertical lines through the vertices of the warped level, lost of 8,082 each.

| offset | x only | y only | (x, -y) | (0.8, 0.6) times |
|---|---|---|---|---|
| 1e-12 | 254 | 446 | 217 | 245 |
| 1e-9 | 218 | 461 | 159 | 219 |
| 1e-6 | 46 | 260 | 6 | 6 |
| 1e-3 | 47 | 201 | 2 | 0 |

A shift along one axis or a diagonal keeps the line in a plane or on edges of the lattice, and such a line is still lost at
1e-3 cm (of the 250 losses at 1e-3, 248 end on an edge, 2 on a flat face). The shift in a general direction gives 0 there.
So the 1e-3 losses are lines that slide along an edge or a lattice plane, not generic lines near a vertex; and the c rows
above (11 and 3 of 229,548 at 1e-3) do not show how often it happens.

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

**The pooled rows above are diluted.** Most horizontal rows of set a meet no warped cell. Over the rays outside the flat
part, at offset 0 (from the `fix3` rows):

| pitch | x: all rays | x: outside the flat part | y: all rays | y: outside the flat part |
|---|---|---|---|---|
| P/2 | 7 / 630 | 7 / 150 (4.7%) | 35 / 630 | 35 / 150 (23%) |
| P/4 | 7 / 1,386 | 7 / 330 (2.1%) | 35 / 1,386 | 35 / 330 (11%) |
| P/8 | 7 / 2,898 | 7 / 690 (1.0%) | 35 / 2,898 | 35 / 690 (5.1%) |
| P/16 | 7 / 5,922 | 7 / 1,410 (0.50%) | 35 / 5,922 | 35 / 1,410 (2.5%) |
| P/64 | 7 / 24,066 | 7 / 5,730 (0.12%) | 35 / 24,066 | 35 / 5,730 (0.61%) |
| 0.1 | 0 / 4,662 | 0 / 1,110 | 20 / 4,662 | 20 / 1,110 (1.8%) |

**By position and z zone** (set ap, job `fix4`: the P/64 and 0.1 grids at offset 0; 449 of the 456 (axis, grid, position)
lose nothing; these seven are all that lose; z below 40.52 and 99 to 364 lose nothing anywhere):

| rows | position | z 40.52 to 99 | z 364 to 402.51 | z above 402.51 |
|---|---|---|---|---|
| x-parallel, P/64 | y = -0.62992 | 6 / 16 | 1 / 12 | 0 / 14 |
| y-parallel, P/64 | x = -1.25984 | 3 / 16 | 1 / 12 | 1 / 14 |
| y-parallel, P/64 | x = -0.62992 | 1 / 16 | 0 / 12 | 0 / 14 |
| y-parallel, P/64 | x = 0 | 9 / 16 | 9 / 12 | 2 / 14 |
| y-parallel, P/64 | x = 0.62992 | 3 / 16 | 2 / 12 | 0 / 14 |
| y-parallel, P/64 | x = 1.25984 | 3 / 16 | 1 / 12 | 0 / 14 |
| y-parallel, 0.1 | x = 0 | 9 / 16 | 9 / 12 | 2 / 14 |

In the column "z above 402.51" only 2 of the 14 rays of a position meet a warped cell (12 are in the flat part): those at
z = 409.6875. So there x = 0 loses 2 of 2 and x = -1.25984 1 of 2.

**b** (16 heights, none in a mesh plane). 37, 84, 123, 201 lost at 4, 8, 16, 32 angles per octant (0.019%, 0.021%, 0.015%,
0.013%). At these heights the polar angle does not matter (98 to 123 lost each; exactly horizontal 110) and all 445 are at
an edge. In the warped planes the picture is another one (section 4.11).

**c** (all offsets): vertex lines 3,552 of 230,040 (1.5%; at offset 0: 1,376 of 25,560, 5.4%), edge midpoints 746 of
666,882 (599 of 74,098 at offset 0), side face centres 701 of 723,582 (558 of 80,398), cap face centres **0** of 445,428.
Bottom level 2,734, warped level 2,265 (a vertical line runs the whole height, so the level only chooses the x, y).

**d.** x- and y-parallel 682 of 86,112 (0.79%), 4 angles per octant 1,907 of 741,312 (0.26%). Both are averages over 104 planes
and 9 offsets; the plane z = 40.52 at offset 0 gives 882 of these 2,589 losses (by plane: section 4.3).

**e, rays that start inside**, z = 88.44 (the other planes: section 4.9; lost / rays; all located, "nothing walked" counts the rays lost on their first step):

| start | +z | -z | +x | -y | 45 deg | (0.3,-0.5,0.7) | nothing walked |
|---|---|---|---|---|---|---|---|
| vertex | 331 / 4,041 | 594 | 690 | 808 | 561 | 0 | 1,844 |
| cap face centre | 0 / 7,270 | 0 | 786 | 649 | 597 | 0 | 458 |
| side face centre | 217 / 14,227 | 121 | 18 | 111 | 0 | 1 | 456 |
| edge midpoint | 486 / 30,839 | 493 | 1,624 | 1,741 | 1,305 | 1 | 2,779 |

**f, along edges** (lost / traces): cap edges 4,777 / 22,142; column edges 2,038 / 8,082; side face diagonals 8,665 / 50,584.
**h, horizontal rows of side face centres** (of 28,454 traces each): in the plane of the face 201, x-parallel 76, y-parallel
132; on the first step at an edge of the box face 151, 76, 85. The harness puts 3, 0, 3 of them in the class "warped face":
**they are edge losses too**, their points being 1.0000000003e-6 from an edge, just beyond the class limit of 1e-6.
**g, vertical lines in the grid-wall planes** (lost of 382 per plane):

| plane at | -1.86999 | -0.64969 | -0.61015 | 0.61015 | 0.64969 | 1.86999 |
|---|---|---|---|---|---|---|
| x = | 0 | 150 | 1 | 108 | 2 | 140 |
| y = | 1 | 47 | 3 | 36 | 1 | 21 |

The review's job (`20261222-065617-w616-latt-rev-own4`) has the same lines for e from vertices and face centres, g, h and i,
and its counts are equal to these. Its counts for e from edge midpoints and for f differ from these because it took other
midpoints and repeated shared edges: it has 12,120 of 64,060 along column edges (19%), 4,450 of 28,454 along diagonals (16%)
and 10,711 of 43,620 along cap edges (25%), against 25%, 17% and 22% here.

### 4.5 Where the rays are lost

| set | cause | class at the point reached (vertex / edge / warped face / flat face / off all faces) | warp of the last cell (none = flat cell) | lost on the first step |
|---|---|---|---|---|
| a | RecoveryFailed 686 | 102 / 548 / 0 / 0 / 36 | 1e-9: 202, 1e-8: 95, 1e-7: 80, 1e-6: 233, 1e-5: 76 | 194 |
| b | RecoveryFailed 445 | 0 / 445 / 0 / 0 / 0 | 1e-9: 219, 1e-8: 18, 1e-6: 137, 1e-5: 71 | 0 |
| c | RecoveryFailed 4,985, step cap 14 | 2,087 / 2,836 / 4 / 26 / 46 | none: 65, 1e-9: 2,279, 1e-8: 837, 1e-7: 490, 1e-6: 874, 1e-5: 454 | 0 |
| d | RecoveryFailed 2,589 | 699 / 1,777 / 0 / 0 / 113 | none: 1, 1e-9: 1,490, 1e-8: 585, 1e-7: 100, 1e-6: 270, 1e-5: 143 | 1,344 |

The warp class and the near-edge class, separated:
- **On the straightened (all-flat) mesh: none**, 0 of 7,327,776 (sets a to d; e to i: 0 of 638,328) (the same faces and vertices; a, b, d the same lines; c
  built from its own coordinates).
- **In the flat part of the real mesh: 2 of 4,995,238** (sets a to d; e to i: 0 of 26,870), and only one of them is a flat-mesh loss:
  - d, +1e-6: start (-0.7874000000000001, -1.88976, 340.4172009999999), +y, in a flat cell, lost on a vertex of the far box
    face after the whole chord (sum 3.77951999999999755 of 3.77952). This is the near-edge class on a flat cell.
  - c, vertex line at -1e-9: start (0.16108609133181634, 0.580179668617763, 0), lost at z = 40.52 on a vertex. Its last cell
    has a face of warp 1.2e-9: the line passes within rounding of the padded box, so the split is not clean for this one.
  So the near-edge losses that `w615-cut.md` shows on a Kuhn tet mesh hardly appear on these flat prism and hexahedron
  cells with these lines (they do not show on the straightened mesh at all).
  The straightened mesh is exactly flat, but it also straightens the slightly slanted column edges, and the "flat" cells of
  the real mesh are flat only to 1e-9. So its 0 does not tell "the cell is on the non-planar path" apart from "the line is
  beside a slanted edge".
- **On the warped mesh, sets a to i: mostly at vertices and edges.** (In e and f many rays also stop on a flat face or off
  all faces, table below; 456 rays of e from side face centres are lost on their first step, inside a face.) The loss is `RecoveryFailed`, and in c 14 rays reach the cap of
  100,000 steps (10 to 999 cm short of their chord; all on lines through vertices at offset 0). **The class "warped face" of
  these nine sets is not a face-interior class:** all 36 of its rays (c 4, e 19, f 5, h 6, i 2) have their point between
  1.0e-6 and 1.34e-6 cm from an edge, that is, edge losses just beyond the class limit (job `fix3`; the limit is not moved,
  the distance is stated beside the class). So in sets a to i, with e, f and h at z = 88.44, no ray is lost on a warped
  face away from an edge (on other planes set f has some, section 4.9).
- **Lines that are aimed at face interiors do lose there:** set j (section 4.10), 4,626 of its 4,651 losses on a warped face,
  4,624 of them with no edge within 1e-3 cm. Whether the mechanism is that of the red gate, and whether its fix removes
  these, was not traced in exact arithmetic and is open.
- The warp that suffices is tiny: every decade from 1e-9 (the planarity tolerance) to 1e-5 loses.

Chord sums: over the bound on rays that were not lost 836 (a), 657 (b), 1,330 (d), none on the straightened mesh. The first
ones are errors of 6.0e-9, 4.9e-9 and 1.1e-8 cm on chords of 2 to 4 cm; by decade the errors run from 1e-10 to 1e-7 cm.
They are small, and they are over the bound.

Sets j and el to il, chord sums over the bound on rays not lost (job `fix3`): j 0, il 0, el 37 (errors in the decades 1e-10
to 1e-8), fl 19 (1e-8 and 1e-7), hl 2 (1e-9). The harness keeps the first such error of each row and the decades of all; the
largest among those kept is 9.47e-7 cm on a chord of 395 cm (fl, along a side face diagonal at z = 88.44). kp 1,262, km 794, pr 100 (none above the 1e-7 decade). All 0 on the straightened mesh.

Sets kp, km, pr (job `fix4`), cause `RecoveryFailed` in every case:

| set | vertex | edge | off all faces | lost on the first step, nothing walked | warp of the last cell |
|---|---|---|---|---|---|
| kp | 2,035 | 45,874 | 0 | 46,243 of 47,909 | 1e-9 to 1e-5 |
| km | 0 | 1,046 | 0 | 2 of 1,046 | 1e-9 to 1e-5 |
| pr | 0 | 1,904 | 604 | 1,872 of 2,508 | 1e-9 to 1e-5 |

**Where along the chord.** The absolute difference between the chord and the length walked when the ray was lost:

| set | chord complete (within the sum bound) | differs by less than 1e-6 | by 1e-6 to 1 cm | by 1 cm or more | of the incomplete: walked less / more than the chord |
|---|---|---|---|---|---|
| a | 0 | 0 | 36 | 650 | 650 / 36 |
| b | 403 | 42 | 0 | 0 | 13 / 29 |
| c | 0 | 0 | 1 | 4,998 | 4,953 / 46 |
| d | 1,057 | 46 | 238 | 1,248 | 1,393 / 139 |

**Sets e to i**, class at the point reached (mesh as it is). The cause is `RecoveryFailed`, except 7 rays at the step cap
(2 of e from vertices, 2 from edge midpoints, 2 of f along column edges, 1 along a diagonal):

| set | vertex | edge | warped face | flat face | off all faces | lost on the first step |
|---|---|---|---|---|---|---|
| e from vertices | 2,102 | 370 | 0 | 280 | 232 | 1,844 |
| e from cap face centres | 0 | 620 | 0 | 1,266 | 146 | 458 |
| e from side face centres | 0 | 7 | 1 | 458 | 2 | 456 |
| e from edge midpoints | 99 | 4,014 | 18 | 1,027 | 492 | 2,779 |
| f along cap edges | 872 | 2,734 | 0 | 864 | 307 | 1,511 |
| f along column edges | 969 | 285 | 0 | 2 | 782 | 0 |
| f along diagonals | 7,809 | 621 | 5 | 3 | 227 | 8 |
| g | 8 | 499 | 0 | 3 | 0 | 0 |
| h | 0 | 402 | 6 | 0 | 1 | 312 |
| i | 805 | 1,947 | 2 | 5 | 28 | 0 |

The "warped face" column of this table and of the one of sets a to d is within 1.34e-6 cm of an edge in every row (above):
read it as edge.

Warp of the last cell: as in sets a to d, every decade from 1e-9 to 1e-5; a flat last cell in 143 of e's lost rays, 218 of
f's, 1 of h's, none of g's and i's.

Chord sums over the bound on rays of e to i that were not lost: 2 in e (errors 4.6e-9 and 9.9e-9 cm), 4 along cap edges
(1e-8 decade), 1 along a diagonal (9.5e-7 cm on a chord of 395 cm, the largest of the report).

The largest steps of f are round powers of two (3.602880e16 is 2^55, 1.125900e15 is 2^50), which may help to find the cause.

The generic direction (0.3, -0.5, 0.7) from the points of set e loses 2 of 56,377: a random direction from such a point is
nearly always fine, a lattice direction is not.

**The long walks, and which step carries them.** "Past the chord" below means walked more than 1 cm beyond the reference
chord. Every such ray is lost in the end; no ray that was not lost is past its chord. **Wrong lengths are not only on lost
rays:** a ray that is not lost can give length to a cell it has left while its sum equals the chord (section 4.8: e 7,221,
c 4,243, f 3,727, i 2,906 rays, up to 358 cm at z = 88.44 and 388 cm on other planes), and lost rays can have had such a
step before (e 2,966, f 2,644). The table is for sets a to i, e, f, h, i at z = 88.44. On the 15 warped planes (el to il, job
`fix3`) the same holds with larger numbers: past the chord el 1,156, fl 9,569, hl 15, il 241 rays, all lost, all with the
next step `Lost` at dist 0; largest single step 2.3e12 (el), 9.4e17 (fl), 10.7 (hl), 7.4e6 (il) cm. Set j: none past its
chord.

| set | rays past the chord | largest single step (cm) | largest walk (cm) | the excess arrives in | then |
|---|---|---|---|---|---|
| a, b, d, g, h | 0 | | | | |
| c | 45 (36 at offset 0, 9 at 1e-12 and 1e-9) | 7.448301e6 | 7.448685e6 | `CellFace` 16, `RegionBoundary` 29 | next step `Lost`, dist 0: 45 of 45 |
| e | 321 | 7.448301e6 | 7.448597e6 | `CellFace` 250, `RegionBoundary` 71 | 321 of 321 |
| f | 1,198 | 4.3e16 | 4.3e16 | `CellFace` 1,095, `RegionBoundary` 103 | 1,198 of 1,198 |
| i | 28 | 3.391e5 | 3.392e5 | `CellFace` 28 | 28 of 28 |

The step named is the first that takes the running sum past the chord. In all 1,592 rays it is **the step just before
`Lost`**: the whole excess arrives in one successful step, with the state in a next cell. That one step is itself longer
than the chord by more than 1 cm in 13 of 45 (c), 299 of 321 (e), 1,178 of 1,198 (f), 8 of 28 (i); in the others it is
shorter than the chord and the sum still overshoots.
Not limited to vertical rays: along cap edges a horizontal ray walks 1.1e15 cm on a chord of 1.86 cm (start
(1.88976, -0.07922462115980322, 88.44083333333334)), and from a vertex along +x 7.3e5 cm on 3.23 cm (start
(-1.33610875, -0.6496907113161371, 88.44083333333334)). The largest of all: start
(-0.14135522860413466, -0.8247933400313583, 460), direction (-3.2e-17, -4.6e-17, -1), along a column edge, step 44 of 46 is
4.314632e16 cm (`CellFace`), position reached z = -4.3e16.

The 11 rays of set c at offset 0 that walked more than twice their chord of 460 (two pairs differ only in the last bits
because they come from two subsets):

| start | direction | longest step (cm) | step of | ends | walked (cm) |
|---|---|---|---|---|---|
| (1.2598400000000003, 0.62992, 0) | +z | 7.448301e6 | 48 of 50 | `CellFace` | 7.448685e6 |
| (-0.6101499999999999, 1.2937238177883128, 0) | +z | 1.508080e5 | 11 of 13 | `CellFace` | 1.508869e5 |
| (0.6101500000000001, 1.3276118143335893, 0) | +z | 9.013491e4 | 11 of 13 | `CellFace` | 9.021377e4 |
| (0.6012441395342385, 0.03259851003104746, 460) | -z | 4.096579e3 | 44 of 46 | `RegionBoundary` | 4,458.554 |
| (1.859760827493376, 0.048849956523286116, 0) | +z | 3.413816e3 | 11 of 13 | `RegionBoundary` | 3,492.672 |
| (0.4019457276049079, 0.811809923361361, 0) | +z | 2.560362e3 | 7 of 9 | `RegionBoundary` | 2,600.882 |
| (-0.5392312496786071, -0.26743406081258825, 460) | -z | 2.515490e3 | 8 of 10 | `RegionBoundary` | 2,563.684 |
| (-0.5392312496786072, -0.26743406081258814, 460) | -z | 2.515490e3 | 8 of 10 | `RegionBoundary` | 2,563.684 |
| (0.40194572760490777, 0.8118099233613609, 0) | +z | 1.280181e3 | 7 of 9 | `RegionBoundary` | 1,320.701 |
| (-0.5464758561838644, 0.25282665363569473, 0) | +z | 1.257745e3 | 50 of 52 | `RegionBoundary` | 1,650.719 |
| (1.2598400000000003, 0.62992, 460) | -z | 1.105657e3 | 44 of 46 | `CellFace` | 1,477.216 |

(Step numbers count from 0, out of the number of steps of the ray; the last step is the `Lost` one.)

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

| e | lost | (0, 0.62992, 88.44083333333333) from inside; +z | RecoveryFailed on the first step, on a vertex, warp 7.9e-6 |
| f | lost (column edge) | (0, 0.62992, 0); +z | RecoveryFailed at z = 88.440833 after 13 steps, on a vertex, warp 7.9e-6 |
| g | lost (of the plane x = 0.61015; not the first in set order) | (0.61015, -1.85039, 0); +z | RecoveryFailed at z = 40.52 after 8 steps, on an edge (7e-15), warp 4.1e-7 |
| h | lost | (1.88976, -0.62992, 93.23291666666667); -x | RecoveryFailed on the first step, on an edge of the box face, warp 9.1e-6 |
| i | lost (of x only 1e-9; not the first in set order) | (1e-9, -0.62992, 0); +z | RecoveryFailed at z = 88.440833 after 13 steps, on a vertex, warp 7.9e-6 |

The first rays of the wrong-cell kind and of set j are in sections 4.8 and 4.10.

The first failing rays of the sets added after the third review are in sections 4.3 (dp), 4.11 (kp, km) and 4.12 (pr). The
tables of 4.3, 4.4, 4.11 and 4.12 are printed by `lattice_tables.py` from the summary of `fix4`.

The summaries of the jobs carry the first ray of each kind per (set, subset, offset), with 17 digits, and the first 60 rays
past their chord of each row (`first past`); `lattice_tables.py <summary.txt>` prints them, with the largest step and walk
over all rows (`max longest step`, `max longest walk`) and the class histograms.

### 4.7 What a user meets today

- **A plot slice or a row tally in a vertical plane.** A user plotting the x = 0 slice meets the defect at once: with rows
  every 0.1 cm (up to z = 402.9), y-parallel rows lose 56% between z = 40 and 99 and 66% between 364 and 403, and the loss
  goes on above (z = 409.6875, set ap) (about half on their first step,
  the others after walking up to 0.01 cm beyond their chord); y-parallel rows at x = +-P and +P/2 and x-parallel rows at y = -P/2
  lose 11% to 20%, x = -P/2 and y = +P/2 under 1%, y = -P, 0, +P nothing; rows in the grid-wall planes +-0.61015 and all
  such rows between z = 99 and 364 lose nothing (section 4.12).
  First failing ray: (0, -1.88976, 40.6) along +y, on the first step, at an edge.
- **An oblique slice, or an r-z tally, in a vertical lattice plane.** Tilted rows meet the same defect: with the line centre in
  z 40 to 99 or 364 to 403 the plane x = 0 loses 55%, x = +-P, x = +P/2 and y = -P/2 16% to 19%, x = -P/2 1.7%, y = +P/2
  0.3%, y = -P, 0, +P nothing; between those bands the loss is small but not 0 (section 4.13). Some rays that are not lost
  carry up to 9.67 cm in a wrong cell, and a lost ray can first hand out an ordinary step far longer than its chord.
- **Vertical tallies and ray-traced volumes on a regular grid** that lands on pin centres, pin boundaries or grid walls: rays
  abort with `Lost` (offset 0: at pitch P/2 about one vertical ray in three, 16 of 50; at P/64 one in 260), and a few that
  complete put centimetres of track in the wrong cell (7 rays of set a; 1 in 900 of the vertical lines of set c).
- **A tally that trusts the tracker is wrong without any error.** On the silent rays of section 4.8 every step is an ordinary
  one, the sum equals the chord, the position stays inside the model, and the track length goes to the wrong
  cell (and material). **No check on the running sum or the position against the bounds of the model finds them.** Only a
  check of each step against the named cell does (does the segment lie in that cell?); the box check used here is such a
  check, and it is only a lower bound.
- **A tally that adds step lengths as they come also takes wrong lengths before it sees an error** on the lost rays: a step far
  longer than the box arrives as an ordinary step, and `Lost` only after it (section 4.5). The running sum against the model
  chord shows these, and then the whole ray has to be discarded. Every trace here calls `step` with the limit `INFINITY`:
  these are the lengths a caller without a limit of its own receives.
- **A source or a collision point inside the mesh** that lies on a vertex, face centre or edge midpoint of a warped plane:
  3.3% to 28% of the rays of set e are lost, depending on the plane (the 11 heavily warped ones), and 0.3% to 6% of those not
  lost have more than 1e-3 of their length in a wrong cell. Exact points like these arise from plots and from tallies
  placed on the lattice; a random collision site does not land there. A source spread over the plane z = 40.52 itself needs no
  lattice point: 47% of horizontal rays from random points of that plane are lost (section 4.1).
- **A method-of-characteristics sweep** with cyclic tracking: what it meets depends on its heights. **If one of them is the
  plane z = 40.52, practically every track of that height, started on a box face, is lost on its first step** (46,544 of
  46,704, at 4 to 32 angles).
  In the other warped planes 0% to 0.74% are lost. **x- and y-parallel rows lying in z = 40.52**, traced from a box face (an
  xy plot or tally row at that height), lose 92 of 92. At heights off the planes the rate is small: 1 trace in 6,700 at the 16 seeded heights of
  set b (where they lie: section 4.1), 1 in 1,400 to 2,300 at layer mid heights of z = 40 to 403; these end `Lost` mostly
  at the far boundary instead of reaching it. No wrong cell was found on any of these tracks. A sweep that
  treats `Lost` as an error stops; one that drops the track biases the flux; one that keeps the segments still has no
  boundary event to reflect from.
- Shifting a grid by the same 1e-6 in both coordinates removes the losses of set a. A shift in one coordinate does not
  (section 4.3), and it is not a repair: a user has no way to know which positions are bad.

### 4.8 Wrong cells (job `20261222-095116-w616-latt-fix3`)

Rays **not lost**, rows not shifted by 1e-6 (a, c, d, i), with a wrong-cell length (section 1); "lost" counts the lost rays
that already had one before the loss.

| set | not lost | any | over 1 cm | over 1e-3 of the chord | largest (cm) | lost, with a wrong cell before |
|---|---|---|---|---|---|---|
| a | 1,123,486 | 12 | 7 | 12 | 10.3 | 37 |
| b | 2,988,611 | 0 | 0 | 0 | | 0 |
| c | 1,601,857 | 4,243 | 1,761 | 2,289 | 272 | 138 |
| d | 641,306 | 16 | 0 | 6 | 0.0065 | 84 |
| e | 327,128 | 7,221 | 359 | 6,547 | 260 | 2,966 |
| f | 65,328 | 3,727 | 54 | 2,912 | 358 | 2,644 |
| g | 4,074 | 401 | 13 | 20 | 19.2 | 3 |
| h | 84,953 | 142 | 0 | 141 | 0.39 | 73 |
| i | 94,515 | 2,906 | 1,054 | 1,462 | 104 | 133 |
| j | 33,313 | 17 | 0 | 0 | 0.0062 | 0 |

- On the warped planes (section 4.9) the largest is 388 cm (a column edge at z = 402.39).
- **The straightened mesh: none** in these rows.
- **The rows shifted by 1e-6, not judged** (the line is on the margin): wrong-cell rays c 2,250, of which 1,928 meet no
  warped cell and are the margin itself; d 5; i 549 (21 flat). On the straightened mesh 1 ray of d and 180 of il, all in
  these rows. The other rows have no flat-part ray with a wrong cell.

First ray over 1 cm of each set, in set order, mesh as it is (start; direction). "Step k" counts from 0; the cell's box is
that of its vertices. **The two numbers of a step are distances along the ray from its start**, the box is in z.

| set | ray | the first wrong step | wrong length of the ray (cm) |
|---|---|---|---|
| a | (0, -1.8700750000000002, 0); +z | step 51 of 59: 409.457 to 416.474 in cell 395958, box z 402.39 to 411.81 | 4.67 |
| c | (0, -1.86999, 460); -z | step 50 of 55: 409.896 to 424.272 in cell 370936, box z 40.52 to 50.10 | 4.79 |
| e | (0.47934929731928555, 0.8954481376594445, 88.44083333333333); +z, from inside | step 32 of 45: 276.284 to 289.664 in cell 937452, box z 364.73 to 374.14; `RegionBoundary` | 3.96 |
| f | (-0.3646746876864396, -1.88976, 88.44083333333333); (0.5324801546694735, 0.8464424876405802, 0) | step 108 of 140: 1.752 to 3.688 in cell 234056 | 1.92 |
| g | the ray of c above (plane y = -1.86999) | | 4.79 |
| i | (0.026528260870565163, -0.649690737798632, 0); +z (x shifted 1e-12) | step 11 of 57: 78.857 to 90.534 in cell 374702, box z 78.86 to 88.44 | 2.09 |

Two examples found by the review, from inside and from the entry (the largest of each set is in the table above; the largest
of all is in set fl, 388 cm: start (-0.44786006217566365, 0.8139109071744743, 460), (-3.5e-6, -3.2e-6, -1) to these digits,
step 8, z = 402.39):

- (0.6585958604657617, -0.032598510031047766, 88.44083333333336); +z, from inside. **Step 0 is 269.51 cm**, all given to cell
  115439, whose box ends at z = 98.025; it ends `RegionBoundary`. The ray then finishes at the boundary, 18 steps, sum
  371.5592 = chord. Wrong length 259.9 cm.
- (1.6076764007674234, -0.9627596484034137, 0); +z (set c, offset 0). Step 16 runs from 88.441 to 104.997 in cell 477741,
  whose box ends at z = 98.025, and ends `RegionBoundary`. Sum 460 = chord. Wrong length 24.7 cm.

### 4.9 Every warped axial plane (job `20261222-095116-w616-latt-fix3`)

Sets e, f, h, i (definitions unchanged) on each of the 15 planes. Lost rays; on the straightened mesh every entry is 0. No
lost ray is in the flat part.

| z of the plane | non-planar faces from it | e: lost | f: cap edges | f: column edges | f: diagonals | h | i | e: +x from vertices / from cap face centres |
|---|---|---|---|---|---|---|---|---|
| 40.5200 | 7,833 | 96,017 of 338,262 (28.4%) | 22,087 (99.8%) | 2,171 (26.9%) | 8,902 (17.6%) | 67 (0.0785%) | 3,469 (2.68%) | 90.1% / 99.8% |
| 50.1042 | 7,833 | 69,797 of 338,262 (20.6%) | 16,469 (74.4%) | 1,965 (24.3%) | 8,299 (16.4%) | 155 (0.182%) | 4,159 (3.22%) | 85.6% / 79.9% |
| 59.6883 | 7,833 | 27,034 of 338,262 (7.99%) | 8,737 (39.5%) | 2,025 (25.1%) | 8,409 (16.6%) | 287 (0.336%) | 4,017 (3.11%) | 31.6% / 31.5% |
| 69.2725 | 7,833 | 36,638 of 338,262 (10.8%) | 4,169 (18.8%) | 1,910 (23.6%) | 8,229 (16.3%) | 146 (0.171%) | 4,016 (3.11%) | 18.5% / 11.9% |
| 78.8567 | 7,833 | 44,373 of 338,262 (13.1%) | 14,802 (66.9%) | 1,811 (22.4%) | 7,957 (15.7%) | 35 (0.041%) | 4,046 (3.13%) | 77.5% / 13.7% |
| 88.4408 | 9,794 | 11,134 of 338,262 (3.29%) | 4,777 (21.6%) | 2,038 (25.2%) | 8,665 (17.1%) | 409 (0.479%) | 2,787 (2.16%) | 17.1% / 10.8% |
| 364.7250 | 8,115 | 47,849 of 564,702 (8.47%) | 13,372 (30.9%) | 1,761 (11.9%) | 8,319 (9.62%) | 231 (0.178%) | 2,268 (0.958%) | 29.9% / 39.4% |
| 374.1412 | 4,356 | 23,895 of 162,288 (14.7%) | 2,302 (21.4%) | 941 (22.9%) | 4,730 (19.7%) | 38 (0.0947%) | 2,070 (3.15%) | 25.7% / 20.6% |
| 374.1707 | 53 | 905 of 289,296 (0.313%) | 25 (0.113%) | 54 (0.703%) | 86 (0.194%) | 18 (0.0269%) | 57 (0.0464%) | 0% / 0% |
| 383.5574 | 4,356 | 42,223 of 162,288 (26%) | 8,566 (79.6%) | 998 (24.3%) | 4,878 (20.3%) | 148 (0.369%) | 2,128 (3.24%) | 86.9% / 90.7% |
| 383.6165 | 53 | 792 of 289,296 (0.274%) | 19 (0.0862%) | 58 (0.755%) | 97 (0.219%) | 15 (0.0225%) | 58 (0.0472%) | 0% / 0% |
| 392.9736 | 4,356 | 28,956 of 162,288 (17.8%) | 5,426 (50.4%) | 1,017 (24.8%) | 4,561 (19%) | 188 (0.468%) | 2,119 (3.22%) | 66.2% / 70.5% |
| 393.0623 | 53 | 623 of 289,296 (0.215%) | 29 (0.132%) | 103 (1.34%) | 84 (0.189%) | 20 (0.0299%) | 66 (0.0537%) | 0% / 0% |
| 402.3898 | 5,429 | 11,014 of 162,288 (6.79%) | 3,415 (31.7%) | 1,143 (27.8%) | 5,036 (21%) | 168 (0.419%) | 1,501 (2.28%) | 42.9% / 10.3% |
| 402.5080 | 60 | 671 of 289,296 (0.232%) | 19 (0.0862%) | 209 (2.72%) | 125 (0.282%) | 5 (0.00749%) | 63 (0.0513%) | 0% / 0% |

Not lost, wrong cell: rays over 1 cm / over 1e-3 of the chord, of the rays not lost. The last column is on the margin and
not judged (section 1); on the 4 planes with few warped faces it is all there is of set i.

| z of the plane | e | f | h | i without 1e-6 | i at 1e-6 |
|---|---|---|---|---|---|
| 40.5200 | 314 / 701 of 242,245 | 420 / 452 of 47,648 | 0 / 155 of 85,295 | 1,331 / 1,751 of 93,899 | 210 / 226 of 31,944 |
| 50.1042 | 293 / 8,002 of 268,465 | 520 / 1,716 of 54,075 | 0 / 153 of 85,207 | 2,187 / 2,981 of 93,129 | 389 / 410 of 32,024 |
| 59.6883 | 299 / 18,806 of 311,228 | 676 / 5,699 of 61,637 | 0 / 132 of 85,075 | 2,312 / 3,120 of 93,253 | 392 / 417 of 32,042 |
| 69.2725 | 279 / 10,866 of 301,624 | 676 / 4,713 of 66,500 | 2 / 138 of 85,216 | 2,374 / 3,163 of 93,287 | 410 / 433 of 32,009 |
| 78.8567 | 270 / 6,615 of 293,889 | 690 / 2,087 of 56,238 | 0 / 287 of 85,327 | 2,324 / 3,113 of 93,261 | 368 / 395 of 32,005 |
| 88.4408 | 359 / 6,547 of 327,128 | 54 / 2,912 of 65,328 | 0 / 141 of 84,953 | 1,054 / 1,462 of 94,515 | 384 / 393 of 32,010 |
| 364.7250 | 377 / 3,077 of 516,853 | 672 / 689 of 121,028 | 0 / 50 of 129,483 | 1,306 / 1,726 of 175,565 | 448 / 462 of 58,999 |
| 374.1412 | 84 / 5,228 of 138,393 | 327 / 2,382 of 30,911 | 0 / 59 of 40,102 | 1,481 / 1,911 of 47,391 | 117 / 125 of 16,267 |
| 374.1707 | 145 / 165 of 288,391 | 10 / 15 of 73,887 | 2 / 6 of 66,780 | 0 / 0 of 92,103 | 490 / 490 of 30,720 |
| 383.5574 | 74 / 1,284 of 120,065 | 258 / 671 of 24,442 | 0 / 68 of 39,992 | 1,484 / 1,913 of 47,347 | 118 / 126 of 16,253 |
| 383.6165 | 163 / 190 of 288,504 | 11 / 16 of 73,878 | 0 / 3 of 66,783 | 0 / 0 of 92,102 | 466 / 466 of 30,720 |
| 392.9736 | 91 / 4,317 of 133,332 | 183 / 1,145 of 27,880 | 0 / 206 of 39,952 | 1,429 / 1,857 of 47,349 | 114 / 120 of 16,260 |
| 393.0623 | 251 / 290 of 288,673 | 19 / 24 of 73,836 | 1 / 5 of 66,778 | 0 / 0 of 92,094 | 489 / 489 of 30,720 |
| 402.3898 | 93 / 4,845 of 151,274 | 52 / 1,720 of 29,290 | 1 / 212 of 39,972 | 771 / 971 of 47,935 | 113 / 113 of 16,292 |
| 402.5080 | 101 / 106 of 288,625 | 49 / 55 of 73,699 | 1 / 2 of 66,793 | 0 / 0 of 92,097 | 331 / 331 of 30,720 |

The class "warped face" on these planes: el 19, hl 9 and il 76 rays, all within 2.4e-6 cm of an edge (edge losses); fl 105
rays, of which 19 are within 2e-6 cm and others, lines along side face diagonals, are farther (up to 8.5e-4 cm or with no
edge within 1e-3 cm): those are face-interior losses.

Both tables, the per-set table of 4.8 and the margin split are printed by
`python3 w615-beavrs-graze/lattice_tables.py <summary.txt>` from the summary of `fix3`.

Totals: el 441,921 lost of 4,400,610; fl 200,795 of 1,081,072; hl 1,930 of 1,069,638; il 32,824 of 1,767,136. Why z = 40.52
and 383.56 are so much worse than 88.44 was not examined.

### 4.10 Lines tangent to a warped face (set j, job `20261222-095116-w616-latt-fix3`)

| mesh | traces | lost | step cap 100,000 | `RecoveryFailed` | class at the point reached | wrong cell, not lost |
|---|---|---|---|---|---|---|
| as it is | 37,964 | 4,651 (12%) | 4,419 | 232 | warped face 4,626, edge 25 | 17 (none over 1e-3 of the chord) |
| straightened | 37,964 | 0 | 0 | 0 | | 0 |

- 4,624 of the 4,626 have no edge within 1e-3 cm; the other two are 5.0e-6 and 5.4e-6 cm from one. So this kind loses inside
  the face.
- Every one is short of its chord when it stops, most by 1 to 10 cm. Warp of the last cell: 1e-9 to 1e-5.
- First lost ray: (1.88976, 0.6441627237022802, 77.16525490886156); (-0.18347415905753395, 0.07144430189979883,
  0.9804248796742059). Chord 17.434522 cm; 100,000 steps, sum 6.612945, stopped at (0.67646, 1.11662, 83.64875), 7e-16 cm
  from a face of warp 1.95e-7.
- First ray not lost with a wrong cell: (1.88976, 1.8703252917232718, 393.8431115710559); (-0.2814614840687311,
  1.3235640163131149e-6, 0.9595725261719803): 1.5e-4 cm at step 29.
- 100,000 steps is the harness's cap. What such a trace does after it was not looked at; a caller needs a cap of its own.
- This is the kind of line the red gate holds, found losing on this mesh. The mechanism was not traced.

### 4.11 Characteristic tracks in the warped planes and at mid heights (sets kp, km; job `20261222-120923-w616-latt-fix4`)

Horizontal tracks; the straightened mesh loses 0.

**kp**, set b's box laydown (spacing 0.05) at the height of each warped plane (lost / rays):

| z of the plane | 4 angles | 8 | 16 | 32 |
|---|---|---|---|---|
| 40.5200 | 3,102 / 3,112 | 6,212 / 6,232 | 12,398 / 12,440 | 24,832 / 24,920 |
| 50.1042 | 3 | 11 | 9 | 28 |
| 59.6883 | 23 | 46 | 73 | 147 |
| 69.2725 | 3 | 11 | 19 | 41 |
| 78.8567 | 5 | 9 | 17 | 20 |
| 88.4408 | 9 | 16 | 36 | 50 |
| 364.7250 | 0 | 0 | 0 | 0 |
| 374.1412 | 9 | 28 | 59 | 99 |
| 374.1707 | 6 | 15 | 18 | 37 |
| 383.5574 | 9 | 19 | 30 | 65 |
| 383.6165 | 4 | 11 | 22 | 34 |
| 392.9736 | 10 | 20 | 20 | 58 |
| 393.0622 | 5 | 10 | 25 | 28 |
| 402.3898 | 4 | 16 | 27 | 27 |
| 402.5080 | 4 | 8 | 31 | 31 |

(Every plane has the same rays per angle count as the first row.) First failing ray of 8 angles at z = 40.52:
(-1.4173200000000001, -1.88976, 40.52) along (0.9986178293325098, 0.05255883312276367, 0), `RecoveryFailed` on the first
step, on a vertex, warp of the cell below 1e-8. No wrong cell.

**km**, at layer mid heights: box laydown 8 angles 120 of 267,976; pin laydown 4 / 8 / 16 angles, three polar angles,
926 of 1,469,952 (each of the nine rows 0.044% to 0.073%). All at edges, 1,010 of 1,046 having walked their whole chord; no
wrong cell. First failing ray: (1.88976, -1.715703157894737, 91.29240416666664) along
(-0.9986178293325098, -0.05255883312276367, 0): the whole chord 3.3117 walked, then `RecoveryFailed` on an edge.

### 4.12 Plot slice rows (set pr, job `20261222-120923-w616-latt-fix4`)

x- and y-parallel rows, z = 40 + 0.1 i up to 402.9, both senses. **This set stops at 402.9 and does not cover 403 to
411.81**, where warped cells still are. Set ap lost rays there, at z = 409.6875 (section 4.4), so the top of the upper band
is not known more closely than "at least 409.7". Set km also stops at 403. Set d has rows in the planes z = 408.836 and
411.806, but its losses there are pooled with those of the other planes (section 4.3, "the other 89 planes"). Lost / rays; the straightened mesh loses 0. Zones: z 40 to
99 (1,180 rays a row), z 99 to 364 (5,302), z 364 to 403 (778).

| row | z 40 to 99 | z 99 to 364 | z 364 to 403 |
|---|---|---|---|
| y-parallel, x = 0 | 664 (56%) | 0 | 514 (66%) |
| y-parallel, x = -P | 225 (19%) | 0 | 152 (20%) |
| y-parallel, x = +P | 222 (19%) | 0 | 86 (11%) |
| y-parallel, x = +P/2 | 197 (17%) | 0 | 123 (16%) |
| y-parallel, x = -P/2 | 7 (0.6%) | 0 | 3 (0.4%) |
| x-parallel, y = -P/2 | 174 (15%) | 0 | 130 (17%) |
| x-parallel, y = +P/2 | 6 (0.5%) | 0 | 5 (0.6%) |
| x-parallel, y = -P, 0, +P | 0 | 0 | 0 |
| x and y at +-0.61015 (grid wall) | 0 | 0 | 0 |

In all 2,508 of 101,640; 1,904 on an edge, 604 off all faces; 1,872 on the first step. In the x = 0 row 330 of 664 (z 40 to
99) and 278 of 514 (z 364 to 403) are lost on the first step; all others (334 and 236) have walked beyond their chord, by less
than 0.01 cm, when they report `Lost`. Rays not lost: 100 chord sums
over the bound, 69 with a wrong cell (none over 1 cm, 35 over 1e-3 of the chord). First failing ray of the set:
(-1.25984, 1.88976, 40.9) along -y; of the x = 0 row: (0, -1.88976, 40.6) along +y; both on the first step, at an edge.

### 4.13 Tilted lines in the vertical lattice planes (`rev6`, set N3)

Lines lying in x = c or y = c, c = 0, +-P/2, +-P (+-P/2 = +-0.62992), with sin of the polar angle 0.932954, 0.537707,
0.166648, up and down, the line centred every 0.5 cm in z from 40 to 402.5, both senses: 87,120 traces. **3,221 are lost
(3.7%)**; the straightened mesh loses 0. All are `RecoveryFailed`. The zones are by the height of the line's centre, not of the
point where it is lost: z 40 to 99 1,792 of 14,160, z 364 to 403 1,239 of 9,240, between 190 of 63,720.

The two bands together, 2,340 traces per position:

| position | c = -P | -P/2 | 0 | +P/2 | +P |
|---|---|---|---|---|---|
| plane x = c | 442 (19%) | 39 (1.7%) | 1,291 (55%) | 370 (16%) | 435 (19%) |
| plane y = c | 0 | 447 (19%) | 0 | 7 (0.3%) | 0 |

The plane x = 0 by angle and band (lost / traces):

| sin | 0.932954 | 0.537707 | 0.166648 |
|---|---|---|---|
| z 40 to 99 | 262 / 472 | 237 / 472 | 198 / 472 |
| z 364 to 403 | 205 / 308 | 201 / 308 | 188 / 308 |

- First failing ray at x = 0: (0, -1.88976, 40.27080510941577), direction (0, 0.932954, 0.35999560258980956): 84 steps, 1.37
  of a chord of 4.05 cm walked.
- **Wrong cells on rays not lost** (the check of section 1): 234, of them 5 over 1 cm and 127 over 1e-3 of the chord. Largest
  9.67 cm: start (1.25984, 1.88976, 33.31874099423473), direction (0, -0.166648, 0.986016452244079).
- **Overlong steps.** Start (1.25984, -1.88976, 39.77080510941577), direction (0, 0.932954, 0.35999560258980956), chord
  4.05 cm: an ordinary `CellFace` step runs from 2.671 to 29.294 cm, and the ray is then `Lost`.

## 5. Not covered

- The cell of each step is judged only by the box of the cell (section 4.8): a lower bound. A wrong cell whose box holds the
  segment passes. The exact parity check of W6-15 was not used (noise on lines riding faces).
- Rows shifted by 1e-6 cm are not judged by that check.
- Sets e, f, h, i were run on the 15 warped axial planes; **not on the warped levels between planes** (of the 91,201
  non-planar faces the planes hold the lowest vertex of 75,790). Only set j reaches the others. Set c uses two levels; g the
  P/64 positions only.
- Set j: one seed, 20,000 draws, one in-plane direction per draw, line through the vertex mean of the face.
- Independent offsets: vertical lines through warped-level vertices only, four forms of shift, one general direction.
- Lines on or beside the box faces (within 0.01) are in none of the nine sets. The review ran some (job
  `20261222-065617-w616-latt-rev-own4`): vertical lines 1e-3, 1e-6, 1e-9 inside a box face lose 334, 668, 167 of 7,682;
  horizontal ones 46 of 7,682 at each distance; all 0 on the straightened mesh.
- Also only in that job, and not ported: vertical lines through 20,000 random vertices of any level (1,648 of 38,930 lost),
  45-degree lines through pin centres (64 of 6,012), horizontal lines at the grid wall (24 of 4,008), lines through two
  random vertices (32 of 39,988); all 0 on the straightened mesh.
- Reflection and periodic restarts: each line ends at the first boundary.
- One mesh (the prism strategy of the mini 3x3 deck, after `preserve_volume`); not the 17x17 deck, not a tet strategy.
- Characteristic tracks: one spacing (0.05; 0.2 in set d), starts at the laydown's mid points. Which heights a real code
  would take was not considered; a layer plane such as z = 40.52 is met only by a height placed on it.
- Plot slices: vertical slices at seven positions only; this harness has no xy slice (set d's rows are the nearest) and no
  other pixel pitch. Rows of set pr stop at z = 402.9 and set km at 403. Between there and 411.81 the report has, for x- and
  y-parallel rows, set ap's height z = 409.6875 and set d's planes 408.836 and 411.806, which are not broken out by plane.
- The tilted lines in vertical lattice planes (section 4.13) and the random starts inside the warped planes (section 4.1) are
  from the review's job `20261222-124458-w616-latt-rev6` only, not ported into `lattice.rs`. Tilted lines in other planes of
  the mesh (the grid walls) were not run by either.
- Why z = 40.52 behaves unlike the other warped planes for lines lying in it was not examined.
- No timing. No second platform (x86 only).
- The x/y asymmetry of set a and of set g.
- Whether `RecoveryFailed`, the step-cap walks of set j, the long steps and the wrong cells here have the cause of the grazing defect (the line rebuilt from a rounded
  point): not traced in exact arithmetic.

## 6. Harness changes and the case that forced each

- "plane" and "layer" restated (section 1): 6,611 distinct vertex z.
- The straightening joins only column edges running less than 1e-3: joining every edge that changes z moved vertices by
  3.98 cm and inverted 556,768 cells.
- After the first runs, records were added, no line and no count changed: where along its chord a lost ray was, the first
  lost ray of the flat part, first-step losses, the sign of the difference, the first ray walking more than twice its chord.

- After the review: sets e to i (section 1), committed before their first job (`38c2ae66`), with the records of the steps
  past the chord. The report had given the first long walk of a row as if it were the largest (4,097 cm) and had not recorded
  which step carried it.

- After the second review (section 1): the cell check, because rays that are not lost and whose sum is exact give length to
  a cell the ray has left; set j, because no set held lines inside a warped face; e, f, h, i on every warped axial plane,
  because one level's rates were given as the worst and are not; the measured edge distance beside the class "warped face",
  because its rays were 1e-6 cm from an edge.

- After the third review: sets dp, kp, km, pr, ap (section 1, commit `3dc3ada8` before its job), and the counts of zero-step
  rays and chord sums for j and el to il in the table. The report had pooled set d over 104 planes (one plane holds 882 of its
  1,094 offset-0 losses), given the characteristic rate without its heights, and pooled the horizontal rows with rows that
  meet no warped cell.

- After the fourth review (no harness change, no new run; numbers from `rev6`): the z = 40.52 statement now says "traced
  from a box face", with the 47% of starts inside beside it; the upper height band of the plot rows is no longer ended at 403,
  which was where set pr stopped; tilted lines in vertical lattice planes added (section 4.13), a losing kind that was in no
  table.

Nothing was filtered or re-weighted after a run. No tolerance of the tracker moved. No crate file is committed, so
`run.sh crates` and `downstream` have nothing to check; no pin and no expected row moves.
