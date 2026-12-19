# W6-9 QUALITY: why the wedges of the mini BEAVRS mesh are poor, and what the mesh holds in volume

Task: ruling F16 and the W6-9 brief, worker `QUALITY`, base `f258746a`. Public deck only (the repo
fixture `crates/sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3`, 371 volumes). No library code is
changed and no criterion is changed. Harness, scripts and raw rows are in
`docs/design/w6/beavrs-quality/` (`probe.rs`, `prism.py`, `reduce.py`, `logs/*.rows`).

## 0. Short answer

1. **The 277,343 are faces, not cells.** The `openfoam` profile counts failing *faces* for
   non-orthogonality: 277,343 of 1,209,294 internal faces (22.9%). The cells that touch one are 159,665
   of 511,624 (31.2%). The "54%" of the W6-8 report divided faces by cells. The 97,171 for the cell
   determinant are cells (19.0%) and are right. Proof: `FvMetric::NonOrthogonality.entity()` is `Face` (`sm-quality/src/fv.rs`), and
   `n_fail` in `sm-diag/src/quality.rs` counts entities of the metric's own column; the failing faces below sum to 277,343 exactly.
2. **One cause explains almost all of it: staggered layers in 17 of the 300 swept volumes.** In these
   volumes the vertical lines (columns) of the piece carry the same number of layers but at
   different heights, so a layer is a slanted slab, not a horizontal one. 111,356 cells (21.8%) are
   slanted. **Every one of the 277,343 failing faces has a slanted cell on at least one side**
   (227,752 inside the 17 pieces, 49,591 on a CAD face between a piece and its neighbour), and **96,306
   of the 97,171 determinant failures (99.1%) are slanted cells**. Of the 557,738 lateral faces whose two cells are
   both horizontal layers, **0** fail; of the 362,428 faces between layers, **0** fail. It is a defect
   of the mesh, from the relaxed "columns of different lengths" pass of W6-8 (the 17 volumes are the
   old group (b)), not a consequence of the sizes (the same at 10, 5 and 2.5 cm axial and at four in-plane
   settings) and not a criterion that misjudges swept layers (section 5; the mechanism sentence in section 3 is read from the z lists and from `profile-beavrs.md` 7.1 item 4, not from a planner record).
3. **Two smaller causes remain behind it:** the in-plane triangles of the thin cladding and guide
   tube rings (14,784 faces would still fail with horizontal layers, 5.3% of today's) and 865 tall
   cells over the 0.0079 cm helium gap (determinant only; a perfect extruded prism of the same triangle
   fails identically, and 5 cm axial removes them).
4. **Volume per material** (item 2, test `beavrs_materials.rs`; section 7): before `mesh.preserve_volume`
   the mesh volumes are off by up to 1.2e-3 of the CAD volume per material, and the derived
   faceting bound is reached to 1.00 on the materials with one kind of cylinder; after it every
   material is within 6e-13 of the CAD volume (rounding). The mesh volume of the swept volumes plus the exact CAD volume of the rest equals the analytic box, Inconel 718 and Fuel 1.6% of `oracle.rs`.
5. **Composite-carrier refusal** of `share_walls` has its test, and the test fails when the refusal
   is removed (section 8).
6. Ranked causes and what each remedy gives: section 6.

## 1. Method

`probe.rs` (copy to `crates/sm-mesher/tests/it/qprobe.rs`, add `mod qprobe;`, run
`cargo test -p sm-mesher --test it qprobe -- --nocapture`; settings by `QP_K`, `QP_TOL`, `QP_HMAX`,
`QP_AXIAL`, `QP_MOVE`, `QP_TAG`) does what the W6-8 test `the_sweepable_mini_beavrs_volumes_mesh_valid_with_their_cad_volumes`
does: plan every volume alone with `sweep` forced (371 volumes, 300 sweepable), `mesh.auto(strategy:
"prism")` on the 300, `mesh.run`, the volume-preserving move on the cylindrical faces, and the sizing
of that test (in-plane thickness field, `mesh.size` on every vertical edge). It then computes, with
`sm_quality::fv_geometry` and `fv_compute` (the same code as the profile), `non_orthogonality` per face
and `cell_determinant` per cell, and attributes each failure with data from the mesh, the topology and
the model.

Each cell is a wedge. Its six corners are paired by `(x, y)` into three vertical lines, giving the
three bottom z, the three top z, the in-plane triangle and the height. A cell is **horizontal** if its
three bottom corners share one z and its three top corners share one z, **slanted** otherwise. A face is
**between layers** if `|Sf_z| > 0.99 |Sf|`, otherwise **lateral** (the swept side).

Pair-search class of a volume, from the topology alone (class counts over the 371 volumes reproduce the
W6-8 groups, 72, 17, 63, 53, which is the check of the classifier):

| class | meaning | volumes | swept today | cells |
|---|---|---|---|---|
| S | strict: one cap each, every bottom vertex has a vertical edge, equal column lengths (the old pair search) | 166 | 166 | 190,353 |
| A | one cap each, a cap vertex without a vertical edge (relaxed) | 72 | 72 | 15,165 |
| B | one cap each, columns of different lengths (relaxed, "rows are the sums") | 17 | 17 | 121,556 |
| C | equal counts above 1 on both caps (relaxed, cap sets) | 63 | 45 | 184,550 |
| D | different counts (many-to-one) | 53 | 0 | 0 |

The classes are a topology reading, not a flag the planner records (it records none). They agree with
the W6-8 report on the counts.

The probe runs were local (25 to 100 s each, opt-level 3), because I needed the in-memory mesh; a background runner of the
other settings overlapped my foreground runs, so these are not one-test-at-a-time runs, and no timing is claimed from them. The crate tests ran in the cloud (section 8).
`logs/base.rows` is from the final `probe.rs`; the other `logs/*.rows` come from earlier builds of it (same face and cell counts; they lack the column dump and the aspect table).

Settings tried (the fixed `k, tol, h_max` of the thickness field; `axial` is the goal on every vertical edge):

| in-plane | result |
|---|---|
| k 0.5, tol 7e-4, h_max 1.3 | refused: `trimesh` gate, minimum angle 11.629 deg below 12 deg (Face#515) |
| k 0.35, tol 5e-4, h_max 0.9 | meshes |
| k 0.30, tol 4.2e-4, h_max 0.78 | meshes |
| **k 0.25, tol 3.5e-4, h_max 0.65 (the scout setting)** | meshes |
| k 0.22, tol 3.1e-4, h_max 0.57 | meshes |
| k 0.20, tol 2.8e-4, h_max 0.52 | refused, same gate (Face#223) |
| k 0.125, tol 1.75e-4, h_max 0.325 | refused: minimum angle 8.165 deg (Face#223) |

Only a window of in-plane sizes (k 0.22 to 0.35) gets through the `trimesh` quality gate; a coarser or finer
field is refused outright. That is a separate finding (open item 2).

## 2. Failures by group (base setting; cells of 511,624)

By material:

| material | cells | with a failing face | determinant fails |
|---|---|---|---|
| Zircaloy 4 | 138,040 | 107,440 (77.8%) | 96,306 |
| Borated Water (moderator) | 295,395 | 32,761 (11.1%) | 0 |
| Helium (gap) | 41,712 | 19,200 (46.0%) | 864 |
| Inconel 718 (grid) | 6,303 | 264 (4.2%) | 0 |
| SS SPN, Water SPN, Air, Air TH | 30,174 | 0 | 1 |
| Fuel 1.6% | not meshed: the six pellets are class D (many-to-one) | | |
| baffle | none in the 3x3 fixture | | |

By ring (material and bounding-box width `dx`; the rod claddings are Zircaloy 0.914 (OD 0.9144), the guide tubes
Zircaloy 1.204, the gaps Helium 0.800):

| material | ring (dx cm) | cells | cells with a failing face | determinant fails |
|---|---|---|---|---|
| Zircaloy 4 | 0.914 (rod cladding) | 90,240 | 80,640 (89%) | 72,000 (80%) |
| Zircaloy 4 | 1.204 (guide tube) | 27,400 | 26,800 (98%) | 24,306 (89%) |
| Zircaloy 4 | 0.968, 1.092, 1.260 | 20,400 | 0 | 0 |
| Helium | 0.800 (gap) | 41,712 | 19,200 (46%) | 864 (2%) |
| Borated Water | 1.260 | 202,851 | 19,249 (9%) | 0 |
| Borated Water | 1.220 | 18,077 | 4,851 (27%) | 0 |
| Borated Water | 1.221 | 34,230 | 4,656 (14%) | 0 |
| Borated Water | 1.123 | 15,886 | 4,005 (25%) | 0 |
| Borated Water | 0.914, 0.968, 1.008, 1.204 | 24,351 | 0 | 0 |
| Inconel 718 | 1.260 (grid) | 5,103 | 264 (5%) | 0 |
| Inconel 718 | 0.129 | 1,200 | 0 | 0 |
| SS SPN, Water SPN, Air, Air TH | | 30,174 | 0 | 1 |

The cladding and guide-tube rings and the water, gap and grid cells that touch them fail; the other
rings do not. The gap, water and grid rows are not failures of those volumes: their cells fail because
they share a face with a slanted neighbour (section 3).

By in-plane aspect (longest edge over shortest altitude of the triangle): 1 to 1.5, 224,662 cells; 1.5 to 2,
166,450; 2 to 3, 55,649; 3 to 5, 64,863; **none above 5**. By smallest in-plane angle: none below 10 deg;
by largest: none above 150 deg. So the in-plane triangles are decent everywhere; there is no sliver
population that could explain the failures. By `h / sqrt(A)` (cell height over the root of the triangle area), horizontal and slanted cells apart (cells, cells with a failing face, determinant fails):

| `h / sqrt(A)` | horizontal | slanted |
|---|---|---|
| 0 to 64 | 8,192 / 580 / 0 | 878 / 814 / 0 |
| 64 to 125 | 21,430 / 1,073 / 0 | 3,102 / 2,218 / 0 |
| 125 to 250 | 73,067 / 3,683 / 0 | 5,622 / 5,510 / 2,566 |
| 250 to 500 | 219,534 / 22,224 / 0 | 101,754 / 101,754 / 93,740 |
| 500 to 870 | 77,511 / 21,809 / 865 | none |
| 870 to 1,500 | 396 / 0 / 0 | none |
| 1,500 to 3,000 | 138 / 0 / 0 | none |

Aspect decides nothing for non-orthogonality (a horizontal cell at 250 to 500 fails only through a slanted neighbour; every slanted
cell at 250 to 500 fails). The 865 horizontal determinant failures (864 Helium, 1 Water SPN) sit at the top of the 500 to 870 bin, at the
analytic threshold of their thin triangle (section 5); the 534 horizontal cells above 870 pass because their triangles are better shaped.

By layer height: the cells are 7.5 to 10 cm tall (392,724),
5 to 7.5 (61,198), 2.5 to 5 (15,686), 1 to 2.5 (18,418), 0 to 1 (698), over 10 (22,900); failure is not
a function of height (33% of the 7.5 to 10 cm cells, 35% of the 5 to 7.5 cm cells).

## 3. Where the bad angle is

| face kind | faces | failing |
|---|---|---|
| between layers (z face) | 362,428 | 0 |
| lateral, both cells horizontal, inside a volume | 523,860 | 0 |
| lateral, both cells horizontal, on a CAD face | 33,878 | 0 |
| lateral, a cell slanted, inside a volume | 237,822 | 227,752 (95.8%) |
| lateral, a cell slanted, on a CAD face | 51,306 | 49,591 (96.7%) |

The bad angle is on the swept side faces next to a slanted cell: the centre of a slanted cell sits up or
down relative to its neighbour's by about a third of the slant, the face is vertical, so `d` is nearly parallel to
the face and the angle goes to 90 deg (the maximum seen is 89.87). Between layers and between horizontal
cells in a layer, nothing fails. `mesh.preserve_volume` is not a cause: the same run without it gives 277,335
failing faces and 97,150 determinant fails (run `nomove`).

By pair-search class (strict or relaxed pass):

| class | cells | cells with a failing face | determinant fails | slanted cells |
|---|---|---|---|---|
| S (strict) | 190,353 | 29,856 | 865 | 0 |
| A (relaxed: cap vertex without a vertical edge) | 15,165 | 264 | 0 | 0 |
| C (relaxed: cap sets) | 184,550 | 19,249 | 0 | 0 |
| B (relaxed: columns of different lengths) | 121,556 | 110,296 | 96,306 | 111,356 |

The S, A and C cells that fail do so only through a face shared with a B volume (their lateral faces
between two horizontal cells never fail). All the slanted cells are in class B. **The strict search
produces no failure of its own; the relaxed passes A and C produce none; the relaxed pass B produces all.**

Why they are slanted (all 17 class B volumes, `Q|columns` rows of `logs/base.rows`): every vertical line of a piece has the
same number of vertices but not the same heights. Volume#896 (guide tube, 35.00 to 423.05 cm): 200
columns, 48 vertices each, in two groups, 111 columns that carry the grid imprint (37.162, 38.841, 40.520, 50.104, ...)
and 89 that do not (43.264, 51.529, 59.793, ...). The piece is divided by the same interval count per
column (the "rows are the sums" fallback), with the 10 cm goal applied edge by edge, so the imprint
heights on some columns shift every layer above them on the other columns. The rod claddings (12 distinct
lists, Volume#311 and five more), the plugs (5 lists) and the water plates (198 lists) are the same.

| class B volume | material | dx | z | cells | cells with a failing face | determinant fails |
|---|---|---|---|---|---|---|
| Volume#311, 963, 1005, 1047, 1089, 1131 | Zircaloy 4 | 0.914 | 36.75..402.51 | 14,080 each | 12,800 each | 12,000 each |
| Volume#297, 962, 1004, 1046, 1088, 1130 | Zircaloy 4 | 0.914 | 402.51..417.16 | 960 each | 640 each | 0 |
| Volume#563, 1166 | Zircaloy 4 | 1.204 | 39.96..423.05 | 9,000 each | 8,800 each | 7,753 each |
| Volume#896 | Zircaloy 4 | 1.204 | 35.00..423.05 | 9,400 | 9,200 | 8,800 |
| Volume#528, 1159 | Borated Water | 1.220 | 37.16..40.52 | 1,958 each | 1,428 each | 0 |

## 4. Repeats: sizes and axial interval

`python3 reduce.py logs/*.rows` (non-orthogonality failing faces; "of which slanted" is the failing faces with a slanted cell on a side):

| setting | cells | failing faces | of which with a slanted cell | cells with a failing face | determinant fails | slanted cells | failing faces if layers were horizontal |
|---|---|---|---|---|---|---|---|
| k 0.22, axial 10 | 494,363 | 278,458 | 278,458 | 159,419 | 98,522 | 110,666 | 14,829 |
| **k 0.25, axial 10 (base)** | 511,624 | 277,343 | 277,343 | 159,665 | 97,171 | 111,356 | 14,784 |
| k 0.30, axial 10 | 572,585 | 299,943 | 299,943 | 175,582 | 105,480 | 123,936 | 16,046 |
| k 0.35, axial 10 | 649,977 | 332,506 | 332,506 | 193,749 | 117,387 | 137,874 | 17,323 |
| k 0.25, axial 5 | 853,546 | 461,107 | 461,107 | 261,718 | 163,972 | 181,196 | 25,922 |
| k 0.25, axial 2.5 | 1,703,992 | 927,971 | 927,971 | 524,474 | 245,687 | 359,876 | 55,129 |
| k 0.25, axial 10, no move | 511,624 | 277,335 | 277,335 | 159,657 | 97,150 | 111,356 | 14,745 |

In every setting 100% of the failing faces have a slanted cell, and the failing share does not fall with a finer
axial interval or another in-plane size: it follows the cell count (the 17 pieces keep 21 to 22% of the cells
slanted). A finer axial interval makes the mesh bigger, not better. The determinant failures grow with
axial refinement (245,687 at 2.5 cm) only because the slanted cells grow; with horizontal layers the only
determinant failures are the 865 of section 5.

## 5. What the check measures, and a perfect extruded layer

`prism.py` reproduces the engine's `cell_determinant` of a prism exactly (check on three cells of the
mesh: engine 1.018273e-2, 9.103477e-4, 1.365496e-2; formula the same to all digits) and the
non-orthogonality of a face between two prisms (pyramid-rule centres of `fv.rs`). Results:

* **Non-orthogonality of horizontal layers does not depend on the height.** A perfect extruded layer has
  `d` along z across a z face and `Sf` along z: 0 deg. Across a lateral face the angle is the in-plane
  angle of the triangle pair, identical at 2.5 cm and at 10 cm (equilateral: 0, 0, 0 deg; the thin gap triangle of the
  mesh against its point-reflected neighbour: 54.7, 3.0, 55.7 deg; a 30:1 sliver: 0, 86.2, 86.2 deg). A long, thin wedge layer is not penalised by the criterion in
  itself, and the mesh's 557,738 horizontal-layer lateral faces confirm it (0 fail).
* **A perfect slanted layer fails, correctly.** The same thin gap triangle with the apex of the neighbour
  lifted by `delta` in a 10 cm layer: 0.01 cm gives 55.6, 33.6, 56.5 deg; 0.05 cm 66.4, 73.2, 67.2; 0.2 cm 82.2, 85.7, 82.5;
  3 cm 89.5, 89.7, 89.5 (vertex-mean centres, not the engine's rule: indicative). The real
  slants are mostly 5% to 100% of the cell height (23,062 cells at 5 to 20%, 33,805 at 20 to 50%, 35,383 at 50 to 100%, 15,748 above 100%; `Q|cell layers`). A finite-volume scheme sees a face almost parallel to the
  line joining the two cell centres; this is a bad mesh and the criterion is right.
* **The determinant is an anisotropy measure and a perfect prism fails it above a ratio.** Equilateral prism, `h / sqrt(A)` against
  `cell_determinant`: 100: 2.9e-2; 450: 6.6e-3; 1000: 3.0e-3; 2000: 1.5e-3; 3000: 9.9e-4; 5000: 5.9e-4 (fails below 1e-3
  from about 3,000). The mesh's 865 horizontal cells that fail (864 in the helium gap, 1 Water SPN): the gap triangles (0.011 cm = `sqrt(A)`) sit under 9.4 to 10 cm layers:
  `h / sqrt(A)` = 867, and the formula for that exact triangle gives 9.10e-4 at 9.446 cm, 1.7e-3 at 5 cm, 3.4e-3 at 2.5 cm. So the 865 are a consequence of the
  sizes (a 5 cm axial interval clears them: 0 horizontal cells fail at 5 cm and at 2.5 cm), and they fail a perfect extruded prism too: for these
  cells the criterion is an aspect-ratio limit, not a mesh defect. It does not fail a perfect prism of the in-plane shapes of the other rings.

What would remain with horizontal layers: the in-plane triangle pair of a lateral face, with the cell centres replaced
by the triangle centroids (what a horizontal layer measures). 557,738 lateral faces between two horizontal cells: 0 fail. Faces
near a slanted cell, projected on the plane: 14,784 of 289,156 fail (5.1%): in the rod claddings (15,808 cells), guide tubes (8,115)
and water plates (188), all class B pieces. In these rings the triangulation across the wall has obtuse pairs
(largest angle up to 150 deg); the same field gives 0 failures in the gap and water rings. The cause of this in-plane part is
not established (open item 1).

## 6. Ranked causes

| # | Cause | Share today | Kind | Remedy and what it would give |
|---|---|---|---|---|
| 1 | Staggered layers (same count, different heights) in the 17 class B volumes, from the relaxed "columns of different lengths" pass with the interval goal applied edge by edge | 277,343 of 277,343 failing faces (100%); 96,306 of 97,171 determinant failures (99.1%); 111,356 slanted cells (21.8% of cells) | defect of the mesh; independent of the in-plane size and of the axial interval | One set of layer heights per piece: the union of the imprint heights of all its columns, the same on every column (or cut the piece at the imprint heights). With horizontal layers of each cell's own mean height, today's triangles would give failing faces 277,343 to 14,784 (-94.7%), cells with a failing face 159,665 to 24,111 (-85%), determinant failures 97,171 to 865 (-99.1%). This is a computation on today's mesh, not a remesh; the extra layers (3 for Volume#896) add a few percent of cells, not measured |
| 2 | In-plane triangles of the cladding and guide-tube rings (obtuse pairs across the thin wall) | 14,784 faces (5.3% of today's), 24,111 cells (4.7%), left after remedy 1; grows with the layer count | defect of the in-plane mesh (or of the sizes at one cell across a 0.057 cm wall); cause not established | A ring-aware in-plane mesh (O-grid sectors across the wall, or two cells across). Would remove up to the 14,784 faces. Not tested |
| 3 | Tall cells over the helium gap (0.0079 cm gap, 10 cm layers) | 865 determinant failures (0.9%), 0 non-orthogonality | consequence of the sizes; a perfect prism fails the same | Axial interval of 5 cm or finer on the gap pieces: 865 to 0 (measured at 5 and 2.5 cm); cost, 1.67x cells if applied to every piece (853,546 against 511,624) |
| - | Criterion unsuited to swept layers | none for non-orthogonality (horizontal layers pass at every height); the determinant limit is an aspect-ratio limit near `h / sqrt(A)` = 3,000 for an equilateral triangle (870 for the thin gap triangle) | not a cause | none |
| - | Between-layer faces, `mesh.preserve_volume`, strict search, relaxed passes A and C, in-plane slivers | 0 of their own failures | excluded | none |

The settings of the report (k 0.22 to 0.35, axial 10, 5, 2.5) change the totals in proportion to the cell
count and leave the ranking alone.

## 7. Item 2: volume per material against the analytic values

`crates/sm-mesher/tests/it/beavrs_materials.rs`, one test. **Time, cloud, alone:** job `20261216-170404-w69-quality-time` (c3-standard-8, spot, 3 interleaved rounds of
8 and 1 rayon threads, the test run alone): 45.69, 45.65, 45.61 s at 8 threads and 48.37, 48.34, 48.35 s at 1 thread, under the 60 s asked. In the full-binary runs of the `crates` job it shares the
machine with the two other BEAVRS tests of `beavrs_sweep.rs` and the log says "has been running for over 60 seconds" for all three, so it is under 60 s alone and not under contention (same as its sibling tests; the combine should know). Local runs on
this laptop varied from 27 s to 80 s with the load of other projects (load average over 200 at the second); they are not evidence. The test prints its phase times (probe, mesh, chords, move).
It is written on "the volumes the sweep accepts today" (found by planning each volume alone), and the rest of the deck is held
to its exact CAD volume, so it keeps holding when more volumes sweep (the pellets, when they do, are covered by the closed form
of a cylinder). It checks:

1. The CAD volumes of all 371 volumes sum, per material, to the closed forms of `sm-csgbrep/tests/it/oracle.rs`: the Fuel 1.6% total, the
   Inconel 718 total and the box (3 x 1.25984)^2 x 460; and the join: mesh volume of the swept volumes plus the CAD volume of the volumes that do not
   sweep equals each of these analytic numbers, within the faceting bound before the move and to 1e-9 after (1e-6 for fuel, as in `oracle.rs`).
2. Per material, over the swept volumes `S`: `|M_before - C(S)| <= B` with the **derived** faceting bound, and `|M_after - C(S)| <= 1e-9 C(S)`.
   Derivation: mesh vertices lie on the circle and a lateral quad over a chord is a vertical plane (its two vertical edges share `(x, y)`, also for slanted layers), so
   the quad cuts a segment `r^2 (t - sin t) / 2` off the cylinder, `t = 2 asin(c / 2r)`; `(t - sin t) / t` grows with `t`, so with `t_max` the largest chord angle
   on a face, `eps = 1 - sin(t_max) / t_max`, an arc of angle `phi` and height `h` loses at most `(r / 2) eps (r phi h)`: `B = sum over the cylindrical faces of the swept volumes of (r / 2) eps A`
   (`A` the CAD face area, `t_max` and the chords read from the mesh before the move). No fitting; the largest chord angle is 0.2094 rad (12 degrees, 30 chords on a full circle, on the coarsest face).
3. The closed form of single volumes: a volume with two horizontal planes and full coaxial cylinders, or a box of four vertical planes with cylinders cut out (262 volumes, 211 swept), has
   the volume of its cross section times its height: the CAD volume and, if swept, the mesh after the move agree to 1e-9.
4. Not vacuous: some material uses more than 5% of the bound, and the mesh before the move differs from CAD.

Result (base run, 300 swept volumes, relative to the CAD volume of the swept volumes of the material):

| material | swept | before the move | after the move | bound | before / bound |
|---|---|---|---|---|---|
| Air | 1 | -1.081e-3 | -2.2e-15 | 1.081e-3 | 1.00 |
| Air TH | 2 | -1.081e-3 | -3.0e-15 | 1.081e-3 | 1.00 |
| Borated Water | 163 | +5.855e-4 | -2.6e-15 | 1.078e-3 | 0.54 |
| Helium | 6 | +2.887e-4 | +5.8e-15 | 5.305e-2 | 0.01 |
| Inconel 718 | 24 | -1.188e-3 | -5.8e-13 | 1.188e-3 | 1.00 |
| SS SPN | 12 | -1.028e-3 | -1.1e-15 | 1.028e-3 | 1.00 |
| Water SPN | 18 | +8.979e-4 | -8.8e-15 | 8.979e-4 | 1.00 |
| Zircaloy 4 | 74 | -2.244e-4 | +1.3e-14 | 8.108e-3 | 0.03 |

Where a material is bounded by one kind of cylinder (all of its volumes lose or all gain) the bound is reached to three digits; where inner and outer
surfaces cancel (the gap, the cladding) the net is far below the sum bound. Fuel 1.6% is absent from the swept set today (class D).

## 8. Item 3, checks, pins

* `crates/sm-csgbrep/src/walls.rs`: `a_composite_wall_edge_is_refused` (draft of W6-8, with a `CompositeHost` that reports a composite
  carrier for one wall edge) asserts that `share_walls` returns `CsgbrepError::Invalid` mentioning "composite carrier". Checked by mutation: with the
  refusal arm replaced by a split at parameter 0.5, the test fails (`unwrap_err() on an Ok value: 3`). `smallvec = "1"` is a dev-dependency of `sm-csgbrep` (ruling F16 item 6); `Cargo.lock` gains the
  `smallvec` line in `sm-csgbrep`'s dependency list (the combine takes it).
* Pins: none moved; no test deleted, weakened or ignored.
* Cloud checks, `tools/cloud/run.sh crates sm-csgbrep sm-mesher`, all rc 0 (job `20261216-163143-w69-quality-crates4`, c3d-standard-8, 1862 s, at commit `947402933b85`):
  fmt 4 s, build 18 s, test 363 s, test-1thread 256 s, clippy 14 s, clippy-libm 10 s. Earlier attempts: `20261216-155732-w69-quality-crates` and
  `20261216-160438-w69-quality-crates2` cancelled by me (the first held a commit that did not compile: a removed `use`, fixed; the second was superseded by the join test);
  `20261216-161325-w69-quality-crates3` failed in the job's own setup (`uv: command not found` in stage setup3, exit 127; infrastructure, not the code). The retry passed.
* `downstream` was not run: the change adds test code only (two test files and a dev-dependency); no library code of sm-mesher, sm-cli or any crate they use changed.
* `onethread.txt`: nothing to add (the new tests assert no pinned hash and compare no thread counts).

## 9. Open items

1. Why the in-plane triangulation of the cladding and guide-tube rings has obtuse pairs (14,784 faces) while the gap and water rings have none: not established. `trimesh` roots of the copy
   classes (the W6-8 change "forced only on the root") and one cell across a 0.057 cm wall are the candidates; not tested.
2. The `trimesh` gate (minimum angle 12 deg) refuses the in-plane fields outside k 0.22 to 0.35 on this deck: a coarse field fails at 11.6 deg, a fine one at 8.2 deg. A physicist who changes the size meets a refusal, not a worse mesh.
3. The remedy figures of section 6 are computed on today's mesh with horizontal layers of each cell's own mean height; no remesh was made (no library code).
4. The comment of `beavrs_sweep.rs` ("suspected cause is the thin rings ... not measured") is now answered: the cause is the staggered layers; the owner of that file updates the text.
5. The class labels S, A, B, C are a topology reading, not a planner flag.

## 10. W6-10 LAYERS: one set of layer heights per swept piece (design; implementation blocked, see 10.6)

> **Corrections (W6-11 LDESIGN, section 12).** 10.1 (prefix rows with `Ge` steps) and 10.6 item 1 (`EdgeMark { fraction, below }`)
> do not stand: the node index of a mark on an edge is a difference of two prefix sums, which `below: Vec<EntityId>` cannot
> hold, and the rows couple pieces that one run may not hold together. Section 12 replaces them by slab counts decided with
> the closure (no new rows). 10.3 (merge below `max(tol, 5%` of the goal`)`) is refuted: the smallest gap between two imprint
> heights of the deck is 0.4141 cm, below the 0.5 cm of that rule, so it would have been merged and slanted by 0.41 cm; 12.4 gives the rule
> from the cell metrics. 10.2 (nodes must sit at the height in the edge's own mesh, the closure over shared edges) and 10.4 stand.

Task `LAYERS`, base `e2f8d45d`. The design below is written first as asked. The implementation is **not
done**: it needs a change to the frozen API crates and to `sm-scheme-curve`, which this task may not edit (10.6 is
the exact need). No library code is changed by this task; the only code edit is the comment of
`beavrs_sweep.rs` (open item 4 of section 9: the cause is now measured).

### 10.1 What is wanted, and where it can be expressed

Take a piece with columns `i = 1..m`. Column `i` is a path of vertical edges with vertices at the heights
`A_i` (measured along the sweep direction from the source cap, so `0` and `L` are in every `A_i`). Let
`U = union of A_i`, ascending: `h_0 = 0 < h_1 < ... < h_K = L`. The wanted mesh has layers
`[h_k, h_{k+1}]` subdivided into `n_k >= 1` equal cells, the same `n_k` on every column. Then every cell of the piece is
horizontal; the layer count is `sum n_k`.

Two things must be decided: how many intervals every vertical edge gets (the interval problem, which sees edges and
integer counts only), and where the nodes of an edge sit (generation). The interval problem cannot name a layer
`[h_k, h_{k+1}]` that no edge of a column spans, so the split is:

* **Rows (interval phase).** Define the cumulative index `C(h)`: the number of intervals from the source cap to height
  `h`. Column `i` knows `C` at its own vertices: it is the sum of the counts of its edges below `h`. The row set is
  *for every `h in U`, the columns that have a vertex at `h` agree on the sum of their edges below `h`*
  (one representative per height, `equal(prefix_i(h), prefix_rep(h))`), and *`C` strictly increases over `U`*:
  for consecutive `h_k < h_{k+1}`, `prefix_j(h_{k+1}) - prefix_i(h_k) >= 1` for a column `i` with a vertex at
  `h_k` and `j` with one at `h_{k+1}` (`Rel::Ge`). Both are `IntervalSink::equal` and `linear` over edge counts; no new
  unknown is needed. Today's row ties only the total (`column_equalities`: the first column against each other one);
  the new rows contain it (`h = L`). The row count is `m` times `|U|`, each a prefix of at most `|A_i|` edges: for
  Volume#896 (200 columns, 48 heights) about 10^4 rows of 24 terms on average; the step count of the solve must
  be measured against the 3,901,223 steps of today (limit: 10 times).
* **Heights (generation).** `C` is now defined at every height of `U` (each height is a vertex of some column), so every
  edge count follows from `C`: the edge from `h_a` to `h_b` has `C(h_b) - C(h_a)` intervals, and the layer counts are
  `n_k = C(h_{k+1}) - C(h_k)`. At generation the nodes of a column are the nodes of its edges, so the column
  has the same `C` at every vertex height it owns. The nodes *between* its vertices are the issue (10.2).

### 10.2 An edge with no vertex at an imprint height of another column

The edge `f` of column `B` runs from `h_a` to `h_b` and `U` has heights `g_1 < ... < g_r` strictly inside (column
`A` has vertices there). Its node number `C(g_j) - C(h_a)` must sit at height `g_j`: nodes
`C(g_j) - C(h_a) + (0..n_j)` are spread equally inside each slab. Today the nodes of `f` come from the edge
mesher (`equal`, `bias`, ...: the driver's curve schemes) and a swept volume only reads them (`GenCtx::point`); the
sweep may not move them: a node is keyed by its edge, **the edge belongs to its other neighbours too** (the linking
faces next to `f`, the neighbouring pieces), and they all read the position the edge mesher put there. So the
nodes must be put at the heights *in the edge's own mesh*, before any face or volume uses them. Then every
neighbour sees the same nodes and conformity is automatic (a face next to `f` meshes its boundary from the
same nodes; the quad strips of the linking faces end at them).

The marks of an edge are `(fraction of the edge, set of edges)`: "the node whose index from the start of `f` is the sum of the
interval counts of these edges (a path of another column from `h_a` to `g_j`) sits at this fraction". They are
computed at planning time from vertex positions (geometry only), and the count of the node is read from the
solved plan at generation. Piecewise equal spacing between the marks is the edge distribution (an edge is straight
in the sweep direction in the BEAVRS decks; for a curved edge the fraction is in arc length).

**The edge is shared by several swept pieces** (the cladding seam is an edge of the cladding and of the gap or
water piece next to it). Each piece asks for its own `U` on that edge, and a piece that sees extra nodes on one
column must give every other column the same layer (else the layers are slanted again, or there is a hanging node).
So the marks are a closure: `U_P` is replaced by `U_P` plus the marks that neighbours put on the edges of `P`,
repeated until nothing changes. The closure is over the swept pieces connected by vertical edges (in BEAVRS the
pieces of one pin cell and the water around it); it is finite, bounded by the number of distinct imprint heights
of the model, but it can raise the layer count of pieces that had few. It must be computed once for the whole
plan, not per piece, because a piece plans without seeing the others: this is the point that needs the planner.

### 10.3 Two heights very close

If `g' - g < s` (`s = max(tolerance, 0.05 * the axial goal)`; to be tuned on the fixture), the two heights are
**one** layer boundary: columns with a vertex at either are tied to the same `C`, and a column with a vertex at
neither gets one mark (the mean). The columns that own the vertices stay at their true heights, so those layers are
slanted by `g' - g < s`, a small fraction of the cell height; section 5 shows that a lift of 0.01 cm already gives 55 deg on the thin gap triangle, so `s` must be tuned on the fixture (not measured here).
Heights closer than the tolerance of the model are one vertex already.

### 10.4 Why the result is conformal with every neighbour

* Nodes of an edge are decided once, in the edge's own mesh (10.2); every face and volume reads them.
* A linking face is a quad strip between two columns. With the same `C` on both columns at every height, the strip
  is a stack of quads with equal heights on both sides, so it is a regular block (`BLOCK_STRUCTURED`) as today.
* A face shared with a neighbouring piece (the cladding wall seen from the water) is meshed by that face's own
  scheme from the same boundary nodes; the sweep's cell faces on it are the quads of the strip. The neighbour sees
  more nodes along its edge (its closure of 10.2), never fewer: the layer boundaries of the two pieces coincide on the wall
  because both are the union of the same marks.
* The caps are unchanged: only interior layers move.

### 10.5 Test plan (to write with the implementation)

(a) A box whose four vertical edges carry different imprint heights (an analytic case: edge 1 split at `z = 3`,
edge 2 at `z = 7`, edges 3 and 4 not split; goal 2.5): every cell of the piece has its four lower nodes at one `z`
and its four upper nodes at one `z`, the layer boundaries are exactly `{0, 3, 7, 10}` plus the equal subdivisions,
and the node counts follow from `C`. (b) The mini fixture: 0 slanted cells in the 17 class B volumes;
failing faces `277,343` to about `15,000` or fewer, determinant `97,171` to about `900`, valid, conformal, volumes
as before (the figures of sections 0 and 6, restated on the new base before and after). (c) The 17x17 pins do not
move (its columns are aligned, `U` is each column's own set).

### 10.6 What blocks the implementation: the exact need

No existing record can say "this edge has a node at this height". The curve schemes of `sm-scheme-curve` return
fractions from the interval count and their own parameters; `GenCtx::curve_patch` takes them; a volume scheme can
`claim` a sub-entity but a vertical edge must be meshed *before* the linking faces that use it, and the volume is
generated after them (a cycle); `Requirements::impose` names a scheme without parameters. The need is therefore
one new record and its two readers, all outside this task's ownership:

1. `sm-scheme-api` (frozen, orchestrator): `Requirements::edge_marks(edge, Vec<EdgeMark>)` with
   `EdgeMark { fraction: f64, below: Vec<EntityId> }` (node index = sum of the solved counts of `below`, same
   shape as `EdgeChain`, serialised with `#[serde(default)]`), stored in `MeshingProblem`; several records on one
   edge merge by union (marks are physical positions: two records at the same fraction must give the same
   index, else the plan is refused with both origins). `GenCtx::edge_marks(edge)` returns them resolved to
   `(node index, fraction)`.
2. `sm-scheme-api` planner: the closure of 10.2. A first version can be the sweep's own fixed point over the pieces it
   sees (a `Requirements` pass sees one piece), so the planner must provide a second pass or the marks must be gathered
   by a model-level pre-pass (`sm-mesher`, which knows all pieces).
3. `sm-scheme-curve`: `generate` of `equal` (the one the vertical edges of the BEAVRS decks get) honours the marks
   (piecewise equal spacing between consecutive marks); `bias`, `dualbias`, `stretch`, `curvature` refuse an edge with
   marks, naming the pieces that asked.
4. Then this crate (`sm-scheme-sweep`, `scheme.rs` rows of 10.1 and `emit.rs`, which needs no change in how it reads
   the nodes: the columns are already the nodes of the edges) and `columns_sets.rs`/a new test.

Not done here: the full-deck probe, the extra-cell and time measurements, the restated before figures (they need the
implementation to compare with, and the pre-existing figures of sections 0 and 6 are from base `f258746a`; the base `e2f8d45d`
sweeps more volumes and its figures must be restated by `probe.rs` in the cloud when the implementation exists).

## 11. W6-10 combine: the figures restated on the combined tree (LAYERS not implemented)

`probe.rs` (base setting) on the W6-10 combined tree, cloud job `20261217-173828-w610-combine-seams`
(c3d-standard-8), with every face-set step in (set copies, chains, the gradual shift, carried slits) and without
LAYERS. All 371 volumes are swept now (W6-9: 300).

| tree | volumes swept | cells | failing faces | of which with a slanted cell | cells with a failing face | determinant fails | slanted cells | failing faces if layers were horizontal |
|---|---|---|---|---|---|---|---|---|
| W6-9 base `f258746a` (section 0) | 300 | 511,624 | 277,343 | 277,343 | 159,665 (31.2%) | 97,171 (19.0%) | 111,356 | 14,784 |
| W6-10 combined | 371 | 1,008,957 | 308,329 | 308,329 | 188,942 (18.7%) | 103,422 (10.3%) | 228,880 | 19,523 |

The "slanted" of this table is the probe's (corners paired by `(x, y)`). A plain count of the wedges whose
three bottom or three top corners do not share one z (spread above 1e-9 cm) gives 153,566 cells in 35 volumes; the
difference is likely the near volumes, whose columns lean by the gradual shift (3.4e-4 cm) so that the pairing by
`(x, y)` counts more; not measured. Slanted volumes by the z-spread count: 35 (17 at W6-9). The share of
failing cells fell because most added cells are in horizontal layers (cells +497,333, slanted +117,524 by the
probe's count); the failing faces still all
touch a slanted cell, so section 10 (one set of layer heights per piece) remains the remedy and is not built yet.

## 12. W6-11 LDESIGN: what section 10 left open (decisions, counts, the three steps)

Base `5a73897d` (main `835b4081` plus the W6-11 tasks to that point). Only public decks: the BEAVRS assembly of the corpus (12,043
volumes) and the fixture `ref_beavrs_mini3x3` (371). Nothing was built in a library crate. The counts below come from
`docs/design/w6/layers/closure.rs` (a scratch test: it meshes the deck once with the W6-10 settings, reads the plan of that mesh and
counts, from the columns and the heights alone; run by `closure.sh` in the cloud). Jobs: mini `20261218-192836-w611-ldesign-mini5`
(fixed-count solve), `20261218-193722-w611-ldesign-mini6` (perfect-prism determinant), `20261218-201135-w611-ldesign-mini9` (the closure input as data); full deck `20261218-192843-w611-ldesign-full4`
(closure, fixed-count solve, steps), `20261218-195501-w611-ldesign-full5` (perfect-prism determinant); c3d-standard-8 and c3d-highmem-8.

### 12.0 Short answer

* **The closure is cheap in cells: it adds none.** Of the 371 mini pieces, 35 ask for leveling (their columns have different vertex
  heights: exactly the 35 slanted volumes of section 11), the closure reaches 69 (60 that did not ask), and for **every piece the
  number of layers of the closed heights equals the number of layers the solver gives today** (371 of 371 on the mini, 12,043 of 12,043 on the full deck; count rule of 12.2: nearest integer, an exact half such as a 15 cm slab at goal 10 goes **down**, which is what the solver does today; the other tie direction would add 20 pieces and 17,701 cells on the mini, 12.2). The layers are already paid for: today the
  solver spreads the counts over the shared edges, only the nodes sit at the wrong heights. So level layers move nodes; they add no cell
  (the upper bound from the topology alone is one layer per gained height: 148,396 cells on the mini, 14.7%).
* **Spread:** the heights travel at most 4 pieces from an asking piece (mini and full), 7 rounds on the mini and 9 on the full deck. On the full deck
  1,369 of 12,043 pieces ask, 2,073 are reached (1,784 did not ask), 3,950 of 25,469 vertical edges get 11,577 marks.
* **The switch is a model setting, not a scheme parameter** (12.1). **Marks are not stored as fractions and node indices, but as slabs with
  counts, and the vertical edge counts become hard rows** (12.3): no new interval row, no new unknown, and the solver steps do not change
  (mini 38,117,916 against 38,117,916; full 10,393,466 per search against 10,393,466).
* **No merge of close heights, and a relative weight check.** The smallest gap on the deck is 0.4141 cm. The metric a thin layer hits first is the interpolation weight, `t / (t + H)`, not the determinant: the smallest weight is **0.0559 today and 0.0554 after leveling on both decks (limit 0.05, a margin of 1.108, not 508)**, 0 failing faces either way. The plan checks every pair of stacked layers against the floor and a limiter refines the thicker
  slab of a failing pair; on BEAVRS it adds 0 cells; at floors 0.10, 0.15, 0.20 it would add 10.5%, 26.3%, 45.6% on the mini (12.4).
* **mesh.run reads nothing farther** when the closure is over the targets of the run (12.6): the premise of F20 item 5 does not hold for this design, and the design says why.
* **The mesh will still fail the determinant on 9,372 mini cells and 409,800 full-deck cells** (perfect prisms over the thin triangles under 10 cm layers, section 5; today 103,422 and 3,532,368): leveling removes the slanted cells, not these (12.7).

### 12.1 (a) The switch

**What:** one model-level setting in the intent defaults, `MeshIntent.defaults.layers: LayerMode { Off (default), Level }`, set by a new op
`mesh.default_layers(mode: "level" | "off", weight_floor: number = the openfoam InterpolationWeight fail limit)` (next to `mesh.default_size` and `mesh.budget`, in `sm-mesher/src/intent_ops.rs`). The floor of 12.4 is read from `sm-quality`'s `openfoam` rules **by the op** (`sm-mesher` depends on `sm-quality`, `sm-scheme-api` does not) and stored in the intent as a number
(`Defaults.layers_weight_floor`, skipped when equal to the default 0.05), so a replay does not depend on the profile. It is
`#[serde(default, skip_serializing_if = "LayerMode::is_off")]`, so an intent that never set it serialises, hashes and replays as today.

**How it reaches the plan:** the planner reads `self.intent.defaults.layers`. Only in `Level` mode does it call the new defaulted
`Scheme::level_columns` of the schemes of the volumes (12.3) and run the closure pass; in `Off` mode neither call happens. The bytes of an
off plan are therefore unchanged by construction, not by a comparison: the code path is not entered. `Plan.levels` and the new `Origin` are
`skip_serializing_if` empty. `mesh.auto`'s own probe plan sets `probe.defaults.layers = Off` (it plans with the sizing off and reads only
roles). Test: the 17x17 pins `5f5845765a12fe83 c756d7e30cfdff37`, the freeze goldens and `tools/platform/expected.txt` do not move with the
setting at `Off`; with `Level` on a plan whose schemes return no columns, the plan bytes do not move either.

**The risk the user named** (layers added in pieces far from the cause) is shown before the choice: a query `mesh.level_report(targets)` runs the
closure without applying it (the function of 12.2 is pure) and returns the counts of this section for the deck: pieces that ask, pieces
reached and not asking, edges marked, the distance histogram from the asking pieces, the layers each piece gains at most and the
cells that bound it. So the choice is made on the numbers of the deck, as F19 item 2 asks.

**Rejected:**
* *A sweep parameter on each volume* (`level_layers: true`): marks cross pieces, so a flag on one piece changes the pieces
  that did not set it (60 of 69 reached pieces on the mini did not ask); the flag would have to be set on all 12,043 volumes by `mesh.auto` to mean anything,
  and a piece that is reached but unflagged is either leveled against its own params or left with hanging slants.
* *The environment, like `SM_MESHER_INSTANCES`:* not recorded, so a replay or a hash does not say which mesh it made.
* *An argument of `mesh.run`:* `mesh.plan` and the scratch run of `mesh.auto` would not see it; the intent default is read by all three.

### 12.2 (b) The closure

**Where:** a planner pass in `sm-scheme-api` (`planner.rs`, after `sizing_constraints()` and before the loop that calls
`interval_constraints`), over the pieces of the region (the targets of the run; 12.6 says why not the whole model). A pre-pass in
`sm-mesher` was rejected: the columns of a piece are what the sweep's analysis finds, and `sm-mesher` does not depend on `sm-scheme-sweep`; the planner
already holds each target's `data`. The schemes give their columns through the new defaulted trait method
`Scheme::level_columns(cx, target, params) -> Result<Option<LevelColumns>>` (`LevelColumns`: the type of 12.3a, with its height and direction conventions);
the sweep returns them, every other scheme `None`.

**What it computes:** heights are clustered at the model's linear tolerance (the same height in two columns is one height; 27 distinct heights on both decks).
`U0(P)` is the set of heights of the vertices of the columns of piece `P`. For a vertical edge `e` with heights `lo < hi`, `M(e)` is the union over the pieces that own `e` of their
heights in the open interval `(lo, hi)` (`lo`, `hi` the lower and the upper height of the edge: the closure does not look at the edge's direction; it enters only when the cuts are written, 12.3a). The closure is `U(P) = U0(P) union M(e)` for all edges `e` of `P`, repeated to the fixed point.

**Order and termination:** pieces ascending by id, edges ascending, each round reads the sets of the previous round and applies all additions at its end. The map is monotone on
finite sets, so the result is the *least fixed point*: the same for any order, any thread count, any starting piece; the order only decides the number of rounds. It terminates
because each round adds at least one (piece, height) pair and there are at most `pieces x distinct heights` of them (325,161 on the full deck; 9 rounds in fact).
A piece that asks is one whose columns have different height sets: `U0(P)` differs from the set of some column.

**Counts** (`closure.rs`, `LDESIGN|` rows of `summary.txt`):

| | mini fixture | full deck |
|---|---|---|
| swept pieces | 371 | 12,043 |
| distinct vertex heights | 27 | 27 |
| vertical edges in the columns / owned by two pieces or more | 911 / 827 | 25,469 / 25,385 |
| pieces that ask (columns of different heights) | 35 | 1,369 |
| rounds to the fixed point | 7 | 9 |
| new (piece, height) pairs per round | 141, 117, 34, 13, 11, 7, 2 | 4,171, 3,983, 359, 293, 269, 265, 93, 21, 1 |
| pieces reached (gain a height) / of which did not ask | 69 / 60 | 2,073 / 1,784 |
| most heights one piece gains | 20 | 20 |
| edges that get a mark / marks (edge, height) | 154 / 413 | 3,950 / 11,577 |
| marks no owner of the edge holds in its own columns (edges) | 214 (92) | 6,138 (2,618) |
| marks from the columns of one owner alone (edges) | 199 (71) | 5,439 (1,621) |
| pieces by distance from an asking piece along edges a height crossed: 0, 1, 2, 3, 4, not reached | 35, 33, 22, 3, 2, 276 | 1,369, 917, 818, 25, 24, 8,890 |
| components of pieces sharing a vertical edge (largest) | 5 (293) | 5 (9,725) |
| components joined by an edge a height crossed: more than one piece (largest) | 7 (77) | 289 (1,401) |
| marked edges whose plan row is not `equal` | 0 of 154 | 0 of 3,950 |
| marked edges next to a volume that is not a swept piece | 0 | 0 |
| non-vertical steps in any column | 0 | 0 |
| columns walked downward / edges whose start vertex is the upper one / column steps against the edge's own direction | 369 of 1,670 / 288 of 911 / 723 | 11,871 of 53,640 / 9,248 of 25,469 / 22,871 |
| edges two columns give different own heights (`DIRCONFLICT`) | 0 | 0 |

How far it spreads: a height crosses at most four pieces from the one that asked; 8,890 of the full deck's 12,043 pieces (276 of the mini's 371) are on no path of crossed edges and keep everything they have. The pieces that are reached and did not ask are the neighbours of the asking
rods (the water and the cladding or guide tube next to a pellet column that has imprints), which is where the user's worry was.

**Bound on added layers per piece, from the topology alone:** a piece that gains `g` heights has at most `g` more slabs; splitting a slab of length `a + b`
into `a` and `b` changes the count `max(1, round(len / goal))` (exact halves down, below) by at most 1. So `layers added <= g`, and `cells added <= sum over pieces of g x cells of a layer`:
148,396 cells on the mini (14.7% of 1,008,957), 4,218,927 (13.8% of 30,639,096) on the full deck. This is the bound the report query prints.
**The count rule, as measured:** `n = max(1, floor(x + 0.5 - 1e-9))` with `x = len / goal`, i.e. the nearest integer with an **exact half going down** (tolerance 1e-9 on `x`), written on the clustered representative heights (vertices within 1e-6 are one height). BEAVRS has the tie: the 20 to 35 cm slab is 15 cm at goal 10, `x = 1.5`, `n = 1` (27 of the mini's 911 vertical edges are 15 cm long); this is the count today's solver gives such an edge, and `closure.rs` mode 0 computes it (an earlier draft of this text and the labels in `closure.rs` had the two directions swapped; fixed). The rule with halves up (`closure.rs` mode 1, `LD_RULE=up`) is **not** the solver's: recomputed from `levels-mini.json` and `pieces-mini.csv` with `layers/recount.py`, it gives 1,957 layers instead of 1,937, 20 pieces with more layers than the solver gives today and **17,701 cells added** on the mini (the full deck was not recounted with it). The choice is the solver's, so the closure adds nothing; MARKS test 1 pins the tie (12.7).
**What happens in fact:** the layers of the closed heights (rule: nearest integer with exact halves down, at least 1, per slab, goal 10 cm) equal the solver's solved total for
371 of 371 mini pieces (and 12,043 of 12,043 on the full deck); they differ from the rule applied to a piece's own heights in 66 pieces, the pieces where the solver, today, has
already put more layers on a shared edge for a neighbour. Cells added: 0 predicted, to be confirmed by the end test of LAYERS (12.8).
The rule itself reproduces the solved count of 1,634 of 1,906 column edges (mini) and 52,934 of 61,606 (full); the misses are edges the solver raises or lowers for
other rows (lengths 2.162, 3.358, 7.885, 12.656 cm solved at 2, 2, 3, 2 against 1; 327.977, 375.206, 380.164 cm at 40, 46, 49 against 33, 38, 38). Where they sit (which pieces) was not classified;
the fixed-count solve below accepts the rule's counts on all the edges of the leveled pieces.

### 12.3 (c) The record, and what changes in the rows

#### 12.3a Conventions: heights and directions (binding for MARKS, CURVE and LAYERS)

```rust
pub struct LevelColumn {
    pub steps: Vec<(EntityId, bool)>, // walk order from the column's start vertex (the source cap): the edge, and whether the walk follows the edge's OWN direction (start vertex to end vertex)
    pub heights: Vec<f64>,            // len = steps.len() + 1: heights[k] is the height of the k-th vertex of the walk
}
pub struct LevelColumns {
    pub columns: Vec<LevelColumn>,
    pub caps: Vec<(EntityId, CapSide)>, // the topology faces that close the piece at its lowest and its highest height (Lower | Upper): two pieces that list the same face, one Upper and one Lower, are stacked on it (the weight check of 12.4)
}
```
* **Height** is the coordinate of the vertex along the unit sweep axis (z on BEAVRS): one scalar for the whole model, **not** the distance from the source cap (the source caps of two pieces differ, and the closure compares heights across pieces).
  Two pieces that share an edge must give the same axis; otherwise the planner refuses, naming both volumes.
* **A column's heights are strictly monotone, increasing or decreasing**: the walk starts at the source cap, which may be the upper one. In `levels-mini.json` 1,301 of the 1,670 columns of the mini fixture walk upward and **369 walk downward**; none changes direction
  (`direction` row of `closure.rs`). The text of 10.x and of the first version of this section that called the heights "strictly increasing" was wrong; the fixture now carries the `fwd` flags and a `convention` string.
* **An edge's own direction** is its start vertex to its end vertex (as `topo.edge_ends`). Its own heights `(z_start, z_end)` are `(heights[k], heights[k+1])` when `fwd`, else `(heights[k+1], heights[k])`. Every column that walks the edge must give the same pair
  (the planner refuses otherwise: `edge E: two columns disagree on its heights`; the counter found 0 such edges on both decks, 12.2).
* **Cuts and counts follow the edge's own direction.** `cuts[j] = (g - z_start) / (z_end - z_start)`: ascending along the edge from its start vertex, so for an edge whose start vertex is the upper one the cut at height `g` is `(z_start - g) / (z_start - z_end)`
  and `counts[0]` is the slab at the START vertex, which is the top slab. The one place where the direction enters is `close_levels` (it knows `fwd` and the heights); `EdgeSlabs` is already in the edge's own direction, the curve scheme applies it as it is (it places nodes in the edge's own
  direction, from the start vertex, as today), and the sweep reads the nodes of the edge in the way it does today (a step against the edge's direction reads the node array reversed). **Nothing is flipped in `sm-scheme-curve` and nothing in the sweep.**
* **The asymmetric test vector** (symmetric vectors, cuts 0.3 and 0.7 with counts `[1, 2, 1]`, pass with a list applied backwards, so they are not enough alone): an edge of length 10 with an imprint at height 8 and goal 2.5: slab lengths 8 and 2, counts 3 and 1.
  Edge E runs up (start z = 0, end z = 10): `cuts [0.8]`, `counts [3, 1]`. Edge F runs down (start z = 10, end z = 0): `cuts [0.2]`, `counts [1, 3]`. The physical nodes of both are z = 0, 2.667, 5.333, 8, 10. Each of the three steps carries this vector (12.7).

**The 10.6 record does not stand.** `EdgeMark { fraction, below }` says the node index is the sum of the solved counts of the edges `below`. The index of a mark on `e` at height `g` is
`C(g) - C(lo)` (the cumulative count of a column of the piece that has a vertex at `g`, less the cumulative count below `e` in the column of `e`): a difference of two prefix sums, not a sum of
edges, and it needs a column that has the vertex at `g` *in the same piece* (a height that only came by the closure has none). Writing it as linear rows needs rows that tie together the unknowns of two pieces (10.1's `Ge` rows over `C`),
so a run of one of them would need the other's edges in its region.

**What is stored instead:** the counts of the slabs, decided by the closure, not by the solver.
```rust
pub struct EdgeSlabs {            // one per marked edge, ascending by edge, in Plan.levels (skipped when empty)
    pub edge: EntityId,
    pub cuts: Vec<f64>,           // arc-length fractions in (0, 1), strictly increasing ALONG THE EDGE'S OWN DIRECTION (start vertex to end vertex)
    pub counts: Vec<u32>,         // intervals of each slab in that same order (counts[0] touches the start vertex), len = cuts.len() + 1, each >= 1
    pub asked_by: Vec<Target>,    // per cut: the piece of least id whose own columns hold the height
}
```
Read by `GenCtx::edge_slabs(edge)`. `cuts[j] = (g - z_start) / (z_end - z_start)` from the heights of the edge's own start and end vertices, in the order of the edge's direction (12.3a; straight along the sweep axis; the sweep returns an error naming the volume and the
edge for a column step that is not along the axis: none of the 371 and 12,043 pieces has one).

**The count of a slab:** `n = max(1, floor(len / goal + 0.5 - 1e-9))` (nearest, an exact half goes down; 12.2) of the slab's length and the goal of the edge; where several edges cross the same slab in a piece (one per column) with different goals, the
finest goal wins (the maximum count), and a class of slabs is joined through shared edges, so the same slab has one count in every piece that owns it. The planner turns each marked edge's total `sum counts` into a hard `Fixed` row with a new origin
`Origin::Levels { asked_by }`, and does the same for the other edges of a leveled piece (a piece whose column totals must stay equal). Edges of unreached pieces keep their solver rows. Nothing is added to the interval problem but fixed counts.

**What the solver says** (`closure.rs` stage 7: the counts as `mesh.intervals` on the same script, `mesh.plan` only; the generation is not run because no curve scheme honours the slabs yet; `SM_IIA_STEPS=1`):
* mini, job `20261218-192836-w611-ldesign-mini5`, variant A (the 345 edges of the leveled pieces, 9 distinct counts): `will_run`; steps 38,117,916 in 4 searches; variant B (only the 154 marked edges, 6 distinct counts): `will_run`; steps 38,126,120 (+8,204, one extra search). The baseline of the same
  script has 38,117,916 per `mesh.auto` + `mesh.run` and 57,176,874 in its 6 searches for `mesh.auto` + `mesh.plan`. The one search with steps in these plans (93 variables, 41 rows, 9,529,479 steps; the same one in every plan) is not changed by the counts: the vertical-edge problem is solved by propagation, without search steps.
* full deck, job `20261218-192843-w611-ldesign-full4`, variant A (10,707 edges, 9 distinct counts): `will_run` in 670.6 s; steps 41,573,864 in 4 searches of 10,393,466 (the baseline script: 62,360,796 in 6 searches of the same 10,393,466: the number per search, 3,019 variables and 1,441 rows, is today's).
* the plan's estimated cells are the same with and without the counts (1,162,793 mini; 34,929,545 full): the estimate does not see the counts of a fixed edge, so the figure for cells is the end test's.
* The 10.1 rows would have been 1,299 -> 3,530 rows (mini) and 41,597 -> 112,658 rows (full, 96,764 prefix terms). They were not solved: the design that needed them is dropped.

**How two records on one edge merge, and what is refused.** The closure makes one record per edge, so two records of the closure never meet. What can disagree with it is another row, and each is refused naming the volume that asked (`asked_by`):
1. a hard count on the edge from the user (`mesh.intervals`) or from a relation (`mesh.interval_relation`) that differs from `sum counts`: the solver's own conflict (two hard rows) is turned into `edge E: level layers need N intervals (slabs ...), asked by Volume#V through the height g of its column at vertex W; Volume#U fixed M`;
2. the sweep parameter `layers: n` (a `Linear` row on the first column) when `n` is not the total of the closed heights;
3. an edge scheme that does not honour slabs (12.5), named with the edge;
4. `InstanceMode` other than `Off` with `Level`: refused at the start of planning (`level layers are not combined with volume instancing`); a copy class would have to compare the slabs of its members.
Counted on BEAVRS (`marked_edge_rows`): 0 marked edges have a row other than `equal`, 0 touch a volume that is not a swept piece; the plan holds 224 (mini) and 6,782 (full) copy classes (of cap faces: instancing is off); no marked edge is in one.

### 12.4 (d) Close heights

**The deck has no close heights, but it has one thin margin.** The smallest gap between two distinct imprint heights is 0.4141 cm (then 0.5620, 1.748, 2.0, 2.54 cm; the same ten on the mini and the full deck); the layers of the closed sets (piece, boundary to boundary) by thickness are, mini:
37 in 0.1 to 0.5 cm, 44 in 0.5 to 1, 196 in 1 to 5, 318 in 5 to 10, 304 above; full: 1,157, 1,422, 5,840, 10,244, 9,670; none below 0.1 cm. 10.3's `max(tol, 5%` of 10 cm`)` = 0.5 cm **would merge the 0.4141 cm gap** and slant its columns
by 0.4141 cm.

**What a thin layer does to each of the six metrics of the `openfoam` profile** (`sm-quality/src/profile.rs`, `OPENFOAM`: non-orthogonality 70 deg, skewness 4, interpolation weight 0.05, face flatness (warns only), face concavity 10 deg, cell determinant 1e-3), for a stack of perfect prisms over one cap triangle
(`prism.py` of the W6-10 harness, the engine's formulas; the weight from `fv.rs:380`: `w = |d_nei| / (|d_own| + |d_nei|)` with `d` the distance of each cell centre to the face along its normal, `min(w, 1 - w)`):

| metric | a layer of thickness `t` next to a layer `H` | limit on `t` |
|---|---|---|
| non-orthogonality | 0 at any thickness 1e-4 to 10 cm (section 5, `nonorth`): centres and normal on one vertical line | none |
| skewness | 0: the face centre is on the line of the two centres | none |
| face flatness, concavity | rectangles and triangles, planar; angles do not depend on `t` | none |
| cell determinant | `det ~ K t^2`, `K = 27 det(sum_i l_i n_i n_i^T) / (4 A^2)`; `81 (t/s)^2` for an equilateral triangle of side `s` (checked against the five-face formula: `t/s = 0.001`: 8.016e-5 against 8.100e-5; 0.0035: 9.57e-4 against 9.92e-4) | `t >= t_min = sqrt(1e-3 / K_min)`, `0.0035 s_max` (own cell: absolute) |
| **interpolation weight** | horizontal face between the layers: `d_own = t/2`, `d_nei = H/2`, so **`min(w, 1 - w) = t / (t + H)`** (for `t <= H`, whatever the triangles) | **`H <= 19 t`** at the floor 0.05 (relative: the neighbour decides) |

The weight is the metric a thin layer hits first: the 0.4141 cm layer passes the determinant for any triangle up to 118 cm, but fails the weight next to any layer taller than 7.87 cm. The first version of this section measured the determinant only and said "508 times above the limit"; that figure is the determinant row alone and is
**not** the margin of the deck.

**A merged boundary** (the heights `g' - g = delta` made one): the columns that own the vertices lean by `delta`: the non-orthogonality of a lateral face goes to the in-plane angle plus `atan(delta / d)`, `d` the distance of the cell centres (0.577 s for an equilateral pair): s = 0.011, delta = 0.01 cm: 57.6 deg (0.001: 8.9); s = 0.1: 9.8 deg at 0.01 cm, 60 deg at 0.1; s = 0.5: 19 deg at 0.1 cm, 60 deg at 0.5 (`prism.py`, h = 10 cm).
A merge also leaves the weight of the merged layer to its neighbours (the layer next to it is as tall as before). So a merge costs non-orthogonality on every lateral face of the leaning columns and does not buy the weight.

**Measured on the finished mesh and on the closed heights** (`weight_*` rows of `closure.rs`, `LDESIGN|weight_today|...`; mini job `20261218-203803-w611-ldesign-mini10`, full deck job `20261218-203817-w611-ldesign-full6`; every internal horizontal face of the mesh today; the leveled layers modelled per slab with the rule of 12.3, goal 10):

| | mini | full deck |
|---|---|---|
| horizontal internal faces today: inside a piece / between two swept pieces / swept against another cell | 634,514 / 221,392 / 0 | 18,698,529 / 6,592,784 / 0 |
| **smallest weight today** (inside a piece / between pieces) | 0.2402 / **0.0559** | 0.2402 / **0.0559** |
| faces below 0.05 today (the W6-10 report: 0 on the full deck) | 0 | 0 |
| **smallest weight after leveling** (slab classes 26; pairs inside pieces 21, between pieces 25) | **0.0554** (a 0.562 cm slab under a 57.505 cm slab of 6 layers of 9.584 cm: `0.562 / (0.562 + 9.584)`) | **0.0554** (the same pair) |
| faces below 0.05 after leveling | **0** | **0** |
| faces after by weight: 0.05 to 0.06 / 0.06 to 0.2 / above 0.2 (faces at a slab boundary; faces inside a slab are 0.5) | 17,701 / 70,804 / 354,020 | 537,528 / 2,150,112 / 10,750,560 |

So the finding "leveling could add a failure class that does not exist today" is **not borne out on BEAVRS**: the smallest weight is 0.0559 today (across the cap interface between two pieces that already meet a 0.562 cm layer and a 9.5 cm layer) and 0.0554 after; both are above 0.05, by a factor of **1.108 (not 508)**. What the review of this section saw is real but it is a per-piece figure: a piece such as TopoVolume#1005 has 0.1098 on its own columns and 0.0554 on its closed ones, because the closure puts the 0.562 cm slab of its neighbour into it; the same two layers already meet across the cap interface of the pieces today
(the 0.0559 above). The margin is thin on both sides of the change, and the next deck with a different imprint height will decide it; so the check below is a rule, not a hope.

**Decision: no merge, no height threshold, a relative check on the weight, a limiter that refines the thicker slab.**
1. Heights within the model's linear tolerance are one height (they already are one vertex); any two other heights are two layer boundaries. **No `max(tol, 5%)` rule.**
2. **The weight floor** `layers.weight_floor` (12.1; default read at the op from the `openfoam` `InterpolationWeight` fail limit, 0.05, and stored as a number so a replay does not depend on the profile) is checked on every pair of stacked layers the plan knows:
   (i) the two slabs of a piece on both sides of a height (`LevelColumns.columns`), (ii) the top slab of one piece and the bottom slab of the piece that shares its cap face (`LevelColumns.caps`, 12.3a; 25 class pairs between pieces on both decks, 21 inside; on the mini the 25 pairs found from the cap faces alone are the 25 found on the finished mesh, set equality, 488 cap faces of which 449 are shared by an upper and a lower cap, none with two pieces on one side: job `20261218-205538-w611-ldesign-mini12`; the full deck was not run with this row), (iii) a swept slab against a face with a non-swept cell is **not known** to the planner (the cell is made by another scheme): it
   is noted (`SchemeNote`: `weight not checked against Volume#V (scheme S)`); the count is 0 on both decks.
3. **The limiter:** for a pair with `t_thin / (t_thin + t_thick) < floor` the thicker slab gets the fewest layers that bring the pair to the floor, `n = ceil(len / ((1/floor - 1) t_thin))`, repeated until no pair fails. It terminates: a counts only rises, and a refined slab's new layer thickness is above the thickness of its thin neighbour (`n` is the smallest that
   passes, so `len / n > (1/floor - 1) t_thin (n-1)/n >= t_thin` for `n >= 2`; a layer is never made thinner than the thinnest layer that was already there), so the number of layers of a slab is bounded by `len / t_min`. The slab counts are per slab class (a slab and its copies in the pieces that share its edges), so the limiter
   too is a function of the closed heights alone: the same for any order and any thread count. The cells it adds are in the report of `mesh.level_report` as their own line (pieces, layers, cells), so the user's risk (layers in pieces far from the cause) is shown with its cause.
4. **A slab whose own cell fails the determinant** (`t < t_min(P)`, `t_min = 0.0035 s_max` for the largest cap triangle: absolute, from the size goals) cannot be fixed by a neighbour: the plan **keeps the layer and notes the volume, the two heights and the limit** (`SchemeNote`); 0 layers of either deck are thinner than their own limit (smallest ratio 508.8: this is the determinant row, the end test of LAYERS compares the plan's limit with the finished cap triangles).
5. **Refused alternatives:** *merge within 5% of the goal* (10.3): makes the 0.4141 cm gap slanted for nothing and does not touch the weight; *any fixed minimal layer thickness*: the weight is relative to the neighbour (a 0.4141 cm layer is fine next to a 2.8 cm layer, weight 0.129, and fails next to a 15 cm one), so a number independent of the neighbour is either too strict or
   too weak; *a note only* (no limiter): leaves a mesh that the profile the user is working to meet fails, with the cause named but not removed.

**What the limiter costs, measured, as the floor rises** (the closed heights of the mini; `LD_WFLOORS`, job `20261218-204524-w611-ldesign-mini11`; the floor 0.05 is the decision, the others show that the rule is the metric and not a number fitted to the deck):

| floor | pairs failing (inside / between pieces) | slab classes refined | layers 1,937 -> | cells added of 1,008,957 | smallest weight after |
|---|---|---|---|---|---|
| **0.05** | 0 / 0 | 0 | 1,937 | **0** | 0.0554 |
| 0.10 | 1 / 1 | 1 | 2,147 | 106,206 (10.5%) | 0.1044 |
| 0.15 | 2 / 3 | 3 | 2,458 | 265,515 (26.3%) | 0.1566 |
| 0.20 | 4 / 5 | 4 | 2,788 | 460,226 (45.6%) | 0.2026 |

Full deck at the floor 0.05: 0 pairs fail, 0 classes refined, layers 61,795 -> 61,795, **0 cells added of 30,639,096**; the higher floors on the full deck (job `20261218-205336-w611-ldesign-full7`): 0.10 refines 1 class, layers 61,795 -> 68,593, **3,225,168 cells added (10.5%)**, smallest weight after 0.1044; 0.20 refines 4 classes, layers -> 88,850, **13,975,728 cells (45.6%)**, smallest after 0.2026: the same shares as the mini, because the deck is the same pieces repeated.

### 12.5 (e) The curve schemes

* `equal` (and `curvature` with `factor == 0`, which resolves to `Spec::Equal`): between consecutive cuts the nodes are equally spaced in arc length: slab `j` runs from `f_(j-1)` to `f_j` (`f_(-1) = 0`, `f_last = 1`) with `counts[j]` intervals, node `k` of the slab at `f_(j-1) + k (f_j - f_(j-1)) / counts[j]`; the cuts themselves are nodes, bit for bit (not computed by the same sum). With no slabs the code path is today's `(1..n).map(k / n)`.
* `bias`, `dualbias`, `stretch`, `curvature` with `factor != 0`: refuse an edge that has slabs, at the planner pass (12.3): `edge E has layer slabs asked by Volume#V (height g); the scheme bias cannot place a node at a given fraction; give the edge `equal` or switch level layers off`. If the edge got its scheme by the auto list (the default; all 3,950 marked edges of the full deck are `equal`), the planner takes `equal` for it and records the change as an `Attempt`; if the user chose the scheme (`mesh.scheme`), it is a refusal. A defaulted `Scheme::honours_slabs(&self, params) -> bool` (false; true in `equal` and `curvature(0)`) carries this: no scheme name is hard-coded in `sm-scheme-api` (F19 item 3).
* The cap curves and any edge without slabs: no change.

### 12.6 (f) Two writers

**The closure is over the targets of the run**, not the model. Reason: a volume that is not a target is not meshed by this run, and `volume_guards` (`mesh_ops.rs`) already refuses to mesh a volume that shares a face with a meshed one that is not a target (`mesh.delete first or mesh them together`);
so two runs never leave a face between a mesh and an unmeshed neighbour, and a piece that shares only a vertical edge with a target lives in another mesh anyway. A closure over the whole model would make the mesh of a pin depend on the water around it that is
not in the run (layers "far from the cause" in the sense of the user), and would need the columns of every volume of the model at every run.

**Consequence for the declarations:** `mesh.run` already reads what the closure of its targets reads: the model rows of the closure of the targets (the vertex rows that carry the heights, `run_uses`: `model = closure(targets)`), the intent rows of the targets and of the edges they reach, and
`global(INTENT)` (where `defaults` live). `mesh.default_layers` declares `global(INTENT)` like `budget_uses`, and `IntentLayer::changes` needs no edit: it compares `defaults` whole (`a.defaults != b.defaults`, `intent_layer.rs`), so the new field is a global row already. **`mesh.run` and `mesh.size` declare nothing new.**
This answers F20 item 5, which expected a wider read: the design that avoids it is the one above, and the reason is stated here so the orchestrator can overrule it. What must be shown is that nothing in the closure is read from outside the declaration, with the conformance case:

* `conformance::a_levelled_run_does_not_read_a_neighbour_outside_its_targets` (positive): two bricks **side by side** that share a vertical face, hence vertical edges: brick A (the target) and brick B (not a target) both have the shared face's two vertical edges; B has one more column of its own, on its far side, not on any edge of A, and the layered option is on. The perturbation puts an imprint at height `g` (strictly inside the shared edges' span, a height A does not have) on **that unshared column of B only**. Under a closure over the whole model, `g` would spread in the first round from B's far column to B's shared edges and across them into A (the edges are owned by both), A would gain the height and its mesh would change; under the closure over the targets (the decision above) A's closure sees only A's own columns and `g` is never read, so the run of A is byte-identical and the perturbation is outside the uses. The test fails if the run of A changes. It would not fail for stacked bricks (they share a horizontal face and no vertical edge, so no closure reaches across), which is why that arrangement is not used. A twin case (the same geometry with B also a target) must show A gaining `g`: the control that the perturbation can reach A at all.
* `conformance::a_levelled_run_reads_the_heights_of_all_the_columns_of_its_targets` and the narrowed `narrowed_drop_the_vertex_rows_of_a_levelled_run` (a cut that removes the vertex rows from the model rows of `run_uses`): the perturbation moves the height of an imprint vertex of another column of a target; the full declaration reports it as inside, the narrowed one must fail the test (F16 item 5).
* the `mesh.default_layers` op in the conformance list, with `narrowed_drop_the_global_row_of_mesh_default_layers`.

### 12.7 (g) End tests

Each step has an end test runnable alone. The input of the closure is data: `docs/design/w6/layers/levels-mini.json` (LevelColumns of the 371 pieces, written by `closure.rs` with `LD_EXPORT`) goes into `crates/sm-scheme-api/tests/fixtures/` at MARKS.

**MARKS** (`sm-scheme-api`; no scheme crate). Files: new `src/levels.rs` (`LayerMode`, `LevelColumns`, `LevelColumn`, `EdgeSlabs`, `close_levels`, `slab_counts`), `src/scheme.rs` (`level_columns`, `honours_slabs`, `GenCtx::edge_slabs`), `src/intent.rs` (`Defaults.layers`), `src/planner.rs` (the pass, fixed rows, blame, instancing refusal), `src/plan.rs` (`Plan.levels`), `src/problem.rs` (`Origin::Levels`), `tests/it/levels.rs`. End test: `cargo test -p sm-scheme-api --test it levels::`:
1. a hand-built component (five pieces sharing edges, heights 0, 3, 7, 10) gives the fixed point written out by hand; an edge of length 10 with cuts at 3 and 7, goal 2.5 has counts `[1, 2, 1]`; **the tie vector of `slab_counts` (12.2): a 15 cm slab at goal 10 gives 1, 25 at goal 10 gives 2, 5 at goal 10 gives 1 (0.5 rounds to 0, floor 1), 35 at goal 10 gives 3, and a length 1e-6 above an exact half (`15.000001`, past the 1e-9 tolerance on the ratio) gives 2; an implementation that rounds halves up fails the first**;
   **1b. the direction vector (12.3a), asymmetric on purpose:** two edges of length 10 with an imprint at height 8, goal 2.5: edge E has its start vertex at the bottom (z = 0); edge F has its start vertex on top (z = 10): a column that walks down F has `fwd = true`, a column that walks up F has `fwd = false`, and the closure gives F the same record from either column. E has `cuts [0.8]`, `counts [3, 1]`; F has `cuts [0.2]`, `counts [1, 3]`; two columns that disagree on the heights of an edge are refused naming the edge. A closure that forgot the direction gives `[3, 1]` to both, which this test fails;
2. the closure is the same for all 24 orders of pieces and edges and at 1 and N threads (bit-identical);
3. `levels-mini.json` (heights in walk order, `fwd` flags: 369 of 1,670 columns walk downward, 288 of the 911 edges have their start vertex on top, 723 column steps run against the edge's own direction) reproduces the counts of 12.2 (these are counts that move only by design: 7 rounds, 35 asking, 69 reached, 154 marked edges, 413 marks, distance histogram `{0: 35, 1: 33, 2: 22, 3: 3, 4: 2}`) and, per marked edge, cuts that ascend along the edge's own direction with the slab counts in that order (the sum of the counts of the edge equals the closure's total whichever way it runs);
4. the refusals of 12.3 each name the volume that asked and the edge;
4b. **the weight limiter (12.4)** (figures on the count rule of 12.2, exact halves down), on `levels-mini.json` with its `caps`: the floor 0.05 refines nothing (layers 1,937 -> 1,937, 0 cells added); the floors 0.10, 0.15, 0.20 give layers 2,147, 2,458, 2,788 (cells added 106,206, 265,515, 460,226 on the 1,008,957: counts of the limiter, restated if the rule changes by design) and the smallest weight after is at least the floor in every case; a hand-built pair (a slab of 1 cm under a slab of 30 cm, floor 0.05)
   gives the thick slab `ceil(30 / (19 x 1)) = 2` layers; a three-slab chain shows the repeat; the pairs between pieces come from `caps` alone and equal, as a set of class pairs, the pairs found on the finished mesh (25 on the mini: `caps` row of `closure.rs`);
5. off: the intent and the plans of the existing pins keep their bytes; a `Level` plan with no scheme that returns columns keeps its bytes (`tools/ci/onethread.txt` row for the 1-vs-N test).

**CURVE** (`sm-scheme-curve`: `engine.rs`, `schemes.rs`, `tests/it/slabs.rs`; needs `EdgeSlabs`). End test `cargo test -p sm-scheme-curve --test it slabs::`: on a straight edge of length 10 with cuts at 0.3 and 0.7 and counts `[1, 2, 1]` the nodes are exactly `0.3, 0.5, 0.7`; **the asymmetric case (12.3a): cut `[0.2]`, counts `[1, 3]`: the nodes from the start vertex are `0.2, 0.2 + 0.8/3, 0.2 + 1.6/3` (node 1 sits at the cut; a list applied backwards puts it at `0.8/3`), and the same geometry with the edge's two vertices exchanged (`cuts [0.8]`, `counts [3, 1]`) gives the mirror image: the curve scheme flips nothing, the direction is already in the record**; on a quarter circle (arc-length fractions, not parameter fractions) the node at a cut is at the cut within 1e-14 and slabs are equal in arc length; `curvature(0)` as `equal`; `bias`, `dualbias`, `stretch`, `curvature(c != 0)` refuse naming the edge and the asker; without slabs the nodes are bit-identical to today's for every existing spacing test; 1 and N threads equal.

**LAYERS** (`sm-scheme-sweep`: `src/scheme.rs` `level_columns` (heights along the sweep axis, error for a step not along it), `tests/it/levels.rs`; `sm-mesher`: `intent_ops.rs` (`mesh.default_layers`), `plan_query.rs` (`mesh.level_report`), `mesh_ops/uses.rs`, `prism.rs`/`auto.rs` (probe plan off), `tests/it/beavrs_sweep.rs`, `tests/it/conformance.rs`). End tests:
(i) the analytic box of 10.5(a): four vertical edges, edge 1 split at z = 3, edge 2 at z = 7, goal 2.5: every cell has its lower nodes at one z and its upper nodes at one z, the layer boundaries are `{0, 3, 7, 10}` plus equal subdivisions (`cargo test -p sm-scheme-sweep --test it levels::`); **and the reversed box (12.3a): the same box swept from the top cap (the columns walk downward, two of the four edges have their start vertex on top), an imprint at z = 8 on one column: the layer boundaries are `0, 2.667, 5.333, 8, 10` (to 1e-12) in the box swept from the bottom and in the box swept from the top**, which a slab list applied backwards on the downward edges does not give;
(ii) the mini fixture with `mesh.default_layers(mode: "level")`: **0 slanted wedges (153,566 in 35 volumes today; criterion)**, conformal (`nonconformal_faces` empty), the volumes exact as before, valid at 1e-3 as before; cells 1,008,957 (a count: predicted unchanged, restated if not, with the pieces that differ);
(iii) the 17x17 and the intake rows with the setting off: no pin moves;
(iv) the conformance cases of 12.6.

**Acceptance of the whole** (mini, base setting, `probe.rs` on the new mesh): the criteria, not bounds fitted to a result:
0. **interpolation weight: 0 failing faces, as today** (openfoam fail below 0.05; today 0 on the mini and the full deck, smallest 0.0559; predicted after 0 with the smallest 0.0554, 12.4; the finished mesh decides, and a number below 0.05 is a failure to report, not a bound to move);
1. slanted wedges 0 (z-spread count, spread above 1e-9 cm);
2. every non-orthogonality failing face also fails in its projection on the plane (set equality; today 308,329 failing faces, all touching a slanted cell; predicted after **19,523**, because the layer count of every piece is unchanged and the projected pair of a lateral face does not depend on the layer height; section 11);
3. every determinant failure is one that a perfect prism of that cap triangle and that layer height also fails (set equality; predicted after **9,372** on the mini against 103,422 today; on the full deck 409,800 against 3,532,368 today);
4. cells added: 0 predicted with the count rule of 12.2 (exact halves down: 17,701 on the mini with halves up) (30,639,096 on the full deck, 1,008,957 on the mini); interval-solve steps: the same as today (38,117,916 on the mini; 10,393,466 per search on the full deck), under the guard 5e8 (F20 item 7) and under the 10 times of 10.1;
5. `mesh.level_report` (off or on) prints the counts of 12.2 for the deck it is given.
The red gate `beavrs_sweep::the_mini_beavrs_mesh_is_valid_at_the_default_planarity` is **not claimed** to change: its findings are the planarity of the shifted near volumes and of the nested caps (W6-10), which leveling does not touch; it is reported before and after (37,801 and 50,367 today).

### 12.8 What section 12 leaves open, and the measurement that settles each

* *The cells actually added* (predicted 0): the end test (ii); the closure counts here are the same function of the same heights, so a different number means the solver and the rule differ somewhere (the 272 mini edges of the rule misses): the measurement is `plan.intervals` of the marked edges against the slab totals, printed by the LAYERS test.
* *The determinant limit of a thin layer at plan time* reads the size goals; the check that it agrees with the finished cap triangles is in the end test of LAYERS (the `thin` row of `closure.rs`: 0 layers under the limit on both decks).
* *The weight on the finished mesh against the model of 12.4* (smallest 0.0554 on the closed heights; the engine's value uses the centre of volume of each cell, the counter the middle of each layer): acceptance item 0 settles it on the mini; if the engine's smallest is below 0.0554 by more than rounding, the model is wrong and the rule is rebuilt on the engine's number, with the floor unchanged.
* *Faces between a swept slab and a non-swept cell* are not known to the planner (noted); 0 on BEAVRS. The first deck that has them shows whether the note is enough.
* *Instancing with levels* is refused (12.3); making a class compare slabs is a later task if a deck needs both, measured by `instances_deck.rs` with the setting on.
* *Per-slab goals that differ* (the finest wins) are not on BEAVRS (one goal, 10 cm); the first deck that has them shows whether the maximum is the right choice.

### 12.9 Files of this section

`docs/design/w6/layers/`: `recount.py` (recounts layers and added cells from `levels-mini.json` and `pieces-mini.csv` for either tie direction: `python3 -I docs/design/w6/layers/recount.py`), `closure.rs` (the counter) and `closure.sh` (the cloud script: `closure.sh mini|full|both`; `LD_FIX=A|B|AB|none`, `LD_GOAL`, `LD_RULE`, `LD_DETMIN`, `LD_WFLOORS` (weight floors of the limiter, comma list), `LD_CSV`, `LD_EXPORT`); `levels-mini.json` (the closure input of the 371 pieces); `pieces-mini.csv`, `pieces-full.csv`
(one row per piece: asks, heights before and after, layers today and predicted, cells of a layer, rows, thinnest layer, limit); `logs/` (the `summary.txt` of each job). Pins: none moved; no crate file, no test, no CI file changed. Review round (weight, directions): jobs `20261218-203803-w611-ldesign-mini10`, `20261218-204524-w611-ldesign-mini11` (floors), `20261218-205538-w611-ldesign-mini12` (caps, directions), `20261218-203817-w611-ldesign-full6`, `20261218-205336-w611-ldesign-full7` (floors on the full deck); `levels-mini.json` now carries `fwd`, `caps` and a `convention` string.
The numbers of one job's figures are quoted from that job; the mini closure counts are the same in the five runs of the counter (`mini2` to `mini9`).

## 13. W6-11 MARKS: what was built (step 1 of the three), and where it differs from section 12

`sm-scheme-api` only: `src/levels.rs` (`LayerMode`, `CapSide`, `LevelColumn(s)`, `EdgeSlabs`, `close_levels`, `slab_count`, the limiter),
`Defaults.layers` / `layers_weight_floor` (both skipped when off or `None`), `Scheme::level_columns` and `Scheme::honours_slabs` (defaulted), `Plan.levels`,
`Origin::Levels { asked_by }`, `GenCtx::edge_slabs` and `GenCtx::edge_marks` (the marks resolved to `(node index, fraction)`: the node index of a cut is the prefix sum of the
slab counts, so the cut is a node), the planner pass (`level_pass`, after the sizing rows and before the scheme interval rows) and `tests/it/levels.rs`. Fixtures
`tests/fixtures/levels-mini.json` and `pieces-mini.csv` are the copies of `docs/design/w6/layers/`.

* **No new row and no new unknown**: the pass pushes one hard `Fixed` row per edge of every leveled piece (a piece that asks, is reached, or owns a slab class
  the limiter refined). Counts are decided in `close_levels`; the solver only sees fixed counts. **Schedule reads: none.** The slabs are in the plan, a curve job reads
  `plan.levels` and no other target's patch, so no footprint and no wave changes.
* **The goal of an edge** is the finest of its `Goal` and `Fixed` rows (in intervals); a slab's ratio is `slab length x goal / edge length` (heights of the columns), so
  a user count `N` on a marked edge is apportioned over its slabs (7 on a 3 + 7 edge of goal 4.0 gives 2 + 5). It is refused (naming the edge, the totals and the asking volume) when the
  class counts need more (`Count(1)` on an edge with two slabs; the other edges of the slab class need 4).
* **Slab classes** are the union-find of design 12.4 over all the pieces given (the limiter needs the unleveled ones too). The count of a class is that of its finest
  member edge. The mini fixture reproduces the design: 27 heights, 7 rounds (141, 117, 34, 13, 11, 7, 2), 35 asking, 69 reached (60 not asking), 154 marked edges with 413 marks,
  distance `{0: 35, 1: 33, 2: 22, 3: 3, 4: 2}`, 276 unreached, 26 classes, 21 + 25 class pairs, 1,937 layers equal in every piece to the solver's, and the limiter at floors 0.10, 0.15, 0.20: 2,147, 2,458, 2,788 layers and 106,206, 265,515, 460,226 cells (floor 0.05: none).
* **`asked_by` per cut** is the least-id piece whose own columns hold the height, followed through the closure (the provenance of each `(piece, height)` pair is the least origin over the
  pairs that brought it in its round), so a height that only travelled still names the volume that asked.
* **Refusals** (each names the edge and the volume): a hard count that differs (before the solve); a row of the plan that disagrees (the solver's conflict is rewritten as
  `edge E: level layers need N intervals (slabs ..), asked by Volume#V; another row of the plan disagrees: ..`; this covers the sweep `layers: n` row); a curve scheme that cannot
  place nodes (`honours_slabs` false): a hard or intent choice is refused, an automatic one is replaced by the first candidate of the auto list that honours slabs, recorded as an `Attempt`;
  a copy member or assembled edge with slabs; `InstanceMode` other than `Off`. Two columns that give one edge different heights are refused (`LevelError::Direction`).
* **Not in this step** (LAYERS, CURVE): the sweep's `level_columns` and its `Scheme` rows, `equal` honouring the cuts (no scheme in the repo returns `honours_slabs`),
  `mesh.default_layers`, `mesh.level_report`, the conformance cases of 12.6. The record carries no axis: two pieces that disagree on the axis would give an edge two height pairs and are refused as above.

## 14. W6-11 CURVE: what was built (step 2 of the three)

`sm-scheme-curve` only (no API edit: `EdgeSlabs` has no constructor, the tests build it through its serde form).
`engine::slab_node_params(curve, carrier, cuts, counts)`: slab `j` between `cuts[j-1]` and `cuts[j]` has `counts[j]` equal arc-length intervals, each cut is a node
(the cut's own value, bit for bit), the record is already in the edge's own direction and nothing is flipped. `CurveScheme::generate` uses it when `GenCtx::edge_slabs(e)` is `Some`;
without slabs the path is the old `(1..n).map(k / n)` through `node_params` (untouched). `Scheme::honours_slabs` is true for `equal` and `curvature` with `factor == 0`.
`bias`, `dualbias`, `stretch` and `curvature(c != 0)` fail at generation (kind `Unsupported`) with `edge E has layer slabs asked by <Target>; the scheme S cannot place a node at a given fraction; give the edge `equal` or switch level layers off`
(the planner pass of MARKS refuses earlier; this is the second guard). Tests: `tests/it/slabs.rs` (analytic 0.3 / 0.55 with counts 3, 2, 4; the asymmetric record and the mirror; quarter circle; refusals; unmarked edge keeps its bytes, property over counts; 1 and N threads).

## 15. W6-11 LAYERS: what was built (step 3 of the three), and what it measured

**Built.** The sweep's `Scheme::level_columns` (`level_axis`, `level_columns_of` in `sm-scheme-sweep/src/scheme.rs`; heights are the coordinate along the unit sweep axis,
sign-normalised, a column whose step is not along the axis or not monotone is refused with the volume and edge named); `mesh.default_layers(mode, weight_floor)`
(`intent_ops.rs`, uses = the intent global row, `mesh_ops/uses.rs`); `mesh.level_report` (`plan_query.rs`; it needs `mesh.auto` first and has no cell-bound line);
the probe plan of `mesh.auto` with the option off (`prism.rs`). `mesh.run` declares nothing new (12.6).

**Gap in the frozen API (for the orchestrator).** The sweep's `column_equalities` ties the k-th edge of columns with equal step counts. For levelled pieces whose columns differ in
height this contradicts the slab counts (first run of the box: "hard interval counts 1 and 3 on equal edges"). `sm-scheme-api` gained `IntervalCtx::leveled`, `with_leveled`,
`is_leveled(Target)` and a `leveled` field of the planner (set by `level_pass`); the sweep skips `column_equalities` for a leveled target. Option off: the field is empty, nothing changes.
`sm-mesher` does not depend on `sm-quality` (dev-dependency), so the weight floor 0.05 is a constant held equal to the OpenFOAM fail limit by a test.

**Tests.** `sm-scheme-sweep/tests/it/levels.rs` (4); `sm-mesher/tests/it/beavrs_quality.rs` (box with four imprinted edges: slanted off, flat at {0,3,5,7,10} on; box with imprinted
columns swept from the bottom and from the top; neighbours conformal; floor guard; the switch and its off restore; the mini fixture end test; determinism 1/4/1 threads);
`conformance.rs`: `narrowed_drop_the_global_row_of_mesh_default_layers`, `a_levelled_run_does_not_read_a_neighbour_outside_its_targets` and
`a_levelled_run_reads_the_heights_of_all_the_columns_of_its_targets` (narrowed run uses, content check fires). Deviations: the design's "one imprinted column" box imprints two columns
(a neighbour that touches only an edge does not imprint it); the 12.6 neighbour case as written is inside the uses of `run_uses` (the star reads every neighbour face), so the case
outside the uses is a cut two bricks away. Toy box: 16 cells on, 8 off (the off solver ties the k-th edges and gives 2 layers); the option can add layers, on BEAVRS it added none.

**Mini fixture (c3d-standard-8, job `20261218-234607-w611-layers-mini`, `crates2` job `20261219-002005-w611-layers-crates2`).** Cells 1,008,957 both. Slanted wedges 153,566 in 35 volumes off, 0 on.
`level_report`: 371 pieces, 35 asking, 69 reached (60 not asking), 154 marked edges, 413 marks, layers 1,937 = rule, refined 0. Non-orthogonality failing faces 308,329 off, 210 on
(96 before the move); determinant 103,422 off, 9,372 on; interpolation_weight, skewness, flatness, concavity: 0 failing. Conformal, volumes against CAD < 1e-9, geom.planar only.
**Red:** `the_levelled_mini_beavrs_mesh_is_valid_at_least_as_well_as_without_the_option`: findings 37,801 off / 37,811 on before the move, 50,367 / 50,409 after. The criterion is not moved.
Per-face comparison (`docs/design/w6/layers/planar.rs`, job `20261219-025031-w611-layers-planar4`, see 15.1): the findings are the same quads in 37,766 (before) and 50,332 (after the move) cases; the
difference is 16 more / 6 fewer in columns (before) and 48 more / 6 fewer (after), all of them quads at 1.0 to 3.0 times the threshold, so marginal crossers moved by the layer height.
Timings, c3-standard-8, job `20261219-000905-w611-layers-time`, 3 rounds interleaved, `mesh.auto` plan 1.675 s off / 0.633 s on, generate 2.10 s both, total 5.90 s off / 4.86 s on;
interval-solve steps 38,117,916 off (4 searches) / 19,058,958 on (2 searches), peak RSS 1.05 GB both.

**Full deck (job `20261219-001958-w611-layers-fullpair-r1`, c3-highmem-8, `docs/design/w6/layers/full-pair.sh`, off then on in one job, one round; the first attempt died in the on half, the retry finished).**
Not the three-round protocol: 31 GB does not fit a c3-standard-8, so the seconds are one round on a highmem machine (c3d-highmem-8 earlier gave the same shape).
| | off | on |
|---|---|---|
| cells | 30,639,096 | 30,639,096 |
| slanted wedges | 5,509,022 in 1,369 volumes | 0 |
| conformal | yes | yes |
| non-orthogonality failing faces, before / after the move | 10,431,167 / 10,436,229 | 800 / 5,812 |
| cell determinant failing cells, before / after | 3,532,368 / 3,532,768 | 409,800 / 408,088 |
| interpolation weight failures, min before / after | 0, 0.05590 / 0.05590 | 0, 0.05539 / 0.05527 (`level_report` predicted 0.05539; floor 0.05) |
| geom.planar findings, before / after the move | 910,824 / 1,306,402 | 911,098 / 1,307,060 (**+274 / +658, worse**) |
| interval-solve steps per search | 10,393,466 (guard 5e8) | 10,393,466 |
| `mesh.auto` plan / generate / total, s | 39.4 / 128.6 / 230.0 | 33.0 / 138.6 / 234.4 |
| `mesh.run` plan / generate, s | 39.4 / 121.7 | 31.5 / 124.7 |
| peak RSS | 30.6 GB | 30.6 GB |
Pieces that gained layers: 2,073 reached, 1,369 asking (their own imprint), 1,784 not asking (gained from a neighbour), distances 1,369 / 917 / 818 / 25 / 24 for 0..4 steps from a piece with different imprint
heights; 61,795 layers, refined 0, 9 rounds, at most 20 layers gained; no cell was added. Validity at 1e-3 holds in both. The option makes the planarity findings of the red gate worse in both meshes
(the red test of the mini fixture says so); it makes everything else better or equal.

### 15.1 Where the extra `geom.planar` findings are (correction of the first reading)

Correction: the first text of this section and the rustdoc of the red test said the extra quads "cross the threshold" as a hypothesis, and a review read the log as "one more layer of
an old defect, far above the threshold". The per-face comparison settles it. `planar.rs` keys every lateral quad by (owner volume, model face, centroid in x and y to 1e-3 cm: the nodes of a
curved face move by tens of millionths of a cm between layers, so they are no key) and prints, per column, the quads of both meshes with their z range, area, the validator's own deviation
and `ratio = dev / sqrt(area) / 1e-6` (the validator flags `ratio > 1`; the script's ratio equals the validator's to the digits printed). Job `20261219-025031-w611-layers-planar4`
(c3d-standard-8), same settings as the red test.
* Found quads: before the move 37,801 off, 37,811 on; after 50,367, 50,409. Columns with equal counts: 37,766 and 50,332 findings. The columns that differ: before, 16 more on and 6 more off
  (net +10); after, 48 more on and 6 more off (net +42).
* The quads in the differing columns, by ratio (on side): below 1.5: 20, below 3: 36, below 10: 16, below 100: 1, 100 or more: 4. So 72 of 77 are within 3 times the threshold.
* The near volumes (before; #236, #425, #688, #1115, #1143, +1 to +4 each): the quad on the top layer of a column goes from 1.00 (off, not found: 0.97 to 1.00) to 1.00 (on, found): its
  height changes from 9.416 to 9.298 cm. The others: a column with 4 layers off and 5 on, the extra layer carrying the same 1.75 or 2.98 ratio as its neighbours (the layers of that
  column already sit at the threshold: 1.75 times it, deviations of 1.06e-6 cm); the 118-times quad (7e-5 cm) at the top of the column is in both meshes and is not an extra finding.
* Volume#527 and #1158 (after the move; 496 to 512, +16 each): the on layer [39.958, 40.520] (0.562 cm) has quads at ratios 1.51 and 3.00, deviations 2.3e-7 and 4.6e-7 cm; the off layer
  [39.958, 48.115] (8.157 cm) covers the same column with ratio 0.79 (not found). The same deviation over a thinner quad has a larger ratio (3.00 / 0.79 = 3.8 = sqrt(8.157 / 0.562)).
* Reading: the criterion `dev / sqrt(area)` is relative to the quad's own size, so a layer boundary that makes a quad thinner can put a defect that the taller quad hides over the limit; it is not
  one more layer of a large defect. The planarity of the quads comes from the shift or the nested caps (deviations of 2e-7 to 1e-6 cm in these columns, 7e-5 cm in the 118-times ones). A remedy would be in the
  shift or the preserve move (planar quads), or a criterion argued on its merits; neither is the worker's. The criterion of the red test is not moved.

### 15.2 The conformance cases of a levelled run (review correction)

The first cases did not depend on the option: a copy without the `mesh.default_layers` step gave the same verdicts (the cut of `V3` changes the mesh of `V2` with either setting, and the narrowing
cleared every row). Now (`conformance.rs`, passing in job `20261219-023229-w611-layers-crates3`):
* `the_heights_of_a_neighbour_target_reach_a_piece_only_with_the_option` (twin control): targets `V1`, `V2`, cut of `V3` at `z = 0.4`; the vertices of the mesh over the footprint of `V1` change
  with the option on (layers `{0, .25, .5, .75, 1}` to `{0, .2, .4, .7, 1}`) and do not with it off; a run of `V1` alone, option on, does not change.
* `a_levelled_run_of_one_target_does_not_carry_the_heights_of_a_neighbour_that_is_not_a_target` (the positive case of 12.6): an empty declaration agrees for the run of `V1` alone after that cut.
* `narrowed_forget_the_closure_of_a_neighbour_target_in_a_levelled_run`: the full declaration puts the cut inside the uses; the rows cut down to the closure of `V1` are caught (`content`).
  Limit, said plainly: `V2` also changes without the option, so this verdict alone does not isolate the option; the twin control does, and the two tests together show it.
  The narrowing the design names (the vertex rows alone) is not shown: a cut that moves a vertex of a target's far column also changes the edges and faces around it, which stay in the declaration.

### 15.3 Review round 2: what could and could not be done

**The narrowing the design names (12.6, F20 item 5) cannot be built as a catch, and the reason is a finding.** Tried: the vertex rows removed from the model rows of `run_uses` for the run of `V1` and `V2`
after the cut of `V3` at 0.4, option on and off. In both the cut stays inside the narrowed declaration (the same ids meet it: the edges, faces and volumes around the new vertex; the
vertex rows are redundant with them), so no verdict of that narrowing can depend on the option. This is not a gap of the test: every row the option reads (the vertices, edges and faces of the
closure of the targets) is a row the unchanged `run_uses` already declares for the target's own mesh, and the heights come to `V1` only through rows of `V2`'s closure, which `V2`'s own mesh reads without the option.
The test `the_option_reads_no_row_that_the_declaration_of_mesh_run_lacks_without_the_vertex_rows` states it (the meeting set of the narrowed declaration is identical with the option on and off);
with `the_heights_of_a_neighbour_target_reach_a_piece_only_with_the_option` (the option moves `V1`'s heights only through the other target) and `narrowed_forget_the_closure_of_a_neighbour_target_in_a_levelled_run`
(the narrowing that is caught) they are the evidence. **Question for the orchestrator:** does this meet F20 item 5 ("its declaration is widened with a conformance case"), read as "no widening is needed, shown by these cases"? If the ruling is that
a widened declaration must exist, the worker needs to know which row is to be added, because none is read that is not declared. No ruling was found in `rulings.md`; none is assumed.

**The extra `geom.planar` findings (+10 before, +42 after the move on the mini fixture; +274 / +658 on the full deck) are not removed.** They are quads at 1.0 to 3.0 times the threshold whose ratio `dev / sqrt(area)` grows when a
layer boundary makes the quad thinner (15.1). The deviation itself (2e-7 to 1e-6 cm) comes from the planarity of the shifted or nested caps, which belongs to `mesh.preserve_volume` and the shift (not this task's files:
`sm-scheme-sweep` places the layers, not the node positions of a curved lateral face). Changing the layer heights to avoid them would mean ignoring a mark that the conformity needs. The criterion of
`the_levelled_mini_beavrs_mesh_is_valid_at_least_as_well_as_without_the_option` is not edited and stays red; the END TEST of LAYERS therefore does not pass, and the step is reported `blocked`. Every other part of the END TEST passes
(slanted wedges 0, conformal, volumes against CAD, 1 and N threads, option off hashes unchanged). **Question for the orchestrator (not a change):** either the planarity of the lateral quads is fixed at its source
(a task on the shift or preserve move that makes the deviation of a quad independent of its height), or the criterion is argued on its merits: "at least as well" counted over the total of findings penalises a mesh that
is better in every other metric (non-orthogonality 308,329 to 210 failing faces; determinant 103,422 to 9,372) for 10 marginal quads in 37,801.
