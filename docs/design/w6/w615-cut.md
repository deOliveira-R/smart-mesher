# W6-15 PROTOB: cut the non-planar cells into tetrahedra and pyramids for tracking

Status: measurement, no crate and no contract changed (ruling F27). Harness and runners: `docs/design/w6/w615-cut/`.
Nothing here is a criterion change: `graze_accept.rs` stays a red gate, `GRAZE_COS`, `planarity_tol`, the validator planarity and
the quality profile are untouched, the BEAVRS mini test is not edited.

## VERDICT

1. **Zero failures: NO.** The cut removes the warp defect, and leaves a smaller set of failures that an ordinary tetrahedral mesh also has.
2. **The warp defect is gone.** Far from every edge of the traced mesh the cut tracker has 0 hard failures; the uncut tracker has 621
   to 707 of them on the slanted block and 2,596 on the mini mesh. Lost lines: slanted block 704 to 13, 703 to 14, 797 to 9 (delta 0.02,
   0.05, 0.2); mini mesh 24,502 to 118 of 459,600. Every `graze_accept.rs` line and every one of the 1,752 `graze.rs` probe lines (per delta) is traced
   with 0 lost on the cut mesh at all three deltas (see 1.3).
3. **What is left is ordinary tetrahedral-mesh behaviour, not the warp.** All 44, 46, 42 slanted and all 274 mini hard failures of the
   cut mesh are within 1e-6 of an edge of the cut mesh (`hard_far 0`); the plain-tet control (a Kuhn-split grid, which has no warped face at all) fails the same
   families the same way (bisector lines 61/2,100 and starts 138/2,100 lost at jitter 0, 85 and 237 at jitter 0.1; tilt 1e-9 chord sums off in 1 to 10 percent of lines)
   with the same error size (2e-6). The flat same-star control (`Mode::All` at delta 0, a plain tet mesh with the same vertex star) reproduces only
   the tilt +-1e-6 kind (8 lost lines); it does NOT reproduce the bisector and tilt 1e-9 kinds, so for those two kinds the control
   that reproduces them is the Kuhn mesh, whose lines are not geometrically the same lines (section 6).
4. **What the cut does NOT fix, and what it makes worse.**
   - Lines through the middle of the cut cell near an edge: the first lost line of the cut is a bisector start 1e-6 off the face plane (1.4e-6 from an edge), which crosses one face and then reports `NoCellContainsPoint` (section 1.5).
   - Zero-length step pairs go up (mini: 79,648 lines with a run of 2 or more exact zero steps in the cut against 18,957 uncut; slanted: 201 against 152), but
     the longest run is 17 (mini) and 6 (slanted) in the cut, against a 100,000-step ping-pong in the uncut tracker.
   - Sequence comparisons against the reference are noisy on the mini mesh and not discriminating (section 2.3).
5. Cost: see section 3. Steps 1.99 times, tracker memory 1.68 times, cells 1.86 times; time per ray is OPEN (the c3 job never started).
6. A real change is feasible inside the tracker build; it touches the state and therefore the C ABI (section 4). It would not make the grazing gate green by itself: the
   remaining near-edge failures would need their own rule, as they do on any tet mesh.

## 0. What was built

`cut.rs` (the cut, the independent reference, the verdicts), `slanted.rs` (the slanted block of `warped_wedges.rs` at delta 0, 0.02, 0.05, 0.2 and the controls),
`mini.rs` (the mini BEAVRS mesh), `run-slanted.sh`, `run-mini.sh`. The runners copy the files into the test tree of the **cloud checkout only**
(`sm-rt/tests/it` and `sm-mesher/tests/it`; for `sm-mesher` they also add `sm-rt`, `sm-rt-api` as dev-dependencies there); no file of any crate is in the commit.

**The cut.** A face is *fanned* if the tracker would treat it as non-planar (more than 3 vertices and `dev > planarity_tol * diam` with the tracker's own
measure, copied as `tracker_nonplanar`). Each fanned face gets ONE apex vertex (`sm_mesh_api::face_apex`, the vertex mean) shared by both neighbours.
A cell with a fanned face is cut about its centroid `g`: a triangle face gives one tetrahedron, a fanned n-gon n tetrahedra `(a_i, a_i+1, apex, g)`; a
planar quad of a cut cell stays whole and becomes one pyramid `(quad, g)` (the flat-quad decision: the pyramid is planar-faced, so no new fan is created
and no extra vertex or face is paid; tested, the cut tracker has `faceted 0`). A cell with no fanned face is rebuilt as the same polyhedron. `parent[new cell] = original cell`;
classes are copied. Pieces are built outward, with `ReferenceBuilder`, which matches faces by sorted vertex set.

**Conformity check** (how "conforming triangles" was checked): (a) one apex per face, so both sides carry the same triangles by construction; (b) the builder matches
faces by sorted vertex set and the tracker build refuses non-conformal faces (it built); (c) counts: faces shared by two parents 16 of 96 (slanted, delta 0.02), and on the
mini mesh one-cell faces want 48,227 got 48,227, faces between two parents want 2,771,882 got 2,771,882 (job `20261221-205411-w615-protob-mini-colab3`); (d) the cut tracker has
`faceted 0` (every face exact), all pieces positive (0 non-positive), volume error 1e-16 (slanted) and 3.7e-14 (mini).

**The reference** is independent of the tracker and of the rule under test: `Surf` holds the fan triangles of every face of the ORIGINAL mesh (grid walk on large meshes,
tested equal to the brute-force scan on 7,000 lines, and on 40 lines over all 2,546,506 faces of the mini mesh), Moller-Trumbore, sorted crossings; the parent of each interval is
the candidate cell whose fan winding number at the midpoint is 1. Lines lying in a fan triangle plane within 1e-9 are marked `in_surface`: the reference is ambiguous there by
construction, and those lines are counted apart (`fail_ambiguous`), never dropped.

**Harness copies.** The files `graze_accept.rs`, `graze.rs`, `rv_graze.rs` are not copied into this folder; their lines are rebuilt in `slanted.rs cases()` (slanted)
and `mini.rs cases_mini` (mini): the accept cases A, B, B', in-mean-plane, C starts; the `graze.rs` probe (24 angles x 3 tilts x 6 offsets = 432 lines, plus the apex
starts); the `rv_graze.rs` families (along each spoke, from the spoke midpoint, apex tilts +-1e-9, +-1e-6, +-1e-2, bisectors off 1e-6, -1e-6, 1e-12, the normal control; each as a line
and as a start, both directions). Difference to `graze.rs`: the apex start tolerance is 1e-9 here, 1e-12 there. The slanted probe count is 1,752 per delta (1,728 lines + 24 apex starts); the audit
quotes 598 lost of 1,728 at delta 0.02: this run has 598 at 0.02 and 666 at 0.2 (the audit: 655 of 1,728; the difference is the apex starts and the 1e-9 start tolerance).

Named tolerances of the harness (none is a tracker tolerance; each is a resolution of the comparison and is reported next to its split):
`PIECE` = 1e-6 (pieces of this length or less are dropped from both sequences before comparing), `DEEP` = 1e-6 and `NEAR` = 1e-6 (names of the splits `seq_shallow/seq_deep`,
`hard_near_edge/hard_far`; the decade histograms are given beside so the split is not hiding behind its threshold), `POS_TOL` = `SUM_TOL` = 1e-9, the in-surface test 1e-9 (distance) and
1e-6 (cosine), the dedup of crossings 1e-9, `EDGE_CAP` = 1e-3 (edge distances above it are reported as infinite), and for the mini mesh
a position tolerance `max(1e-9, 256 (k+1) eps R, 1e-9 * bbox diagonal)`: the first two are the bound of the w613 mini test, the third is the tracker's own planarity
tolerance (a face it calls planar is tracked flat, the reference fans it).

## 1. The slanted block (job `20261221-205417-w615-protob-slanted4`, Colab, 6 tests passed)

Command: `job submit --profile smart-mesh --backend colab --high-mem --retry --time-cap 30 --worktree . --name w615-protob-slanted4 -- 'bash docs/design/w6/w615-cut/run-slanted.sh'`.
Numbers from `out/rows.txt` of that one job. (Earlier jobs `...-slanted2` and `...-slanted3` ran before the decade histograms; not quoted. A local macOS run differs by one lost line at delta 0.02; not quoted.)

### 1.1 The cut mesh is sound
Delta 0.02: 4 cells to 44 (40 tetrahedra, 4 pyramids), 96 faces, 8 new vertices, faceted faces 0, non-positive pieces 0, volume error 1.1e-16; 16 faces between two parents. At delta 0 the
`NonPlanar` cut cuts nothing (all faces are planar); the `all` mode (every face with more than 3 vertices fanned) gives 56 tetrahedra, 12 new vertices.

### 1.2 Whole set (2,496 lines per mesh: accept, probe, rv families), uncut / cut / `all`

| mesh, mode | lost | sum_off | zero pairs | longest zero run | max sum error | hard far from every edge | hard within 1e-6 of an edge |
|---|---|---|---|---|---|---|---|
| delta 0, uncut (= cut) | 0 | 0 | 0 | 1 | 8.9e-16 | 0 | 0 |
| delta 0, `all` (plain tets, same star) | 8 | 0 | 402 | 5 | 8.4e-10 | 0 | 8 |
| delta 0.02, uncut | 704 | 0 | 152 | 100,000 | 8.9e-16 | 621 | 83 |
| delta 0.02, cut | 13 | 31 | 201 | 6 | 3.0e-6 | 0 | 44 |
| delta 0.05, uncut | 703 | 0 | 262 | 100,000 | 8.9e-16 | 635 | 68 |
| delta 0.05, cut | 14 | 32 | 176 | 6 | 3.0e-6 | 0 | 46 |
| delta 0.2, uncut | 797 | 0 | 246 | 100,000 | 4.4e-16 | 707 | 90 |
| delta 0.2, cut | 9 | 33 | 228 | 6 | 3.1e-6 | 0 | 42 |

"zero pairs" = lines with a run of 2 or more exact zero-length steps; 100,000 is the step cap of the harness (a ping-pong). Hard failure = lost, chord sum off by more than 1e-9, a repeated-parent
or count mismatch with a clear reference; the full list of fields is in `rows.txt`. Uncut hard failures by distance to the nearest edge (decades <1e-9, <1e-8, ... >=1e-3) at delta 0.02:
[56, 2, 9, 16, 5, 22, 181, 413]: most are far from any edge (the warp). Cut: [28, 2, 0, 14, 0, 0, 0, 0], max 4.5e-7.

### 1.3 Per kind, delta 0.02 (kinds with any failure; n per row in brackets)

| kind | uncut | cut | `all` at delta 0.02 |
|---|---|---|---|
| accept A, B, B', in-plane, C starts (4 or 8 each, three deltas) | lost 1, 2, 2, 4, 0 | 0 | 0 |
| probe (18 rows x 96 lines, + 24 apex starts) | lost 598 in 18 rows and 1 apex start | 0 lost, 4 sums off (tilt 1e-9: 3 + 1) | same |
| rv along spoke line [32] / start [32] | lost 7 / 8 | 0 / 0 | 0 / 0 |
| rv spoke from midpoint line / start | lost 6 / 11 | 0 / 0 | 0 / 0 |
| rv apex tilt +-1e-6 line | lost 9 and 9 | lost 1 (tilt +1e-6) | lost 1 |
| rv apex tilt +-1e-6 start | lost 4 and 11 | 0 | 0 |
| rv apex tilt +-1e-9 line | lost 7 and 7 | sum_off 16 (tilt +1e-9) | same |
| rv apex tilt +-1e-9 start | lost 4 and 14 | sum_off 7 | same |
| rv bisector off 1e-6 line [32] | 0 | lost 3 | lost 3 |
| rv bisector off 1e-6 start [32] | 0 | lost 9, sum_off 4 (13 hard) | same |

Reading: the cut turns 598 lost probe lines into 0 and every accept line into 0, but it introduces failures in two kinds the uncut tracker did not fail on (bisector 1e-6, and tilt 1e-9 as chord sums),
both within 1e-6 of an edge of the cut mesh. Delta 0 `all` loses 4 + 4 lines in the tilt +-1e-6 kind only.

### 1.4 Control: an ordinary tetrahedral mesh with no warped face
Kuhn-split 6x6x4 grid (864 tets), jitter 0 and 0.1, lines along its own edges with the same `rv_graze.rs` families and a bisector family (in the face plane aimed at the middle of an edge, offsets 1e-6, -1e-6, 1e-12),
2,100 lines per kind: jitter 0: bisector 1e-6 line lost 61, start lost 138 (+12 sums off), bisector -1e-6 line lost 13, tilt +-1e-6 lines lost 12 each, tilt +-1e-9 sums off 200 / 214 (lines) and 120 / 118 (starts);
jitter 0.1: bisector 1e-6 line lost 85, start lost 237 (+13 sums off), bisector -1e-6 line lost 74, tilt 1e-9 sums off 13 to 22. Totals: 42,000 lines per jitter, lost 236 and 396, max sum error 2.2e-6. At jitter 0.1, 25 start lines
1e-6 off a face plane fail farther than 1e-6 from an edge (hard far 25): the plain tet mesh itself has failures that the cut does not.

### 1.5 First failing line of each kind (cut), and the mechanism
- lost: slanted block, delta 0.02, face 0, `rv bisector off 1e-6 start`: after 2 steps, `NoCellContainsPoint`; the last crossing is face 2, 1.4e-6 from an edge, the line crosses the face at a
  cosine of 0.70 (not a graze of that face). The start sits 1e-6 off the face plane of the apex; the crossing lands within 1.4e-6 of an edge and the next tetrahedron's containment test does not accept the point
  (I did not step through the containment test; that it is a point-location failure near an edge is inferred from the position, the cause `NoCellContainsPoint`, and the same class in the control). 22 of the 22 lost lines printed for delta 0.02 and 0.2 by `w615_lost_anatomy` have the last crossing within 1.6e-6 of an edge and cause `NoCellContainsPoint`.
- sum_off: `delta 0.02 cut face 0 probe tilt 1e-9 off 0`: tracker pieces `[(3, 0, 1.39316), (0, 1.39316, 2.81446)]` against the reference `[(3, ..., 1.39316), (0, 1.39316, 2.10381), (1, 2.10381, 2.81446)]`: the line is 7e-12 off the plane through the
  apex; the tracker keeps parent 0 for the last 0.71 of the chord where the reference enters parent 1, and the chord sum is off by about 2e-9 (the size of the tilt).
- uncut first hard: `delta 0.02 uncut face 0 accept B' -1e-3 off`: lost, 1 repeated step; at delta 0.05 and 0.2 `accept A apex tilt 1e-3`: lost, 99,994 to 99,996 zero-length steps (ping-pong).

## 2. The mini BEAVRS mesh (job `20261221-205411-w615-protob-mini-colab3`, Colab, 946 s, `W615_ROUNDS=0`)

Command: `job submit --profile smart-mesh --backend colab --high-mem --retry --time-cap 120 --env W615_ROUNDS=0 --worktree . --name w615-protob-mini-colab3 -- 'bash docs/design/w6/w615-cut/run-mini.sh'`.
Deck: `crates/sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3` (public), meshed as in w613's `mini.rs` (`SIZING`, prism, `preserve_volume`).

### 2.1 Mesh and cut
2,546,506 faces, 1,008,957 cells; faces non-planar for the tracker's own measure at 1e-9: 91,201 (the validator at 1e-6 counts 37,801; two different measures and tolerances); uncut tracker: 91,201 faceted, 929,598 convex cells.
Cut: 79,359 cells cut, 888,326 tetrahedra, 55,675 pyramids, 1,873,599 cells in all, 170,560 new vertices, 0 non-positive pieces, volume error 3.7e-14; cut tracker faces 4,263,948, faceted 0, convex cells 1,873,599 of 1,873,599. Conformity counts in section 0.

### 2.2 Seeded generic rays (the generator and seed of w613 `mini.rs`)
7,040 intervals (0 ambiguous): uncut lost 0, over the bound 0, max chord-sum error 1.6e-13, 869,986 steps; cut lost 0, over the bound 0, max error 2.5e-13, 1,733,128 steps (1.99 times the steps).
The face list is the tracker's own (1e-9, interior), so the rays differ from w613's.

### 2.3 Grazing lines through the apex of 2,000 formerly warped faces (every 45th of 91,201), 459,600 lines
Families as in section 0. Named reduction: the `graze.rs` probe (432 lines + 6 starts) only on every tenth picked face (200 faces), all other families on all 2,000 faces.

| | uncut | cut |
|---|---|---|
| lost | 24,502 | 118 |
| sum_off | 5 | 156 |
| hard failures | 24,507 | 274 |
| hard, within 1e-6 of an edge / far from every edge | 21,911 / 2,596 | 274 / 0 |
| hard by edge distance (decades <1e-9 ... >=1e-3) | [10988, 6721, 2211, 1991, 2121, 443, 32, 0] | [215, 17, 6, 36, 0, 0, 0, 0] |
| lines with a run of 2 or more exact zero steps; longest run | 18,957; 100,000 | 79,648; 17 |
| max chord-sum error | 9.2e-7 | 6.6e-6 |

Failures of the cut by kind (lost / sum_off): rv apex tilt +-1e-9 lines 26/37 and 36/27, starts 0/2 and 24/26; rv bisector off 1e-6 start 23/47; rv along spoke 2/4 and 2/5; rv spoke from midpoint 2/5 and 3/3; all others 0.
All 118 lost and 274 hard lines of the cut are within 1e-6 of an edge of the cut mesh. The first hard line of the cut: `face 44788 rv apex tilt 1e-9 line`, chord sum off, 1 zero step.

Sequence comparison (parent order and boundary positions against the reference): counts are large and are NOT discriminating on this mesh: `fail_clear` (clear reference) 39,743 uncut / 22,967 cut, `fail_ambiguous` 35,996 / 51,419 (reference
in-surface or unresolved, 210,721 / 232,992 lines lie in a fan plane). The cut's sequence mismatches are all shallow: the deepest misassigned sample is 4.8e-5 from the surface (uncut: 3.5e-2, and 175 samples deeper than 1e-3). But kinds where the uncut tracker
is fine (apex tilt +-1e-2, 2,957 of 16,000 lines) show the same counts in uncut and cut, so part of the noise is the reference comparison (faces the tracker calls planar within 1e-9 times the diagonal against the reference's fan; thin cells), not the tracker. I did not
resolve them, and the position excess goes as high as 0.74 on the cut. Conclusion drawn only from lost, sum_off, zero runs and hard failures, not from the sequence counts.

## 3. Cost (F8)

**Time per ray: OPEN.** The c3-standard-8 job (`20261221-210133-w615-protob-mini5`, 3 or more interleaved rounds, one thread) waited more than one hour in the Compute Engine queue
(other agents' c3-highcpu-22 jobs ahead; 2 c3 CPUs free of the 8 needed) and was cancelled by me without starting. Timings are only valid on c3-standard-8 and no Colab or laptop time is quoted.
The stage of `mini.rs` that measures it (`W615_ROUNDS`, default 5, uncut and cut interleaved on the generic ray set) did run to completion nowhere yet: the `W615_ROUNDS=0` Colab job skips it, so that code has never executed.

Machine-independent numbers (job `20261221-205411-w615-protob-mini-colab3`, the same 7,040 generic intervals):

| | uncut | cut | ratio |
|---|---|---|---|
| steps on the generic rays | 869,986 | 1,733,128 | 1.99 |
| cells | 1,008,957 | 1,873,599 (888,326 tetrahedra, 55,675 pyramids, 929,598 uncut cells kept) | 1.86 |
| cells cut | 0 | 79,359 (7.9 percent of cells; 91,201 fanned faces) | |
| faces | 2,546,506 | 4,263,948 | 1.67 |
| vertices added | | 170,560 | |
| tracker memory | 380,865,558 bytes | 640,206,494 bytes | 1.68 |

Steps double; whether the time per ray doubles depends on the cost per step (the cut cells are convex fast-path cells, the uncut warped cells go through the fan and the graze guard), which is what the open c3 measurement is for.

## 4. Design of the real change (not implemented)

- Where: inside the tracker build (`core.rs derive`), a pass after the faces are classed: for every cell with a fanned face, add the pieces (apex per fanned face, centre per cell), keep a parent-to-pieces CSR and a piece-to-parent array.
  The mesh the user gave is never changed; the pieces exist only in the tracker. The tracker then has only planar faces and tetrahedra and pyramids: the convex fast path everywhere and the fan/graze machinery (`graze.rs`) would only remain for the faces
  that were not cut.
- State: the walk is a tetrahedron-to-tetrahedron walk inside the parent. `TrackState` is `#[non_exhaustive]` (`pos, dir, cell, region, entered_via, levels`) and the C ABI `SmrtState` carries `cell, region, entered_via, n_levels, level[8]`. Either the state
  carries the piece (a new field, which changes the C struct and its documentation), or the piece is re-found from the position at each call (a point-in-piece search, ambiguous at vertices and edges, which is where the failures are): the first is the
  sound choice and it is a contract change, so under the rules it is a `blocked_on_api` request, not made here.
- Events: a piece-to-piece step inside one parent must be folded into the step that ends at a parent face: `StepResult.cell` stays the parent id, `dist` the sum, `StepEnd::CellFace{face, to}` only for faces of the original mesh (`entered_via` stays a public `FaceId`,
  piece ids never leak as `CellId`). Cost: each step becomes a short loop (section 3).
- Other sites: `init_state`/`locate` (parent from the BVH, then the piece), `cell_count`, the BVH over cells, tallies (chord sums are unchanged), `sm-rt-capi` (the state struct).
- What it does not do: it does not touch the vertex and edge neighbourhoods, where an ordinary tet tracker fails too (sections 1.4 and 1.5). The even spread of apex positions stays off (F27).

## 5. Harness rule changes (each forced by a case, with before and after)

| change | forcing case | before / after |
|---|---|---|
| in-surface split and early return for lines lying in a fan plane (instead of a Moller-Trumbore hit) | lines in the mean plane gave garbage hits | those lines are counted apart (`in_surface`, `fail_ambiguous`), none dropped |
| reference parent by winding number at the midpoint, touching hits merged, instead of comparing positions only | false sequence mismatches on tangent touches | merged equal neighbours |
| pieces of 1e-9 or less compared, then filter `PIECE` 1e-6 | huge `seq_count` | `seq_count` 579 to 74 (slanted, delta 0.02, cut) |
| zero-length-step pairs taken out of the hard count and reported on their own | 232 hard failures were mostly runs of zero steps that end | hard 232 to 44; zero pairs reported with the longest run (cut 6, uncut 100,000) |
| added `sum_err`, `mis_depth`, edge distance, decade histograms | a binary 1e-6 split hides what sits at 1e-6 (the bisector offset) | histograms in section 1.2 and 2.3 |
| `Surf` grid, `EdgeIdx` | the mini grazing stage did not finish in 2 hours with the brute-force scan (job `20261221-185255-w615-protob-mini-colab2`, cancelled at the cap) | grid equals brute force (tests `w615_grid_matches_brute`, `w615_edge_index_matches_brute`, 40 lines on the real mesh); stage 730 s |
| position tolerance of the mini run: floor 1e-9 times the diagonal | the tracker calls faces planar up to that, the reference fans them | `seq_pos` 1e-9-strict count printed beside (`seq_pos_at_1e-9` 146,478 cut / 145,380 uncut); pass/fail uses the floor |
| control mesh jitter 0.3 replaced by 0.1 | `InconsistentOrientation` building the Kuhn mesh | n/a |

No count was reduced by dropping lines: `skipped 0` in every row except where the interval could not be built.

## 6. Not covered

- Mini: the `graze.rs` probe family only on every tenth picked face; 2,000 of 91,201 faces; lines through apexes only (no random edge-vertex lines).
- The sequence reference is ambiguous for lines in a fan plane (about half of the mini lines) and unresolved reference lines are not judged; near-parallel fan triangles only partly; the 1e-9 sum tolerance equals the 1e-9 tilt, so the tilt 1e-9 sum counts are on the edge of the resolution.
- The Kuhn control uses lines along its own edges; they are not the same lines as the slanted block's, so the comparison per kind is of class and rate, not line by line. The flat same-star control does not reproduce two kinds (bisector, tilt 1e-9).
- Starts inside a cell and the interaction with levels (universes), multi-region meshes, and the BVH locate on the cut mesh were not run; `init_state` was used on the cut tracker only.
- Only public decks.

## 7. Pins and rows

No crate is edited, so no crate pin moved and `tools/cloud/run.sh crates` was not run. No row of `tools/platform/expected.txt`, `docs/design/w6/census-base.txt`, `tools/intake/manifest.json` or `tools/ci/onethread.txt` is expected to move (no new crate test).

## 8. Jobs

| job | what |
|---|---|
| `20261221-205417-w615-protob-slanted4` (Colab) | all slanted numbers |
| `20261221-205411-w615-protob-mini-colab3` (Colab) | mini correctness numbers |
| `20261221-210133-w615-protob-mini5` (c3-standard-8) | time per ray: never started, cancelled after more than 1 hour in the queue |
| `20261221-185255-w615-protob-mini-colab2` (Colab) | stage of the grazing lines without grid: cancelled at the cap, no numbers quoted |
