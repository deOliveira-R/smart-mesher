# W6-15 report: the replay defects fixed; the tracker's grazing defect as a red gate, measured on the mini BEAVRS mesh

Rulings F26 and F27. Combined on top of PR #47: base `50c20311` (the tip of `w6/13-combined` plus F27). Neither
`origin/w6/13-combined` nor `origin/main` (`e217897a`) had moved, so neither was merged again. Merged tips:

| Tip | Task | Commit | Merge |
|---|---|---|---|
| REPLAY | the replay defects of F26 item 5 | `57dcf9f0` | `c828e6ee` |
| GATE | the red gate and the measurement on the mini BEAVRS mesh (F27 items 2 and 3a) | `2a7934a8` | `fb65694b` |

**Conflicts: none.** **Left out (failed): none.**

**The tracker is not fixed.** Lines that graze a warped face near its centre or along its spokes are lost today. The
test `crates/sm-rt/tests/it/graze_accept.rs` holds that: it is ignored in the ordinary run and run by its own CI job
`tracker-grazing`, which is red and blocking until a later wave fixes the tracker (F27 item 2). The two candidates for
the fix (F27 item 3b, the flight line; 3c, cutting cells with a non-planar face into tetrahedra for tracking only) are
being prototyped in a separate run, with no crate and no contract change. No result of theirs is claimed here.

## 1. REPLAY: what changed

- The script export always writes the header line `// project setting: validity "flat|sound"`, `flat` too
  (`sm-engine/src/script.rs`). A replay therefore judges as its source did, whatever the target project is set to.
  Reading "no line" as `flat` was rejected: it would silently move scripts written by hand, and older exports, onto
  `flat` on a `sound` project. A script with no such line (by hand), or with a line naming an unknown value, leaves
  the project's setting as it is (documented on `script_validity` and in `crates/sm-cli/DESIGN.md`).
- `smesh run` puts the previous validity back when the run fails (`sm-cli/src/lib.rs`: `execute` wraps `execute_rest`;
  on an error the project is retired from any warm server and the previous setting is written back).
- A project that `run` creates itself starts with the header's validity (created through a short connection, then set),
  and is put back to `flat` if the run fails.
- `crates/sm-cli/DESIGN.md`: the `validate` row names `[--criterion flat|sound]` and the text suffix; the `run` row says
  what `run` does with the header.

Tests added (`sm-cli/tests/it/script_export.rs`):
`a_replay_on_an_existing_project_takes_the_setting_of_its_source_in_both_directions`,
`a_failed_run_leaves_the_validity_of_the_project` (a syntax error, and a failure at the second statement, both
directions), `a_project_created_by_run_starts_with_the_validity_of_the_header` (and its failing case). The worker
reverted the source change locally and the four tests (three new, one adjusted) failed; with the change they pass.
The test meshes have no warped quad, so the tests check that the setting and the report's `criterion` travel, not
that a verdict differs.

Goldens: **none moved.** No golden file holds an exported script with this header (`sm-lang`'s `record.rs` export
has a different header and is untouched); `tools/bless.sh --check --no-linux all` passes every golden test and the
census compares 0 differing of 300 keys (section 5).

Jobs (worker): `20261221-172603-w615-replay-crates` at `6216e804` (build, test at N and 1 thread, clippy-libm rc=0;
fmt and clippy failed on two lines, fixed in `57dcf9f0` and checked locally by the reviewer), downstream
`20261221-172611-w615-replay-down` rc=0. The combine gate (section 6) runs the tip.

## 2. The red gate

`docs/design/w6/w613-audit/graze_accept.rs` moved with `git mv` to `crates/sm-rt/tests/it/graze_accept.rs`. Cases,
bounds and assertions are unchanged (the reviewer diffed it against `50c20311`); only the head comment and
`#[ignore = "red gate (F27): run by the CI job tracker-grazing, which stays red until the tracker is fixed"]` are new.
It is the only test newly ignored in this wave. The CI job `tracker-grazing` (`.github/workflows/ci.yml`) is its own
job, blocking, with no `continue-on-error`; its comment names F27 and says the `ignore` and the job are removed together.
It runs

    cargo test -p sm-rt --test it -- --ignored --exact graze_accept::rays_grazing_the_centre_of_a_warped_face_are_not_lost --nocapture

Measured at the combine, job `20261221-195518-w615-combine-redgate` (c3d-standard-8, AMD EPYC 9B14, tree `6e76f554`).
Logs: `/private/tmp/claude-501/s/606246766085/scratchpad/w615-combine-redgate-{graze,graze-ordinary,beavrs}.log`.

- The job's command fails on the test's own assertion (exit 101):

  ```
  panicked at crates/sm-rt/tests/it/graze_accept.rs:110:9:
  9 grazing cases failed, first: ["delta 0.02 face 0 B': parallel to the mean plane, -1e-3 off the apex: lost true chord 1.2110004988623608 vs 2.4353072119300623", "delta 0.02 face 0 in the mean plane through the apex: lost true chord 1.6919735578176944 vs 2.434249270044918", "delta 0.02 face 1 A: through the apex, tilt 1e-3: lost true chord 0.7356183604101211 vs 2.4275529234265343", ...
  test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 208 filtered out; finished in 0.36s
  ```

- The ordinary run: `ignored, red gate (F27): ...`, `test result: ok. 0 passed; 0 failed; 1 ignored`.
- **The BEAVRS test passes, unedited** (exit 0, 37.9 s):
  `beavrs_sweep::the_mini_beavrs_mesh_is_sound_with_its_planarity_findings_as_information` prints, before and after the
  move, `sound true 37801 37801 {geom.planar: 37801} flat false 37801 {geom.planar: 37801}` and `face flatness under the
  transport profile: warn 0, fail 0, smallest 0.9999753665581878`.

## 3. The size of the defect on the mini BEAVRS mesh, with its control

Full document: `docs/design/w6/w615-beavrs-graze.md` (harness `w615-beavrs-graze/`; jobs
`20261221-185008-w615-gate-graze3` and `20261221-172841-w615-gate-ordinary`, c3d-standard-8). The tracker is as it is.

- The mini mesh (1,008,957 cells) has 91,201 faces the tracker calls non-planar, all interior. Their warp (deviation
  over the face diagonal) has median 3.1e-8 and maximum 1.28e-5: two to five orders below the test block of the red gate.
- Constructed lines on 2,050 non-planar faces and on a planar CONTROL of 2,050 faces (672 traces per face, 1,377,600 per
  set), judged against an independent reference (the boundary faces' fan triangles). **At tilt 1e-6, 19,009 of 459,200
  traces (4.1 %) are lost on the non-planar faces and 0 on the control.** At tilts 1e-3 and 1e-2 (the red gate's) none
  is lost: on this mesh the grazing window is a tilt of about the warp. 1,761 of the 2,050 non-planar faces (86 %) lose
  at least one ray off the face plane, from the first decade of warp above the tolerance (smallest failing warp 1.15e-9).
  The in-plane rows (tilt 0, 1e-12, 1e-9) fail in the control too (lines in a face plane or through a vertex); they are
  not the warp defect.
- Ordinary isotropic rays, 1,000,000 per family (through a random point of a non-planar face; from a random point of
  the bounding box): **0 lost**, 0 zero-length pairs, 0 over the chord bound, with 65.6 million crossings of non-planar
  faces in the first family. Bounds: below 3e-6 per ray and below 5e-8 per crossing (95 %). The argument for the rate
  and its uncertainty (the smallest grazing angle was not recorded) are in the document; the combine applied the
  reviewer's two corrections to that paragraph (which term is flux weighted; f between about 0.01 and 0.06, and
  t below about 6e-5 from the measured 0).

## 4. Assertions that changed in any test (F19 item 1, F20 item 2)

All are in REPLAY's crates and follow from one cause: the export always writes the header line. None is a criterion; no
tolerance, bound, cap, count of a mesh, or the BEAVRS test changed. The grazing test is moved, not edited (section 2).

| Test | Old | New |
|---|---|---|
| `sm-engine validity::the_script_export_names_the_setting_only_when_it_is_not_the_default`, renamed `the_script_export_always_names_the_setting` | `assert!(flat.iter().all(\|t\| !t.contains("validity")))` | `assert!(flat.iter().all(\|t\| t.contains("// project setting: validity \"flat\"")))` |
| same test, "only the header line differs" | `assert_eq!(without, flat[i])` (the line stripped from the sound export only) | `assert_eq!(without(&t), without(&flat[i]))` (stripped on both sides) |
| `sm-engine validity::the_header_line_of_an_export_is_read_back` | `assert_eq!(script_validity(&text(&ws)), None)` for a flat export | `assert_eq!(script_validity(&text(&ws)), Some(Validity::Flat))`, plus `assert_eq!(script_validity("let a = 1\n"), None)` for a script by hand |
| `sm-cli script_export::a_replay_judges_by_the_validity_of_the_source` | `assert_eq!(text.contains("project setting: validity"), criterion.is_some())` | `assert!(text.contains(&format!("// project setting: validity \"{setting}\"")))` |

## 5. Pin table

| Pin | State | Moved | Cause |
|---|---|---|---|
| `tools/platform/expected.txt` (macOS rows) | `unchanged` (`tools/bless.sh --check --no-linux all` rc=0; Linux rows NOT CHECKED, `--no-linux`; the GitHub gate checks x86_64) | 0 | none |
| `docs/design/w6/census-base.txt` | `census-merge: 0 changed row(s)`; `census.sh --compare`: **0 differing of 300 keys** | 0 | none |
| goldens (`bless.sh golden`) | every golden test passes | 0 | no golden holds an exported script's validity header |
| `rtbench` (`expected_sha256.txt`), `flat` (`flat_golden.rs`), `viewdist` | `unchanged` | 0 | none: no tracker code changed |
| `PLANAR_INFORMATION` (`beavrs_sweep.rs`) | 37,801 | 0 | none |
| `tools/intake/manifest.json` | no verdict flips (the gate's intake step, 3 of 3) | 0 | none |
| pinned values inside REPLAY's tests | section 4 (assertions on the header line; no hash, count or golden) | 4 assertions | the export always writes the header |
| 17x17 exit hashes, estimate | the exitcaps job (section 6), recorded in the PR body | expected 0 | none: no mesher or tracker code changed |

Local, macOS arm64, tree `fb65694b` (`6e76f554` differs in four doc files only): `CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only
CARGO_INCREMENTAL=0`; `cargo build --workspace --exclude sm-py --all-features` rc=0; `tools/bless.sh --check --no-linux all`
rc=0 (every kind `unchanged`, every golden test passes); `tools/census/census.sh --compare docs/design/w6/census-base.txt`
rc=0, 0 differing of 300 keys; `cargo fmt --all -- --check` rc=0; `tools/ci/onethread.sh --check` rc=0 (51 packages, 251
filters, 837 of 5,271 runnable tests; the totals comment of `onethread.txt` restated from 834 of 5,268). No row added:
the three new REPLAY tests are picked up by the existing `script_export::` filter; the grazing test is ignored and
asserts no hash or 1-vs-N comparison.

## 6. Combine gate

| Check | Job / where | Machine | Tree | Result |
|---|---|---|---|---|
| `tools/cloud/run.sh gate` (ci, py, intake) | `20261221-195511-w615-combine-gate` | c3d-standard-8, AMD EPYC 9B14 | `6e76f554` | **rc=0**: ci rc=0 (2493 s; nextest 5270 of 5270 passed, 76 skipped, the grazing test among them; `onethread.sh` 836 of 5270), py rc=0 (96 s, `py.sh: ok`), intake rc=0 (195 s, 3 of 3). The warm-server flake did not occur |
| `tools/cloud/run.sh exitcaps` | `20261221-204752-w615-combine-exitcaps` | c3-standard-8 | `6e76f554` (+ the `onethread.txt` comment) | the job waited in the c3 queue when this report was committed; its result (rc, 3 rounds under every cap, the estimate and the exit hashes) is recorded in the PR body |
| grazing test and BEAVRS test by name | `20261221-195518-w615-combine-redgate` | c3d-standard-8 | `6e76f554` | grazing red on its assertion, BEAVRS passes (section 2) |
| bless check, census, fmt, onethread check | local | macOS arm64 | `fb65694b` (+ docs) | section 5 |
| GitHub, all jobs | the PR | GitHub runner | tip | recorded in the PR body; `tracker-grazing` red by design |

The commits after `6e76f554` change this report and the totals comment of `onethread.txt`.

## 7. Combine edits

Docs only: the REPLAY reviewer's corrections (`w614-smalls.md` item 2 restated, the `run` row of `crates/sm-cli/DESIGN.md`
names the unknown-value case), the GATE reviewer's two corrections to the argument paragraph of `w615-beavrs-graze.md`,
one sentence in `docs/ARCHITECTURE.md` (paragraph "The surface of record of a warped quad": the tracker loses lines that
graze a warped face today, with the numbers on the test block and on the mini BEAVRS mesh, and the red job
`tracker-grazing` holds it), the `onethread.txt` totals comment, and this report.

## 8. Open items

1. **The tracker loses grazing lines on warped faces** (section 3). The red job `tracker-grazing` stays until a later wave
   fixes it. The two candidates of F27 items 3b and 3c are prototyped in a separate run; only one that passes comes back
   to the user, with the exact state fields it needs and a check that refuses a C client built against an older header.
2. REPLAY, reviewer's should-fix not applied (code, `sm-cli`): the restore after a failed run discards its own result
   (`let _ = ...set_project_validity(&project, prev)`), so a failed restore leaves the project switched with no message,
   and the only note the user sees is the earlier `validity set to sound (was flat)`. Suggested: a note `the run failed;
   validity put back to <prev>`, and a warning when the restore itself fails.
3. REPLAY, reviewer's should-fix not applied: a header naming an unknown value (`validity "bogus"` or `"Sound"`) is
   ignored silently (documented). A stderr note would catch typos in hand-edited exports; `script_validity` would need to
   tell "no line" from "unknown value".
4. The replay tests have no warped quad, so no test shows a verdict that differs between criteria.
5. GATE's measurement leaves open (listed in its document): the smallest grazing angle was not recorded, so the window
   between tilt 1e-6 (loses) and 1e-3 (does not) is unresolved; axis-aligned lattice lines, triangles, boundary faces as
   origin and the full BEAVRS deck were not run; the wrong-cell counts are not a clean measure.
6. Still open from earlier waves: an old C client is not refused once `SmrtState` grows (F26 item 5); OpenFOAM
   `split_warped_faces` on sound meshes; the two planarity measures (tracker and validator); higher-order cells in the
   Jacobian test; F24 item 8; two criterion enums with the same spelling (`sm-poly`, `sm-diag`). The even spread stays off.
