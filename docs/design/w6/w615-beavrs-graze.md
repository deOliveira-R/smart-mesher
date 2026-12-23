# W6-15 GATE: the red gate of the tracker, and the size of the grazing defect on the real mesh

Ruling F27 items 2 and 3a. The tracker (`crates/sm-rt/src`, `sm-rt-api`, `sm-rt-capi`) is not changed. Only the public fixture
`crates/sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3` is used. Harness folder: `docs/design/w6/w615-beavrs-graze/`.

## 1. The red gate

`docs/design/w6/w613-audit/graze_accept.rs` moved with `git mv` to `crates/sm-rt/tests/it/graze_accept.rs` (`mod graze_accept;` in
`tests/it/main.rs`). Cases, bounds and assertions are unchanged; only the head comment and the attribute changed:
`#[ignore = "red gate (F27): run by the CI job tracker-grazing, which stays red until the tracker is fixed"]`. This is the only test
added ignored in this wave. `w613-audit/graze-run.sh` no longer copies the file (it runs the crate's copy with `--ignored`).

CI job `tracker-grazing` in `.github/workflows/ci.yml`, in the shape of `beavrs-validity` on origin/main: its own job, blocking,
no `continue-on-error`, a comment that names F27 and says the `ignore` and the job are removed together when the test passes. Command:

    cargo test -p sm-rt --test it -- --ignored --exact graze_accept::rays_grazing_the_centre_of_a_warped_face_are_not_lost --nocapture

Profile: debug (the default test profile, as `beavrs-validity`), not release. Reason: the test itself takes 0.35 s to 0.36 s in both
profiles, so a release build only adds a second, slower compile of the dependency tree to the runner for no gain, and the failure is
the same. The same nine cases fail in both (cloud job `20261221-172007-w615-gate-red`, c3d-standard-8, command
`bash docs/design/w6/w615-beavrs-graze/gate-run.sh`):

- Ordinary run (`cargo test -p sm-rt --test it -- graze_accept`): `test graze_accept::rays_grazing_the_centre_of_a_warped_face_are_not_lost ... ignored, red gate (F27): run by the CI job tracker-grazing, which stays red until the tracker is fixed` and `test result: ok. 0 passed; 0 failed; 1 ignored`.
- The job's command, debug: `thread 'graze_accept::rays_grazing_the_centre_of_a_warped_face_are_not_lost' panicked at crates/sm-rt/tests/it/graze_accept.rs:110:9: 9 grazing cases failed, first: ["delta 0.02 face 0 B': parallel to the mean plane, -1e-3 off the apex: lost true chord 1.2110004988623608 vs 2.4353072119300623", ...` and `test result: FAILED. 0 passed; 1 failed; ... finished in 0.36s`. It is the test's own assertion; the build had succeeded.
- The same command with `--release`: the identical line (9 cases, same first four), `finished in 0.35s`.

Time of the job: on the cloud machine the compile of `sm-rt`'s test binary with the dependencies already built took 48 s and the test
0.36 s. A cold GitHub runner (rust-cache empty) was not measured; it builds the dependency tree of `sm-rt` once.

`tools/cloud/run.sh crates sm-rt` (job `20261221-183912-w615-gate-crates-smrt`): fmt, build, test, test-1thread, both clippys all
rc=0; `test result: ok. 199 passed; 0 failed; 10 ignored` with the grazing test among the ignored. No public item is added, so
rustdoc has nothing new.

## 2. The before-number on the mini BEAVRS mesh

### What was run

The 3x3 mini deck meshed as in `w613-audit/mini.rs` (prism strategy, then `mesh.preserve_volume`): 2,546,506 faces, 1,008,957
cells, 48,227 boundary faces, the tracker at its default planarity 1e-9 reports 91,201 faceted (non-planar) faces. The harness
`w615-beavrs-graze/beavrs_graze.rs` recomputes the tracker's own planarity measure (core.rs `derive`: maximum distance of a vertex
from the mean plane over the bounding-box diagonal, polygon with more than 3 vertices, above 1e-9) and agrees with the tracker on
the count (91,201), all of them interior faces. The warp of those faces (that measure) is: min 1.0e-9, p10 1.9e-9, median 3.1e-8,
p90 8.9e-7, p99 9.2e-6, max 1.28e-5. For comparison the test block of the red gate has 3e-3 (delta 0.02): the real mesh is two to
five orders of magnitude less warped.

Sets (fixed seed `0x6150000000000001`; interior faces only, so a start on the apex is inside the mesh):

- NONPLANAR: the 50 most warped non-planar interior faces and 2,000 seeded others (2,050 faces).
- CONTROL: faces the tracker treats as planar, polygons of 4 or more vertices (pool of 1,415,822): the 50 closest to the tolerance and
  2,000 seeded others (2,050 faces). The same code builds the same lines through the vertex mean of the face. Their warp is 0 to 1e-9.

Lines per face (a quad: 4 spokes and 4 bisectors, 8 directions, every one in both senses): through the apex with tilts out of the
mean plane of 0, +-1e-9, +-1e-6, +-1e-3, +-1e-2; parallel to the mean plane at offsets +-1e-12, +-1e-9, +-1e-6, +-1e-3; starts on the
apex and on each spoke midpoint with tilts 0, +-1e-6, +-1e-2. 672 traces per face, 1,377,600 per set. A full line is traced over every
interval of the reference in both directions; a start runs to the next boundary crossing in both directions.

Reference (independent of the tracker): the sorted crossings of the 48,227 boundary faces' fan triangles (Moller-Trumbore); a line
with an odd number of crossings is counted as ambiguous (0 here). Failures counted per trace:

- lost: `init_state` or a step failed, `StepEnd::Lost`, or 100,000 steps;
- zero: two consecutive steps of length exactly 0 (the ping-pong signature of mechanism A);
- sum: the chord sum differs from the reference interval by more than `256 (steps + 1) eps R` (R = 460), the bound of `mini.rs`, not widened;
- cell: the midpoint of a chord longer than 1e-6 is outside the cell the tracker names, by parity of a fixed ray against that cell's own
  fan triangles. Midpoints within 1e-9 of the cell surface are not judged (a chord riding a face plane has no answer): about 120 million chords were judged.

### Jobs

| number | job id | command |
|---|---|---|
| NONPLANAR and CONTROL (the table below) | `20261221-185008-w615-gate-graze3` (c3d-standard-8, 905 s) | `W615_MODE=graze bash docs/design/w6/w615-beavrs-graze/run.sh` |
| ordinary rays | `20261221-172841-w615-gate-ordinary` (c3d-standard-8, 644 s) | `W615_MODE=ordinary W615_RAYS=1000000 bash docs/design/w6/w615-beavrs-graze/run.sh` |

Two earlier runs of the line sets are superseded: `20261221-172425-w615-gate-graze` (no margin in the cell check, so a chord on a
face plane was judged: wrong cells 31,579 against 82,859 in the control, noise) and `20261221-174907-w615-gate-graze2` (same
lost/zero/sum counts as the final run; only the failure flags differed). The line counts of lost, zero and sum are identical in the
three runs: the harness is deterministic.

### Result: the lines, by size of the tilt or offset

Whole sets (traces 1,377,600 each):

| | lost | zero-length pairs | chord sum over bound | wrong cell |
|---|---|---|---|---|
| NONPLANAR | 40,553 (2.9%) | 6,225 | 37 | 11,886 |
| CONTROL | 2,067 (0.15%) | 65,278 | 104 | 21,782 |

These totals mix the warp defect with lines that run in a face plane or through a mesh vertex (tilt 0 and 1e-12 and 1e-9 rows: in
the mini mesh nearly every face is vertical and its spokes aim at a vertex), which the control also fails. They are not the number to
read. By the size of the tilt or offset (all senses, both sets):

| size | NONPLANAR traces | lost | zero | sum | cell | CONTROL lost | zero | sum | cell |
|---|---|---|---|---|---|---|---|---|---|
| 0 (in the plane) | 196,800 | 14,790 | 4,491 | 24 | 4,436 | 1,799 | 50,736 | 0 | 914 |
| 1e-12 | 65,600 | 106 | 856 | 7 | 2,653 | 101 | 1,308 | 0 | 375 |
| 1e-9 | 131,200 | 6,648 | 870 | 6 | 4,535 | 165 | 13,188 | 104 | 16,532 |
| 1e-6 | 459,200 | **19,009** | 8 | 0 | 262 | **0** | 13 | 0 | 3,951 |
| 1e-3 | 131,200 | **0** | 0 | 0 | 0 | 2 | 3 | 0 | 4 |
| 1e-2 | 393,600 | **0** | 0 | 0 | 0 | 0 | 30 | 0 | 6 |

The warp defect is the row 1e-6: 19,009 lost rays out of 459,200 (4.1%) in the non-planar set and none in the control. Of those,
the lines through the apex with a tilt of 1e-6 lose 1,776 of 131,200 (1.4%; the offsets 1e-6 lose none), and the starts on the apex or a spoke
midpoint with a tilt of 1e-6 lose 17,233 of 328,000 (5.3%): 15,890 of 262,400 from the midpoints (12,682 of them along a bisector)
and 1,343 of 65,600 from the apex. At the tilt 1e-3 and 1e-2 of the red gate nothing is lost: with a warp of 1e-5 at most
the grazing window is a tilt of about the warp, not 1e-3. The red gate's 1e-3 cases are a property of its block, not of this mesh.
The zero-length pairs and the chord-sum failures are at the in-plane rows and in the control too (vertex exits), and at 1e-6 only 8 of
the first (all in the non-planar set).

Faces. Of the 2,050 non-planar faces, 1,761 (86%) lose at least one ray on a line off the face plane (tilt or offset 1e-6 or more);
the control has 1 face of 2,050 (face 2028294, a line through the apex along a bisector with tilt 1e-3 at the top of the stack, z = 460:
not a warp case, noted as it is). By the warp of the face (decade of dev/diagonal; faces; faces with a lost ray off the face plane):

| warp | faces sampled | lost ray off the plane |
|---|---|---|
| 1e-9 .. 1e-8 | 704 | 457 (65%) |
| 1e-8 .. 1e-7 | 567 | 544 (96%) |
| 1e-7 .. 1e-6 | 574 | 555 (97%) |
| 1e-6 .. 1e-5 | 143 | 143 (100%) |
| 1e-5 .. | 62 | 62 (100%) |

Median warp of the failing faces 5.6e-8, of all non-planar faces 3.1e-8; the minimum failing warp 1.15e-9, just above the tolerance.
So the defect is not confined to the worst faces: any face the tracker calls non-planar is exposed, from the first decade.

The cell check is not a clean measure here. Wrong cells at the 1e-6 row are 262 in the non-planar set and 3,951 in the control: the
control has no warp, and 3,254 of those are starts on a spoke midpoint with a tilt of 1e-6 (a start lying on a face between two cells:
which side the tracker picks for a point on a face). I did not separate whether that is the tracker's start location or the reference;
the number says nothing about the warp. Read the lost rays.

First failing line of each kind (non-planar set; the first one in face order, the numbers are in `$JOB_OUT/summary.txt` of the job):

- lost, any line: face 44820, through the apex along spoke 0, tilt -1e-9, start (-1.88976, -1.8634984, 56.475191), 100,000 steps, lost after a sum of 8.005 of a reference chord 12.7976.
- lost, off the face plane: face 44820, start on the midpoint of spoke 1 along spoke 0, tilt -1e-6, start (-1.8257625, -1.8848430, 62.084375), reference chord 2.39498: lost after 100,000 steps of total length 2.3e-10 (the ping-pong, mechanism A, on the real mesh).
- zero-length pairs, off the plane: face 396574, start on the midpoint of spoke 3 along bisector 1, tilt +1e-6 (+): 66 steps, 1 pair, the chord sum is right (1.19014386).
- chord sum, in the plane: face 289342, parallel along spoke 3, offset -1e-12: error 1.34e-7 on 59.69. None off the plane.
- cell: face 45484, parallel along spoke 1, offset -1e-6: a chord of 2.2e-4 in cell 87619 whose midpoint is outside it (see the caveat).

### Result: ordinary rays

1,000,000 rays per family, seeds fixed, tracked in whole intervals against the same reference (no cell check: about 180 million
steps per family would make it too dear), any direction (isotropic):

| family | rays | steps | lost | zero pairs | over the bound | crossings of non-planar faces | within 1e-2 of an apex (relative to the face diagonal) | within 1e-3 | closest |
|---|---|---|---|---|---|---|---|---|---|
| F: through a random point of a random non-planar interior face | 1,000,000 | 182,172,308 | 0 | 0 | 0 | 65,601,621 | 1,313,745 | 45,705 | 1.16e-6 |
| G: a random point of the mesh bounding box | 1,000,000 | 177,505,086 | 0 | 0 | 0 | 13,475,458 | 264,677 | 9,044 | 9.1e-6 |

Cost: 136 s and 117 s of 8 threads for each million rays (reference included).

Argument (restated after review). What was measured, and nothing more, bounds the rate: 0 lost in 1e6 rays is below 3e-6 per ray
(rule of three, 95%), and 0 in the 65.6 million crossings of family F is below 5e-8 per crossing. These two bounds are the result.
The earlier figure of 3e-17 per crossing and 2e-15 per ray is withdrawn: it put the risk in a disc of radius r = 1e-6 around the
apex (pi r^2), but this document measures that starts on a spoke midpoint, half a spoke from the apex, with tilt 1e-6 lose more than
lines through the apex (15,890 of 262,400, 12,682 of them along a bisector, against 1,776 of 131,200). The condition is a grazing
angle of about the warp anywhere along the spokes, not the distance to the apex.

What can be argued is this, with t the grazing angle below which a line is lost, and f the lost fraction among such lines (measured
at tilt 1e-6: between about 0.01 and 0.06; 15,890 of 262,400 = 6.1 % for spoke-midpoint starts, 1,343 of 65,600 = 2.0 % for
apex starts, 1,776 of 131,200 = 1.4 % for lines through the apex). f was measured only on starts on a spoke midpoint,
on the apex, or lines through the apex; for a start at a uniformly random point of the face (family F) it may differ.
- Family F (the line starts on a face): the origin face is crossed at an angle below t with probability about t (for an isotropic
  direction, with no flux weighting: the direction is drawn independently of the face it starts on), so the loss per ray is
  about t x f. With t = 1e-6 and f = 0.05 this is about 5e-8 per ray, about 0.05 expected losses in
  1e6 rays. The measured 0 is consistent with it, but it is a weak test: it could not have told 5e-8 from zero. What it does
  imply: t x f < 3e-6, so with f about 0.05, t < about 6e-5.
- Crossings met along the way (families F and G, uniform rays): the angle to a plane is below t with probability about t^2, not t (the
  cosine, or flux, weighting of a crossing), so about t^2 x f per crossing; with 65 and 13 crossings per ray this is far below the origin term.
The value of t is uncertain by up to three decades: tilt 1e-6 loses and 1e-3 does not, and nothing between was run. The harness
recorded the closest approach to an apex (1.2e-6 of the face diagonal) but not the smallest grazing angle of a crossing, which is
the relevant statistic; it was not measured. The argument is for generic lines and does not cover lines that are not generic (below).

### What was not covered

- Axis-aligned and structured lines (exactly vertical rays, rays on lattice planes, plot rays): the mini mesh's faces are mostly vertical
  and the warped ones carry their spokes nearly parallel to z, so the line sets above (spokes at tilt 0 to 1e-9) are close to a vertical
  ray at an offset, but a seeded sweep of exactly axis-parallel lines at the lattice positions was not run. These are the realistic
  way to meet the defect on a regular mesh and the probability argument does not apply to them.
- Only polygons of 4 or more vertices were sampled (a triangle is planar for the tracker); the harness takes the vertex count of
  each face, and 672 traces per face is the count for a quad: the sets were not split by vertex count.
- Interior faces only; boundary faces (one cell) were not used as the origin of a line.
- The 50 most warped faces are inside the 2,050; their rates were not printed separately (the table above is by warp decade).
- The full BEAVRS deck (`w610-beavrs`), only the 3x3 mini. Rays are a count of failures of the fan-triangle model; a lost ray is a failure
  of the tracker against that same model, so how far the fan surface itself is from the true geometry is not measured here.
- Lines in the plane of the face (tilt 0) and through a vertex: the control shows these fail in the planar tracker too, and the
  harness does not separate the warp contribution there (compare rows: lost 14,790 against 1,799; zero pairs 4,491 against 50,736, the
  control higher; so no number of the warp for the zero-length pairs is claimed).
- Wrong cells: the control fails it (see above), no number is claimed.
- The ordinary-ray job ran the harness commit `9a5ab897`; the later commits changed only the line-set code (margin of the cell check,
  rows, flags), not the ordinary-ray code path.
- Timing of the CI job on a cold GitHub runner.
