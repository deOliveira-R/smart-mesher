# W6-16 RUST: the flight-line rule compiled, on the real mesh, and timed (ruling F29 items 1b and 1c)

Base `8c7c3b98`. A prototype in the test tree only (copied there by scripts in the cloud checkout); no file of `crates/`
is changed. Only public decks and constructed meshes. Sources: `w616-flight-rs/`.

## Status

| stage | content | state |
|---|---|---|
| 1 | compiled rule = the Python `flight2x`, line for line | done: 0 of 78,379 lines differ |
| 2 | slanted block: `graze_accept.rs` cases, `graze.rs` probe, `rv_graze.rs` | done: 0 lost, 0 chord sums off; 6 of 2,160 `rv_graze` lines carry a repeated zero step |
| 3 | mini BEAVRS: cut-task line sets and `w615-beavrs-graze` lines, next to today's tracker | open |
| 4 | Kuhn tet control (flat mesh, rule forced) | open |
| 5 | timing, c3-standard-8 | open |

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
fails (section 6).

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

`delta 0` of the probe (flat, the control) makes the two walks differ only in how many chords lie in a face.

**Allocations** (`alloc.rs`, same job, a counting allocator in a test binary of its own, after one warm-up pass): 3,997
rays on a 6x6x6 block of warped hexahedra, 41,645 steps of the rule, 36,883 without and 4,762 with an exact stage,
**0 allocations** in either group. The scratch vectors reach their size in the warm-up.
