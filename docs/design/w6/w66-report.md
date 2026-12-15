# W6-6 report: lattice elements conform (W6-BL-26), the BEAVRS assembly imports (combine)

Base: `2701b107` (main `3d00406c` plus ruling F11). Main did not move. Merged tip: BL26
`27cb7568` (branch `w66/BL26-2`, on top of `33b16723`). Only `crates/sm-csgbrep` changed in the
task; the merge was clean and `Cargo.lock` did not change.

Combine commits on top:
- sm-csgbrep tests and `DESIGN.md` (reviewer should-fix items 1, 2 and 4): the mini BEAVRS is
  compared with OpenMC on the default (reuse) import as well as the flat one; the full BEAVRS
  assembly has its own test against its `oracle.json`
  (`the_full_beavrs_assembly_agrees_with_openmc_at_the_600_oracle_points`); `DESIGN.md` marks the
  cut-order cause as inferred and no longer names an ignored BEAVRS test that does not exist.
- `tools/intake/manifest.json`: the verdict change and `m1_target` 11 (section 4).

**For the user before the merge (F4 item 3): two intake rows change verdict,
`beavrs-assembly` and `fx-ref_beavrs_assembly`, from `refused:csg.merge` to an import, and
`m1_target` rises from 10 to 11 (F5 item 4).** No other pin moved.

## 1. Cause

A lattice prototype is cut by itself. `build_subset` (`partition.rs`) cuts a piece only while a
cell that can own it depends on the surface, so the order of the cuts decides where a wall face
gets extra vertices. That mechanism is inferred, not traced cut by cut, by the worker or the
reviewer. What was measured (reviewer, temporary print of the prototype wall vertices, reverted):
- the fuel prototype has 56 vertices on its x-lo wall and 48 on its x-hi wall;
- only on x-lo: local y = 0.0194 cm at the 12 intermediate-grid z levels (98.025 to 364.725), a
  grid-strap plane meeting the box wall near the corner;
- only on x-hi: y = 1.2401 at z 37.16, 40.52, 411.81, 415.16;
- the guide tube and instrument tube prototypes show the mirror pattern; the y walls agree (44 and
  44);
- the strap is one symmetric union cell (`-11 | 12 | -13 | 14`), so the deck has no asymmetry.

A prototype and its translate therefore held wall faces with equal footprints and different edge
subdivisions, and `merge` refused them (`csg.merge`, Face#36 of cell 1253[0,1,0] against
Face#2071 of cell 1253[1,1,0] on the study's 2x2 deck).

## 2. Fix (F11 item 4: the shared subdivision first)

`walls::share_walls` (new `crates/sm-csgbrep/src/walls.rs`) runs in phase A after all prototypes
of a lattice are cut. It collects the vertices of every wall of every prototype and adds their
images on the opposite wall (the lattice translation). A vertex lying on the walls of several
active axes gets an image for every non-empty subset of those axes (up to 7 in 3D), so a split on a
corner edge reaches the diagonal corner. Then it splits every straight wall edge that has one of
these points in its interior. Points are in element-local coordinates, sorted, and merged within
ten times the model tolerance. Walls that already agree are not touched, so the decks that imported
before keep their hashes. Cost: O(universes) edge splits and no kernel call per adjacency. The
pairwise imprint (the F11 fallback) is not needed and was not built. Two universes whose walls
differ in geometry, not only in subdivision, are still refused
(`walls_that_differ_in_geometry_are_still_refused`).

The corner fix (`27cb7568`) came from the review of `33b16723`: one brick with its (0,0) z-edge
split at z = 0.5, `share_walls(pitch [1,1,1], dims [2,2,1])`, gave 2 splits and 11 vertices; now 3
splits and 12 vertices, and a second call gives 0
(`walls::tests::a_corner_edge_split_reaches_the_diagonal_corner`). The corpus has no such case:
every deck hash is equal between `33b16723` and `27cb7568`.

## 3. Compared with the flat partition (`reuse_lattices: false`)

Reviewer, release build, tip against flat:

| deck | volumes, reuse / flat | faces, reuse / flat | max relative volume difference (sorted by centroid) | vertices / edges, reuse vs flat |
|---|---|---|---|---|
| 2x2 BEAVRS study deck | 165 / 165 | 710 / 710 | 1.9e-12 (total 2920.442 = box) | 789 / 1349 vs 653 / 1213 |
| 3x3 BEAVRS | 375 / 375 | 1542 / 1542 | 4.7e-12 | more on reuse |

Reuse has more vertices and edges than flat because the shared subdivision puts the wall vertices
on both walls of every element and on the outer walls of the array. `tests/it/lattice_walls.rs`
(4 tests) checks a 2x2 and a 3x3 BEAVRS lattice against `reuse_lattices: false`: shared and
boundary face counts, and `model.validate` (only `BoundaryFaceNoKind`).

## 4. BEAVRS numbers

Full BEAVRS assembly (corpus `beavrs-assembly`, the same deck as the fixture `ref_beavrs_assembly`),
default import:

| quantity | value |
|---|---|
| volumes | 12043 |
| faces / shared faces | 46186 / 43599; every other face is on the outer box |
| intake import counts (vertices, edges, faces, volumes) | 41093 76391 46186 12043 |
| model hash (worker probe) | `f83288a7f51a` |
| Fuel 1.6% | analytic 264 pi 0.39218^2 (402.508 - 36.748) to 1e-6 |
| all materials | box 17 x 1.25984^2 x 460 to 1e-9 |
| `model.validate` | only the boundary-kind errors (the import assigns no boundary kinds) |
| OpenMC oracle, 600 points | agrees: at least 595 decided, 0 contested, 0 disagreements, at least 590 lattice-tag checks (asserted; the reviewer counted 600 of 600 and 600 lattice checks) |
| import time | worker: 13.3 s user CPU on a quiet run, 21 to 26 s wall on the loaded laptop; reviewer, quiet: 27.5 s; combine intake rows, loaded laptop: 77.9 s (corpus) and 70.4 s (fixture) wall, budget 900 s |
| peak RSS, import only | 345 MB (worker) |
| before the fix | refused with `csg.merge` after about 10 to 11 s |

Combine run of the three BEAVRS oracle tests (`cargo test -p sm-csgbrep --test it oracle::the_full_beavrs
oracle::the_mini_beavrs`, test profile opt-level 3, loaded laptop): 3 passed in 49.4 s; whole
command 89.4 s wall, 156.9 s user, peak RSS 856 MB.

Mini 3x3 BEAVRS (`crates/sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3`, not a global pin): with
the default import it was refused with `csg.merge` at base and now imports (371 volumes, 1534 faces,
hash `7ab3a7e9c032`, reviewer). It now agrees with OpenMC on both the flat and the default import
(`the_mini_beavrs_imports_flat_with_the_analytic_volumes_and_agrees_with_openmc`).

**What it is not yet:** the printed mesh attempt (`SM_INTAKE_PRINTED=1` runs it; `mesh.auto` tet,
thickness k 0.25) reaches the 240 s printed cap: `mesh timeout` (reviewer, quiet machine, import
27.5 s then the timeout; log `/private/tmp/claude-501/s/606246766085/scratchpad/w66-BL26-review-intake.log`).
The row is not an M2 row (`mesh.assert` false). M1 counts imports only.

## 5. Pin table

Recomputed by the combine at the merge commit, before any edit: `tools/bless.sh --check all
--no-linux` exit 0 and `tools/census/census.sh --compare docs/design/w6/census-base.txt` 0 differing
of 300 keys. **Nothing was blessed; no pin moved.**

| pin | before | after | cause |
|---|---|---|---|
| `tools/platform/expected.txt` (120 rows) | - | unchanged | none |
| `docs/design/w6/census-base.txt` (300 keys) | - | unchanged | none |
| golden files, `hexbox.json` | - | unchanged | none |
| `crates/sm-rt-bench/expected_sha256.txt`, `flat_golden.rs`, `dist.sha256` | - | unchanged | none |
| Linux rows of `expected.txt` | - | not re-run (macOS rows did not move, so no Linux bless; the GitHub gate asserts x86_64) | none |
| intake `beavrs-assembly` | `refused:csg.merge` | `import`, 12043 volumes | BL26 |
| intake `fx-ref_beavrs_assembly` | `refused:csg.merge` | `import`, 12043 volumes | BL26 (same deck) |
| intake `m1_target` | 10 | 11, basis rewritten | F5 item 4, M1 now 11 of 14 |
| intake table digest | (run before the edit: 2 rows failed) | `94e2d71ab6e68d8d`, 80 rows ran, 0 failed | the two rows above |
| sm-csgbrep `oracle.rs` BEAVRS test (in-crate, task) | refusal test | `the_full_beavrs_assembly_imports_conformal_with_the_analytic_volumes`, 12043 volumes | BL26 (`33b16723`) |

Every other intake row has the same outcome as before. The worker's per-deck probe at three
states (base, `33b16723`, `27cb7568`) over every in-repo OpenMC fixture and corpus deck found only
the BEAVRS assembly moving; the 17x17 (`ab1d32ff0e02`, 1131 volumes), the mini 3x3
(`5ddc063f9b94`, 35 volumes), their `_h2` variants, `openmc-triso-lattice` (`0db7df1c3970`, 384
volumes) and every hex lattice keep their hashes, so the exit test's wedge counts do not move.

## 6. Combine gate

Local, macOS arm64, shared laptop, on the combine tree (the merge, the sm-csgbrep test and doc
commit, and the manifest commit):
- `cargo fmt --all -- --check`: rc 0. `cargo clippy -p sm-csgbrep --all-features --all-targets -- -D warnings`: rc 0.
- `tools/ci.sh` (PyYAML 6.0.3 through a `--system-site-packages` venv from the `moose` env
  python): **rc 0**, 1966 s; 5,798 passed, 0 failed, 77 ignored over all `test result` lines
  (cargo test, nextest not installed).
- `SM_CI_DEFAULT_FEATURES=1` step (`cargo test --workspace --exclude sm-py --no-fail-fast`, with
  `W3B_PYTHON` from `tools/ci/w3b_wheel.sh`): rc 0, 1179 s; 4,802 passed, 0 failed, 73 ignored.
- `crates/sm-py/ci/py.sh`: rc 0 (`py.sh: ok`), 191 s.
- After the gate: `tools/census/census.sh --no-linux --compare docs/design/w6/census-base.txt`:
  **0 differing of 300 keys**; `tools/bless.sh --check all --no-linux`: rc 0, every kind
  unchanged (Linux rows NOT CHECKED with `--no-linux`).
- `tools/ci/onethread.sh --check`: rc 0, 51 packages, 225 filters, 788 of 4,837 runnable tests
  (was 4,830: the new walls unit tests, `lattice_walls` and the new oracle test; none is pinned or
  1-vs-N, so no filter is added). The totals comment of `tools/ci/onethread.txt` is updated.
- Intake (`SM_REFCORPUS_DIR=... cargo test -p sm-cli --all-features --test milestone_w5_intake`):
  before the manifest edit, 2 rows failed (`beavrs-assembly`, `fx-ref_beavrs_assembly`: "expected
  refused:csg.merge, but it imported (12043 volumes)"), every other row unchanged, M1 11 of 14;
  after the edit 80 rows ran, 0 failed, digest `94e2d71ab6e68d8d`, M1 11 of 14 against target 11.

Logs: `/private/tmp/claude-501/s/606246766085/scratchpad/ci-w66.log`, `py-w66.log`,
`census-w66.txt`, `w66-combine-default-features.log`, `w66-combine-bless-check.log`,
`w66-combine-onethread.log`, `w66-combine/intake.log` (before the edit), `w66-combine/intake2.log`
(after), `w66-combine/oracle.log`.

## 7. Open items

- The BEAVRS assembly imports but does not mesh yet: the printed tet attempt times out at the 240 s
  cap (section 4). Meshing it at assembly scale is the next lattice item.
- `walls.rs` nits from the review (no hash moves expected, not changed here): (1) the dedup of
  `keep` is O(K^2) through `keep.iter().any`; the points are sorted, so a short window of recent
  kept points would do. (2) A wall edge whose carrier is not a `Curve` is treated as a line and split
  at parameter 0.5 whatever the position: skip such edges or document why 0.5 is valid there.
- The cut-order cause (section 1) is inferred, not traced; a fix at the cause (a symmetric cut
  order) was not tried beyond the study's failed regularize experiment.
- `beavrs-core-2d` is still `csg.too_large` (more than 20000 cells), unchanged.
