# W6-15 PROTOB: cut the non-planar cells into tetrahedra and pyramids for tracking

Status: measurement, no crate and no contract changed (ruling F27). Harness and runners: `docs/design/w6/w615-cut/`.
Nothing here is a criterion change: `graze_accept.rs` stays a red gate, `GRAZE_COS`, `planarity_tol`, the validator planarity and
the quality profile are untouched, the BEAVRS mini test is not edited.

## VERDICT

Review rounds 1 and 2 restated items 1 to 3: the first version had not aimed a single line at the new vertex `g` (the centre of a cut cell), its "far from every edge" split was true by construction for the cut mesh (section 1.7), and the claim "the failures are the ordinary tet class" was shown only on the slanted block. Fixed below.

1. **Zero failures: NO.** The cut removes the warp defect, and it ADDS failures on lines that the uncut tracker handles today.
   - Slanted block, g family (3,136 lines per delta; delta 0.02 / 0.05 / 0.2), cut against uncut: `g+1e-6 toward piece vertex` line lost 4 / 1 / 2 against 0; start lost 9 / 7 / 8 against 0, chord sum off 7 / 5 / 9 against 0; `g+1e-9 toward piece vertex` start
     chord sum off 14 / 12 / 8 against 0. Lines with a run of 2 or more exact zero-length steps: 794 / 762 / 814 cut against 88 / 89 / 101 uncut (longest run 6 cut; 100,000 uncut, the ping-pong of the warp).
   - Mini mesh, 411,968 lines of the g family and the random-tilt apex lines through 500 cut cells and 500 formerly warped faces (section 2.4): cut lost 18, chord sum off 187, zero-step lines 111,347 (longest run 17), largest chord-sum error 7.3e-4; uncut lost 5,670, 15 sums off, 8,809 zero-step lines (longest run 100,000).
   - The cut also loses lines at ZERO offset on the mini mesh (not only the offset kinds): `g toward piece vertex` line 1, `g toward edge midpoint` line 1 (section 2.4), `rv along spoke` and `rv spoke from midpoint` 2 / 2 / 2 / 3 (section 2.3).
2. **The warp defect is gone, argued from what discriminates (not from the edge-distance split).**
   (a) Totals, whole line sets (lost, cut against uncut): slanted accept, probe and rv set 13 / 14 / 9 against 704 / 703 / 797 (delta 0.02 / 0.05 / 0.2); slanted g set 13 / 8 / 10 against 161 / 134 / 169; mini grazing 118 against 24,502 (459,600 lines); mini g set 18 against 5,670 (411,968 lines).
   The kinds that cross a warped face (every accept line, the probe, the rv spokes, the apex random tilts 1e-10 and 1e-7, `g toward edge midpoint` and `g toward face centroid` on the slanted block) go to 0 lost in the cut on the slanted block (sections 1.3, 1.6).
   (b) WHERE the loss is, which does not depend on the line set: the distance of the last face crossing before the loss to the nearest edge of the traced mesh (decade bins in 1.6 and 2.4). Cut, slanted block: all 13 / 14 / 9 (accept and rv set) and all 13 / 8 / 10 (g set) lost lines end within 1e-5 of an edge, cause `NoCellContainsPoint`.
   Cut, mini mesh: all 118 (grazing) and all 18 (g set) end within 1e-5 of an edge, cause `RecoveryFailed` (a different cause from the slanted block: the mini rows say `RecoveryFailed`, the slanted rows `NoCellContainsPoint`). Uncut: slanted 693 of 704 / 698 of 703 / 781 of 797 have the last crossing 1e-3 or more from any edge (or none), causes `NoExitFace` and the 100,000-step ping-pong; mini 23,035 of 24,502 (grazing) and 5,312 of 5,670 (g set) likewise, 14,417 and 5,300 of them the step cap.
   (c) The controls (item 3).
3. **What is left is the ordinary tetrahedral-mesh failure class: shown for the slanted block, NOT for the mini mesh.** On the slanted block two controls fail the same g family. The flat same-star control (`Mode::All` at delta 0, a plain tet mesh with the same vertex star and no warp anywhere): lost 11, chord sum off 21 of 3,448 lines, kinds `g+1e-6` and `g+1e-9` (the uncut mesh at delta 0 has 0).
   An ordinary Kuhn tet mesh (6x6x4, 75 interior vertices) with the same g families about each interior vertex, 46,320 lines per jitter: jitter 0 lost 484, sum off 838; jitter 0.1 lost 512, sum off 120; every lost line ends `NoCellContainsPoint` within 1e-5 of an edge.
   The rates per kind agree in order of magnitude (cut at delta 0.02 / Kuhn jitter 0 / Kuhn jitter 0.1: `g+1e-6` start lost 14 / 16 / 21 percent; `g+1e-6` line lost 6 / 6.8 / 3.0 percent; `g+1e-9` start chord sum off 22 / 15 / 3.3 percent).
   On the mini mesh there is NO tet control at its scale: the loss position matches the class (all within 1e-5 of an edge), the cause label does not (`RecoveryFailed`), the chord-sum error 7.3e-4 is about 200 times larger than anything the slanted block and the controls show (about 4e-6), and the cut also loses zero-offset lines. So for the mini mesh the claim is only that the failures are not the warp (item 2); that they are the ordinary tet class is not established.
   What the cut does is MAKE a cell with such vertices out of every cut cell: it adds the failure class to cells where it did not exist. That is a cost of the idea, and it is not zero.
4. **What the cut does not fix, and what it makes worse.** Lines through the middle of a cut cell near an edge (item 1); zero-length step pairs go up (g family: 794 / 762 / 814 against 88 / 89 / 101 lines on the slanted block, 111,347 against 8,809 on the mini mesh; the accept, probe and rv set: 201 against 152, and 79,648 against 18,957 on the mini mesh; a line through a vertex crosses several pieces at a point;
   the Kuhn control has 52 percent of its g lines in this class, the cut 25 percent); the bisector 1e-6 kind of 1.3; and on the mini mesh chord sums off up to 7.3e-4 (section 2.4). Sequence comparisons against the reference are noisy on the mini mesh and not discriminating (section 2.3).
5. Cost: see section 3. Steps 1.99 times, tracker memory 1.68 times, cells 1.86 times; time per ray: 1.016 times (median of 5 interleaved rounds, c3-standard-8, job `20261221-222204-w615-protob-time`), inside the spread of about 4 percent; a second job, `20261221-220306-w615-protob-review-time`, gives 0.984.
6. A real change is feasible inside the tracker build; it touches the state and therefore the C ABI (section 4). On every rebuilt case of the grazing gate (A, B, B', in-plane, C; the gate runs deltas 0.02 and 0.2, the harness also 0.05) the rows show 0 lost and 0 sums off, so no rebuilt gate case stays red in the harness.
   `graze_accept.rs` itself was not run against a cut tracker (none exists in the crate): the gate stays red and the cut is not built. The remaining near-edge failures are on lines the gate does not contain. They need their own rule, as they do on any tet mesh,
   and the cut introduces new near-edge exposure at `g`, where the uncut tracker has none.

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

**Harness files (round 2).** `gfam.rs` (the g family on the slanted block and the Kuhn control) is copied by `run-slanted.sh`; the generators `g_cases`, `apex_cases` are in `cut.rs` and `mini.rs` calls them (stage (e)); the cost stage of `mini.rs` runs right after the generic rays (before the long stages) and `W615_STOP_AFTER_COST=1` stops there.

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

(Read the last two columns with section 1.7: the edge distance is that of the traced mesh, and for the cut it is at most 1e-6 by construction.)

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

(The edge distances of the bisector kinds below are the same split as 1.2; see 1.7.)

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

### 1.6 The g family (added in review round 2): lines through the new vertex g and along the new edges

`g` (the centre of a cut cell, the validator's centroid of the fan polyhedron) is a new interior vertex of the cut mesh; in the uncut mesh it is an open interior point. Lines through it were not measured in the first version.
Generator `g_cases` and `apex_cases` in `cut.rs` (the first version of these lines was the reviewer's; the generator differs in ONE rule decided from geometry before this version was run: `piece vertex toward g`
is generated in one direction, into the cell. The other direction (away from `g`) is, at a vertex of the model's hull, a start leaving the model (24 lost starts per delta in the review, uncut tracker too); at an interior vertex it is an ordinary line leaving the vertex outward. The rule drops all of them, 36 lines and 36 starts per delta on the slanted block, not only the 24: the reviewer's counts for that kind in both directions are in job `20261221-221255-w615-protob-review-lines2` (`piece vertex toward g start`: lost 24 per delta in cut and uncut, 0 elsewhere; line: 0). On the mini mesh the dropped direction is not covered (it is listed in section 6). The rule was decided from the geometry before this version was run; nothing is filtered after the fact):
for each cell of the model (cut at delta 0.02, 0.05, 0.2; at delta 0 every quad is cut by `Mode::All`, the flat same-star control): from `g` toward each vertex of its pieces (including the apexes), the midpoint of each edge of its pieces, the centroid of each face of its pieces,
48 random directions (both signs, line and start); from `g` offset 1e-9 and 1e-6 along a random perpendicular, toward each piece vertex (both signs); from each piece vertex toward `g`; and for the apex of each fanned face: along each spoke with a random perpendicular tilt of 1e-10 and 1e-7
(4 each), toward the `g` of each of its two cells, 16 random directions. Seeds fixed (`0x0615_BEEF...`), 3,136 lines per delta. The reference is the same independent one (sorted crossings of the uncut fan surface).
The harness and its rows run at one thread and N threads in the same way as the rest (the reviewer verified rows identical at 1 and N threads for his version of these lines, job `20261221-221255-w615-protob-review-lines2`).

Command: `job submit --profile smart-mesh --backend colab --high-mem --retry --time-cap 40 --worktree . --name w615-protob-slanted6 -- 'bash docs/design/w6/w615-cut/run-slanted.sh'`, job `20261221-222548-w615-protob-slanted6` (rows `W615|lines|delta X|cut-g|...`, `uncut-g`, `tets-g`; an identical earlier run of the lines is `20261221-222157-w615-protob-slanted5`).
Cells are `lost / chord sum off / lines with a run of 2 or more zero-length steps`, n per kind in the second column:

| kind | n | 0.02 cut | 0.02 uncut | 0.05 cut | 0.05 uncut | 0.2 cut | 0.2 uncut |
|---|---|---|---|---|---|---|---|
| ALL | 3136 | 13/21/794 | 161/0/88 | 8/17/762 | 134/0/89 | 10/18/814 | 169/0/101 |
| apex random dir line | 128 | 0/0/27 | 0/0/0 | 0/0/23 | 1/0/1 | 0/0/37 | 0/0/0 |
| apex random dir start | 128 | 0/0/0 | 0/0/0 | 0/0/5 | 2/0/2 | 0/0/5 | 1/0/1 |
| apex spoke random tilt 1e-10 line | 128 | 0/0/40 | 24/0/11 | 0/0/35 | 20/0/9 | 0/0/37 | 21/0/8 |
| apex spoke random tilt 1e-10 start | 128 | 0/0/19 | 42/0/28 | 0/0/15 | 30/0/20 | 0/0/18 | 26/0/22 |
| apex spoke random tilt 1e-7 line | 128 | 0/0/31 | 23/0/15 | 0/0/23 | 26/0/14 | 0/1/35 | 39/0/30 |
| apex spoke random tilt 1e-7 start | 128 | 0/0/3 | 28/0/25 | 0/0/3 | 37/0/35 | 0/0/9 | 39/0/36 |
| apex toward g line | 16 | 0/0/10 | 0/0/0 | 0/0/3 | 0/0/0 | 0/0/6 | 0/0/0 |
| apex toward g start | 16 | 0/0/6 | 0/0/0 | 0/0/5 | 0/0/0 | 0/0/2 | 0/0/0 |
| g random dir line | 384 | 0/0/193 | 0/0/0 | 0/0/182 | 0/0/0 | 0/0/163 | 0/0/0 |
| g random dir start | 384 | 0/0/12 | 0/0/0 | 0/0/34 | 0/0/0 | 0/0/55 | 0/0/0 |
| g toward edge midpoint line | 200 | 0/0/99 | 11/0/3 | 0/0/93 | 3/0/1 | 0/0/99 | 17/0/2 |
| g toward edge midpoint start | 200 | 0/0/36 | 9/0/2 | 0/0/35 | 4/0/3 | 0/0/37 | 6/0/1 |
| g toward face centroid line | 360 | 0/0/184 | 8/0/0 | 0/0/154 | 0/0/0 | 0/0/164 | 4/0/0 |
| g toward face centroid start | 360 | 0/0/24 | 6/0/0 | 0/0/43 | 4/0/0 | 0/0/56 | 6/0/0 |
| g toward piece vertex line | 64 | 0/0/32 | 3/0/3 | 0/0/29 | 3/0/2 | 0/0/26 | 7/0/0 |
| g toward piece vertex start | 64 | 0/0/15 | 7/0/1 | 0/0/17 | 4/0/2 | 0/0/14 | 3/0/1 |
| g+1e-6 toward piece vertex line | 64 | 4/0/0 | 0/0/0 | 1/0/2 | 0/0/0 | 2/0/3 | 0/0/0 |
| g+1e-6 toward piece vertex start | 64 | 9/7/9 | 0/0/0 | 7/5/10 | 0/0/0 | 8/9/4 | 0/0/0 |
| g+1e-9 toward piece vertex line | 64 | 0/0/2 | 0/0/0 | 0/0/0 | 0/0/0 | 0/0/6 | 0/0/0 |
| g+1e-9 toward piece vertex start | 64 | 0/14/12 | 0/0/0 | 0/12/14 | 0/0/0 | 0/8/10 | 0/0/0 |
| piece vertex toward g line | 32 | 0/0/19 | 0/0/0 | 0/0/17 | 0/0/0 | 0/0/14 | 0/0/0 |
| piece vertex toward g start | 32 | 0/0/21 | 0/0/0 | 0/0/20 | 0/0/0 | 0/0/14 | 0/0/0 |

The same lines on the flat controls (no warped face anywhere):

| kind | n (flat / tets) | delta 0 `all` cut | delta 0 uncut | Kuhn jitter 0 | Kuhn jitter 0.1 |
|---|---|---|---|---|---|
| ALL | 3448 / 46320 | 11/21/1161 | 0/0/26 | 484/838/23958 | 512/120/24355 |
| apex random dir line | 128 / - | 0/0/43 | 0/0/0 | - | - |
| apex random dir start | 128 / - | 0/0/0 | 0/0/0 | - | - |
| apex spoke random tilt 1e-10 line | 128 / - | 0/0/62 | 0/0/0 | - | - |
| apex spoke random tilt 1e-10 start | 128 / - | 0/0/19 | 0/0/0 | - | - |
| apex spoke random tilt 1e-7 line | 128 / - | 0/0/19 | 0/0/0 | - | - |
| apex spoke random tilt 1e-7 start | 128 / - | 0/0/0 | 0/0/0 | - | - |
| apex toward g line | 16 / - | 0/0/12 | 0/0/0 | - | - |
| apex toward g start | 16 / - | 0/0/8 | 0/0/0 | - | - |
| g random dir line | 384 / 7200 | 0/0/202 | 0/0/0 | 0/0/5671 | 0/0/5794 |
| g random dir start | 384 / 7200 | 0/0/70 | 0/0/0 | 0/0/1522 | 0/0/2723 |
| g toward edge midpoint line | 240 / 5400 | 0/0/159 | 0/0/5 | 0/0/4909 | 0/0/4362 |
| g toward edge midpoint start | 240 / 5400 | 0/0/58 | 0/0/5 | 0/0/2885 | 0/0/1995 |
| g toward face centroid line | 448 / 3600 | 0/0/261 | 0/0/0 | 0/0/3210 | 0/0/2951 |
| g toward face centroid start | 448 / 3600 | 0/0/65 | 0/0/0 | 0/0/1568 | 0/0/1312 |
| g toward piece vertex line | 72 / 2100 | 0/0/55 | 0/0/8 | 0/0/1763 | 0/0/1776 |
| g toward piece vertex start | 72 / 2100 | 0/0/27 | 0/0/8 | 0/0/1063 | 0/0/1106 |
| g+1e-6 toward piece vertex line | 72 / 2100 | 6/0/2 | 0/0/0 | 143/112/4 | 63/0/67 |
| g+1e-6 toward piece vertex start | 72 / 2100 | 5/10/9 | 0/0/0 | 341/216/83 | 449/50/402 |
| g+1e-9 toward piece vertex line | 72 / 2100 | 0/0/7 | 0/0/0 | 0/187/23 | 0/0/97 |
| g+1e-9 toward piece vertex start | 72 / 2100 | 0/11/13 | 0/0/0 | 0/323/252 | 0/70/621 |
| piece vertex toward g line | 36 / 660 | 0/0/35 | 0/0/0 | 0/0/570 | 0/0/597 |
| piece vertex toward g start | 36 / 660 | 0/0/35 | 0/0/0 | 0/0/435 | 0/0/552 |


All of the g family on one row (lost / sum off / zero-step lines / longest zero run / max sum error / hard within 1e-6 of an edge): delta 0.02 cut 13 / 21 / 794 / 6 / 3.5e-6 / 34, uncut 161 / 0 / 88 / 100,000 / 4e-16 / 138 (and 23 far);
delta 0.05 cut 8 / 17 / 762 / 6 / 1.8e-6 / 25, uncut 134 / 0 / 89 / 100,000 / 4e-16 / 108 (26 far); delta 0.2 cut 10 / 18 / 814 / 6 / 3.9e-6 / 28, uncut 169 / 0 / 101 / 100,000 / 4e-16 / 147 (22 far); delta 0 `all` 11 / 21 / 1,161 / 5 / 3.8e-6 / 32, uncut 0 / 0 / 26 / 2 / 1.7e-10 / 0;
Kuhn jitter 0 484 / 838 / 23,958 / 5 / 2.3e-6 / 1,322; jitter 0.1 512 / 120 / 24,355 / 7 / 2.2e-6 / 632.

Reading. (1) Kinds that cross a warped face (apex random tilts, g toward edge midpoints and face centroids, the probe of 1.3): the uncut tracker loses 3 to 42 of each 128 to 360 lines; the cut loses none. This is the warp, and it is gone.
(2) Kinds with an offset or start of 1e-9 to 1e-6 next to `g`: the cut loses lines that the uncut tracker handles with 0 failures (the uncut `g` is an open interior point of a cell). The flat same-star control and the Kuhn control lose the same kinds at the same order of rate:
this is the ordinary tet-vertex class. (3) The fraction of lines through `g` that have a run of zero-length steps is 25 percent in the cut (794 of 3,136), 2.8 percent in the uncut mesh (88 of 3,136): a line through a vertex crosses several pieces at one point; the Kuhn control has 52 percent (23,958 of 46,320), so the cut is no worse than a tet mesh here.

Anatomy of the lost lines (`W615|g-anat|lost summary|...` in the same job; rerun with the anatomy built into every row set in job `20261222-001511-w615-protob-slanted7`, same counts, rows `W615|lost anatomy|...`: cut, causes `NoCellContainsPoint` only; uncut g set causes `NoExitFace` 82 / 53 / 72 and the step cap 79 / 81 / 96 with 117 / 116 / 125 of 161 / 134 / 169 last crossings 1e-3 or more from any edge; accept, probe and rv set uncut 693 of 704 / 698 of 703 / 781 of 797, cut [0,0,0,6,7] / [0,0,0,4,10] / [0,0,0,4,5], all within 1e-5 of an edge): causes and the distance of the LAST crossing to the nearest edge of the traced mesh, decade bins `<1e-9, <1e-8, <1e-7, <1e-6, <1e-5, <1e-4, <1e-3, <1e-2, >=1e-2`:
delta 0 `all` [0,0,0,9,2,0,0,0,0] (11 lost, all `NoCellContainsPoint`), delta 0.02 [0,0,0,9,4,0,0,0,0] (13), delta 0.05 [0,0,0,4,4,0,0,0,0] (8), delta 0.2 [0,0,0,8,2,0,0,0,0] (10);
Kuhn jitter 0 [2,2,70,388,22,0,0,0,0] (484, all `NoCellContainsPoint`), jitter 0.1 [0,1,30,453,28,0,0,0,0] (512). Both end at an edge, at the scale of the offset (1e-6) of the line that was aimed there. First failing line of the g family, cut, delta 0.02 (`W615|first hard|delta 0.02|cut-g`):
`parent 0 g+1e-6 toward piece vertex start`, o = [0.0033340525150512934, 0.6666662613696919, 0.49999943563130966], d = [0.019996, -0.799840, 0.599880]: lost after 4 steps, `NoCellContainsPoint`, last crossing 3.2e-7 from an edge.
First failing line of the flat control (delta 0 `all`, job `...slanted6`): `parent 0 g+1e-9 toward piece vertex start`, o = [-5.539579965255727e-10, 0.6666666671661935, 0.49999999933396444], d = [0, -0.8, -0.6]: chord sum off 4.2e-9 (the line is 1e-9 off `g`), 3 zero steps in a row; the row with its pieces is in `rows.txt` of the job.

### 1.7 What the "far from every edge" split does and does not show (correction of the first version)

The columns `hard within 1e-6 of an edge` and `hard far from every edge` of 1.2 and 2.3 are the distance of the traced segment to the nearest edge of the TRACED mesh. In the cut mesh the apex is a vertex and the spokes are edges, and every line of the accept, probe and rv families
passes through the apex or within 1e-6 of it (the bisector): its edge distance is at most 1e-6 BY CONSTRUCTION. In the uncut mesh the same lines have no edge there (the apex is not a vertex), so the same lines get a large or infinite distance (`accept in the mean plane ... edge distance inf`).
The two columns measure different things, and `hard_far = 0` for the cut is mostly a property of the line set, not a result about the tracker. The verdict therefore does not rest on it. What discriminates, and what the verdict uses: the lost and chord-sum counts per kind (1.3, 1.6), the position and cause of
the loss (the anatomy above: last crossing within 1e-5 of an edge, `NoCellContainsPoint`), the zero-run lengths (6 against 100,000), and the controls (1.4, 1.6), which have their own mesh edges and fail the same near-edge kinds. In the g family `hard far` is 0 for the cut and 23 / 26 / 22 for the uncut, again the same effect.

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
| hard, within 1e-6 of an edge / far from every edge (by construction for the cut, section 1.7) | 21,911 / 2,596 | 274 / 0 |
| hard by edge distance (decades <1e-9 ... >=1e-3) | [10988, 6721, 2211, 1991, 2121, 443, 32, 0] | [215, 17, 6, 36, 0, 0, 0, 0] |
| lines with a run of 2 or more exact zero steps; longest run | 18,957; 100,000 | 79,648; 17 |
| max chord-sum error | 9.2e-7 | 6.6e-6 |

Failures of the cut by kind (lost / sum_off): rv apex tilt +-1e-9 lines 26/37 and 36/27, starts 0/2 and 24/26; rv bisector off 1e-6 start 23/47; rv along spoke 2/4 and 2/5; rv spoke from midpoint 2/5 and 3/3; all others 0.
All 118 lost and 274 hard lines of the cut are within 1e-6 of an edge of the cut mesh. The first hard line of the cut: `face 44788 rv apex tilt 1e-9 line`, chord sum off, 1 zero step.

Sequence comparison (parent order and boundary positions against the reference): counts are large and are NOT discriminating on this mesh: `fail_clear` (clear reference) 39,743 uncut / 22,967 cut, `fail_ambiguous` 35,996 / 51,419 (reference
in-surface or unresolved, 210,721 / 232,992 lines lie in a fan plane). The cut's sequence mismatches are all shallow: the deepest misassigned sample is 4.8e-5 from the surface (uncut: 3.5e-2, and 175 samples deeper than 1e-3). But kinds where the uncut tracker
is fine (apex tilt +-1e-2, 2,957 of 16,000 lines) show the same counts in uncut and cut, so part of the noise is the reference comparison (faces the tracker calls planar within 1e-9 times the diagonal against the reference's fan; thin cells), not the tracker. I did not
resolve them, and the position excess goes as high as 0.74 on the cut. Conclusion drawn only from lost, sum_off, zero runs and hard failures, not from the sequence counts.

### 2.4 The g family on the mini mesh (job `20261221-222809-w615-protob-mini-colab4`, Colab, 1,948 s, `W615_ROUNDS=1`)

Command: `job submit --profile smart-mesh --backend colab --high-mem --retry --time-cap 150 --env W615_ROUNDS=1 --worktree . --name w615-protob-mini-colab4 -- 'bash docs/design/w6/w615-cut/run-mini.sh'`.
The same generators (`g_cases`, `apex_cases`) on 500 cut cells (the left cell of every picked face, distinct, every 4th: a named reduction, cost) and the apexes of 500 faces: 411,968 lines. The sections 2.1 to 2.3 numbers are reproduced identically by this job (grazing 459,600 lines: uncut lost 24,502, cut 118).
Cells are `lost / chord sum off / lines with a run of 2 or more zero-length steps`:

| kind | n | uncut lost / sum_off / zero-pair lines | cut lost / sum_off / zero-pair lines | cut max sum error |
|---|---|---|---|---|
| ALL | 411968 | 5670/15/8809 | 18/187/111347 | 7.27e-4 |
| apex random dir line | 16000 | 0/0/0 | 0/0/3814 | 8.81e-13 |
| apex random dir start | 16000 | 0/0/0 | 0/0/346 | 1.47e-13 |
| apex spoke random tilt 1e-10 line | 16000 | 419/5/692 | 0/93/6908 | 7.84e-7 |
| apex spoke random tilt 1e-10 start | 16000 | 1834/4/1939 | 0/35/3191 | 5.07e-7 |
| apex spoke random tilt 1e-7 line | 16000 | 1806/0/1806 | 0/1/620 | 6.30e-7 |
| apex spoke random tilt 1e-7 start | 16000 | 1307/0/1256 | 0/0/381 | 3.58e-12 |
| apex toward g line | 2000 | 0/0/4 | 0/0/889 | 4.18e-11 |
| apex toward g start | 2000 | 0/0/0 | 0/0/675 | 4.18e-11 |
| g random dir line | 48000 | 0/0/0 | 0/0/17106 | 2.02e-12 |
| g random dir start | 48000 | 0/0/0 | 0/0/5629 | 1.11e-12 |
| g toward edge midpoint line | 27560 | 61/1/485 | 1/1/14379 | 6.88e-7 |
| g toward edge midpoint start | 27560 | 79/0/600 | 0/3/7744 | 4.12e-7 |
| g toward face centroid line | 50632 | 10/0/96 | 0/0/20301 | 1.78e-11 |
| g toward face centroid start | 50632 | 20/0/166 | 0/0/9045 | 1.22e-11 |
| g toward piece vertex line | 8512 | 53/1/456 | 1/1/6534 | 6.88e-7 |
| g toward piece vertex start | 8512 | 47/0/880 | 0/1/3670 | 4.12e-7 |
| g+1e-6 toward piece vertex line | 8512 | 0/0/0 | 0/0/17 | 5.80e-12 |
| g+1e-6 toward piece vertex start | 8512 | 0/0/0 | 15/19/1094 | 7.27e-4 |
| g+1e-9 toward piece vertex line | 8512 | 16/2/148 | 1/4/612 | 3.31e-6 |
| g+1e-9 toward piece vertex start | 8512 | 10/2/77 | 0/29/1963 | 1.61e-6 |
| piece vertex toward g line | 4256 | 8/0/190 | 0/0/3444 | 6.61e-11 |
| piece vertex toward g start | 4256 | 0/0/14 | 0/0/2985 | 5.00e-11 |

ALL: uncut hard 5,685 (5,041 within 1e-6 of an edge, 644 far), cut hard 205 (205 within, 0 far); longest zero run 100,000 uncut and 17 cut; max chord-sum error 5.5e-7 uncut, 7.3e-4 cut. The kinds that the cut loses are the ones next to `g` (offset 1e-9 and 1e-6) and the random tilts 1e-10 of the apex
(sum off 93 and 35: the tilt 1e-10 is below the 1e-9 comparison tolerance of the chord sum, so these are on the edge of the resolution, as for the slanted block). The first failing line of the cut: `parent 16320 g+1e-9 toward piece vertex start` (chord sum off, 3 zero steps).
Lost lines of the cut in this set, by kind: `g+1e-6 toward piece vertex` start 15, and one each of `g toward piece vertex` line, `g toward edge midpoint` line and `g+1e-9 toward piece vertex` line (zero offset or 1e-9, not 1e-6). Their anatomy (job `20261221-231729-w615-protob-mini-colab5`, rows `W615|lost anatomy|mini g family|cut|...`): last crossing to the nearest edge by decade `<1e-9, <1e-8, <1e-7, <1e-6, <1e-5, ...`
[0, 3, 0, 5, 10, 0, 0, 0], cause `RecoveryFailed` in all 18; for the grazing set of 2.3 the 118 lost lines are [0, 53, 42, 0, 23, 0, 0, 0], all `RecoveryFailed` (23 of them the `rv bisector off 1e-6 start` kind, last crossing between 1e-6 and 1e-5 from an edge). Uncut, the same sets: 23,035 of 24,502 and 5,312 of 5,670 have the last crossing 1e-3 or more from an edge (or none).
The worst chord-sum line (row `W615|worst sum|...`): `parent 477427 g+1e-6 toward piece vertex start`, o = [1.8831709998991168, -1.3562926148195884, 74.06461982579816], d = [0.00137510, -0.0101781, -0.99994726], sum error 7.271e-4. The line runs almost along the vertical axis (slope 1e-2 against it) through a long thin cell.
A lateral position error of order 1e-6 at a crossing becomes an axial error of that order divided by the slope (1e-2), which gives 1e-4 to 1e-3: this is my inference, not tested; a test would move the offset (1e-6 to 1e-8) and the tilt and look at the scaling. It is open.
The conformity, sums and steps of 2.1 to 2.3 are unchanged.

## 3. Cost (F8)

**Time per ray (measured, job `20261221-222204-w615-protob-time`, c3-standard-8, Intel Xeon Platinum 8481C, both sides in one job, 5 interleaved rounds, one thread, exit 0, 313 s).** Command: `job submit --profile smart-mesh --backend gce --machine c3-standard-8 --retry --time-cap 90 --env W615_ROUNDS=5 --env W615_STOP_AFTER_COST=1 --worktree . --name w615-protob-time -- 'bash docs/design/w6/w615-cut/run-mini.sh'` (the 7,040 generic intervals, stopping after the cost stage). Row of `out/rows.txt`:

`W615|mini|time median|uncut 0.550 s|cut 0.559 s|ratio 1.016|intervals 7040|steps uncut 869986 (123.58 per interval)|steps cut 1733128 (246.18 per interval)|time per interval uncut 78.129 us cut 79.401 us`

Per-round ratios cut/uncut: 0.995, 0.990, 1.007, 1.043, 1.042. Steps double (1.99 times), but the time per ray changes by +1.6 percent (78.129 to 79.401 us per interval), inside the round-to-round spread of about 4 percent. So on this set the cut costs about twice the steps and no measurable time. An inference, not a measurement (only time per ray and step counts were measured): a step on a convex tetrahedron is cheaper than a step through a warped fan cell, which compensates.
A second timing job, the reviewer's `20261221-220306-w615-protob-review-time` (full run, `W615_FACES=300`, the same CPU model, 5 rounds), gives ratio 0.984 (uncut 0.614 s, cut 0.604 s).
No Colab, c3d or laptop time is quoted.

The stage ran on c3 in the job above; it had earlier run to the end twice on Colab (jobs `20261221-222809-w615-protob-mini-colab4` and `20261221-231729-w615-protob-mini-colab5`: a warm-up and the rounds, with the same steps per interval as below), so the first-run bug the review feared is not there. Those Colab times are not quoted (one round, a machine that is not c3-standard-8, a shared host).
The stage now runs right after the generic rays, before the long stages, so a failure later cannot take it with it.

Machine-independent numbers (job `20261221-205411-w615-protob-mini-colab3`, the same 7,040 generic intervals):

| | uncut | cut | ratio |
|---|---|---|---|
| steps on the generic rays | 869,986 | 1,733,128 | 1.99 |
| cells | 1,008,957 | 1,873,599 (888,326 tetrahedra, 55,675 pyramids, 929,598 uncut cells kept) | 1.86 |
| cells cut | 0 | 79,359 (7.9 percent of cells; 91,201 fanned faces) | |
| faces | 2,546,506 | 4,263,948 | 1.67 |
| vertices added | | 170,560 | |
| tracker memory | 380,865,558 bytes | 640,206,494 bytes | 1.68 |

Steps double (123.58 to 246.18 per interval); whether the time per ray doubles depends on the cost per step, which the c3 measurements above answer for the time per ray only: it is unchanged within the spread. That the cost per step is lower on the cut mesh (its cells are convex fast-path cells, the uncut warped cells go through the fan and the graze guard) is an inference.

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
| the g family generator (`g_cases`, `apex_cases`), added after the review | the first version aimed no line at the new vertex `g` | new rows of 1.6 and 2.4; no result of the earlier sections changes |
| `piece vertex toward g` generated in one direction (into the cell) | the opposite direction is a start on a hull corner leaving the model: 24 lost lines per delta, a harness artefact (the reviewer excluded them by hand) | the lines are not generated; rule decided from geometry before the run; the lost counts of 1.6 do not contain them |
| anatomy of the lost lines summarised by decade of the edge distance and by cause (all lost lines, not the first 60) | the first 60 printed lines mixed lost and zero-run lines | `W615|g-anat|lost summary` rows |
| the section on the edge-distance split (1.7) | the split was true by construction for the cut | the verdict no longer rests on `hard_far` |
| control mesh jitter 0.3 replaced by 0.1 | `InconsistentOrientation` building the Kuhn mesh | n/a |

No count was reduced by dropping lines: `skipped 0` in every row except where the interval could not be built.

## 6. Not covered

- Mini: the `graze.rs` probe family only on every tenth picked face; 2,000 of 91,201 faces; lines through apexes only; the g family on 500 of 79,359 cut cells and 500 apexes (stride 4 of the picked faces' left cells), no random edge-vertex lines of the uncut mesh.
- The outward direction of `piece vertex toward g` (starts at a vertex going away from `g`) was not generated; on the mini mesh it is an ordinary interior start and is not covered.
- The 7.3e-4 chord-sum error of the mini g family is not located (the line is not named in the rows) and not explained.
- Lines through `g` in cells with a flat quad kept as a pyramid: `g` is the apex of that pyramid; the g family includes it (vertices of pieces), but no kind separates it.
- The sequence reference is ambiguous for lines in a fan plane (about half of the mini lines) and unresolved reference lines are not judged; near-parallel fan triangles only partly; the 1e-9 sum tolerance equals the 1e-9 tilt, so the tilt 1e-9 sum counts are on the edge of the resolution.
- The Kuhn control uses lines along its own edges; they are not the same lines as the slanted block's, so the comparison per kind is of class and rate, not line by line. The flat same-star control reproduces the g family kinds (1.6) and the tilt +-1e-6 kind of 1.3, but not the bisector and tilt 1e-9 kinds of the accept/rv set (those need the Kuhn control).
- Starts inside a cell and the interaction with levels (universes), multi-region meshes, and the BVH locate on the cut mesh were not run; `init_state` was used on the cut tracker only.
- Only public decks.

## 7. Pins and rows

No crate is edited, so no crate pin moved and `tools/cloud/run.sh crates` was not run. No row of `tools/platform/expected.txt`, `docs/design/w6/census-base.txt`, `tools/intake/manifest.json` or `tools/ci/onethread.txt` is expected to move (no new crate test).

## 8. Jobs

| job | what |
|---|---|
| `20261221-205417-w615-protob-slanted4` (Colab) | all slanted numbers |
| `20261221-205411-w615-protob-mini-colab3` (Colab) | mini correctness numbers |
| `20261221-210133-w615-protob-mini5` (c3-standard-8) | time per ray: never started, cancelled by me after more than 1 hour in the queue |
| `20261222-001511-w615-protob-slanted7` (Colab) | slanted: all sets with the lost anatomy and worst sum line in every row (the numbers quoted for anatomy) |
| `20261221-231729-w615-protob-mini-colab5` (Colab, 3,302 s) | mini with the lost anatomy and the worst chord-sum line (2.3, 2.4); same counts as colab3 and colab4 |
| `20261221-222204-w615-protob-time` (c3-standard-8) | time per ray: finished, exit 0, 313 s (section 3) |
| `20261221-222548-w615-protob-slanted6` (Colab) | slanted g family, controls, anatomy (1.6) |
| `20261221-222157-w615-protob-slanted5` (Colab) | same lines before the anatomy summary (same counts) |
| `20261221-222809-w615-protob-mini-colab4` (Colab) | mini g family (2.4); reproduces 2.1 to 2.3; the cost stage ran to the end (one round, Colab: not a measurement) |
| `20261221-221255-w615-protob-review-lines2` (Colab, the reviewer's) | the reviewer's lines, the source of the g family |
| `20261221-185255-w615-protob-mini-colab2` (Colab) | stage of the grazing lines without grid: cancelled at the cap, no numbers quoted |
