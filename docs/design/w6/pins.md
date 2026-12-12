# Pins: inventory, `tools/bless.sh`, census in release, census trim (W6-0a part 2, F1 item 4)

Base: main `e17a03ed` plus the part-1 follow-up `250e2bfb`. Platform of every measurement: macOS arm64
(Apple Silicon), rustc 1.99.1. Nothing here moves a value: no pinned hash, golden, `expected.txt` row or
`docs/design/w5/census-base.txt` byte changed, and no file under `crates/*/src` or any test changed.

## 1. Inventory of pins

"Per platform" says whether the value differs between macOS arm64 and Linux (x86_64 on the GitHub gate,
arm64 in the container). Ruling C12: identity hashes are one value on every platform; raw-bit hashes may be
per platform. "Bless" is the `tools/bless.sh` kind that recomputes and rewrites the pin, or why none does.

| # | Kind | Lives in | Recomputed by | Checked by | Per platform | Bless |
|---|------|----------|---------------|------------|--------------|-------|
| 1 | Identity hashes of the milestone scripts, 120 rows (`script\|key\|value`) | `tools/platform/expected.txt` | `PLATFORM_PINS_EMIT=<file> cargo test -p sm-cli --test it platform_pins::identity_hashes_match_expected_on_every_platform` (writes the file the test would require); `tools/platform/hashes.sh OUT` prints a superset (node.* rows, the information-only curved probe) | sm-cli `platform_pins::identity_hashes_match_expected_on_every_platform` (default threads and `RAYON_NUM_THREADS=1`; runs on the Linux gate too); `tools/platform/ci_print.sh` prints the rows for information | no: one value on every platform (C12). The parser accepts `[os-arch] ...` override lines (none exist) | `expected` |
| 2 | The same rows on Linux | container: `tools/platform/run_container.sh -- tools/platform/hashes.sh /out/hashes.txt` | same script in the pinned image (arm64 here; x86_64 only on GitHub) | `bless.sh expected` compares the container rows with `expected.txt` (`bless.py linuxcmp`); the GitHub gate asserts x86_64 through kind 1 | equal by C12; a difference is a stop, never a re-bless | compared, never rewritten |
| 3 | Platform tooling | `tools/platform/collect.py` (one script through the CLI -> `script\|key\|value`), `compare.py` (first diverging key and node of two outputs, the bisect tool), `hashes.sh`, `run_container.sh`, `Dockerfile` | n/a (producers and diff tools, no stored value) | n/a | n/a | n/a |
| 4 | Docker base image digests | `tools/platform/pins.env` (`RUST_DIGEST`, `UBUNTU_DIGEST`), same Ubuntu value in `crates/sm-rt-bench/docker/pins.env` | `docker buildx imagetools inspect <image>:<tag>` (index digest) on the day of the bump | `run_container.sh` refuses an unset or non-sha256 value and a `FROM` without `@sha256` | n/a | listed only (a dated, ruled choice) |
| 5 | Hash literals of the milestone tests that mirror kind 1 | sm-cli `milestone_w4_pin.rs` (8), `milestone_w4_poly.rs` (5), `milestone_w5_transport.rs` (5), `milestone_w3c_pin.rs` (`PIN_HASHES`, 3), `milestone_w3b.rs` (`SUBMAP_GRADED_STATE_HASH`) | the same values as kind 1 | the tests themselves | no (C12) | follow `expected` automatically (`bless.py follow`: exact whole-token replacement of an old value by its new one under `crates/*/tests`) |
| 6 | Hash literals of the milestone tests that no kept census or expected row carries | `milestone_w3c_pin.rs` `ENCLOSED_HASHES`, `LEFTOUT_H_MESH`, `WARPED_H_MESH` (their census rows were dropped by the trim because this test asserts them, section 4); `milestone_w4_poly.rs` `GEOMETRY_SHA`/`MATERIALS_SHA`/`FILE_PINS`; `milestone_w5_transport.rs` `GEOMETRY_SHA`/`MATERIALS_SHA`/`FILE_PINS`; `regions_split.rs` (macOS arm64 only) | run the test: the assert message prints expected and actual | the tests | `regions_split` yes (macOS arm64 only); the rest no | listed only: W6-0b request R1 |
| 7 | Raw-bit hashes of the regions milestone | `milestone_w4_regions.rs` `PINS` (per os-arch) | run the test; it prints the digests of the platform it runs on | the test | yes (OR-k) | listed only: R1 |
| 8 | `flat_golden` tuples | `crates/sm-rt/tests/it/flat_golden.rs`: structure hash (every platform) and bundle hash (macOS arm64 and Linux x86_64 arms) | `cargo test -p sm-rt --all-features --test it flat_golden:: -- --nocapture` prints every tuple even on failure | the test (`tools/ci.sh` reruns it with `--nocapture`) | bundle yes, structure no | `flat` (this platform's literals; a new platform is a new row, by hand) |
| 9 | Recorded hashes of the generated bench files | `crates/sm-rt-bench/expected_sha256.txt` (`<sha>  <scale>/<case>/<file>[@os-arch]`, 69 lines) | `smrt-bench gen --scale tiny\|reduced\|full --print` | sm-rt-bench `recorded_hashes_match_twice_and_across_thread_counts` (tiny, reduced), `a17_reduced_bytes_equal_the_recorded_hashes`; `smrt-bench gen --check` | the sm_tess-derived files yes (`@macos-aarch64` lines), the rest no | `rtbench` (this platform's lines; lines of other platforms stay; a measured line the file lacks is reported, not added) |
| 10 | Other bench-file and model hashes in Rust | `crates/sm-rt-bench/tests/it/cases.rs` (W3a legacy C1-C3, equal to `crates/sm-rt-capi/bench/expected_sha256.txt`), `crates/sm-rt-bench/src/cases.rs` (`A17_*_SHA256`, bytes of the OpenMC deck), `tests/expected_sha256.9ac71ca.txt` (history of kind 9) | `crates/sm-rt-capi/bench/gen_case.py` for the capi file; the others are hashes of committed bytes | the tests; `run_bench.sh --check-gen` for the capi file | no | listed only; these never move |
| 11 | Hash of committed STEP text and hash test vectors | `crates/sm-testkit/src/step.rs` (7), `w3a.rs`, `tests/it/w3_geom.rs`; `sm-cadio/tests/it/inputs.rs` and `sm-op-api/src/hash.rs` (sha256 of "" and "abc"); `sm-op-api/tests/it/api.rs` `GOLDEN_NODE` (node-hash wire format, a breaking change when it moves); `sm-lang/tests/it/fix0.rs`, `fix1.rs` (placeholder values) | `sha256sum` of the file or the format's definition | the tests | no | listed only; none moves without a format change |
| 12 | `sm-csgio` content hashes | `crates/sm-csgio/tests/it/content_hash_golden.rs` (28 u128 pins, macOS arm64 only) | the assert message of `content_hashes_of_the_existing_fixtures_are_pinned`; the census probe printed them | the test (other platforms run structural checks) | yes (macOS arm64 pinned, last-bit libm risk elsewhere) | listed only: R1 |
| 13 | Golden files, text and JSON | `sm-csgio/tests/golden` (1), `sm-diag/tests/golden` (10), `sm-lang/tests/golden` (154), `sm-mcp/tests/golden` (4: `tools.standard.txt`, `session.in.jsonl`, `session.out.jsonl`, `session.out.respell.jsonl`), `sm-mesh-api/tests/golden` (1), `sm-protocol/golden` (5), `sm-testkit/tests/golden` (1) | the tests rewrite them under `SMCSG_BLESS`, `SM_DIAG_BLESS`, `UPDATE_GOLDEN` (sm-lang x3, sm-mesh-api, sm-testkit), `SM_MCP_BLESS` (twice: default and `--features respell`), `SM_PROTOCOL_BLESS` | the tests (byte or tolerance equality with the file); the census records the sha256 of each file as a guard against a silent re-bless | no | `golden` |
| 14 | Conformance fixtures and references | `tools/conformance/fixtures/*.smesh`, `fixtures/ref/*` (DAGMC h5m, its h5dump, README, licence) | committed bytes; `ref/*` come from the DAGMC project | `tools/conformance.sh`, sm-meshio tests; the census row is `sha256` | no | none needed (census rows follow `census`) |
| 15 | Viewer bundle digest | `crates/sm-view/web/dist.sha256` (sha256sum format, 3 files) | `shasum -a 256 index.html viewer.js viewer.js.map` in `web/dist` after `npm run build` | sm-view `assets` test (dist hash), a second test that rebuilds with esbuild when node exists | no | `viewdist` (rehash only: the bundle comes from `npm run build`, which bless does not run) |
| 16 | Reference corpus manifest | `tools/refcorpus/manifest.toml` (`sha256` per file, via bless in `build.py`) | `python3 tools/refcorpus/build.py bless` (needs the corpus and network) | `build.py build` refuses a missing or wrong sha256; `SM_REFCORPUS_DIR` tests | no | listed only (network and corpus) |
| 17 | Intake manifest | `tools/intake/manifest.json` (counts, targets and verdicts; no hashes) | `tools/intake/run.sh` prints rows; edited by hand on a ruling | `crates/sm-cli/tests/milestone_w5_intake.rs` | no | not a hash pin |
| 18 | Census base | `docs/design/w6/census-base.txt` (the old `docs/design/w4` and `w5` bases stay as history) | `tools/census/census.sh` | `census.sh --compare docs/design/w6/census-base.txt` (information; run by hand and by the combine) | rows carry an os-arch field (`any` or `macos-aarch64`) | `census` |
| 19 | Reports and design notes that quote hashes | `docs/design/*/*.md`, `crates/*/*.md` | prose | none | n/a | never edited by bless |
| 20 | Proptest regression seeds | `crates/*/tests/**/*.proptest-regressions` | recorded by proptest on a failure | proptest | no | not a pin (a failing seed) |
| 21 | Hash literals in other tests and testkit source, hex u64 | `sm-exodus/tests/it/exodus_write.rs` `REGRESSION_HASH_20_CUBED` (`0x56a9_e4cc_4928_6397`, Exodus bytes of the 20^3 block); `sm-mesh-api/tests/it/w0f.rs` and `sm-mesh/tests/it/contract_w0f.rs` `GOLDEN_PLAIN`/`GOLDEN_TAGGED` (v2 geometry-hash encoding freeze); `sm-modify/tests/it/local_bytes.rs` digest `0xe6fb_1f40_d562_a7e3`; `sm-testkit/src/topo_conformance/freeze.rs` `GOLDEN_POLY`/`GOLDEN_NURBS` (pcurve canonical hash); `sm-model/tests/it/vtopo.rs` `an_overlay_state_hash_is_pinned` (`Hash256(83cf0a9aba4e)`, the Debug form of an overlay state hash; added at the W6-0a part 2 combine) | run the test: each assert message prints the got value (`{h:#018x}`, `got ({:#018x}, {:#018x})`, `digest {d:#018x}`; vtopo: `assert_eq` left) | the tests | no (the Exodus and encoding freezes are one value everywhere; a move is a format change) | listed only: R1 |
| 22 | Hash literals written as decimal integers (a hex grep does not find them) | `sm-poly/tests/it/mixed.rs` `PIN_BLOCK`/`PIN_TWO`/`PIN_L` (u64 pairs, all-tet output unchanged since 212689e); `sm-poly/tests/it/htet_closure.rs` `PIN_N2`/`PIN_N3` (u64 pairs); `sm-rt/tests/it/keys.rs` `PINNED` (4 u128 pairs); `sm-rt/tests/it/w4_0_3.rs` (2 u128: smrt bytes and structure hash); `sm-rt-api/src/world.rs` (2 u128 in a `#[cfg(test)]` module: Rect and Hex world hash); `sm-core/src/geom.rs` `ROT_BITS_A`/`ROT_BITS_B` (f64 bit patterns as u64, `#[cfg(test)]` `rotation_in_range_bits_unchanged`; added at the combine) | run the test: `keys.rs` prints `{got:?}`, `htet_closure.rs`, `w4_0_3.rs`, `world.rs` and `geom.rs` print the got value as the left side of `assert_eq`; `mixed.rs` prints only the case name, so the new pair must be printed by a temporary local edit (a request below) | the tests | no | listed only: R1 |
| 23 | Viewer fixture `hexbox.json` (12 sha256 state/node hashes; moves whenever identity hashes move) | `crates/sm-view/web/test/fixtures/hexbox.json` | `SM_BLESS=1 cargo test --locked -p sm-view --test it fixtures::` (`fixtures.rs:148`) | sm-view `fixtures::hexbox_fixture_is_current` | no | `golden` (write mode runs the switch; check mode runs `-p sm-view`). Not a census row: the census golden-reviewed glob does not list it (adding it would move the census base, out of scope) |
| 24 | OpenMC oracle expected files | `crates/sm-csgio/tests/fixtures/openmc/*/oracle.json` (29), `.../openmc_hex/*/oracle.json` (5), `crates/sm-rt/tests/fixtures/openmc_hex/*/oracle.json` (2) | `gen.py` / `gen_hex.py` with `/Users/rodrigo/opt/miniforge/envs/openmc/bin/python` (ruling C7) | sm-csgio `openmc_oracle`, `openmc_hex`; sm-csgbrep `oracle`, `oracle_mesh`; sm-rt `openmc_hex` (the census has `csgio oracle sha256` rows as a guard) | no | never blessed: they come from an external oracle and are regenerated only on a ruling; `--list` names them under LISTED ONLY |

Kinds 5 and 6 differ by one fact: a literal that equals a row bless recomputes is replaced mechanically
when that row moves. A literal that is a pure test constant (6, 7, 10, 11, 12, 21, 22) has no recomputing path in
the test, so `--list` names it and the test prints the new value in its assert message.

## 2. `tools/bless.sh`

```
tools/bless.sh --list                       the kinds, and the literals that are listed only
tools/bless.sh [--no-linux] KIND...         recompute and rewrite in place
tools/bless.sh --check [--no-linux] KIND... recompute and diff, write nothing, exit 1 on a difference
KIND = expected | census | golden | rtbench | flat | viewdist | all
```

- `expected`: `PLATFORM_PINS_EMIT` through the test (exactly the file the test requires), then the Linux
  container run (`run_container.sh`, rows compared with `bless.py linuxcmp`; a Linux difference is reported and
  makes the exit status non-zero in both modes, never a rewrite, C12). Without `--no-linux` and without a
  reachable Docker daemon the Linux rows print `NOT CHECKED: ...`; they are never reported as passing. The
  container is arm64; x86_64 is measured only by the GitHub gate and the script says so.
- `census`: `tools/census/census.sh`, merged into `docs/design/w6/census-base.txt` by `bless.py census-merge`
  (the header of the committed file is kept byte for byte, so a clean tree stays byte-identical and a restore
  gives back the committed bytes; the changed keys go to stderr and the diff is the record. Add a `# note:`
  line by hand with the ruling that moved a row, as the w5 base did).
- After `expected` or `census` moved a value, `bless.py follow` replaces that old value by its new one (hex
  of 16, 32 or 64 characters, whole token, with or without `0x`) in `crates/*/tests/**/*.rs`, and prints each
  file. It refuses a value that moved to two different values or is still the value of another row. This is
  the only place bless edits test source, and only the literal of a value that moved.
- `golden`: the test switches of kind 13 (`--check` runs the same tests unblessed). `rtbench`, `flat`,
  `viewdist`: kinds 9, 8, 15.
- Scratch: `$TMPDIR/bless.XXXXXX` or `BLESS_TMP`. `BLESS_PROFILE=release|debug` selects the smrt-bench binaries.

Acceptance, measured at the trimmed commit on macOS arm64 (release census, warm builds):

- Clean tree: `tools/bless.sh --no-linux all` twice leaves the working tree clean (every kind prints
  `unchanged`; 129 s), and `tools/bless.sh --check --no-linux all` exits 0 (194 s, it also runs the golden tests).
- Corrupted tree: `expected.txt` row `w3a_tet|state` (last digit) and census row
  `dagmc|hex_two_volumes.default.bytes|macos-aarch64` (8290 to 8291). `--check --no-linux all` prints
  `DIFFERS` for both files and exits 1; `tools/bless.sh --no-linux all` restores both files byte for byte
  (the tree shows no change to either) and exits 0.
- Also corrupted and restored by their own kind: one literal of `flat_golden.rs`, one line of
  `expected_sha256.txt`, one line of `dist.sha256`, one file of each golden switch (sm-csgio, sm-diag, sm-lang
  parse, run and w2, sm-mesh-api, sm-mcp default and respell, sm-protocol, sm-testkit), and a moved hash
  followed into a test literal (`milestone_w3b.rs`, printed as `follow: ...: 1 literal(s) rewritten`).
- Linux: Docker is available here and the image `smart-mesh-platform:rust-arm64` exists.
  `tools/bless.sh --check expected` (without `--no-linux`) ran `run_container.sh` (Linux arm64, glibc 2.36):
  `linux rows: 120 of 120 equal expected.txt`. It still prints `NOT CHECKED: expected: Linux x86_64 (only the
  GitHub gate measures it; the container ran arm64)`. With `DOCKER_HOST` pointing at a dead socket it prints
  `NOT CHECKED: expected: Linux rows (docker is not available)` and does not claim a pass.

## 3. Census in release

Before the switch the census was run twice at the same commit (`--no-linux`, `CARGO_PROFILE_DEV_DEBUG=line-tables-only`):
once with debug binaries (the old script), once with release binaries (`CENSUS_PROFILE=release`, the
new default). The profile only decides how `smesh`, `smrt-bench` and the probe are built; `cargo test` runs
(the W3a script emit) keep the test profile, which is already `opt-level = 3` (`Cargo.toml`).

Result: **every key agrees.** `census.py compare` of the two outputs: 0 differing of 561 keys (the non-Linux
rows of the w5 base); the data rows of the two files are byte-identical (`cmp`), and both equal
`docs/design/w5/census-base.txt` on every key (0 differing of 561). So there is no finding: no output of the
census depends on the optimisation level, and nothing stays on the debug path. `CENSUS_PROFILE=debug` is kept
as an escape hatch.

Wall times (macOS arm64, one run each, nothing else of mine building; `--no-linux`; the test-profile build
of sm-cli for the W3a script emit and the flat_golden test was warm in all four):

| run | profile | wall |
|-----|---------|------|
| debug, release artefacts absent (first run) | debug | 789 s |
| debug, warm | debug | 459 s |
| release, release artefacts absent (first run) | release | 504 s |
| release, warm | release | 461 s |

Release saves the cold build (789 s to 504 s) but not the warm run (459 s to 461 s): at this commit the census
is not bound by the speed of the binaries. The warm time goes to cargo test and link steps, the platform hash
collection (14 scripts, each many `smesh hash --at <node>` process starts), the flat_golden test run and
smrt-bench at three scales. The trim in section 4 removes those, which is where the warm time drops
(461 s to 54 s, release, warm).

## 4. Census trim

Rule: a row goes when a test of the gate already asserts its value (the gate fails when it moves) or when it
repeats another row. When unsure the row stays. `docs/design/w5/census-base.txt` is untouched history; the new
base is `docs/design/w6/census-base.txt` and `census.sh --compare` documents it as its target.

| | before | after |
|--|--|--|
| data rows (non-comment lines) | 572 (561 macOS or `any`, 11 Linux) | 300 |
| census wall time, warm, release | 461 s | 54 s |
| census wall time, warm, debug (old script) | 459 s | n/a |

Proof that the base is the old base restricted to the kept keys (run from the repo root; empty output of
`cmp` means byte-equal; both files without their `#` lines):

```
python3 - <<'PY' > "${TMPDIR:-/tmp}/old-restricted.txt"
import sys
new = {"|".join(l.split("|", 3)[:3]) for l in open("docs/design/w6/census-base.txt") if not l.startswith("#")}
sys.stdout.writelines(l for l in open("docs/design/w5/census-base.txt")
                      if not l.startswith("#") and "|".join(l.split("|", 3)[:3]) in new)
PY
grep -v '^#' docs/design/w6/census-base.txt | cmp - "${TMPDIR:-/tmp}/old-restricted.txt" && echo byte-equal
```

and `tools/census/census.sh --compare docs/design/w6/census-base.txt` reports 0 differing of 300 keys (a fresh
release census of the trimmed script, same commit). The 300 kept keys are the w5 base's values, none moved.

Dropped rows (272), by group, with the reason. "Gate" means `tools/ci.sh` (the GitHub gate and the local
gate on this Mac). Pins marked macOS-only are asserted by the local gate; the GitHub gate runs the structural
checks of the same tests.

| Group and keys | Rows | Reason | Test (crate::test) |
|----------------|------|--------|--------------------|
| `platform\|<script>.<key>` (all 120) | 120 | asserted | sm-cli `platform_pins::identity_hashes_match_expected_on_every_platform` (recomputes every row through the CLI, default threads and one thread, on macOS and on the Linux gate) |
| `platform\|expected.txt.sha256` | 1 | repeats the 120 rows (the hash of the file that holds them; an edit of the file shows in the diff) | same |
| `submap_graded\|print.cells`, `print.geometry_hash`, `print.topology_hash`, `state` | 4 | repeats the `w3b_submap_graded` rows of `expected.txt` (same values), and the state hash is also `SUBMAP_GRADED_STATE_HASH` | `platform_pins::...` above; sm-cli `milestone_w3b::submap_graded_input_is_pinned` |
| `w3c_pin\|pin.hexes` | 1 | repeats `expected.txt` `w3c_pin\|print.cells` (648) | `platform_pins::...`; `milestone_w3c_pin` (`hex cells` equals 648) |
| `w3c_pin\|enclosed.print.cells` | 1 | asserted: 733 | sm-cli `milestone_w3c_pin` (`rows.eq(8, "enclosed cells", ..., "733")`) |
| `w3c_pin\|enclosed.mesh.auto_tet_warnings` | 1 | asserted: 2 | `milestone_w3c_pin` (`rows.eq(8, "mesh.auto_tet warnings ...", ..., &2)`) |
| `w3c_pin\|enclosed.print.h_model`, `h_auto`, `h_mesh` | 3 | asserted: `ENCLOSED_HASHES` | `milestone_w3c_pin` (`enclosed {k} pinned`) |
| `w3c_pin\|leftout.print.h_mesh`, `warped.print.h_mesh` | 2 | asserted: `LEFTOUT_H_MESH`, `WARPED_H_MESH` | `milestone_w3c_pin` |
| `p0_rows\|row1.*`, `row2_0..5.*`, `row3.*` (`cells`, `hexes`, `vertices`, `volume`) | 4 + 24 + 4 = 32 | asserted by `assert_grid` (cells, hex count, vertices, volume to 1e-9 relative; the census printed `%.9g`) | sm-cli `p0_rows::row1_interval_count_gives_27_hexes_on_the_lattice`, `row1_and_2_over_mcp`, `row2_auto_size_counts`, `row3_default_size_gives_125_hexes` |
| `p0_rows\|row4.*`, `row4_plain.*` `cells`, `hexes`, `vertices`, `volume` | 8 | asserted by `assert_grid` | `p0_rows::row4_explicit_schemes_through_standard` |
| `p0_rows\|row4_plain.topology_hash`, `row4_plain.geometry_hash` | 2 | repeats `row4.*` (the test asserts plain equals explicit) | `p0_rows::row4_explicit_schemes_through_standard` |
| `p0_rows\|row6a.*`, `row6b.*` (`cells`, `hexes`, `vertices`, `volume`), `row6c.cells`, `row6c.hexes` | 10 | asserted by `assert_grid` and the cell and hex counts | `p0_rows::row6_firmness_through_standard` |
| `csgio\|content_hash.<fixture>` (28; `outer_structured` stays) | 28 | asserted: macOS arm64 u128 pins | sm-csgio `content_hash_golden::content_hashes_of_the_existing_fixtures_are_pinned` (macOS only; `the_hex_reader_gives_the_same_hash_as_the_plain_reader_on_every_fixture` on every platform) |
| `rtbench\|tiny/*`, `rtbench\|reduced/*` (22 + 22) | 44 | asserted: the recorded file `crates/sm-rt-bench/expected_sha256.txt` is compared with the generated bytes (platform-keyed lines on macOS arm64) | sm-rt-bench `cases::recorded_hashes_match_twice_and_across_thread_counts`, `a17_reduced_bytes_equal_the_recorded_hashes` |
| `flat_golden\|<case>\|macos-aarch64` and `\|linux-x86_64` (4 + 4) | 8 | asserted: structure hash on every platform, bundle hash in the macOS arm64 and Linux x86_64 arms | sm-rt `flat_golden::flat_inputs_keep_their_w3a_hashes` |
| `platform_linux\|test.*` (5), `platform_linux\|expected.txt` | 6 | only "the gate's test passed" or "missing: ..." (no value); the gate is the assertion | the five tests of `TESTS` in the old `census.py` |
| `rtbench_linux\|expected_sha256.txt` | 1 | the value is "missing: ..." | n/a |

The kept groups are: `conformance` (6, sha256 of committed and emitted scripts), `csgio` (31: oracle and golden
sha256, `content_hash.outer_structured`), `dagmc` (18), `export` (13), `golden-reviewed` (176: the sha256 of every
golden file, the guard against a silent re-bless), `p0_rows` (4: the two row 4 mesh hashes and `row6c.vertices`,
`row6c.volume`, which no test asserts), `poly` (22), `rtbench` (22: the `full` scale, which no test asserts),
`w3c_pin` (8: the three `state` rows, `print.head`, `print.mesh_volume`, the two `print.mesh` rows, the
`auto_tet_entities` list: asserted only as a prefix). Kept despite a likely overlap: the `w3c_pin` `state` rows
(equal to the h_mesh rows today, but nothing asserts that they stay equal) and the `golden-reviewed` rows.

What the trim removes from the census: `hashes.sh` (14 scripts, several hundred `smesh` process starts), the
`flat_golden` test run, `smrt-bench gen` at the tiny and reduced scales, the whole `gh` Linux path (no Linux row
remains; `--no-linux` is accepted and ignored) and the comment-versus-file check of the `expected.txt` row count.

## 5. Requests for W6-0b (tests may change there, not here)

- **R1. Literal pins that cannot be blessed without a test change.** Kinds 6, 7, 12, 21 and 22 (hex and decimal literals; `mixed.rs` should also print the got pair in its assert message): add to each pin test
  the switch the golden tests already have. Proposed change, one helper in `sm-testkit` (frozen contract, so the
  orchestrator adds it): `pins::check(name, got, want)` that, when `SM_BLESS_PINS=<file>` is set, appends a line
  `<test-file>|<name>|<got>` to that file instead of failing, and fails with `expected X got Y` otherwise.
  `bless.sh` would then run the pin tests with that variable and rewrite each literal by name. Until then
  `--list` names the files, and the assert message of each test already prints the new value.
- **R2. `flat_golden` for a new platform.** Adding a platform's bundle row is a new row, not an edit; today
  that is by hand from the `--nocapture` log. Not needed for the current two platforms.
- **R3. Linux x86_64 identity rows.** The container is arm64. `bless.sh expected` therefore cannot show an
  x86_64 difference; only the GitHub gate does (kind 1 on Linux). An x86_64 container (`--platform linux/amd64`
  under emulation) was not run here (slow, and it would not change what the gate measures).
