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
