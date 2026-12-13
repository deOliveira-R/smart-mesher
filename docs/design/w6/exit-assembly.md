# W6-1 EXIT: what a real assembly mesh needs (scout, no fix)

Base `c6d3c9c5`. Question (ruling F6 item 5): the W6 theme "lattice decks mesh at assembly scale" needs an exit test (deck, size
setting, cell budget, time cap). The profile (`profile-lattice.md`) says that with the planner timeout removed the real
`openmc-assembly-17x17` is refused for 7.3e7 cells against the 2e7 budget. This document finds what a mesh needs and whether one can come out.

**Short answer: it can.** With the strategy `default` (all hex), the `thickness` size function and 10 axial intervals on the vertical edges,
the real 17x17 at full height (z = +-10) meshes to **1,708,710 hex cells**, `mesh.validate` clean, total volume 9176.328 (= 21.42^2 x 20),
in 161 to 201 CPU s. The three obstacles are not the ones the profile expected: they are the interval solver's component cap (a refusal
at N >= 11), the cell estimator that ignores user intervals (so the budget refuses a mesh that is 11x under budget), and the 12 degree
triangle gate (which rules out every tet or wedge route). All the successful 17x17 runs used an instrumented binary (section 1); the stock binary refuses.

## 0. What was run, and on what

- Machine: macOS arm64, 10 cores, shared with other agents the whole time: load average 170 to 830 (about 400 to 800 for most runs).
  Wall times are inflated and noisy; **user CPU seconds are the figure to read** and even those move by tens of percent with load (a 2.3 s and a
  20 s CPU for two runs of similar cell count, section 2 rows M1 and M6, are not a real 9x difference of work; row M9 is). 
- Binary: `cargo build --release -p sm-cli` at `c6d3c9c5`, `CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`, plus **uncommitted instrumentation, now reverted**
  (`exit-assembly/instrumentation.patch`, one edited line in each of `sm-scheme-api/src/geom.rs`, `sm-sizing/src/iia.rs`, `sm-mesher/src/config.rs`). `docs/design/w6/profile-lattice/instrumentation.patch` does not apply any more (it was cut against `d3f5e011`), so only its
  goal-tolerance line was redone. The four env vars:
  - `SM_PROF_GOAL_TOL` (default 1e-10): the tolerance in `geom::edge_size_goal`; used as 1e-4 in every run except row M9 (1e-10). Without it the 17x17 plan does not finish (profile).
  - `SM_PROF_IIA_CLASSES` (default 512), `SM_PROF_IIA_NODES` (default 400,000): `IiaSolver::default()` limits. Used as 1,000,000 classes in every 17x17 run that meshes.
  - `SM_PROF_MAX_CELLS` (default 2e7): the cell budget in `MesherConfig::new`. The script cannot set it (it is configuration). Used as 2e8 for the 17x17 meshes and as 1000 once, to read the plan's estimate.
- Scripts and drivers are in `exit-assembly/`: `mk.py` (writes a script: import, a size file, `mesh.auto`, a post file), `run.sh`/`go.sh`
  (run it with the release binary; `stagerun.py` records wall, user CPU, maxrss, prints), `post.txt` (`mesh.run`, `mesh.info`, `mesh.validate`, `mesh.quality` profile `openfoam`, CAD volumes),
  `post_volfit.txt` (same plus `mesh.preserve_volume` on the cylinder faces), `size_*.txt` (the size settings), `volcheck.py` (volumes against CAD and the analytic fuel volume), `fullerr.py`,
  `gen_deck.py` (N x N decks, copy of the profile one). Decks: `SM_REFCORPUS_DIR=/Users/rodrigo/.cache/smart-mesh/refcorpus` `openmc-mini-3x3`, `openmc-assembly-17x17` (both z = +-10, pitch 1.26, fuel gap 0.4096 to 0.418 = 0.0084 cm).
  Generated N = 5, 7, 9, 11, 13 decks are the profile's generator at z = +-10.
- Logs (copies): `/private/tmp/claude-501/s/606246766085/scratchpad/w61-EXIT-*.log` and `-*.prints.txt` (full prints of a9, a10, a11).
- Cap: 20 minutes wall per run (a4 hit it). "Estimated" below means arithmetic or extrapolation, not a run.

The two size files used most (a vertical edge is any edge whose bbox is more than 1 cm tall):

```
# size_thick_z.txt
mesh.default_size(function: "thickness", params: {k: 0.25, tol: 0.00035, h_max: 0.65})
let vert = all edges - all edges
for e in all edges { let me = model.measure(entity: e)
  if (me.bbox.hi[2] - me.bbox.lo[2]) > 1.0 { set vert = vert | e } }
mesh.intervals(targets: vert, count: 10)
```
(`size_z.txt` is the same with `mesh.size(targets: all volumes, size: 0.3)` in place of the first line.) The strategy is `mesh.auto(strategy: "default")` (or `"hex_only"`, `"tet"`), then `mesh.run(targets: all volumes)`.

## 1. Where do the cells go (estimated, with the arithmetic)

17x17: 21.42 x 21.42 = 458.8164 cm^2, height 20, volume 9176.328 cm^3 (the mesh volume reproduces it to 1e-15). 264 fuel pins, each with a gap annulus
of area pi (0.418^2 - 0.4096^2) = 0.021840 cm^2 and width w = 0.0084 cm.

**Isotropic tets sized by the gap.** The gap volume is 264 x 0.021840 x 20 = 115.3 cm^3. A regular tet of edge h has volume h^3/(6 sqrt 2) = 0.1179 h^3.
- One tet edge across the gap (h = w): 115.3 / (0.1179 x 0.0084^3) = **1.65e9** tets in the gap alone.
- Two across (h = w/2): 1.3e10. Tets are isotropic, so z length multiplies every figure: 20 cm of height is in the number.
- The planner's own estimates agree: thickness field `k 0.25, tol 0.00035, h_max 0.65`: **3.024e9** (17x17) and 9.363e7 (mini), both refused in the plan (measured, rows A5 and M4; 29 CPU s for the 17x17 refusal).
  Scout curvature setting: 7.3e7 (profile). So the budget (2e7) is missed by a factor of 3.7 at the scout setting (which does not mesh the gap: it fails the 12 degree gate) and by 80 to 150 at any setting that does resolve the gap.
  Even one element across the gap is 80x over budget. A tet mesh sized by the gap at full height is not a mesh anyone should build.

**Fine in plane, coarse in z (the pins are prisms).** Cells = (cells of the cross-section mesh) x (axial layers) x (cells per prism: 1 hex, or 3 tets for a wedge cut in three).
- Measured cross-section, `default` strategy, thickness field: mini 5,503 hexes per layer (55,030 / 10 layers), 17x17 170,871 per layer (1,708,710 / 10). Ratio 31.05 against 289/9 = 32.1 pin cells: the cross-section cost is linear in pins.
- So the cell count is 170,871 x L: 10 layers gives 1.71e6 (run), 20 layers 3.4e6, one layer per 0.65 cm (31 layers, what the size field asks for by itself) about 5.3e6 (estimated), and the mini without any z hint
  gives 602,173 hexes (run, row M8), so the 17x17 without hint is 602,173 x 32.1 = **1.93e7** (estimated, not run; right at the budget).
- Gap handling in the hex route: the gap is one hex layer thick radially (0.0084 cm), so gap hexes are strongly anisotropic against the 0.1 to 2 cm of the other two directions (z is 2 cm per layer at 10 layers; estimated, not measured). Not measured as an aspect ratio (the quality profile has no aspect metric for hexes). It is the reason the in-plane count is small.
- A tri-based prism (wedge) route: the cross-section would hold about 2 x 170,871 = 3.4e5 triangles per layer if each quad became two (estimated; the real figure depends on the mesher, and a minimum gap annulus of 715 equilateral triangles of edge w per pin is the floor: 715 x 264 = 1.9e5 in the gaps alone),
  so 10 layers is about 3.4e6 wedges or 1.0e7 tets: inside the budget. That is arithmetic only; no scheme can produce it today (section 3).

So: **the cells go into the z direction multiplied by the gap resolution.** Fine in plane only, the same geometry costs 1.7e6 cells instead of 3e9: a factor of about 1800.

## 2. Attempts (every row was run; load as in section 0)

"IIA" = `IiaSolver::max_component_classes` raised to 1e6 by the env var; "tol4" = `SM_PROF_GOAL_TOL=1e-4`; "budget" = `SM_PROF_MAX_CELLS=2e8`. No row is a stock run unless marked. Validator = `mesh.validate`.
Quality = `mesh.quality(profile: "openfoam")`, reported as count of faces or cells graded `fail`; the validator and the quality profile are different checks.

### 2a. Mini 3x3, full height (z = +-10)

| id | script (size file, strategy) | meshes | cells | CPU s (wall s) | refusal stage and code | validator | volumes |
|---|---|---|---|---|---|---|---|
| M1 | `mesh.size 0.3`, `hex_only`, tol4 | yes | 59,429 hex | 19.5 to 20.7 (7 to 8) | | clean, 0 | fuel 9.8614 against CAD 10.5414 (-6.45 %): coarse circle, no VOLFIT. Non-orthogonality max 51.9, skewness max 0.81 |
| M3a | same, `default` | yes | 59,429 hex (same as M1) | 28.9 (21) | | clean | |
| M3b | same, `tet` | no | | 0.7 (0.7) | `mesh.auto`, `failed`: `tetmesh` on Volume#7 rejected because `trimesh`, `triadvance`, `tridelaunay` on Face#17 fail "minimum angle 10.360 deg is below the gate 12.000 deg" (the quad schemes are overridden by the tet imposition) | | |
| M4 | thickness `k 0.25 tol 0.00035 h_max 0.65`, `tet`, tol4 | no | plan 9.363e7 | 0.7 (3.6) | `mesh.auto`, `invalid-params`: "the plan needs about 9.363e7 cells, above the budget of 20000000" | | |
| M2 | `size_z.txt` (0.3, z 10 intervals), `hex_only` | yes | 8,870 hex | 28.5 (14.7) | | clean | total 285.768 |
| M5 | M2 plus `mesh.preserve_volume` on the 26 cylinder faces | yes | 8,870 | 28.1 (20.8) | | clean before and after | fuel 10.541435706657827 against CAD 10.541435706657845 (1.7e-15) and analytic pi r^2 h = 10.541435706657827 (0) |
| M6a | `size_thick_z.txt`, `default`, tol4 | yes | 55,030 hex | 2.3 (8.1) | | clean | fuel 10.511 and 10.509 for the first two pins in the truncated print (about -0.3 %; not post-processed). Non-orthogonality max 65.2, skewness max 1.76 |
| M6b | `size_thick_z.txt`, `tet`, tol4 | no | | 1,332 (480) | `mesh.auto`, `failed`: Volume#4 `tetmesh` rejected, Face#1 `trimesh` and `tridelaunay` "minimum angle 4.723 deg is below the gate 12.000 deg", `triadvance` "advancing front stuck with 183 front edges" | | |
| M8 | `size_thick.txt` (no z hint), `default`, tol4 | yes | 602,173 hex | 9.6 (8.7), 946 MB | | clean | non-orthogonality fail (above 70 degrees) 7,007 of 1,817,880 faces, max 78.2; skewness max 1.82 |
| M9 | M6a with the stock goal tolerance 1e-10 | yes | 55,030 hex | **63.7** (101) | | clean | same cells; hashes differ from the tol4 run (the plan changes) |

Mini plan estimates (SM_PROF_MAX_CELLS=1000, rows M7): `size_thick_z` **6.25e5** against 55,030 actual (11.4x too high); `size_z` (0.3) 2.16e4 against 8,870 (2.4x). `size_thick` with no z hint 6.25e5 against 602,173 (1.04x).
So the estimator is right when nothing is fixed and ignores a user interval count (z 10 intervals changed the actual by 11x and the estimate by 0).

Deviation from the analytic fuel volume of the mini at M8: -0.475 % (mean of 8 pins; `volcheck.py`). It is the polygon-in-circle deficit at `tol 0.00035`; `mesh.preserve_volume` removes it (M5, and the 17x17 below).

### 2b. Generated N x N lattices, `mesh.size 0.3`, `hex_only`, tol4, full height (the series that shows the scaling and where the interval solver stops)

| N | cells | CPU s (wall s) | notes |
|---|---|---|---|
| 5 | 167,902 hex | 172 (54) | valid, 0 violations |
| 7 | 333,325 hex | 662 (172) | valid |
| 9 | 554,827 hex | 1,842 (754) | valid; `mesh.auto` alone timed out at the 20 minute cap once under load 700 (CPU 1,813) |
| 11 | none | 1.3 (2.2) | `mesh.auto`, `failed`: "infeasible: search budget exhausted, feasibility unproven (the reference solver found no assignment either)" |
| 13 | none | 2.2 (3.6) | same refusal |

CPU per cell grows from 2.3 s per pin cell (mini, load 200) to 6.9, 13.5, 22.7 at N = 5, 7, 9, but the loads were 200, 300 to 800, so this is **not** evidence of a super-linear cost; the later 17x17 `default` runs (row A9) show about 0.6 s per pin cell. It is an open question whether `pave` at constant size 0.3 is superlinear (the sampler on A3, the 17x17 at constant size, puts 44 % of busy samples at top of stack in `sm_scheme_pave::kernel::matching` (`candidate` 27 %, `Blossom::run` 11 %, `Analysis::refresh` 6 %) and 14 % in `fm_hypot`, caller not checked), not settled here.

### 2c. Real 17x17, full height

| id | script, flags | meshes | cells | CPU s (wall s) | refusal stage and code | validator | volumes |
|---|---|---|---|---|---|---|---|
| A1 | `size_z` (0.3), `hex_only`, tol4, stock IIA | no | | 3.7 (6.1) | `mesh.auto`, `failed`: "infeasible: search budget exhausted, feasibility unproven" (constraints 17186 onward) | | |
| A2 | `size_thick_z`, `default`, tol4, stock IIA | no | | 21.6 (54) | same refusal | | |
| A3 | A1 with IIA | no | | 428 (269, killed at 240 s cap) | none; in `mesh.auto` surface wave, sampled in `pave` matching | | |
| A4 | `size_z` (0.3), `hex_only`, tol4, IIA, full run | no | | 1,842 (1,228, killed at the 20 minute cap) | none; load 750 to 800 | | |
| A5 | thickness `k 0.25 tol 0.00035 h_max 0.65`, `tet`, tol4 | no | plan 3.024e9 | 29.4 (150) | `mesh.auto`, `invalid-params`: "needs about 3.024e9 cells, above the budget of 20000000" | | |
| A7 | `size_thick_z`, `default`, tol4, IIA, stock budget | no | plan 2.000e7 | 106 (225) | `mesh.auto`, `invalid-params`: "needs about 2.000e7 cells, above the budget of 20000000" | | |
| **A9** | `size_thick_z`, `default`, tol4, IIA, budget | **yes** | **1,708,710 hex** | **187.5 (303), 3.4 GB** | | **clean, 0 violations** | total 9176.328; every volume within 0.48 % of CAD; fuel mean -0.304 % of analytic |
| A8 | same as A9 (first run, without hash printing) | yes | 1,708,710 | 161 (287), 3.0 GB | | clean | |
| **A10** | A9 plus `mesh.preserve_volume` on the 842 cylinder faces | yes | 1,708,710 | 200.9 (254) | | clean before and after | every volume against CAD to 2.1e-13 (relative), fuel against analytic to 2.2e-15 (264 pins), total 9176.328 |
| A11 | A9 with `RAYON_NUM_THREADS=1` | yes | 1,708,710 | 196.8 (315) | | clean | topology hash e355a8fe7a2c328c and geometry hash 2a314f5443b6211a, equal to A9 and A10 (before VOLFIT) |

A9 quality (`openfoam` profile): non-orthogonality mean 4.66, max 80.6, **1,270** of 5,300,811 faces fail (limit 70); skewness max 2.10, 0 fail; interpolation weight min 0.043, 20 fail; cell determinant min 1.5e-4, 50 of 1,708,710 cells fail.
The validator is clean but the transport/FV quality profile is not: the exit test should say which one it demands (section 4).

The 17x17 import has 1,131 volumes (264 fuel pins x 4 + 25 guide tubes x 3, the guide-tube clad being empty). All volumes have a CAD counterpart; the comparison pairs mesh and CAD volumes by sorted order (valid because the classes are far apart: 10.5, 17.6, 3.2, 0.44).

## 3. What blocks a full-height 17x17 mesh within 2e7 cells today

1. **Not the budget in the hex route; the budget estimate is.** The mesh is 1.71e6 cells, 8.7 % of the budget. The planner refuses it (A7) because its estimate, 2.0e7, ignores the user's 10 axial intervals: 11.4x over on the mini (row M7).
   Evidence: M7 estimates 6.25e5 for 55,030 actual with the intervals and 602,173 actual without them, same estimate. Without the interval hint, the 17x17 is about 1.93e7 actual (estimated), right at the limit.
2. **The interval solver's component cap (new, not in the profile).** `IiaSolver::default()` hands any component above `max_component_classes = 512` to `ReferenceIntervalSolver`, which then fails ("search budget exhausted, feasibility unproven"). With the all-hex strategies this fails at N = 11 (and N = 13, 17), passes at N = 9 (rows 2b, A1, A2). Raising the cap through the env var makes the same decks plan in seconds (A3, A7, A9). The refusal is fast (2 to 54 s) and does not say that the cap is the cause.
   Sharpened-contract candidate: the solver should say the component size and the cap in the error; whether the 512 can be lifted safely is a solver question (the doc comment says a 30-class exhausted component takes about a second), not tested here beyond these runs.
3. **The planner accuracy (C).** At the stock 1e-10 the mini needs 63.7 CPU s against 2.3 at 1e-4 (M9 against M6a) and the 17x17 plan does not finish (profile). This is the fix already in progress; the exit test needs it.
4. **The 12 degree triangle gate rules out the tet route entirely.** Constant size 0.3: 10.36 degrees (M3b). The thickness field that resolves the gap: 4.72 degrees on Face#1 after 1,332 CPU s (M6b). Three tri schemes were tried (`trimesh`, `triadvance`, `tridelaunay`) and all failed. So no tet or wedge mesh exists even on the mini at any setting I tried, and the 17x17 tet route never reaches the gate because of the budget (A5, 3.0e9).
5. **Isotropic size on a thin gap makes tet at full height unreachable (budget, arithmetic in section 1).** A tet strategy needs an anisotropic size field or fewer layers; `SizeField::metric` exists (`sm-scheme-api/src/sizing.rs:18`) but no size function in `sm-sizing` overrides it (`grep "fn metric" crates/sm-sizing` finds none), so it cannot be asked for from a script. The extrude/sweep with a triangle source (PARITY: "tri->wedge") is not chosen by any strategy (`default` lists `map, sweep, tetmesh` for volumes and `map, ogrid, submap, pave, trimesh` for faces; the sweep needs a source the tri schemes cannot make because of 4).
6. **Time.** Not a blocker in the hex route: 161 to 201 CPU s for the whole mesh, wall 254 to 315 s under a load of 400 to 800. The constant-size 0.3 route (`hex_only`, A4) is much slower per cell and did not finish in 20 minutes at that load (1,842 CPU s used); why, versus A9, is not understood (no experiment isolates it).
   Memory: 3.4 GB for 1.7e6 cells (2 KB per cell); the no-hint route at 1.9e7 cells would need about 35 GB (estimated).
7. **Quality.** The hex mesh passes the validator but 1,270 faces exceed 70 degrees non-orthogonality (max 80.6) and 50 cells have a cell-determinant fail. This is a quality blocker for a transport use (an `openfoam`-profile exit would fail), not for "validator clean".

Stock-binary result of the exit candidate (A2): refused in 54 s by the interval solver; with the three env fixes it meshes. So three small changes are needed (C, a size-aware IIA, an estimator that sees intervals) and none is a new meshing capability.

## 4. Proposed exit test

**Exit test (definition A, recommended): the real `openmc-assembly-17x17` full height, all-hex.**
- Deck: `openmc-assembly-17x17` (refcorpus), z = +-10 as shipped, unmodified.
- Script: import; `mesh.default_size(function: "thickness", params: {k: 0.25, tol: 0.00035, h_max: 0.65})`; `mesh.intervals(targets: <the 1,166 vertical edges>, count: 10)`; `mesh.auto(strategy: "default")`; `mesh.run(targets: all volumes)`; `mesh.preserve_volume` on the cylinder faces (the script of `size_thick_z.txt` and `post_volfit.txt`).
- Budget: 2e7 cells on the plan **as estimated after the estimator honours the intervals** (the plan then reports about 1.7e6) and on the final mesh; the measured count is 1,708,710 hex.
- Time cap: 600 s wall and 400 CPU s on the bench box, one process, default threads, no other load. Measured 161 to 201 CPU s and 254 to 315 s wall under load 400 to 800, so the cap is about 2x the loaded CPU and has the load as slack; the real figure on a quiet box is not known.
- Checks: `mesh.validate` 0 violations; total volume 9176.328 to 1e-12 relative; every volume against its CAD volume to 1e-9 (measured 2.1e-13 after `mesh.preserve_volume`) and the 264 fuel pins against pi r^2 h = 10.541435706657827 to 1e-12 (measured 2.2e-15); cell count in 1.6e6 to 1.8e6, all `Hex`; topology and geometry hash equal for 1 thread and default threads (measured equal: e355a8fe7a2c328c / 2a314f5443b6211a before VOLFIT). OpenMC (the oracle in the conda env `openmc`) has no mesh volumes of its own, so "against OpenMC" means the same analytic volumes the deck defines; a 600-point `find_cell` agreement of the ray tracker with the deck's regions (the W5 transport pattern) would be the OpenMC check, and was not run here.
  The OpenFOAM-profile quality (1,270 + 20 + 50 fails) is **reported, not asserted** in A: it is a known deficit (section 3.7) and a separate item.
- Smaller test that passes first: `openmc-mini-3x3` with the same script: 55,030 hex, clean, fuel to 1.7e-15 after VOLFIT (M5, M6a). It passes today at the stock tolerance (M9, the instrumented binary with the default 1e-10: 63.7 CPU s) and at 1e-4 (M6a: 2.3 CPU s), with the budget unchanged (the mini plan 6.25e5 is under 2e7), so it is the right first gate for fix C: its CPU time is what C changes. The N = 9 generated lattice (554,827 hex) is the step between them for the interval solver (N = 11 is the first refusal).
- What A demands of the code: (C) interval-goal accuracy (to plan in seconds), the interval solver handling a component above 512 classes (today the first refusal at N = 11; needs a fix or a bigger cap with the error naming it), the estimator honouring fixed intervals. No new scheme. It does not test tets, curved quality, or the copy cost (instancing, A): A9 does 289 pin cells with no reuse, 190 CPU s.

**Alternative (definition B): hex, size only, no manual intervals.** Same deck and thickness field without the `mesh.intervals` line, budget 2e7 as is. Actual cells about 1.93e7 (estimated from M8 x 32.1; not run), right at the limit, so it passes or refuses on rounding; memory about 35 GB (estimated); CPU about 300 to 600 s (estimated from M8, 9.6 CPU s for the mini). Demands what A demands plus the whole pipeline at 10x the cells (every stage's scaling, `mesh.to_poly`, export), and a budget decision (is 1.9e7 passing?). Costs: 10x A's cells for no extra resolution in z. I recommend it as the stretch test after A, with the budget raised to 5e7 instead of leaning on the limit.

**Alternative (definition C): tet, or wedge/prism with tri source, a mesh with no hex.** Needed if the target use is tets (the original W5 tet scouts). Not reachable: the isotropic-tet floor is 1.65e9 cells (section 1); a wedge route is 3.4e6 wedges (estimated) but needs (a) the 12 degree gate dealt with on a 0.0084 cm gap (4.72 degrees at the finest tested setting, M6b), (b) a strategy that sweeps a triangle source (none), and/or (c) an anisotropic size function (the `metric` hook has no producer). It costs a scheme capability and is a theme of its own, not a W6 exit. I would not name it as the W6 exit test.

## 5. What this does not settle

- No 17x17 run with a stock binary meshes (A2, A7 refused). All meshes rely on three runtime overrides (goal tolerance, IIA component cap, budget); the first is the fix in progress, the second and third are findings of this scout. Whether lifting the cap to 1e6 is safe (time, determinism of the answer, optimality of the intervals) is untested beyond identical hashes at 1 and N threads for A9/A11.
- Hex quality (aspect ratio of the gap hexes, 1,270 non-orthogonality fails) is measured only through the `openfoam` profile.
- The scaling of `hex_only` at constant size 0.3 (2b, A4) is not understood: CPU per cell moved with the load, and I have no experiment at equal load.
- Not run: the three hex-lattice decks, `beavrs-assembly`, definition B, `mesh.to_poly` and export on the 1.7e6-cell mesh, the OpenMC point comparison, the effect of `mesh.auto` running the whole mesh twice (A9 includes it: `mesh.auto` then `mesh.run`), a stock-binary 17x17 at 1e-10.
- The CAD volume comparison pairs sorted lists (no entity identity across `TopoVolume` and `Volume` ids).
