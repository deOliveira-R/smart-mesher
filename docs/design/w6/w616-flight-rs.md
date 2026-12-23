# W6-16 RUST: the flight-line rule compiled, on the real mesh, and timed (ruling F29 items 1b and 1c)

Base `8c7c3b98`. A prototype in the test tree only (copied there by scripts in the cloud checkout); no file of `crates/`
is changed. Only public decks and constructed meshes. Sources: `w616-flight-rs/`.

## Status

**Verdict.** **Not zero failures on stages 1 to 3.**

* Stage 1: the compiled rule is the modelled one (0 of 78,379 lines differ).
* **Which line a reference is on matters.** The harness's reference is on the line through `o` and `fl(o + d)`, the rule's
  own line, so it is not independent of the rule. Section 1.1 now gives both that line and the ray `(o, d)` asked for.
* **The silent losses `w616-bound.md` left in the rule remain in the compiled one** (section 1.1): of the same 78,379
  lines 2,052 fail **against the rule's own line**, none with an error. On that line 271 rays end short of their length (76
  with none of it), all on warped meshes; lines that run in a face end (714) or enter (567) in the middle of it, 1,140 lines
  in all. 475 of the 2,052 are on flat meshes with the rule forced on them (181 of the mid-face ends).
* **Against the ray `(o, d)`** the same walks fail on **11,586** of 78,123 judged lines (2,610 on flat meshes): 0 lost,
  521 wrong cell sequences, 9,874 chords over the bound, 117 with repeated zero-length steps (2 on its own line), 714 ending
  and 567 entering mid-face; at least 56 of 67 kinds (32 of them show 0 against the rule's own line in this sample). **The kind counts are lower
  bounds from a sample** of 8 lines per case (40 per case and seed for `run/*`): a larger run of the 43 kinds with no
  failure on the own line finds failures in 5 of them there and in 38 against `(o, d)` (section 1.2). Of the 14 lines failing
  on the own line 9 are rays short of their length with a wrong sequence (`start_boundary/apex/out`, `vertex/in`,
  `vertex/out`, `touch_hull/apex/cross/exact`; the first of each kind has no chord in the mesh at all), 5 are `reflect/face`. Counted apart: 520 rays short
  by more than 1e-9 (97 with no chord), a count that includes small differences between the two lines (largest 2.3e-8 and
  6.4e-7 in two `cross/near` kinds) and is not 520 losses like those on the own line. Today's Python model on the same lines and reference: 32,868 fail, 22,255 of them lost.
* Stages 2 and 3: **no line is lost** (no line of these sets ends in an error). The rule fails on: **111 traces** of the `w615-beavrs-graze` set over the chord-sum
  bound (the first one is explained: the rule walks the rounded line `fl(o + d)`; the other 110 were not classified); 1 wrong cell in that set's planar control as counted (by exact
  arithmetic a chord riding a face); and **pairs of zero-length steps, which those judges count as failures**: 125,717
  and 153,094 traces in that set (today 6,225 and 65,278), 56,082 and 28,457 lines of the cut task's sets (today 18,957
  and 8,809), 6 of the `rv_graze` lines.
* **Unresolved, on the mini grazing sets** (section 3.1): 1,336 lines where the rule's cell sequence or boundary positions
  differ from a clear float reference; 4,587 whose sequence differs deeper than 1e-6 (largest depth 4.8e-5); boundary
  positions off by up to 2.40 (grazing set) and 1.32 (g family), unexplained; and **no sequence verdict at all** on 88,122
  of the 459,600 grazing lines (21,826 of the g family), with another large part lying in the surface, where a difference
  cannot be decided.
* Stage 4: none of the 484 lines today's tracker loses on the Kuhn control is lost by the rule; it loses 45 and 107 other
  lines at the start (its candidates against `locate` at `tol.linear`). No line of the named g set is lost, but zero-length
  pairs rise (23,958 to 35,460) and one position error of 0.463 is unexplained.
* Ordinary rays (2,000,000): no failure of either tracker (section 3.4).
* **Rays that start far outside** (3e2 to 3e6 away, section 3.5): the rule loses none and takes no wrong cell, on either
  reference; today's Python model loses 2 to 9 lines at each distance. **Against the ray `(o, d)` the rule's chords are wrong
  by up to 2.3e-11 at 3e2 and 2.5e-3 at 3e6** (about 100 times per decade, about `eps |start|^2`), over the unchanged bound on
  1,307 of 1,339 lines; today's model, on the lines it does not lose, stays within 9.1e-10 (1,017 of 1,339 over the bound).
  Against its own line the rule is within 4.4e-10 (1,136 over the bound). The cause is `fl(o + d)` (section 3.2).
* **Time** (c3, section 5): on correctly drawn ordinary rays the prototype takes **3.32** times today's tracker (rays from
  uniform points, family G; the review's uniform rays gave 3.46) and **2.25** times (rays through a warped face, family F,
  where today's side is slower per step); **3.55** times on rays that stay in flat cells (3.97 and 3.75 in two other jobs).
  Medians of 7 rounds. The 2.70 reported before was of a defective ray set.

Nothing in `crates/` changed; no bound, tolerance or test changed.

| stage | content | state |
|---|---|---|
| 1 | compiled rule = the Python `flight2x`, line for line | done: 0 of 78,379 lines differ; 2,052 of them fail against the rule's own line, 11,586 against the ray `(o, d)` (section 1.1); kinds with 0 there are not failure-free (section 1.2) |
| 2 | slanted block: `graze_accept.rs` cases, `graze.rs` probe, `rv_graze.rs` | done: 0 lost, 0 chord sums off; 6 of 2,160 `rv_graze` lines carry a repeated zero step |
| 3 | mini BEAVRS: cut-task line sets and `w615-beavrs-graze` lines, next to today's tracker | done: 0 lost, ordinary rays clean; zero-length pairs; 111 chord sums over the bound and 1 wrong cell (section 3.2) |
| 4 | Kuhn tet control (flat mesh, rule forced) | done: named set 0 of 46,320 lost, but zero-length pairs rise and one position error of 0.463 is unexplained; on the `rv` edge lines the rule loses 45 and 107 (section 4) |
| 5 | timing, c3-standard-8 | done: ratio to today 3.32 (family G), 2.25 (family F), 3.55 (flat cells) |
| 6 | rays that start far outside (added by the review) | done: 0 lost, 0 wrong cells; over the chord bound: 1,307 of 1,339 lines against the ray `(o, d)`, 1,136 against the rule's own line (section 3.5) |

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
fails: the counts per kind are in section 1.1.

### 1.1 The same lines against a reference, per kind

"Compiled = Python" says nothing about whether the walk is right. `kinds.py` judges the lines of the dump with the
judges of the Python harness, imported unchanged (`bound.task`, `run.task`, rule `flight2x_forced`); the dump it takes
them from hashes to the same value as stage 1's (`06c348d1...`), and every kind's judged and skipped lines add up to its
dumped lines. Command: `... run.sh 1k`, job `20261223-071706-w616-rust-s1k4` (c3d-standard-4, 1,064 s).

**The reference of this first table is on the line through `o` and `fl(o + d)`** (`Line.o2` of the harness), which is the
line the rule walks. So it says whether the rule is right about its own line, **not** whether the chords of the ray `(o, d)`
are right: every zero in it, "the other 43 kinds" included, holds for that line only. **And every zero is of this sample** (8 lines
per case, 40 per case and seed for `run/*`), not a property of the kind: section 1.2. The second table below judges against
`(o, d)`.

| kind | dumped = compiled as Python | judged | failing (of them on a flat mesh) | wrong cell | chord off | repeated | ends / enters mid-face | no face | short of length: part / whole (most missing) |
|---|---|---|---|---|---|---|---|---|---|
| `audit` | 8640 | 8622 | 83 (83) | 0 | 83 | 0 | 0 / 0 | 0 | 0 / 0 (0) |
| `enter_outside/apex/graze` | 480 | 480 | 18 (4) | 0 | 0 | 0 | 9 / 9 | 0 | 0 / 0 (0) |
| `gate` | 120 | 120 | 10 (10) | 0 | 10 | 0 | 0 / 0 | 0 | 0 / 0 (0) |
| `in_face/start` | 416 | 416 | 185 (45) | 0 | 15 | 0 | 96 / 90 | 0 | 0 / 0 (0) |
| `in_face/through` | 416 | 416 | 319 (73) | 0 | 33 | 0 | 198 / 141 | 0 | 0 / 0 (0) |
| `reflect/apex` | 480 | 480 | 1 (0) | 0 | 0 | 0 | 0 / 0 | 1 | 0 / 0 (0) |
| `reflect/edge` | 480 | 480 | 5 (0) | 0 | 0 | 2 | 0 / 0 | 3 | 0 / 0 (0) |
| `reflect/vertex` | 480 | 480 | 1 (0) | 0 | 0 | 0 | 0 / 0 | 1 | 0 / 0 (0) |
| `start_boundary/apex/tan` | 480 | 480 | 213 (59) | 8 | 0 | 0 | 125 / 93 | 0 | 0 / 8 (1.338) |
| `start_boundary/apex/tantilt` | 480 | 479 | 4 (0) | 4 | 0 | 0 | 0 / 0 | 0 | 0 / 4 (0.6559) |
| `start_boundary/edge/tan` | 480 | 480 | 141 (39) | 0 | 6 | 0 | 91 / 74 | 0 | 0 / 0 (0) |
| `start_boundary/face/tan` | 480 | 480 | 193 (48) | 0 | 0 | 0 | 122 / 88 | 0 | 0 / 0 (0) |
| `start_boundary/vertex/tan` | 480 | 480 | 138 (31) | 8 | 7 | 0 | 73 / 72 | 0 | 0 / 8 (1.015) |
| `start_boundary/vertex/tantilt` | 480 | 480 | 6 (0) | 6 | 0 | 0 | 0 / 0 | 0 | 0 / 6 (1.372) |
| `touch_hull/apex/enter/exact` | 64 | 64 | 28 (0) | 24 | 4 | 0 | 0 / 0 | 0 | 28 / 0 (1.755) |
| `touch_hull/apex/graze/exact` | 128 | 128 | 104 (0) | 23 | 81 | 0 | 0 / 0 | 0 | 0 / 23 (1.486) |
| `touch_hull/apex/inside/exact` | 128 | 128 | 40 (0) | 18 | 22 | 0 | 0 / 0 | 0 | 40 / 0 (1.637) |
| `touch_hull/edge/enter/exact` | 66 | 66 | 22 (0) | 10 | 12 | 0 | 0 / 0 | 0 | 22 / 0 (1.607) |
| `touch_hull/edge/graze/exact` | 466 | 466 | 261 (51) | 23 | 238 | 0 | 0 / 0 | 0 | 0 / 23 (1.465) |
| `touch_hull/edge/inside/exact` | 67 | 67 | 33 (0) | 14 | 19 | 0 | 0 / 0 | 0 | 33 / 0 (1.259) |
| `touch_hull/vertex/cross/exact` | 480 | 480 | 1 (0) | 1 | 0 | 0 | 0 / 0 | 0 | 0 / 1 (1.78) |
| `touch_hull/vertex/enter/exact` | 63 | 63 | 36 (0) | 36 | 0 | 0 | 0 / 0 | 0 | 36 / 0 (1.854) |
| `touch_hull/vertex/graze/exact` | 480 | 480 | 174 (32) | 3 | 171 | 0 | 0 / 0 | 0 | 0 / 3 (1.734) |
| `touch_hull/vertex/inside/exact` | 64 | 64 | 36 (0) | 36 | 0 | 0 | 0 / 0 | 0 | 36 / 0 (1.821) |
| the other 43 kinds (on the line `fl(o + d)` only; zeros of the sample, 5 of them fail in section 1.2) | 61981 | 61713 | 0 | 0 | 0 | 0 | 0 / 0 | 0 | 0 / 0 |
| **all** | **78379** | 78092 | **2052** (475) | 214 | 701 | 2 | 714 / 567 | 5 | 195 / 76 (1.854) |

The other 43 kinds (0 in this sample of 8 lines per case, 40 per case and seed for `run/*`; **not** a property of the kind,
section 1.2): enter_outside/apex/aim, enter_outside/edge/aim, enter_outside/edge/graze, enter_outside/face/aim, enter_outside/face/graze, enter_outside/vertex/aim, enter_outside/vertex/graze, reflect/face, start_boundary/apex/in, start_boundary/apex/out, start_boundary/edge/in, start_boundary/edge/out, start_boundary/edge/tantilt, start_boundary/face/in, start_boundary/face/out, start_boundary/face/tantilt, start_boundary/vertex/in, start_boundary/vertex/out, touch_hull/apex/cross/exact, touch_hull/apex/cross/near, touch_hull/apex/enter/near, touch_hull/apex/graze/near, touch_hull/apex/inside/near, touch_hull/edge/cross/exact, touch_hull/edge/cross/near, touch_hull/edge/enter/near, touch_hull/edge/graze/near, touch_hull/edge/inside/near, touch_hull/vertex/cross/near, touch_hull/vertex/enter/near, touch_hull/vertex/graze/near, touch_hull/vertex/inside/near, run/apex, run/edge, run/limit, run/parallel, run/scatter, run/spoke, run/start_apex, run/start_edge, run/start_spoke, run/touch, run/triplane.

**The first failing line of each kind**, with its case, seed, index, `P0`, `d`, start cell, leg, what failed, the reference
and the walk, is in `w616-flight-rs/results/w616-kfirst.txt`: the 33 `W616|kfirst|` records of job s1k4, unchanged, one for
each of the 24 kinds that fail in this sample (a lower bound) and each of flat and warped where it fails. The reference field is not always a chord list: it is
`admissible` for the `midend` failures and for the `chord` failures of `audit` and `gate`, `[]` for `noface`, and `[]` for
the `chord` failures of `touch_hull/*/graze/exact`, where `[]` is the reference itself (no chord expected). The chords of
the walk are rounded to six digits.

* **The rule returns no error on any of these lines, and it loses track length without saying so.** 271 lines that run in
  no surface end with less length in the mesh than they have (195 part of it, 76 the whole chord, up to 1.85 where the
  mesh is 2 wide), all on warped meshes. 1,140 lines that run in a face end (714) or enter (567) in the middle of it, 141
  of them both; 181 of the ends and 127 of the entries are on flat meshes. These are the classes of
  `w616-bound.md` section 8 (a visit of length 0 at a hull point; a line running in a face; mirrored rays on warped
  faces; a ray that leaves at its start: 10 of the failing lines). That task judged 619,814 lines of the same generators
  at 100 per case and found 57,399 failing; the numbers here are of the dump's 8 per case, so a zero in a row is not a result.
* **Flat meshes (warp 0), 475 of the 2,052.** Here the rule is forced on a mesh the tracker would not give it to. That
  task ran warp 0 too, with the same rule name (`w616-bound.md` section 4d, `results/w616-bound-warp0.md`; 40 per case):
  the `audit` and `gate` rows agree exactly with its (83 of 1,728 and 10 of 24, all "chord off": a change of cell at no
  critical point of a line that runs in a face), and it too finds `graze, exact` rays ended at the point on flat meshes
  (421 there; 83 of the `touch_hull` lines here).
* As a check of the wiring: on warped meshes 652 of the 2,487 judged `touch_hull` exact lines fail (26%); that task's
  full run has 23,118 of 93,190 (25%).
* `skipped` is the judge's (a chord within a factor 2 of its merge threshold, or for `run/*` an ambiguous reference).
* The mirror of the `reflect` kinds is the Python harness's; the compiled rule has none and only replays the legs.

**Second table: against the ray `(o, d)`.** `truth.py` runs the unchanged judges twice on the same dumped lines and walks,
once with the harness's reference and once with the reference on the exact line `o + s d` (rationals); only the reference is
swapped, and the bound `B` is unchanged. **Every 0 per kind here too is of this sample** (8 lines per case, 40 per case and
seed for `run/*`; section 1.2), not a property of the kind. Command: `... run.sh 1t`, job `20261223-090217-w616-RUST-truth` (c3d-standard-8,
1,091 s). Its dump hashes to stage 1's value, and its rows for the rule against the rule's own line are those of the first
table (2,052 failing; 214 wrong, 701 chord, 2 repeated, 714 / 567 mid-face, 5 no face, 195 / 76 short).

| reference | walk | judged | failing (on a flat mesh) | lost | wrong cell | chord over B | repeated | ends / enters mid-face | short: part / whole (most) | largest error |
|---|---|---|---|---|---|---|---|---|---|---|
| `fl(o + d)` | rule | 78,092 | 2,052 (475) | 0 | 214 | 701 | 2 | 714 / 567 | 195 / 76 (1.854) | 1.61 |
| `(o, d)` | **rule** | 78,123 | **11,586** (2,610) | **0** | **521** | **9,874** | 117 | 714 / 567 | 423 / 97 (1.854) | 1.61 |
| `fl(o + d)` | today (Python) | 78,093 | 34,495 (3,703) | 22,235 | 1,569 | 10,655 | 9,613 | 2 / 0 | 308 / 237 (2.124) | 229 |
| `(o, d)` | today (Python) | 78,124 | 32,868 (2,796) | 22,255 | 1,619 | 8,959 | 9,622 | 2 / 0 | 277 / 221 (2.124) | 229 |

Per kind, against `(o, d)`. "Same line" counts the dumped lines with `o + d` exact in doubles (21,277 of 78,379): on these
the two references are one line. "Largest error" is of the chord lengths and the outside distance on walks with the right
sequence; a line judged as running in a surface has no length error. "Rule, own line" repeats the first table's failing count.
"Failing" is a line with any of: lost, wrong cell, chord, repeated, ends or enters mid-face, no face (one line may have
several, and the mid-face and no-face counts are not in this table: they are in the results file). A ray short of length is
counted apart and does not by itself make a line fail.

| kind | same line | rule, own line: failing | rule vs `(o, d)`: failing | lost / wrong / chord / repeated | largest error | today vs `(o, d)`: failing | lost / wrong / chord / repeated | largest error |
|---|---|---|---|---|---|---|---|---|
| `audit` | 4301 of 8640 | 83 | 1428 | 0 / 0 / 1428 / 0 | 4.95e-08 | 4652 | 2182 / 586 / 1882 / 566 | 0.874 |
| `enter_outside/apex/aim` | 87 of 480 | 0 | 7 | 0 / 1 / 6 / 0 | 0.494 | 6 | 3 / 2 / 1 / 0 | 0.494 |
| `enter_outside/apex/graze` | 68 of 480 | 18 | 76 | 0 / 0 / 58 / 0 | 2.15e-07 | 61 | 37 / 9 / 15 / 0 | 1.29e-09 |
| `enter_outside/edge/aim` | 42 of 480 | 0 | 45 | 0 / 0 / 45 / 4 | 2.56e-13 | 78 | 53 / 0 / 25 / 1 | 1.05e-13 |
| `enter_outside/edge/graze` | 37 of 480 | 0 | 29 | 0 / 0 / 29 / 2 | 1.47e-12 | 64 | 49 / 0 / 15 / 1 | 9.17e-12 |
| `enter_outside/face/aim` | 67 of 480 | 0 | 5 | 0 / 0 / 5 / 0 | 3.02e-11 | 4 | 3 / 0 / 1 / 0 | 1.52e-13 |
| `enter_outside/face/graze` | 42 of 480 | 0 | 4 | 0 / 0 / 4 / 0 | 1.14e-13 | 2 | 0 / 0 / 2 / 0 | 9.82e-14 |
| `enter_outside/vertex/aim` | 28 of 480 | 0 | 76 | 0 / 0 / 76 / 6 | 8.64e-13 | 111 | 71 / 0 / 40 / 2 | 2.15e-14 |
| `enter_outside/vertex/graze` | 22 of 480 | 0 | 30 | 0 / 0 / 30 / 6 | 1.37e-13 | 76 | 62 / 0 / 14 / 1 | 1.58e-13 |
| `gate` | 38 of 120 | 10 | 10 | 0 / 0 / 10 / 0 | 1.33e-15 | 86 | 62 / 8 / 16 / 6 | 2.04e-13 |
| `in_face/start` | 128 of 416 | 185 | 185 | 0 / 0 / 15 / 0 | 0 | 178 | 136 / 42 / 0 / 0 | 0 |
| `in_face/through` | 161 of 416 | 319 | 319 | 0 / 0 / 33 / 0 | 0 | 201 | 103 / 98 / 0 / 0 | 0 |
| `reflect/apex` | 97 of 480 | 1 | 5 | 0 / 0 / 4 / 0 | 1.29 | 33 | 30 / 2 / 1 / 0 | 1.29 |
| `reflect/edge` | 86 of 480 | 5 | 14 | 0 / 0 / 9 / 2 | 2.69e-12 | 147 | 141 / 2 / 2 / 2 | 9.3e-13 |
| `reflect/face` | 92 of 480 | 0 | 5 | 0 / 0 / 5 / 0 | 2.7e-13 | 39 | 36 / 1 / 2 / 0 | 5.71e-14 |
| `reflect/vertex` | 106 of 480 | 1 | 10 | 0 / 0 / 9 / 0 | 6.43e-12 | 261 | 256 / 2 / 2 / 1 | 3.53e-13 |
| `start_boundary/apex/tan` | 185 of 480 | 213 | 224 | 0 / 19 / 0 / 0 | 3.83e-14 | 143 | 107 / 36 / 0 / 0 | 0.685 |
| `start_boundary/apex/tantilt` | 6 of 480 | 4 | 6 | 0 / 4 / 2 / 0 | 1.86e-13 | 27 | 4 / 22 / 1 / 0 | 1.51e-14 |
| `start_boundary/edge/tan` | 151 of 480 | 141 | 150 | 0 / 5 / 12 / 0 | 1.02 | 248 | 236 / 11 / 1 / 0 | 0.753 |
| `start_boundary/edge/tantilt` | 5 of 480 | 0 | 3 | 0 / 0 / 3 / 0 | 4.6e-13 | 155 | 143 / 7 / 5 / 0 | 8.17e-10 |
| `start_boundary/face/tan` | 158 of 480 | 193 | 205 | 0 / 3 / 9 / 0 | 0.445 | 226 | 186 / 40 / 0 / 0 | 229 |
| `start_boundary/face/tantilt` | 8 of 480 | 0 | 3 | 0 / 0 / 3 / 0 | 1.64e-12 | 33 | 1 / 21 / 11 / 0 | 2.3e-07 |
| `start_boundary/vertex/in` | 61 of 480 | 0 | 1 | 0 / 0 / 1 / 0 | 3.1e-13 | 277 | 277 / 0 / 0 / 0 | 5.05e-14 |
| `start_boundary/vertex/tan` | 141 of 480 | 138 | 151 | 0 / 17 / 12 / 1 | 0.492 | 271 | 263 / 8 / 0 / 0 | 0.492 |
| `start_boundary/vertex/tantilt` | 13 of 480 | 6 | 9 | 0 / 6 / 3 / 0 | 7.91e-13 | 265 | 264 / 1 / 0 / 0 | 9.45e-14 |
| `touch_hull/apex/cross/near` | 39 of 480 | 0 | 174 | 0 / 0 / 174 / 0 | 2.33e-08 | 5 | 2 / 1 / 2 / 0 | 1.04e-12 |
| `touch_hull/apex/enter/exact` | 64 of 64 | 28 | 28 | 0 / 24 / 4 / 0 | 0.447 | 35 | 0 / 27 / 8 / 0 | 0.383 |
| `touch_hull/apex/enter/near` | 5 of 64 | 0 | 37 | 0 / 28 / 9 / 0 | 0.386 | 31 | 0 / 19 / 12 / 0 | 0.386 |
| `touch_hull/apex/graze/exact` | 128 of 128 | 104 | 104 | 0 / 23 / 81 / 0 | 2.78e-16 | 104 | 36 / 18 / 50 / 0 | 1.35e-14 |
| `touch_hull/apex/graze/near` | 25 of 128 | 0 | 24 | 0 / 10 / 14 / 0 | 2e-13 | 56 | 41 / 7 / 8 / 0 | 8.27e-15 |
| `touch_hull/apex/inside/exact` | 128 of 128 | 40 | 40 | 0 / 18 / 22 / 0 | 1.31 | 45 | 0 / 17 / 28 / 0 | 1.31 |
| `touch_hull/apex/inside/near` | 27 of 128 | 0 | 47 | 0 / 14 / 33 / 0 | 1.3 | 40 | 0 / 15 / 25 / 0 | 1.3 |
| `touch_hull/edge/cross/near` | 52 of 479 | 0 | 172 | 0 / 9 / 163 / 0 | 6.36e-07 | 42 | 21 / 0 / 21 / 0 | 2.13e-10 |
| `touch_hull/edge/enter/exact` | 66 of 66 | 22 | 22 | 0 / 10 / 12 / 0 | 1.61 | 25 | 0 / 9 / 16 / 0 | 1.51 |
| `touch_hull/edge/enter/near` | 5 of 57 | 0 | 35 | 0 / 17 / 18 / 0 | 1.05 | 40 | 0 / 18 / 22 / 0 | 1.53 |
| `touch_hull/edge/graze/exact` | 466 of 466 | 261 | 261 | 0 / 23 / 238 / 0 | 3.33e-16 | 261 | 8 / 19 / 234 / 0 | 0.236 |
| `touch_hull/edge/graze/near` | 31 of 462 | 0 | 134 | 0 / 44 / 90 / 1 | 0.877 | 161 | 86 / 12 / 63 / 2 | 0.877 |
| `touch_hull/edge/inside/exact` | 67 of 67 | 33 | 33 | 0 / 14 / 19 / 0 | 1.26 | 36 | 0 / 15 / 21 / 0 | 1.26 |
| `touch_hull/edge/inside/near` | 3 of 72 | 0 | 46 | 0 / 14 / 32 / 0 | 1.39 | 42 | 0 / 13 / 29 / 0 | 1.39 |
| `touch_hull/vertex/cross/exact` | 480 of 480 | 1 | 1 | 0 / 1 / 0 / 0 | 8.88e-16 | 13 | 11 / 1 / 1 / 0 | 1.51e-13 |
| `touch_hull/vertex/cross/near` | 39 of 480 | 0 | 122 | 0 / 12 / 110 / 0 | 2.72e-08 | 86 | 72 / 3 / 11 / 0 | 5.34e-11 |
| `touch_hull/vertex/enter/exact` | 63 of 63 | 36 | 36 | 0 / 36 / 0 / 0 | 2.22e-16 | 41 | 15 / 26 / 0 / 0 | 4.27e-14 |
| `touch_hull/vertex/enter/near` | 6 of 63 | 0 | 37 | 0 / 23 / 14 / 0 | 9.02e-08 | 43 | 13 / 23 / 7 / 0 | 1.11e-09 |
| `touch_hull/vertex/graze/exact` | 480 of 480 | 174 | 174 | 0 / 3 / 171 / 0 | 2.22e-16 | 174 | 3 / 3 / 168 / 0 | 4.33e-14 |
| `touch_hull/vertex/graze/near` | 31 of 480 | 0 | 112 | 0 / 32 / 80 / 24 | 8.44e-14 | 138 | 85 / 7 / 46 / 10 | 5.88e-15 |
| `touch_hull/vertex/inside/exact` | 64 of 64 | 36 | 36 | 0 / 36 / 0 / 0 | 1.11e-16 | 35 | 3 / 31 / 1 / 0 | 7.79e-13 |
| `touch_hull/vertex/inside/near` | 2 of 64 | 0 | 29 | 0 / 23 / 6 / 0 | 4.51e-11 | 43 | 25 / 16 / 2 / 0 | 1.61e-12 |
| `run/apex` | 1322 of 4800 | 0 | 832 | 0 / 0 / 832 / 0 | 3.66e-06 | 2562 | 2157 / 15 / 389 / 1579 | 5.68e-06 |
| `run/limit` | 1317 of 4800 | 0 | 888 | 0 / 0 / 831 / 71 | 2.31e-06 | 3102 | 2528 / 16 / 539 / 2039 | 3.53e-06 |
| `run/parallel` | 1200 of 4800 | 0 | 640 | 0 / 0 / 640 / 0 | 9.69e-07 | 1093 | 567 / 13 / 513 / 484 | 8.19e-07 |
| `run/scatter` | 670 of 4800 | 0 | 69 | 0 / 0 / 69 / 0 | 4.93e-12 | 1573 | 1279 / 31 / 260 / 891 | 6.11e-09 |
| `run/spoke` | 1541 of 4800 | 0 | 1486 | 0 / 52 / 1434 / 0 | 4.69e-05 | 1886 | 966 / 45 / 875 / 665 | 8.3e-06 |
| `run/start_apex` | 1559 of 4800 | 0 | 10 | 0 / 0 / 10 / 0 | 4.9e-12 | 3124 | 3083 / 0 / 35 / 1457 | 9.27e-13 |
| `run/start_spoke` | 1071 of 4800 | 0 | 117 | 0 / 0 / 117 / 0 | 1.07e-08 | 1314 | 125 / 281 / 908 / 39 | 3.85e-07 |
| `run/touch` | 1104 of 3840 | 0 | 525 | 0 / 0 / 525 / 0 | 5.7e-10 | 2693 | 2548 / 8 / 136 / 1876 | 5.99e-10 |
| `run/triplane` | 864 of 4787 | 0 | 2315 | 0 / 0 / 2315 / 0 | 4.9e-06 | 2590 | 103 / 7 / 2480 / 0 | 1.18e-05 |

No failure of the rule on either reference **in this sample** (8 lines per case, 40 per case and seed for `run/*`; six of
these eleven fail with more lines, section 1.2): `start_boundary/apex/in`, `start_boundary/apex/out`, `start_boundary/edge/in`, `start_boundary/edge/out`, `start_boundary/face/in`, `start_boundary/face/out`, `start_boundary/vertex/out`, `touch_hull/apex/cross/exact`, `touch_hull/edge/cross/exact`, `run/edge`, `run/start_edge` (today's model fails on lines of all but `start_boundary/apex/out`;
rows in `w616-flight-rs/results/w616-truth.txt`, which also splits every kind into flat and warped meshes). The first failing
line of each kind against `(o, d)`, for the rule and for today's model, with its case, `P0`, `d`, reference and walk, is in
`w616-flight-rs/results/w616-truth-first.txt`.

* **Repeated zero-length steps: 2 on the own line, 117 against `(o, d)`** (71 in `run/limit`, 24 in
  `touch_hull/vertex/graze/near`). The criterion allows as many as the reference's line has fan events at the point, so it
  moves with the reference; I did not classify these lines.
* **Short of length against `(o, d)`** (423 in part, 97 whole) is every walk that ends more than 1e-9 short of the ray's
  length in the mesh. It includes lines short by little more than that (`touch_hull/apex/cross/near`: 43, at most 2.3e-8;
  `edge/cross/near`: 33, at most 6.4e-7), not only losses of the size seen on the own line.
* **Did the swap reach the in-surface kinds?** The `in_face` rows are the same on both references although only 128 and 161
  of 416 lines are "same line": all 416 lines of each kind run in a surface on `(o, d)` as on `fl(o + d)` (a local count
  with `surface_stretches`), so both are judged by the admissible cells. Of the `audit` lines 96 of 8,640 run in a surface,
  of the `gate` lines 12 of 120, the same on both lines.
* **The `run/*` kinds show no failure on the rule's own line in this sample (nor in section 1.2's, which is no proof that
  there is none); nine of the eleven fail against `(o, d)`.** Against `(o, d)`: `triplane` 2,315 of 4,787, `spoke` 1,486 of
  4,736 (52 wrong sequences, largest 4.7e-5), `limit` 888, `apex` 832, `parallel` 640, `touch` 525, `start_spoke` 117,
  `scatter` 69, `start_apex` 10; `edge` and `start_edge` 0. These kinds aim at grazing contacts, where a turn of the
  direction by the rounding of `o + d` moves a chord by far more than `B`; I did not classify them line by line.

### 1.2 The zeros of section 1.1 are of a sample: the same kinds with more lines

A kind with 0 in section 1.1 had 8 lines per case (40 per case and seed for `run/*`). `zeros.py` runs the 43 kinds with no
failure on the own line again: generators, judges and bound unchanged, rule `flight2x_forced`, seed 1 only, warps 0,
0.00775, 0.05 and 0.2 (no 0.02), both offsets, 60 lines per case, 150 for `run/*`, geometries a to f (a to d for `run/*`).
Command: `bash docs/design/w6/w616-flight-rs/run.sh 1z`, job `20261223-100844-w616-rust-s1z` (c3d-standard-8, 1,855 s).
This is the Python `flight2x`, which stage 1 shows the compiled rule to equal on stage 1's lines; these new lines were
not replayed by the compiled rule. The review's own run (the same parameters, fewer kinds, `run/*` on b to d) found the same
failing counts and first lines on the kinds it ran.

**On the rule's own line, 5 of the 43 kinds fail**, 14 lines, all on warped meshes:

| kind | failing / judged | first failing line: case, index; `P0`; `d` | reference, walk |
|---|---|---|---|
| `touch_hull/apex/cross/exact` | 4 / 2880 | e/0.2/origin, 45; (0.6317729949951172, -0.18212127685546875, -1.084792137145996); (-0.6317729949951172, 0.18212127685546875, 0.0847921371459961) | 1.04934 in cell 0; only the outside piece up to the hull point: **the whole chord is lost** |
| `start_boundary/apex/out` | 2 / 2880 | f/0.2/offset, 38; (101.116845703125, 99.7087890625, 1.3178222656249998); (-0.9993430459072118, 0.025654953054786184, 0.025598827720294603) | 0.00101456 in cell 1; nothing |
| `start_boundary/vertex/out` | 1 / 2880 | f/0.2/origin, 54; (1.814453125, 1.2972005208333333, 0.5113932291666666); (0.24941269641182737, 0.6005836660106674, 0.7596660891403332) | 1.0482 and 0.204776; nothing |
| `start_boundary/vertex/in` | 2 / 2880 | f/0.2/origin, 38; (0.7565104166666666, 0.6617838541666666, -0.111328125); (-0.053125138639101316, 0.9739445928628726, 0.22047596167779715) | 0.0596636 and 0.45495; nothing |
| `reflect/face` | 5 / 2880 | e/0.2/origin, 43, leg 4 (the Python harness's mirror) | "no face to mirror on" |

**Against `(o, d)`, 38 of the 43 fail.** Among the eleven listed in section 1.1 as zero on both references, three fail on
the own line (above, the first three), and three against `(o, d)` only, as a chord over `B`:
`start_boundary/face/in` 2 (first e/0.0/origin line 25, error 5.2e-15), `start_boundary/edge/in` 2 (f/0.0/offset line 52,
2.5e-13), `start_boundary/face/out` 1 (f/0.05/offset line 24, 2.9e-13). Still 0 on both, on 60 or 150 lines per case and
therefore still not shown failure-free: `start_boundary/apex/in`, `start_boundary/edge/out`, `touch_hull/edge/cross/exact`,
`run/edge`, `run/start_edge`.

| kind | judged: own line / `(o, d)` | own line: failing (wrong / chord / repeated) | `(o, d)`: failing (on a flat mesh) | `(o, d)`: wrong / chord / repeated |
|---|---|---|---|---|
| `enter_outside/apex/aim` | 2880 / 2880 | 0 (0 / 0 / 0) | 31 (8) | 3 / 28 / 0 |
| `enter_outside/edge/aim` | 2880 / 2880 | 0 (0 / 0 / 0) | 270 (77) | 0 / 270 / 13 |
| `enter_outside/edge/graze` | 2880 / 2880 | 0 (0 / 0 / 0) | 170 (43) | 1 / 169 / 13 |
| `enter_outside/face/aim` | 2880 / 2880 | 0 (0 / 0 / 0) | 22 (8) | 0 / 22 / 0 |
| `enter_outside/face/graze` | 2880 / 2880 | 0 (0 / 0 / 0) | 30 (7) | 0 / 30 / 0 |
| `enter_outside/vertex/aim` | 2880 / 2880 | 0 (0 / 0 / 0) | 436 (126) | 6 / 430 / 46 |
| `enter_outside/vertex/graze` | 2880 / 2880 | 0 (0 / 0 / 0) | 191 (50) | 2 / 189 / 26 |
| `reflect/face` | 2880 / 2880 | 5 (0 / 0 / 1) | 43 (13) | 0 / 38 / 1 |
| `start_boundary/apex/in` | 2880 / 2880 | 0 (0 / 0 / 0) | 0 (0) | 0 / 0 / 0 |
| `start_boundary/apex/out` | 2880 / 2880 | 2 (2 / 0 / 0) | 2 (0) | 2 / 0 / 0 |
| `start_boundary/edge/in` | 2880 / 2880 | 0 (0 / 0 / 0) | 2 (1) | 0 / 2 / 0 |
| `start_boundary/edge/out` | 2880 / 2880 | 0 (0 / 0 / 0) | 0 (0) | 0 / 0 / 0 |
| `start_boundary/edge/tantilt` | 2876 / 2876 | 0 (0 / 0 / 0) | 23 (0) | 0 / 23 / 0 |
| `start_boundary/face/in` | 2880 / 2880 | 0 (0 / 0 / 0) | 2 (1) | 0 / 2 / 0 |
| `start_boundary/face/out` | 2880 / 2880 | 0 (0 / 0 / 0) | 1 (0) | 0 / 1 / 0 |
| `start_boundary/face/tantilt` | 2869 / 2869 | 0 (0 / 0 / 0) | 17 (0) | 0 / 17 / 0 |
| `start_boundary/vertex/in` | 2880 / 2880 | 2 (2 / 0 / 0) | 4 (0) | 2 / 2 / 0 |
| `start_boundary/vertex/out` | 2880 / 2880 | 1 (1 / 0 / 0) | 1 (0) | 1 / 0 / 0 |
| `touch_hull/apex/cross/exact` | 2880 / 2880 | 4 (4 / 0 / 0) | 4 (0) | 4 / 0 / 0 |
| `touch_hull/apex/cross/near` | 2880 / 2880 | 0 (0 / 0 / 0) | 1066 (339) | 11 / 1055 / 0 |
| `touch_hull/apex/enter/near` | 360 / 360 | 0 (0 / 0 / 0) | 186 (0) | 111 / 75 / 0 |
| `touch_hull/apex/graze/near` | 720 / 720 | 0 (0 / 0 / 0) | 108 (0) | 66 / 42 / 0 |
| `touch_hull/apex/inside/near` | 720 / 720 | 0 (0 / 0 / 0) | 264 (0) | 71 / 193 / 0 |
| `touch_hull/edge/cross/exact` | 2870 / 2870 | 0 (0 / 0 / 0) | 0 (0) | 0 / 0 / 0 |
| `touch_hull/edge/cross/near` | 2841 / 2858 | 0 (0 / 0 / 0) | 1052 (293) | 37 / 1015 / 0 |
| `touch_hull/edge/enter/near` | 322 / 322 | 0 (0 / 0 / 0) | 197 (0) | 76 / 121 / 0 |
| `touch_hull/edge/graze/near` | 2696 / 2758 | 0 (0 / 0 / 0) | 762 (172) | 250 / 512 / 21 |
| `touch_hull/edge/inside/near` | 353 / 353 | 0 (0 / 0 / 0) | 192 (0) | 59 / 133 / 0 |
| `touch_hull/vertex/cross/near` | 2873 / 2880 | 0 (0 / 0 / 0) | 752 (187) | 41 / 709 / 2 |
| `touch_hull/vertex/enter/near` | 358 / 358 | 0 (0 / 0 / 0) | 190 (0) | 132 / 58 / 0 |
| `touch_hull/vertex/graze/near` | 2833 / 2880 | 0 (0 / 0 / 0) | 636 (141) | 185 / 451 / 126 |
| `touch_hull/vertex/inside/near` | 360 / 360 | 0 (0 / 0 / 0) | 183 (0) | 158 / 25 / 0 |
| `run/apex` | 4800 / 4800 | 0 (0 / 0 / 0) | 860 (456) | 0 / 860 / 0 |
| `run/edge` | 3600 / 3600 | 0 (0 / 0 / 0) | 0 (0) | 0 / 0 / 0 |
| `run/limit` | 4800 / 4800 | 0 (0 / 0 / 0) | 929 (479) | 0 / 882 / 61 |
| `run/parallel` | 4717 / 4717 | 0 (0 / 0 / 0) | 640 (276) | 0 / 640 / 0 |
| `run/scatter` | 4791 / 4791 | 0 (0 / 0 / 0) | 52 (0) | 0 / 52 / 0 |
| `run/spoke` | 4732 / 4726 | 0 (0 / 0 / 0) | 1505 (479) | 49 / 1456 / 0 |
| `run/start_apex` | 4800 / 4800 | 0 (0 / 0 / 0) | 11 (0) | 0 / 11 / 0 |
| `run/start_edge` | 3600 / 3600 | 0 (0 / 0 / 0) | 0 (0) | 0 / 0 / 0 |
| `run/start_spoke` | 4673 / 4673 | 0 (0 / 0 / 0) | 106 (0) | 0 / 106 / 0 |
| `run/touch` | 3599 / 3598 | 0 (0 / 0 / 0) | 431 (0) | 0 / 431 / 0 |
| `run/triplane` | 4789 / 4789 | 0 (0 / 0 / 0) | 2318 (434) | 0 / 2318 / 0 |

No line of this run is lost (ends in an error). The counts and the first failing line of each kind and reference are in
`w616-flight-rs/results/w616-zeros.txt` and `w616-zeros-first.txt`.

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
| flicker (A, piece of at most 1e-6, A) | 2,446 | 11,123 | 1,895 | 2,398 |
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
64,004 lines. From the counts per kind, the lines in one group or the other (no usable sequence verdict) are between
233,076 and 243,944 of the grazing set (more than half) and 64,115 of the g family. The unresolved lines of
the grazing set are mostly `rv along spoke` (13,928 line, 7,571 start), `rv spoke from midpoint` (13,457, 12,352), `rv apex
tilt +-1e-9` (11,416, 11,358 line; 5,922, 5,925 start) and `probe off 1e-13 / 1e-9`; of the g family, `apex spoke random
tilt 1e-10` (14,462 line, 7,253 start).

**The 1,336 clear failures of the grazing set, by kind**, with the first line of each (the harness's `W615|example` lines of
job s3mini, committed with both its examples per kind in `w616-flight-rs/results/w616-s3-first.txt`; none is lost or has a
wrong chord sum):

| kind | clear failures | first failing line: face, what differs |
|---|---|---|
| `rv bisector off -1e-6 line` | 376 | 48537: boundary 58 at 454.0470945 against 454.0470929 (1.7e-6) |
| `rv bisector off 1e-6 line` | 302 | 47074: boundary 31 at 256.2228717 against 256.2228699 (1.8e-6) |
| `rv apex tilt 1e-9 line` | 183 | 48708: boundary 107 at 366.7700311 against 366.7700078 (2.3e-5) |
| `rv apex tilt -1e-9 line` | 169 | 44902: boundary 27 at 74.0669298 against 74.0669284 (1.4e-6) |
| `rv bisector off -1e-6 start` | 106 | 110035: boundary 16 at 135.6026080 against 135.6026089 (8.9e-7) |
| `rv bisector off 1e-6 start` | 75 | 47074: boundary 14 at 120.1283809 against 120.1283801 (8.4e-7) |
| `rv spoke from midpoint line` | 51 | 46212: the cell sequence differs (the two sequences are in the file) |
| `rv spoke from midpoint start` | 32 | 47315: the cell sequence differs (in the file) |
| `probe tilt 0e0 off 1e-7` | 24 | 44788: boundary 48 at 394.1840565 against 394.1840527 (3.7e-6) |
| `probe tilt 1e-9 off 1e-7` | 18 | 111266: boundary 16 at 126.4561779 against 126.4561763 (1.6e-6) |
| all | **1,336** | |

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
effect is not limited to the 111 traces of section 3.2: on the dumped lines of stage 1 the same walks fail on 2,052 lines
against the rule's own line and 11,586 against `(o, d)` (section 1.1), and for starts far outside the error against `(o, d)`
reaches 2.5e-3 (section 3.5; the same cause). The choices (exact predicates on a point and a direction, or a second point
farther along the ray so that the relative rounding is smaller) are a design decision of the rule and were not tried. No
bound was changed.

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

### 3.5 Rays that start far outside the mesh

Command: `... run.sh 6`, job `20261223-090226-w616-RUST-far2` (c3d-standard-4, 377 s; rows in
`w616-flight-rs/results/w616-far.txt`). `far.py` builds the review's set (same seeds): on the harness geometries a to f,
warps 0, 0.00775, 0.05 and 0.2, both offsets, a uniform point of the bounding box and a uniform direction, the start moved
back 3e2 to 3e6. Every line is judged twice with the harness's `reference` and unchanged bound `B = 8 eps max(R, 1)`: on
the line through `o` and `fl(o + d)` (the rule's own line) and on the ray `(o, d)`. All 1,339 lines have an unambiguous
reference on both. The compiled rule then replays every walk of the Python rule (`s1.rs`): 1,339 lines, 4,081 steps,
**0 lines differ**, so the `flight2x` numbers are the compiled rule's walks. "Today" is the Python model; `sm-rt` was not run.

**Against the ray `(o, d)`, which is what was asked for:**

| start away | lines | rule: lost / wrong cell / chord over B / outside distance over B | rule: largest chord error | today: lost / wrong cell / chord over B / outside distance over B | today: largest chord error |
|---|---|---|---|---|---|
| 3e2 | 270 | 0 / 0 / 250 / 255 | 2.3e-11 | 2 / 0 / 113 / 42 | 9.0e-14 |
| 3e3 | 283 | 0 / 0 / 273 / 283 | 2.6e-9 | 5 / 0 / 191 / 116 | 8.2e-13 |
| 3e4 | 264 | 0 / 0 / 262 / 264 | 3.2e-7 | 7 / 0 / 239 / 121 | 1.2e-11 |
| 3e5 | 261 | 0 / 0 / 261 / 261 | 2.2e-5 | 9 / 0 / 237 / 102 | 1.6e-10 |
| 3e6 | 261 | 0 / 0 / 261 / 261 | 2.5e-3 | 4 / 0 / 237 / 102 | 9.1e-10 |

**Against the line through `o` and `fl(o + d)`, the rule's own:**

| start away | lines | rule: lost / wrong cell / chord over B / outside distance over B | rule: largest chord error | today: lost / wrong cell / chord over B / outside distance over B | today: largest chord error |
|---|---|---|---|---|---|
| 3e2 | 270 | 0 / 0 / 143 / 17 | 5.3e-14 | 2 / 0 / 243 / 255 | 2.3e-11 |
| 3e3 | 283 | 0 / 0 / 211 / 27 | 4.3e-13 | 5 / 0 / 263 / 276 | 2.6e-9 |
| 3e4 | 264 | 0 / 0 / 260 / 22 | 3.5e-12 | 7 / 0 / 257 / 257 | 3.2e-7 |
| 3e5 | 261 | 0 / 0 / 261 / 23 | 5.6e-11 | 9 / 0 / 252 / 252 | 2.2e-5 |
| 3e6 | 261 | 0 / 0 / 261 / 39 | 4.4e-10 | 4 / 0 / 257 / 257 | 2.5e-3 |

The "today" column of the second table is the distance between the two lines, seen from a walk that stays near `(o, d)`; it
is not an error of today's model. On both references the rule loses no line and takes no wrong cell, and today's model
loses 2 to 9 lines at each distance.

First line of the set on which the rule is over `B` against its own line: geometry a, warp 0, origin, line 1,
`P0 = (-226830.6320634352, 180839.91822984294, -76448.23664147012)`, `d = (0.7561031830571283, -0.6028010106392866,
0.25483115614683693)`: chord on `fl(o + d)` 2.6451416219786728, **chord on `(o, d)` 2.6451416219588744**, the rule
2.6451416220075936, today's model 2.6451416219588744 (B is 3.6e-15). First against `(o, d)`: line 0 of the same case,
`P0 = (-208.17601879727317, -211.8344039092459, -41.13978682587943)`, `d = (0.6913552922154891, 0.7086171641338528,
0.14103040317793847)`: ray 0.6852507139276638, the rule 0.6852507139333232, today 0.685250713927646.

**Two effects, both of the rule as stated and not of the prototype.**

* *Against `(o, d)`, the large one: the cause is `fl(o + d)`, as in section 3.2.* For a start at distance `L` the sum is
  rounded at the size of `L`, which turns a unit direction by about `eps L`; carried back over `L` to the mesh, the line is
  displaced by about `eps L^2`. The largest errors in the table (2.3e-11, 2.6e-9, 3.2e-7, 2.2e-5, 2.5e-3) stand beside
  `eps L^2` = 2.0e-11, 2.0e-9, 2.0e-7, 2.0e-5, 2.0e-3.
* *Against its own line, the small one:* each length is a difference of two parameters rounded at the size of their
  distance from the line's origin, so a chord carries an error of about `eps |P0|` (at most 1.33 `eps |P0|` in this set,
  `|P0|` the largest coordinate).

A rule that reproduces `(o, d)` needs another line definition (section 3.3); moving the line origin near the mesh changes
the line by its own rounding. Neither was tried. The bound is not changed.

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

**The other failing figures of the same output** (rows `ALL` of job s4, reproduced by the review's job
`20261223-075518-w616-RUSTrev2-own`), each as today -> rule:

| set, jitter | lines with zero-length pairs (failures for the cut task's judge) | longest zero run | boundary position off (largest error) | ambiguous sequence failures | flicker (A, piece of at most 1e-6, A) |
|---|---|---|---|---|---|
| g family, 0 | 23,958 -> **35,460** | 5 -> 7 | 0 (3.6e-15) -> **6 (0.463)** | 5,934 -> 8,979 | 0 -> **1,571** |
| g family, 0.1 | 24,355 -> **33,203** | 7 -> 9 | 0 (3.7e-12) -> 0 (3.1e-12) | 4,853 -> 4,049 | 0 -> **401** |
| `rv` edge lines, 0 | 13,739 -> **24,838** | 5 -> 7 | 0 (1.8e-14) -> 0 (1.6e-15) | 11,031 -> 10,214 | 0 -> **420** |
| `rv` edge lines, 0.1 | 17,564 -> **23,768** | 8 -> 9 | 0 (9.9e-10) -> 0 (9.1e-10) | 5,467 -> 104 | 0 -> **72** |

So on a flat mesh the forced rule takes more zero-length steps than today's tracker on every one of the four sets, flickers
where today's never does, and on 6 lines of the g family has a boundary off by up to 0.463. **The 0.463 is unexplained.**
The 6 are of the kinds `g toward edge midpoint line` (2, the largest error among them) and `g toward edge midpoint start`
(4, up to 0.153), all on lines that lie in the surface (no clear failure in either kind), where the judge books a difference
as ambiguous; that is not an explanation of its size.

**The first line of each of these figures** (job `20261223-082746-w616-RUST-s4g`, c3d-standard-4, 468 s; its eight `ALL` rows are those of job s4 to the character, the same stage with one more print in the copied harness,
`patch.py`; no judge changed), in `w616-flight-rs/results/w616-s4-first.txt`: zero-length pairs, the first is of kind `rv along spoke line` for the `rv` edge lines and `g toward
piece vertex line` for the g family (both trackers, both jitters); flicker, `rv bisector off 1e-12 line` (jitter 0) and `rv
bisector off 1e-6 line` (0.1), `g+1e-9 toward piece vertex start` (g family); ambiguous failures, `rv apex tilt +-1e-9
line`, `piece vertex toward g start` (g, 0) and `g toward edge midpoint line` (g, 0.1). The largest position error: `g toward
edge midpoint line`, `o = [0.0, 0.33333333333333326, 0.5]`, `d = [0.6834861261734089, 0.6834861261734086,
0.25630729731502827]`, boundary 1 at length 0.5 for the rule against 0.963087488839953 for the reference; the first of the
`start` kind: `o = [-0.33333333333333337, -0.6666666666666667, 0.25]`, `d = [0.423999152002544, 0.847998304005088,
0.317999364001908]`, boundary 2 at 0.8465023439590872 against 1.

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

Job `20261223-065540-w616-rust-s5b` (Intel Xeon Platinum 8481C; `gate` adds the disk, the build cache and
`tools/cloud/prepare.sh`). One job, one thread, 7 rounds with the two sides interleaved and their order alternating.

**What was measured** (`s5.rs`). The mini BEAVRS mesh, four ray sets chosen before any timing. Families F (through a random
point of a random non-planar interior face) and G (from a random point of the bounding box) with the formulas and seed of
`w615-beavrs-graze`, 20,000 rays each (17,932 different faces in F). The cut task's set, 7,040 intervals, **with its
defect** (section 3.1: half the seeds take one face, half a direction along -z), kept for comparison only. 20,000 rays that
stay in cells with planar faces (start at a flat cell's mean apex, direction drawn from a cube, so not isotropic). Both
sides walk the same rays. The rule's counters are incremented inside the timed pass; its first step decides which cell the
line is in, while today's state is made before the clock starts.

| set | steps per ray | today, median | rule, median | per step today / rule | ratio of medians | ratio, lowest and highest round |
|---|---|---|---|---|---|---|
| family G | 178.14 | 1.806 s (1.743 to 1.870) | 5.993 s (5.934 to 6.066) | 507 / 1,682 ns | **3.32** | 3.24 to 3.43 |
| family F | 182.06 | 2.537 s (2.227 to 2.570) | 5.694 s (5.564 to 5.834) | 697 / 1,564 ns | **2.25** | 2.22 to 2.50 |
| flat cells only | 83.27 | 0.711 s (0.693 to 0.730) | 2.529 s (2.521 to 2.560) | 427 / 1,518 ns | **3.55** | 3.48 to 3.66 |
| cut task's set (defective) | 123.58 | 0.576 s (0.567 to 0.596) | 1.403 s (1.364 to 1.413) | 662 / 1,613 ns | 2.44 | 2.36 to 2.48 |

Time per ray (today / rule): F 126.8 / 284.7 us, G 90.3 / 299.7 us, flat 35.6 / 126.4 us. No ray was lost by either side and
no track length differs by more than 1e-9. Step counts, today and rule: equal on F and on the cut task's set; the rule
took 3 more in 3.56 million on G and 48 more in 1.67 million on the flat set.

**The ratio depends on the ray set and on the job.** The difference between F and G is in today's side (697 against 507 ns
per step; the rule's two figures are 1,564 and 1,682). The cut task's set, also drawn through warped faces, shows the
same slower today side in both jobs (662 against 427 ns for the flat set here, 529 against 324 before), so it goes with how
the rays are drawn and not with their order in the job; **the cause is not measured.** Between jobs on the same machine type
and code, the cut task's set gave 2.70 (job `20261223-024934-w616-rust-s5`) and 2.44 here, and the flat set 3.97 there,
3.75 in the review's job `20261223-042313-w616-RUSTrev-time` and 3.55 here: each difference is larger than the spread of
the rounds inside one job. The review's job, with 7,000 rays from uniform points and isotropic directions (like G), gave
3.46.

**Exact fallbacks per step of the rule.** F: 23.9 edge signs and 2.01 parameters; order or sign decided exactly 3.8e-3,
rounding done exactly 1.3e-3. G: 23.9, 2.01, 4.8e-3, 1.6e-3. Flat: 22.7, 2.00, no exact stage. No edge sign on an exact
zero and no parallel parameter on any set. So on these sets the time is not in the exact arithmetic of the parameters (how
often `orient3d` itself went past its own filter is not counted).

**What a prototype's time can and cannot say.** It does not bound a production rule from either side. Against the
prototype: arrays of structures, its own box tree, faces reached through several indirections, an event list made and
sorted per cell, a double-double parameter for every crossing, no precomputed face data, and on flat cells the full fan
of edge signs where today's tracker has a path of its own (hence the larger ratio there). For it: none of the tracker's
dispatch (actions, regions, complement, instances, the `dyn` API) is in it.

**A range, which is judgment and not a measurement.** Ordinary rays: about **1.3 to 3.5** times today's tracker for the
rule inside `sm-rt`; flat cells: **1.5 to 4** if flat cells run the rule too. The upper ends are what was measured (3.46
and 3.97, each the largest of the c3 jobs). The lower ends assume that a tuned version computes about the edge
orientations today's warped path already computes and adds little for the order of the crossings; nothing here tests that
assumption. For ruling F29 item 3 (every cell of a mixed mesh runs the rule, conditional on this timing; no threshold is
stated there): the number for a flat cell of such a mesh is 3.55 to 3.97 times today's per ray with this prototype (three
jobs), and no measurement says what a tuned one would take.

## 6. Where the compiled rule differs from the document, and what had to be written

* **Perturbation.** The Python's numeric `2^-400 * pert(v)` is not compiled: `eps` is symbolic, every quantity a polynomial
  in `eps` with exact coefficients, its sign that of the first non-zero one. Stage 1 (and the replay of section 3.5) gives it the Python's `pert(v)` and
  compares every step; stages 2 to 5 use `pert` from SplitMix64 of the id. It is **not** the simulation of simplicity of
  today's tracker (`sm_math::sos`), so on an exact zero the two trackers may take different sides.
* **Exact code written for it** (`flight.rs`, about 200 lines on top of `sm_math::exact`): the `eps` polynomial of an edge
  sign, the crossing parameter as a quotient in double-double with an error bound, its exact expansion form, comparison by
  cross-multiplication, and the correctly rounded `fl(s)` (the Python gets it from `float(Fraction)`; `sm_math` has no such
  function). The tie order of two crossings at one exact parameter is the order of the perturbed surface.
* **The fan.** Apex = vertex mean and the area normal with the operations of `sm-rt` `core.rs` `derive`, in the same order.
  Checked: stage 1 asserts the apex bits equal to the Python's on 60 meshes. It was not compared bit for bit with the
  apexes inside a built `MeshTracker` (they are private); on the 20,000 rays of family F on the mini mesh, through 17,932
  different non-planar faces, both walks take the same 3,641,162 steps and no track length differs by more than 1e-9
  (section 5).
* **Own search structures.** Box trees over all faces and over the boundary faces; arrays of structures, not the tracker's
  layout. The start cell is `init_state`'s of today's tracker.
* **Not implemented** (the harnesses do not ask for them): anything of the tracker but `step` with a distance limit on one
  mesh: no reflective or periodic action, regions, complement, instances or the C API.
* **The line.** As the document states, the rule walks `(o, fl(o + d))`, not the ray `(o, d)`. Against `(o, d)` a start far
  outside gives chord errors of about `eps |start|^2` (up to 2.5e-3 at 3e6); against its own line about `eps |start|`
  (4.4e-10) (section 3.5). For near starts see the second table of section 1.1. This is so for the document's rule and the
  compiled one alike.

## 7. Not covered

* The `bound.py` kinds that fail (section 1.1) were judged on the harness geometries only, not run on the mini BEAVRS
  mesh, and the mirror is not implemented in the compiled rule.
* The kind counts of section 1.1 are lower bounds: a kind with 0 there, or in section 1.2, is 0 for the lines run, not for
  the kind. Section 1.2 ran one seed, four warps, and only the kinds that were 0 on the own line.
* That task did not pass its review; the rule is compiled as its document states it.
* The 110 other chord-sum failures, the 1,336 and 4,587 sequence differences and the boundary-position errors of 2.40 and
  1.32 were not classified line by line.
* The judging against `(o, d)` covers the dumped lines of stage 1 (8 and 40 per case) and the far set. The judges of
  stage 2 and of section 3.1 were not re-examined for which line their references are on (section 3.2's is on `(o, d)`).
* Why today's tracker takes 697 ns per step on family F and 507 on family G (section 5), and why the ratio moves between
  jobs on one machine type.
* Far starts (section 3.5) were run on the harness geometries only, not on the mini BEAVRS mesh; no repair was tried.
  `sm-rt` itself was not run on them (the "today" side is the Python model), and the review's first set (1,500 lines, 1e2
  to 1e6 away) was not re-run; only its second set was.
* Meshes: the mini BEAVRS lattice, the slanted block, warped and Kuhn blocks and the harness geometries. No user model.
