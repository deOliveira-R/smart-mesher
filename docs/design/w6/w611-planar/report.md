# W6-11 PLANAR: where the `geom.planar` findings come from, and the move that no longer adds any

Base `96d2d3e3`. Commits: `9994c49c` (harness and tests, red before the fix), `86b460c6` (the fix), then the harness extension and docs. Public decks only: the full BEAVRS assembly of the corpus and the fixture `ref_beavrs_mini3x3`.

## Result

| | mini fixture (371 volumes, 1,008,957 wedges) | full deck (12,043 volumes, 30,639,096 wedges) |
|---|---|---|
| findings at 1e-6 before the move | 37,801 | 910,824 |
| after the move, W6-10 | 50,367 (12,566 new) | 1,306,402 (395,578 new) |
| after the move, now | 37,801 (0 new, same faces) | 910,824 (0 new, same faces) |
| worst volume against CAD | 3.777e-12 | 3.590e-12 |
| cells with a volume <= 0 after the move | 0 | 0 |

The red gate `beavrs_sweep::the_mini_beavrs_mesh_is_valid_at_the_default_planarity` still fails, as it must: `before the move: false 37801`. Its two counts now are 37,801 and 37,801 (W6-10: 37,801 and 50,367). It was not edited.

## Part 1: classification (jobs `20261218-080211-w611-planar-mini-old`, `20261218-080220-w611-planar-full-old`, old move, c3d)

Harness: `classify.rs` (copied to `tests/it/w611classify.rs` by `run.sh`). The finding is the measure of `validate_geometry` (dev / sqrt(area) > 1e-6, faces with more than 3 nodes), computed in-process on the mesh as `mesh.run` and `mesh.preserve_volume` leave it; the counts equal W6-10's (910,824 and 1,306,402; 37,801 and 50,367) to the unit. Volume kinds come from the two caps of the model (the module text of `classify.rs`), which agree with the known counts (578 chained, 578 near on the full deck, 18 and 18 on the mini).

**By volume kind (full deck; mini in brackets)**

| kind | volumes | cells | slanted cells | findings before | findings after (old move) |
|---|---|---|---|---|---|
| near (+slit) | 578 [18] | 2,168,782 [82,445] | all [all] | 910,824 [37,801] | 910,824 [37,801] |
| nested | 1,155 [35] | 10,536,757 [297,011] | 0 | 0 | 395,578 [12,566] |
| chained (+slit) | 578 [18] | 985,810 [37,475] | 0 | 0 | 0 |
| none, none+slit | 9,732 [300] | 16,947,747 | 0 | 0 | 0 |

So two causes and no third. Every volume with a finding is one of two kinds, on the full deck exactly as on the mini fixture (no cause that the mini fixture does not show):

1. **Near volumes (all 910,824 findings before the move, and still after).** Every cell of a near volume has a slanted column (the morph of the two caps shifts the nodes gradually, 3.4e-4 cm over the height of the volume), and 578 of 578 near volumes have findings. The quads are between two columns whose slants differ by the shift between them, so their four nodes are not coplanar. 800,544 are quads that are slanted before the move and not touched by it ("shifted"); 110,280 are slanted quads that the move also touches ("both": walls of circles inside the near volumes, nodes moved by it). All stay in the same faces after the move. Size of the measure (before the move): 1e-6..1e-5: 605,200, 1e-5..1e-4: 264,112, 1e-4..1e-3: 41,512, above 1e-3: none. The move changes the measure of the 110,280 "both" faces slightly (1,038 faces cross a decade each way: 30,887 / 77,393 / 2,000 before, 29,849 / 78,431 / 2,000 after) and adds no face.
2. **Nested volumes (all 395,578 faces that the old move added).** A volume whose one cap is a finer partition of the other (owners seen: Zircaloy 4, Helium, Fuel 1.6%, Water SPN, Borated Water) is swept from the fine cap and its coarse cap is a set copy. The pellet's circle at the plane of the fine cap is moved; the columns of the nested volume above it were not, so the quad between a moved column and an unmoved neighbour is non-planar. All vertical before the move ("moved" kind, none slanted). 1,155 volumes (all nested volumes, 0 findings before); per volume 118 to 496 on the mini fixture. Size after the move: 1e-6..1e-5: 14,676, 1e-5..1e-4: 208,366, 1e-4..1e-3: 172,536, none above 1e-3 (full deck). The measure stays below 1e-3: one column of the quad is displaced by up to the equal-area shift of its circle (1.3 % of the radius at 16 nodes), its neighbour is not.

Faces found before and after: all 910,824 before-findings are found after (the same faces); 395,578 are found after only.

**The ten worst owners of W6-10 (3,526 to 3,528 findings each)**: Volume#12657, #12695, #12771, #12809 (3,528), #12011, #12049, #12087, #12125, #12733 (3,527), #397 (3,526) and the rest of the top 40: all `Borated Water`, kind near+slit, 7,128 wedges each, all slanted, 3,001 to 3,003 "shifted" and 525 "both" quads. They are copies of one piece (the mini fixture's Volume#401 and #1137 have the same kind, material and 7,128 wedges, 3,522 findings). They are among the largest near volumes, not a different cause; the next group has 5,940 cells and 3,231 to 3,237 findings (499 "both"). Findings per near volume: 18 on the mini fixture are 1,326 to 3,522.

Not found: no finding in a chained, a `none` or a `none+slit` volume, and none on a face that is not a wall quad.

## Part 2: the move

**Cause.** `mesh.preserve_volume` moves the nodes of the selected cylinder faces and their circles. The ring that a nested cap cuts into a coarser cap bounds a cylinder on one side of its plane only; the column above it in the nested volume (and the same ring in every cap of the stack above) is interior or on a cap and was left, so the quads between a moved column and an unmoved neighbour were slanted.

**Change (`volfit.rs`, `surfaces` only).** After the claims are made, every node that hangs in a column of a claimed node takes the displacement vector of that node. A column continues along the column edges of the cells (wedge corner `i` to `i + 3`, hex corner `i` to `i + 4`, active cells), when the edge is parallel to the circle axis within 0.1 rad, through nodes classified on a volume or on a planar face perpendicular to the axis, and stops at a claimed node. A node on a model edge, a vertex or another wall is not moved and is counted as `blocked` in the report (it would leave its curve); a node reached from two displacements keeps the first, counted in `conflicts`. Both are 0 on the mini fixture (116,329 claimed nodes moved there, and 41,895 hung nodes moved with them: 158,224 moved in all; corrected at the W6-11 combine). The counts are not in the full-deck log (the report is an info string); the full-deck result (0 new findings, volumes within 3.6e-12) shows no effect of either. `curves` and `method: radial` are unchanged. The report gains `hung`, `blocked`, `conflicts`, omitted from the serialised report when 0.

**Why the volumes stay exact.** A moved column node lies in the interior of a volume or on a cap, and moves in the plane of the cap. The boundary of every region that the move is meant to preserve is made of claimed nodes. The cap polygons change only inside their boundary, the lateral boundaries are the claimed cylinders; so no volume changes (volumes by the divergence of the boundary). Measured: every one of 12,043 volumes within 3.590e-12 of CAD (worst Volume#12148), none inverted (the op's own check, and 0 cells with volume <= 0 counted after the move).

**Determinism.** The column graph is built from cells in chunks that are concatenated in order, sorted and deduplicated; the BFS runs from claimed nodes in ascending vertex order; moves are applied in vertex order. 1 and 4 threads give the same geometry hash and findings (test `the_move_of_the_nested_stack_is_the_same_for_one_thread_and_four`, `beavrs_sweep` determinism test). Full-deck geometry hash after the move `c5a4b0ce2e6f4b1f`.

**Cost (full deck, c3d-highmem-8, one run each, not a controlled comparison).** `preserve_volume` 32.6 s (old 28.1 s). Peak resident 35.46 GB (old 35.56 GB); the mesh itself is 29 GB. The column graph is about 1.5 GB transient at 30.6 M cells.

## Tests

| test | what | state |
|---|---|---|
| `planar_move::the_move_adds_no_non_planar_face_on_the_nested_stack` | cylinder between two wide bricks (the circle cut in the caps): 0 non-planar faces before; after the old move 40, now 0; volumes analytic to 1e-9 | red at `9994c49c` (job mini-old), green at `86b460c6` |
| `planar_move::the_move_adds_no_non_planar_face_on_the_mini_beavrs` | face by face: no face is non-planar after the move that was planar before; no cell <= 0; conformal; every volume within 1e-9 of CAD | red (12,566 new) / green (37,801 and 37,801, worst 3.777e-12) |
| `planar_move::the_move_of_the_nested_stack_is_the_same_for_one_thread_and_four` | geometry hash, findings, state hash: 1 thread, 4 threads, twice | green |
| `beavrs_sweep::the_sweepable_mini_beavrs_volumes_mesh_as_wedges_with_their_cad_volumes` | bound tightened (not loosened): the move adds no finding, same total and same codes before and after (was: only `geom.planar` after) | green |

`planar_move::the_move_of_the_nested_stack_is_the_same_for_one_thread_and_four` compares 1 thread with N: it belongs in `tools/ci/onethread.txt` (`sm-mesher` line; the combine edits that file). `the_move_adds_no_non_planar_face_on_the_mini_beavrs` takes about 12 s in release.

## Pins moved inside sm-mesher

None. `beavrs_sweep` counts are unchanged (371 volumes, 0 refused); no hash is asserted by the tests I touched (they print).

## Global rows expected to move

Any row that records the geometry hash of a mesh that goes through `preserve_volume` on a mesh with columns that hang (nested caps). Hash sources I know: the mini BEAVRS mesh (`beavrs_sweep::...deterministic...` asserts equality of runs, not a value), the full deck geometry hash (not pinned). The 17x17 exit hashes `5f5845765a12fe83 c756d7e30cfdff37` are in the downstream job (below).

## Checks

Mini fixture, old move and new move: jobs `20261218-080211-w611-planar-mini-old` (tests red: 12,566 new; nested stack 40 new) and `20261218-082101-w611-planar-mini-new` (tests green, c3d-standard-8, `run.sh mini`). Full deck: `20261218-080220-w611-planar-full-old` and `20261218-084201-w611-planar-full-new` (c3d-highmem-8, `FULLCAP=6000 bash docs/design/w6/w611-planar/run.sh full`, 16 min of run, 35.5 GB peak). `tools/cloud/run.sh crates sm-mesher sm-mesher`: `20261218-095811-w611-planar-crates2` green (fmt, build, tests at N and 1 thread, both clippys; the first run, `20261218-090120-w611-planar-crates`, failed only on fmt and one `useless_format` of the new test file, tests green). `tools/cloud/run.sh downstream`: `20261218-093931-w611-planar-downstream` green (sm-mesher 254 s, sm-cli 353 s: the 17x17 exit hashes `5f5845765a12fe83 c756d7e30cfdff37` are asserted there and unchanged). `RUSTDOCFLAGS=-D warnings cargo doc -p sm-mesher` and `cargo clippy -p sm-mesher --tests -- -D warnings` clean locally.

## Open

- The near volumes: 910,824 findings (mini 37,801), the red gate. Not touched here: the slants come from the morph of the caps, not from the move. A fix must make the columns of a near volume parallel where they share a quad (or move the shift into the layer interior so that the quad stays planar). The measure is below 1e-3 everywhere.
- `blocked` and `conflicts` on the full deck are unmeasured (info string only); the harness could print the report.
- On the near volumes, the move changes the measure of 110,280 faces by small amounts both ways; adding none.
