# W5 intake milestone report (W5-INT, INT-MILESTONE)

Runner: `crates/sm-cli/tests/milestone_w5_intake.rs`; manifest: `tools/intake/manifest.json` (79 rows); wrapper `tools/intake/run.sh`.
Base `0e14b968`. Rulings applied: OR-ac, OR-l, OR-m, OR-n, OR-o, OR-r, OR-s, OR-an, OR-at, INT-CODES' ERRORS.md files, E1.

## Verdict

| tier | target | result |
|---|---|---|
| M1 (corpus OpenMC decks import) | at least 12 of 14, one fewer per failed probe | **10 of 14**. The unadjusted 12 is **not** met: TRISO is `csg.kernel` (W6-BL-2) and the startr deck stops at a genuine overlap (OR-ac). The adjusted target (12 minus those two probes) is 10, and it is met |
| M1 refusals | each named | `openmc-triso-lattice` `csg.kernel` (W6-BL-2), `vtb-startr-openmc` `csg.overlap` (783.759), `beavrs-core-2d` `csg.too_large`, `vtb-htgr-assembly` `csg.unsupported` (material list) |
| M1, `model.xml` | 9 exports imported, or refused with a documented non-parse code | 7 import and each equals its `geometry.xml` + `materials.xml` pair (counts and volumes); 2 refuse: `pwr_core` `csg.too_large`, `sphere_with_shielded_pocket` `csg.kernel` (W6-BL-1) |
| M1, STEP | all 11 corpus STEP import | 11 of 11 (2 need `repair: "tolerant"`: `open-shell`, `tol-edge`; strict refuses them `step.no_solids`, naming the repair; strict imports the other 9) |
| M2 minimum set (10) | mesh.auto + run + to_poly + validate at the recorded sizing | **10 of 10** (corpus), and the committed twins (torus, tol-edge, notch, step, `fx-pin` at `size 0.08`) in CI. `fx-pin` is asserted at its recorded minimum-set sizing (`mesh.sizing {size: 0.08}`, 118669 tets -> 30112 poly, 12.8 s in the final run); the W5-SIZE-THIN promotion is the separate row `fx-pin-thin` (thickness `k 0.25`) |
| Refusal codes | every one in an ERRORS.md; `csg.kernel` / `Internal` only with a W6-BL id | 0 untyped; every refusal code is in `crates/sm-csgbrep/ERRORS.md` or `crates/sm-cadio/ERRORS.md`; `csg.kernel` rows link W6-BL-1 / W6-BL-2 |
| Determinism | runner twice and `RAYON_NUM_THREADS=1` | equal table digests (the 11 fast rows, `bf31aae13e2fc02a`) |

The milestone counts as met on this host only: the corpus legs ran here (below). CI has no corpus, so it asserts the 52 repo rows without `slow` (55 repo rows in all, 3 `slow`).

## Hosts and legs

| leg | host | what ran | result |
|---|---|---|---|
| corpus + repo, asserted | macOS arm64 (Darwin 27.2.0), test profile (opt-level 3, assertions on), `SM_REFCORPUS_DIR=~/.cache/smart-mesh/refcorpus`, 4 rows at a time | all 80 rows, no skip | 80 ran, 0 failed (final run, `--test-threads=1`: table digest `25324b6ffcbaaa39`, wall 311 s) |
| printed mesh attempts | same, `SM_INTAKE_PRINTED=1`, cap 240 s each | the 14 M1 decks and the printed STEP rows | below |
| CI-equivalent | same host, corpus hidden is not simulated | the corpus rows skip with the logged line `corpus absent` (`SM_REFCORPUS_DIR` unset and no cache) | not run by me; the combine runs it on Linux |
| Linux | not run | | the combine pins it |

Logs: `/private/tmp/claude-501/s/606246766085/scratchpad/w5int-INT-MILESTONE-run-printed.log` (full table with printed attempts), `...-run-printed2.log` (four pin decks after the micro-fix), `...-final-corpus.log` (final run, three tests).

## M1: corpus OpenMC decks (14)

Times are the import alone under 4 parallel rows; analytic checks are in the manifest (`volumes`, `partition_box`: the volumes fill the union box to 1e-9).

| deck | expect | result | analytic check | membership (sm-csgbrep) |
|---|---|---|---|---|
| `openmc-pin` | import | import, 4 volumes | fuel, gap, clad pi r^2 H, water (1.26^2 - pi r^2) H, H = 20, 1e-9 | `oracle.rs` (fixture `ref_pin`) |
| `openmc-pin-layered` | import | import, 7 volumes | volumes fill the box | `oracle.rs` twin |
| `openmc-mini-3x3` | import | import, 35 volumes | fill the box | `oracle.rs` (`ref_mini3x3`) |
| `openmc-assembly-17x17` | import | import, 1131 volumes (5 s) | fill the box | `oracle.rs` (`ref_assembly17`) |
| `beavrs-assembly` | import | import, 12043 volumes (180 s under load, 97 s alone) | fill the box | `oracle.rs` `the_beavrs_assembly_imports_...` |
| `beavrs-pin` | import | import with `bounds_z [0, 10]` (OR-m), 4 volumes | fill the box | - |
| `openmc-hex-x-7ring`, `-y-7ring`, `hex-y-mixed` | import | import, 509 / 509 / 502 volumes (about 54 s each) | total volume = hexagon 2 sqrt(3) a^2 x H, apothem a = 8.19 (container planes), H = 20 (z = +-10): 4647.168526942831, asserted to 1e-9 on all three; no `bounds_z` needed (the decks carry their z planes) | `hex.rs`, `hex_mixed.rs` |
| `openmc-cone-torus` | import | import, 4 volumes | frustum pi 5.25, torus 2 pi^2 R r^2, ball 4/3 pi 0.8^3, water 720 - those, 1e-9 | `tools_wire_refcorpus.rs` |
| `openmc-triso-lattice` | refused | `csg.kernel`, task W6-BL-2 | - | - |
| `vtb-startr-openmc` | refused | `csg.overlap` (cells 33/29/25 and 33/29/26, 783.759; OR-ac) | - | - |
| `beavrs-core-2d` | refused | `csg.too_large` | - | - |
| `vtb-htgr-assembly` | refused | `csg.unsupported` (cell 20733, material list) | - | - |

The scout's `csg.unbounded` for `beavrs-pin` and the hex decks: `beavrs-pin` still needs `bounds_z` (the error names the axis and the cell); the three hex decks import without it today.
Counts (acceptance 6): 5 of 14 imported at W4 (scout); 10 of 14 now (9 with default options, `beavrs-pin` with `bounds_z`); 0 untyped refusals in 80 rows.

## M1: `model.xml` exports (9, repo)

All nine are rows `mx-<name>`; the runner imports the `model.xml` and the pair and compares counts and volumes (`= pair` in the table). `sm-csgio` `tests/model_xml.rs` pins the equal `content_hash`.

| export | options | result |
|---|---|---|
| `pwr_assembly` | `bounds_z [-5, 5]` | import (867 volumes) |
| `pwr_core` | - | `csg.too_large` |
| `pwr_pin_cell` | `bounds_z` | import; fuel, clad, water at pi r^2 H, 1e-9 |
| `random_ray_lattice`, `random_ray_pin_cell` | `bounds_z` | import |
| `random_ray_three_region_cube`, `..._with_detectors` | - | import (1728 / 1731 volumes, fill the box) |
| `slab_mg` | `bounds_y`, `bounds_z` `[0, 10]` | import, 929.45 x 100 to 1e-9 |
| `sphere_with_shielded_pocket` | - | `csg.kernel`, W6-BL-1 |

## Repo OpenMC fixtures (committed subset)

Imports (the five `hex_*`/`slab_hex7` rows assert the total volume from their own container planes: 648, 648, 518.4, 518.4, 432): `pin`, `ref_pin`, `ref_pin_h2`, `ref_mini3x3`, `ref_assembly17`, `ref_beavrs_assembly` (slow), `hex_x`, `hex_y`, `hex_x3d`, `hex_y3d`, `slab_hex7`, `quadric_cyl`, `deck_o`, `grammar`, `lattice2d`, `lattice_xf`, `nested`, `placed_z`, `disconnected`, `ex_pwr_pin_cell` with `bounds_z`, the two three-region cubes. Refusals: `lattice3d`, `rotations`, `translated` (`csg.unsupported`, tangent contact: documented kernel limit), `surfaces` (`csg.unsupported`, ellipsoid, OR-l), `outer_structured` (`csg.unsupported`, OR-o), `ex_pwr_pin_cell` without bounds (`csg.unbounded`, OR-m), `ex_sphere_with_shielded_pocket` (`csg.kernel`, W6-BL-1).

## M1: STEP (11 corpus, 7 testkit, 4 cadio)

All 11 corpus STEP import to analytic volumes (clean pin pi r^2 h, gap two unit bricks, notch 1 - 1e-12, step 2, fillet 1 - r^2(1 - pi/4), small hole 0.1 - pi r^2 0.1; open-shell and tol-edge 1 within 1e-9 and 1e-4). Testkit: cylinder, cone, sphere, torus, fillet box, `w3a_part` to 1e-9; `loft_bspline` imports (31 s, row `slow`).

## M2: meshing at the recorded sizing

`mesh.auto(strategy: tet)` + `mesh.run` + `mesh.validate` + `mesh.to_poly` + `mesh.validate`; the volume check is `mesh.volume_check` (tet mesh against model). The documented bound: the tet surface is chordal, so the mesh volume differs from the model's by the chord sag of the curved faces (a deficit on convex patches, a surplus on concave ones); the manifest bounds it at 5% (curved) and 0.1% (planar, defeatured). Measured values are well inside.

| row | recorded sizing | tets -> poly cells | relative volume difference |
|---|---|---|---|
| `step-clean-pin` | curvature (tol s/200, h_max d/8) | 20348 -> 4722 | 9.2e-3 |
| `step-clean-cladded-pin` | curvature | 40527 -> 11204 | 8.0e-3 |
| `step-clean-grid-spacer` | curvature | 37301 -> 8540 | -5.0e-4 |
| `testkit-torus_R5_r1` | curvature | 29962 -> 6898 | 9.1e-3 |
| `step-dirty-gap` | curvature | 596 -> 202 | -1.6e-15 |
| `step-dirty-open-shell` (tolerant) | curvature | 1271 -> 335 | -1.2e-15 |
| `step-dirty-tol-edge` (tolerant, sewn, OR-n) | curvature | 1209 -> 323 | -1.3e-15 |
| `fx-pin` (minimum set) | size `0.08` | 118669 -> 30112 | 0 |
| `fx-pin-thin` (W5-SIZE-THIN) | thickness `k 0.25` (defaults) | 37152 -> 11424 | 1.4e-16 |
| `fx-quadric_cyl` (OR-an: `to_poly` now succeeds) | curvature | 5855 -> 1636 | -2.6e-15 |
| `fx-ref_mini3x3_h2` (slow: corpus host only, budget 900 s) | thickness `k 0.25` (defaults) | 242592 -> 89729 | 9.9e-16 |
| `step-dirty-notch` (after `model.defeature`) | default size | 18 -> 20 | 1.7e-5 |
| `step-dirty-step` (after `model.defeature`) | default size | 30 -> 27 | -4.4e-16 |
| `fx-ref_pin_h2` | thickness `k 0.25, tol 0.004096, h_max 0.3348` | 28851 -> 10828 | -1.4e-16 |
| `fx-ref_pin` | thickness `k 0.25, tol 0.004096, h_max 2.5` | 184867 -> 77246 | 2.8e-15 |

The six twins that run in CI: `testkit-torus_R5_r1`, `cadio-step-dirty-tol-edge`, `boolean-step-dirty-notch`, `boolean-step-dirty-step`, `fx-pin`, `fx-pin-thin` (thickness; plus the thickness and quadric rows above). Notch and step run on the committed fixtures in CI and on the corpus twins locally (acceptance 5). The fillet, small-hole and loft rows are printed, with the scout's failure text kept in the manifest note.

**W5-SIZE-THIN promotion (plan section 5 item 2).** Source: the step 1 result `w5a1-W5-SIZE-THIN-step1.md` (survey driver at `e5e67fa`), line "M2 rows to assert": `fx-pin`, `fx-ref_pin_h2` and `fx-ref_mini3x3_h2`, all with the thickness function. All three are asserted (`fx-pin` as the row `fx-pin-thin`, since `fx-pin` itself stays at the minimum-set `size 0.08`; `fx-pin-thin` and `fx-ref_mini3x3_h2` at `k 0.25` with the default tol and h_max; `fx-ref_mini3x3_h2` is `slow`, so it runs only on the corpus host: 9 pins, meshed in 219 s in the final single-threaded-test run and 230.7 s in the review's run of the same commit, close to the 227 s of the earlier run, so the earlier 198 s under-states it). Also asserted: `fx-ref_pin` (the H = 20 twin of the corpus `openmc-pin`). Every other M1 deck is printed.

## Printed attempts (thickness sizing for OpenMC decks, curvature for STEP; cap 240 s; not asserted)

| row | result |
|---|---|
| `openmc-pin` | meshed: 184867 tets -> 77246 poly, valid, 48 s (after the micro-fix; before it: debug-assertion panic in `sm_poly::prep`) |
| `beavrs-pin` | meshed: 102966 tets -> 42129 poly, valid, 35 s |
| `openmc-cone-torus` | meshed: 130716 tets -> 26777 poly, valid, 29 s (the cone, torus and ball with the thickness function) |
| `openmc-pin-layered`, `openmc-mini-3x3` | timeout at 240 s |
| `openmc-assembly-17x17`, `beavrs-assembly` | timeout at 240 s |
| `openmc-hex-x-7ring`, `-y-7ring`, `-y-mixed` | timeout at 240 s |
| `step-clean-assembly-can` | refused: `mesh.auto`, no applicable scheme (min-angle gate at default and curvature size) |
| `step-dirty-fillet` | meshed 2350 tets -> 591 poly (curvature) |
| `step-dirty-small-hole` | refused `mesh.non_manifold_surface` (Face#7; W6-BL-5, OR-at) |
| `testkit-cylinder`, `box_fillet1`, `w3a_part` | meshed (curvature) |
| `testkit-cone_r2_h3`, `testkit-sphere_r3` | **refused with an `Internal` error**: `tetmesh failed on Volume (Internal): coordinate outside the exact predicate range`. Not in `backlog-w6.md`; proposed as W6-BL-15 |
| `testkit-loft_bspline` | timeout at 240 s (as in the scout) |

## Findings and micro-fixes

1. **Micro-fix sm-poly (`55e34770`).** `mesh.to_poly` of the thickness-sized `openmc-pin` tet mesh (valid by `mesh.validate`; min scaled Jacobian 0.009, 655 of 184867 cells below the 0.05 fail line) panicked in builds with debug assertions at `crates/sm-poly/src/prep.rs:550` ("ring of edge winds clockwise"). The ring orientation is derived topologically; the centroid polygon of a valid sliver star can wind the other way, so the assertion was a false positive and release builds were never affected. The assertion is removed. Test: the `fx-ref_pin` row (same deck, same sizing, `to_poly` + validate, 77246 cells). No output changes in any profile (the assert had no effect when it held).
2. **New, not fixed: Internal refusals at the cone apex and the sphere pole in `tetmesh`** (`testkit-cone_r2_h3`, `testkit-sphere_r3` at curvature sizing: "coordinate outside the exact predicate range"). They are mesh-stage rows, printed, not an import refusal; an `Internal` error has no user-side remedy. Candidate W6 item W6-BL-15 (sm-scheme-tet / sm-scheme-tri). Not in `backlog-w6.md` (not mine to edit).
3. The default-size and curvature columns of the scout (every OpenMC deck fails at default size) are unchanged in W5 (OR-j: defaults do not change). The thickness function rescues `openmc-pin`, `beavrs-pin` and `openmc-cone-torus` (3 of 14) within 240 s; the lattices and hex decks time out, so M2 for the lattice decks is open work (full-core scale and instancing are W6, E1).
4. The CI cost of the committed subset (no corpus): the rows run four at a time in separate processes; the slowest are `fx-ref_pin` (thickness mesh, 85 s alone) and `fx-ref_pin_h2` (50 s). `table_is_deterministic` uses only fast rows. After the review additions the corpus-less run of the whole test took 270 s under load.

## Deviations from the plan

- M1 adjusted target 10 of 14 (explicit in the manifest: `m1_target`, `m1_target_unadjusted`, `m1_target_basis`).
- The hex decks and `beavrs-pin`'s refusal reason differ from the scout's table: the three hex decks import without `bounds_z` (the plan row says "imports (with `bounds_z`)": the option is unneeded, not refused); `beavrs-pin` is the only deck that needs it.
- Membership is not re-run by the runner: it names the sm-csgbrep tests (sm-cli has no sm-boolean dev-dependency, W4 OR-j). I ran none of them in this task; they are in the crates' own `cargo test`.
- No dev-dependency was added to `crates/sm-cli/Cargo.toml` (`serde` with derive is already in the dependency graph; no `W5-INT dev-deps` commit).
- The runner drives `smesh --json run` child processes rather than an in-process `Server`, so that a crash, panic or timeout is one failed row (which is how the sm-poly panic surfaced).

## Hashes, goldens, census

- **Pinned hashes:** none (the table digest is compared between runs, not stored). Determinism digests of the 11 fast rows (final run): `bf31aae13e2fc02a` three times (first run, second run, `RAYON_NUM_THREADS=1`) on macOS arm64. Nothing for `tools/platform/expected.txt`.
- **Catalog goldens:** no op or parameter was added; none of `tools.standard.txt`, the session transcripts, `ops.pyi`, or the protocol catalog changes.
- **Census:** 0 differing of 549 keys (see "Runs").

## Runs

- Final run, `cargo test -p sm-cli --test milestone_w5_intake -- --nocapture` (3 tests, corpus present): `80 ran, 0 skipped, 0 failed`, `M1: 10 of 14 corpus OpenMC decks import`, 3 passed, 311 s wall (`--test-threads=1`; the review's run of the same commit: 79 ran before `fx-pin-thin`, digest `072cca1f89604053`, 303 s). Checks run: `cargo fmt --all -- --check`, `cargo clippy -p sm-cli -p sm-poly --all-targets -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p sm-cli -p sm-poly`, `cargo clippy --workspace --lib --bins --all-features -- -D clippy::disallowed_methods`: all clean.
- Census: `tools/census/census.sh --no-linux --compare docs/design/w5/census-base.txt` gives `census compare: 0 differing of 549 keys` (log `w5int-INT-MILESTONE-census.log`). `cargo test -p sm-poly` passes.

## W5d E7: `align_seams` default (moved rows)

Run with `SM_REFCORPUS_DIR` at `b27a39e3` (W4 seam) and at the E7 flip: 71 rows each, **no outcome changes** (every row `ok` before and after, no refusal moved). Rows whose counts moved (import counts are vertices, edges, faces, volumes; meshed counts are tets -> poly cells at the manifest sizing); rows not listed (the refusals, step rows, `openmc-cone-torus`, `fx-deck_o`, `fx-grammar`, `fx-nested`, `fx-disconnected`) did not move. The determinism digest of the 11 fast rows moves `bf31aae13e2fc02a` -> `853ea1a61cf6054f` (not pinned; compared between runs).

| row | import counts W4 seam | aligned seam | meshed (W4 seam) | meshed (aligned) |
|---|---|---|---|---|
| `openmc-pin` | 20 27 15 4 | 14 21 15 4 |  |  |
| `openmc-pin-layered` | 27 37 21 7 | 18 28 21 7 |  |  |
| `openmc-mini-3x3` | 136 194 120 35 | 84 142 120 35 |  |  |
| `openmc-assembly-17x17` | 4016 5758 3716 1131 | 2332 4074 3716 1131 |  |  |
| `beavrs-assembly` | 49975 89049 50282 12043 | 40533 79607 50282 12043 |  |  |
| `beavrs-pin` | 20 27 15 4 | 14 21 15 4 |  |  |
| `openmc-hex-x-7ring` | 2124 3057 1825 509 | 1362 2295 1825 509 |  |  |
| `openmc-hex-y-7ring` | 2124 3057 1825 509 | 1362 2295 1825 509 |  |  |
| `openmc-hex-y-mixed` | 2096 3022 1804 502 | 1348 2274 1804 502 |  |  |
| `fx-pin` | 20 27 15 4 | 14 21 15 4 | 118669 -> 30112 | 117739 -> 29948 |
| `fx-pin-thin` | 20 27 15 4 | 14 21 15 4 | 37152 -> 11424 | 37104 -> 11263 |
| `fx-ref_pin` | 20 27 15 4 | 14 21 15 4 | 184867 -> 77246 | 184431 -> 76908 |
| `fx-ref_pin_h2` | 20 27 15 4 | 14 21 15 4 | 28851 -> 10828 | 28473 -> 10614 |
| `fx-ref_mini3x3_h2` | 136 194 120 35 | 84 142 120 35 | 242592 -> 89729 | 243375 -> 89964 |
| `fx-ref_mini3x3` | 136 194 120 35 | 84 142 120 35 |  |  |
| `fx-ref_assembly17` | 4016 5758 3716 1131 | 2332 4074 3716 1131 |  |  |
| `fx-ref_beavrs_assembly` | 49975 89049 50282 12043 | 40533 79607 50282 12043 |  |  |
| `fx-hex_x` | 192 305 173 39 | 154 267 173 39 |  |  |
| `fx-hex_y` | 192 305 173 39 | 154 267 173 39 |  |  |
| `fx-hex_x3d` | 322 526 321 77 | 246 450 321 77 |  |  |
| `fx-hex_y3d` | 322 526 321 77 | 246 450 321 77 |  |  |
| `fx-slab_hex7` | 88 139 76 16 | 74 125 76 16 |  |  |
| `fx-quadric_cyl` | 12 17 9 2 | 10 15 9 2 | 5855 -> 1636 | 6238 -> 1765 |
| `fx-lattice2d` | 58 92 53 13 | 46 80 53 13 |  |  |
| `fx-lattice_xf` | 44 69 38 9 | 36 61 38 9 |  |  |
| `fx-placed_z` | 22 33 15 3 | 20 31 15 3 |  |  |
| `fx-ex_pwr_pin_cell` | 16 22 12 3 | 12 18 12 3 |  |  |
