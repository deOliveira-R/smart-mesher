# W5-INT-DEFAULTS: default-change candidates, measured (W5 OR-j)

Base `0e14b968`. Everything new in W5 is opt-in (W5 OR-j); this note measures each candidate for
a default change and says which flips the proposal branch `w5int/defaults-proposal-1` carries.
That branch is **not merged by the workflow**: the user decides.

**Recommendation in one line.** Flip `align_seams` (one commit, 11 census keys, all `w4_poly`).
Do **not** flip ogrid `orth` (it breaks the mirror symmetry of the pin lattice and costs time;
needs a fix first), tet `delaunay: protect` / CONFORM (worse on multi-region decks, large cost,
gain only on single volumes), the `thickness` sizing (there is no default `tol`/`h_max` to give
it), or the circumcentric dual (E2: stays opt-in; the data supports E2).

Method. A release `smesh` built at the flipped tree, with every candidate toggled by an explicit
parameter (so "before" and "after" come from the same binary). Census:
`tools/census/census.sh --no-linux --compare docs/design/w5/census-base.txt`, macOS arm64 only.
All timings were taken on a host at load average 100 to 500 (other agents building), so they are
indicative, not benchmarks; the cell counts and quality numbers are exact.

## 1. `align_seams` default true (import_openmc), RECOMMENDED

Code: `crates/sm-csgbrep/src/op.rs` (`o.align_seams.unwrap_or(true)`). Option stays; `false`
gives the W4 behaviour. CLI: `--align-seams` stays, `--no-align-seams` is added (conflicts with it).

**Benefit.** The OpenMC `pin` deck imports with one vertex and one seam edge per circle level,
so `mesh.auto(strategy: "hex_only")` works and `mesh.preserve_volume` gives every region its
closed-form volume to 1e-12 (`crates/sm-csgbrep/tests/align_seams.rs`, aligned arm). At the W4
default the hex chain is impossible (two vertices per circle, "TR-PINHEX"). Entity count of the
import (created ids, aligned vs W4 turned seam; same deck, same options otherwise):

| deck | W4 | aligned |
|---|---|---|
| pin, ref_pin, ref_pin_h2 | 94 | 76 |
| quadric_cyl | 51 | 45 |
| placed_z | 174 | 168 |
| lattice2d | 450 | 414 |
| lattice_xf | 359 | 335 |
| ref_mini3x3, ref_mini3x3_h2 | 652 | 538 |
| ref_assembly17, ref_assembly17_h2 | 19916 | 16538 |
| ref_beavrs_assembly | 270265 | 250994 |
| deck_o, disconnected, grammar, nested, the random_ray cubes | unchanged | unchanged |

(decks that refuse in both arms, e.g. lattice3d, rotations, are not listed.) Import time:
no systematic change on the small decks (0.03 to 0.4 s either way); `ref_beavrs_assembly` read
81 s (W4) and 122 s (aligned) in one noisy run on a loaded host, `ref_assembly17` 1.34 s vs 1.17 s,
so the cost is not established; re-time on a quiet machine before merging.

**Risk.**
1. Every cylinder deck's hash moves (below). Anything keyed to the W4 seam moves with it: the
   `tools/w4_poly.smesh` interval rule (`6` on the short arc, `30` on the rest) now gives 30 equal
   intervals per circle; the tet mesh of that deck changes (non-Delaunay faces 9056 of 113300 at
   `673fd1b`, 9437 of 113711 aligned; outside circumcentres 8833 -> 8858 of 57341; barycentric either way).
2. The thin-gap tet chain on `ref_pin_h2` still refuses at the default size, with another text
   ("all 1 boundary nodes coincide" instead of "loop with fewer than 3 nodes"); the thickness
   sizing still rescues it.
3. **Defect (pre-existing, found by the E7 investigation, not fixed).** The two oracle points
   (r = 0.3972 and 0.3977, apothem of the ideal 30-gon 0.39781) read "void" instead of "fuel"
   because of a seam-band gap in the surface triangulation of the periodic cylinder face. What is
   right: the circle edge nodes are exactly the ideal 30-gon (30 nodes at z = -2, angles
   k * 12 degrees, r = 0.400000000), the interval rule and the import are right, the locator is
   right (the tet mesh itself says void). What is wrong: on the tet mesh the cylinder surface has
   an empty band around the seam edge, no surface nodes in 350-360 degrees and only the 15
   seam-edge nodes in 0-10 degrees, against about 50 nodes per 10 degrees elsewhere. Every wide
   lateral facet has one vertex on the seam at 0 degrees: the widest span 33.8 degrees (r = 0.4),
   32.5 (0.42), 28.6 (0.46); 578 / 466 / 371 lateral facets span more than 13 degrees. A 33.8
   degree chord has sagitta 0.4 (1 - cos 16.9 degrees) = 0.0173, about 7 times the script's
   curvature tolerance 0.0025 (which allows about 12.8 degrees), so the sizing field is violated
   along the seam. The two points (349.3 and 353.9 degrees) lie in that band (e.g. point 1:
   fuel-side facet from 344.60 to 0 degrees, a 15.4 degree chord, apothem 0.39639 < 0.39723). The
   same script with `options {align_seams: false}` reproduces the W4 pins exactly (h_model
   b0cddbd5, h_tet 7a49f60f, h_mesh 2d851769) and shows the same hole at the W4 seam (1 rad =
   57.3 degrees): bins 40-70 degrees hold 9/15/3 nodes, the widest facet spans 32.9 degrees with
   a vertex at 57.3, 588 facets span more than 13 degrees. So the defect predates the flip; the
   flip moves the hole from 57.3 to 0 degrees. Suspected location: the seam handling of the
   periodic-face chart in `sm-scheme-tri` (related to W6-BL-5, also a periodic face). The mesh
   stays inscribed (no point reads further in), no volume check is affected.
   `milestone_w4_poly` carries `MAX_FACET_HALF_SPAN` as an allowance for this defect, not as a
   geometric bound; the mismatch count pin goes 3 -> 8 because of it. **Escalation to the user**
   (E7 says fix the cause): a mesher fix moves hashes beyond the 11 E7 census keys (plan section 7,
   OR-au), so either fix it in W5d with a listed hash move, or file it as W6 backlog item
   W6-BL-21 (proposed text: "periodic cylinder face surface triangulation has a node-free band
   around the seam edge, facets up to 33 degrees, sizing field violated; sm-scheme-tri; evidence
   `int/defaults.md` section 1 risk 3").
   **Resolved (E9, W5d round 2; commits `05ba7ff6`, `75788e3b`):** the fix seeds rows of Steiner
   points over long fixed segments in `sm-scheme-tri` refinement, `tools/w4_poly.smesh` uses 36
   intervals, the milestone is strict again (oracle mismatch pin 5) (E9 asked for 3 or lower; 5 is merged, and all 5 points are further out inside the 10-degree interval band, r between apothem and circle, which the strict band check asserts). W6-BL-21 is closed.

**Moves.**
- Census keys (11, all `platform`, all in `tools/platform/expected.txt`): `w4_poly.branch.main`,
  `.layer.intent`, `.layer.meshes`, `.layer.model`, `.mem.state`, `.print.h_auto`, `.print.h_mesh`,
  `.print.h_model`, `.print.h_sized`, `.print.h_tet`, `.state`. New values (macOS arm64):
  `h_model 1bab8cdd9043ab85cd5f49b89c182e69400f535fffa36385420063e917a3cfd3`,
  `h_sized 58651b83235283f3b548f4f4fa7dd1128d3828bb207292ffd4aacec24656acb3`,
  `h_auto 6da989a70e54e395328cc5dc6c7201dea8ecb87b005664985ff3724f64480ebf`,
  `h_tet 121f7ec8568d0a2360d7ea02a5b336f7ffb7550e340036592fda6df02fdf6e44`,
  `h_mesh = state = branch.main = mem.state f31fffd431628de7eac1ed7a7d021c7f6b6e0c08d6ac81474aa8c0cb3051f05f`.
  Linux values must be re-pinned from CI by the combine.
- No other census group moves: not `golden-reviewed`, `csgio`, `export`, `poly`, `rtbench`,
  `flat_golden`, `conformance`, `dagmc`, `w3c_pin`, `p0_rows`.
- Test pins in `crates/sm-cli/tests/milestone_w4_poly.rs` (the five `h_*` pins, the `pin.smrt`
  and `pin.smsh` digests `6ce974eb...5500`, `4dfd0a4f...66ac`, mismatch count 8, `HALF_ANGLE`
  becomes `pi / 30`), `crates/sm-cli/tests/csg_cli.rs` (the flag test), `crates/sm-csgbrep/tests/
  oracle_mesh.rs` (16 nodes per circle, chord 0.2341), `crates/sm-mesher/tests/size_thin.rs`
  (refusal text), `crates/sm-csgbrep/tests/align_seams.rs` (the "W4" arm passes
  `align_seams: false` explicitly). All edited on the proposal branch.
- Goldens: `cargo test -p sm-mcp` (tools.standard.txt, transcripts) and `-p sm-server`
  pass unchanged with the flip, so the catalog text does not carry the doc comment. Expected to
  change in the combine only if it regenerates descriptions: the `align_seams` description in
  `ops.pyi` (`gen_stubs`) and the protocol catalog. Unverified: `gen_stubs` was not run.
- `tools/platform/expected.txt`: the 11 rows above (not edited here, C3).

## 2. ogrid `orth` default true, NOT recommended yet

Code tried: `crates/sm-scheme-ogrid/src/scheme.rs` (`q.orth.unwrap_or(true)`).

**Benefit (measured, control pin deck, 4 regions, 36 intervals, size 0.3, hex_only + VOLFIT):**

| | non-orthogonality mean / max | skewness max | cells | convex | volumes |
|---|---|---|---|---|---|
| orth false | 5.04 / 44.61 deg | 0.806 | 4797 | all | closed form, 1e-12 |
| orth true | 4.02 / 26.07 deg | 0.927 | 4797 | all | closed form, 1e-12 |

26.07 meets the E4 bound (30 degrees); 44.61 does not.

**Cost and risk (all measured).**
1. Time of that deck: 0.55 to 0.8 s -> 2.8 to 6.9 s (the pattern search; loaded host).
2. **The relaxation is not mirror symmetric.** `milestone_w4_pin` row H5 (reflection of the 3x3
   lattice in x and y) fails with orth on: "reflected node [...] is not a node". A product
   guarantee of W4.
3. Selection interaction. The kernel doc says `orth` keeps the counts; the selector does not:
   `select::annulus` scores the relaxed candidates, so it picked one radial ring instead of two
   on the W4 pin decks (cells 2160 -> 1728, 400 -> 320, 1998 -> 1566 on `w4_pin_ogrid`,
   `w4_pin_enclosed_hex`, `w4_regions`) and, in
   `the_score_follows_the_size_ogrid_where_it_is_good_pave_where_it_is_not`, made ogrid lose to
   pave (relaxed corner Jacobian only has to stay above 0.3, the selection limit is 0.5).
   Fix tried, passes all `sm-scheme-ogrid` tests with the W4 counts: select on the plain
   annulus, relax only the winner, keep the plain one when the relaxed one is unacceptable.
   It does not fix item 2. A micro-fix of that kind belongs in `sm-scheme-ogrid` (owner task)
   together with a symmetric relaxation; the flip waits for both.

**Moves if flipped (with the select-then-relax fix, census run on that tree, 18 keys, all
`platform` and in `expected.txt`)**: `w4_pin_ogrid.*`, `w4_pin_enclosed_hex.*`, `w4_regions.*`,
each of `branch.main`, `layer.meshes`, `mem.state`, `print.h_linear`, `print.h_mesh`, `state`
(cell counts unchanged). Without the fix (selection on relaxed meshes) 21 keys move including
`print.cells` of the three decks. `milestone_w4_pin` pins (4 hashes, H5 fails) and
`milestone_w4_regions` raw digests move too.

## 3. Tet `delaunay: protect` and CONFORM default on, NOT recommended

Code tried (patch, not on the proposal branch): `TetParams.delaunay` default `Protect` with a new
`off` value; `mesh.run` default `conform {protect: true, max_rounds: 6}` on every volume run whose
mesh has tets. No census run (the flip is not proposed); rows that run the tet scheme at its
default and would move: `w3a_tet.*`, `w4_poly.*` (already moved by seams), `w3c_pin.enclosed.*`
tet rows, `conformance|emitted.w3a_tet.smesh`, `poly|acc7.tet_*`, `dagmc|tet_two_volumes.*`;
`mesh.run` would also gain a `mesh.run.conform` info diagnostic (and a residual warning) in every
tet transcript, moving session goldens. Unverified list.

Measured (`encroached` = wall triangles with a node in their diametral ball; `nd` = non-Delaunay
interior faces; `oc` = tets with outside circumcentre; "default" = protect + conform):

| deck | variant | tets | nd | oc | encroached | skew max | time |
|---|---|---|---|---|---|---|---|
| cylinder r1 h2, curvature, h_max 0.5 | W4 (off) | 810 | 82 | 10 | 12 | 0.48 | 0.4 s |
| | protect | 835 | 0 | 1 | 2 | 0.70 | 0.3 s |
| | protect + conform | 920 | 0 | 0 | 0 | 0.86 | 1.2 s |
| | conform only | 1136 | 107 | 9 | 9 | 0.45 | 8.3 s |
| same, h_max 0.25 | W4 | 4449 | 250 | 10 | 10 | 0.51 | 1.5 s |
| | protect (= default) | 4558 | 0 | 0 | 0 | 0.89 | 1.4 s |
| | conform only | 4449 | 250 | 10 | 10 | 0.51 | 8.0 s (no progress) |
| OpenMC pin deck (`w4_poly`, 4 regions, 57k tets) | W4 | 57341 | 9437 | 8858 | 8253 | 0.64 | 16 s |
| | protect | 57300 | 8680 | 8482 | 7602 | 0.98 | 20 s |
| | conform only | 57341 | 9437 | 8858 | 8253 | 0.64 | 36 s (no progress) |
| | protect + conform | 57300 | 8680 | 8482 | 7602 | 0.98 | 93 s |

Reading. On a single volume `protect` (plus CONFORM for the last few) gives a Delaunay mesh
with a valid circumcentric dual, at +2.5 to +14 percent cells and about +0.4 in maximum
skewness. On the multi-region pin deck it removes about 8 percent of the non-Delaunay faces,
still leaves the dual invalid, raises maximum skewness 0.64 -> 0.98 and volume ratio 8.6 -> 30,
and CONFORM never converges (encroachers are interior nodes, which wall refinement cannot move)
at 5.7 times the time. CONFORM alone never helps. So the default would make multi-region decks
worse and slower for a benefit only the opt-in circumcentric dual uses (section 5).
Recommendation: keep both opt-in; document `delaunay: "protect"` for single-volume transport
meshes (E4 leg B).

## 4. `thickness` sizing as default, NOT recommended

Step 1 of SIZE-THIN supports the function, not a default: it needs `tol` and `h_max`, and the
survey's choices (`tol` = smallest extent / 200, `h_max` = diagonal / 8) are per deck. There is
no default sizing to replace: with no `mesh.default_size` the tet chain refuses all three pin
decks below ("loop with fewer than 3 nodes").

Tet `mesh.auto` + `mesh.run`, `tol 0.0025`, `h_max 2.0` (`k 0.25` for thickness; loaded host):

| deck | no sizing | curvature | thickness | thickness, tol 0.00035 |
|---|---|---|---|---|
| ref_pin_h2 (gap 0.0084) | refused | refused | 40277 tets, valid, 202 s | 299613 tets, valid, 47 s |
| pin (gap 0.02) | refused | 61928 tets, valid, 57 s | 61611 tets, valid, 40 s | 774481 tets, valid, 335 s |
| ref_pin | refused | refused | 311273 tets, valid, 76 s | timeout (400 s) |

Thickness is never coarser than curvature and rescues the thin-gap decks; it is also the way to
get 0.3 to 0.8 million tets without asking. A default would have to pick `tol`/`h_max` from the
model (the survey heuristics are a candidate) and would move every default-sized tet run: a W6
decision, not part of this flip.

## 5. Circumcentric dual as the `to_poly` default (E2: stays opt-in), measured only

`mesh.poly_info.dual_eligibility`: the `w4_poly` pin deck is ineligible under every variant of
section 3 (non-Delaunay faces 8680 to 9437 of 113k; outside circumcentres 8482 to 8858 of 57k),
so a circumcentric default would fall back to barycentric or fail on the OpenMC pin decks. The
single cylinder is eligible only with `protect` (0 / 0 of 8681 faces and 4558 tets at h_max
0.25; without it 250 and 10). The data supports E2: circumcentric stays opt-in, together with
`delaunay: protect`, for single volumes.

## 6. Already applied: OR-aq (mixed rectangular + hex lattice reuse), listed

In a3 INT-HEX-PERF: under the default `reuse_lattices`, decks with both rectangular and hex
lattices take the reuse path. Their topology and hash differ from W4. No census, expected or
golden row moves (no committed deck is mixed; volumes analytic to 1e-9). It is a default-path
change under OR-j and is listed here for the user next to the flips above.

## The proposal branch

One commit on `w5int/defaults-proposal-1`: section 1 only (code, the CLI flag, the test pins
above). Census on that tree: 11 differing keys, the ones of section 1 (log
`w5int-defaults-census-C.log` in the workflow scratchpad). Sections 2 to 4 are not on it. To
adopt: merge the branch, then the combine re-pins macOS and Linux (`expected.txt`,
`census-base.txt`) and re-blesses any catalog golden that `gen_stubs` changes.

## W5d E7 close-out (flip applied)

User ruling E7: the flip of section 1 is applied (`align_seams` default true, `--no-align-seams`
and `options.align_seams: false` give the W4 behaviour). Applied from `3db39f39` onto `b27a39e3`
(clean cherry-pick). Test pins re-measured at the newer tree: the `milestone_w4_poly` eligibility
row, W4 seam `(9056, 113300, 8833, 57145)` -> `(9437, 113711, 8858, 57341)`.

Census (`tools/census/census.sh --no-linux --compare docs/design/w5/census-base.txt`, macOS arm64):
the 11 `platform|w4_poly.*` keys listed above, old -> new, and nothing else; `expected.txt` and
`census-base.txt` are not edited (the combine re-blesses). `crates/sm-cli/tests/platform_pins.rs`
fails until then, with exactly those 11 keys.

Intake milestone with the corpus (`SM_REFCORPUS_DIR`), 71 rows before and after: no outcome
changes (no pass to fail, no refusal changes). Moved counts (vertices, edges, faces, volumes) in
the 26 rows with cylinders: see the table in `docs/design/w5/intake-report.md`.

Review correction (E7): section 1 risk 3 is a mesher defect (seam-band gap in the periodic cylinder
face triangulation, pre-existing at the W4 seam), not correct geometry; see risk 3. The flip is
applied as ruled; the defect was then fixed by E9 (see risk 3).
