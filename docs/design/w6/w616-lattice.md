# W6-16 LATT: structured lines on the mini BEAVRS mesh, the tracker unchanged

Ruling F29 item 1e. A measurement: no crate and no contract is changed, no tolerance moves. Only the public fixture
`crates/sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3`. Harness: `w615-beavrs-graze/lattice.rs` (appended to `beavrs_graze.rs`
by `run-lattice.sh` in the cloud checkout only).

## 1. The sets, fixed before any tracing run

Two rules (c, d) were restated after the first survey job (no ray traced): job `20261222-013452-w616-latt-survey` showed 6,611
distinct vertex z levels, 5,995 of them with 10 vertices or fewer, so "layer" and "plane" could not mean "any level".

Everything below is in the commit that precedes the first job. Nothing is filtered after a run.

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

First runs (harness `f246f93a`): jobs `20261222-015300-w616-latt-ab` (sets a, b) and `20261222-015308-w616-latt-cd` (c, d),
command `W616_MODE=run W616_SETS=a,b|c,d bash docs/design/w6/w615-beavrs-graze/run-lattice.sh`. Lost rays: a 686 of
1,445,364; b 445 of 2,989,056; c 4,999 of 2,065,932; d 2,589 of 827,424; 0 in all four on the straightened mesh.
Tables follow from the final run.

## 5. Not covered
