# W5 plan: better transport meshes and geometry intake (plus backlog hardening)

> **Rulings:** `rulings.md` (E1-E4 and W5 OR-a..OR-u, 2026-12-07) overrides this plan and the drafts where they differ. Section 10 is answered: Q-4 by E4, every other Q-N by the OR line that names it. No question blocks a start. W5 OR-e..OR-k reuse the letters of W4 rulings, so this plan writes W4 rulings as "W4 OR-x".

**Base.** `main` at `673fd1b` (W4-INT merged, PR #17). The W5-0 commits (section 3) land on top; every W5a/W5b worker branches from the last W5-0 commit (after the one-time `cargo fmt`), never from `673fd1b`.

**Inputs, all committed next to this file.**
- Drafts: `drafts/transport.md` (`5049700`, review passed), `drafts/intake.md` (`a4da577`: four critique-delta commits after the `a9ce3b5` this plan was first written against; **review not converged**: the last round's critique deltas were applied but the draft was not re-read as a whole; see "Intake draft status" below), `drafts/hardening.md` (`107f3f8`, review passed).
- Scouts: `int/transport-scout.md` (`fb89e73`), `int/intake-scout.md` and `int/intake-scout-scripts/` (`c63b6dd`; the scripts hold scratchpad paths and are kept as a record, not as runnable tools).
- W5-0 measurements: `int/trig.md` (`2cf714c`, the std-trig routing measurement). The seam fix result is branch `w5/W5-0-SEAM-2`, commit `0ae1533` (code, merged by the orchestrator in W5-0.2, not in this PR).

**Goals (user, ruling E1).**
1. **Better transport meshes.** The user's transport code reads `.smsh`. Its needs are ruling E4: planar convex cells (required), non-orthogonality up to about 30 degrees, the f64 `gc_*` cache closed to about 1e-12 relative, no face-count limit, material volumes equal to the model's, and per-direction upwind sweep order as `.smsh` cell tags (cycles reported; the code breaks them). W5 delivers a checked convex transport mesh for round multi-material pins (hex/polar, volume exact), circumcentric (convex, orthogonal) cells for single volumes through Delaunay restoration and boundary protection (CONFORM), volume-matched tets, and sweep-order tags. VORO-CLIP, RVD and POWER are not needed (E4; W6+ only on new evidence).
2. **Geometry intake.** Every public reference model (W4 refcorpus: 14 OpenMC decks, 11 STEP files, the repo fixtures, the 9 OpenMC `model.xml` example exports) is imported to valid B-rep volumes that check against analytic volumes and OpenMC, or refused with a documented code that names a user-side remedy.
3. **Hardening (always).** The W4 backlog (`docs/design/w4/backlog-w5.md`), one-time formatting with a CI check, portable transcendentals, CI that prints platform hashes.

Standing principle (W3c): Cubit is a bar to surpass, not a spec. OpenMC is the CSG format and the oracle (conda env `openmc`, OpenMC 0.16.0). MCNP is not a target.

**Not in W5 (E1):** full-core scale (instancing, lattice-scale size-field speed, parallel `refine_local`, BEAVRS end-to-end meshing) and solver coupling (OpenMC plugin, high order, boundary layers, region split for other exporters). No W5 task depends on them; both drafts checked this ("Prerequisites check" in `drafts/transport.md`, "Not in W5" in `drafts/intake.md`). Section 9 lists what moves to W6.

**Citation convention.** Paths are relative to `docs/design/w5/`. "`drafts/<key>.md` §T acceptance N" is item N of the **Acceptance** list under task heading T in that draft (T is the draft's own id: `W5-TR-CONFORM-B`, `INT-BOUNDS`, `H5-SERVER`, ...). "finding N", "DN" and "Risk N" are that draft's items; "ruling EN" and "W5 OR-x" are `rulings.md`; "W4 OR-x" is `docs/design/w4/rulings.md`; "Q-N" is a question of section 10 of this plan, now answered (the drafts number their own questions; the map and the answers are in section 10). A change made here is written next to the citation as **plan delta**. `plan.md` wins over the drafts; the rulings win over both. **Line numbers** in the drafts and here are at `673fd1b`. After the W5-0 `cargo fmt` commit they shift, so a worker locates code by symbol name or reads `git show 673fd1b:<path>`; a citation that does not match at `673fd1b` is reported, not guessed around.

**Intake draft status.** `drafts/intake.md` ended its review with "review rounds exhausted". Its last critique deltas (cone outside, `bounds_in` rule, cone apex on a face, TRISO probes, sewing rule) were applied in `a9ce3b5`; four more critique-delta commits followed (`63efff0`, `595b605`, `881f571`, `a4da577`), and nobody re-read the draft as a whole after them. Therefore every INT-* task's **first step** is a citation check: confirm each file:line and fixture it cites at `673fd1b`, and report mismatches before writing code. The plan deltas in section 4 fix the conflicts found while writing this plan. Each INT worker also checks: (i) every `[Critique delta]` line against the unmarked text of the same task (deltas were appended, not merged; M1 appears in the target paragraph, the table rows and acceptance 6); (ii) the delta citations `deck.rs:301-315` (this plan's facts say `:301-303`), `webcut.rs:1385-1397` and `:1460-1463`, `webcut_tools.rs:292-300`, `error.rs:75`, `gen_step.py:99-108`, `heal_check.rs:278-284`; (iii) bare OR-x in the draft are W4 rulings (the draft header says so); W5 rulings are OR-a..OR-u; (iv) the three probes (cone apex on a face, TRISO clearance (b), startr tangency) are run and reported before any code that depends on them. A refused cone-apex probe gets an sm-boolean follow-up that the orchestrator places after INT-KERNEL-REPRO (a2) or INT-ARRANGE-LOOPS (a3).

**Facts relied on** (from the drafts' reviewed text and the W5-0 reports; spot-checked here at `673fd1b`): the census has 533 keys and `tools/platform/expected.txt` has 108 data rows; the strict circumcentric gate refuses on any non-Delaunay interior face or outside circumcentre (`crates/sm-poly/src/dual.rs:156-168`); `sm-rt` takes the fast path for convex planar cells up to `CONVEX_CHECK_MAX = 64` faces (`crates/sm-rt/src/core.rs:28`); VOLFIT refuses any face mesh that is not a sweep of its circle (`crates/sm-mesher/src/volfit.rs:383`); `sm-mesher` already depends on `sm-poly` (`crates/sm-mesher/Cargo.toml:22`); `.smsh` stores the f64 geometry cache `gc_face_area` (area vector), `gc_face_centroid`, `gc_face_apex`, `gc_cell_volume`, `gc_cell_centroid` (`crates/sm-meshio/SMSH_FORMAT.md:276`); B-rep import still refuses sphere, cone, torus and elliptic-cylinder quadrics with a stale "(W4-BOOL-TOOLS)" text (`crates/sm-csgbrep/src/deck.rs:301-303`) although `webcut` accepts those tools (`crates/sm-boolean/src/webcut.rs:160-166`); the OpenMC reader requires a `<geometry>` root (`crates/sm-csgio/src/openmc/mod.rs:171-173`), so every `model.xml` is refused.

**Milestones (section 5).** (1) Transport: the OpenMC `pin` deck as an all-hex/polar mesh, every cell convex, every region volume exact to 1e-12, maximum non-orthogonality <= 30 degrees, exported to `.smsh` with `gc_*` closed to 1e-12 per cell and sweep tags, and checked against OpenMC; a single cylinder (and the STEP pin) as a circumcentric dual after CONFORM; sweep-order tags checked against brute force. (2) Intake: at least 12 of 14 corpus OpenMC decks import (5 today; one fewer for each refused probe: TRISO clearance (b), startr tangency, cone apex on a face), all 11 STEP files import (with `repair: tolerant`; strict accepts 9), every `model.xml` export imports with the content hash of its `geometry.xml` pair or is refused with a documented non-parse code (`pwr_core`), every refusal carries a catalogued code, and a minimum set of 10 models meshes at the recorded sizing.

---

## 1. Ownership

One worker per row. Rows that share a crate run in the order of section 4; "files" means file-level ownership inside a crate (W4 precedent). "Plan-added" rows have no draft: their spec is in section 4, they were not reviewed, and they start with a reproduction.

| Task | Crate / dir | Sub-wave | Size | Owns |
|---|---|---|---|---|
| W5-0.1 .. W5-0.7 | orchestrator | 0 | S-M | section 3 |
| W5-TR-PROBE | none (report only) | a1 | S | nothing (no files) |
| W5-TR-MEASURE | `sm-poly` | a1 | S/M | `crates/sm-poly/` |
| W5-TR-CONFORM-A | `sm-scheme-tet` | a1 | M | `crates/sm-scheme-tet/` |
| W5-TR-VOLTET | `sm-mesher` | a1 | M/L | `crates/sm-mesher/` except `tests/seam_volfit.rs` and `tests/size_thin.rs` |
| W5-SEAM-VOLFIT (plan-added) | `sm-mesher` (one file) | a1 | S | `crates/sm-mesher/tests/seam_volfit.rs` (new) |
| W5-TR-TESS | `sm-tess` | a1 | S | `crates/sm-tess/` |
| INT-MODELXML | `sm-csgio` | a1 | S | `crates/sm-csgio/` (reader entry, tests, new fixture dirs) |
| INT-TOOLS-WIRE | `sm-csgbrep` | a1 | M | `crates/sm-csgbrep/` |
| INT-CYL-PATCH | `sm-boolean` (files) | a1 | M | `crates/sm-boolean/src/webcut.rs`, `tests/cyl_patch.rs` (new) |
| INT-DEFEATURE | `sm-boolean` (files) | a1 | M/L | `crates/sm-boolean/src/defeature.rs` (new), the op registration line in `src/lib.rs`, `tests/data/step-dirty-{notch,step}.step`, `tests/defeature.rs` (new) |
| INT-STEP-SEW | `sm-cadio` | a1 | M | `crates/sm-cadio/` |
| W5-SIZE-THIN (plan-added) | `sm-sizing` | a1 | M | `crates/sm-sizing/`; new file `crates/sm-mesher/tests/size_thin.rs` (explicit); no sm-server edit |
| W5-MESH-PAVE (plan-added) | `sm-scheme-pave` | a1 | S/M | `crates/sm-scheme-pave/` |
| W5-MESH-TRI (plan-added) | `sm-scheme-tri` | a1 | M | `crates/sm-scheme-tri/` |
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
| W5-TR-ORTHO | `sm-scheme-ogrid` | a2 (a3 if TR-PINHEX takes a2) | M | `crates/sm-scheme-ogrid/` |
| W5-TR-PINHEX (contingency) | `sm-scheme-ogrid` (or `sm-mesher` if VOLFIT is at fault) | a2 | M | `crates/sm-scheme-ogrid/` (or `crates/sm-mesher/src/volfit.rs` and a new test file) |
| INT-BOUNDS | `sm-csgbrep` | a2 | M | `crates/sm-csgbrep/` |
| INT-KERNEL-REPRO | `sm-boolean` | a2 | S/M | `crates/sm-boolean/` (tests, the faulty file) |
| H5-SCHEMES-TET | `sm-scheme-tet` | a2 | S | `crates/sm-scheme-tet/` (`DESIGN.md`, `scheme.rs` guards) |
| H5-LANG | `sm-lang` (+ named lines) | a2 | M | as `drafts/hardening.md` §H5-LANG |
| W5-TR-HTET, then W5-TR-HTET-TEST | `sm-poly`, then `sm-modify` (one test) | a3 | M + S | `crates/sm-poly/`; `crates/sm-modify/tests/op_htet.rs` |
| W5-MESH-STAR (plan-added) | `sm-poly` | a3 | S/M | `crates/sm-poly/` (after HTET) |
| W5-TR-SHAPES: not run (W5 OR-h) | `sm-poly`, `sm-meshio` | W6 | S/M | nothing in W5 |
| W5-TR-CONFORM-C (contingency) | `sm-scheme-tet` | a3 | M | `crates/sm-scheme-tet/` |
| INT-CUT-ORDER (conditional), then INT-HEX-PERF | `sm-csgbrep` | a3 | S/M + S/M | `crates/sm-csgbrep/` |
| INT-ARRANGE-LOOPS (W5 OR-p) | `sm-boolean` | a3 | M/L | `crates/sm-boolean/` (`src/arrange.rs`, `src/imprint.rs`, tests) |
| H5-MESHER | `sm-mesher` | a3 | S-M | `crates/sm-mesher/` |
| H5-CLI | `sm-cli` | a3 | M | `crates/sm-cli/` (src and existing tests) |
| INT-HEX-SLAB, then INT-CODES | `sm-csgbrep` | b | S + S/M | `crates/sm-csgbrep/` |
| W5-MESH-TET (plan-added) | `sm-scheme-tet` | b | S/M | `crates/sm-scheme-tet/` |
| H5-SERVER-4 | `sm-server` (one line + test) | b | S | `crates/sm-server/src/standard.rs:187` and one test |
| W5-TR-INT | tests + tools (new files) | INT | M | `crates/sm-cli/tests/milestone_w5_transport.rs`, `tools/w5_transport.smesh`, one assert in `crates/sm-cli/tests/milestone_w4_poly.rs` (explicit) |
| INT-MILESTONE | tests + tools (new files) | INT | M | `crates/sm-cli/tests/milestone_w5_intake.rs`, `tools/intake/`, `docs/design/w5/intake-report.md` (explicit) |
| W5-INT | integration agent | INT | M | section 5 |

Rules for every task (CLAUDE.md applies): own only the listed paths; frozen contracts (`*-api`, `sm-testkit`, `sm-protocol`, the sm-csgio core per `crates/sm-csgio/DESIGN.md:3-4`) change only through a W5-0 ACR, else `status: blocked_on_api` with an `api_change_request`; workers do not edit `tools/` (named exceptions only), docs outside their crate, or the INT test files; determinism test (two runs, `RAYON_NUM_THREADS=1` vs default); property tests with `sm_testkit::strategies::config(n)`; rustdoc on every public item; no wall-clock gates; no `unwrap` on input paths; no `HashMap` order in output; `cargo fmt --check` clean (CI enforces it after W5-0.6); `rm -rf target` in the worktree before returning (disk budget). Hash rule: section 7.

**One serial chain per shared crate** (all three drafts merged):

| crate | a1 | a2 | a3 | b |
|---|---|---|---|---|
| `sm-poly` | TR-MEASURE | TR-SWEEP | TR-HTET → MESH-STAR | |
| `sm-mesher` | TR-VOLTET ∥ SEAM-VOLFIT (own file) ∥ SIZE-THIN (`tests/size_thin.rs` only) | TR-CONFORM-B | TR-PINHEX (if triggered and VOLFIT is at fault) → H5-MESHER | |
| `sm-scheme-tet` | TR-CONFORM-A | H5-SCHEMES-TET | TR-CONFORM-C (cond.) | MESH-TET |
| `sm-boolean` | INT-CYL-PATCH ∥ INT-DEFEATURE (disjoint files) | INT-KERNEL-REPRO | INT-ARRANGE-LOOPS | |
| `sm-csgbrep` | INT-TOOLS-WIRE | INT-BOUNDS | INT-CUT-ORDER (cond.) → INT-HEX-PERF | INT-HEX-SLAB → INT-CODES |
| `sm-server` | H5-SERVER | H5-LANG (its `host.rs` line) | | H5-SERVER-4 |
| `sm-modify` | H5-MODIFY | | TR-HTET-TEST | |
| `sm-cli` | | | H5-CLI | INT (TR-INT, INT-MILESTONE) |
| `sm-scheme-ogrid` | H5-SCHEMES-SWEEP (one comment) | TR-PINHEX (if triggered in ogrid) or TR-ORTHO | TR-ORTHO (if PINHEX took a2) | |
| `sm-sizing` | SIZE-THIN | | CONFORM-B sizing follow-up (only if CONFORM-B's first step asks for it) | |
| `sm-scheme-tri` | MESH-TRI | | | |

---

## 2. Standing rulings that still bind

| Id | Ruling | Consequence in W5 |
|---|---|---|
| W3b Q2 | Cross sections never enter smart-mesh; regions are material names. | Intake carries material names only. |
| W3b Q4 | CSG cells must be disjoint. | Overlap default stays `error`. |
| W3b Q5 | `mesh.auto` records explicit assignments; replay never re-runs a strategy. | New options (CONFORM, `bounds_z`, `sew_tol`, sizing) are recorded params. |
| W3b R9, R10, W4 D9 | `.smrt`/`.smsh` regions by block, optional split. | Region split for other exporters stays W6 (E1). |
| W3c principle | Cubit is a bar to surpass. | All design choices. |
| W3c C3 | A moved existing hash stops the task and goes to the user. | Section 7; the only planned W5 move is W5 OR-b (raw digests). |
| W3c C6, C7 | OpenMC only; OpenMC is the oracle. | Membership checks in INT-*, TR-INT leg A. |
| W3c C11, C12 | Per-os-arch bundle hashes; identity hashes pinned in `expected.txt`, enforced on Linux CI. | New milestone pins by INT; W5 OR-b may shrink the per-os raw digests. |
| W4 D1 | Planar convex cells are the target; orthogonality is a goal, not a hard requirement. | Tightened by E4: convexity required; non-orthogonality up to about 30 degrees is accepted. |
| W4 D2 | `.smsh` first, `gc_*` filled. | TR-INT leg A reads the decoded file. |
| W4 D4 | (b) VOLFIT done; (c) volume-matched tessellation is a W5 task. | TR-VOLTET + TR-TESS (W5 OR-f). |
| W4 D7, D8 | STL and IGES deferred with triggers; public reference models only. | W5 OR-k; never use user models. |
| W4 OR-e, W4 OR-g | Catalog goldens gaining a new entry, and changed descriptions, are re-blessed once by the combine. | Every new op or option (section 7). |
| W4 OR-h | (1) concentric-clearance code is W5; (2) slab on a 2-D hex lattice refused. | INT-CODES probe; INT-ARRANGE-LOOPS + INT-HEX-SLAB. |
| W4 OR-j, W4 OR-k | `w4_poly` checks; portable libm in `sm-geom-api`, raw-bit digests may stay per platform. | W4 OR-j kept (E2); W4 OR-k extended by W5-0.4 (W5 OR-b). |
| E2 | Circumcentric opt-in; CONFORM before VORO-CLIP; `CONVEX_CHECK_MAX` = 64; Abaqus pyramids default `error`; W4 OR-j kept. | No VORO-CLIP in W5; the backlog's Abaqus pyramids decision is closed. |
| E3 | Seam fix; re-bless only rows it moves. | W5-0.2 (measured: none moved) + W5-SEAM-VOLFIT (the mesh-level proof). |
| E4 | Transport code: convex cells required; non-orthogonality up to about 30 degrees; reads the f64 `gc_*`, no face limit, closure to 1e-12; sweep order as `.smsh` cell tags, cycles reported. | Hex/polar is the pin transport mesh (TR-INT leg A); CONFORM for single volumes (leg B); TR-SWEEP tags; closure and 30 degree asserts in TR-INT; VORO-CLIP, RVD and POWER are not in W5, and enter W6 only on new evidence. |
| W5 OR-a..OR-u | Orchestrator answers to Q-1..Q-22 except Q-4 (`rulings.md`). | Applied in the rows below; section 10 maps each Q-N to its ruling. |

---

## 3. W5-0 (orchestrator)

### 3.1 Order

W5-0 is serial because two of its commits touch every crate. Each step merges onto the previous one, and the census is compared after each (`--compare docs/design/w4/census-base.txt`, then the W5 base once it exists).

| Step | What | Hash impact | Gated by |
|---|---|---|---|
| W5-0.1 | `rulings.md` (this PR): E1-E4 and W5 OR-a..OR-u | none | done (answered 2026-12-07) |
| W5-0.2 | Merge the seam fix `0ae1533` (E3) and its clean-ups | none (measured) | none |
| W5-0.3 | CI prints the platform hashes (H5-ROOT item 2, moved here) | none | W5 OR-c (print only) |
| W5-0.4 | Portable transcendentals: new crate `sm-fmath`, routing of 168 call sites, `clippy.toml` (ACR-FMATH) | 0 census rows (measured); raw `w4_regions` digests move; other raw pins checked in this step | W5 OR-b (hold rule below) |
| W5-0.5 | ACR-W5-TEXT (three small contract edits) | none | none |
| W5-0.6 | One-time `cargo fmt --all`, `rustfmt.toml`, `cargo fmt --check` in CI, `.git-blame-ignore-revs` | none | W5 OR-a (style) |
| W5-0.7 | W5 census base `docs/design/w5/census-base.txt` | none | after 0.6 |

Why this order: 0.3 before 0.4 so the trig PR's CI log shows the Linux x86_64 values by value (nobody here has an x86 host); 0.4 and 0.5 before 0.6 because fmt rewrites about 20k hunks and must be the last code change before workers branch; 0.7 last so the base is measured on the tree workers start from. Q-2 is answered (W5 OR-b). Hold rule: if 0.4 stops for the user (an `expected.txt` row moving on x86_64, or a moved W2-W3c raw pin), the orchestrator sets the 0.4 commit aside, lands 0.5 to 0.7 on 0.3, and starts the sub-waves. After the answer, TRIG lands as one listed hash-moving commit on the W5 base (`cargo fmt` re-run, census base re-taken with a `# note:` line). No worker ever branches from an unanswered TRIG. x86_64 values: the first CI run of 0.4 prints them (W5 OR-c) and may be red on the `PINS` x86_64 entry. The orchestrator pins the printed value in a second commit (the W4-INT method, `0133417`) and merges only when CI is green.

### 3.2 W5-0.2 SEAM (E3)

- **What was built** (`0ae1533` on `w5/W5-0-SEAM-2`): `SEAM_TURN` is removed entirely. Every cutting cylinder's tool-frame x axis is `frame.x*cos(angle0) + frame.y*sin(angle0)`, so the seam lies on the sector boundary at `angle0`; the sector planes are unchanged. Plan delta: this replaces both `drafts/intake.md` §INT-SEAM (which kept `SEAM_TURN` for rings-only cuts; that variant was not built) and `drafts/hardening.md` §H5-SEAM; both draft tasks are closed by this step.
- **Measured result:** `census.sh --no-linux --compare docs/design/w4/census-base.txt` gives 0 differing of 533 keys (worker and reviewer, separately). The pinned subdivided pins (`tools/w4_regions.smesh`, `crates/sm-server/tests/regions_split.rs`) pass `angle0_deg = 57.29577951308232`, and `57.29577951308232_f64.to_radians() == 1.0` exactly, so their tool frame is bit-identical. **Rows re-blessed under E3: none.** Rings-only cuts at the default `angle0` now put the seam at 0 instead of 1 rad; no pinned row uses that case.
- **What the merge proves and what it does not.** The new test `default_angle0_puts_every_circle_vertex_on_a_sector_boundary` fails on the old seam (checked by the worker and the reviewer). The test `default_angle0_gives_exact_sector_volumes` also passes on the old seam, so it does not show the fix. The E3 claim ("exact sector volumes at `angle0 = 0`") is a mesh-level claim; W5-SEAM-VOLFIT (a1) proves it.
- **Clean-ups in the same step** (orchestrator, docs and comments only): the doc comment of `default_angle0_gives_exact_sector_volumes` says it is a B-rep sanity check, not the proof; `crates/sm-server/tests/regions_split.rs:5-7` (still names `SEAM_TURN`) and `crates/sm-mesher/tests/volfit.rs:59` (the seam no longer splits a quadrant at the default) are corrected; `crates/sm-boolean/DESIGN.md` states the limit that only the cutting cylinders follow `angle0` (the body's own circle seam stays at azimuth 0 unless the body is rotated by `angle0`, as `w4_regions` does); `docs/design/w4/backlog-w5.md:9` is marked done with the SHA. `tools/w4_regions.smesh:11-13` (comment about the old seam): the census does not hash `.smesh` bytes (`tools/census/census.py` hashes only `tools/conformance/fixtures/*.smesh` and emitted files), so the comment is fixed, then the census is re-run and `cargo test -p sm-cli --test milestone_w4_regions` is run (its `PINS` raw digests are not census rows, so the census re-run alone does not cover them); if any row or pin moves, the edit is reverted and listed in the backlog instead.
- **Not hardened:** the `fix_face` seam-unroll near-tie (judged unnecessary once the centre is clean, C12); recorded in the backlog.

### 3.3 W5-0.3 CI-PRINT (from `drafts/hardening.md` §H5-ROOT item 2)

`drafts/hardening.md` §H5-ROOT item 2 and its acceptance, done by the orchestrator (CI files are root files). Plan delta: it is a W5-0 step, not an a1 task, so that W5-0.4's PR shows the Linux x86_64 values. Print only, not a gate (W5 OR-c).

### 3.4 W5-0.4 TRIG (ACR-FMATH; W5 OR-b)

- **Source:** `int/trig.md`. Code: scratch commit `0f6bec5` on `w5/W5-0-TRIG-1`, re-done on top of W5-0.3 as one commit.
- **Scope:** new leaf crate `crates/sm-fmath` (`libm = "=0.2.16"`, the W4 OR-k pin) with the `f64` trait `FMath` (`fm_sin`, `fm_cos`, ... ; the `fm_` prefix is needed because an inherent `f64::sin` wins method resolution); 168 hash-reachable call sites in 23 crates routed (`int/trig.md`, table); `sm-geom-api::fmath` becomes a `pub(crate)` re-export (same bits). Ray tracer runtime, bench and view code (`sm-rt`, `sm-rt-api` `tracker.rs`, `sm-rt-bench`, `sm-tess`, `sm-testkit`) is not routed and gets a crate-level `allow` with a comment (in `sm-rt-api` and `sm-testkit` that is a frozen-crate edit, part of this ACR).
- **Clippy mechanism** (from `drafts/hardening.md` §H5-CLIPPY, kept): the root `[workspace.lints.clippy] all = warn` (`Cargo.toml:23`) already enables `disallowed_methods`, and `tools/ci.sh:25` runs `--all-targets -D warnings`, so a bare `clippy.toml` would fail on the 632 hits in test code (`int/trig.md`). So: root `clippy.toml` with `disallowed-methods` (list in `int/trig.md`); `disallowed_methods = "allow"` under `[workspace.lints.clippy]`; and a separate CI line `cargo clippy --workspace --lib --bins --all-features -- -D clippy::disallowed_methods`, which turns the ban on for library and binary code only.
- **ACR:** the routing edits frozen crates (`sm-geom-api`, `sm-topo-api`, `sm-model-api`, `sm-scheme-api`, and the `allow` lines in `sm-rt-api`, `sm-testkit`), so it is an orchestrator ACR, like W4 OR-k.
- **Which rows move.** `int/trig.md` measured the census, `tools/platform/hashes.sh` and `milestone_w4_regions`, not a full workspace test run; the moves below are the only ones **measured**:
  - census: **0 of 533 keys** (`census.sh --no-linux --compare`, twice); `tools/platform/hashes.sh`: all 1040 lines (the 108 pinned ones included) equal on macOS arm64 and Linux arm64. **No W2, W3a, W3b, W3c or W4 identity row moves.**
  - raw export digests of `milestone_w4_regions` (not census rows; the `PINS` table in `crates/sm-cli/tests/milestone_w4_regions.rs`): macOS arm64 `lattice.smsh` `e46968ca...` -> `d12fee2472064df8296c1a19eef397648689363ad09bc0c4639b54c3d41eefef`, `lattice.smrt` `ef6ae53d...` -> `3e32978c0235d46d436e4a58abc581acad06483e0b05d941ee59864df6d4868b` (Linux arm64 gives the same new values). Linux x86_64 (`acaa5d69...`, `b9fc35eb...`) is **not measured**; the CI run of this step's PR measures it.
  - **Not yet measured:** other raw byte pins outside the census, for example the macOS-only `pin.smsh`/`pin.smrt` digests of the W3c pin in `crates/sm-server/tests/regions_split.rs:366-368` (W4 OR-f). This step's acceptance is a full `cargo test --workspace -- --include-ignored` on macOS (so the ignored legs and the macOS-only W3c pin at `regions_split.rs:366-368` run; any ignored test skipped for time is listed by name) plus `tools/ci.sh` and GitHub CI green; every raw digest that moves is listed with old -> new. A moved pin of a W2-W3c object (such as that W3c pin) comes back to the user before it is re-blessed (W5 OR-b; hold rule in 3.1).
  - If the x86_64 values equal the new arm64 ones, `PINS` collapses to one entry for all platforms (the backlog's root item). If they differ, the per-os entries stay with the new values.
  - **If CI shows any `expected.txt` row moving on Linux x86_64** (a W2-W3c row or any other), the step stops and goes to the user; nothing is re-blessed without that answer (hold rule in 3.1).
  - The `w4_poly` counts that TR-MEASURE and TR-INT pin (9056 of 113300 non-Delaunay faces, 8833 outside circumcentres) were measured at `673fd1b`, before this step; TR-INT re-measures them on the W5 base and pins the measured values.
- **Plan delta:** this supersedes `drafts/hardening.md` §H5-TRIG-ROUTE (Phase 1, four per-crate workers, "does not gate fmt") and §H5-CLIPPY: routing is one orchestrator commit before fmt, because the measurement found no census row moves and splitting it would only multiply conflicts. The per-crate `#![deny(clippy::disallowed_methods)]` lines of H5-CLIPPY are replaced by the workspace CI line above.
- **Cost:** libm is about 1.1x to 1.7x slower per call than the platform libm (`docs/design/w4/int/c12.md`), not measured on the meshers. W5-INT reports the W4 milestone times before and after (section 5 item 3).

### 3.5 W5-0.5 ACR-W5-TEXT

`drafts/hardening.md` §ACR-W5-TEXT, unchanged (sm-scheme-api `face_normal` text; sm-topo-api doc line; sm-protocol `ExportFormat::ALL` and `from_name`). Hash impact none.

### 3.6 W5-0.6 FMT (W5 OR-a)

`drafts/hardening.md` §H5-FMT with the style of W5 OR-a (`max_width = 140`, `use_small_heuristics = "Max"`). One formatting-only commit over the whole tree (including the frozen crates), `rustfmt.toml`, `cargo fmt --all -- --check` as the first command of `tools/ci.sh`, the commit in `.git-blame-ignore-revs`. Acceptance as in the draft, compared against `docs/design/w4/census-base.txt`. Plan delta: `drafts/intake.md` §INT-HARDEN (`cargo fmt -p sm-boolean`) is void; the global fmt covers it.

### 3.7 W5-0.7 CENSUS base

`tools/census/census.sh > docs/design/w5/census-base.txt` at the W5-0.6 commit on macOS arm64, with the Linux rows from that commit's CI run (W4-0.1 method). No census row is re-blessed in W5-0 (E3 moved 0 keys, TRIG moved 0 keys; the `w4_regions` raw digests are not census rows), so the file must equal `docs/design/w4/census-base.txt` value for value except header lines; any other difference stops 0.7. The only exception is the 3.1 hold rule: if TRIG lands after the sub-waves start, the base is re-taken then, with a `# note:` line that lists every moved row. **Plan delta:** every draft's `--compare` target ("the W5 census base taken at `673fd1b`", "`docs/design/w4/census-base.txt` (or its W5 successor)") is `docs/design/w5/census-base.txt`.

### 3.8 Contract changes

- In W5-0: ACR-FMATH (0.4), ACR-W5-TEXT (0.5), fmt of frozen crates (0.6).
- No other ACR is expected by any draft: tet-scheme options are scheme JSON params, op params belong to their crates, sweep tags use `MeshBuilder::add_tag`, new import keys belong to sm-csgbrep and sm-cadio. A worker that finds otherwise returns `blocked_on_api`.
- On demand: INT-MODELXML adds a reader entry to the sm-csgio core (frozen after merge, `DESIGN.md:3-4`): the orchestrator reviews it as an ACR at merge (it adds no IR type). INT-HTGR would add an IR type; it is not scheduled (W5 OR-o).
- On demand: W5-TR-SWEEP may return `blocked_on_api` for an optional `.smsh` header field that carries the sweep directions (section 4.2, E4 d); that is a format decision for the user.

---

## 4. Tasks

Each row cites its draft task; the draft's Scope, Acceptance and Hash impact apply, with the plan deltas written here. Plan-added tasks are specified here.

### 4.1 W5a1 (in parallel, after W5-0.7)

| Task | Source | Depends | Plan deltas |
|---|---|---|---|
| W5-TR-PROBE | `drafts/transport.md` §W5-TR-PROBE | none | Report only; feeds TR-INT leg A, TR-ORTHO and the TR-PINHEX trigger (can the OpenMC `pin` deck be meshed all-hex/polar with VOLFIT accepted?). |
| W5-TR-MEASURE | §W5-TR-MEASURE | none | none |
| W5-TR-CONFORM-A | §W5-TR-CONFORM-A | none | Item 4(b) runs in TR-INT. |
| W5-TR-VOLTET | §W5-TR-VOLTET | none | Plan delta (W5 OR-f): mesh grade in `sm-mesher`, as drafted. |
| W5-TR-TESS | §W5-TR-TESS | none | Plan delta (W5 OR-f): display grade `match_volume` in `sm-tess`, as drafted. |
| W5-SEAM-VOLFIT (plan-added) | `drafts/hardening.md` §H5-SEAM acceptance 1-3 and 5 | W5-0.2 | See below. |
| INT-MODELXML | `drafts/intake.md` §INT-MODELXML | none | First step: citation check (all INT tasks). |
| INT-TOOLS-WIRE | §INT-TOOLS-WIRE | none | Acceptance 3: the `ex-sphere_with_shielded_pocket` row moves to INT-CODES (it needs the INT-MODELXML fixture); the other nine decks stay here. `fixtures_probe.rs` `EXPECTED` is a fixed list of 20 names (it does not enumerate the fixture dir), so INT-MODELXML's new `ex_*` dirs do not break it; rows for `ex_*` decks are added by INT-CODES. Also fix the stale `SEAM_TURN` comment in `partition.rs:247-262` (comment only; the constant stays, intake D2). |
| INT-CYL-PATCH | §INT-CYL-PATCH | none | none |
| INT-DEFEATURE | §INT-DEFEATURE | none | File-level owner (section 1), so it runs beside CYL-PATCH. Plan delta (W5 OR-q): a new op `model.defeature` in `sm-boolean` (virtual collapse), as drafted. |
| INT-STEP-SEW | §INT-STEP-SEW | none | Plan delta (W5 OR-n): sewing on in `repair: tolerant`. |
| W5-SIZE-THIN (plan-added) | intake scout rank 1 | none | See below. Opt-in only (W5 OR-j). |
| W5-MESH-PAVE (plan-added) | intake scout, defect list | none | See below. |
| W5-MESH-TRI (plan-added) | intake scout defects (split from W5-MESH-TET) | none | See below. |
| H5-MESHIO | `drafts/hardening.md` §H5-MESHIO | none | none |
| H5-MODIFY | §H5-MODIFY | none | none |
| H5-SCHEMES-SWEEP | §H5-SCHEMES items (1) and (3) | none | Split from H5-SCHEMES; item (2) (sm-scheme-tet) is H5-SCHEMES-TET in a2, after CONFORM-A. |
| H5-MODEL | §H5-MODEL | none | Plan delta (W5 OR-u): error class `Invalid`. |
| H5-SERVER | §H5-SERVER items 1-3 | W5-0.5 (item 3) | Item 4 is H5-SERVER-4 (b). |
| H5-RT | §H5-RT | none | none |
| H5-RTBENCH | §H5-RTBENCH | none | none |
| H5-ROOT | §H5-ROOT items 1, 3, 4, 5, 6 | none | Item 2 moved to W5-0.3. |

**W5-SEAM-VOLFIT (plan-added; S; `crates/sm-mesher/tests/seam_volfit.rs`).** The mesh-level proof of E3 that W5-0.2 did not give. Spec and acceptance: `drafts/hardening.md` §H5-SEAM acceptance 1, 2, 3 and 5 (S in {1, 2, 4, 6, 8}, n = 48, `angle0 = 0`, body not rotated; and `angle0` in {0.3, pi/7} with the body rotated), with the reviewer's correction to the recipe: `mesh.size(targets: all volumes, size: 0.3)` before the per-arc `mesh.intervals`, then `mesh.auto(strategy: "hex_only")`, then `mesh.run(targets: all volumes)`. Item 3 (VOLFIT: every region `pi r^2 h / (3S)` to 1e-12 relative) is the E3 claim. Old-seam check: copy the new test file onto a detached checkout of `673fd1b` (not committed; no `sm-boolean` edit), run it, and report pass or fail per item and per S. Item 1 must fail for every S >= 2. If item 3 passes on the old seam for some S, report that S: item 3 is then not the E3 proof for it. Also run H5-SEAM acceptance 6 (two runs and 1 thread vs default give equal state hashes), and acceptance 4 if `0ae1533` does not already contain it. Hash impact none (new test file). If a case fails at the fixed seam, stop and report: that is an E3 defect for sm-boolean.

**W5-SIZE-THIN (plan-added; M; `sm-sizing`).** Scout rank 1: 44 inputs import cleanly and then fail the default-size tet-to-poly chain (25 surface min-angle failures, 9 "loop < 3 nodes", 5 coincident points, 3 apex/pole, 2 zero-length boundary); curvature sizing rescues 9. The worst case is the fuel-clad gap annulus of `openmc-pin` (`Face#18`, 0.018 wide; `fx-pin` passes at size 0.08 and fails at 0.1). Neither draft owns this (intake hands it to the transport theme, which has no task), and it gates intake milestone tier M2 beyond the minimum set. Step 1 (report, no code): for the 44 inputs, record which failure a thickness-aware size (local size no larger than a fraction of the face's narrowest width) would avoid, by running the existing `mesh.size` at the face's measured width; name the threshold. Step 2: an opt-in function `"thickness"` (curvature plus a cap of `width / k` from the face's narrowest width), added to the `size_field_geo` match and to `build` in `curvature.rs`, and accepted as `of.name` by the `grade` wrapper. It is used through `mesh.default_size(function: "thickness", params: {...})` or `mesh.size`. Acceptance in `sm-sizing` (analytic, stub views): the width of a planar annulus face equals `r_out - r_in` to 1e-12 (the gap cap 0.418 - 0.4 = 0.018); the width of a w x L rectangle equals `min(w, L)`; the field on such a face is `<= width / k` and never above the curvature field it is combined with; it equals the curvature field on faces wider than `h_max * k` (local only). End-to-end acceptance in `crates/sm-mesher/tests/size_thin.rs` (through `sm_server::standard_with`): the committed `ref_pin_h2` deck (`crates/sm-csgio/tests/fixtures/openmc/ref_pin_h2`, gap 0.4 to 0.418, which fails at the scout's curvature sizing with 4.149 degrees) runs tet `mesh.auto` + `mesh.run` + `mesh.to_poly` + `mesh.validate` with the opt-in function. Cell count and debug time are reported. Census shows 0 differing keys (opt-in). Determinism. Neither file edits `tests/common/`. Step 1 runs the in-repo inputs of the 44 and the corpus inputs when `SM_REFCORPUS_DIR` is set, with the scout's 240 s cap. The default is W5 OR-j (Q-11), not this task. **Plan delta** (W5 OR-j): this replaces the draft-era registration line in `crates/sm-server/src/standard.rs`; `standard.rs:187` already wires `size_field_geo`, and the new name dispatches inside `sm_sizing::size_field_geo` (`crates/sm-sizing/src/curvature.rs:64`, `build` at `:81`, wrapper whitelist `:89`).

**W5-MESH-PAVE (plan-added; S/M; `sm-scheme-pave`).** Intake scout defect: `pave` fails with "no perfect matching: 52 triangles left unmatched" on the clean `step-clean-grid-spacer` at default size. Step 1: commit two repros in `sm-scheme-pave` as kernel inputs (boundary loops and size). (1) The failing face of `step-clean-grid-spacer` (a plate with 3x3 round holes; it exists only in the refcorpus and is built by FreeCAD), with its loops dumped once by the release CLI. (2) The gap annulus of the committed `pin` fixture at size 0.3 (`crates/sm-csgbrep/tests/mesh_roundtrip.rs:60-62`). Step 2: fix in the kernel. Acceptance (it fails today): for each repro with an even total of boundary segments, the output is all-quad, every quad has positive area (exact orient2d), the quad areas sum to the face area (shoelace: outer loop minus holes) to 1e-12 relative, and `V - E + F = 1 - holes`. A repro with an odd total gets a new typed parity error that names the face and the count. `NoPerfectMatching` is not an acceptable end state. Hash rule: the new path runs only where the old one returned `NoPerfectMatching`, so every face that paves today is byte-identical (census 0 differing, `flat_golden` and conformance rows included); a moved row stops the task (C3). Determinism.

**W5-MESH-TRI (plan-added; M; `sm-scheme-tri`).** Repros as surface inputs: `sm-testkit` cone r2 h3, sphere r3, torus R5 r1, and the frustum r2 r1 h3. Acceptance: the sphere r = 3 and the cone r = 2, h = 3 surfaces triangulate. Every node lies on the surface to 1e-12, the apex or pole is a single node, the min angle is >= 12 degrees, and the area is within the chord-height bound of `4 pi r^2` (sphere) or `pi r sqrt(r^2 + h^2)` (cone lateral face). The frustum (no apex inside its face) is never refused as pole/apex, and meshes with area `pi (r1 + r2) sqrt(h^2 + (r2 - r1)^2)` within the chord bound. The torus at default size meshes, or gets a typed error naming the face and a size remedy, not `boundary has zero length`. Hash rule: new code paths only where the old code returned those errors; census 0 differing (C3). Determinism. (Why a separate task: the pole/apex and zero-length refusals are in `sm-scheme-tri`, `crates/sm-scheme-tri/src/chart.rs:855` Unsupported pole/apex, `:267` boundary zero length, `:336` pole loop < 3 nodes; no other W5 task owns that crate.)

### 4.2 W5a2

| Task | Source | Depends | Plan deltas |
|---|---|---|---|
| W5-TR-CONFORM-B | `drafts/transport.md` §W5-TR-CONFORM-B | TR-MEASURE, TR-CONFORM-A | The CONFORM-C contingency (draft bullet and Risk 1) is scheduled in a3 (row in section 1), so INT leg B waits for it only if it triggers. Plan delta (E4, W5 OR-d): CONFORM is the E4 transport mesh for single volumes. Acceptance 6 (pin deck at facet size 0.02, where the scout's uniform 0.02 timed out at 250 s) runs under a cap of 2e6 tets or 600 s release; if the cap is hit, the result is recorded as "not reached". It informs W6 only (W5 OR-d). If the first step finds that the point field does not combine (min) with the user's sizing, the `sm-sizing` follow-up goes in a3, after W5-SIZE-THIN (which owns `sm-sizing` in a1); the orchestrator opens it in that slot (section 1, `sm-sizing` chain). |
| W5-TR-SWEEP | §W5-TR-SWEEP | TR-MEASURE (crate order) | Output format per W5 OR-g. E4 (d) delta: `.smsh` tag rows are only `{name, target, array}` (SMSH_FORMAT.md section 2.4), and draft D4 records the directions only in the op report, so the file alone cannot say which direction `k` is. Rule: `k` is the position in the op's `directions` list (or in the documented table order for `quadrature`), stated in rustdoc and in the op help. First step: check whether the direction list can travel in the `.smsh` without a format change. If it cannot, return `blocked_on_api` with an `api_change_request` for an optional header field (a minor bump per SMSH_FORMAT.md section 5, a format decision for the user). `sweep.scc.<k>` is a size and cannot tell apart two SCCs of equal size and level, so also write `sweep.sccid.<k>` (the smallest cell index in the component): the consumer can then break each cycle without recomputing SCCs. Acceptance 4 and 6 cover the new column. |
| W5-TR-ORTHO | §W5-TR-ORTHO | TR-PROBE | Runs (W5 OR-i), one worker. Kill criterion as drafted; if it ships, it must also keep max non-orthogonality <= 30 degrees and every cell convex (E4). E4 already accepts 28 degrees, so it gives its a2 slot to TR-PINHEX if that triggers. |
| W5-TR-PINHEX (contingency) | plan-added | TR-PROBE | Runs only if PROBE cannot mesh the OpenMC `pin` deck all-hex/polar with VOLFIT accepted (`volfit.rs:383`). Scope: the scheme or VOLFIT defect PROBE names. Acceptance: TR-INT leg A items 1 and 2 on the pin deck (every cell convex to 1e-12, every region volume = closed form to 1e-12), max non-orthogonality <= 30 degrees, existing ogrid/polar/VOLFIT rows unchanged (opt-in or failure-path only; C3). In `sm-scheme-ogrid` it takes TR-ORTHO's a2 slot and TR-ORTHO moves to a3. In `sm-mesher` it runs after TR-CONFORM-B and before H5-MESHER. Why: the convex pin mesh is the core E4 deliverable and had no build task (PROBE only reports, and `crates/sm-csgbrep/tests/mesh_roundtrip.rs:60-62` records `mesh.auto` failing on this deck's 0.02 gap annulus). |
| INT-BOUNDS | `drafts/intake.md` §INT-BOUNDS | INT-TOOLS-WIRE, INT-MODELXML | Plan delta (W5 OR-m): `bounds_z` is required; the error names the unbounded axis. |
| INT-KERNEL-REPRO | §INT-KERNEL-REPRO | INT-CYL-PATCH | none |
| H5-SCHEMES-TET | `drafts/hardening.md` §H5-SCHEMES item (2) | TR-CONFORM-A | none |
| H5-LANG | §H5-LANG | H5-SERVER | none |

### 4.3 W5a3

| Task | Source | Depends | Plan deltas |
|---|---|---|---|
| W5-TR-HTET, then W5-TR-HTET-TEST | `drafts/transport.md` §W5-TR-HTET | TR-SWEEP (crate order); TEST after HTET | Merges `drafts/hardening.md` §H5-POLY-CLOSURE: acceptance is the union (the draft's 1-5, plus H5-POLY-CLOSURE's unit cube with a half-split and two other diagonal patterns, volumes to 1e-12, each face referenced exactly once by its two cells). |
| W5-MESH-STAR (plan-added) | intake scout defect | TR-HTET | `mesh.to_poly` refuses the valid tet mesh of `fx-quadric_cyl` ("dual cell not star-shaped", 4 cells). Step 1: write the curvature-sized tet mesh of `fx-quadric_cyl` (`crates/sm-csgio/tests/fixtures/openmc/quadric_cyl`, the scout's sizing) to a committed `.smsh` under `crates/sm-poly/tests/data/` with the release CLI at the W5 base (`sm-poly` has `sm-meshio` as a dev-dependency). Find out whether the tet mesh or the dual is at fault: record the 4 cells and the tets around each. Acceptance (it fails today): on that fixture `to_poly` succeeds, `validate` is empty, and the total and per-region poly volumes equal the tet volumes to 1e-12. If step 1 proves the tet mesh is at fault, the fix moves to W5-MESH-TET (`sm-scheme-tet`), and this task commits only a new typed `PolyError` variant naming that cause, asserted on the fixture. Hash rule: the change acts only on cells the current wedge repair leaves unrepaired; `poly` census keys and `platform\|w4_poly.*` stay unchanged (C3). Under E4 the barycentric dual is not a transport mesh, so this task serves intake M2 only. |
| W5-TR-SHAPES | §W5-TR-SHAPES | TR-HTET | Not run (W5 OR-h); W6 on request. |
| W5-TR-CONFORM-C | §W5-TR-CONFORM-B "Contingency" | CONFORM-B returns `blocked` with interior encroachers > 0 | Contingency only. |
| INT-CUT-ORDER, then INT-HEX-PERF | §INT-CUT-ORDER, §INT-HEX-PERF | INT-CYL-PATCH probe verdict; INT-BOUNDS | CUT-ORDER only if the probe says so; a moved import hash stops it (C3). |
| INT-ARRANGE-LOOPS | §INT-ARRANGE-LOOPS | INT-KERNEL-REPRO (crate order), INT-MODELXML | Built here (W5 OR-p). |
| H5-MESHER | `drafts/hardening.md` §H5-MESHER | TR-CONFORM-B (crate order) | Plan delta (W5 OR-t): a diagnostic. |
| H5-CLI | §H5-CLI | H5-LANG | `milestone_w4_poly.rs` is edited here (items 4, 6) and later by TR-INT (one assert): serial, H5-CLI first. Plan delta: item 4's bare `OR-j (docs/design/w4/rulings.md:42)` is W4 OR-j. |

### 4.4 W5b

| Task | Source | Depends | Plan deltas |
|---|---|---|---|
| INT-HEX-SLAB, then INT-CODES | `drafts/intake.md` §INT-HEX-SLAB, §INT-CODES | INT-ARRANGE-LOOPS, INT-HEX-PERF; CODES after every INT task it lists | CODES also takes the `ex-sphere_with_shielded_pocket` row of INT-TOOLS-WIRE acceptance 3, and the code rename to `csg.too_large` (W5 OR-r). |
| W5-MESH-TET (plan-added) | intake scout defects | TR-CONFORM-C or H5-SCHEMES-TET (crate order) | Plan delta (split: the tri refusals are W5-MESH-TRI). Non-manifold surface on `step-dirty-small-hole` under curvature sizing. Step 1: commit that surface (points and triangles, dumped by the release CLI) as a `SurfaceInput` fixture and name its producer (tri scheme or surface assembly in sm-mesher). Acceptance: `TetError::NonManifold` reaches the op as a typed geometry refusal naming the face, not `Internal` (intake D1); the producer's defect is handed to its owner (MESH-TRI if open, else the backlog with the fixture). Existing tet rows unchanged. |
| H5-SERVER-4 | `drafts/hardening.md` §H5-SERVER item 4 | H5-MESHER | none |

Not scheduled: INT-HTGR (W5 OR-o: typed refusals in W5, task deferred).

---

## 5. W5-INT. Integration and milestones

Integration agent after the W5b merges; tasks not merged are listed as carried. Owner micro-tasks for any crate edit. TR-INT and INT-MILESTONE both add files to `crates/sm-cli/tests/`: any `crates/sm-cli/Cargo.toml` dev-dependency they need is one integration-agent commit, not two parallel edits.

1. **Transport milestone** (W5-TR-INT): `drafts/transport.md` §W5-TR-INT, legs A, B, C, with these plan deltas: leg C check (2) reads "...and every cell of an SCC has the SCC's level (longest-path levels on the condensation); (3) ..." (stray punctuation removed); leg C on leg B also reports, without asserting, whether any SCC of size >= 2 has only cells with no wall node (review suggestion: shows whether cycles on the circumcentric cylinder are only at the wall); the 9056 / 8833 `w4_poly` re-measure is taken on the W5 base (after W5-0.4) and pinned as measured; leg B waits for CONFORM-C only if it ran; the census compare is against `docs/design/w5/census-base.txt`. Under W5 OR-d and E4, the pin and lattice are hex/polar, not circumcentric: the report says so plainly. **E4 plan deltas.** (i) Legs A and B, checked on the decoded `.smsh`: the `geometry_cache` hashes equal the exported mesh's hashes. For every cell, `|sum_f s_f gc_face_area_f| <= 1e-12 * sum_f |gc_face_area_f|` (closure, E4 c). `gc_cell_volume` equals `1/3 sum_f s_f ((gc_face_apex_f - gc_cell_centroid) . gc_face_area_f)` to 1e-12 relative (the fan rule, SMSH_FORMAT.md section 3.2). The per-region sums of `gc_cell_volume` equal leg A item 2's closed forms to 1e-12. (ii) Leg A item 4 also asserts maximum non-orthogonality <= 30 degrees on every leg A case (E4 b). (iii) Leg C exports leg A's `mesh.sweep_order` output `Mesh#`, not the untagged mesh, to `.smsh`, and asserts that the decoded `sweep.*` columns equal the in-memory ones and that `k` maps to its direction by TR-SWEEP's rule (section 4.2). (iv) The leg A item 2 fallback ("asserts the inscribed bound instead") is a milestone miss, not a pass: the report says "transport milestone not met" and W5-TR-PINHEX runs. (v) Leg B: count the reflex edges of the cylinder's wall triangulation exactly (exact orient3d, threshold 180 degrees, not MEASURE's 185). If the count is 0, assert `convex_cells = cells`. If it is > 0, report the count as a CONFORM-B finding (the surface needs edge flips toward convex) and do not assert. On the STEP pin and the L-prism, count the non-convex wall cells and state that this output is not an E4 transport mesh (W5 OR-e). **Leg C on large legs.** Leg C's brute force on every S4 direction of the circumcentric STEP pin: transitive closure is limited to meshes of 200 cells or fewer (TR-SWEEP acceptance 3); larger legs use an independent SCC (Kosaraju) inside the 300 s budget.
2. **Intake milestone** (INT-MILESTONE): `drafts/intake.md` §INT-MILESTONE. Targets: M1 at least 12 of 14 corpus OpenMC decks import (one fewer per refused probe, as in the intake draft), all 11 STEP, all 9 `model.xml` exports imported or refused with a documented non-parse code; M2 the minimum set of 10 models; every refusal code in an `ERRORS.md`; `csg.kernel` or `Internal` only with a linked open task id. Plan delta: M2 rows beyond the minimum set are promoted from "printed" to "asserted" for each input W5-SIZE-THIN step 1 named, when run with the opt-in sizing. **Hosts (items 1 and 2):** the STEP pin (leg B) and the corpus M1/M2 rows need `SM_REFCORPUS_DIR`, and CI asserts only the committed subset. The W5-INT report states which legs ran on which host, and a milestone counts as met only when its corpus legs were run locally and recorded.
3. **Measurements in the report:** MEASURE's new fields on the `w4_poly` mesh (at `673fd1b`: 9056 of 113300 non-Delaunay faces, 8833 outside circumcentres; re-measured after W5-0.4); CONFORM-B acceptance 6 (pin deck at gap-scale facets); the post-CONFORM residual and whether it is reflex-bound (recorded as evidence only; under E4 VORO-CLIP is not needed unless the evidence is new); wall times of the W4 milestones (`w4_poly`, `w4_regions`, `w4_pin`) at `673fd1b` and at the W5 base, on the same machine and profile (the W5 milestones have no "before").
4. **Census:** `tools/census/census.sh --compare docs/design/w5/census-base.txt`; every difference must be a new row or a re-bless listed in section 7; anything else stops integration and goes to the user.
5. **Goldens:** only catalog goldens gaining new ops or options (W4 OR-e), changed descriptions (W4 OR-g), the sm-py `ops.pyi` regenerated once, and new pins; each diff listed.
6. **CI:** GitHub CI green on the INT PR (gate, python job, fmt, clippy ban) as well as `tools/ci.sh` locally.
7. **PARITY.md:** tick a row only with a test name.
8. **Report** `docs/design/w5/w5-report.md`: deviations, census, platform table, both milestones, the rulings E1-E4 and W5 OR-a..OR-u as applied, carried tasks with triggers, and the decisions for W6 (circumcentric default, Delaunay default, default sizing; any new evidence for VORO-CLIP, RVD or POWER under E4).

---

## 6. Dependencies

```
W5-0: 0.1 rulings → 0.2 seam → 0.3 CI print → 0.4 trig (W5 OR-b; hold rule 3.1) → 0.5 ACR text → 0.6 fmt (W5 OR-a) → 0.7 census base
 ├─ a1: TR-PROBE ∥ TR-MEASURE ∥ TR-CONFORM-A ∥ TR-VOLTET ∥ SEAM-VOLFIT ∥ TR-TESS
 │      ∥ INT-MODELXML ∥ INT-TOOLS-WIRE ∥ INT-CYL-PATCH ∥ INT-DEFEATURE ∥ INT-STEP-SEW ∥ SIZE-THIN ∥ MESH-PAVE ∥ MESH-TRI
 │      ∥ H5-MESHIO ∥ H5-MODIFY ∥ H5-SCHEMES-SWEEP ∥ H5-MODEL ∥ H5-SERVER ∥ H5-RT ∥ H5-RTBENCH ∥ H5-ROOT
 ├─ a2: TR-CONFORM-B (MEASURE, CONFORM-A) ; TR-SWEEP (MEASURE) ; TR-ORTHO (PROBE) ; TR-PINHEX (PROBE, if triggered; in ogrid it takes ORTHO's slot, in sm-mesher it runs after CONFORM-B)
 │      INT-BOUNDS (TOOLS-WIRE, MODELXML) ; INT-KERNEL-REPRO (CYL-PATCH) ; H5-SCHEMES-TET (CONFORM-A) ; H5-LANG (H5-SERVER)
 ├─ a3: TR-HTET → TR-HTET-TEST, MESH-STAR ; TR-CONFORM-C (if CONFORM-B blocked) ; TR-ORTHO (if PINHEX took a2)
 │      INT-CUT-ORDER (probe) → INT-HEX-PERF (BOUNDS) ; INT-ARRANGE-LOOPS (KERNEL-REPRO, MODELXML; W5 OR-p)
 │      H5-MESHER (CONFORM-B[, TR-PINHEX in sm-mesher]) ; H5-CLI (H5-LANG) ; sm-sizing follow-up (SIZE-THIN; only if CONFORM-B asks)
 ├─ b:  INT-HEX-SLAB (ARRANGE-LOOPS, HEX-PERF) → INT-CODES (all INT tasks) ; MESH-TET (MESH-TRI for the handoff) ; H5-SERVER-4 (H5-MESHER)
 └─ INT: TR-INT (PROBE, MEASURE, CONFORM-A/B[/C], VOLTET, SWEEP, TR-PINHEX (PROBE, if triggered)) ; INT-MILESTONE (TOOLS-WIRE, CYL-PATCH, BOUNDS,
         MODELXML, STEP-SEW, DEFEATURE, CODES; SIZE-THIN for M2 promotion)
```

Links that are easy to miss: INT-MODELXML is the home of every new OpenMC fixture (`ex_*`, `slab_hex7`); a hex deck must not go under `crates/sm-csgio/tests/fixtures/openmc/` (it would panic `content_hash_golden.rs` and the census probe, `drafts/intake.md` §INT-MODELXML). TR-VOLTET is not claimed to compose with CONFORM (`drafts/transport.md` Risk 10); TR-INT leg B1 (ii) reports it. INT-TOOLS-WIRE makes cone, sphere and torus decks reach the tri scheme's apex/pole refusal (MESH-TRI). Each sub-wave merges only with GitHub CI green.

---

## 7. Hash census and merge rules

- **Population.** `docs/design/w5/census-base.txt` (W5-0.7): the 533 keys of the W4 census at the W5-0.6 commit (108 `expected.txt` rows and the file's sha256, `w3c_pin`, `submap_graded`, `p0_rows`, `flat_golden` per os-arch, `rtbench`, `export`, `dagmc`, `poly`, `conformance`, `csgio`, `golden-reviewed`). C3 applies: any move not listed below stops the task and goes to the user; no worker re-blesses.
- **Planned moves.** Only W5-0.4 (W5 OR-b): the raw `w4_regions` digests in `milestone_w4_regions.rs` `PINS` (not census rows) are the only move measured so far; W5-0.4 runs the whole workspace and lists any other raw digest that moves, and a moved W2-W3c pin goes to the user. The seam fix (E3) moved nothing (measured). Nothing else is planned to move.
- **Named test-expectation changes** (not hash moves; each listed by its worker with old -> new): INT-TOOLS-WIRE (`crates/sm-csgbrep/tests/import.rs:204`, seven `fixtures_probe.rs` `EXPECTED` rows), INT-STEP-SEW (the `repair: tolerant` result of `step-dirty-tol-edge`; no census row), TR-HTET-TEST (the `known_limit_` test becomes positive), H5-MODEL (the pinned text at `vt_tidy.rs:224`), INT-CODES/W5 OR-r (`csg.invalid` -> `csg.too_large` in sm-csgbrep only; the census row that pins the sm-csgio `outer_structured` error text, `docs/design/w4/census-base.txt:35`, stays unchanged).
- **Allowed new rows:** `csgio|content_hash.ex_*` and `csgio|oracle.ex_*.sha256` (INT-MODELXML); the `tools.standard.txt` golden-reviewed row (new ops and options: `mesh.sweep_order`, `model.defeature`, the `"thickness"` sizing function), re-blessed once by the combine (W4 OR-e); `ops.pyi` regenerated once; new milestone pins for both W5 milestones (macOS arm64 and Linux CI).
- **Opt-in rule.** Every geometry-changing feature in W5 is opt-in: new op arguments are omitted from canonical params at their default, so a script that does not use them hashes as before. Exceptions only by a ruling: W5 OR-b (raw digests) and W5 OR-n (sewing default, which pins no row). Default changes (W5 OR-j) come only as one listed hash-moving commit that W5-INT proposes to the user.
- **Combine reports.** Every combine reports `census.sh --compare docs/design/w5/census-base.txt` (count and each differing key).
- **Merge rule.** A sub-wave and W5-INT merge only with GitHub CI green on the PR (gate, python job, fmt check, clippy ban) as well as the local `tools/ci.sh`. A red CI is recorded with its cause.

---

## 8. Not in the drafts, assigned here (nothing dropped)

| Item | Where |
|---|---|
| Default-size meshing of thin and curved features (intake scout rank 1) | W5-SIZE-THIN (opt-in); the default is W5 OR-j |
| Tet apex/pole/torus refusals; non-manifold surface on `step-dirty-small-hole` | W5-MESH-TRI (tri) + W5-MESH-TET (non-manifold) |
| `pave` matching failure on `step-clean-grid-spacer` | W5-MESH-PAVE |
| `to_poly` "not star-shaped" on `fx-quadric_cyl` | W5-MESH-STAR |
| Seam: mesh-level proof of E3 | W5-SEAM-VOLFIT |
| Seam review follow-ups (stale comments, body-seam limit, backlog line) | W5-0.2 |
| `H5-POLY-CLOSURE` (duplicate of TR-HTET) | merged into TR-HTET |
| Abaqus pyramids default (backlog) | closed by E2 (`error`) |
| Refcorpus MEASURE rows `openmc-pin-layered`, `openmc-assembly-17x17` | INT-MILESTONE recorded-sizing attempts (printed) |
| sm-cli has no sm-boolean dev-dependency | INT-MILESTONE (membership asserted in sm-csgbrep tests) |
| `build_hex` brick-cut deviation | recorded in INT-HEX-PERF's report (doc only) |
| W5-TR-PINHEX (contingency) | E4 pin transport mesh |
| sweep.sccid column | E4 (d) |

---

## 9. What moves to W6, and why

| Item | Reason |
|---|---|
| Instancing, lattice-scale size-field speed, parallel `refine_local`, BEAVRS end-to-end meshing, refcorpus `beavrs-assembly`, the `xl` bench tier | E1: full-core scale |
| OpenMC plugin, high order, boundary layers, region split for other exporters, Fluent `cell_types` (CHT) | E1: solver coupling |
| VORO-CLIP | E4: not needed (bounded non-orthogonality; convexity is met by hex/polar and CONFORM); W6+ only on new evidence |
| POLY-RVD, POLY-POWER | E4: not needed; W6+ only on new evidence |
| W5-TR-SHAPES (shape tags for circumcentric duals) | W5 OR-h: face lists are enough; W6 on request |
| POLY-BULK (10^6-cell poly path) | full-core scale; no requirement yet |
| Gap-scale protected tets for thin multi-region pins; mirrored generators at reflex edges | W5 OR-d, W5 OR-e: measured in W5 (CONFORM-B acceptance 6), decided in W6 |
| VOLTET for general B-rep faces (Newton on volumes) | coaxial cylinders and spheres cover the pin geometry (`drafts/transport.md` D3) |
| True many-to-one sweep (W4 D10 said W5) | not needed by either W5 milestone; E1 limits W5 to the two themes |
| Importing other mesh formats into `.smsh` (W4 D2) | no input need found by the intake scout |
| STL, IGES, `<dagmc_universe>`, ellipsoid/paraboloid/hyperboloid faces | W5 OR-k, W5 OR-l: deferred with triggers (typed refusal for the quadrics) |
| Periodic boundaries and distributed material lists (INT-HTGR) | W5 OR-o: deferred; 1 of 23 decks |
| Periodic composites (V2b) | W5 OR-s (trigger: INT-DEFEATURE's `v2b_refusals` count) |
| Scale cap above 20000 flat cells | E1: full-core scale |
| GPU smoothing | W4 D10 trigger not fired |
| Tighter rays/s claim for W4-RT-TIDY | needs the idle x86_64 machine |

---

## 10. Answered

Every question of this section is answered in `rulings.md`: Q-4 by the user (E4), the others by orchestrator rulings W5 OR-a..OR-u (the user can veto any of them). Nothing is open and nothing blocks a start; the options and recommendations formerly written here are superseded, so a worker reads the ruling, not an old recommendation. The full question text is in git history (`a4da577:docs/design/w5/plan.md`).

Draft question map: transport Q1 -> Q-5, Q2 -> Q-7, Q3 -> Q-9, Q4 -> Q-8, Q5 -> Q-6, Q6 -> Q-10, Q7 -> Q-11; intake Q1 -> Q-13, Q2 -> Q-12, Q3 -> Q-14, Q4 -> Q-15, Q5 -> Q-16, Q6 -> Q-17, Q7 -> Q-18, Q8 -> Q-19, Q9 -> Q-20; hardening Q1 -> closed by the W5-0.2 measurement (no row moved), Q2 -> Q-2, Q3 -> Q-1, Q4 -> Q-21, Q5 -> Q-22, Q6 -> Q-3.

| Q | Topic | Answer |
|---|---|---|
| Q-1 | rustfmt style | answered: W5 OR-a (b) |
| Q-2 | portable transcendentals, `w4_regions` raw digests | answered: W5 OR-b (a) |
| Q-3 | CI hash printing | answered: W5 OR-c (a) print only |
| Q-4 | what the transport code needs from cells | answered by E4 |
| Q-5 | thin-gap multi-region pins as tets | answered: W5 OR-d (a) |
| Q-6 | cells at reflex region edges | answered: W5 OR-e (a) |
| Q-7 | where the volume-matched tessellation lives | answered: W5 OR-f (a) |
| Q-8 | sweep data format | answered: W5 OR-g (a), plus `sweep.sccid` (section 4.2) |
| Q-9 | shape tags for circumcentric duals | answered: W5 OR-h (a), TR-SHAPES not run |
| Q-10 | orthogonality of the moderator blocks | answered: W5 OR-i (b) |
| Q-11 | default-mesh moves | answered: W5 OR-j (a) |
| Q-12 | IGES, STL, `<dagmc_universe>` | answered: W5 OR-k (a) |
| Q-13 | ellipsoid, paraboloid, hyperboloid | answered: W5 OR-l (a) |
| Q-14 | decks with infinite z | answered: W5 OR-m (a) |
| Q-15 | STEP sewing default | answered: W5 OR-n (a) |
| Q-16 | `vtb-htgr-assembly` (INT-HTGR) | answered: W5 OR-o (a) |
| Q-17 | INT-ARRANGE-LOOPS scheduling | answered: W5 OR-p (a) |
| Q-18 | where defeaturing lives | answered: W5 OR-q (a) |
| Q-19 | flat-cell-cap code name | answered: W5 OR-r (a) |
| Q-20 | periodic composites (V2b) trigger | answered: W5 OR-s (a) |
| Q-21 | `grade: "off"` with a tet or tri scheme | answered: W5 OR-t (a) |
| Q-22 | error class for "undo the split first" | answered: W5 OR-u (a) |
