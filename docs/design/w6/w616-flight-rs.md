# W6-16 RUST: the flight-line rule compiled, on the real mesh, and timed (ruling F29 items 1b and 1c)

Base `8c7c3b98`. A prototype in the test tree only (copied there by scripts in the cloud checkout); no file of `crates/`
is changed. Only public decks and constructed meshes. Sources: `w616-flight-rs/`.

## Status

**Verdict.** **Not zero failures on stages 1 to 3.**

* Stage 1: the compiled rule is the modelled one (0 of 78,379 lines differ).
* Stages 2 and 3: **no line is lost.** The rule fails on: **111 traces** of the `w615-beavrs-graze` set over the chord-sum
  bound (the first one is explained: the rule walks the rounded line `fl(o + d)`; the other 110 were not classified); 1 wrong cell in that set's planar control as counted (by exact
  arithmetic a chord riding a face); and **pairs of zero-length steps, which those judges count as failures**: 125,717
  and 153,094 traces in that set (today 6,225 and 65,278), 56,082 and 28,457 lines of the cut task's sets (today 18,957
  and 8,809), 6 of the `rv_graze` lines.
* **Unresolved:** 1,336 lines of the mini grazing set where the rule's cell sequence or boundary positions differ from a
  clear float reference (section 3.1).
* Stage 4: none of the 484 lines today's tracker loses on the Kuhn control is lost by the rule; it loses 45 and 107 other
  lines at the start (its candidates against `locate` at `tol.linear`).
* Ordinary rays (2,000,000): no failure of either tracker (section 3.4).
* **Time** (c3, section 5): the prototype takes **2.70** times today's tracker on generic rays and **3.97** times on rays
  that stay in flat cells (medians of 7 rounds).

Nothing in `crates/` changed; no bound, tolerance or test changed.

| stage | content | state |
|---|---|---|
| 1 | compiled rule = the Python `flight2x`, line for line | done: 0 of 78,379 lines differ |
| 2 | slanted block: `graze_accept.rs` cases, `graze.rs` probe, `rv_graze.rs` | done: 0 lost, 0 chord sums off; 6 of 2,160 `rv_graze` lines carry a repeated zero step |
| 3 | mini BEAVRS: cut-task line sets and `w615-beavrs-graze` lines, next to today's tracker | done: 0 lost, ordinary rays clean; zero-length pairs; 111 chord sums over the bound and 1 wrong cell (section 3.2) |
| 4 | Kuhn tet control (flat mesh, rule forced) | done: named set 0 of 46,320 lost; on the `rv` edge lines the rule loses 45 and 107 (section 4) |
| 5 | timing, c3-standard-8 | done: ratio to today 2.70 (generic), 3.97 (flat cells) |

## 1. The compiled rule is the modelled rule

Command (from the checkout root): `bash docs/design/w6/w616-flight-rs/run.sh 1`, job `20261223-005956-w616-rust-s1`
(c3d-standard-8, 607 s). `dump.py` imports the Python harness unchanged and writes, for the harness's own lines (every
`run.py` kind on geometries a to d and every `bound.py` kind on a to f, warps 0, 0.00775, 0.02, 0.05, 0.2, both offsets,
40 `run.py` lines per case and seed, 8 `bound.py` lines per case), the mesh, the perturbation of every vertex and apex,
and every step `flight2x` took (limits, scatter and mirror included). `s1.rs` replays each walk and compares after every
step, bit for bit: length, end kind, cell, entered face and triangle, position, `flight_valid`, `flight_t`.

| lines | walks (start cells) | steps | lines that differ | walks lost in the Python |
|---|---|---|---|---|
| 78,379 | 117,891 | 321,521 | **0** | 0 |

The set exercises the exact paths: of 13,456,388 edge signs 519,048 were exact zeros resolved by the perturbation; of
865,846 parameters 185,867 comparisons or signs and 52,606 roundings needed exact arithmetic, 11,060 were of a triangle
parallel to the line or holding it. The mesh of a dump is built from its own face loops (so the apex bits are asserted
equal to the Python's); the apex and normal operations are those of `sm-rt` `core.rs` `derive`.

So everything `w616-bound.md` finds about the rule holds for the compiled rule on these lines, including what it still
fails (section 7; the counts per kind are below).

## 2. The slanted block

Command: `bash docs/design/w6/w616-flight-rs/run.sh 2`, job `20261223-011028-w616-rust-s2` (c3d-standard-8, 402 s). The
lines and bounds of `graze_accept.rs`, `w614-track/rv_graze.rs` and the probe `graze.rs` are copied unchanged (`s2.rs`) and
judged for both trackers by the same code. `graze_accept.rs` itself is not edited and stays red in its own job.

| set | today | flight2x compiled |
|---|---|---|
| `graze_accept` cases, delta 0.02 (24) | 9 failed | 0 failed |
| `graze_accept` cases, delta 0.2 (24) | 11 failed | 0 failed |
| probe `graze.rs`, delta 0.02 (1,728) | 598 lost | 0 lost, 0 wrong-cell chords, max chord-sum error 8.9e-16 |
| probe `graze.rs`, delta 0.2 (1,728) | 658 lost | 0 lost, 0 wrong-cell chords, max chord-sum error 8.9e-16 |
| `rv_graze`, delta 0.02 (720) | 97 bad (45 full lines, 52 starts) | 0 bad |
| `rv_graze`, delta 0.05 (720) | 110 bad (50, 60) | 3 bad, all full lines |
| `rv_graze`, delta 0.2 (720) | 120 bad (70, 50) | 3 bad, all full lines |

**The 6 `rv_graze` lines that are bad for the rule** are bad by the probe's own criterion (two zero-length steps in a
row); none is lost and every chord sum equals the hull chord. They run along a spoke and so pass exactly through a vertex.
First one: delta 0.05, face 1, along spoke 1 from its midpoint, o = [0.75625, 0.75, 0.25], d = [-0.567606822339143,
-0.582160843424762, 0.582160843424762]; the steps as (cell, length) are (3, 0), (0, 0), (3, 0.8589), (0, 0.8379),
(1, 0.0209), sum 1.7177383386301883 against 1.7177383386301885. That is a zero-length visit 3, 0, 3 of the perturbed mesh
at the shared vertex. The criterion is not changed here. The judge of the Python harness counts a zero run only when it is
longer than the fan events at the point plus one, so it does not flag such a run; the two criteria differ and that is for
whoever writes the acceptance test of the library.

The probe also prints a "max winding error" of 1.0 for the rule with 0 wrong-cell chords: that maximum is taken before
the probe excuses chords whose midpoint is within 1e-7 of a face, so it is such a chord. At `delta 0` (flat, the control)
the two walks differ only in how many chords lie in a face.

**Allocations** (`alloc.rs`, same job, a counting allocator in a test binary of its own, after one warm-up pass): 3,997
rays on a 6x6x6 block of warped hexahedra, 41,645 steps of the rule, 36,883 without and 4,762 with an exact stage,
**0 allocations** in either group. The warm-up pass counts 15 (local run of the same test), so the counter does count;
the scratch vectors reach their size there.

## 3. The mini BEAVRS mesh (2,546,506 faces, 1,008,957 cells, 91,201 non-planar faces)

### 3.1 The line sets of the cut task

Command: `bash docs/design/w6/w616-flight-rs/run.sh 3`, job `20261223-010006-w616-rust-s3mini` (c3d-standard-8, 2,741 s).
`patch.py` puts the prototype in the place of the cut mesh in `w615-cut/mini.rs`; lines, references and bounds are those
of the cut task. Both trackers run on the uncut mesh.

| set | lines | today: lost / sum off / longest zero run | rule: lost / sum off / longest zero run |
|---|---|---|---|
| "generic" rays of the cut task (defective draw, below) | 7,040 intervals, 869,986 steps | 0 / 0 (max error 1.6e-13) | 0 / 0 (max error 3.7e-13), same 869,986 steps |
| grazing | 459,600 | **24,502 / 5 / 100,000** | 0 / 0 / 4 |
| g family | 411,968 | **5,670 / 15 / 100,000** | 0 / 0 / 7 |

Lines with two or more zero-length steps in a row: grazing 18,957 today and 56,082 for the rule, g family 8,809 and
28,457. The rule takes more of them, all in short runs (table), where a line passes through an edge or a vertex.

**The generic set is not generic.** `w615-cut/mini.rs` (lines 201 to 204, not edited here) uses `SplitMix64::unit()` as if
it were in [0, 1); it is in [-1, 1). Of its 20,000 seeds 9,991 take the first warped face, 10,052 have z <= -1 (the
direction is then (0, 0, z), axis-parallel and not of unit length) and 11,677 have a barycentric coordinate below 0 (the
point is outside its triangle). So the 7,040 intervals are a narrow set, not seeded generic rays; the sequence judge ran on
3,000 of them. The statement about ordinary rays rests on section 3.4, whose generator is correct.

**All figures of the two grazing sets** (rows `ALL` of job s3mini; "clear" is the judge's word for a line that does not lie
in the surface, "ambiguous" for one that does):

| figure | grazing, today | grazing, rule | g family, today | g family, rule |
|---|---|---|---|---|
| lines | 459,600 | 459,600 | 411,968 | 411,968 |
| lost / chord sum off | 24,502 / 5 | 0 / 0 | 5,670 / 15 | 0 / 0 |
| lines with zero-length pairs / longest zero run | 18,957 / 100,000 | 56,082 / 4 | 8,809 / 100,000 | 28,457 / 7 |
| largest chord-sum error | 9.2e-7 | 1.4e-10 | 5.5e-7 | 2.4e-10 |
| flicker (A, piece of at most 1e-8, A) | 2,446 | 11,123 | 1,895 | 2,398 |
| reference unresolved (no sequence verdict) | 74,325 | 88,122 | 20,664 | 21,826 |
| line lies in the surface | 210,721 | 233,076 | 58,638 | 64,004 |
| cell count differs / cell differs | 12,460 / 1,389 | 14,573 / 1,013 | 2,720 / 31 | 593 / 0 |
| of these, within 1e-6 of the right cell / deeper | 9,093 / 4,756 | 10,999 / **4,587** | 2,751 / 0 | 593 / 0 |
| largest depth | 3.5e-2 | 4.8e-5 | 8.9e-7 | 2.3e-13 |
| boundary position off / off at 1e-9 | 37,384 / 145,380 | 3,931 / 37,515 | 44,041 / 156,886 | 1,116 / 11,182 |
| **largest boundary-position error** | 7.2 | **2.40** | 0.225 | **1.32** |
| failing lines, clear / ambiguous | 39,743 / 35,996 | **1,336** / 18,181 | 39,598 / 12,877 | 0 / 1,709 |

**Which lines have no sequence verdict.** Where the reference is unresolved the judge stops before comparing cells or
positions: 88,122 lines of the rule's grazing set and 21,826 of its g family have **no sequence verdict at all**. On a line
in the surface the judge compares but books any failure as ambiguous, because the reference is ambiguous there: 233,076 and
64,004 lines. The overlap of the two groups is not printed, so the lines with no usable sequence verdict are between
233,076 and 321,198 of the grazing set (half or more) and between 64,004 and 85,830 of the g family. The unresolved lines of
the grazing set are mostly `rv along spoke` (13,928 line, 7,571 start), `rv spoke from midpoint` (13,457, 12,352), `rv apex
tilt +-1e-9` (11,416, 11,358 line; 5,922, 5,925 start) and `probe off 1e-13 / 1e-9`; of the g family, `apex spoke random
tilt 1e-10` (14,462 line, 7,253 start).

**Not settled, and not claimed as correct.**

* The 1,336 clear failures of the rule on the grazing set: I did not check by exact arithmetic which side is right.
* The 4,587 sequence differences deeper than 1e-6: `rv apex tilt -1e-6 line` 2,194, `rv apex tilt 1e-6 line` 2,218,
  `rv along spoke line` 106, `rv spoke from midpoint line` 69. The two tilt kinds have no clear failure, so theirs are on
  lines in the surface; their depth is up to 3.6e-6 (the midpoint kind up to 4.8e-5).
* The boundary-position errors of 2.40 (kinds `probe tilt 0e0 off 1e-13` and `rv spoke from midpoint start`) and 1.32 (g
  family, `apex spoke random tilt 1e-10 line`). Those of the first and third kind are on lines in the surface (neither has a
  clear failure); for the second I cannot tell from the output. **Nothing here explains them**; section 3.3 gives a shift
  of the order of 1e-9 and does not.
* `w615-cut.md` found the sequence counts of this judge not discriminating on this mesh. That is its finding, not a proof
  that the rule's cells are right.

### 3.2 The lines of `w615-beavrs-graze`

Command: `... run.sh 3g`, job `20261223-020209-w616-rust-s3g` (1,182 s). 1,377,600 traces per set, same references, bounds
(`256 (steps + 1) eps R` for the chord sum) and judges.

| set | tracker | lost | zero-length pairs | chord sum over bound | wrong cell |
|---|---|---|---|---|---|
| non-planar faces (2,050) | today | 40,553 | 6,225 | 37 | 11,886 |
| | rule | 0 | 125,717 | **111** | 0 |
| planar control (2,050) | today | 2,067 | 65,278 | 104 | 21,782 |
| | rule | 0 | 153,094 | 0 | **1** |

The ordinary rays of the same harness are in section 3.4. The today rows are those of `w615-beavrs-graze.md` to the digit
(40,553 / 6,225 / 37 / 11,886 and 2,067 / 65,278 / 104 / 21,782), so the patch did not change today's walk; the sets of
section 3.1 and 4 likewise reproduce the cut task's 24,502, 5,670, 484 and 512.

**Zero-length pairs.** First one of the rule, non-planar set: face 44820, start on the apex along spoke 1, tilt 0, start
[-1.8405049999999998, -1.8799260955541461, 64.48041666666667], direction [-0.006152726855765052, 0.0020520714933367165,
0.9999789662...], 7 steps, 1 pair, chord sum right. Exactly half of the starts on an
apex at tilt +-1e-2 carry a pair (8,200 of 16,400, both sets), which looks like the start convention (the cell `locate`
names is on one side of the face the start lies on) and not like geometry; **open**: I did not split the runs by whether
they begin at the first step.

**The first chord-sum failure, explained.** Face 46111, start on the midpoint of spoke 1 along bisector 0, tilt 0: the
traced interval starts at p0 = [-1.88486, -0.6929640625112701, 95.62895833333334], d = [-1.7737732295085688e-5,
1.7671949661888645e-5, 0.9999999996865375] and leaves the mesh through the side face x = -1.88976 at a grazing angle
(`|d.n|` = 1.8e-5). The reference chord is 276.247263093347613, the rule's sum 276.247263091775892: short by 1.572e-9, the
bound there is 8.9e-10. In exact rational arithmetic the line p0 + t d meets x = -1.88976 at length 276.2472630933476 (the
reference), and the line through p0 and `fl(p0 + d)`, which is the line the rule is defined on (`w615-flight.md` section
6), meets it at 276.24726309177595 (the rule). **The rule walks a slightly different line:** rounding `o + d` to doubles
turns the direction by up to half an ulp of `o` over the component, which at a grazing exit moves the exit parameter by
more than the bound. I did not classify the other 110 lines one by one; the rows with a sum failure are the starts on a
spoke midpoint at tilt 0 and +-1e-6 along a bisector. Today's tracker works on `(o, d)` and has 37 sum failures of its own
on this set (with 40,553 lines lost, so the two counts are not over the same lines).

**The wrong cell of the control.** Face 727471, start on the midpoint of spoke 1 along bisector 3, tilt 0, d = [2.21e-17,
2.82e-18, 1.0] (again `fl(o + d)` = o + (0, 0, 1): the rule's line is exactly vertical). The chord of 3.199 named cell
342109 has its midpoint [0.5829026332590089, 0.10257249701044434, 45.29903660714296] inside the neighbour 342209 by the
winding number, but that point is 3e-16 (exact arithmetic) from the plane of their common face 874595: the chord rides the
face, where either cell is right. The harness should have called it ambiguous (within 1e-9) and did not, because its
float point-to-triangle distance on that sliver fan triangle gives 2.9e-9. **It stays in the count**; the judge is not
edited here.

### 3.3 What this says about the line definition

A rule meant to reproduce the chord of `(o, d)` to the bound of these tests cannot take `(o, fl(o + d))` as its line. The
choices (exact predicates on a point and a direction, or a second point farther along the ray so that the relative
rounding is smaller) are a design decision of the rule and were not tried. No bound was changed.

### 3.4 Ordinary rays

Command: `... run.sh 3o`, job `20261223-023533-w616-rust-s3o` (c3d-standard-8, 942 s). Two families of 1,000,000 seeded rays
each, the harness's bounds.

| family | tracker | intervals | steps | lost | zero-length pairs | chord sum over bound |
|---|---|---|---|---|---|---|
| F, through a point of a non-planar face | today | 1,000,000 | 182,172,308 | 0 | 0 | 0 |
| | rule | 1,000,000 | 182,172,352 | 0 | 0 | 0 |
| G, a point of the bounding box | today | 1,000,000 | 177,505,086 | 0 | 0 | 0 |
| | rule | 1,000,000 | 177,505,130 | 0 | 0 | 0 |

So the failures of 3.1 and 3.2 are all of constructed grazing lines. The step counts differ by 44 in each family; I did
not look at which steps.

## 4. The Kuhn tet control (flat faces, the rule forced on)

The jitter of this mesh is not what its name says: `w615-cut/slanted.rs` line 166 writes `2.0 * r.unit() - 1.0` with
`unit()` in [-1, 1), so a vertex moves by a factor in [-3, 1) times the nominal amplitude, biased to one side. The mesh is
still a mesh of flat faces and both trackers walk the same one; "jitter 0.1" below is that file's name for it.

Command: `... run.sh 4`, job `20261223-021104-w616-rust-s4` (330 s). Lines of `w615-cut`, both trackers, same judges.

| set | jitter | lines | today: lost / sum off | rule: lost / sum off | rule fails where today does not |
|---|---|---|---|---|---|
| g family (the set named: today loses 484) | 0 | 46,320 | 484 / 838 | 0 / 0 | 0 |
| g family | 0.1 | 46,320 | 512 / 120 | 0 / 0 | 0 |
| `rv` edge lines | 0 | 42,000 | 236 / 664 | **45** / 0 | 4 |
| `rv` edge lines | 0.1 | 42,000 | 396 / 83 | **107** / 0 | 28 |

So on the set asked about, the rule, switched on for these flat cells, loses none of the lines today's tracker loses. It
is not clean on the `rv` edge lines.

**The 45 and 107.** All have the cause `Candidates` and are lost at the first step, all from the family `rv bisector off
1e-6 start`. First: jitter 0, edge 64-15, o = [-0.777778484884559, -0.4444437373376633, 0.08333333333333333], d =
[-0.6834861261734085, -0.6834861261734089, -0.2563072973150284]: chord 0.3251295185164603 wanted, nothing returned. The
start is 1.0000000000352e-6 from the faces of the cell that holds it (38). The `locate` of today's tracker, which gives
the rule its start cell, names the cell across the face (36), and the rule's candidates are the cells within
`tol.linear` = 1e-6 of the point, which misses cell 38 by 3.5e-17. The rule then finds itself inside the mesh with no
cell. **This is a failure of the rule's start convention**: the set of candidates of the rule is not the set `locate`
accepts from. A diagnostic run with the candidate distance at 2e-6 (not the rule, not kept, local) gives 0 lost on all four
rows, which confirms the cause. The repair to specify is that the candidates are `locate`'s own acceptance set, not a
second distance test with the same number; it was not built.

## 5. Time

Command (from the checkout root):

    job submit --profile smart-mesh --profile gate --backend gce --machine c3-standard-8 --retry --time-cap 45 \
        --worktree . --name w616-rust-s5 -- 'bash docs/design/w6/w616-flight-rs/run.sh 5'

Job `20261223-024934-w616-rust-s5` (Intel Xeon Platinum 8481C; `gate` adds the disk, the build cache and
`tools/cloud/prepare.sh`). One job, one thread, 7 rounds with the two sides interleaved and their order alternating.

**What was measured** (`s5.rs`). The mini BEAVRS mesh. Generic rays of `w615-cut/mini.rs` (b): 7,040 intervals. Flat set:
20,000 rays that stay in cells with planar faces, chosen by walking today's tracker before any timing. Both sides walk the
same rays. The rule's counters are incremented inside the timed pass; its first step decides which cell the line is in,
while today's state is made before the clock starts.

| set | steps per ray (both) | today, median | rule, median | per step today / rule | ratio of medians | ratio, lowest and highest round |
|---|---|---|---|---|---|---|
| generic | 123.58 | 0.460 s (0.415 to 0.490) | 1.243 s (1.094 to 1.287) | 529 / 1,429 ns | **2.70** | 2.55 to 3.09 |
| flat cells only | 83.27 | 0.539 s (0.534 to 0.606) | 2.137 s (2.099 to 2.258) | 324 / 1,283 ns | **3.97** | 3.72 to 4.05 |

Time per ray: 65.4 and 176.5 us on the generic set, 26.9 and 106.8 us on the flat set. No ray was lost by either side and
no track length differs by more than 1e-9. (The rule took 48 more steps in 1.67 million on the flat set.)

**Exact fallbacks per step of the rule.** Generic: 24.3 edge signs and 2.01 parameters; order or sign decided exactly
9.0e-3, rounding done exactly 3.7e-3, edge signs on an exact zero 0, parallel parameters 0. Flat: 22.7 edge signs, 2.00
parameters, exact stages 0. So on these sets the time is not in the exact arithmetic of the parameters (how often
`orient3d` itself went past its own filter is not counted).

**What a prototype's time can and cannot say.** It does not bound a production rule from either side. Against the
prototype: arrays of structures, its own box tree, faces reached through several indirections, an event list made and
sorted per cell, a double-double parameter for every crossing, no precomputed face data, and on flat cells the full fan
of edge signs where today's tracker has a path of its own (hence the larger ratio there). For it: none of the tracker's
dispatch (actions, regions, complement, instances, the `dyn` API) is in it.

**A range, which is judgment and not a measurement.** Generic set: about **1.3 to 2.7** times today's tracker for the rule
inside `sm-rt`; flat cells: **1.5 to 4** if flat cells run the rule too. The upper ends are what was measured. The lower
ends assume that a tuned version computes about the edge orientations today's warped path already computes and adds little
for the order of the crossings; nothing here tests that assumption. For ruling F29 item 3 (every cell of a mixed mesh runs
the rule, conditional on this timing; no threshold is stated there): the number for a flat cell of such a mesh is 3.97
times today's per ray with this prototype, and no measurement says what a tuned one would take.

## 6. Where the compiled rule differs from the document, and what had to be written

* **Perturbation.** The Python's numeric `2^-400 * pert(v)` is not compiled: `eps` is symbolic, every quantity a polynomial
  in `eps` with exact coefficients, its sign that of the first non-zero one. Stage 1 gives it the Python's `pert(v)` and
  compares every step; stages 2 to 5 use `pert` from SplitMix64 of the id. It is **not** the simulation of simplicity of
  today's tracker (`sm_math::sos`), so on an exact zero the two trackers may take different sides.
* **Exact code written for it** (`flight.rs`, about 200 lines on top of `sm_math::exact`): the `eps` polynomial of an edge
  sign, the crossing parameter as a quotient in double-double with an error bound, its exact expansion form, comparison by
  cross-multiplication, and the correctly rounded `fl(s)` (the Python gets it from `float(Fraction)`; `sm_math` has no such
  function). The tie order of two crossings at one exact parameter is the order of the perturbed surface.
* **The fan.** Apex = vertex mean and the area normal with the operations of `sm-rt` `core.rs` `derive`, in the same order.
  Checked: stage 1 asserts the apex bits equal to the Python's on 60 meshes. It was not compared bit for bit with the
  apexes inside a built `MeshTracker` (they are private); on the generic rays of the mini mesh both walks take the same
  869,986 steps (section 3.1).
* **Own search structures.** Box trees over all faces and over the boundary faces; arrays of structures, not the tracker's
  layout. The start cell is `init_state`'s of today's tracker.
* **Not implemented** (the harnesses do not ask for them): anything of the tracker but `step` with a distance limit on one
  mesh: no reflective or periodic action, regions, complement, instances or the C API.

## 7. Not covered

* The `bound.py` kinds that fail (`w616-bound.md`, `touch_hull`, running in a face ending mid-face, mirrored rays on warped
  reflective faces, leaving at the start) are in stage 1 as far as the dump's lines go, where the compiled rule does what
  the model does; they were not run again on the mini BEAVRS mesh, and the mirror is not implemented.
* That task did not pass its review; the rule is compiled as its document states it.
* The 110 other chord-sum failures and the 1,336 sequence differences were not classified line by line.
* Meshes: the mini BEAVRS lattice, the slanted block, warped and Kuhn blocks and the harness geometries. No user model.
