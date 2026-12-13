# W6-1 EXIT: what a real assembly mesh needs (scout, no fix)

Base `c6d3c9c5`. Question (ruling F6 item 5): the W6 theme "lattice decks mesh at assembly scale" needs an exit test (deck, size
setting, cell budget, time cap). The profile (`profile-lattice.md`) says that with the planner timeout removed the real
`openmc-assembly-17x17` is refused for 7.3e7 cells against the 2e7 budget. This document finds what a mesh needs and whether one can come out.

**Short answer: a mesh comes out, two ways.** The real 17x17 at full height (z = +-10) meshes, `mesh.validate` clean, total volume 9176.328 (= 21.42^2 x 20):
- **all hex**: strategy `default`, `thickness` size function, 10 axial intervals on the vertical edges: **1,708,710 hexes**, 161 to 201 CPU s;
- **wedge** (triangle cross-section swept in z, `trimesh` on the source caps and `sweep` on the volumes, set with two `mesh.scheme` lines because no strategy picks it): **3,524,680 wedges**, 472 CPU s with VOLFIT and quality included; the OpenFOAM-profile quality has **0 failing faces or cells** (the hex mesh has 1,340).

Both need three runtime overrides (section 0). What stops the stock binary is not a missing scheme: it is (1) the interval-solver component cap (refusal at N >= 11), (2) the interval-goal accuracy of fix C, and (3) a cell estimate that is 2.4x to 11x too high. A tet mesh is out of reach: 12 degree gate and 1.65e9 cells at least.

## 0. What was run, and on what

- Machine: macOS arm64, 10 cores, shared with other agents the whole time: load average 26 to 830 (about 400 to 800 for most long runs, 26 to 275 for the last ones).
  Wall times are inflated and noisy; **user CPU seconds are the figure to read**, and even those move with load (repeats of one script, M1, gave 16 to 21 CPU s).
- Binary: `cargo build --release -p sm-cli` at `c6d3c9c5`, `CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`, plus **uncommitted instrumentation, reverted before the commit**
  (`exit-assembly/instrumentation.patch`: one edited line in each of `sm-scheme-api/src/geom.rs`, `sm-sizing/src/iia.rs`, `sm-mesher/src/config.rs`). `docs/design/w6/profile-lattice/instrumentation.patch` no longer applies
  (cut against `d3f5e011`), so its goal-tolerance line was redone. Env vars:
  - `SM_PROF_GOAL_TOL` (default 1e-10): the tolerance in `geom::edge_size_goal`. 1e-4 in every run except M9 (1e-10). At 1e-10 the 17x17 plan does not finish (profile).
  - `SM_PROF_IIA_CLASSES` (default 512) and `SM_PROF_IIA_NODES` (default 400,000): the `IiaSolver::default()` limits. 1,000,000 classes in every 17x17 run that gets past planning (nodes unchanged).
  - `SM_PROF_MAX_CELLS` (default 2e7): `MesherConfig` budget (not settable from a script). 2e8 for the 17x17 meshes; 1000 to read the plan's estimate (the refusal prints it).
- Scripts and drivers are in `exit-assembly/`: `mk.py` (writes a script: import, a size file, `mesh.auto`, a post file), `run.sh`/`go.sh` and `stagerun.py` (run it with the release binary, record wall, user CPU, maxrss, prints), `post.txt`
  (`mesh.run`, `mesh.info`, `mesh.validate`, `mesh.quality` profile `openfoam`, CAD volumes), `post_volfit.txt` (same plus `mesh.preserve_volume` on the cylinder faces), `size_*.txt` (size settings; `size_thick_z_wedge.txt` adds the wedge schemes),
  `volcheck.py` (mesh volumes against CAD and the analytic fuel volume; it pairs the two sorted lists, valid because the volume classes are far apart: 10.5, 17.6, 3.2, 0.44), `faces.txt`, `fullerr.py`, `gen_deck.py`.
  Decks: `SM_REFCORPUS_DIR=/Users/rodrigo/.cache/smart-mesh/refcorpus` `openmc-mini-3x3`, `openmc-assembly-17x17` (z = +-10, pitch 1.26, fuel gap 0.4096 to 0.418 = 0.0084 cm); generated N = 5, 7, 9, 11, 13 decks from `gen_deck.py` at z = +-10.
- Logs: `/private/tmp/claude-501/s/606246766085/scratchpad/w61-EXIT-<file>.log` and `.prints.txt`; ids below are the file names of the scripts.
- Cap: 20 minutes wall per run (`a4` hit it). "Estimated" means arithmetic or extrapolation, not a run.

```
# size_thick_z.txt   (a vertical edge is any edge whose bbox is more than 1 cm tall)
mesh.default_size(function: "thickness", params: {k: 0.25, tol: 0.00035, h_max: 0.65})
let vert = all edges - all edges
for e in all edges { let me = model.measure(entity: e)
  if (me.bbox.hi[2] - me.bbox.lo[2]) > 1.0 { set vert = vert | e } }
mesh.intervals(targets: vert, count: 10)
# size_thick_z_wedge.txt adds, after those lines:
let caps = all faces - all faces
for f in all faces { let fm = model.measure(entity: f)      # bottom caps only: the top caps must stay `copy`
  if (fm.bbox.hi[2] - fm.bbox.lo[2]) < 0.000000001 and fm.bbox.lo[2] < 0.0 { set caps = caps | f } }
mesh.scheme(targets: caps, scheme: "trimesh")
mesh.scheme(targets: all volumes, scheme: "sweep")
```
`size_z.txt` is the hex-hint file with `mesh.size(targets: all volumes, size: 0.3)` as its first line. Then `mesh.auto(strategy: "default")` (or `"hex_only"`, `"tet"`) and `mesh.run(targets: all volumes)`.

## 1. Where do the cells go (arithmetic first, then what was measured)

17x17: 21.42 x 21.42 = 458.8164 cm^2, height 20, volume 9176.328 cm^3. 264 fuel pins, each with a gap annulus of area pi (0.418^2 - 0.4096^2) = 0.021840 cm^2, width w = 0.0084 cm.

**Isotropic tets sized by the gap (estimated).** Gap volume 264 x 0.021840 x 20 = 115.3 cm^3. A regular tet of edge h has volume h^3/(6 sqrt 2) = 0.1179 h^3.
- One tet edge across the gap (h = w): 115.3 / (0.1179 x 0.0084^3) = **1.65e9** tets in the gap alone; two across: 1.3e10. The 20 cm height is inside these numbers: isotropic tets cannot be coarse in z.
- The planner's own estimate agrees (measured, runs `a5`, `m4`): thickness `k 0.25, tol 0.00035, h_max 0.65`: **3.024e9** (17x17, refused in 29 CPU s) and 9.363e7 (mini). Scout curvature setting: 7.3e7 (profile), which does not resolve the gap and fails the 12 degree gate.
  The 2e7 budget is missed by 3.7x at the scout setting and 80x to 150x at any setting that resolves the gap. Even one tet across is 80x over.

**Fine in plane, coarse in z (the pins are prisms).** cells = (cross-section cells) x (axial layers) x (1 for hex or wedge).
- Measured cross-sections: hex, `default` + thickness: mini 5,503 per layer (55,030 / 10), 17x17 170,871 (1,708,710 / 10); ratio 31.05 against 289/9 = 32.1 pin cells, so linear in pins.
  Wedge: mini 10,924 (109,240 / 10), 17x17 352,468 (3,524,680 / 10): 2.06x the hex count, as a quad split into two triangles would give.
- So cells = 170,871 x L (hex) or 352,468 x L (wedge): 10 layers 1.7e6 / 3.5e6 (run); 31 layers (the 0.65 cm the field asks for) 5.3e6 / 1.1e7 (estimated); 3 tets per wedge would be 1.1e7 tets at 10 layers (estimated).
- Without a z hint the field sets the layers itself: mini 602,173 hexes (run, `m8`), so the 17x17 would be 602,173 x 32.1 = **1.93e7** (estimated, not run).
- The gap is one hex (or one wedge layer of 1 to 2 triangles) across, so gap cells are strongly anisotropic; no aspect metric exists for hexes in the quality profile, so this is not measured.
- Fine in plane only, the same geometry costs 1.7e6 to 3.5e6 cells instead of at least 1.65e9 (3e9 planned): a factor of about 500 to 1,800.

## 2. Attempts (all run; load as in section 0)

"IIA", "tol4", "budget": the env overrides of section 0 (tol4 = `SM_PROF_GOAL_TOL=1e-4`). Validator = `mesh.validate`. Quality = `mesh.quality(profile: "openfoam")`, "fail" is the profile's own grade (its threshold values were not read here).

### 2a. Mini 3x3, full height

| script file | settings, strategy | meshes | cells | CPU s (wall s) | refusal: stage and code | validator | volumes, quality |
|---|---|---|---|---|---|---|---|
| m1_hex_c03 | `mesh.size 0.3`, `hex_only`, tol4 | yes | 59,429 hex | 16 to 21 (7 to 8) | | clean | fuel 9.8614 against CAD 10.5414 (-6.45 %, coarse circle). Non-orth max 51.9, skew max 0.81, 0 fail |
| m3_default_c03 | same, `default` | yes | 59,429 hex (= m1) | 28.9 (21) | | clean | |
| m3_tet_c03 | same, `tet` | no | | 0.7 (0.7) | `mesh.auto`, `failed`: `tetmesh` on Volume#7 rejected because `trimesh`, `triadvance`, `tridelaunay` on Face#17 fail "minimum angle 10.360 deg is below the gate 12.000 deg" (Face#17 is the clad annulus cap at z = -10, area 0.1599) | | |
| m4_tet_thick | thickness (no z hint), `tet`, tol4 | no | plan 9.363e7 | 0.7 (3.6) | `mesh.auto`, `invalid-params`: "needs about 9.363e7 cells, above the budget of 20000000" | | |
| m2_hex_z10 | `size_z` (0.3, z 10), `hex_only` | yes | 8,870 hex | 28.5 (14.7) | | clean | total 285.768 |
| m5_hex_z10_volfit | m2 plus `mesh.preserve_volume`, 26 cylinder faces | yes | 8,870 | 28.1 (20.8) | | clean before and after | fuel 10.541435706657827 against CAD ...845 (1.7e-15) and analytic pi r^2 h = 10.541435706657827 (0) |
| m6a_rerun | `size_thick_z`, `default`, tol4 | yes | 55,030 hex | 2.2 (2.4) | | clean | fuel mean -0.298 % of analytic (max 0.31 %); every volume within 0.45 % of CAD. Hashes 5d85000f4ebca9ec / 0faa4e3816471818 |
| m9_default_thick_z_tol1e10 | same, **stock tolerance 1e-10** | yes | 55,030 hex | **63.7** (101) | | clean | **same hashes as m6a_rerun**: tol 1e-4 and 1e-10 give the identical mesh here |
| m6a_volfit | m6a plus `mesh.preserve_volume` (post_volfit) | yes | 55,030 | 2.6 (2.7) | | clean before and after | every volume against CAD to 6.0e-14, fuel to 4.4e-16 |
| m6_tet_thick_z | `size_thick_z`, `tet`, tol4 | no | | 1,332 (480) | `mesh.auto`, `failed`: Volume#4 `tetmesh` rejected; Face#1 `trimesh` and `tridelaunay` "minimum angle 4.723 deg is below the gate 12.000 deg", `triadvance` "advancing front stuck with 183 front edges" (Face#1 is a lateral wall, 1.26 x 20 cm, area 25.2) | | |
| m8_default_thick | thickness, no z hint, `default`, tol4 | yes | 602,173 hex | 9.6 (8.7), 946 MB | | clean | non-orth fail 7,007 of 1,817,880 faces (max 78.2), skew max 1.82; cell-determinant mean 0.60 |
| m11_wedge_thick | `size_thick_z_wedge`, `default`, tol4 | yes | **109,240 wedge** | 6.1 (5.3) | | clean | fuel -0.11 % of analytic, every volume within 0.19 % of CAD; non-orth max 61.9, skew max 0.54, **0 fail in every metric** |

Plan estimates (`SM_PROF_MAX_CELLS=1000`; the refusal prints them) against the cells that came out, mini:

| settings | estimate | actual | estimate / actual |
|---|---|---|---|
| `size_thick`, no z hint (`m7c`) | 6.200e6 | 602,173 | 10.3 |
| `size_thick_z` (`m7_estimate`) | 6.253e5 | 55,030 | 11.4 |
| 0.3, no z hint (`m7d`) | 1.448e5 | 59,429 | 2.4 |
| 0.3, z 10 (`m7b_estimate_c03`) | 2.161e4 | 8,870 | 2.4 |

The estimator sees the intervals (the estimate falls 10x with the z hint, as the actual does) but is high by 2.4x (constant size) to 11x (thickness field).
The mechanism is in `sm-scheme-api/src/driver.rs:574` `Driver::estimate_cells`: per volume, the cube of the geometric mean of the interval counts of all its edges; its doc says it "only catches absurd requests".
Many short gap and circle edges pull the mean of a prism volume away from its true product (in-plane count x axial count).

### 2b. Generated N x N lattices, `mesh.size 0.3`, `hex_only`, tol4, full height

| script file | N | cells | CPU s (wall s) | notes |
|---|---|---|---|---|
| n5_hex_c03 | 5 | 167,902 hex | 172 (54) | clean |
| n7_hex_c03 | 7 | 333,325 hex | 662 (172) | clean |
| n9_hex_c03 | 9 | 554,827 hex | 1,842 (754) | clean; `au_n9` (`mesh.auto` alone) hit the 20 minute cap once at load 700 |
| au_n11 | 11 | none | 1.3 (2.2) | `mesh.auto`, `failed`: "infeasible: search budget exhausted, feasibility unproven (the reference solver found no assignment either)" |
| au_n13 | 13 | none | 2.2 (3.6) | same refusal |

With IIA lifted, N = 11 plans and goes on to mesh (it was killed at the 150 s cap I gave it, so this is evidence of the planning only).
CPU per cell grows 2.3 (mini), 6.9, 13.5, 22.7 s per pin cell at N = 3, 5, 7, 9: **superlinear in this series; the cause is not isolated** (loads were 200, then 300 to 800, so load may be part of it, but M1 repeats within 16 to 21 CPU s at load 200 to 800).
The sampler on `a3` (17x17, constant size, IIA lifted) puts 44 % of busy samples at top of stack in `sm_scheme_pave::kernel::matching` (`candidate` 27 %, `Blossom::run` 11 %, `Analysis::refresh` 6 %) and 14 % in `fm_hypot`, caller not checked. But `default` with the thickness field meshes 1.7e6 hexes in 160 to 200 CPU s, so the constant-size 0.3 route is not the one to scale.

### 2c. Real 17x17, full height

| script file | settings, flags | meshes | cells | CPU s (wall s) | refusal or outcome | validator | volumes, quality |
|---|---|---|---|---|---|---|---|
| a1_hex_c03 | `mesh.size 0.3`, no z hint, `hex_only`, tol4, stock IIA | no | | 3.7 (6.1) | `mesh.auto`, `failed`: "infeasible: search budget exhausted, feasibility unproven" (constraints 17186 onward) | | |
| a2_hex_z10 | `size_z`, `hex_only`, tol4, stock IIA | no | | 5.2 (12.9) | same refusal | | |
| a6_default_thick_z | `size_thick_z`, `default`, tol4, stock IIA | no | | 21.6 (54) | same refusal | | |
| a3_hex_z10_iia | `size_z`, `hex_only`, tol4, IIA | no | | 428 (269) | killed at my 240 s cap; in the `pave` matching (sampled) | | |
| a4_hex_z10_iia | same, 1200 s cap | no | | 1,842 (1,228) | killed at the 20 minute cap, load 750 to 800 | | |
| a5_tet_thick | thickness, `tet`, tol4 | no | plan 3.024e9 | 29.4 (150) | `mesh.auto`, `invalid-params`: "needs about 3.024e9 cells, above the budget of 20000000" | | |
| a7_default_thick_z_iia | `size_thick_z`, `default`, tol4, IIA, stock budget | no | plan 2.000e7 | 106 (225) | `mesh.auto`, `invalid-params`: "needs about 2.000e7 cells, above the budget of 20000000" (actual: 1.7e6) | | |
| a8_default_thick_z_iia_budget | same, budget | yes | 1,708,710 hex | 161 (287), 3.0 GB | | clean | total 9176.328 |
| **a9_default_thick_z** | `size_thick_z`, `default`, tol4, IIA, budget | **yes** | **1,708,710 hex** | **187.5 (303), 3.4 GB** | | **clean** | every volume within 0.48 % of CAD; fuel mean -0.304 % of analytic. Non-orth mean 4.66, max 80.6, **1,270** of 5,300,811 faces fail; skew max 2.10, 0 fail; interpolation weight min 0.043, 20 fail; cell determinant min 1.5e-4, 50 of 1,708,710 cells fail |
| a10_volfit | a9 plus `mesh.preserve_volume`, 842 cylinder faces | yes | 1,708,710 | 200.9 (254) | | clean before and after | every volume against CAD to 2.1e-13, fuel to 2.2e-15, total 9176.328 |
| a11_1thread | a9 with `RAYON_NUM_THREADS=1` | yes | 1,708,710 | 196.8 (315) | | clean | hashes e355a8fe7a2c328c / 2a314f5443b6211a, **equal** to a9 and a10 (before VOLFIT) |
| **a12_wedge_thick_z** | `size_thick_z_wedge` + `post_volfit`, `default`, tol4, IIA, budget | **yes** | **3,524,680 wedge** | **471.9 (272), 5.5 GB** (includes VOLFIT, quality) | | clean before and after | every volume against CAD to 2.4e-13 after VOLFIT, fuel to 2.3e-15; non-orth max 61.9, skew max 0.54, interpolation weight min 0.148, determinant min 4.5e-3: **0 fail in all six metrics** (9,166,888 faces, 3,524,680 cells) |

Both meshes have 1,131 volumes (264 fuel pins x 4 + 25 guide tubes x 3, the guide-tube clad being empty). Wedge determinism over threads was **not run** (hex was: a9 = a11).

## 3. What blocks a full-height 17x17 mesh within 2e7 cells today

1. **A cell estimate that is 2.4x to 11x high (budget).** The meshes are 1.7e6 (hex) and 3.5e6 (wedge) cells, 9 % and 18 % of the budget, but the planner reports 2.0e7 for the hex script (a7) and refuses.
   Without the z hint the hex mesh is about 1.9e7 actual (estimated) and the estimate would be about 2.0e8 (6.2e6 x 32.1, estimated from `m7c`). The code is `sm-scheme-api::Driver::estimate_cells` (a frozen-contract crate: an `api_change_request`, not mine to edit).
   A sharper contract would estimate from the planned face counts (cells of the source face x planned axial count) for swept volumes instead of a cube of a mean over all edges.
2. **The interval solver's component cap (new, not in the profile).** `IiaSolver::default()` hands any component above `max_component_classes = 512` to `ReferenceIntervalSolver`, which fails ("search budget exhausted, feasibility unproven"). With these decks it fails at N = 11, 13 and 17 and passes at N = 9 (2b, a1, a2, a6). Raising the cap through the env var plans the same decks in seconds (a3, a7, a9, a12).
   The refusal is fast (2 to 54 s) but does not name the cap. Hypothesis, supported by that one switch but not isolated further (class counts not printed): the component is the whole lattice. The code is in `sm-sizing/src/iia.rs` (in my instrumentation, not in the frozen crates).
3. **Planner accuracy (fix C).** At the stock 1e-10 the mini takes 63.7 CPU s against 2.2 at 1e-4 and gives the **same mesh** (hashes equal); the 17x17 plan does not finish (profile). This is the fix in progress.
4. **The 12 degree gate kills tets, not wedges.** `tet` needs `trimesh` on every face including lateral walls: constant 0.3: clad annulus cap 10.36 degrees (m3_tet_c03); fine thickness field: 4.72 degrees on a 1.26 x 20 cm wall (m6_tet_thick_z, after 1,332 CPU s). A swept volume needs triangles only on the source cap, whose gate passes at the thickness setting (m11, a12: min determinant and all six profile metrics clean). So **a wedge route exists today with two explicit `mesh.scheme` lines**. No strategy proposes it: `default` lists `map, sweep, tetmesh` for volumes and `map, ogrid, submap, pave, trimesh` for faces and takes pave quads, so it ends in hexes.
   Not tried: a `mesh.auto` strategy that picks a tri source, the `mixed` mesh (tets from wedges), `mesh.auto_strategies` was not queried.
5. **Isotropic tets at full height are unreachable (arithmetic, section 1).** `SizeField::metric` exists (`sm-scheme-api/src/sizing.rs:18`) but no size function in `sm-sizing` overrides it, so anisotropic sizing cannot be asked for from a script.
6. **Time and memory are not blockers in the hex or wedge route.** 161 to 201 CPU s (hex) and 472 CPU s (wedge, with VOLFIT and quality) at load; 3.4 and 5.5 GB. The constant-size 0.3 route (`hex_only`, a3, a4) is much slower per cell and did not finish at the cap; not isolated (section 2b).
7. **Hex quality.** The hex mesh passes the validator but 1,270 faces (non-orth up to 80.6), 20 interpolation weights and 50 cell determinants fail the `openfoam` profile. The mini without the z hint (602,173 cells, m8) has no determinant failure (mean 0.60), the 10-layer hex mesh has (mean 0.064): the axial layer count is what buys it, so a quality-asserting hex exit test would have to fix the layer count.
   The wedge mesh has no failures at 10 layers.

The stock binary on the exit candidates (a2, a6): refused in 13 to 54 s by the interval solver. Three small changes would let it mesh: (C), a size-aware or uncapped IIA, a better estimate. None is a new meshing capability.

## 4. Proposed exit test

Common to all: deck `openmc-assembly-17x17` as shipped, z = +-10; cell budget 2e7; checks as below; run on the bench box, one process, default threads.

**Definition A (hex), measured.** Script: import; thickness `k 0.25 tol 0.00035 h_max 0.65`; `mesh.intervals` count 10 on the 1,166 vertical edges; `mesh.auto(strategy: "default")`; `mesh.run`; `mesh.preserve_volume` on the cylinder faces (`size_thick_z.txt`, `post_volfit.txt`).
Cells 1,708,710 hex. Time cap 600 s wall and 400 CPU s (measured 161 to 201 CPU s and 254 to 315 s wall under load 400 to 800; a quiet-box figure is not known). Checks: `mesh.validate` 0 violations; total volume 9176.328 to 1e-12 relative; each volume against its CAD volume to 1e-9 (measured 2.1e-13) and the 264 fuel pins against pi r^2 h = 10.541435706657827 to 1e-12 (measured 2.2e-15);
cell count between 1.6e6 and 1.8e6, all `Hex`; topology and geometry hashes equal for 1 thread and default (measured equal). OpenFOAM-profile quality is reported, not asserted (1,340 fails). Demands of the code: fix C, the IIA cap, and an estimate under 2e7 for this script. No new scheme.

**Definition W (wedge), measured once, determinism not run.** As A plus the two `mesh.scheme` lines of `size_thick_z_wedge.txt`. Cells 3,524,680 wedges, time cap 900 s wall and 800 CPU s (measured 472 CPU s with VOLFIT and quality, 272 s wall at load 275 to 400), 6 GB. Checks as A plus **quality asserted: 0 failures in the six `openfoam`-profile metrics** (non-orth max 61.9, skew max 0.54) and the 1-thread hash equal (to be measured).
It costs 2x the cells and CPU of A and demands the same three fixes, and it is better quality, so the quality check is the reason to choose W; it adds an estimate for the swept volume to the estimator problem (a12 needed the budget override at 3.5e6 actual). If the exit is meant to say "assembly scale for transport" I would pick W; for "meshes at all, validator clean" A is enough and cheaper.

**Alternative B (hex, no z hint).** Same without the `mesh.intervals` line: about 1.93e7 cells (estimated from `m8` x 32.1; not run), at the budget limit, estimate about 2e8, about 35 GB and 300 to 600 CPU s (estimated). Demands the same plus a budget decision and every stage at 10x the cells. A stretch test after A with the budget at 5e7, not the exit.

**Alternative C (tets).** Not reachable: at least 1.65e9 isotropic tets (section 1), the 12 degree gate on lateral walls (4.72 degrees at the finest tested setting) and no producer of an anisotropic metric. It would need a scheme capability and is a theme of its own.

**The smaller test that passes first:** `openmc-mini-3x3`, same script, A: 55,030 hex, 2.2 CPU s at 1e-4 and 63.7 CPU s at 1e-10, identical mesh, volumes to 6.0e-14 after VOLFIT; W: 109,240 wedges, 0 quality failures. It passes today with the stock tolerance and budget (its estimate 6.25e5 is under 2e7), so its CPU time is what fix C changes (63.7 to 2.2 s). Between them, the generated N = 9 lattice (554,827 hex at 0.3) is the last size that plans with the stock IIA; N = 11 is the first refusal.

## 5. What this does not settle

- No 17x17 run with the stock binary meshes. Every mesh relies on three overrides; the first is the fix in progress, the other two are findings. Whether lifting the IIA cap is safe (optimality of the intervals, time on larger components) is untested beyond identical hashes at 1 and N threads for the hex run.
- The wedge route was run once on the mini and once on the 17x17; thread determinism, `mesh.to_poly`, export and the OpenMC point comparison (the W5 transport pattern) were not run for either. "Against OpenMC" here means the analytic volumes the deck defines.
- Gap-cell aspect ratio is not measured. Quality is measured only through the `openfoam` profile.
- Not run: the hex-lattice decks, `beavrs-assembly`, definition B, a stock-binary 17x17 at 1e-10, a `mesh.auto` strategy for the wedge route, other axial layer counts (a different layer count changes both cells and quality).
