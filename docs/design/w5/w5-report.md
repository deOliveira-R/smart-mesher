# W5 report: better transport meshes and geometry intake

Base: `main` at `673fd1b` (W4-INT). W5 branched from the W5-0 combine (PR #19) and landed in PRs #18 to #25, then the W5-INT tasks. This report is written at `e99f9d47` (all W5-INT task branches merged). Rulings: `rulings.md`. Plan: `plan.md`. Open items: `backlog-w6.md` (W6-BL-1 to W6-BL-25).

All numbers come from macOS arm64 (Darwin 27.2.0), test profile (opt-level 3, assertions on), unless a row says otherwise. The combine ran the W5-INT tests on Linux x86_64 in CI (PR #26, run 48701836241, committed subset only).

## 1. Verdict

| milestone | result | why |
|---|---|---|
| Transport (plan section 5 item 1) | **Partly met.** Legs A and C met (C by two checks). Leg B (i) **not met**. | The circumcentric dual of the protected cylinder and of the STEP pin is refused at wall cells. Leg A: E8 closed the earlier caveat (every `.smsh` carries `gc_*`); the transport milestone checks the file's own `gc_*` columns (closure 1.6e-16, fan rule 6.3e-16). Leg C: the brute-force comparison ran on hand graphs only, and Kosaraju (with longest-path levels) ran on the large meshes. |
| Intake (item 2) | **Met on the corpus host, with the adjusted M1 target.** The unadjusted M1 target (12 of 14) is not met. | 10 of 14 corpus OpenMC decks import. Two probes refuse for stated reasons. |
| Hardening | Done, with three carried items (section 9). | |
| Defaults (OR-j) | Adopted at close-out (E7, E8); E9 seam fix (section 11). | Two user-approved default changes are merged at close-out: E7 (`align_seams` is the default) and E8 (`gc_*` in every `.smsh`). Moved hashes are listed in section 11. E9 fixed the seam-band defect and restored the strict `w4_poly` milestone. |

A milestone counts as met only where its corpus legs ran locally and were recorded (plan section 5, hosts rule). CI has no corpus. CI asserts the committed subset only.

## 2. Hosts and legs

| leg | host | ran | result |
|---|---|---|---|
| Transport leg A (pin deck, hex, `.smsh`, OpenMC oracle) | macOS arm64 | yes, default threads and `RAYON_NUM_THREADS=1`, plus Python front end | pass |
| Transport leg C (sweep tags, `.smsh` 1.2 directions) | macOS arm64 | yes | pass |
| Transport leg B, cylinder (committed fixtures) | macOS arm64 | yes | gate met; dual refused (known limit, pinned) |
| Transport leg B, STEP pin | macOS arm64, `SM_REFCORPUS_DIR` set | yes | gate met; dual refused |
| Intake corpus + repo (80 rows) | macOS arm64, corpus present, `--test-threads=1` | yes | 80 ran, 0 skipped, 0 failed, table digest `25324b6ffcbaaa39`, 311 s |
| Intake, no corpus (CI-equivalent) | macOS arm64, corpus path missing | yes (reviewer) | 52 ran, 28 skipped (`corpus absent`), 0 failed |
| W5-INT committed legs (transport, intake without corpus, platform pins) | Linux x86_64 (CI, PR #26 run 48701836241) | no (no corpus on CI) | pass |

## 3. Transport milestone

Reading of E4 and OR-d: the pin and the lattice are hex/polar meshes, not circumcentric. Circumcentric (CONFORM) is for single volumes.

### Leg A: OpenMC `pin` deck as all-hex (met)
Test: `crates/sm-cli/tests/milestone_w5_transport.rs` `milestone_w5_transport`, script `tools/w5_transport.smesh`. Import with `align_seams`, ogrid `orth`, `hex_only`, VOLFIT.
- 4797 hex cells (13 layers x 369). All convex: max convexity 1.15e-14, max non-planarity 1.72e-14. Every cell has 6 faces and takes the fast path.
- Region volumes from the decoded `.smsh` against the closed forms: fuel 1.2e-14, void 3.4e-15, clad 7.4e-15, water 1.9e-15. The total is 1.26^2 x 4.
- Non-orthogonality: mean 4.02, **max 26.07 degrees** (E6 bound: 30).
- Closure and fan-rule checks on the decoded loops: pass at 1e-12.
- OpenMC oracle: 600 of 600 points agree (mismatch pin 0).
- Scripted 3x3 lattice (`tools/w4_pin_ogrid.smesh`): 2160 cells, convex, non-orthogonality 5.26 mean and 28.01 max, volumes and closure exact.
- Identity: CLI default threads, CLI one thread, in-process and Python agree on all prints and file digests.

### Leg C: sweep order (met)
- On `a_dirs.smsh` (z, an oblique direction, (1,2,3)) and `a_s4.smsh` (S4, 24 directions) the decoded `sweep.*` columns equal the in-memory ones. Header minor is 2. S4 is named `level_symmetric_4`. Direction k maps to its octant by the documented rule.
- The z sweep gives level = layer index (max 12) and every SCC has size 1.
- Independent graph checks (Kosaraju, longest-path levels on the condensation, reverse-edge identity for -w) pass. The brute-force comparison runs only at 200 cells or fewer, so it is unit-tested on hand graphs (`graph_helpers_on_hand_graphs`) and not run on the 4797-cell mesh.
- No SCC of size 2 or more in any direction on the hex mesh, the 896-tet cylinder and the 45408-tet STEP pin. No circumcentric mesh exists for the cylinder, so leg C on leg B ran on the tet meshes and nothing was substituted silently.

### Leg B: single cylinder and STEP pin (not met)
Cylinder r = 1, h = 2, curvature tol 0.02, h_max 0.6, protect + conform:
- Gate met: 0 non-Delaunay faces, 0 outside circumcentres, 0 encroached triangles. 896 tets, volume 6.1691 against 2 pi = 6.2832.
- `to_poly` circumcentric is **refused**: 18 wall cells are not star-shaped (3 wall-edge, 6 wall-corner, 9 reflex-edge). About 110 other configurations (h and tol sweeps, unequal rim counts) did not build either.
- Reflex wall edges: 107 at 180 degrees, 29 at 185.
- Variants: options off is refused by the strict gate (87 non-Delaunay faces, 20 outside circumcentres). Restore alone: 0 / 23. Restore + conform: 0 / 15. Barycentric volume equals the tet volume to 1e-12.
- VOLTET brings the volume to 2 pi (2.4e-15), but the dual is then refused at the gate (6 non-Delaunay, 3 outside).
- STEP pin (corpus, size 0.1): 45408 tets, gate 0 / 0, 0 encroached, 4177 reflex edges at 180. Dual refused with 451 wall cells. This is not an E4 transport mesh (OR-e).
- Cause: the circumcentric dual at wall cells (the sm-poly reflex-edge end-cell defect, broader than W6-BL-3). It is not CONFORM. Carried as **W6-BL-16**. The test pins the class counts as a known limit. If the dual starts to build (the `Ok` branch and the protect + conform variant), the test fails with "known limit gone: update W6-BL-16" (it also checks poly volume = tet volume to 1e-12 in the message), so a fix cannot pass silently.

### Gaps against E4 and E6
- **E4 (c), `gc_*`: closed by E8.** The first W5 cut wrote no `gc_*` for hex and sweep-tagged `.smsh` and the test recomputed closure and fan rule from the decoded loops (W6-BL-17). E8 (user-approved) makes the writer add `gc_*` to every `.smsh`; the transport milestone now checks the file's own columns: closure 1.6e-16, fan rule 6.3e-16. Cost: hex and tet `.smsh` files are about 2 to 3 times larger with `gc_*`. **W6-BL-17 closed** (`b27a39e3`).
- **E6 on the OpenMC lattice:** `ref_mini3x3_h2` meshes all-hex, 22491 cells, all convex, VOLFIT accepted, but max non-orthogonality is 67.4 degrees. The scripted lattice is used for the check (28.01). **W6-BL-18**.
- Pin deck, E6: the imported `pin` deck and its scripted control both reach <= 30 degrees (sm-scheme-ogrid `ortho.rs` `imported_openmc_pin_deck_reaches_30_degrees_with_orth`, `control_pin_deck_reaches_30_degrees_with_orth`). `orth` is opt-in (OR-j).

## 4. Intake milestone

Runner `crates/sm-cli/tests/milestone_w5_intake.rs`, manifest `tools/intake/manifest.json` (80 rows: 55 repo rows, 3 slow; 25 corpus rows). Full tables in `intake-report.md`.

| tier | target | result |
|---|---|---|
| M1 corpus OpenMC decks | 12 of 14 (10 after the two probe refusals) | **10 of 14**. Adjusted target met. Unadjusted 12 not met. |
| M1 refusals | each named | TRISO `csg.kernel` (W6-BL-2); `vtb-startr-openmc` `csg.overlap` (a real overlap, OR-ac); `beavrs-core-2d` `csg.too_large`; `vtb-htgr-assembly` `csg.unsupported` (OR-o) |
| M1 `model.xml` | 9 imported or refused with a documented code | 7 import and equal their `geometry.xml` + `materials.xml` pair. `pwr_core` `csg.too_large`. `sphere_with_shielded_pocket` `csg.kernel` (W6-BL-1) |
| M1 STEP | 11 of 11 | 11 of 11 (2 need `repair: tolerant`: `open-shell`, `tol-edge`; strict refuses those two with `step.no_solids` and names the repair; strict imports the other 9) |
| M2 minimum set | 10 | **10 of 10** meshed, `to_poly`, validated at the recorded sizing. Mesh volume vs model volume is inside the documented chord bound (5% curved, 0.1% planar); measured values are 1e-15 to 9e-3. |
| Refusal codes | all in an `ERRORS.md`; `csg.kernel` or `Internal` only with an open W6 id | 0 untyped refusals in 80 rows. `mesh.non_manifold_surface` (OR-at) counts as a documented code. |
| Determinism | twice and `RAYON_NUM_THREADS=1` | the 11 fast rows give digest `bf31aae13e2fc02a` three times |

Notes.
- Imports at W4: 5 of 14. Now: 10 of 14 (9 with default options, `beavrs-pin` with `bounds_z`).
- Thickness sizing (opt-in) rescues `openmc-pin`, `beavrs-pin` and `openmc-cone-torus` within 240 s. The lattice and hex decks time out (W6-BL-24).
- New finding: `Internal` refusals at a cone apex and a sphere pole in `tetmesh` (W6-BL-15).
- Micro-fix: `55e34770` sm-poly, a false-positive debug assertion in `prep.rs` on a valid sliver star. Release builds were never affected.
- The `fx-pin` row stays at the minimum-set `size 0.08` (118669 tets to 30112 poly). The thickness promotion is the separate row `fx-pin-thin` (37152 to 11424).
- `fx-ref_mini3x3_h2` meshed in 199 to 231 s (varies about 15% with host load). It is `slow`.

## 5. Measurements (plan section 5 item 3)

Source: `int/measure.md`, same machine and profile for both commits. The host was at load 40 to 540, so wall times swing 2x to 3x.

**5.1 MEASURE fields on the `w4_poly` mesh at the W5 base.** The a1 baseline is reproduced exactly: 9056 of 113300 non-Delaunay faces and 8833 outside circumcentres of 57145 tets. These are pinned in `milestone_w4_poly.rs`. New fields: 11917 outside circumcentres in the domain, 3491 interface non-Delaunay faces, 11910 wall triangles, 8289 encroached (69.6%; 7581 by wall nodes, 708 by interior nodes), 288 near-ties, 6408 reflex wall edges on 5061 vertices.

**5.2 CONFORM-B acceptance 6** (pin deck, facet 0.02, protect, cap 2e6 tets or 600 s): **not reached**. Facets of 0.02 on the cylinders give 2,103,112 tets and 357,345 nodes (35x the milestone mesh) at the first mesh. That is over the tet cap, so the 600 s clock never bound. Uniform 0.02 gives 3.08M tets. At 0.02, 20484 of 20508 encroached wall triangles are encroached by interior nodes. `to_poly` circumcentric is refused in every row. The runs used the test profile with assertions on, which is slower than release, so the 600 s check is conservative; the tet cap binds either way.
- Wording note: at c02 no protection round ran. Round-0 samples alone (20508) exceed `MAX_REFINE_POINTS` (20000), so the loop stops on `refinement_point_cap` with one round. For m4, c08 and c04 the cap fires because points accumulate across rounds. At m4 with `delaunay: protect` and conform, the loop stops on `remesh_failed` after round 1. All three are leads for W6-BL-19.

**5.3 Post-CONFORM residual** (evidence only, E4). On the milestone mesh the residual is reflex-bound: every wall-node encroacher face touches a reflex-edge vertex (7674 of 8289 faces). At gap scale the reflex edges vanish (6408, 8153, 715, 0, 0 at m4, c08, c04, c02, u02). With `delaunay: protect` at c04, 281 encroached triangles remain and none touches a reflex vertex. At c02 it is 59 and 0. At gap scale the blocker of the strict gate is non-Delaunay faces (154353, 3.7% at c02), not reflexness.

**5.4 Wall times of the W4 milestones**, `673fd1b` against the W5 base (seconds, run 1 / run 2):

| milestone | 673fd1b | W5 base |
|---|---|---|
| `milestone_w4_poly` | 321.6 / 99.5 | 433.5 / 169.5 |
| `milestone_w4_regions` | 51.5 / 16.7 | 90.1 / 31.6 |
| `milestone_w4_pin` | 22.0 / 12.8 | 47.2 / 23.0 |

The W5 test files grew by 385 lines (and `regions` has one more test), so these rows mix test growth with product cost. The clean product comparison runs the unchanged `tools/w4_poly.smesh` through `smesh`: user CPU is 9.76 s against 11.48 s (+17.6%, 5 alternating pairs). The reviewer's own A/B gave +14%. So the cost is about +14% to +18% under load. The `h_mesh` hash is identical. The cause is not isolated; sm-fmath routing is the suspect (W6-BL-23). `w4_pin_ogrid` and `w4_pin_enclosed_hex` show no change.

## 6. Census

- Base: `docs/design/w5/census-base.txt`, 549 keys after the a1 and a2 and a3 refreshes (16 new `csgio` rows for the INT-MODELXML fixtures, and re-blessed golden-reviewed rows for `tools.standard.txt`, `session.out.jsonl`, `session.out.respell.jsonl`, `session_unknown_verb.txt`). Each refresh was an allowed change under plan section 7 and has a `# note:` header line.
- Every sub-wave combine ended at `census compare: 0 differing of 549 keys` (a1 after refresh, a2, a3, b, c).
- W5-INT tasks changed no hashed output (tests, scripts and docs only). The TR-INT worker, the INT-MILESTONE worker and the MEASURE worker did not run the census, for that reason. The sm-poly micro-fix removes a debug assertion only.
- W5-0: the only moves were the raw `w4_regions` digests (not census rows), see section 7. No `expected.txt` row moved. E3 (seam) moved 0 keys. TRIG moved 0 keys.
- **Final census at the W5-INT combine:** 13 differing of 572 keys before the refresh, all allowed: 12 ONLY-NOW `platform|w5_transport.*` (the new transport pins) and `platform|expected.txt.sha256`. Linux rows from CI run 48701836241. After the refresh (`# note: W5-INT ...` in `census-base.txt`): 0 differing. The OR-j proposal (11 keys) was merged later as E7 (see section 11).
- E7 moved 11 keys, all `platform|w4_poly.*`; E9 moved the same family again (section 11).

## 7. Platform table

| item | macOS arm64 | Linux arm64 (docker) | Linux x86_64 (CI) |
|---|---|---|---|
| `expected.txt` identity rows (108) | 108 of 108 equal | equal (W5-0 TRIG measurement) | 108 of 108 equal, CI `ci_print` runs 1 to 3 of PR #19 |
| `w4_regions` raw `lattice.smsh` | `d12fee24...41eefef` | `d12fee24...41eefef` | `d12fee24...41eefef` (equal on all) |
| `w4_regions` raw `lattice.smrt` | `3e32978c...4868b` | `3e32978c...4868b` | `b3150cf8...900c5b28` (differs, so `PINS` keeps one entry per platform) |
| TR-INT pins (below), 12 `w5_transport` rows in `expected.txt` (108 -> 120) | equal | not run | equal (`ci_print`: 120 of 120, no difference; `milestone_w5_transport` file pins pass) |
| W5 intake table digest | `25324b6ffcbaaa39` (80 rows), `bf31aae13e2fc02a` (11 fast rows) | not run | pass on the committed rows (the digest is compared between runs, not pinned) |

TR-INT hashes measured on macOS arm64 and pinned by the test. The combine pins macOS and Linux (`tools/platform/expected.txt` and `census-base.txt` are not edited by W5-INT workers):

| name | sha256 |
|---|---|
| h_model | `1bab8cdd9043ab85cd5f49b89c182e69400f535fffa36385420063e917a3cfd3` |
| h_auto | `99345c94dfdfae5214119137066c82712e8f4c0e5740f81bf14bf696381f2a1b` |
| h_a | `91106afadcba54018c5db59c75263ecda09f46f46ecdc02b048a14fe34587463` |
| h_sweep | `8048ef8bd1720833c04bbfe45cfd3611743d11904bb1038374fe4032eef2587c` |
| h_b | `3ebbc4133b609b40b4623ec7482d72d76ac461dce8c32e944ca76cb43c6b0389` |
| a.smsh | `0578c2f00300aa7b40c53b5621da481132be2d896034670ae4b4239f54b139d4` |
| a_dirs.smsh | `c258f4862bf0018512ce557daf0874550c8290a32d160a24c912eb8e539f37fc` |
| a_s4.smsh | `13d4f0878efca047e80168d9a19bc839607b905fb4e82f2937480abeb6a3d34a` |
| a.smrt | `090dda8665b6f4f44598010aefbc153994cb4dd9716161354107aa2355ac325d` |

Note: the h_model value above is the same string as the proposal's new `w4_poly` h_model in `int/defaults.md`. Both import the same deck with aligned seams, so this is expected for the model hash only. The combine should check the key names when it pins.

Note: CI `ci_print` of the Platform hashes step took 8 to 11 minutes (W5 OR-w waives the 10-minute target; it is information only).

## 8. Deviations from the plan

1. Transport leg B (i) not met (section 3). Plan: circumcentric dual of the protected cylinder and the STEP pin.
2. TR-PINHEX triggered: the TR-PROBE answer was NO. The default import cannot mesh all-hex (two vertices per circle, one seam edge). Fix: opt-in `align_seams` (OR-ad); E7 later made it the default.
3. E4 (b) 30 degrees was not met even by the scripted control (44.6) at a2. OR-ae moved the bound to TR-ORTHO. E6 then set 30 as binding. It is met on the pin deck (26.07) and not on the imported `ref_mini3x3_h2` lattice (67.4).
4. CONFORM-B shipped with acceptance 1 unmet (interior encroachers remain). CONFORM-C (opt-in `delaunay: protect`) ran in a3. Acceptance 5 went to W5-DUAL-WALL (b). Acceptance 6 was measured: not reached.
5. Backed out: H5-RT in the a1 combine (test failed on Linux x86_64; re-scheduled and merged in a2, OR-ah); W5-MESH-PAVE failed in a1 and merged in a2; W5C-BOOL-ONEPASS backed out in W5c (it refused the valid concentric pin deck; W6-BL-9, still silently wrong).
6. M1 target adjusted from 12 to 10 for the two probe refusals (explicit in the manifest).
7. The `fx-pin` manifest row was first put on thickness sizing, then restored to the minimum-set `size 0.08` after review; the thickness row is `fx-pin-thin`.
8. `tools/w5_transport.smesh` is a script-only check. `ref_mini3x3_h2` was expected not to mesh. It meshes (22491 hex cells), so the plan statement was wrong.
9. TR-INT: the plan's "options off is refused with NotOrthogonalDual" is asserted as a refusal containing "no valid circumcentric dual", because the gate text names the counts.
10. The `w4_poly` milestone gained one assert (9056 and 8833), as planned. TR-INT did not re-run it; the reviewer did (228 s, pass).
11. Catalog goldens were re-blessed in sub-wave combines (a1: `tools.standard.txt` +`model__defeature`, `ops.pyi`; a2: +`mesh__sweep_order`, session transcripts; a3: session export text). W5-INT tasks changed none. E7 made `align_seams` the default, so its description in `ops.pyi` and the protocol catalog may change; the combine re-blesses them.
12. Stale wording in INT reports (not edited here; the INT docs are not in this task's paths): `int/measure.md` should carry the c02 and `remesh_failed` notes of section 5.2 and the +14% to +18% range; `intake-report.md` M2 says "five twins" for six names, and calls the 198 s `fx-ref_mini3x3_h2` time wrong (the range is 199 to 231 s); `milestone_w5_transport.rs` still says in two places that `ref_mini3x3_h2` does not mesh.
13. E9 asked for the `w4_poly` oracle mismatch pin at 3 or lower. The merged pin is 5 (`milestone_w4_poly.rs` `PINS[6]`). All 5 points lie further out inside the 10-degree interval band (r between apothem and circle), which the strict band check asserts. E9 is met for the seam fix and the strict milestone, not for the pin value.

## 9. Rulings as applied

| ruling | applied as |
|---|---|
| E1 | Themes were transport meshes and geometry intake, plus hardening. Full-core scale and solver coupling went to W6 (W6-BL-24, W6-BL-25). |
| E2 | Circumcentric stays opt-in. CONFORM came before VORO-CLIP, and VORO-CLIP was not built. `CONVEX_CHECK_MAX` is unchanged. Abaqus pyramids default `error`. W4 OR-j kept. |
| E3 | Seam fix merged in W5-0.2 (0 keys moved). Mesh-level proof by W5-SEAM-VOLFIT (`seam_volfit.rs` `default_seam_gives_equal_arcs_closed_form_and_exact_volumes`). |
| E4 | (a) convexity: hex/polar pin met. (b) non-orthogonality: met on the pin deck. (c) `gc_*`: met by E8 (`b27a39e3`): every `.smsh` carries `gc_*` and the transport milestone checks the file's own columns (closure 1.6e-16, fan 6.3e-16); W6-BL-17 closed. (d) sweep order as `.smsh` cell tags with cycles reported: met. |
| E5 | `.smsh` 1.2 optional `sweep_directions` header; written only with sweep tags; old files stay byte-identical (sm-poly `sweep_dirs.rs` `files_without_directions_keep_version_1_1`). Wired into export by W5-SWEEPDIRS-EXPORT (OR-ap). |
| E6 | 30 degrees on the pin deck: met (26.07). On the OpenMC lattice: not met (W6-BL-18). |
| OR-a | `rustfmt.toml` and the fmt commit (W5-0.6); `cargo fmt --all -- --check` is the first line of `tools/ci.sh`. |
| OR-b | Transcendentals routed through `sm-fmath`; `w4_regions` raw digests re-pinned; no `expected.txt` row moved. `PINS` keeps two entries (the `.smrt` differs on x86_64). |
| OR-c | CI prints platform hashes and does not gate on them. |
| OR-d | Hex/polar is the transport mesh for round pins. The gap-scale tet case is measured (section 5.2) and decided in W6 (section 12). |
| OR-e | Reflex-edge cells are accepted non-convex and counted. Not used for transport deliverables. |
| OR-f | VOLTET in `sm-mesher` (`method: radial`); display match_volume in `sm-tess`. |
| OR-g | Tags `sweep.level.<k>`, `sweep.scc.<k>` (plus `sccid`). Cycles are reported only. |
| OR-h | TR-SHAPES did not run (W6-BL-25). |
| OR-i | The `polar_square` spike became TR-ORTHO, opt-in `orth` on ogrid; the kill criterion was replaced by E6. |
| OR-j | Everything new is opt-in, except two user-approved close-out changes: E7 (`align_seams` default) and E8 (`gc_*` in every `.smsh`); section 11. Other defaults were measured and kept. |
| OR-k, OR-l | IGES, STL, `<dagmc_universe>` deferred; ellipsoid, paraboloid and hyperboloid get a typed refusal (`csg.unsupported`). |
| OR-m | `bounds_z` required for unbounded z; the error names the axis (`bounds.rs` `the_refusal_names_every_unbounded_axis_and_the_cell`). |
| OR-n | Sewing on in `repair: tolerant`. |
| OR-o | Typed refusals; INT-HTGR deferred (`vtb-htgr-assembly` is `csg.unsupported`). |
| OR-p | INT-ARRANGE-LOOPS built in a3; slab tests in b. |
| OR-q | `model.defeature` added in `sm-boolean`. |
| OR-r | `csg.too_large` replaces the flat-cell cap code in sm-csgbrep only. |
| OR-s | V2b waits. The defeature op refuses and counts periodic composites (`defeature.rs` `a_composite_on_a_periodic_surface_is_refused_and_counted`). |
| OR-t | `grade: "off"` with a tet or tri scheme emits a diagnostic (sm-server `ungraded_wiring.rs` `grade_off_with_a_tet_scheme_warns_and_the_default_grade_does_not`). |
| OR-u | "Undo the split first" is `Invalid` (H5-MODEL). |
| OR-v to OR-y | `composite_shared_surface` merged; ci_print waived; two H5-FMT items accepted as covered; census header note. |
| OR-z | `face_normal` tolerance fix built in a2 (defeatured STEP meshes). |
| OR-aa | The `ImportedCsg::instantiate` touch was approved; the duplicated `import.ignored` line was fixed. |
| OR-ab | VOLTET refuses surface meshes (`voltet.rs` `a_surface_mesh_is_refused`); exact-orient3d, inversion and Nurbs refusal tests added. |
| OR-ac | `vtb-startr-openmc` stops at `csg.overlap` (wedge 783.759); asserted. |
| OR-ad | `align_seams` opt-in at W5 time. Superseded by E7: `align_seams` is the default and `SEAM_TURN` is no longer the default. |
| OR-ae | See deviation 3. |
| OR-af | Fluent zone names reverted to the old written names (MESHIO-FIX). |
| OR-ag, OR-ak | `RestoreReport` on `Patch` deferred (W6-BL-7); cancellation of `tetrahedralize` deferred (W6-BL-8). |
| OR-ah | H5-RT and MESH-PAVE re-scheduled in a2 and merged. |
| OR-ai | The workspace `disallowed_methods` clippy line is in every gate; SIZE-THIN's `hypot` was fixed at the a1 combine. |
| OR-aj | INT-CUT-ORDER not triggered; INT-HEX-PERF ran. |
| OR-al, OR-am | CONFORM-C ran. Acceptance 5 went to W5-DUAL-WALL (the L-prism builds a valid circumcentric dual after protect; one reflex-edge end cell is still refused, W6-BL-3). Acceptance 6: not reached. |
| OR-an | The sliver tet is named by `PolyError::SliverTet`; the M2 positive `to_poly` on `fx-quadric_cyl` is a test (`star_cyl.rs` `current_tet_mesh_dualizes_with_volumes_equal_to_the_tets`). |
| OR-ao | Bound 0.34 and test un-ignored; the composite-face export refusal is W6-BL-6. |
| OR-aq | Listed in section 11. No census, `expected.txt` or golden row moves. |
| OR-ar | `tests/alloc.rs` made robust (H5-CAPI-ALLOC). |
| OR-as, OR-at | Four of five W5c items delivered. The one-pass imprint refusal was backed out; **W6-BL-9 is a priority** (silently wrong `Ok`). `mesh.non_manifold_surface` counts as a documented code. |

## 10. Carried tasks and triggers

All are in `backlog-w6.md`. The trigger column of that file is the source.

| id | item | trigger |
|---|---|---|
| W6-BL-9 (priority) | one-pass imprint of pinned rings returns a wrong `Ok` | re-land with a coverage check; the importer does not use this route |
| W6-BL-16 | circumcentric dual at wall cells | user wants circumcentric transport meshes of curved single volumes (section 12) |
| W6-BL-17 | CLOSED by E8 (`b27a39e3`): `gc_*` in every `.smsh` | none |
| W6-BL-18 | ortho on the lattice with guide tubes | OpenMC lattice as a transport mesh |
| W6-BL-19 | `conform_loop` point cap and re-mesh | gap-scale protected tets |
| W6-BL-20 | prerequisites for the `orth` default flip | OR-j decision |
| W6-BL-21 | CLOSED by E9 (`75788e3b`); only the quiet-machine re-time of `ref_beavrs_assembly` remains | re-time |
| W6-BL-1 to W6-BL-8, W6-BL-10 to W6-BL-15 | kernel, sizing, scheme and test-gap items opened in W5a to W5c and INT | see file |
| W6-BL-22 | default sizing | user decision (section 12) |
| W6-BL-23 | +14% to +18% poly CPU | isolate the cause |
| W6-BL-24, W6-BL-25 | full-core scale, deferred-by-ruling list | E1; OR-h, OR-k, OR-l, OR-o, OR-s triggers |

## 11. OR-j default-change proposal (adopted at close-out as E7 and E8)

Source: `int/defaults.md`. Proposal branch `w5int/defaults-proposal-1` (commit `3db39f39`). The proposal branch was not merged; E7 applied its recommendation.

**Recommendation: flip only `align_seams`** (`model.import_openmc` defaults to true; CLI gains `--no-align-seams`).
- Benefit: the OpenMC `pin` deck meshes all-hex with exact region volumes. Imported entity counts drop (`pin` 94 to 76, `ref_assembly17` 19916 to 16538, `ref_beavrs_assembly` 270265 to 250994).
- Cost: every cylinder deck's hash moves. Census on the proposal tree: **11 differing keys of 549**, all `platform|w4_poly.*` (`branch.main`, `layer.intent`, `layer.meshes`, `layer.model`, `mem.state`, `print.h_auto`, `print.h_mesh`, `print.h_model`, `print.h_sized`, `print.h_tet`, `state`). No other group moves. The macOS values are in the proposal commit and `defaults.md`. The combine would pin macOS and Linux and re-bless `expected.txt`.
- Risk: two `w4_poly` oracle points (r = 0.3972, 0.3977) read void instead of fuel, mismatch pin 3 to 8. Cause found by the E7 investigation: a seam-band defect in the periodic cylinder face triangulation (pre-existing at the W4 seam); fixed by E9 (W6-BL-21 closed). Import timings were taken under load; re-time before merging.

Not proposed:
- ogrid `orth` default: it breaks the mirror symmetry of the pin lattice (`milestone_w4_pin` H5), costs 3 to 8 times the time, and the selector picks one ring where W4 picked two. Prerequisites in W6-BL-20.
- Tet `delaunay: protect` and CONFORM default: single cylinder improves (0 non-Delaunay faces); the 4-region pin deck gets worse (skewness max 0.64 to 0.98, dual still invalid, 5.7 times the run time).
- `thickness` sizing default: there is no default `tol` or `h_max`.
- Circumcentric default: ineligible on the pin deck under every variant (8680 to 9437 non-Delaunay faces of about 113k). Supports E2.
- OR-aq (mixed rectangular and hex lattice reuse) is already applied and changes no pinned row.

**E7 and E8 outcome (user-approved at close-out):** E7 flips the `align_seams` default and E8 writes `gc_*` in every `.smsh`. Measured moves (old -> new):
- E7: 11 `platform|w4_poly.*` census rows (`branch.main`, `layer.intent`, `layer.meshes`, `layer.model`, `mem.state`, `print.h_auto`, `print.h_mesh`, `print.h_model`, `print.h_sized`, `print.h_tet`, `state`) and `platform|expected.txt.sha256` (`b9433deb...` -> `9b4b274a...`); the `w4_poly` file pins `pin.smrt` and `pin.smsh`.
- E8: `.smsh` file pins only: `w5_transport` `a`, `a_dirs`, `a_s4`; `w4_regions` `lattice.smsh`; w3c `regions_split` `pin.smsh`. No census row hashes `.smsh` bytes, so no census row moves. Hex/tet `.smsh` is about 2 to 3 times larger with `gc_*`.
- E9 (seam-band fix, `05ba7ff6`, `75788e3b`): seeds rows of Steiner points over long fixed segments in sm-scheme-tri refinement (`fm_hypot`/`fm_tan`, OR-ai), and `tools/w4_poly.smesh` uses 36 intervals per circle. It moves the same `w4_poly` family again: 9 `platform|w4_poly.*` identity rows (all of the E7 ones except `layer.model` and `print.h_model`, which the mesh-only change leaves alone) and `platform|expected.txt.sha256` (`9b4b274a...` -> `b2cf4ccc...`; measured and re-blessed by the round 2 combine), the `w4_poly` test pins `h_tet`, `h_mesh`, `h_sized`, `h_auto` and the `pin.smrt` / `pin.smsh` digests, the eligibility pin (9437 of 113711 faces, 8858 of 57341 tets -> 10021 of 123044 faces, 9277 of 62018 tets), the oracle mismatch pin 8 -> 5 (deviation from E9: E9 asked for 3 or lower; all 5 points lie further out in the 10-degree interval band, r between apothem and circle, which the strict band check asserts), and `oracle_mesh` now uses 20 intervals. Meshes of other decks with long fixed segments in the triangle refinement could move too; the round 2 combine's census compare moved no other row (10 differing of 561 keys before the refresh, 0 after). The strict `w4_poly` milestone is restored.

## 12. Decisions for W6

1. **Circumcentric dual as the default `to_poly`: keep opt-in.** Evidence: ineligible on the multi-region pin deck under every variant (section 11), and the protected single cylinder still fails at wall cells (leg B). E2 holds.
2. **Delaunay (`protect` / CONFORM) as the default: keep opt-in.** It helps single volumes, hurts multi-region decks, and the loop never beat round 0 in `conform_loop` as shipped (W6-BL-19). Fix the loop before reconsidering.
3. **Default sizing: decide.** None exists, and `thickness` needs a rule for `tol` and `h_max`. The survey heuristics are `tol` = smallest extent / 200 and `h_max` = diagonal / 8. Adopting them moves every default-sized tet run (W6-BL-22). Thickness meshes `ref_pin_h2` and `ref_pin`, which curvature refuses.
4. **`gc_*` in every `.smsh`:** decided (E8), done; W6-BL-17 closed.
5. **`align_seams` default:** decided (E7), done; section 11.
6. **VORO-CLIP, RVD, POWER under E4 (new evidence, for the user to weigh).**
   - VORO-CLIP: there is new evidence for it, for one case only. The CONFORM route meets the strict gate on a single cylinder, but the dual is still refused at wall cells in about 110 configurations. The blocker is the dual at the wall, not the tet quality. A Voronoi dual clipped at the wall is the standard cure, and the alternative is a dual-wall cell split or a convex wall triangulation in sm-poly (W6-BL-16). Under E4 the pin does not need either: hex/polar meets convexity and 26.07 degrees. So the evidence supports VORO-CLIP only if the user wants circumcentric meshes of curved single volumes.
   - The residual is reflex-bound on the milestone mesh (7674 of 8289 encroached faces touch a reflex vertex) and not reflex-bound at gap scale. That does not call for RVD or POWER.
   - RVD and POWER: no new evidence. Not needed.
7. **Priority carry-over:** W6-BL-9 (silent wrong `Ok` of the one-pass imprint).

## 13. Left to the combine

- DONE: `tools/ci.sh`, the python job and the census ran at the combine (0 differing keys; 572 keys after the TR-INT pins). The TR-INT hashes are pinned for macOS and Linux (12 `w5_transport` rows).
- Re-bless catalog goldens only if a task changed them. W5-INT tasks changed none. TR-INT added no op parameter.
- DONE: the intake and transport tests ran on Linux in CI run 48714540026 (committed subset only; there is no corpus on CI).
- Decided by the user: E7 and E8 (section 11). Still open: the W6 decisions (section 12).
- Run references: sections 2 and the `census-base.txt` ci-run header cite run 48701836241 (the green PR run on `b45705e5`); run 48714540026 is the later run with the 572 keys.
