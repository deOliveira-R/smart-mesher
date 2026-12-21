# W6-13 report: the fold test, two validity criteria, BEAVRS judged by sound, the even spread (built, off by default), the consumers audited

Ruling F24. Base: `09e6cae1` (main `e217897a` plus ruling F24). Main did not move. Merged tips, in order:

| Tip | Task | Commit | Merge |
|---|---|---|---|
| SPREAD | the chain FOLD -> CRIT -> GATE -> SPREAD | FOLD `a6ed6e07`, CRIT `ab4c72a1`, GATE `021694ab` (its rustfmt commit `9a484330` is below it), SPREAD `83ef297a` | `7dc60db4` |
| HEX | the hex Jacobian-sign test (branches from FOLD) | `a9579ec7` | `2eabc68b` |
| AUDIT | what every consumer does with a sound mesh | `d37cc5e2` | `6faf1f6c` |

**Conflicts.** One, textual: `docs/design/w6/w613.md`. Both sides appended sections at the end of the file (CRIT and GATE
from the chain, HEX from HEX). Resolved by keeping both, HEX after GATE; no line of either side was changed.

**Left out (failed): none. Never started: none.** Every task passed its review. One part of SPREAD's aim is **not**
delivered: the even spread is built and tested but ships **off by default**, because one never-worse condition of F24
item 6 fails (section 1, SPREAD; open question 2). It must not be read as "the spread is the default".

**STOP FOR THE USER (F24, the reason accepted for `sound`).** AUDIT reports lost rays in our tracker on warped faces:
lines that graze the centre of a warped quad. On the slanted-core test block, 598 of 1,728 grazing lines are lost at
twist delta 0.02 (BEAVRS-like) and 655 at 0.2, against 0 of 1,728 on the planar control. Generic rays are not lost:
0 of 21,043 intervals (60,000 rays through random points of warped faces) on the mini BEAVRS mesh, chord sums closed to
5.2e-13. The mini-mesh harness does not send grazing lines, so how often a transport run meets one is not measured.
The cause has two parts (`w613-audit.md` section 2a): `entered_via` of the frozen contract `sm-rt-api` remembers only
the face, and a warped face can be crossed twice at one point (mechanism A, an api_change_request); `exit_generic`
drops crossings against the mean plane of a non-planar entry face (mechanism B, local to `sm-rt`). The acceptance check
`docs/design/w6/w613-audit/graze_accept.rs` fails 9 cases at delta 0.02 and is kept as written. This contradicts, for grazing
lines, the reason given for `sound` in `docs/ARCHITECTURE.md` ("the volumes, the validator and the tracker all use it,
so the two cells that share a face see the same surface"): the surface is shared, but the tracker does not follow it
for these lines. So the PR is a draft and not presented as ready. (The probe's counts at the finest offsets are not
bit-stable across machines: the AUDIT cloud rerun printed 658 at delta 0.2 where the committed log says 655.)

**For the user before the merge (F4 item 3).** Global pins: `tools/platform/expected.txt` unchanged; the census moves
three rows only, the hashes of three `sm-diag` schema goldens that CRIT (and the combine, one description line) changed
(section 4). Intake: no verdict flips. The BEAVRS test passes under `sound` (section 2).

## 1. Per task: what changed and what was measured

| Task | What changed | Measured (job ids) |
|---|---|---|
| FOLD (F24 item 2) | `sm-mesh-api` `validate.rs`: `ViolationCode::GeomJacobian` (`geom.jacobian`) and its check in `validate_geometry`, the exact Jacobian-sign test of the linear wedge (Bernstein form per vertical edge, A > 0, C > 0, B >= 0 or B^2 < AC, with a componentwise rounding guard `32 eps T` and a floor `2^-1000`); `wedge_jacobian_positive` and `jacobian_test_covers(CellShape)` public and re-exported. Runs under both criteria. Tests `tests/it/jacobian.rs` (10, analytic; six split-scale cells that the first guard passed) | `20261220-101029-w613-fold-crates4` (crates `sm-mesh-api sm-diag`) rc=0; `20261220-101959-w613-fold-down2` (downstream, intake) rc=0. Mini 1,008,957 wedges and full deck 30,639,096 wedges: `geom.jacobian` 0 before and after the move (`...-101036-w613-fold-mini3`, `...-102007-w613-fold-full3`). Cost: 171 ns per wedge, 20.7 % of `validate_geometry` on the mini (5 rounds, c3-standard-8); the deck timing has 2 rounds on c3d-highmem-8, below the TIMINGS rule (open item 6) |
| CRIT (F24 items 1, 3) | `sm-diag`: `ValidityCriterion { Flat, Sound }`, `ValidateOptions::criterion`, `Severity::Info` (orders after Error and Warning), `VALIDITY_SETTING`; under `sound` a `geom.planar` finding on a 4-vertex face whose every cell is linear and of a shape `jacobian_test_covers` accepts is `info`; the report gains `criterion` and `information` (both omitted at flat/zero, so a flat report is byte-identical). `sm-engine`: `Validity`, `ProjectConfig::validity` (omitted when flat), `Workspace::validity`/`set_validity`, closed-project switches; queries see the project settings. `sm-cli`: `smesh validity [flat\|sound]`. `sm-op-api`: three additive items (section 5). `docs/ARCHITECTURE.md`: subsection "Validity criteria". Tests `sm-diag tests/it/criterion.rs` (11), `sm-engine tests/it/validity.rs` | `20261220-114054-w613-crit-crates` (crates `sm-diag sm-engine sm-op-api sm-cli`) rc=0; `20261220-120736-w613-crit-down` rc=0. Reviewer's run on the mini: flat and default `false 37801`, sound `true 37801` with `information` 37,801 (`20261220-124334-w613-crit-review-mini2`) |
| GATE (F24 items 4, 5, 7) | `sm-mesher beavrs_sweep.rs`: the ignored red gate `the_mini_beavrs_mesh_is_valid_at_the_default_planarity` becomes `the_mini_beavrs_mesh_is_sound_with_its_planarity_findings_as_information`, not ignored (section 3). The CI job `beavrs-validity` is removed from `.github/workflows/ci.yml`. The full-deck harness prints both verdicts | `20261220-125203-w613-gate-crates` (crates `sm-mesher`) tests and clippys rc=0, fmt red on wrapping (fixed `9a484330`, checked by the combine gate); `20261220-131925-w613-gate-down` rc=0; full deck `20261220-125210-w613-gate-full`: 30,639,096 wedges, under `sound` valid with 910,824 `geom.planar` as information, `geom.jacobian` 0; under `flat` not valid, 910,824 |
| SPREAD (F24 item 6) | `sm-scheme-sweep`: `place.rs` `spread_column` (the interior nodes of a created column go on the straight line between its ends at their layer height), called by `emit.rs` `generate_prism` only when `spread && !near.is_empty() && layers > 1`; `SweepParams::spread`, **default false**, not serialised when false. Tests: two unit tests in `place.rs`, two in `near_caps.rs`. Doc `docs/design/w6/w613-spread.md` | Mini: information 37,801 -> 77,223, worst twist 1.1375 -> 0.2300 degrees (margin to the Transport warn 2.0x -> 10.0x), smallest flatness 0.999975 -> 0.999999, scaled Jacobian not lower, volumes against CAD unchanged, OpenFOAM non-orthogonality Fail lower; **Transport `edge_ratio` Fail +5 (mini) and +100 (deck), Warn lower by the same** (`20261220-162518-w613-spread-mini2`, c3-standard-8; deck `...-152349-...-full-on-2` / `...-152356-...-full-off-2`). Mesh time: mini 4.857 s off, 4.814 s on (4 interleaved rounds). `crates sm-scheme-sweep sm-mesher` `20261220-162534-w613-spread-crates2` rc=0; downstream with the default off `20261220-165226-w613-spread-down-off` rc=0 |
| HEX (F24 items 2, 9) | `sm-mesh-api` `validate.rs`: `hex_jacobian_status` (`JacobianStatus` Positive, Negative, Undecided), `hex_jacobian_positive`, constants `HEX_JAC_DEPTH` 30, `HEX_JAC_GRACE` 10, `HEX_JAC_BOXES` 65,536; 27 Bernstein coefficients of the trilinear determinant, bisection with carried rounding radii, no heap allocation; `validate_geometry` fires `geom.jacobian` on a linear hex that is not Positive ("undecided" or "not positive" in the detail); `jacobian_test_covers(Hex)` true, so `sound` now reads hex quads as information. Tests `tests/it/jacobian_hex.rs` (7, analytic and against dense sampling) | `20261220-122607-w613-hex-crates2` (crates `sm-mesh-api sm-diag`) rc=0; downstream on the final code `20261220-123516-w613-hexrev-down` (the reviewer's) rc=0. 80^3 hex block, c3-standard-8, interleaved, 15 values: 0.4506 s -> 0.6086 s (309 ns per cell, +35 %) (`20261220-122614-w613-hex-time4`). The worst case, a cell that uses the whole box budget, is not timed (open item 7) |
| AUDIT (F24 item 1) | Tests only, in `sm-rt`, `sm-meshio`, `sm-poly`, `sm-smooth`, `sm-quality` (`warped_wedges.rs`, `warped_columns.rs`, one test appended to `agg_op.rs`), and `docs/design/w6/w613-audit.md` with its harness. No library code. Verdict table in section 7 | `20261220-082624-w613-audit-crates2` (all five crates), `...-091642-...-crates3` (`sm-rt sm-poly`), `...-094808-...-crates4` (`sm-rt sm-smooth`), `...-100619-...-review3-smooth` rc=0; mini mesh `...-081859-w613-audit-mini-nt`, `...-083318-w613-audit-mini-q`; grazing `...-094815-w613-audit-graze` (red as expected) |
| combine | after the first gate (section 8): the `sm-mesh` mirror of `validate_hash` follows HEX's input change (section 3), and `crates/sm-py/python/smartmesh/ops.pyi` is regenerated (`mesh.validate` takes `criterion`; CRIT had not regenerated the stub). Before it: `sm-diag criterion.rs`: one test, a hex with one warped quad is invalid under `flat` and valid under `sound` with one information finding, and a folded hex is a `geom.jacobian` error under both (HEX and CRIT had not run together); the `MeshValidate` rustdoc names linear wedges and hexes (its schema golden follows); `ARCHITECTURE.md` sound bullet: the hex is covered, and the CRIT reviewer's corrections (no tet, Exodus is a format not a reader, "strictest" dropped); a stale comment in `sm-smooth warped_columns.rs`; the comment of `criterion::information_sorts_after_errors_and_warnings` says what it tests; `tools/ci/onethread.txt` two rows and the totals; the census rows (section 4); this report | `20261220-173346-w613-combine-crates` (crates `sm-diag sm-mesh-api sm-smooth sm-poly`, c3d-standard-8): fmt, build, test, test-1thread, clippy, clippy-libm rc=0, 393 tests passed |

## 2. The BEAVRS test (F24 item 5)

Job `20261220-173338-w613-combine-beavrs` (c3d-standard-8, `--worktree .`, tree `13060bbf`):
`cargo test -p sm-mesher --all-features --test it -- --exact beavrs_sweep::the_mini_beavrs_mesh_is_sound_with_its_planarity_findings_as_information --nocapture`.

```
before the move: sound true 37801 37801 {geom.planar: 37801} flat false 37801 {geom.planar: 37801}
before the move: face flatness under the transport profile: warn 0, fail 0, smallest 0.9999753665581878
after the move: sound true 37801 37801 {geom.planar: 37801} flat false 37801 {geom.planar: 37801}
after the move: face flatness under the transport profile: warn 0, fail 0, smallest 0.9999753665581878
test beavrs_sweep::the_mini_beavrs_mesh_is_sound_with_its_planarity_findings_as_information ... ok
```

**Passes.** Valid under `sound` before and after the move, no error of any code, 37,801 `geom.planar` as information;
not valid under `flat`, the same 37,801 as the only code; no face Warn or Fail on Transport flatness. The CI job
`beavrs-validity` is gone, so every CI job must be green from this wave on. `PLANAR_INFORMATION` stays 37,801 because
the spread is off.

## 3. Assertions that changed in any test (F19 item 1, F20 item 2)

| Test | Old | New | Count or criterion |
|---|---|---|---|
| `sm-mesher beavrs_sweep::the_mini_beavrs_mesh_is_valid_at_the_default_planarity` (ignored, CI job `beavrs-validity`) renamed `the_mini_beavrs_mesh_is_sound_with_its_planarity_findings_as_information` (not ignored) | `valid` and `final_valid` are `"true 0"` under the default criterion | before and after the move: under `sound` `"true 37801 37801"` (valid, total, information) and by_code `{geom.planar: 37801}`; under `flat` `"false 37801"`, by_code `{geom.planar: 37801}`; Transport `face_flatness` `(n_warn, n_fail) == (0, 0)` | **criterion**, changed by the user's decision F24 items 4 and 5 (not to pass a result); the 37,801 is the old documented red-gate **count**, now the pin `PLANAR_INFORMATION` |
| `sm-mesher beavrs_sweep::the_sweepable_mini_beavrs_volumes_mesh_as_wedges_with_their_cad_volumes` | doc comment | doc comment rewritten; no assertion changed | neither |
| `sm-mesh-api validate_hash::geometry_checks_report_volume_and_planarity` | vertex 7 at `(0, 1, 1.3)`; `geom.planar` found; empty at loose planarity | that input is kept with a new assertion that `geom.jacobian` fires (the cell is degenerate: J = 0 exactly at a corner); the planarity, loose and volume assertions are unchanged in form, on vertex 7 at `(1, 1, 1.3)` (the lift the test comment describes) | an **input** change with a stronger assertion added; no tolerance moved. The HEX reviewer checked the degeneracy in exact arithmetic and accepted it |
| `sm-mesh-api jacobian::coverage_function_is_the_linear_wedge_only` (added by FOLD this wave) renamed `..._wedge_and_hex` | `jacobian_test_covers(Hex)` false | true | the covered shapes, F24 item 9 |
| `sm-mesh-api jacobian::tiny_scale_cells_with_negative_determinant_fail` (FOLD, this wave) | its own family | calls `one_tiny_height_with_negative_determinant_fails` first | added cases, stricter |
| `sm-mesh contract_validate_hash::geometry_checks_report_volume_and_planarity` (the `sm-mesh` mirror of the row above, changed by the combine) | as above | the same change as HEX's, line for line: the old input asserts `geom.jacobian`, the planarity assertions run on `(1, 1, 1.3)` | the same **input** change; found red by the first combine gate (HEX had changed only the `sm-mesh-api` copy, and `downstream` does not run `sm-mesh`) |
| `sm-smooth warped_columns::smoothing_a_wedge_lattice_...` (AUDIT, this wave) | | also asserts `sm_quality::validity` `(128, 0, 0)` in all 8 runs | added, stricter |

Every other test change is a new test. No test was deleted, weakened or newly ignored. No tolerance, quality limit or
profile changed. `ValidateOptions::default()` gains `criterion: Flat` (the old behaviour).

## 4. Pin table

| Pin | State | Moved | Cause |
|---|---|---|---|
| `tools/platform/expected.txt` (macOS rows) | unchanged (`tools/bless.sh --check --no-linux all`: `unchanged`; Linux rows NOT CHECKED, `--no-linux`; the GitHub gate checks x86_64) | 0 | none |
| `docs/design/w6/census-base.txt` | 3 rows blessed, then `census.sh --compare`: **0 differing of 300 keys** | 3 | `golden-reviewed` rows of `sm-diag` `mesh.validate.input.schema.json` (CRIT: the `criterion` parameter; the combine: its description names the wedge and the hex), `mesh.validate.output.schema.json` (CRIT: `criterion`, `information`, the `info` severity), `mesh.quality.output.schema.json` (CRIT: the `info` severity). A `# note:` line records it |
| goldens | the three `sm-diag` schema goldens above moved inside their crate (CRIT, combine); `mesh.validate.reply.json` and `mesh.quality.reply.json` unchanged; every golden test passes | 3 files | as above |
| `rtbench`, `flat`, `viewdist` | unchanged | 0 | none |
| geometry hashes of meshes with near volumes | unchanged (the spread is off) | 0 | none |
| `PLANAR_INFORMATION` (`beavrs_sweep.rs`) | 37,801, the old red-gate count, now a named constant | 0 | with the spread on it would be 77,223 (`20261220-145609-w613-spread-down-on`) |
| `tools/intake/manifest.json` | no verdict flips (section 8) | 0 | none |
| 17x17 exit hashes (`5f5845765a12fe83 c756d7e30cfdff37`), estimate 4,112,210 | unchanged (section 8) | 0 | none |

Local, macOS arm64, tree `104a432f` (sources as at `13060bbf`): `CARGO_PROFILE_DEV_DEBUG=line-tables-only
CARGO_PROFILE_TEST_DEBUG=line-tables-only CARGO_INCREMENTAL=0`; `cargo build --workspace --exclude sm-py --all-features`
rc=0; `tools/bless.sh --check --no-linux all` rc=1 on the three census rows only, then `tools/bless.sh --no-linux census`
and the compare rc=0; `cargo fmt --all -- --check` rc=0; `tools/ci/onethread.sh --check` rc=0 (51 packages, 251
filters, 833 of 5,263 runnable tests). Rows added to `onethread.txt`: `criterion::the_report_is_bit_identical_across_runs_and_threads`
(sm-diag, CRIT asked for it) and `jacobian_hex::deterministic_and_allocation_free` (sm-mesh-api). The BEAVRS test
is not added: it compares no hash and its `PLANAR_INFORMATION` is a count, not a hash or golden; the `sm-mesher` line
lists none of the `beavrs_sweep` tests (its count-pinned sibling neither), and it runs at 1 thread only in the full
second pass on main.

## 5. Additions to the frozen crates

- `sm-mesh-api` (F24 item 7 delegated one `ViolationCode` and its check; the rest is beyond that letter and is listed
  for the orchestrator to accept or drop, as the reviewers said):
  - `ViolationCode::GeomJacobian` (`geom.jacobian`) and its check inside `validate_geometry` (FOLD wedges, HEX hexes);
  - `pub fn jacobian_test_covers(CellShape) -> bool` (wedge and hex, linear only), the function CRIT calls;
  - `pub fn wedge_jacobian_positive(&[[f64; 3]; 6]) -> bool` (FOLD);
  - `pub enum JacobianStatus { Positive, Negative, Undecided }`, `pub fn hex_jacobian_status(&[[f64; 3]; 8]) -> JacobianStatus`,
    `pub fn hex_jacobian_positive`, `pub const HEX_JAC_DEPTH`, `HEX_JAC_GRACE`, `HEX_JAC_BOXES` (HEX);
  - `src/lib.rs` re-exports these (also reachable as `sm_mesh_api::validate::*`); HEX's lib.rs diff also re-wraps
    that `pub use` block (cargo fmt).
- `sm-op-api` (CRIT, F24 item 7, additive): `QueryCtx::setting(&self, key: &str) -> Option<&'a str>`,
  `QueryCtx::with_settings(self, settings: &'a BTreeMap<String, String>) -> Self`,
  `Engine::run_query_with_settings(&self, state, name, input, ctl, settings: &BTreeMap<String, String>)`; `run_query`
  unchanged.
- `sm-testkit`, `sm-rt-api`: untouched. AUDIT's api_change_request on `sm-rt-api` (`TrackState::entered_tri`) is open.

## 6. Intake, and the meshes on which `geom.jacobian` fires

Intake: no verdict flips (section 8). `geom.jacobian` fires on no mesh of a pinned test, golden, intake row
or BEAVRS deck: 0 of 1,008,957 (mini) and 0 of 30,639,096 (deck) wedges, FOLD and GATE. It fires on constructed test
cells only: the folded wedges and hexes of `jacobian.rs`, `jacobian_hex.rs`, `sm-diag criterion.rs` and `validate.rs`,
and the degenerate hex of `validate_hash` (above). A wedge whose volume check already failed also carries
`geom.jacobian` when its determinant is not positive (no pinned mesh has one).

## 7. AUDIT: the consumers' verdicts (`w613-audit.md` section 2)

| Consumer | Verdict |
|---|---|
| `sm-rt` tracker, rays that cross a warped face transversally | fine: chord sums to 1.4e-15, crossings at the fan point to 5e-15, 0 lost of about 2,230 seeded lines per delta; mini mesh 0 lost of 21,043 intervals |
| `sm-rt` tracker, lines that graze the centre of a warped face | **open (the STOP item)**: 598 of 1,728 lost at delta 0.02, 655 at 0.2, planar control 0 |
| `sm-rt-api` `TrackState::entered_via` (and the C ABI `SmrtState`) | **open**: assumes a face is crossed once at a point; api_change_request `entered_tri` |
| `sm-rt` `mesh.nonplanar_face` report, `C_CONVEX` | fine, as designed |
| exporters VTU, Gmsh, Abaqus, CGNS; Exodus (harness, crate not edited); Fluent | fine: node lists exact, mapped volumes analytic, Jacobian positive |
| OpenFOAM, defaults | fine, unrelated to the warp |
| OpenFOAM `split_warped_faces` (off by default) | open, report only: the split makes the cells concave |
| Gmsh round trip | fine |
| `sm-poly` `dualize`, `stats.rs`, `polydata.rs`, `prep.rs`, `wall.rs` | fine |
| `sm-poly` `sweep_op.rs` | fine, with a note (the warp changes the order, correctly) |
| `sm-poly` `coarsen.rs` through `mesh.agglomerate` | fine, as designed; it limits agglomeration to groups whose outer faces are planar |
| `sm-poly` `agg.rs` `MeshAgglomerate` (validates the coarse mesh at the default, i.e. `flat`) | open: refuses `geom.planar` on a sound wedge mesh; needs the criterion read there |
| `sm-smooth` `prep.rs`, `kernel.rs` | fine on a wedge mesh, every wedge passes the Jacobian-sign test after smoothing |
| `sm-quality` `convexity.rs`, `fv.rs`, `validity()` | fine |
| `sm-quality` `profile.rs` Transport flatness | fine, a grade: BEAVRS-like twist Ok, a 10 degree twist Fail |
| `sm-rt-api` `input.rs` `planarity_tol` (a second planarity measure, relative to the bbox diagonal) | open, proposal only (no row of its own in the AUDIT table; its open item 3) |

## 8. Combine gate

| Check | Job / where | Machine | Tree | Result |
|---|---|---|---|---|
| `tools/cloud/run.sh gate`, first run | `20261220-175521-w613-combine-gate` | c3d-standard-8 | `104a432f` | **red**: ci rc=100 (nextest 5261 of 5262, the one failure `sm-mesh contract_validate_hash::geometry_checks_report_volume_and_planarity` at line 337, `loose.is_empty()` on the degenerate hex: the mirror HEX did not change), py rc=1 (`ops.pyi is out of date; run tools/gen_stubs.py`), intake rc=0. Both fixed in the combine (`fc86c37a`, `17b0294c`); the stub was generated in `20261220-182855-w613-combine-stubs`, where `py.sh` passed |
| `tools/cloud/run.sh gate` (ci, py, intake) | `20261220-183615-w613-combine-gate2` | c3d-standard-8, AMD EPYC 9B14 | `17b0294c` | **rc=0**: ci rc=0 (2456 s; nextest 5262 of 5262 passed, 75 skipped; `onethread.sh` 832 of 5262), py rc=0 (93 s), intake rc=0 (190 s, 3 of 3). The warm-server flake did not occur |
| `tools/cloud/run.sh exitcaps` | `20261220-175528-w613-combine-exitcaps` | c3-standard-8, Xeon Platinum 8481C | `104a432f` | **rc=0**, 3 rounds under every cap (table below); the later commits change tests, a stub and documents only |
| the BEAVRS test by name | `20261220-173338-w613-combine-beavrs` | c3d-standard-8 | `13060bbf` | passes (section 2) |
| crates `sm-diag sm-mesh-api sm-smooth sm-poly` | `20261220-173346-w613-combine-crates` | c3d-standard-8 | `13060bbf` | rc=0 |
| bless check, census, fmt, onethread check | local | macOS arm64 | `104a432f` | section 4 |
| GitHub, all jobs | the PR | GitHub runner | tip | recorded in the PR body |

Exit test (17x17 assembly, wedge route), caps of F14 item 2:

| Round | Default pool, wall / CPU / peak (cap 85 s, 7 GB) | One thread, wall / CPU / peak (caps 115 s, 115 s, 7 GB) |
|---|---|---|
| 1 | 51.3 s / 91.5 s / 4719 MB | 73.0 s / 73.0 s / 4659 MB |
| 2 | 51.3 s / 91.7 s / 4717 MB | 73.2 s / 73.2 s / 4659 MB |
| 3 | 51.5 s / 91.8 s / 4715 MB | 73.4 s / 73.4 s / 4659 MB |

Every round: estimate **4,112,210**, cells 3,531,240, final hashes `5f5845765a12fe83 c756d7e30cfdff37` (all as W6-12).

**Intake.** The gate's intake step (`milestone_w5_intake`) passed in both runs (3 of 3): every verdict is as in
`tools/intake/manifest.json`. **No intake verdict flips**; `geom.jacobian` (wedge or hex) fires on no intake mesh. The
manifest is untouched.

## 9. Open items, for the user and the orchestrator

1. **STOP FOR THE USER: grazing lines are lost by the tracker on warped faces** (above; `w613-audit.md` 2a). Mechanism
   A is a change of the frozen `sm-rt-api` contract and the C ABI (about 40 lines plus about 45 tracker sites);
   mechanism B is local to `sm-rt` `walk.rs` `exit_generic` (20 to 40 lines). Acceptance check `graze_accept.rs`.
   Whether it becomes a red gate test with its own CI job (the BEAVRS precedent) is the orchestrator's call.
2. **The even spread as the default** (F24 item 6): the Transport `edge_ratio` rule (ratified warn 20, fail 200) has
   Fail +5 on the mini (5 cells from 199.96..199.9996 to 200.010..200.045, about 0.02 % over the limit, in volumes 236,
   1031 and 1073) and +100 on the deck, Warn lower by the same, Warn+Fail unchanged (mini 1,004,799); no cell moves the
   other way. Context from the SPREAD reviewer: `mesh.preserve_volume`, an accepted step, moves the same rule by 92
   cells from Warn to Fail on the mini with the spread off (255,413 / 749,386 before, 255,321 / 749,478 after); the
   largest edge_ratio is the same with and without the spread (1907.53 on both decks); about 1 M cells are past the
   warn limit. What the spread improves: worst twist 5 times smaller, `1 - flatness` about 24 times smaller,
   non-orthogonality Fail lower. Whether 0.02 % over a ratified limit is "worse" is the user's question; no criterion
   was edited. If the user says yes: `spread` true in `params.rs`, `PLANAR_INFORMATION` 37,801 -> 77,223 with the
   cause "the even spread", a 1-vs-N hash test with `spread` true, and the deck timing re-taken interleaved on
   c3-standard-8.
3. `sm-poly` `agg.rs` `MeshAgglomerate` validates the coarse mesh under `flat` only; it should read the criterion.
4. OpenFOAM `split_warped_faces` makes cells concave on a sound mesh: leave it, or document it as an option for
   `flat` consumers (the user's choice).
5. Two planarity measures (`sm-rt` bbox-relative, `GeomTol` `sqrt(area)`-relative): 91,201 against 37,801 faces on the
   mini; a proposal, none of the tolerances changes.
6. FOLD's full-deck timing has 2 rounds on c3d-highmem-8; the TIMINGS rule asks for 3 rounds on c3 (c3-highmem-8 has
   the room). The conclusion does not depend on it (spread between rounds 0.03 %).
7. HEX: the worst case (a cell that uses the whole 65,536-box budget) is not timed; the slowest probed cell took 37 us.
   `docs/design/w6/w613-hex/validate-base.rs` is a 1,463-line copy kept for the timing harness.
8. The validity setting is a project property, not a journal step; an exported script carries it as a header comment
   only, so a replay into a fresh project gives `flat` (as for `history`). `smesh validate` has no `--criterion` flag
   and its text output does not name the criterion or the information count.
9. Higher-order wedges and hexes are skipped by the Jacobian test; tets, pyramids and polyhedra have none (their
   planarity rule stays under both criteria).
10. Files outside the stated ownership, disclosed by the workers: `sm-mesh-api/src/lib.rs` (FOLD, HEX),
    `docs/design/w6/w613-fold/`, `w613-hex/`, `w613-spread/`, `w613-audit/` (harnesses).
11. AUDIT asks for `sm_testkit::meshes::slanted_wedge_block(delta)` (frozen crate) and offers its Exodus harness as a
    test of `sm-exodus`.
12. F24 item 8 (level layers under `sound`) stays open, as the ruling says.
13. HEX's decision request: the input of `validate_hash::geometry_checks_report_volume_and_planarity` changed (a
    degenerate hex that now fires `geom.jacobian` keeps that input with the new assertion; the planarity assertions
    move to the lifted cell the comment describes). The HEX reviewer accepted it after an exact-arithmetic check. The
    combine made the same change in the `sm-mesh` mirror (a test of another crate) to make the gate green. Accept or
    reject both together.
14. CRIT's choice: a `flat` report omits `criterion` (absence means flat), so the flat JSON stays byte-identical.
15. GATE's full-deck harness `full.rs` prints a `geom.jacobian` count of 0 when the `by_code` row is missing, not only
    when the code is absent (harness only; the raw rows show the truth).
16. `w613-audit.md` section 7 still says the grazing test was run with `--ignored`; section 8 says it left the crate
    (the acceptance check is `graze_accept.rs`, run by `graze-run.sh`). The `sm-rt-api` `planarity_tol` consumer has
    no row of its own in its table (section 7 above adds it).
17. SPREAD: the Transport-only rule `boundary_face_count` is not in the `mesh.quality` report, so the never-worse check
    did not read it (topology only, so it cannot move).
