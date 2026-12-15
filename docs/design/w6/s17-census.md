# S17 census: `mean_ratio` with `cbrt(x)^2` instead of `pow(x, 2/3)`

Survey item S17 (`docs/design/w6/speed-survey.md`, finding TET 1). The user accepted the change provided a census shows that
the changes are in the last digits only (no different mesh topology, no intake verdict flip).

Base `9709a78e`. Code commit `s17/cbrt-1` (one line in `crates/sm-scheme-tet/src/geom.rs`: `mean_ratio` computes
`let c = (3.0 * v.abs()).fm_cbrt(); sgn * 12.0 * (c * c) / s`; `sm_fmath::FMath::fm_cbrt` is the portable cube root, `libm::cbrt`,
already in `sm-fmath`; nothing hand-rolled, no platform libm). Raw outputs: `docs/design/w6/s17-census/results/`.

## Verdict

**Ruling (added at the W6-5 combine):** F11 item 2 accepted S17 on this evidence; it merged in W6-5 and the intake digest
was recorded with this cause (`docs/design/w6/w65-report.md`). The text below is the census as written before the ruling.

**The user's condition is NOT met as stated.** Most of what moves is last-digit, but two meshes in two different places become a
different mesh, and one of them is on the intake table (a corpus deck). The new meshes are equivalent in quality (nothing got worse,
worst values identical, failure counts identical), but they are not the same meshes. Details below. This is a ruling for the user, not
for me; nothing was blessed.

## What was measured (and where)

| item | machine | what |
|---|---|---|
| hash census, paired | Colab x86_64 Linux, 8 cores (two jobs `s17-census-base`, `s17-census-cbrt`) | `tools/census/census.sh` at the base (geom.rs of `9709a78e`, restored from `s17-census/geom_base.rs`) and at the candidate; `diff` of the two. The geom.rs sha256 of each run is in `results/colab-*/geom.sha` |
| pinned files | this laptop (macOS arm64), candidate | `tools/bless.sh --check all --no-linux` (load average 200+; this check is about hashes, not time) |
| intake table, tests | Colab, both | `milestone_w5_intake` (release, `--nocapture`), `cargo test --release` for sm-scheme-tet, sm-mesher, sm-poly, sm-cli `--test it`; all `--all-features`, no fail-fast |
| tests that need Python | this laptop, candidate | the same `sm-cli --test it` (the Colab leg fails the Python venv step, see below) |
| mesh-level compare | this laptop (macOS), base and candidate binaries side by side | the lattice tet deck, the intake row `fx-ref_mini3x3_h2`, the INT-7 case sets of `sm-scheme-tet` (new probe test) |
| speed | Colab (quiet machine, load 1.3 to 6) | tet 2x2 lattice, 1 thread, user CPU, three runs each |

Inference marks: "measured" is a number from a run; "inferred" is my reading.

## 1. The census (hash population): nothing moves

| group | rows | differing, Colab Linux base vs candidate | differing, macOS (`bless --check`, candidate vs `census-base.txt`) |
|---|---|---|---|
| all groups of `census.sh` | 300 (Linux) | **0** | **0** ("0 changed row(s)") |

`tools/bless.sh --check all --no-linux` on the candidate (macOS): `expected.txt`, `census-base.txt`, `sm-rt-bench/expected_sha256.txt`,
`flat_golden.rs`, `dist.sha256` all `unchanged`; the golden files: nothing differs. **No pinned file would change.**
Linux rows of `expected` were not checked (`--no-linux`). (Measured.)

I infer that the census meshes are small or on paths where the rounding of `x^(2/3)` never changes a comparison.

## 2. Intake table: no verdict flips; one meshed row is a different mesh

Colab, release build, 80 rows ran, 0 failed, both runs. Every row has the same verdict (`ok`, same expect). The **table digest changes**
(`710088634cdf0acf` base, `4ee73973a29ccd75` candidate), because the digest hashes the row text and one row text changed:

| row | base | candidate |
|---|---|---|
| `fx-ref_mini3x3_h2` (9 pins, thickness k 0.25) | meshed tet **244147** -> poly **90146**, deficit 9.946e-16 | meshed tet **244148** -> poly **90143**, deficit 9.946e-16 |

All other 79 rows have identical text (only the wall times differ). The determinism digest of the 11 fast rows (`853ea1a61cf6054f`)
is the same in both runs. (Measured.)

I reproduced this row on macOS with both binaries (`h2.py`; the same script the test builds, plus `mesh.quality`), and the same two
counts come out on macOS, so the change is not specific to Linux:

| | base | candidate |
|---|---|---|
| tets | 244147 | 244148 |
| topology hash | `47d35d14a94e8017` | `66c6b33c8acea8ef` |
| geometry hash | `894089ea437f7c92` | `9343c52ecdb00ea9` |
| non-orthogonality: mean / max / n fail | 25.170580 / 86.72875018907116 / 26145 | 25.170420 / 86.72875018907116 / 26145 |
| skewness: mean / max | 0.1307394 / 0.7484977402028714 | 0.1307397 / 0.7484977402028714 |
| interpolation weight: mean / min / n fail | 0.4095955 / 0.0202052487478688 / 106 | 0.4095950 / 0.0202052487478688 / 106 |
| cell determinant: mean / min / n fail | 0.5481982 / 8.930379414169968e-7 / 1580 | 0.5481985 / 8.930379414169968e-7 / 1580 |
| poly cells | 90146 | 90143 |
| poly non-orth mean / max / n fail | 30.58462 / 89.47116321744384 / 163155 | 30.58485 / 89.47116321744384 / 163155 |
| poly skewness max / n fail | 10.546777524514827 / 16 | 10.546777524514827 / 16 |
| poly concavity max / n fail | 83.18641858625458 / 6626 | 83.18641858625458 / 6626 |
| poly determinant min / n fail | 1.3577994960983217e-6 / 1234 | 1.3577994960983217e-6 / 1234 |

Classification: **class (ii), a different mesh** (one more tet, different connectivity, three fewer polyhedra). Worse, better or
equivalent: **equivalent**. Every worst value (min or max of each metric) and every failure count are identical to the last digit; the
means move by at most 1e-5 relative (the means are over 5e5 faces, so one cell more or less shifts them at that size). That the worst
values and the fail counts do not move is the measured fact; "equivalent" is my reading of it. Whether any test pins `244147` or
`90146` was checked: no test failed, so none does (the intake assertion is the verdict and the deficit bound).

## 3. Tests: nothing fails because a pinned value moved

| suite | base (Colab) | candidate (Colab) | candidate (macOS) |
|---|---|---|---|
| sm-scheme-tet `--all-features` | pass (22 + 112) | pass (22 + 112) | pass (22 + 111), also `RAYON_NUM_THREADS=1` |
| sm-mesher | pass (135) | pass (135) | not run |
| sm-poly | pass (147) | pass (147) | not run |
| sm-cli `--test it` | 6 FAILED, 115 passed | the same 6 FAILED, the same 115 passed | **121 passed, 0 failed** |

The six sm-cli failures on Colab are the same in both runs and have nothing to do with S17: they are the Python legs
(`ensurepip` fails in the Colab venv: `milestone_w3b`, `w3c_pin`, `w4_pin` x2, `w4_poly`, `w5_transport`). Because those are exactly the
milestone tests that carry pins, I ran the whole `sm-cli --test it` again on macOS at the candidate: all 121 pass. No in-crate pin of
sm-scheme-tet changed, and I edited no test pin. `cargo clippy -p sm-scheme-tet --all-targets --all-features -- -D warnings`,
the `--lib --all-features -- -D clippy::disallowed_methods` run, and `cargo fmt --all -- --check` are clean.

## 4. Where the mesh itself changes: the tet 2x2 lattice and the sm-scheme-tet case sets

Two checks beyond the census, because the census is blind here:

**(a) The speed workload itself (549078 tets).** Base and candidate, macOS binaries, `mesh_stats.sh`: identical `topology_hash`
`82297f21f1412469`, `geometry_hash` `ecd13e849e28d90a`, identical volume, identical value of all six quality metrics (counts, means, mins,
maxes, warn and fail counts). **Class (i), actually bit-identical** (this is stronger than "last digits"). Colab: 549078 cells in all six runs.

**(b) The `sm-scheme-tet` INT-7 cases** (4 good meshes, 49 relief-cube sweep cases; new `#[ignore]` probe
`crates/sm-scheme-tet/tests/it/s17_probe.rs` (an ignored diagnostic in the crate test binary), full output in `results/probe-*.txt`, table in `results/probe-compare.md`). Release build, 53 cases,
1 thread; the candidate gives the same output for 1 and 4 threads, and the base the same for 1 and 4:

| class | cases |
|---|---|
| identical tets and points (bit for bit), `TetStats` min and mean ratio differ in the last 1 to 2 digits | **50** (largest relative difference of the two stats: 7.8e-16 on `min_mean_ratio`, 4.8e-16 on `mean_mean_ratio`) |
| same tets, 1 to 5 points moved by 2e-16 relative (one rounding step) | **2** (`relief n12 seed2 d0.97`, `relief n12 seed3 d0.9`) |
| **different mesh** | **1**: `relief n12 seed4 d0.6` |

The different one: same point count (1283) and tet count (4825) but different connectivity and 182 points moved by up to 0.28 relative.
Base `min_mean_ratio` 4.9454460211956380e-2, candidate 4.9454460211956354e-2 (equal to 5e-16); `mean_mean_ratio` 0.7477935 against
0.7477617 (-4.2e-5 relative); `min_dihedral_deg` and `max_radius_edge` identical. Worse or better: equivalent on every statistic the crate
reports (the mean ratio is 4e-5 lower: if anything marginally worse; I would not call that a change in quality).

This is the mechanism the task warned about: `cbrt(x)^2` differs from `pow(x, 2/3)` in the last bit, a quality comparison in the
optimizer goes the other way once, and the optimizer takes another branch. It happens in 2 of 53 stress cases of the crate, in 0 of
the 300 census rows, in the 549k-tet lattice not at all, and in 1 of 80 intake rows (the 244k-tet 3x3 lattice with the thickness field).

## 5. Speed

Colab, release build, tet 2x2 lattice (`gen_deck.py 2 0.5`, `gen.py ... thick:0.25:0.00035:0.65 run`, import + size field + `mesh.auto` +
`mesh.run`), `RAYON_NUM_THREADS=1`, user CPU seconds from `getrusage`, 3 runs each, load average 1.3 to 6 on 8 cores (`uptime` is in
`results/colab-*/uname`).

| | run 1 | run 2 | run 3 | mean |
|---|---|---|---|---|
| base | 69.4 | 69.2 | 69.9 | **69.5 s** |
| candidate | 55.6 | 55.4 | 54.8 | **55.3 s** |

Ratio **1.26x** on the whole script (prediction of the survey: 1.30x on auto + run, about 1.15x on all of T; this is the 2x2 script
upto `run`, so it is the same quantity as "T up to run" and lands between the two). On this laptop (load average 120 to 220 the whole
time, so only an indication) the same script with the extra info/validate/quality calls gave 63.5 s against 44.8 s user CPU.

## 6. Reading

- Measured: 0 of 300 census rows move (macOS and Linux), no pinned file would change, no intake verdict flips, no test fails because of a
  pin, the speed workload's mesh is bit-identical, speed 1.26x.
- Measured: 1 intake row (`fx-ref_mini3x3_h2`) and 1 of 53 crate stress cases become a different mesh with equal worst values.
- Inferred: this will keep happening at a low rate on any large tet mesh (about 1 in 80 corpus rows here). The optimizer is a
  discrete-choice procedure, so a one-bit change in a quality value can flip one choice. The new meshes are not worse.
- The condition "last digits only" is not strictly met. The choices for the user: (1) accept the change on the evidence that the
  different meshes are equivalent and nothing pinned moved (the intake digest would change; the manifest does not pin
  the counts, so only the printed table differs); (2) refuse it. The choice is the user's. I did not bless or edit anything.

## Files

`docs/design/w6/s17-census/`: `run.sh` (the Colab job body), `geom_base.rs` (base `geom.rs`, copied over for the base job),
`mesh_stats.sh`, `h2.py`, `cmp_probe.py` (the comparisons above), `results/` (raw outputs). The probe test is
`crates/sm-scheme-tet/tests/it/s17_probe.rs` (an ignored diagnostic in the crate test binary).

**Ruling.** F11 item 2 accepted S17; the intake table digest was blessed with that cause (`710088634cdf0acf` -> `4ee73973a29ccd75` for S17 alone; see `w65-report.md`, open item 9).
