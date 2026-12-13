# W6-0b part 2 report: outcome checks, error kinds, located fixes (combine)

Base: `1367ccf5` (ruling F4). Merged tips, in order: CSG `d2d5513e` (holds the BOOL commits
`6e34bf96`..`1c2f4b77`), TET `e0417a0d`, MESHER `11a890fc`, NUM `02f62076`. The only file two tasks
both changed is `Cargo.lock` (TET, NUM); git merged it with no conflict and the lines are
additive. No task was left out. Platform of every measurement here: macOS arm64, rustc 1.99.1.
`docs/design/w5/backlog-w6.md` is history and is not edited; this file records the state.

## 1. Backlog items touched

| Item | State now | By |
|---|---|---|
| W6-BL-2 (TRISO concentric spheres end in `csg.kernel`) | **fixed.** `sphere_reaches_face` uses the constant gap `abs(r1 - r2)` when the centres are within tolerance. Analytic ball and shell volumes tested (`sm-boolean tests/it/concentric_spheres.rs`, `sm-csgbrep tools_wire::concentric_spheres_have_shell_volumes`). The intake row `openmc-triso-lattice` now imports (section 3) | BOOL |
| W6-BL-7 (`RestoreReport` on `Patch`) | closed by ruling F3 item 4 (no contract change; sm-mesher measures encroachment itself). Not touched here | - |
| W6-BL-8 (cancellation of `tetrahedralize`) | **done.** The tet kernel polls a cancel hook fed by the driver's token (`TetOptions::cancel`). `mesh.run`, the conform re-mesh driver and the `mesh.auto` scratch driver carry the op's cancel scope. `failed()` maps `SchemeError::Cancelled` to `OpError::Cancelled`. Tests: `sm-scheme-tet tests/it/cancel_driver.rs`, `sm-mesher tests/it/w60b2.rs` | TET, MESHER |
| W6-BL-9 (one-pass imprint of pinned rings, silent wrong `Ok`) | **fixed, plus an outcome check.** The cause was `coplanar_pieces` dropping a closed circle edge that nothing cuts. The new `BooleanError::ImprintIncomplete` (`bool.imprint_incomplete`) checks the result, not the input: fragment areas, overlap areas and body volumes, relative 1e-6. It fires in unit tests and does not fire on the plain, annulus, pin, concentric pin and new three-level decks, or on pairwise and united decks. `one_pass_slab_over_hexagons_with_pins` is live again | BOOL |
| W6-BL-13 (typed failure code on `Attempt`) | closed in part 1. Part 2 adds codes: the tet scheme's `mesh.coordinate_range`, `mesh.steiner_budget` and `mesh.boundary_recovery` now reach `data.refusal` through `sm-mesher` `failed()` (combine, `TET_USER_CODES`; `mesh.non_manifold_surface` keeps precedence). `mesh.pave_budget` stays on its attempt because the driver falls back | TET, MESHER, combine |
| W6-BL-15 (`Internal` "coordinate outside the exact predicate range" at a cone apex and a sphere pole) | **fixed.** The cause was input coordinates below 2^-100 left by rotation round-off. `validate::snap_tiny` rounds them to +0 when the model span is at least 2^-48, so the shift is at most one ulp of the span. Other out-of-range values are `TetError::CoordinateRange`, kind Geometry, code `mesh.coordinate_range`. `testkit-cone_r2_h3` and `testkit-sphere_r3` now mesh. sm-scheme-tri gets the same guard as a preventive change | TET |

## 2. Global pins

`tools/bless.sh --check all --no-linux` at the merged tree (combine commit `11e8a939`) differed in
one row, and only in `docs/design/w6/census-base.txt`. `expected.txt`, golden files,
`expected_sha256.txt`, `flat_golden.rs` and `dist.sha256` did not change. Blessed with
`tools/bless.sh --no-linux all`, with a `# note:` line in the census header.

| Pin | Old | New | Task | Cause |
|---|---|---|---|---|
| census `w3c_pin\|enclosed.print.mesh_volume\|macos-aarch64` | `1.5875999999999972` | `1.5876000000000001` | MESHER | `print "mesh_volume", mi.volume` (`tools/w3c_pin_enclosed.smesh`) is the `mesh.info` volume; MESHER item 3 changed it to a compensated (Neumaier) sum over active cells. Evidence the mesh itself did not move: `w3c_pin\|enclosed.state` (the state hash, which covers the mesh) is unchanged in the same census. MESHER's report expected no global row to move, with the caveat that printed mesh.info volumes may differ in the last digits |
| `tools/intake/manifest.json` `openmc-triso-lattice` | `refused:csg.kernel` | `import` | BOOL | W6-BL-2 (section 3) |
| `tools/intake/manifest.json` `beavrs-assembly` | `import` | `refused:csg.merge` | CSG | merge-status check after import (section 3) |
| `tools/intake/manifest.json` `fx-ref_beavrs_assembly` | `import` | `refused:csg.merge` | CSG | same |

Pins inside crates that the tasks moved themselves (from their reports):
- CSG: 3 TRISO and concentric-sphere tests now assert the import or the analytic volumes; `hex_mixed` runs on `gapped_deck()`; `sm-rt overlaps_query` `code()` changed from `failed` to `unsupported`.
- BOOL: three expectation type changes, same text.
- TET, MESHER, NUM: none.

`tools/ci/onethread.txt`: no task added a pinned-hash or 1-vs-N test, and `tools/ci/onethread.sh --check` passes.

Linux: no macOS row of `tools/platform/expected.txt` moved. `tools/bless.sh --check all` with the
Linux arm64 container (`run_container.sh`, image `smart-mesh-platform:rust-arm64`): `linux rows: 120
of 120 equal expected.txt`. Linux x86_64 is measured only by the GitHub gate (NUM's portable-math
change is the likely source if it differs). The census row above is a macOS row; the census keeps no
Linux rows. Final local checks: `tools/census/census.sh --no-linux --compare
docs/design/w6/census-base.txt`: 0 differing of 300 keys; `tools/bless.sh --check all`: clean.

## 3. Intake rows that flipped (F4 item 3: the pull request waits for the user)

Run: `SM_REFCORPUS_DIR=... cargo test -p sm-cli --all-features --test milestone_w5_intake`, 80 rows. Before the manifest edit, 3 rows failed (table digest `23b864d2b920d1d5`, the same digest CSG and its reviewer got). After the edit, the run passes. M1 is 10 of 14 and the test's target is 10: TRISO now counts, and `beavrs-assembly` no longer does.

**M1 target, for the user.** `m1_target` 10 is `m1_target_unadjusted` 12 minus one per refused
probe: TRISO (W6-BL-2) and the startr deck. TRISO is no longer refused, so by the manifest's own
rule the target would be 11, and 10 of 14 would miss it. The combine did not change `m1_target`
or its basis (only the three flipped rows): whether the BEAVRS refusal replaces TRISO as a
deduction, or the target becomes 11 (M1 then fails until BEAVRS imports again), is the user's
ruling under F4 item 3.

**Ruled (F5, user, 2026-12-13).** The three flips are accepted. `m1_target` stays 10 with a new
basis: startr and BEAVRS are the two deductions, TRISO is closed. The BEAVRS deduction is a debt
(W6-BL-26) that W6 closes; the target becomes 11 in that change. `reuse_lattices: false` is not
made a default.

| Deck | Old verdict | New verdict | Code | Message | Why |
|---|---|---|---|---|---|
| `openmc-triso-lattice` | `refused:csg.kernel` (W6-BL-2) | import, 384 volumes | - | - | sm-boolean handles concentric spheres (BOOL `eee21393`) |
| `beavrs-assembly` | import | refused | `csg.merge` | `merging the lattice copies and the remainder: the faces Face#36 (cell 1253[0,0,0]/80/28) and Face#2071 (cell 1253[1,0,0]/80/28) overlap without matching boundaries (...); the importer did not imprint the neighbouring cells of this interface on each other (an import limit, not a defect of the deck); for a rectangular lattice, retry with options.reuse_lattices: false` | The new check reads the statuses of the last merge (CSG `d2d5513e`). Before, this lattice interface was imported with open faces (a T-junction between lattice elements that were never imprinted on each other), silently. The deck is valid: the refusal replaces a silently non-conformal `Ok`. This is an importer limit, not a deck defect |
| `fx-ref_beavrs_assembly` | import | refused | `csg.merge` | same | same deck (repo fixture) |

The `csg.merge` message wording is the combine's (review should_fix): the task's wording blamed the
deck ("the deck's cells do not fit"), and that is false for every case where the check fired.
The user should decide between three options:
1. accept the refusal;
2. make the import conformal: imprint neighbouring lattice elements on each other (a backlog candidate below);
3. default to `reuse_lattices: false` for such decks.

   Option 3 is not verified on BEAVRS. It came from the CSG worker's rectangular probe deck. The combine ran
   `fx-ref_beavrs_assembly` with `options: {reuse_lattices: false}` (intake runner,
   `SM_INTAKE_ONLY`, host load about 200), and it timed out at its 900 s budget without a verdict. The
   `csg.merge` message still names that option "for a rectangular lattice".

## 4. Kind changes (F4 item 4) and new codes

Kind changes:
- **sm-boolean:** 22 internal-invariant sites move to the new `BooleanError::Internal` (`bool.internal`, `Refused(Failed)`, text `internal error: ...; this is a defect in the kernel, please report it with the model`). `PinchedResult`, `BranchingCuts` and `NoTouch` are typed variants and keep their text and kind. The table is in `crates/sm-boolean/ERRORS.md`, with 35 `Unsupported` sites marked "unsure". The combine corrected the `arrange.rs:668` row: valid input reaches it (a slab edge tangent to a pin circle).
- **sm-csgbrep:**
  - typed kernel limits (incomplete imprint, tangent contact, pinched result, branching cuts) are `csg.unsupported` instead of `csg.imprint` or `csg.kernel`;
  - the hex z-plane imprint error text changed;
  - `csg.merge` has a new raise condition.
- **sm-rt:** `rt.check_overlaps` `csg.unsupported`: `code()` changes from `failed` to `unsupported`, same text.
- **sm-scheme-tet:** the `FailureKind` of these errors changes from `Internal` to a kind that allows a fallback (listed in `crates/sm-mesher/ERRORS.md`):
  - `OutOfRange` and `CoordinateRange`: Geometry;
  - `SteinerBudget`: Constraint;
  - `RecoveryFailed`: Geometry.

  A single-volume failure therefore ends as `NoApplicableScheme`, with the code carried and the `with_nodes` location dropped (TET review).
- **sm-scheme-pave:** two kernel budget sites become `PaveError::Budget` (`mesh.pave_budget`). The `FailureKind` stays Geometry.

New codes:
- errors: `bool.imprint_incomplete`, `bool.internal`, `mesh.coordinate_range`, `mesh.steiner_budget`, `mesh.boundary_recovery`, `mesh.pave_budget` (attempt only);
- internal only: `mesh.cancelled` (the op reports `cancelled`);
- notes and diagnostics: `import.merge_near` (warning note), `defeature.pass_cap` (warning), `mesh.run.conform_remesh_failed` (info).

Other behaviour:
- **conform report:** gains `remesh_error`, `refinement_points`, `point_cap` and `point_cap_reached` (`MesherConfig::with_max_refine_points`, default 20000, unchanged).
- **caps reported:** the ogrid sweep cap is reported. The thickness sample cap is reported only through `sm_sizing::thickness_field_report` (see the open items).
- **portable math (NUM):**
  - sm-tess has no `disallowed_methods` allow left;
  - the chord angle is computed in the `asin` form;
  - segment counts use a relative snapped ceil;
  - `hashed_direction` uses `fm_sin_cos`.

  NUM edited `crates/sm-rt-api` (a frozen contract crate) under its delegation: a dependency line plus the body of `hashed_direction`, with no signature change.

## 5. New backlog candidates and open items

1. **W6-BL-26 (committed for W6 by F5).** Lattice elements are never imprinted on each other. This causes the BEAVRS interface T-junction, now refused as `csg.merge`. Fix with a pairwise element imprint, or by merging the neighbours' edge subdivisions (CSG).
2. sm-boolean's `merge` overlap test reads outer loops only. Until it reads inner loops, `check_merge` skips `Overlapping` pairs with a holed face, so a mismatch there is still imported with open faces (CSG).
3. `crates/sm-csgbrep/tests/it/oracle.rs::the_beavrs_assembly_imports_with_the_analytic_fuel_and_agrees_with_openmc` is `#[ignore]` (slow) and still asserts the default import, which is now refused. Done in the follow-ups: it is replaced by `the_full_beavrs_assembly_is_refused_with_csg_merge` and a mini 3x3 oracle test, and the `membership` fields name the new test.
4. The thickness size-field cap is not visible in a real run. It needs `with_geo_size_fields(Arc::new(sm_sizing::size_field_geo))` in `crates/sm-server/src/standard.rs` plus a report-carrying hook on `MesherConfig` (sm-mesher owns `config.rs`; the MESHER report wrongly named sm-scheme-api). That changes behaviour, so it was not done in the combine.
5. A tet failure on a single volume now ends as `NoApplicableScheme` and loses the located `with_nodes` keys (the text is kept).
6. `defeature.pass_cap` has no op-level test. When the last allowed pass finishes the work exactly, the warning is a false positive.
7. sm-tess: there is no boundary test for a line length that is an exact multiple of `max_edge`.
8. 35 sm-boolean `Unsupported` sites are still classified "unsure".
9. `fx-ref_mini3x3_h2` hit its 900 s mesh budget in the MESHER worker's run under host load. In the combine's intake run it passed.
10. `milestone_w3b` failed once in a whole-workspace `cargo test` run without `W3B_PYTHON` (concurrent wheel builds, the race that `tools/ci.sh` avoids by building the wheel first). It passes alone and under `tools/ci.sh`.
