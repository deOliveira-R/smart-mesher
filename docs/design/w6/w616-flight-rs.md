# W6-16 RUST: the flight-line rule compiled, on the real mesh, and timed (ruling F29 items 1b and 1c)

Base `8c7c3b98`. A prototype in the test tree only (copied there by scripts in the cloud checkout); no file of `crates/`
is changed. Only public decks and constructed meshes. Sources: `w616-flight-rs/`.

## Status

| stage | content | state |
|---|---|---|
| 1 | compiled rule = the Python `flight2x`, line for line | done: 0 of 78,379 lines differ |
| 2 | slanted block: `graze_accept.rs` cases, `graze.rs` probe, `rv_graze.rs` | open |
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
