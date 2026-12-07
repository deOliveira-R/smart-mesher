# W5 plan: better transport meshes and geometry intake (plus backlog hardening)

> **Rulings:** `rulings.md` (E1-E3, 2026-12-07) overrides this plan and the drafts where they differ. The answers to section 10 will be added there. **Blocking questions:** only Q-1 and Q-2 block a start (W5-0.6 and W5-0.4). Every other task proceeds on the recommendation of the question that concerns it and is re-scoped if the user overrules it.

**Base.** `main` at `673fd1b` (W4-INT merged, PR #17). The W5-0 commits (section 3) land on top; every W5a/W5b worker branches from the last W5-0 commit (after the one-time `cargo fmt`), never from `673fd1b`.

**Inputs, all committed next to this file.**
- Drafts: `drafts/transport.md` (`5049700`, review passed), `drafts/intake.md` (`a9ce3b5`, **review not converged**: the last round's critique deltas were applied but the draft was not re-read as a whole; see "Intake draft status" below), `drafts/hardening.md` (`107f3f8`, review passed).
- Scouts: `int/transport-scout.md` (`fb89e73`), `int/intake-scout.md` and `int/intake-scout-scripts/` (`c63b6dd`; the scripts hold scratchpad paths and are kept as a record, not as runnable tools).
- W5-0 measurements: `int/trig.md` (`2cf714c`, the std-trig routing measurement). The seam fix result is branch `w5/W5-0-SEAM-2`, commit `0ae1533` (code, merged by the orchestrator in W5-0.2, not in this PR).

**Goals (user, ruling E1).**
1. **Better transport meshes.** The user's transport code reads `.smsh`. It wants planar convex cells, ideally orthogonal, with material volumes equal to the model's, and upwind sweep data for Sn. W5 delivers a checked convex transport mesh for round multi-material pins (hex/polar, volume exact), circumcentric (convex, orthogonal) cells for single volumes through Delaunay restoration and boundary protection (CONFORM), volume-matched tets, and sweep-order tags.
2. **Geometry intake.** Every public reference model (W4 refcorpus: 14 OpenMC decks, 11 STEP files, the repo fixtures, the 9 OpenMC `model.xml` example exports) is imported to valid B-rep volumes that check against analytic volumes and OpenMC, or refused with a documented code that names a user-side remedy.
3. **Hardening (always).** The W4 backlog (`docs/design/w4/backlog-w5.md`), one-time formatting with a CI check, portable transcendentals, CI that prints platform hashes.

Standing principle (W3c): Cubit is a bar to surpass, not a spec. OpenMC is the CSG format and the oracle (conda env `openmc`, OpenMC 0.16.0). MCNP is not a target.

**Not in W5 (E1):** full-core scale (instancing, lattice-scale size-field speed, parallel `refine_local`, BEAVRS end-to-end meshing) and solver coupling (OpenMC plugin, high order, boundary layers, region split for other exporters). No W5 task depends on them; both drafts checked this ("Prerequisites check" in `drafts/transport.md`, "Not in W5" in `drafts/intake.md`). Section 9 lists what moves to W6.

**Citation convention.** Paths are relative to `docs/design/w5/`. "`drafts/<key>.md` §T acceptance N" is item N of the **Acceptance** list under task heading T in that draft (T is the draft's own id: `W5-TR-CONFORM-B`, `INT-BOUNDS`, `H5-SERVER`, ...). "finding N", "DN" and "Risk N" are that draft's items; "ruling EN" is `rulings.md`; "Q-N" is a question of section 10 of this plan (the drafts number their own questions; the map is in section 10). A change made here is written next to the citation as **plan delta**. `plan.md` wins over the drafts; the rulings win over both. **Line numbers** in the drafts and here are at `673fd1b`. After the W5-0 `cargo fmt` commit they shift, so a worker locates code by symbol name or reads `git show 673fd1b:<path>`; a citation that does not match at `673fd1b` is reported, not guessed around.

**Intake draft status.** `drafts/intake.md` ended its review with "review rounds exhausted". Its last critique deltas (cone outside, `bounds_in` rule, cone apex on a face, TRISO probes, sewing rule) were applied in `a9ce3b5`, but nobody re-read it after that edit. Therefore every INT-* task's **first step** is a citation check: confirm each file:line and fixture it cites at `673fd1b`, and report mismatches before writing code. The plan deltas in section 4 fix the conflicts found while writing this plan.

**Facts relied on** (from the drafts' reviewed text and the W5-0 reports; spot-checked here at `673fd1b`): the census has 533 keys and `tools/platform/expected.txt` has 108 data rows; the strict circumcentric gate refuses on any non-Delaunay interior face or outside circumcentre (`crates/sm-poly/src/dual.rs:156-168`); `sm-rt` takes the fast path for convex planar cells up to `CONVEX_CHECK_MAX = 64` faces (`crates/sm-rt/src/core.rs:28`); VOLFIT refuses any face mesh that is not a sweep of its circle (`crates/sm-mesher/src/volfit.rs:383`); `sm-mesher` already depends on `sm-poly` (`crates/sm-mesher/Cargo.toml:22`); `.smsh` stores the f64 geometry cache `gc_face_area` (area vector), `gc_face_centroid`, `gc_face_apex`, `gc_cell_volume`, `gc_cell_centroid` (`crates/sm-meshio/SMSH_FORMAT.md:276`); B-rep import still refuses sphere, cone, torus and elliptic-cylinder quadrics with a stale "(W4-BOOL-TOOLS)" text (`crates/sm-csgbrep/src/deck.rs:301-303`) although `webcut` accepts those tools (`crates/sm-boolean/src/webcut.rs:160-166`); the OpenMC reader requires a `<geometry>` root (`crates/sm-csgio/src/openmc/mod.rs:171-173`), so every `model.xml` is refused.

**Milestones (section 5).** (1) Transport: the OpenMC `pin` deck as an all-hex/polar mesh, every cell convex, every region volume exact to 1e-12, exported to `.smsh` with `gc_*` and checked against OpenMC; a single cylinder (and the STEP pin) as a circumcentric dual after CONFORM; sweep-order tags checked against brute force. (2) Intake: at least 12 of 14 corpus OpenMC decks import (5 today; 11 if the TRISO clearance probe fails), all 11 STEP files import (with `repair: tolerant`; strict accepts 9), every `model.xml` export imports, every refusal carries a catalogued code, and a minimum set of 10 models meshes at the recorded sizing.

---

## 1. Ownership

One worker per row. Rows that share a crate run in the order of section 4; "files" means file-level ownership inside a crate (W4 precedent). "Plan-added" rows have no draft: their spec is in section 4, they were not reviewed, and they start with a reproduction.

| Task | Crate / dir | Sub-wave | Size | Owns |
|---|---|---|---|---|
| W5-0.1 .. W5-0.7 | orchestrator | 0 | S-M | section 3 |
| W5-TR-PROBE | none (report only) | a1 | S | nothing (no files) |
| W5-TR-MEASURE | `sm-poly` | a1 | S/M | `crates/sm-poly/` |
| W5-TR-CONFORM-A | `sm-scheme-tet` | a1 | M | `crates/sm-scheme-tet/` |
| W5-TR-VOLTET | `sm-mesher` | a1 | M/L | `crates/sm-mesher/` except `tests/seam_volfit.rs` |
| W5-SEAM-VOLFIT (plan-added) | `sm-mesher` (one file) | a1 | S | `crates/sm-mesher/tests/seam_volfit.rs` (new) |
| W5-TR-TESS | `sm-tess` | a1 | S | `crates/sm-tess/` |
| INT-MODELXML | `sm-csgio` | a1 | S | `crates/sm-csgio/` (reader entry, tests, new fixture dirs) |
| INT-TOOLS-WIRE | `sm-csgbrep` | a1 | M | `crates/sm-csgbrep/` |
| INT-CYL-PATCH | `sm-boolean` (files) | a1 | M | `crates/sm-boolean/src/webcut.rs`, `tests/cyl_patch.rs` (new) |
| INT-DEFEATURE | `sm-boolean` (files) | a1 | M/L | `crates/sm-boolean/src/defeature.rs` (new), the op registration line in `src/lib.rs`, `tests/data/step-dirty-{notch,step}.step`, `tests/defeature.rs` (new) |
| INT-STEP-SEW | `sm-cadio` | a1 | M | `crates/sm-cadio/` |
| W5-SIZE-THIN (plan-added) | `sm-sizing` | a1 | M | `crates/sm-sizing/`; registration line in `crates/sm-server/src/standard.rs` (explicit) |
| W5-MESH-PAVE (plan-added) | `sm-scheme-pave` | a1 | S/M | `crates/sm-scheme-pave/` |
| H5-MESHIO | `sm-meshio` | a1 | M | `crates/sm-meshio/` |
| H5-MODIFY | `sm-modify` | a1 | S-M | `crates/sm-modify/` |
| H5-SCHEMES-SWEEP | `sm-scheme-sweep` (+ one ogrid comment) | a1 | S | `crates/sm-scheme-sweep/`, comment at `crates/sm-scheme-ogrid/tests/adapter.rs:421` |
| H5-MODEL | `sm-model` | a1 | S | `crates/sm-model/` |
| H5-SERVER | `sm-server` | a1 | S | `crates/sm-server/` (items 1-3) |
| H5-RT | `sm-rt` | a1 | S-M | `crates/sm-rt/` (tests, `DESIGN.md`) |
| H5-RTBENCH | `sm-rt-bench` | a1 | S | `crates/sm-rt-bench/` |
| H5-ROOT | tools | a1 | S | `.gitignore`, `tools/census/census.sh`, `tools/conformance/requirements.txt` (items 1, 3-6) |
| W5-TR-CONFORM-B | `sm-mesher` | a2 | M | `crates/sm-mesher/` |
| W5-TR-SWEEP | `sm-poly` | a2 | M | `crates/sm-poly/` |
| W5-TR-ORTHO | `sm-scheme-ogrid` | a2 | M | `crates/sm-scheme-ogrid/` |
| INT-BOUNDS | `sm-csgbrep` | a2 | M | `crates/sm-csgbrep/` |
| INT-KERNEL-REPRO | `sm-boolean` | a2 | S/M | `crates/sm-boolean/` (tests, the faulty file) |
| H5-SCHEMES-TET | `sm-scheme-tet` | a2 | S | `crates/sm-scheme-tet/` (`DESIGN.md`, `scheme.rs` guards) |
| H5-LANG | `sm-lang` (+ named lines) | a2 | M | as `drafts/hardening.md` §H5-LANG |
| W5-TR-HTET, then W5-TR-HTET-TEST | `sm-poly`, then `sm-modify` (one test) | a3 | M + S | `crates/sm-poly/`; `crates/sm-modify/tests/op_htet.rs` |
| W5-MESH-STAR (plan-added) | `sm-poly` | a3 | S/M | `crates/sm-poly/` (after HTET) |
| W5-TR-SHAPES (conditional, Q-9) | `sm-poly`, `sm-meshio` | a3 | S/M | `crates/sm-poly/`, cell-shape paths of `crates/sm-meshio/` |
| W5-TR-CONFORM-C (contingency) | `sm-scheme-tet` | a3 | M | `crates/sm-scheme-tet/` |
| INT-CUT-ORDER (conditional), then INT-HEX-PERF | `sm-csgbrep` | a3 | S/M + S/M | `crates/sm-csgbrep/` |
| INT-ARRANGE-LOOPS (Q-17) | `sm-boolean` | a3 | M/L | `crates/sm-boolean/` (`src/arrange.rs`, `src/imprint.rs`, tests) |
| H5-MESHER | `sm-mesher` | a3 | S-M | `crates/sm-mesher/` |
| H5-CLI | `sm-cli` | a3 | M | `crates/sm-cli/` (src and existing tests) |
| INT-HEX-SLAB, then INT-CODES | `sm-csgbrep` | b | S + S/M | `crates/sm-csgbrep/` |
| W5-MESH-TET (plan-added) | `sm-scheme-tet` | b | M | `crates/sm-scheme-tet/` |
| H5-SERVER-4 | `sm-server` (one line + test) | b | S | `crates/sm-server/src/standard.rs:187` and one test |
| W5-TR-INT | tests + tools (new files) | INT | M | `crates/sm-cli/tests/milestone_w5_transport.rs`, `tools/w5_transport.smesh`, one assert in `crates/sm-cli/tests/milestone_w4_poly.rs` (explicit) |
| INT-MILESTONE | tests + tools (new files) | INT | M | `crates/sm-cli/tests/milestone_w5_intake.rs`, `tools/intake/`, `docs/design/w5/intake-report.md` (explicit) |
| W5-INT | integration agent | INT | M | section 5 |

Rules for every task (CLAUDE.md applies): own only the listed paths; frozen contracts (`*-api`, `sm-testkit`, `sm-protocol`, the sm-csgio core per `crates/sm-csgio/DESIGN.md:3-4`) change only through a W5-0 ACR, else `status: blocked_on_api` with an `api_change_request`; workers do not edit `tools/` (named exceptions only), docs outside their crate, or the INT test files; determinism test (two runs, `RAYON_NUM_THREADS=1` vs default); property tests with `sm_testkit::strategies::config(n)`; rustdoc on every public item; no wall-clock gates; no `unwrap` on input paths; no `HashMap` order in output; `cargo fmt --check` clean (CI enforces it after W5-0.6); `rm -rf target` in the worktree before returning (disk budget). Hash rule: section 7.

**One serial chain per shared crate** (all three drafts merged):

| crate | a1 | a2 | a3 | b |
|---|---|---|---|---|
| `sm-poly` | TR-MEASURE | TR-SWEEP | TR-HTET → MESH-STAR → TR-SHAPES (cond.) | |
| `sm-mesher` | TR-VOLTET ∥ SEAM-VOLFIT (own file) | TR-CONFORM-B | H5-MESHER | |
| `sm-scheme-tet` | TR-CONFORM-A | H5-SCHEMES-TET | TR-CONFORM-C (cond.) | MESH-TET |
| `sm-boolean` | INT-CYL-PATCH ∥ INT-DEFEATURE (disjoint files) | INT-KERNEL-REPRO | INT-ARRANGE-LOOPS | |
| `sm-csgbrep` | INT-TOOLS-WIRE | INT-BOUNDS | INT-CUT-ORDER (cond.) → INT-HEX-PERF | INT-HEX-SLAB → INT-CODES |
| `sm-server` | H5-SERVER | H5-LANG (its `host.rs` line) | | H5-SERVER-4 |
| `sm-modify` | H5-MODIFY | | TR-HTET-TEST | |
| `sm-cli` | | | H5-CLI | INT (TR-INT, INT-MILESTONE) |

---

## 2. Standing rulings that still bind

| Id | Ruling | Consequence in W5 |
|---|---|---|
| W3b Q2 | Cross sections never enter smart-mesh; regions are material names. | Intake carries material names only. |
| W3b Q4 | CSG cells must be disjoint. | Overlap default stays `error`. |
| W3b Q5 | `mesh.auto` records explicit assignments; replay never re-runs a strategy. | New options (CONFORM, `bounds_z`, `sew_tol`, sizing) are recorded params. |
| W3b R9, R10, W4 D9 | `.smrt`/`.smsh` regions by block, optional split. | Region split for other exporters stays W6 (E1). |
| W3c principle | Cubit is a bar to surpass. | All design choices. |
| W3c C3 | A moved existing hash stops the task and goes to the user. | Section 7; the only possible W5 move is Q-2. |
| W3c C6, C7 | OpenMC only; OpenMC is the oracle. | Membership checks in INT-*, TR-INT leg A. |
| W3c C11, C12 | Per-os-arch bundle hashes; identity hashes pinned in `expected.txt`, enforced on Linux CI. | New milestone pins by INT; Q-2 may shrink the per-os raw digests. |
| W4 D1 | Planar convex cells are the target; orthogonality is a goal, not a hard requirement. | `drafts/transport.md` D1; Q-4 asks whether this still holds. |
| W4 D2 | `.smsh` first, `gc_*` filled. | TR-INT leg A reads the decoded file. |
| W4 D4 | (b) VOLFIT done; (c) volume-matched tessellation is a W5 task. | TR-VOLTET + TR-TESS (Q-7). |
| W4 D7, D8 | STL and IGES deferred with triggers; public reference models only. | Q-12; never use user models. |
| W4 OR-e, OR-g | Catalog goldens gaining a new entry, and changed descriptions, are re-blessed once by the combine. | Every new op or option (section 7). |
| W4 OR-h | (1) concentric-clearance code is W5; (2) slab on a 2-D hex lattice refused. | INT-CODES probe; INT-ARRANGE-LOOPS + INT-HEX-SLAB. |
| W4 OR-j, OR-k | `w4_poly` checks; portable libm in `sm-geom-api`, raw-bit digests may stay per platform. | OR-j kept (E2); OR-k extended by W5-0.4 (Q-2). |
| E2 | Circumcentric opt-in; CONFORM before VORO-CLIP; `CONVEX_CHECK_MAX` = 64; Abaqus pyramids default `error`; OR-j kept. | No VORO-CLIP in W5; the backlog's Abaqus pyramids decision is closed. |
| E3 | Seam fix; re-bless only rows it moves. | W5-0.2 (measured: none moved) + W5-SEAM-VOLFIT (the mesh-level proof). |

---

## 3. W5-0 (orchestrator)

### 3.1 Order

W5-0 is serial because two of its commits touch every crate. Each step merges onto the previous one, and the census is compared after each (`--compare docs/design/w4/census-base.txt`, then the W5 base once it exists).

| Step | What | Hash impact | Gated by |
|---|---|---|---|
| W5-0.1 | `rulings.md` (this PR) and the answers to section 10 | none | user answers |
| W5-0.2 | Merge the seam fix `0ae1533` (E3) and its clean-ups | none (measured) | none |
| W5-0.3 | CI prints the platform hashes (H5-ROOT item 2, moved here) | none | Q-3 (print only or gate) |
| W5-0.4 | Portable transcendentals: new crate `sm-fmath`, routing of 168 call sites, `clippy.toml` (ACR-FMATH) | 0 census rows (measured); raw `w4_regions` digests move; other raw pins checked in this step | **Q-2** |
| W5-0.5 | ACR-W5-TEXT (three small contract edits) | none | none |
| W5-0.6 | One-time `cargo fmt --all`, `rustfmt.toml`, `cargo fmt --check` in CI, `.git-blame-ignore-revs` | none | **Q-1** (style) |
| W5-0.7 | W5 census base `docs/design/w5/census-base.txt` | none | after 0.6 |

Why this order: 0.3 before 0.4 so the trig PR's CI log shows the Linux x86_64 values by value (nobody here has an x86 host); 0.4 and 0.5 before 0.6 because fmt rewrites about 20k hunks and must be the last code change before workers branch; 0.7 last so the base is measured on the tree workers start from. If Q-2 is answered "no", 0.4 is skipped and the per-os pins stay.

### 3.2 W5-0.2 SEAM (E3)

- **What was built** (`0ae1533` on `w5/W5-0-SEAM-2`): `SEAM_TURN` is removed entirely. Every cutting cylinder's tool-frame x axis is `frame.x*cos(angle0) + frame.y*sin(angle0)`, so the seam lies on the sector boundary at `angle0`; the sector planes are unchanged. Plan delta: this replaces both `drafts/intake.md` §INT-SEAM (which kept `SEAM_TURN` for rings-only cuts; that variant was not built) and `drafts/hardening.md` §H5-SEAM; both draft tasks are closed by this step.
- **Measured result:** `census.sh --no-linux --compare docs/design/w4/census-base.txt` gives 0 differing of 533 keys (worker and reviewer, separately). The pinned subdivided pins (`tools/w4_regions.smesh`, `crates/sm-server/tests/regions_split.rs`) pass `angle0_deg = 57.29577951308232`, and `57.29577951308232_f64.to_radians() == 1.0` exactly, so their tool frame is bit-identical. **Rows re-blessed under E3: none.** Rings-only cuts at the default `angle0` now put the seam at 0 instead of 1 rad; no pinned row uses that case.
- **What the merge proves and what it does not.** The new test `default_angle0_puts_every_circle_vertex_on_a_sector_boundary` fails on the old seam (checked by the worker and the reviewer). The test `default_angle0_gives_exact_sector_volumes` also passes on the old seam, so it does not show the fix. The E3 claim ("exact sector volumes at `angle0 = 0`") is a mesh-level claim; W5-SEAM-VOLFIT (a1) proves it.
- **Clean-ups in the same step** (orchestrator, docs and comments only): the doc comment of `default_angle0_gives_exact_sector_volumes` says it is a B-rep sanity check, not the proof; `crates/sm-server/tests/regions_split.rs:5-7` (still names `SEAM_TURN`) and `crates/sm-mesher/tests/volfit.rs:59` (the seam no longer splits a quadrant at the default) are corrected; `crates/sm-boolean/DESIGN.md` states the limit that only the cutting cylinders follow `angle0` (the body's own circle seam stays at azimuth 0 unless the body is rotated by `angle0`, as `w4_regions` does); `docs/design/w4/backlog-w5.md:9` is marked done with the SHA. `tools/w4_regions.smesh:11-13` (comment about the old seam): the census does not hash `.smesh` bytes (`tools/census/census.py` hashes only `tools/conformance/fixtures/*.smesh` and emitted files), so the comment is fixed, then the census is re-run; if any row moves, the edit is reverted and listed in the backlog instead.
- **Not hardened:** the `fix_face` seam-unroll near-tie (judged unnecessary once the centre is clean, C12); recorded in the backlog.

### 3.3 W5-0.3 CI-PRINT (from `drafts/hardening.md` §H5-ROOT item 2)

`drafts/hardening.md` §H5-ROOT item 2 and its acceptance, done by the orchestrator (CI files are root files). Plan delta: it is a W5-0 step, not an a1 task, so that W5-0.4's PR shows the Linux x86_64 values. Print only (not a gate) unless Q-3 says otherwise.

### 3.4 W5-0.4 TRIG (ACR-FMATH; Q-2)

- **Source:** `int/trig.md`. Code: scratch commit `0f6bec5` on `w5/W5-0-TRIG-1`, re-done on top of W5-0.3 as one commit.
- **Scope:** new leaf crate `crates/sm-fmath` (`libm = "=0.2.16"`, the OR-k pin) with the `f64` trait `FMath` (`fm_sin`, `fm_cos`, ... ; the `fm_` prefix is needed because an inherent `f64::sin` wins method resolution); 168 hash-reachable call sites in 23 crates routed (`int/trig.md`, table); `sm-geom-api::fmath` becomes a `pub(crate)` re-export (same bits). Ray tracer runtime, bench and view code (`sm-rt`, `sm-rt-api` `tracker.rs`, `sm-rt-bench`, `sm-tess`, `sm-testkit`) is not routed and gets a crate-level `allow` with a comment (in `sm-rt-api` and `sm-testkit` that is a frozen-crate edit, part of this ACR).
- **Clippy mechanism** (from `drafts/hardening.md` §H5-CLIPPY, kept): the root `[workspace.lints.clippy] all = warn` (`Cargo.toml:23`) already enables `disallowed_methods`, and `tools/ci.sh:25` runs `--all-targets -D warnings`, so a bare `clippy.toml` would fail on the 632 hits in test code (`int/trig.md`). So: root `clippy.toml` with `disallowed-methods` (list in `int/trig.md`); `disallowed_methods = "allow"` under `[workspace.lints.clippy]`; and a separate CI line `cargo clippy --workspace --lib --bins --all-features -- -D clippy::disallowed_methods`, which turns the ban on for library and binary code only.
- **ACR:** the routing edits frozen crates (`sm-geom-api`, `sm-topo-api`, `sm-model-api`, `sm-scheme-api`, and the `allow` lines in `sm-rt-api`, `sm-testkit`), so it is an orchestrator ACR, like OR-k.
- **Which rows move.** `int/trig.md` measured the census, `tools/platform/hashes.sh` and `milestone_w4_regions`, not a full workspace test run; the moves below are the only ones **measured**:
  - census: **0 of 533 keys** (`census.sh --no-linux --compare`, twice); `tools/platform/hashes.sh`: all 1040 lines (the 108 pinned ones included) equal on macOS arm64 and Linux arm64. **No W2, W3a, W3b, W3c or W4 identity row moves.**
  - raw export digests of `milestone_w4_regions` (not census rows; the `PINS` table in `crates/sm-cli/tests/milestone_w4_regions.rs`): macOS arm64 `lattice.smsh` `e46968ca...` -> `d12fee2472064df8296c1a19eef397648689363ad09bc0c4639b54c3d41eefef`, `lattice.smrt` `ef6ae53d...` -> `3e32978c0235d46d436e4a58abc581acad06483e0b05d941ee59864df6d4868b` (Linux arm64 gives the same new values). Linux x86_64 (`acaa5d69...`, `b9fc35eb...`) is **not measured**; the CI run of this step's PR measures it.
  - **Not yet measured:** other raw byte pins outside the census, for example the macOS-only `pin.smsh`/`pin.smrt` digests of the W3c pin in `crates/sm-server/tests/regions_split.rs:366-368` (OR-f). This step's acceptance is a full `cargo test --workspace` on macOS plus `tools/ci.sh` and GitHub CI green; every raw digest that moves is listed with old -> new. A moved pin of a W2-W3c object (such as that W3c pin) comes back to the user before it is re-blessed.
  - If the x86_64 values equal the new arm64 ones, `PINS` collapses to one entry for all platforms (the backlog's root item). If they differ, the per-os entries stay with the new values.
  - **If CI shows any `expected.txt` row moving on Linux x86_64** (a W2-W3c row or any other), the step stops and goes to the user; nothing is re-blessed without that answer.
  - The `w4_poly` counts that TR-MEASURE and TR-INT pin (9056 of 113300 non-Delaunay faces, 8833 outside circumcentres) were measured at `673fd1b`, before this step; TR-INT re-measures them on the W5 base and pins the measured values.
- **Plan delta:** this supersedes `drafts/hardening.md` §H5-TRIG-ROUTE (Phase 1, four per-crate workers, "does not gate fmt") and §H5-CLIPPY: routing is one orchestrator commit before fmt, because the measurement found no census row moves and splitting it would only multiply conflicts. The per-crate `#![deny(clippy::disallowed_methods)]` lines of H5-CLIPPY are replaced by the workspace CI line above.
- **Cost:** libm is about 1.1x to 1.7x slower per call than the platform libm (`docs/design/w4/int/c12.md`), not measured on the meshers. W5-INT reports milestone times before and after.

### 3.5 W5-0.5 ACR-W5-TEXT

`drafts/hardening.md` §ACR-W5-TEXT, unchanged (sm-scheme-api `face_normal` text; sm-topo-api doc line; sm-protocol `ExportFormat::ALL` and `from_name`). Hash impact none.

### 3.6 W5-0.6 FMT (Q-1)

`drafts/hardening.md` §H5-FMT with the style of Q-1. One formatting-only commit over the whole tree (including the frozen crates), `rustfmt.toml`, `cargo fmt --all -- --check` as the first command of `tools/ci.sh`, the commit in `.git-blame-ignore-revs`. Acceptance as in the draft, compared against `docs/design/w4/census-base.txt`. Plan delta: `drafts/intake.md` §INT-HARDEN (`cargo fmt -p sm-boolean`) is void; the global fmt covers it.

### 3.7 W5-0.7 CENSUS base

`tools/census/census.sh > docs/design/w5/census-base.txt` at the W5-0.6 commit on macOS arm64, with the Linux rows from that commit's CI run (W4-0.1 method). It must equal `docs/design/w4/census-base.txt` value for value except header lines and any row Q-2 re-blessed (listed in a `# note:` line). **Plan delta:** every draft's `--compare` target ("the W5 census base taken at `673fd1b`", "`docs/design/w4/census-base.txt` (or its W5 successor)") is `docs/design/w5/census-base.txt`.

### 3.8 Contract changes

- In W5-0: ACR-FMATH (0.4), ACR-W5-TEXT (0.5), fmt of frozen crates (0.6).
- No other ACR is expected by any draft: tet-scheme options are scheme JSON params, op params belong to their crates, sweep tags use `MeshBuilder::add_tag`, new import keys belong to sm-csgbrep and sm-cadio. A worker that finds otherwise returns `blocked_on_api`.
- On demand: INT-MODELXML adds a reader entry to the sm-csgio core (frozen after merge, `DESIGN.md:3-4`): the orchestrator reviews it as an ACR at merge (it adds no IR type). INT-HTGR would add an IR type; it is not scheduled (Q-16).

---

## 4. Tasks

Each row cites its draft task; the draft's Scope, Acceptance and Hash impact apply, with the plan deltas written here. Plan-added tasks are specified here.

### 4.1 W5a1 (in parallel, after W5-0.7)

| Task | Source | Depends | Plan deltas |
|---|---|---|---|
| W5-TR-PROBE | `drafts/transport.md` §W5-TR-PROBE | none | Report only; feeds TR-INT leg A and TR-ORTHO. |
| W5-TR-MEASURE | §W5-TR-MEASURE | none | none |
| W5-TR-CONFORM-A | §W5-TR-CONFORM-A | none | Item 4(b) runs in TR-INT. |
| W5-TR-VOLTET | §W5-TR-VOLTET | none | Proceeds on Q-7 (a); re-scoped if overruled. |
| W5-TR-TESS | §W5-TR-TESS | none | Proceeds on Q-7 (a); re-scoped if overruled. |
| W5-SEAM-VOLFIT (plan-added) | `drafts/hardening.md` §H5-SEAM acceptance 1-3 and 5 | W5-0.2 | See below. |
| INT-MODELXML | `drafts/intake.md` §INT-MODELXML | none | First step: citation check (all INT tasks). |
| INT-TOOLS-WIRE | §INT-TOOLS-WIRE | none | Acceptance 3: the `ex-sphere_with_shielded_pocket` row moves to INT-CODES (it needs the INT-MODELXML fixture); the other nine decks stay here. `fixtures_probe.rs` `EXPECTED` is a fixed list of 20 names (it does not enumerate the fixture dir), so INT-MODELXML's new `ex_*` dirs do not break it; rows for `ex_*` decks are added by INT-CODES. Also fix the stale `SEAM_TURN` comment in `partition.rs:247-262` (comment only; the constant stays, intake D2). |
| INT-CYL-PATCH | §INT-CYL-PATCH | none | none |
| INT-DEFEATURE | §INT-DEFEATURE | none | File-level owner (section 1), so it runs beside CYL-PATCH. Proceeds on Q-18 (a); if overruled, the op becomes a `model.heal` stage. |
| INT-STEP-SEW | §INT-STEP-SEW | none | Default per Q-15 (recommended: sewing on in `repair: tolerant`). |
| W5-SIZE-THIN (plan-added) | intake scout rank 1 | none | See below. Opt-in only. |
| W5-MESH-PAVE (plan-added) | intake scout, defect list | none | See below. |
| H5-MESHIO | `drafts/hardening.md` §H5-MESHIO | none | none |
| H5-MODIFY | §H5-MODIFY | none | none |
| H5-SCHEMES-SWEEP | §H5-SCHEMES items (1) and (3) | none | Split from H5-SCHEMES; item (2) (sm-scheme-tet) is H5-SCHEMES-TET in a2, after CONFORM-A. |
| H5-MODEL | §H5-MODEL | none | Error class per Q-22. |
| H5-SERVER | §H5-SERVER items 1-3 | W5-0.5 (item 3) | Item 4 is H5-SERVER-4 (b). |
| H5-RT | §H5-RT | none | none |
| H5-RTBENCH | §H5-RTBENCH | none | none |
| H5-ROOT | §H5-ROOT items 1, 3, 4, 5, 6 | none | Item 2 moved to W5-0.3. |

**W5-SEAM-VOLFIT (plan-added; S; `crates/sm-mesher/tests/seam_volfit.rs`).** The mesh-level proof of E3 that W5-0.2 did not give. Spec and acceptance: `drafts/hardening.md` §H5-SEAM acceptance 1, 2, 3 and 5 (S in {1, 2, 4, 6, 8}, n = 48, `angle0 = 0`, body not rotated; and `angle0` in {0.3, pi/7} with the body rotated), with the reviewer's correction to the recipe: `mesh.size(targets: all volumes, size: 0.3)` before the per-arc `mesh.intervals`, then `mesh.auto(strategy: "hex_only")`, then `mesh.run(targets: all volumes)`. Item 3 (VOLFIT: every region `pi r^2 h / (3S)` to 1e-12 relative) is the E3 claim. Check that the test fails with the old seam (put `SEAM_TURN` back temporarily, as the W5-0.2 reviewer did) and report it. Hash impact none (new test file). If a case fails at the fixed seam, stop and report: that is an E3 defect for sm-boolean.

**W5-SIZE-THIN (plan-added; M; `sm-sizing`).** Scout rank 1: 44 inputs import cleanly and then fail the default-size tet-to-poly chain (25 surface min-angle failures, 9 "loop < 3 nodes", 5 coincident points, 3 apex/pole, 2 zero-length boundary); curvature sizing rescues 9. The worst case is the fuel-clad gap annulus of `openmc-pin` (`Face#18`, 0.018 wide; `fx-pin` passes at size 0.08 and fails at 0.1). Neither draft owns this (intake hands it to the transport theme, which has no task), and it gates intake milestone tier M2 beyond the minimum set. Step 1 (report, no code): for the 44 inputs, record which failure a thickness-aware size (local size no larger than a fraction of the face's narrowest width) would avoid, by running the existing `mesh.size` at the face's measured width; name the threshold. Step 2: an opt-in sizing function (for example `mesh.size {auto: "features"}`: curvature plus thickness) in `sm-sizing`, wired by one registration line. Acceptance: on the inputs step 1 names, the opt-in function passes the surface min-angle gate where the default fails; the `openmc-pin` gap annulus meshes; existing rows unchanged (opt-in); determinism. Making it the default would move every default tet hash of a curved model: that is Q-11, not this task.

**W5-MESH-PAVE (plan-added; S/M; `sm-scheme-pave`).** Intake scout defect: `pave` fails with "no perfect matching: 52 triangles left unmatched" on the clean `step-clean-grid-spacer` at default size. Step 1: reduce to the failing face and commit the repro. Step 2: fix, or return a typed error naming the face and the cause. Acceptance: the reduced face meshes all-quad with a valid matching, or the typed error is asserted; existing pave rows unchanged; determinism.

### 4.2 W5a2

| Task | Source | Depends | Plan deltas |
|---|---|---|---|
| W5-TR-CONFORM-B | `drafts/transport.md` §W5-TR-CONFORM-B | TR-MEASURE, TR-CONFORM-A | The CONFORM-C contingency (draft bullet and Risk 1) is scheduled in a3 (row in section 1), so INT leg B waits for it only if it triggers. Acceptance 6 decides Q-5's follow-up. |
| W5-TR-SWEEP | §W5-TR-SWEEP | TR-MEASURE (crate order) | Output format per Q-8. |
| W5-TR-ORTHO | §W5-TR-ORTHO | TR-PROBE | Runs only if Q-10 is (b) (recommended). Kill criterion as drafted. |
| INT-BOUNDS | `drafts/intake.md` §INT-BOUNDS | INT-TOOLS-WIRE, INT-MODELXML | Key names per Q-14. |
| INT-KERNEL-REPRO | §INT-KERNEL-REPRO | INT-CYL-PATCH | none |
| H5-SCHEMES-TET | `drafts/hardening.md` §H5-SCHEMES item (2) | TR-CONFORM-A | none |
| H5-LANG | §H5-LANG | H5-SERVER | none |

### 4.3 W5a3

| Task | Source | Depends | Plan deltas |
|---|---|---|---|
| W5-TR-HTET, then W5-TR-HTET-TEST | `drafts/transport.md` §W5-TR-HTET | TR-SWEEP (crate order); TEST after HTET | Merges `drafts/hardening.md` §H5-POLY-CLOSURE: acceptance is the union (the draft's 1-5, plus H5-POLY-CLOSURE's unit cube with a half-split and two other diagonal patterns, volumes to 1e-12, each face referenced exactly once by its two cells). |
| W5-MESH-STAR (plan-added) | intake scout defect | TR-HTET | `mesh.to_poly` refuses the valid tet mesh of `fx-quadric_cyl` ("dual cell not star-shaped", 4 cells). Step 1: reproduce and decide whether the tet mesh or the dual is at fault. Step 2: fix in `sm-poly`, or a typed refusal that names the cells and the cause. Acceptance: the fixture converts and validates, or the refusal is asserted; existing `to_poly` rows unchanged. |
| W5-TR-SHAPES | §W5-TR-SHAPES | TR-HTET | Only if Q-9 says yes; otherwise W6. |
| W5-TR-CONFORM-C | §W5-TR-CONFORM-B "Contingency" | CONFORM-B returns `blocked` with interior encroachers > 0 | Contingency only. |
| INT-CUT-ORDER, then INT-HEX-PERF | §INT-CUT-ORDER, §INT-HEX-PERF | INT-CYL-PATCH probe verdict; INT-BOUNDS | CUT-ORDER only if the probe says so; a moved import hash stops it (C3). |
| INT-ARRANGE-LOOPS | §INT-ARRANGE-LOOPS | INT-KERNEL-REPRO (crate order), INT-MODELXML | Scheduling per Q-17 (recommended: here). |
| H5-MESHER | `drafts/hardening.md` §H5-MESHER | TR-CONFORM-B (crate order) | Diagnostic or refusal per Q-21. |
| H5-CLI | §H5-CLI | H5-LANG | `milestone_w4_poly.rs` is edited here (items 4, 6) and later by TR-INT (one assert): serial, H5-CLI first. |

### 4.4 W5b

| Task | Source | Depends | Plan deltas |
|---|---|---|---|
| INT-HEX-SLAB, then INT-CODES | `drafts/intake.md` §INT-HEX-SLAB, §INT-CODES | INT-ARRANGE-LOOPS, INT-HEX-PERF; CODES after every INT task it lists | CODES also takes the `ex-sphere_with_shielded_pocket` row of INT-TOOLS-WIRE acceptance 3, and the code rename per Q-19. |
| W5-MESH-TET (plan-added) | intake scout defects | TR-CONFORM-C or H5-SCHEMES-TET (crate order) | Two repro-first items in `sm-scheme-tet`: (1) apex/pole and torus refusals (`testkit-cone_r2_h3`, two spheres, a frustum, a torus; INT-TOOLS-WIRE makes cone/sphere/torus decks reach this); (2) `tetmesh (Internal)` non-manifold surface on `step-dirty-small-hole` under curvature sizing. For each: a committed repro, then a fix or a typed refusal naming the face; an `Internal` error is never an acceptable end state (intake D1). Existing tet rows unchanged. |
| H5-SERVER-4 | `drafts/hardening.md` §H5-SERVER item 4 | H5-MESHER | none |

Not scheduled: INT-HTGR (Q-16, recommended defer).

---

## 5. W5-INT. Integration and milestones

Integration agent after the W5b merges; tasks not merged are listed as carried. Owner micro-tasks for any crate edit.

1. **Transport milestone** (W5-TR-INT): `drafts/transport.md` §W5-TR-INT, legs A, B, C, with these plan deltas: leg C check (2) reads "...and every cell of an SCC has the SCC's level (longest-path levels on the condensation); (3) ..." (stray punctuation removed); leg C on leg B also reports, without asserting, whether any SCC of size >= 2 has only cells with no wall node (review suggestion: shows whether cycles on the circumcentric cylinder are only at the wall); the 9056 / 8833 `w4_poly` re-measure is taken on the W5 base (after W5-0.4) and pinned as measured; leg B waits for CONFORM-C only if it ran; the census compare is against `docs/design/w5/census-base.txt`. Under Q-5 (a), the pin and lattice are hex/polar, not circumcentric: the report says so plainly.
2. **Intake milestone** (INT-MILESTONE): `drafts/intake.md` §INT-MILESTONE. Targets: M1 at least 12 of 14 corpus OpenMC decks import (11 if TRISO probe (b) fails), all 11 STEP, all 9 `model.xml` exports; M2 the minimum set of 10 models; every refusal code in an `ERRORS.md`; `csg.kernel` or `Internal` only with a linked open task id. Plan delta: M2 rows beyond the minimum set are promoted from "printed" to "asserted" for each input W5-SIZE-THIN step 1 named, when run with the opt-in sizing.
3. **Measurements in the report:** MEASURE's new fields on the `w4_poly` mesh (at `673fd1b`: 9056 of 113300 non-Delaunay faces, 8833 outside circumcentres; re-measured after W5-0.4); CONFORM-B acceptance 6 (pin deck at gap-scale facets); the post-CONFORM residual and whether it is reflex-bound (E2's VORO-CLIP trigger); milestone wall times before and after W5-0.4.
4. **Census:** `tools/census/census.sh --compare docs/design/w5/census-base.txt`; every difference must be a new row or a re-bless listed in section 7; anything else stops integration and goes to the user.
5. **Goldens:** only catalog goldens gaining new ops or options (OR-e), changed descriptions (OR-g), the sm-py `ops.pyi` regenerated once, and new pins; each diff listed.
6. **CI:** GitHub CI green on the INT PR (gate, python job, fmt, clippy ban) as well as `tools/ci.sh` locally.
7. **PARITY.md:** tick a row only with a test name.
8. **Report** `docs/design/w5/w5-report.md`: deviations, census, platform table, both milestones, the answers to section 10 as applied, carried tasks with triggers, and the decisions for W6 (circumcentric default, Delaunay default, default sizing, VORO-CLIP).

---

## 6. Dependencies

```
W5-0: 0.1 rulings → 0.2 seam → 0.3 CI print → 0.4 trig (Q-2) → 0.5 ACR text → 0.6 fmt (Q-1) → 0.7 census base
 ├─ a1: TR-PROBE ∥ TR-MEASURE ∥ TR-CONFORM-A ∥ TR-VOLTET ∥ SEAM-VOLFIT ∥ TR-TESS
 │      ∥ INT-MODELXML ∥ INT-TOOLS-WIRE ∥ INT-CYL-PATCH ∥ INT-DEFEATURE ∥ INT-STEP-SEW ∥ SIZE-THIN ∥ MESH-PAVE
 │      ∥ H5-MESHIO ∥ H5-MODIFY ∥ H5-SCHEMES-SWEEP ∥ H5-MODEL ∥ H5-SERVER ∥ H5-RT ∥ H5-RTBENCH ∥ H5-ROOT
 ├─ a2: TR-CONFORM-B (MEASURE, CONFORM-A) ; TR-SWEEP (MEASURE) ; TR-ORTHO (PROBE)
 │      INT-BOUNDS (TOOLS-WIRE, MODELXML) ; INT-KERNEL-REPRO (CYL-PATCH) ; H5-SCHEMES-TET (CONFORM-A) ; H5-LANG (H5-SERVER)
 ├─ a3: TR-HTET → TR-HTET-TEST, MESH-STAR, TR-SHAPES (Q-9) ; TR-CONFORM-C (if CONFORM-B blocked)
 │      INT-CUT-ORDER (probe) → INT-HEX-PERF (BOUNDS) ; INT-ARRANGE-LOOPS (KERNEL-REPRO, MODELXML; Q-17)
 │      H5-MESHER (CONFORM-B) ; H5-CLI (H5-LANG)
 ├─ b:  INT-HEX-SLAB (ARRANGE-LOOPS, HEX-PERF) → INT-CODES (all INT tasks) ; MESH-TET ; H5-SERVER-4 (H5-MESHER)
 └─ INT: TR-INT (PROBE, MEASURE, CONFORM-A/B[/C], VOLTET, SWEEP) ; INT-MILESTONE (TOOLS-WIRE, CYL-PATCH, BOUNDS,
         MODELXML, STEP-SEW, DEFEATURE, CODES; SIZE-THIN for M2 promotion)
```

Links that are easy to miss: INT-MODELXML is the home of every new OpenMC fixture (`ex_*`, `slab_hex7`); a hex deck must not go under `crates/sm-csgio/tests/fixtures/openmc/` (it would panic `content_hash_golden.rs` and the census probe, `drafts/intake.md` §INT-MODELXML). TR-VOLTET is not claimed to compose with CONFORM (`drafts/transport.md` Risk 10); TR-INT leg B1 (ii) reports it. INT-TOOLS-WIRE makes cone, sphere and torus decks reach the tet mesher's apex/pole refusal (MESH-TET). Each sub-wave merges only with GitHub CI green.

---

## 7. Hash census and merge rules

- **Population.** `docs/design/w5/census-base.txt` (W5-0.7): the 533 keys of the W4 census at the W5-0.6 commit (108 `expected.txt` rows and the file's sha256, `w3c_pin`, `submap_graded`, `p0_rows`, `flat_golden` per os-arch, `rtbench`, `export`, `dagmc`, `poly`, `conformance`, `csgio`, `golden-reviewed`). C3 applies: any move not listed below stops the task and goes to the user; no worker re-blesses.
- **Planned moves.** Only W5-0.4 (Q-2): the raw `w4_regions` digests in `milestone_w4_regions.rs` `PINS` (not census rows) are the only move measured so far; W5-0.4 runs the whole workspace and lists any other raw digest that moves, and a moved W2-W3c pin goes to the user. The seam fix (E3) moved nothing (measured). Nothing else is planned to move.
- **Named test-expectation changes** (not hash moves; each listed by its worker with old -> new): INT-TOOLS-WIRE (`crates/sm-csgbrep/tests/import.rs:204`, seven `fixtures_probe.rs` `EXPECTED` rows), INT-STEP-SEW (the `repair: tolerant` result of `step-dirty-tol-edge`; no census row), TR-HTET-TEST (the `known_limit_` test becomes positive), H5-MODEL (the pinned text at `vt_tidy.rs:224`), INT-CODES/Q-19 (`csg.invalid` -> `csg.too_large` in sm-csgbrep only; the census row that pins the sm-csgio `outer_structured` error text, `docs/design/w4/census-base.txt:35`, stays unchanged).
- **Allowed new rows:** `csgio|content_hash.ex_*` and `csgio|oracle.ex_*.sha256` (INT-MODELXML); the `tools.standard.txt` golden-reviewed row (new ops: `mesh.sweep_order`, `model.defeature`, any sizing op), re-blessed once by the combine (OR-e); `ops.pyi` regenerated once; new milestone pins for both W5 milestones (macOS arm64 and Linux CI).
- **Opt-in rule.** Every geometry-changing feature in W5 is opt-in: new op arguments are omitted from canonical params at their default, so a script that does not use them hashes as before. Exceptions only by a ruling: Q-2 (raw digests) and Q-15 (sewing default, which pins no row).
- **Combine reports.** Every combine reports `census.sh --compare docs/design/w5/census-base.txt` (count and each differing key).
- **Merge rule.** A sub-wave and W5-INT merge only with GitHub CI green on the PR (gate, python job, fmt check, clippy ban) as well as the local `tools/ci.sh`. A red CI is recorded with its cause.

---

## 8. Not in the drafts, assigned here (nothing dropped)

| Item | Where |
|---|---|
| Default-size meshing of thin and curved features (intake scout rank 1) | W5-SIZE-THIN (opt-in); the default is Q-11 |
| Tet apex/pole/torus refusals; non-manifold surface on `step-dirty-small-hole` | W5-MESH-TET |
| `pave` matching failure on `step-clean-grid-spacer` | W5-MESH-PAVE |
| `to_poly` "not star-shaped" on `fx-quadric_cyl` | W5-MESH-STAR |
| Seam: mesh-level proof of E3 | W5-SEAM-VOLFIT |
| Seam review follow-ups (stale comments, body-seam limit, backlog line) | W5-0.2 |
| `H5-POLY-CLOSURE` (duplicate of TR-HTET) | merged into TR-HTET |
| Abaqus pyramids default (backlog) | closed by E2 (`error`) |
| Refcorpus MEASURE rows `openmc-pin-layered`, `openmc-assembly-17x17` | INT-MILESTONE recorded-sizing attempts (printed) |
| sm-cli has no sm-boolean dev-dependency | INT-MILESTONE (membership asserted in sm-csgbrep tests) |
| `build_hex` brick-cut deviation | recorded in INT-HEX-PERF's report (doc only) |

---

## 9. What moves to W6, and why

| Item | Reason |
|---|---|
| Instancing, lattice-scale size-field speed, parallel `refine_local`, BEAVRS end-to-end meshing, refcorpus `beavrs-assembly`, the `xl` bench tier | E1: full-core scale |
| OpenMC plugin, high order, boundary layers, region split for other exporters, Fluent `cell_types` (CHT) | E1: solver coupling |
| VORO-CLIP | E2: only after the post-CONFORM residual is counted and shown not reflex-bound |
| POLY-RVD, POLY-POWER | not needed for the measured failures (transport scout Q1 item 4) |
| POLY-BULK (10^6-cell poly path) | full-core scale; no requirement yet |
| Gap-scale protected tets for thin multi-region pins; mirrored generators at reflex edges | Q-5 and Q-6 recommend measuring in W5 and deciding in W6 |
| VOLTET for general B-rep faces (Newton on volumes) | coaxial cylinders and spheres cover the pin geometry (`drafts/transport.md` D3) |
| True many-to-one sweep (W4 D10 said W5) | not needed by either W5 milestone; E1 limits W5 to the two themes |
| Importing other mesh formats into `.smsh` (W4 D2) | no input need found by the intake scout |
| STL, IGES, `<dagmc_universe>`, ellipsoid/paraboloid/hyperboloid faces | Q-12, Q-13 (recommended: defer with triggers) |
| Periodic boundaries and distributed material lists (INT-HTGR) | Q-16 (recommended: defer; 1 of 23 decks) |
| Periodic composites (V2b) | Q-20 (trigger: INT-DEFEATURE's `v2b_refusals` count) |
| Scale cap above 20000 flat cells | E1: full-core scale |
| GPU smoothing | W4 D10 trigger not fired |
| Tighter rays/s claim for W4-RT-TIDY | needs the idle x86_64 machine |

---

## 10. Questions for the user

Each question says what it gates. Only Q-1 and Q-2 block a start; the rest proceed on the recommendation and are re-scoped if you overrule it. If you agree with every recommendation, "all as recommended" is a full answer. Draft question map: transport Q1 -> Q-5, Q2 -> Q-7, Q3 -> Q-9, Q4 -> Q-8, Q5 -> Q-6, Q6 -> Q-10, Q7 -> Q-11; intake Q1 -> Q-13, Q2 -> Q-12, Q3 -> Q-14, Q4 -> Q-15, Q5 -> Q-16, Q6 -> Q-17, Q7 -> Q-18, Q8 -> Q-19, Q9 -> Q-20; hardening Q1 -> closed by the W5-0.2 measurement (no row moved), Q2 -> Q-2, Q3 -> Q-1, Q4 -> Q-21, Q5 -> Q-22, Q6 -> Q-3. Q-4 and Q-11 are new.

**Q-1. Rustfmt style (gates W5-0.6).**
The tree is far from default rustfmt (20155 hunks; no `rustfmt.toml`, no CI check). The reformat is one commit before any W5 worker branches.
Options: (a) default rustfmt; (b) `max_width = 140`, `use_small_heuristics = "Max"` (10671 hunks, keeps the wide lines the code has); (c) no fmt check.
Recommendation: (b), with `cargo fmt --check` in CI and the commit in `.git-blame-ignore-revs`.

**Q-2. Portable transcendentals and the `w4_regions` raw digests (gates W5-0.4).**
Routing 168 std trig/exp/ln call sites through `libm` (new crate `sm-fmath`) moves 0 of 533 census rows (no W2-W3c row) and makes macOS and Linux arm64 equal on all 1040 hash lines. The only move measured is the raw `lattice.smsh`/`.smrt` digests pinned per platform in `milestone_w4_regions` (macOS `e46968ca`/`ef6ae53d` -> `d12fee24`/`3e32978c`); Linux x86_64 and the other raw byte pins (for example the macOS W3c pin digests in `regions_split.rs`) are checked by the step's full test run and CI.
Options: (a) route, re-bless the `w4_regions` raw digests, and collapse `PINS` to one entry if CI x86_64 agrees; any `expected.txt` row that moves on x86_64, or any moved raw pin of a W2-W3c object, comes back to you; (b) route only crates that move no raw digest; (c) do not route, keep per-platform pins.
Recommendation: (a); cost to check at W5-INT: libm is 1.1x to 1.7x slower per call.

**Q-3. CI hash printing: print or gate (gates W5-0.3).**
CI will print the recomputed platform hashes so Linux rows can be compared by value. The tests already assert the pinned values.
Options: (a) print only; (b) also fail the PR when a printed row differs from `expected.txt`.
Recommendation: (a).

**Q-4. What does your transport code need from cells? (gates the scope of CONFORM-B, ORTHO, SHAPES and the W6 choice among CONFORM, VORO-CLIP, RVD/POWER).**
Today: hex/polar pin meshes are 100% convex with non-orthogonality 2 to 5 degrees mean and 28 degrees max; circumcentric cells (exactly orthogonal, 15 to 16 faces on average, 24 max) come only from CONFORM on single volumes; the default barycentric dual is 1.9% convex, up to 111 faces, 27 degrees mean non-orthogonality.
Please answer each part:
- (a) **Convexity:** required, or preferred (the code can handle non-convex planar cells, for example by a fan split)?
- (b) **Orthogonality:** exact orthogonality required (no non-orthogonal correction in the code); or bounded non-orthogonality accepted (give a bound, for example 30 degrees); or not used?
- (c) **Max faces per cell:** is there a hard limit in the code (fixed arrays)? `sm-rt` takes up to 64 on its fast path.
- (d) **Sweep order:** does the code sweep (Sn) and need an upwind cell order per direction from the mesh, or does it build its own? If cycles occur, does it break them itself?
- (e) **Geometry precision:** does it use the stored f64 `gc_*` cache of `.smsh` (face area vector, face centroid, cell volume, cell centroid) or recompute; what closure tolerance does it need (for example the face area vectors of each cell summing to zero within 1e-12 relative)?
How the answers rank the work:
- Exact orthogonality required, convexity required: CONFORM first (W5), then gap-scale protection and mirrored generators at reflex edges (W6). Hex/polar pins (28 degrees) are not enough.
- Exact orthogonality required, non-convex cells at walls accepted: CONFORM, then VORO-CLIP for the wall cells CONFORM still refuses (it repairs validity at walls, not convexity at reflex edges; E2 puts it after the post-CONFORM count).
- Bounded non-orthogonality, convexity required: hex/polar for pins plus CONFORM for single volumes is the full answer; VORO-CLIP, RVD and POWER are not needed.
- RVD (free generators) moves up only if you need a cell count or cell shape that the mesh nodes cannot give. POWER moves up only if Delaunay flips leave slivers that the quality floor refuses (`drafts/transport.md` Risk 2). The scout found neither in the measured failures.
- Non-convex accepted: the barycentric dual is usable now, and CONFORM is optional.
- A face limit below 24 rules out circumcentric cells (24 faces max measured); a limit below 64 also constrains the barycentric dual.
- Sweep order needs well-defined face normals, so it works on every planar output (TR-SWEEP).

Recommendation (the plan's working assumption until you answer):
- (a) convexity required;
- (b) bounded non-orthogonality, at least the 28 degrees the hex/polar pins measure today;
- (c) no limit below 64 faces;
- (d) yes: tags in `.smsh`, cycles reported only;
- (e) the code uses the f64 `gc_*` cache, with closure to 1e-12.

**Q-5. Thin-gap multi-region pins as tets (gates the follow-up of CONFORM-B acceptance 6).**
On single volumes, Delaunay restoration plus boundary protection gives circumcentric cells; on the pin deck the 0.02 gap needs wall facets at gap scale, about 25x the cylinder nodes (estimate).
Options: (a) hex/polar is the convex transport mesh for round multi-material pins, CONFORM for single volumes, measure the gap-scale case in W5 and decide in W6; (b) build gap-scale protection in W5.
Recommendation: (a). Under (a) the W5 pin and lattice are not circumcentric (convex, 28 degrees max non-orthogonality).

**Q-6. Cells at reflex region edges (W6 scope).**
4.5% to 20% of wall edges are reflex on round multi-material tet meshes; a cell there is non-convex under any dual that puts faces on the interface.
Options: (a) accept them non-convex (counted; `sm-rt` takes them through its exact slow path) and use the polar route where convexity is mandatory; (b) fund the mirrored-generator construction (W6+).
Recommendation: (a).

**Q-7. Where does the volume-matched tessellation (W4 D4 option c) live? (gates TR-VOLTET, TR-TESS)**
`sm-tess` is f32 display code (about 1e-7 relative); VOLFIT's standard is 1e-12, and mesh nodes are made in the mesher.
Options: (a) mesh grade in `sm-mesher` (`mesh.preserve_volume` extended) plus a display-grade `match_volume` in `sm-tess`; (b) only in `sm-tess`; (c) a new f64 surface crate.
Recommendation: (a).

**Q-8. Sweep data format (gates TR-SWEEP).**
`mesh.sweep_order` builds per-direction upwind levels and strongly connected components.
Options: (a) cell tags `sweep.level.<k>` and `sweep.scc.<k>` in `.smsh`, cycles reported only; (b) a sidecar file; (c) (a) plus a suggested cut set for cycles.
Recommendation: (a).

**Q-9. Shape tags for circumcentric duals (gates TR-SHAPES).**
A circumcentric cell that is a hex, wedge or prism by connectivity could keep that shape in `.smsh` instead of "polyhedron by face list".
Options: (a) face lists are enough; (b) run SHAPES in W5.
Recommendation: (a); run SHAPES only on request.

**Q-10. Orthogonality of the moderator blocks (gates TR-ORTHO).**
The 28 degree maximum non-orthogonality of the hex/polar pins is in the moderator annulus blocks; W4 D1 makes orthogonality a goal.
Options: (a) keep and report; (b) run the `polar_square` spike with its kill criterion (ship only if the maximum drops by at least 5 degrees and the mean rises by at most 1).
Recommendation: (b), one worker.

**Q-11. Default-mesh moves (D5-style) in W5 (gates nothing in W5; decides what W5-INT may propose).**
Three W5 features would improve default meshes but move every affected default hash: Delaunay restoration on by default for tets, thick/curved-feature sizing by default (W5-SIZE-THIN), and (already ruled by E2 for now) the circumcentric dual.
Options: (a) all opt-in in W5; W5-INT measures them and proposes default changes as one listed hash-moving commit for your approval (like W4 D5); (b) turn some on by default now (name which).
Recommendation: (a).

**Q-12. IGES, STL, `<dagmc_universe>` (W6 scope).**
None of the 102 intake inputs is IGES or STL, and no deck in the 23 public decks uses `<dagmc_universe>`; every public source gives STEP or OpenMC XML.
Options: (a) defer all three with their triggers (a concrete input file); (b) STL now; (c) IGES now.
Recommendation: (a).

**Q-13. Ellipsoid, paraboloid, hyperboloid quadrics (W6 scope).**
0 of 23 public decks use them; `webcut` has no NURBS or implicit tool, so import needs a NURBS cut path first.
Options: (a) defer, typed refusal; (b) a probe task now (webcut of a brick by a rational NURBS ellipsoid); (c) build in W5.
Recommendation: (a), with (b) if you want the evidence.

**Q-14. Decks with infinite z (gates INT-BOUNDS).**
2-D decks have no z plane, so the B-rep import needs a z extent; today only a full 6-number `bounds` works.
Options: (a) require `bounds_z` and name the unbounded axis in the error; (b) a default slab thickness with a warning; (c) refuse.
Recommendation: (a); a silent thickness changes volumes.

**Q-15. STEP sewing default (gates INT-STEP-SEW).**
`repair: tolerant` today caps a displaced face and `heal_check` then hides it; sewing within `sew_tol` keeps the real face. It changes the tolerant import of `step-dirty-tol-edge` (no census row, a few sm-cadio tests).
Options: (a) sewing on in `repair: tolerant`; (b) opt-in `sew_tol`, default off.
Recommendation: (a).

**Q-16. `vtb-htgr-assembly`: periodic boundaries and distributed material lists (INT-HTGR).**
1 of 23 public decks uses them; the deck also needs TRISO-scale cell counts and the mesh fixes first.
Options: (a) typed refusals in W5, INT-HTGR deferred; (b) INT-HTGR in W5.
Recommendation: (a).

**Q-17. INT-ARRANGE-LOOPS scheduling (gates a3).**
The same arrangement limit (`arrange.rs:623`) refuses the common region of two overlapping cylinders and the slab on a hex lattice (0 corpus decks reach the slab case).
Options: (a) build it in a3, after the higher-ranked intake tasks; (b) skip until a corpus deck needs it; (c) build first.
Recommendation: (a).

**Q-18. Where defeaturing lives (gates INT-DEFEATURE).**
Short edges, small faces and slivers are detected by `heal_check` but nothing acts on them; two corpus fixtures need it.
Options: (a) a new op `model.defeature` in `sm-boolean` (virtual collapse, reversible by `model.remove_virtual`); (b) an opt-in `defeature` stage of `model.heal`.
Recommendation: (a); heal's contract stays tolerance-only.

**Q-19. Rename the flat-cell-cap code (gates INT-CODES).**
Decks over 20000 flat cells are refused as `csg.invalid`, which says the deck is malformed; it is a size cap.
Options: (a) rename to `csg.too_large`; (b) keep.
Recommendation: (a).

**Q-20. Periodic composites (V2b) trigger (W6 scope).**
Intake found 0 cases (the path never reached them). INT-DEFEATURE counts the refusals it hits.
Options: (a) keep waiting on that count; (b) schedule V2b now.
Recommendation: (a).

**Q-21. `grade: "off"` with a tet or tri scheme (gates H5-MESHER).**
It silently breaks the tolerance (2.44% volume deficit against 0.89% at the default grade); no existing row uses it.
Options: (a) a diagnostic; (b) a refusal unless `allow_ungraded: true`; (c) nothing.
Recommendation: (a).

**Q-22. Error class for "undo the split first" (gates H5-MODEL).**
`delete.rs:44` returns `Unsupported` and `vtopo.rs:98` returns `Invalid` for the same advice.
Options: (a) `Invalid` (the state is wrong; the op is supported); (b) `Unsupported`.
Recommendation: (a).
