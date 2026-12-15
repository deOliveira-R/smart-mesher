# W6-5 combine report (ruling F11)

Base `2fd5b0bb` (main `e3e31cac` plus rulings F10 and F11; main had not moved when the combine started).
Merged with `--no-ff`, in this order:

| task | tip | what |
|---|---|---|
| SIZING | `770e5702` | S1 exact curve distance in the thin-face band (F11 item 1), S6 block scan, S4, S5 |
| TET | `24e6fe3f` | S17 `mean_ratio` with `cbrt(x)^2` (F11 item 2); S20 dropped |
| TRI | `91a422a4` | translation-invariant triangle mesher, A' (F11 item 3) |
| EST | `d3ec6058` | upper-leaning cell estimate (F11 item 6) |

No merge conflicted (not even `Cargo.lock`). Tasks left out: none. Every measurement below is macOS arm64
(rustc 1.99.1) on the loaded laptop (load average 65 to 190 the whole time) unless it says otherwise.

## 1. Per-task attribution of the global pins

Method. Each tip alone was merged on the base (SIZING `fef3719f`, TET `b599a156`, TRI `7c15db4b`, EST
`7c43940d`) and each got, in one target dir, one after another: `tools/bless.sh --check all --no-linux`
(expected, census, golden, rtbench, flat, viewdist), the intake test
(`SM_REFCORPUS_DIR=... cargo test -p sm-cli --all-features --test milestone_w5_intake -- --nocapture`), and for
TRI, EST and the combine also the intake test with `SM_INTAKE_PRINTED=1` and the full `cargo test` of sm-cli
`--test it`, sm-mesher and sm-server (the hand-pinned literals that `bless` does not see). Then the same on the
full combine (`88f8c993`, before any pin edit).

| | expected.txt | census-base.txt | golden, rtbench, flat, viewdist | intake table | sm-cli `it`, sm-mesher, sm-server |
|---|---|---|---|---|---|
| SIZING | unchanged | 0 changed rows | unchanged | **identical**, digest `710088634cdf0acf` (= base, as in `s1-census.md`) | (worker ran them: pass) |
| TET | unchanged | 0 changed rows | unchanged | 1 row: `fx-ref_mini3x3_h2` tet 244147 -> 244148, poly 90146 -> 90143; digest `4ee73973a29ccd75` (= `s17-census.md`) | (worker ran them: pass) |
| TRI | 19 rows move (table in section 2) | 1 row: `w3c_pin\|enclosed.state` | unchanged | 18 mesh rows move; digest `c750eaa691b891de` | 9 tests fail on moved pins (section 2) |
| EST | unchanged | 0 changed rows | unchanged | **identical**, digest `710088634cdf0acf` | pass (130, 158, 143) |
| combine | **equal to TRI alone** (file compare) | **equal to TRI alone** | unchanged | equal to TRI alone except 2 rows (below); digest `148cc695062683a8` | the same failures as TRI alone, the same values |

SIZING moves nothing global, as the S1 census said. EST moves no pinned row (no pinned file holds an estimate or
refusal text); its effect is on budget decisions, section 5.

**Rows of the combine that no single tip explains: two, both TET x TRI.**

- `step-clean-grid-spacer`: TRI alone 37456 tets -> 8522 poly; combine 37457 -> 8523. The same fail counts on all
  12 metrics of the tet and poly meshes (openfoam profile) in both.
- `fx-ref_mini3x3_h2`: TET alone moved it (244147 -> 244148); in the combine it equals TRI alone (245667 -> 91031).

Reading: S17 changes `mean_ratio` in the last bit, and the optimizer takes the other branch at a near-tie in about
1 of 80 corpus meshes (`s17-census.md` section 4). TRI gives different surface meshes, so the tie that flipped on
the mini 3x3 is gone and another one, on the grid spacer, flips instead. Measured: a throwaway merge of TET and TRI
only (base + `24e6fe3f` + `91a422a4`, no SIZING, no EST; release `smesh`) gives grid spacer 37457 tets with the
combine's hashes (`dbd6784cdbd752fb 97df74d09261cab2`; TRI alone `08d085667425b42d df750445027e3881`) and the mini
3x3 245667 tets with the combine's hashes (`ed9fe7275bf9e9f2 e8278fe92ac9ed07`). So both rows are TET x TRI; SIZING
and EST play no part. Same class (ii) as in the S17 census: a different mesh of equal fail counts.

The 17x17 exit deck was also run with each binary (the exit test's script, release `smesh`): SIZING alone 3,524,680
wedges, hashes `ef05c4498fc51634 0e74ba9b81aef51c` (the W6-2 pin); TRI alone 3,531,240, `5f5845765a12fe83
c756d7e30cfdff37`; the combine and the combine after merging main (W6-4) the same 3,531,240 and hashes. So the 17x17
pin moves by TRI alone; S1 does not interact with it.

## 2. Pin table (pin, old, new, task, cause)

Cause of every row below: **TRI** (the translation-invariant triangle mesher, F11 item 3: it accepts the wedge and
triangle pins this moves, once), except the intake rows marked TET.

`tools/platform/expected.txt`, blessed (`tools/bless.sh all --no-linux`; literals followed by bless in
`milestone_w4_poly` PINS[3..4] and `milestone_w5_transport` h_b):

| row | old | new |
|---|---|---|
| `w3a_hybrid\|branch.main`, `mem.state`, `state` | `e88b84229b54a2fb` | `0e49bdb1192c0802` |
| `w3a_hybrid\|layer.meshes` | `b4245ad63b1b8cff` | `90a82fe8a7206a27` |
| `w3a_tet\|branch.main`, `mem.state`, `state` | `64ce5956410bee62` | `3380896db0b55f52` |
| `w3a_tet\|layer.meshes` | `e616868b86cd86d3` | `b2a93813caaa053b` |
| `w4_poly\|branch.main`, `mem.state`, `state`, `print.h_mesh` | `d0bc07e9c294d14a` | `133110b15cf5e145` |
| `w4_poly\|layer.meshes` | `1a29068e10f09990` | `c4c83dae78ae72e3` |
| `w4_poly\|print.h_tet` | `8d59ee6f63b025a1` | `8b69d01883985ee1` |
| `w5_transport\|branch.main`, `mem.state`, `state`, `print.h_b` | `3ebbc4133b609b40` | `18a31f972ded93f6` |
| `w5_transport\|layer.meshes` | `3c5aa3359424218b` | `22825e9e8f7c2668` |

`docs/design/w6/census-base.txt` (blessed, with a `# note:` line): `w3c_pin|enclosed.state` `0804bbbffc493a1a` ->
`608a1e6e33624cb8` (followed into `milestone_w3c_pin` ENCLOSED_HASHES). `enclosed.print.mesh_volume` did not move.

Hand pins (commit `ed70e231`), each value measured on the combine and equal to TRI alone:

| pin | old | new |
|---|---|---|
| `tools/w3c_pin_enclosed.smesh` assert; sm-cli `milestone_w3c_pin` P8 cells and shapes; sm-server `auto_select::pin_enclosed_is_all_tet_in_both_creation_orders` | 733 tets | **741** tets |
| sm-server `auto_select::pin_lattices_through_and_enclosed` | 6647 tets | 6632 tets |
| sm-mesher `prism::the_mini_3x3_deck_gets_the_109480_wedges_of_the_forced_route` (renamed from `_109240_`); sm-cli `milestone_w6_exit` MINI | 109,240 wedges | 109,480 wedges |
| sm-cli `milestone_w6_exit` ASSEMBLY (17x17) | 3,524,680 wedges | 3,531,240 wedges |
| sm-cli `milestone_w4_poly` Q1 eligibility (non-Delaunay faces, interior faces, outside circumcentres, tets) | (10021, 123044, 9277, 62018) | (10056, 121956, 9291, 61475) |
| `milestone_w4_poly` Q4 oracle mismatch count (points further out than OpenMC, inside the band) | 5 | 4 |
| `milestone_w4_poly` Q8 file digests | pin.smrt `9f1bbaeb7ec25d42`, pin.smsh `d1a1470ffca23828` | pin.smrt `bd848ce2a0f8c983`, pin.smsh `5b4cce7a395f8b9c` |
| `milestone_w5_transport` row 5, class counts of the known limit (leg B circumcentric dual refused) | 18 cells: 3 wall-edge, 6 wall-corner, 9 reflex-edge | 20 cells: 2 wall-edge, 11 wall-corner, 7 reflex-edge |

The TRI worker's pin list said 733 -> 747 for the w3c scripts and `cli_full`. The merged TRI-3 gives 741 everywhere
(release, debug and test binaries, the CLI and the server); 747 was probably measured on the alternative TRI-2
(`b2d917f3`, rounded lift on curved faces), which was not checked. The other values of the worker's list were
reproduced.

In-test assertion rows (tolerances asserted inside a crate's own tests, outside `expected.txt` and the hand pins above;
each moved by the task that caused it, the test rewritten to assert the new behaviour, none weakened without a cause):

| test | old | new | cause |
|---|---|---|---|
| sm-scheme-tri `accept_curved::acc4_acc6_cylinder_lateral_face`, uv-area sum against `2 pi h` | relative 1e-13 | relative `perimeter_q sqrt(2) 2^-25 / area_q` = 4.4e-7 (the review rounded it to "about 2.5e-7"; the test computes 4.445e-7 from the formula) | TRI: chart coordinates are snapped to 2^-24 of the unit extent, each boundary node moves by at most sqrt(2) 2^-25 chart units |
| sm-sizing `thickness::field_on_the_annulus_is_the_cap_and_grades_away`, field on the rims | `cap - 1e-12 <= h <= cap + g 3.2e-5` (the sagitta of the 256-gon) | `abs(h - cap) < 1e-12` | SIZING S1: the distance near a curved rim is measured to the arc, not to the inscribed polygon; a tightening |
| sm-scheme-api test `swept_paved_source_is_bulk_plus_boundary_term` (of `estimate::swept_estimate`), two assertions | bare term `(24 + 10) 5` and `6/h^2 + 7` | each times `QUAD_FILL` = 1.4 | EST: the paved-face estimate leans high by the measured fill factor so that it never falls below the actual (F11 item 6) |

Intake table (printed, not pinned; the manifest holds verdicts only). **No verdict flips.** Table digest
`710088634cdf0acf` -> `148cc695062683a8` (combine). Moved rows, cells and fail counts in section 3.

## 3. Moved mesh rows: cells and quality fail counts, before and after

Quality is `mesh.quality(profile: "openfoam")` (six metrics) on each mesh. Before is the SIZING binary (equal to
the base on every row), after the combine binary. The intake rows are re-run with the intake test's own script plus
the quality calls (`introw_q.py`); the milestone scripts with their mesh plus the quality calls. `t:` the tet mesh,
`p:` its polyhedral dual. Only metrics with a fail on either side are listed.

**Rows whose quality got worse (a new fail, or more fails):**

| row | cells (tet -> poly) before | after | fail counts before -> after |
|---|---|---|---|
| intake `fx-ref_mini3x3_h2` | 244147 -> 90146 | 245667 -> 91031 | t:non_orth 26145 -> 27058, **t:interp_weight 106 -> 138**, **t:cell_det 1580 -> 1820 (min 8.9e-7 -> 4.8e-8)**, p:non_orth 163155 -> 163968, p:skewness 16 -> 18, p:interp_weight 10585 -> 11265, p:concavity 6626 -> 6568, **p:cell_det 1234 -> 1542 (min 1.4e-6 -> 4.2e-8)** |
| intake `fx-ref_pin` | 184937 -> 77097 | 185659 -> 77284 | t:non_orth 34507 -> 34514, t:interp_weight 165 -> 191, t:cell_det 2553 -> 2533, p:non_orth 190771 -> 190801, p:skewness 5 -> 6, p:interp_weight 14124 -> 13760, p:concavity 2386 -> 2376, p:cell_det 2020 -> 2039 |
| intake `fx-ref_pin_h2` | 28648 -> 10600 | 29015 -> 10745 | t:non_orth 3307 -> 3375, t:interp_weight 12 -> 11, t:cell_det 185 -> 219 (min 3.4e-5 -> 3.7e-6), p:non_orth 20316 -> 20183, p:skewness 1 -> 2, p:interp_weight 1320 -> 1321, p:concavity 833 -> 813, p:cell_det 148 -> 150 |
| intake `fx-pin` | 117739 -> 29948 | 118209 -> 30019 | t:non_orth 3 -> 2, p:non_orth 1370 -> 1356, p:interp_weight 16 -> 21, p:concavity 4148 -> 4163 |
| intake `fx-pin-thin` | 37104 -> 11263 | 37330 -> 11297 | t:non_orth 246 -> 243, t:cell_det 1 -> 0, p:non_orth 12683 -> 12391, p:interp_weight 469 -> 465, p:concavity 738 -> 744 |
| intake `fx-quadric_cyl` | 6238 -> 1765 | 6004 -> 1690 | t:non_orth 2 -> 0, p:non_orth 17 -> 20, p:interp_weight 6 -> 2, p:concavity 547 -> 557 |
| intake `step-clean-cladded-pin` | 40527 -> 11204 | 40506 -> 11192 | p:non_orth 44 -> 47, p:interp_weight 14 -> 13, p:concavity 200 -> 202 |
| intake `step-clean-grid-spacer` | 37301 -> 8540 | 37457 -> 8523 | p:non_orth 56 -> 39, p:interp_weight 29 -> 24, p:concavity 1590 -> 1604 |
| intake `step-dirty-gap` | 596 -> 202 | 706 -> 246 | **p:interp_weight 0 -> 2** (new fail), p:concavity 204 -> 162 |
| intake `step-dirty-step`, `boolean-step-dirty-step` | 30 -> 27 | 42 -> 25 | p:concavity 4 -> 12 |
| `w4_poly` (milestone, pin deck, tet -> barycentric poly) | 62018 -> 17205 | 61475 -> 16994 | t:non_orth 198 -> 182, t:interp_weight 1 -> 0, t:cell_det 11 -> 5, p:non_orth 5467 -> 5343, **p:skewness 0 -> 1** (max 3.92 -> 4.16), p:interp_weight 48 -> 55, p:concavity 730 -> 742, p:cell_det 20 -> 12 |
| `w5_transport` row 5 (leg B, known limit) | refused dual, 18 non-star cells | refused dual, 20 non-star cells | the refusal stays; the class counts move (section 2) |

**Rows that got better or kept their fail counts:**

| row | before | after | fail counts before -> after |
|---|---|---|---|
| intake `step-clean-pin` | 20348 -> 4722 | 20339 -> 4719 | p:non_orth 5 -> 0, p:interp_weight 3 -> 0, p:concavity 77 -> 76 |
| intake `testkit-torus_R5_r1` | 29962 -> 6898 | 29991 -> 6896 | p:non_orth 10 -> 4, p:interp_weight 2 -> 1 |
| intake `step-dirty-open-shell` | 1271 -> 335 | 1208 -> 324 | p:concavity 210 -> 204 |
| intake `step-dirty-tol-edge`, `cadio-step-dirty-tol-edge` | 1209 -> 323 | 1146 -> 311 | p:concavity 200 -> 196 |
| intake `step-dirty-notch`, `boolean-step-dirty-notch` | 18 -> 20 | 18 -> 18 | p:concavity 6 -> 6 |
| `w3a_tet` | 16338 tets | 16393 tets | none either side |
| `w3a_hybrid` | 6025 cells | 5979 cells | none either side |
| enclosed pin (`w3c_pin_enclosed`) | 733 tets | 741 tets | none either side |
| `w5_transport` leg B tets | 896 | 777 | t:interp_weight 8 -> 0, t:cell_det 7 -> 2 |
| sm-server `auto_select` enclosed 3x3 lattice | 6647 tets | 6632 tets | quality not measured |
| exit test, mini 3x3 wedges | 109,240 | 109,480 | 0 fails in all six, before and after `mesh.preserve_volume` |
| exit test, 17x17 wedges | 3,524,680 | 3,531,240 | 0 fails in all six; non-orth max 61.89 (61.89 before), skewness max 0.536 (0.536), determinant min 0.206 (0.218) |

Reading (inferred): these are tet meshes behind a triangle surface mesh, plus their polyhedral duals. TRI changes
the surface triangulation (it is chart-anchored and snapped now); the tet mesher and the dual follow it. The change
is a different mesh of similar quality, not a uniform improvement or loss: of 23 moved meshes (18 intake rows, 5 milestone scripts), 12 get at
least one more fail in some metric and 11 do not. The largest moves are on the thickness-graded fuel decks
(`fx-ref_mini3x3_h2`: cell-determinant fails +15 % on the tet mesh and +25 % on the dual, worst determinant down by
an order of magnitude). No intake verdict flips: every asserted mesh row still meshes, validates and holds its volume
deficit bound. The wedge route of the exit test has zero fails on both decks. Whether this quality move is accepted
is the user's ruling (F11 item 3, F4 item 3).

## 4. Exit test (definition W), on the combine

`SM_REFCORPUS_DIR=... cargo test --release -p sm-cli --all-features --test it milestone_w6_exit -- --include-ignored --nocapture`
(both tests, one at a time), under `/usr/bin/time -l`:

| deck | wedges | estimate | leg wall (default / 1 thread) | test process user CPU | peak RSS | W1..W6 |
|---|---|---|---|---|---|---|
| `openmc-mini-3x3` | 109,480 | 238,772 (2.18x) | 1.6 s / 1.4 s | 2.8 s (4.1 s real) | 227 MB | pass; volumes against CAD 1.0e-13, fuel 1.2e-15; hashes `264c2f3be0cdd4f2 e4d99d1247caf22a` equal for 1 and N |
| `openmc-assembly-17x17` | 3,531,240 | 7,619,869 (2.16x) | 76.1 s / 146.4 s | 146.9 s for both legs (226 s real) | 5.9 GB | pass; volumes against CAD 2.8e-13, 264 fuel pins 2.4e-15; hashes `5f5845765a12fe83 c756d7e30cfdff37` equal for 1 and N |

Load average 80 before the 17x17, 168 after. One extra 17x17 run outside the test (the same script, release
`smesh`, default threads): 55.4 s wall, 68.6 s user, 5.89 GB, load 117 then 65. The W6-2 figure for the same run was
69 s wall and 171 s user (loaded too); these are loaded-laptop figures, and F9 sets the caps from a quiet machine.

## 5. The cell estimate (EST) and the budget decisions

`estimate_table` (sm-mesher, `--nocapture`, combine, with the corpus): every row has estimate >= actual.

| route | rows | ratio estimate / actual |
|---|---|---|
| map, submap, ogrid, pave + sweep (uniform size) | 25 | 1.00 to 2.33 (limit 2.5; `brick-hole default 0.5` 2.94 is below the 50-cell floor of the check) |
| wedges, trimesh + sweep (uniform size) | 9 | 1.05 to 1.40 |
| tets (uniform size) | 12 | 1.19 to 1.56 (limit 2.0) |
| wedge + tet mix | 3 | 1.18 to 1.46 |
| pin deck, thickness field | 2 | hex 1.90, wedge 2.08 |
| mini 3x3 (corpus) | 5 | hex 1.53 to 1.70, wedge 2.18 |

**Budget decisions that flip** (stock budget 20,000,000; not intake verdicts; listed for the user):

| deck, route | before | after |
|---|---|---|
| **`openmc-assembly-17x17`, `mesh.auto(strategy: "default")` (hex route), thickness field, no z hint** | estimate 15,278,921: **admitted** | estimate 2.939e7: **refused** (`mesh.over_budget`). Actual about 1.93e7 by the extrapolation of `exit-assembly.md`; plan only, measured with both binaries. The way out is `mesh.budget`. |
| `openmc-mini-3x3`, intake printed attempt (tet route) | estimate 2.198e7: refused | admitted; meshed 1,608,488 tets -> 652,325 poly in the combine's printed run (the EST-alone run hit the 240 s cap of a printed attempt) |
| `openmc-pin-layered`, intake printed attempt (tet route) | estimate 4.281e7: refused | admitted; hits the 240 s cap of a printed attempt |
| `openmc-assembly-17x17`, intake printed attempt (tet) | 7.234e8: refused | 1.213e8: refused |
| `openmc-hex-x-7ring`, `hex-y-7ring`, `hex-y-mixed` (printed, tet) | 3.446e8, 3.446e8, 3.272e8: refused | 5.585e7, 5.585e7, 5.407e7: refused |

No intake row that meshed before is refused now (asserted rows and printed attempts). One printed attempt changed
by TRI and the 240 s cap, not by the budget: `testkit-loft_bspline` timed out in the TRI-alone and EST-alone
printed runs and meshed in the combine's (2083 tets -> 523 poly); on this loaded machine the cap decides it. The refusal text now says
"the plan's cell estimate is about N (an estimate, not a count of the cells the run would make)".

## 6. The triangle mesher's class counts (A'), before and after

Method of `instancing.md` section 7: wedge route with `exit-assembly/size_thick_z_wedge.txt` (`mkcase.py ... wedge vtu`),
`dump_plan.smesh` on the ran plan, the weak classes of `classes.py` (shape plus planned edge counts), and each weak
class split by the per-volume cell count read from the vtu `class_entity`. Before = SIZING binary, after = TRI binary
(the combine equals TRI on these meshes).

| deck, field | weak classes | split by cell count, before | after |
|---|---|---|---|
| `openmc-mini-3x3`, thickness field (stock) | 14 | 16 (fuel 3590, 3630, 3670) | **14** (fuel 3650 x 8) |
| `openmc-mini-3x3`, constant field 0.008, 1 axial interval | 7 | 26 | **7** |
| generated 5x5 (`gen_deck.py 5 10`), thickness field | 15 | 22 | **15** |

The "before" figures reproduce the reviewer's 16 and 26 of `instancing.md`. After TRI every weak class has one cell
count, so the class count that bounds the volume copy is the planned count (14 mini, 15 5x5). Equal cell counts are
a necessary condition for "same mesh up to translation", not a proof; the proof for planar faces is TRI's test
(connectivity equal, positions within 8 ulps of the absolute coordinates, translations up to 1e5). Curved faces are
not covered (open item 3). The 17x17 split was not measured.

## 7. What changed, per item

- **S1 (SIZING), exact curve distance** (`sm-sizing/src/thickness.rs`): within four sagittas of a curved rim the
  polygon distance is replaced by the distance to a fitted arc (exact on circles; a second-order fit with error at
  most chord^3 max|dk/ds| / 20 on ellipses and splines; the chord on lines and degenerate fits). Platform `hypot`
  replaced by `fm_hypot`. Worker-measured: field error under 1e-12 on circle rims, 8.1e-8 against a bound of 2.2e-6
  on the ellipse, 5.6e-8 against 3.9e-7 on the spline. Global pins: none moved (section 1), as the S1 census found.
  Also S6 (`PlanarThin::at` block scan, bit-identical by a property test against the linear scan), S5 (batched
  point classification on a face; `sm-topo-api` gains `classify_points_on_face`, additive) and S4 (`iia.rs` key).
- **S17 (TET)**: `mean_ratio` with `fm_cbrt(x)^2`. 1.26x on the tet 2x2 lattice script (Colab, `s17-census.md`). Moves
  one intake row alone, a different one in the combine (section 1), with fail counts identical in both. The crate
  docs now warn that optimizer comparisons are sensitive to last-bit changes. S20 (flip-sweep worklist) dropped.
- **A' (TRI)**: chart anchored at the loop centroid, chart coordinates snapped to 2^-24 of the unit extent, the
  kernel sees positions relative to the anchor (exactly affine for planar faces), the size field is still sampled
  at absolute positions; front grids anchored at the lower corner. Guarantee: planar faces (plane carriers).
- **EST**: `Driver::estimate_cells` errs high (swept: source-face cells times axial count with fill factors; tets
  `12 V w + T`); the refusal text no longer claims a direction. Contract text in `sm-scheme-api` DESIGN.md "W6-5".

## 8. Gate

See the PR for the GitHub jobs. Local (macOS arm64, at the bless commit `00c03976`, load average 80 to 170):

| check | result |
|---|---|
| `cargo fmt --all -- --check` | 0 |
| `tools/ci.sh` (PyYAML from a `--system-site-packages` venv under `target/`) | rc 0, no FAILED line, 2380 s; onethread 51 packages, 225 filters, 787 of 4842 tests |
| default-features step (`cargo test --workspace --exclude sm-py --no-fail-fast`, the `SM_CI_DEFAULT_FEATURES=1` command) | rc 0, 1329 s |
| `crates/sm-py/ci/py.sh` | rc 0 |
| `tools/census/census.sh --no-linux --compare docs/design/w6/census-base.txt` | 0 differing of 300 keys |
| `tools/bless.sh --check all` (with the Linux arm64 container) | every kind unchanged; Linux arm64 container: every `expected.txt` row equal (x86_64 only on the GitHub gate) |
| `tools/ci/onethread.sh --check` | rc 0; no new test pins a value or compares 1 thread with N (the totals line, after the merge of main (W6-4), reads 788 of 4850 runnable tests) |

The Linux rows of `expected.txt` are one value on every platform (C12); the container run confirms the 19 moved
rows on Linux arm64 without a per-platform edit.

## 9. Open items

1. **Quality moves of TRI on tet routes** (section 3): 12 of 23 moved meshes gain fails, the largest on
   the thickness-graded fuel decks. The user rules on accepting them (F11 item 3).
2. **The 17x17 default (hex) route flips from admitted to refused** at the stock budget (section 5); `mesh.budget`
   is the way out. Consequence of F11 item 6 (an estimate that never falls below the actual cannot admit a mesh at
   0.97 of the cap).
3. **Curved faces are not translation-invariant** (TRI-3). TRI-2 (`b2d917f3`) has the fix but moves the default graded
   cylinder tet's worst scaled Jacobian from 0.3417 to 0.3220, below the 0.34 bound in sm-mesher `default_path`.
4. **Newell-plane faces**: TRI's module doc claimed the guarantee for a "plane carrier or Newell plane"; the Newell
   frame is built from absolute coordinates. **Closed in W6-7 FIX:** measured on a tilted carrier-less polygon (126
   against 131 vertices in a translate), so the claim is narrowed to plane carriers and a test asserts a valid mesh of
   the exact area there. The wedge caps have plane carriers.
5. **S4** (`2a11efc5`, `iia.rs`): bit-identical, but 6 % slower on the Colab Linux 9x9 hex and about neutral elsewhere.
   **Reverted in W6-7 FIX** (its tests went with it).
6. **S5 guard**: the batch classification is checked against the view's own answer at the first and last point only;
   a `TopologyView::classify_points_on_face` default with an `Overlay` override (frozen-contract edit) would make it
   exact for overlays. CellComplex, the only other implementation, uses the default.
7. **EST**: face runs are not upper-leaning (`Driver::estimate_face_cells` proposed, not made); the bound is measured
   on the table only (not for inward-refining fields, single-loop pave, the tet cube fallback);
   `SchemeError::OverBudget`'s text in `sm-scheme-api` still says "needs about"; sm-mesher DESIGN.md's "a plan it
   admits therefore has at most `max_cells` cells" should say "on the measured routes".
8. **S20** (flip-sweep worklist) left open for a later wave with its own census.
9. `s17-census.md` ended with its pre-ruling text (closed in W6-7 FIX: it now ends with the ruling line); F11 item 2 accepted S17 and this report records the blessed
   cause (intake digest `710088634cdf0acf` -> `4ee73973a29ccd75` for S17 alone, `148cc695062683a8` for the combine).
10. **W6-BL-29: tet determinant quality on thickness-graded decks** (F12 item 2; sm-scheme-tet, sm-sizing). 12 of the 23
    moved tet meshes gain determinant fails after TRI (worst `fx-ref_mini3x3_h2`, 1,580 to 1,820), and the fails
    were already many before it. Locate where the determinant fails sit (graded band, thin face, pole) and fix at the
    source. Not in `docs/design/w5/backlog-w6.md` (outside the W6-7 FIX ownership, which also lacks W6-BL-26 to
    28); it is recorded in `docs/design/w6/rulings.md` F12.

## Files

Scratch logs: `/private/tmp/claude-501/s/606246766085/scratchpad/w65-combine/` (per-tip `*/bless.log`,
`*/intake*.log`, `*/test-*.log`, quality harness `introw_q.py`, `qmil.sh`, `qcmp.py`, class split `cls/`).
