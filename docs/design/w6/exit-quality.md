# W6-1 EXITQ: where the hex mesh is bad, which schemes make it, what the time goes to (mini 3x3)

Base `3d1357eb` (main). Deck `openmc-mini-3x3` (2 universes: fuel pin = fuel r 0.4096, gap to 0.418, clad to 0.475, water; guide tube = water r 0.56,
ring 0.56 to 0.6, water outside; the clad of the guide tube is empty; pitch 1.26; z = +-10; 35 volumes = 8 x 4 + 3). No instrumentation patch was applied; the binary is
`cargo build --release -p sm-cli` with `CARGO_PROFILE_RELEASE_DEBUG=line-tables-only CARGO_INCREMENTAL=0`, stock goal tolerance (1e-10), stock budget.
"Baseline" = exit-assembly script m6a: `size_thick_z.txt` (thickness k 0.25, tol 0.00035, h_max 0.65; 10 intervals on the 42 vertical edges), `mesh.auto(strategy: "default")`, `mesh.run`.
Scripts and drivers are in `exit-quality/` (section 7). Raw logs: `/private/tmp/claude-501/s/606246766085/scratchpad/exitq/mini/` (`<name>.smesh.prints.txt`).
Everything below is measured unless marked "inferred".

## Answers in short

1. **Mini at m6a has no fails** (all six `openfoam` metrics, 0 warn, 0 fail). Worst values: non-orthogonality max 65.2 (fail 70), skewness 1.76 (fail 4), interpolation weight min 0.126 (fail 0.05), cell determinant min 0.0092 (fail 0.001).
   The worst 100 non-orth faces are 10 places times 10 axial layers, all in the **moderator caps (water, `ogrid` "circle in a square")** of the four pins next to the guide tube (the pins whose circles have n = 48; the corner pins have n = 46), at the diagonal seam toward the cell corner (r = 0.70 to 0.76 from the pin axis) and at the top of the circle (r = 0.50).
   2,150 of 171,213 faces (1.3 %) are at or above 50 degrees, 1,000 at or above 60, none at or above 70. Without the z hint (m8) the same place class gives **7,007 fails (max 78.2)**; the worst 100 are in the two pins left and right of the guide tube, r = 0.486 (just outside the clad outer cylinder), angle 103 and 77 degrees.
2. **There is no paved face under `default`.** All 35 source caps of the mini are meshed by `ogrid` (`exact disk` on the fuel and guide-tube inner disc, `two concentric circles` on gap, clad and guide-tube ring, `circle in a square` on the moderators), the 35 top caps are copies, the 50 lateral faces are `map`. The "paved faces" in `exit-assembly.md` is not what the mini's plan shows (for the 17x17: not run, inferred equal because the same two universes). The structured route is already the one in use; what is left is its quality. Variants tried: orth relaxation helps a little, the rest is refused or worse (table in section 3).
3. **Run time: 98 % of the CPU is `Planner::sizing_constraints` -> `geom::edge_size_goal` -> the thickness size field**, and it runs twice (inside `mesh.auto`'s scratch plan and again in `mesh.run`). Surface meshing, the sweeps, validate and quality together are under 2 % (under 1 s). 7 of the 35 volumes are distinct shapes.
4. Circle divisions n = 46 / 48 (pins), 60 (guide tube) are **derived** by the ogrid balance rows from the wall-edge counts, not by the curvature tolerance (n = 46 gives a chord sagitta 0.00095 against tol 0.00035); the gap and the clad are one cell across; the run is single-threaded.

## 1. Where the failures are

Mini, baseline: cells 55,030 hex, validator clean, hashes 5d85000f4ebca9ec / 0faa4e3816471818 (equal to exit-assembly m6a_rerun).

| metric (`openfoam`) | faces/cells | mean | min | max | warn | fail |
|---|---|---|---|---|---|---|
| non_orthogonality | 171,213 | 5.29 | 0 | **65.2** | 0 | 0 |
| skewness | 171,213 | 0.038 | 0 | **1.76** | 0 | 0 |
| interpolation_weight | 171,213 | 0.472 | **0.126** | 0.5 | 0 | 0 |
| face_flatness | 171,213 | 1 | 1 | 1 | 0 | 0 |
| face_concavity | 171,213 | 0 | 0 | 0 | 0 | 0 |
| cell_determinant | 55,030 | 0.063 | **0.0092** | 0.161 | 0 | 0 |

The report gives at most 100 worst entries per metric (`worst_n`) with location, owner volume and the model entities nearby (`mesh.quality` fields `worst`, `clusters`); counts above a limit come from calls with a lowered `thresholds` limit (`q_loc.smesh`). `analyze.py` collapses the axial layers and gives the position in polar coordinates about the pin axis of the cell (centre cell (0,0) is the guide tube).

**Non-orthogonality, baseline, worst 100 = 10 places x 10 layers** (value equal in every layer of a place):

| rank | volume (region) | pin cell | r from axis | angle | value | scheme of the cap face |
|---|---|---|---|---|---|---|
| 1 to 3 | Volume#22, #38, #30 (water) | (-1,0), (0,1), (1,0) | 0.756 | 52.7, -142.7, 127.3 | 65.20 | `ogrid` circle in a square (Face#75, 135, 105) |
| 4 to 6 | same three | same | 0.703 | 59.2 ... | 65.09 | same |
| 7 to 9 | same three | same | 0.498 | 91.9 ... | 64.85 | same |
| 10 | Volume#14 (water) | (0,-1) | 0.676 | 29.2 | 64.41 | `ogrid` (Face#45) |

So the worst 20 faces are two layers of the three water cells (-1,0), (1,0), (0,1) at the diagonal seam toward the corner. All ten places are in the four moderator cells whose pin has n = 48 (next to the guide tube); the corner pins (n = 46) are below the 100th value 64.41 (inferred from the cut-off of the list). The fuel, gap and clad are not in the list. Clusters at a 60 degree limit (1,000 faces): the vertical corner edges of the water cells (Edge#86, 88, 129, 131, 167, 169), Edge#57 (the seam of the cylinder of pin (0,-1)).
Cells: cell_determinant worst 100 all in Volume#9, the guide-tube outer water (Face#28, `ogrid` circle in a square), at r = 0.607 to 0.638 from the guide-tube axis (angles 85.8, -4.2, 175.8, -94.2 ...): the strip between the 0.6 circle and the 0.63 wall is 0.03 wide, min determinant 0.0092. Skewness and interpolation weight were not localised (the lists are in the logs); the `face_flatness` and `face_concavity` lists are ties (all 1 and all 0) and carry no information.

**m8 (no z hint, 10 axial layers replaced by the field's 143 on the vertical edges)**: 602,173 hex, validator clean, non-orth max 78.17, **7,007 faces at or above 70** (also 20,735 at or above 60 and 46,332 at or above 50 of 1,817,880); skew max 1.82, interpolation weight min 0.118, cell determinant min 0.0173 (mean 0.60), no other fails. The 100 worst are all at r = 0.486 (just outside the clad cylinder r = 0.475, the first water layer) in Volume#22 (pin (-1,0), angle 103) and Volume#30 (pin (1,0), angle 77), near the clad cylinder faces Face#77 and Face#107; cluster: the cylinder seam Edge#57 with 143 of its 1,140 touching faces bad (enrichment 32), the guide-tube circles' vertices #37, #38. Where the other 6,900 are is not known (the list stops at 100). The `orth` relaxation does not touch these (section 3): 7,007 fails before and after.

## 2. Which scheme meshes each face today (default)

From `mesh.plan` of the baseline (`dump.smesh`): surfaces `ogrid` 35 (`how: intent#0`, written by `mesh.auto`), `copy` 35, `map` 50 (`imposed` by the sweeps); no pave, no submap, no trimesh. Volumes: 35 `sweep`.

| region (caps) | count | scheme | note | cells per layer (n of the circles) |
|---|---|---|---|---|
| fuel disc | 8 | ogrid "exact disk" | five-block disk | 362 (n 46) or 384 (n 48) |
| gap annulus | 8 | ogrid "two concentric circles" | **one ring** | 46 or 48 |
| clad annulus | 8 | ogrid "two concentric circles" | one ring | 46 or 48 |
| moderator, square with hole | 8 | ogrid "circle in a square" | two rings | 92, 96, 138 or 144 |
| guide tube inner disc | 1 | ogrid exact disk | | 645 (n 60) |
| guide tube ring 0.56 to 0.6 | 1 | ogrid two circles | one ring | 60 |
| guide tube outer water | 1 | ogrid circle in a square | strip 0.03 wide | 120 |

Why not another scheme: the plan rows of the 35 ogrid caps carry no alternatives (`mesh.auto` wrote them as intent); the evidence is E2, E3, E5, E9, E10 below. `map` and `submap` need a face with exactly one loop and four corners (annuli have inner loops; a disc has 1 corner),; `pave` fails on the guide-tube strip; `ogrid` accepts exactly discs, circle-in-square and two-circle rings (`sm-scheme-ogrid`).

### Attempts to force another route (all on the baseline, same size file; selection of the faces by area, `sel.smesh`)

| id | script | accepted? | cells | validator | non-orth max (fail) | skew max (fail) | interp. w. min (fail) | determinant min (fail) |
|---|---|---|---|---|---|---|---|---|
| base | `auto_default` | yes | 55,030 hex | clean | 65.20 (0) | 1.758 (0) | 0.1257 (0) | 0.00920 (0) |
| E1 | `ogrid` `orth: true` on moderator caps (9 faces) | yes | 54,430 hex | clean | **63.09** (0), mean 4.58 | 2.548 (0) | 0.0830 (0) | 0.01094 (0) |
| E7 | E1 plus `ogrid` `rings: 2` on gap, clad, guide ring | yes | 62,550 hex | clean | 63.09 (0), mean 4.06 | 2.548 (0) | 0.0707 (0) | 0.00334 (0) |
| E4 | `ogrid` `mode: "polar"` on the two disc classes | yes | 46,360 (46,270 hex + 90 polyhedra) | clean | 71.75 (**50**) | 1.95 (0) | 0.1257 (0) | 0.00418 (0) |
| E2 | `map` on gap, clad, guide ring | **refused** | | | | | | |
| E3 | `submap` on the same | **refused** | | | | | | |
| E9 | `map` on fuel and guide discs | **refused** | | | | | | |
| E10 | `submap` on the same | **refused** | | | | | | |
| E5 | `pave` on all 35 caps | **refused** | | | | | | |
| E6 | `pave` on all caps but the guide-tube water | yes | 127,790 hex | clean | 75.49 (**2,040**) | 1.49 (0) | 0.0380 (**80**) | 0.00074 (**480**) |
| E8 | `webcut_plane` of the 9 moderator volumes into 4 pieces by the two diagonal planes, imprint, merge, then default | yes (783 CPU s) | 94,500 (92,860 hex + 1,640 wedge) | clean | 77.57 (**190**) | 1.03 (0) | 0.108 (0) | 0.00073 (**20**) |
| W (m11) | trimesh on bottom caps, `sweep` on volumes | yes | 109,240 wedge | clean | **61.87** (0) | 0.536 (0) | 0.1484 (0) | 0.00454 (0) |

Refusal messages (exact): E2 "`mesh.auto` failed [failed]: `map` is not applicable to Surface(Face#17): map needs exactly one boundary loop (inner loops cannot be mapped)"; E3 same with "`submap` ... submap needs exactly one boundary loop (inner loops are deferred)"; E9 "`map` is not applicable to Surface(Face#8): 1 corners; map needs at least four", E10 "... submap needs at least four"; E5 "no applicable scheme for Surface(Face#28); tried ... pave ... Rejected after a Geometry failure in Generate: pave failed on Surface(Face#28) (Geometry): no convex all-quad mesh: the best corner sine found is 0.055" (Face#28 is the guide tube outer water, the 0.03 wide strip).
Reading: the structured route is `ogrid` and is already in use on all regions; `orth` gives a small gain on the moderator (65.2 to 63.1 max, mean 5.29 to 4.58; cell count -600), costs skewness (1.76 to 2.55) and interpolation weight (0.126 to 0.083), all still passing; on m8 it halves the count at 50 and 60 degrees (46,332 to 22,880 and 20,735 to 13,156) but leaves the 7,007 faces at 70 and above unchanged (their worst lie at the clad/water boundary layer, which `orth` keeps fixed: "keeps the boundary nodes"). Paving is worse than ogrid on every metric and doubles the cells. The diagonal-cut moderator (E8) gets map faces on 9 of the pieces but also pave and trimesh on others and is worse on non-orthogonality; it is one try (the cause of the 1,640 wedges and of its 13 minute CPU, 24 times the baseline, is not isolated). The wedge route has no fail and the lowest non-orth max but twice the cells.
Not tried: other `ogrid` `ratio`/`phase`, `orth` with a different count of azimuthal intervals, `model.subdivide_pin` on the moderator, user n on the circles (and so on the wall edges); the exhaustive question "can any structured mesh remove all 65 degree faces" is therefore open; E1 and E7 show the ogrid quad grid in the water cell stays near 63 degrees at the seam.

## 3. Run time

Prefix scripts (`timing.sh`: head + the first k statements, one after the other; user CPU seconds from `getrusage`, load average at the start). The machine was quieter than during the exit-assembly runs, load 217 to 104. The same baseline script run at load 280 to 420 took 69 to 80 CPU s (base runs in section 1) and the wall equals the CPU in every run: **the run is single-threaded**.

| script | adds | user CPU s | load at start |
|---|---|---|---|
| T0 | import (`model.import_openmc`) | 0.0 | 218 |
| T1 | size field setup and the 42 `mesh.intervals` | 0.2 | 218 |
| T2 | `mesh.auto(default)` (plan + scratch dry run) | **17.0** | 218 |
| T3 | `mesh.run` | **33.2** (mesh.run adds 16.2) | 199 |
| T4 | `mesh.validate` | 33.0 (adds about 0) | 161 |
| T5 | `mesh.quality` openfoam | 32.4 (adds about 0) | 126 |
| X1 | explicit `ogrid` on caps + `sweep` on volumes, **no `mesh.auto`**, then `mesh.run` | **16.4** | 104 |

(T4 and T5 are below T3 by noise; validate and quality cost under a second.) So mesh.auto costs 17.0 s and the run alone 16.4: **the dry run in `mesh.auto` repeats the work of `mesh.run`; writing the schemes by hand saves half**.
Sampler (`sample.sh`, `sampleparse.py`, T3 under macOS `sample`, 3,588 samples of 10 ms): of the main thread's 3,556 samples, `Planner::sizing_constraints` -> `geom::edge_size_goal` -> `SizeField::size` of the thickness field (`thickness::Both`, `PlanarThin::at`, `curvature::Local::min_with`) = 3,525 (**98 %**): 1,523 under `mesh.auto` (`AutoStrategy::choose` -> `scratch_plan`), 2,019 under `mesh.run` (`Driver::plan`). `Driver::mesh_from_plan` (surface meshing and sweeps) is 9 samples; `IiaSolver::solve` 6; the other 9 rayon workers are idle (sleeping). Per scheme (ogrid, sweep) is therefore not separable at this resolution: together under 1 s. The per-evaluation tolerance is `geom::edge_size_goal`'s (1e-10 here; exit-assembly m9 measured 63.7 s at 1e-10 against 2.2 s at 1e-4 with the same mesh, hashes equal; not re-measured here).

**Distinct shapes.** The deck has 2 universes: the pin universe makes 4 volumes (disc, gap, clad, water) and the guide tube 3, so 7 distinct volume shapes against 35 volumes (28 repeats, 80 %); 7 of 35 source caps; 142 edges, 84 of them circles or their copies. The meshes of the repeats are not identical though: the circle counts differ between pins (46 against 48) and so do the cells (fuel 362 against 384; water 92, 96, 138, 144), because the interval solver couples the pins through the shared walls. Instancing would therefore need the interval counts per pin type fixed first; what it would remove is repeated size-field evaluation for same-shaped edges (inferred, not tried).

## 4. Cheap things that make it worse or slower

- **Planned twice** (section 3): a hand-written scheme list halves the CPU (X1 against T3). Measured.
- **Plan is serial** (wall = user, the rayon workers sleep) although `sizing_constraints` is a loop over 142 edges whose size-field evaluations are independent (inferred).
- **Azimuthal divisions** (`dump_int.smesh`, planned intervals): all circles of one pin share n; pins at the corners n = 46, next to the guide tube n = 48, guide tube circles 60 (`why: derived`, requests: a `driver` row equal over two edges, ogrid `row over 2 edges, Eq 0` between the annulus circles and the water row "over 5 edges", `Ge 3/4` bounds). The wall edges of the caps (1.26 long) have 11 (4 of them), 12 (4), 9 and 15 intervals; the 46 = 11+12+11+12 fits the sum of four wall counts, which is how I read the water row "over 5 edges" (inferred, the row's coefficients were not printed). With the z hint the circles get n = 46/48; without it (m8) n = 34, 40, 42. The curvature tolerance 0.00035 would need n = 76 at r = 0.4096; at n = 46 the polygon area deficit 0.31 % is what exit-assembly saw (fuel -0.298 %), which `mesh.preserve_volume` removes. So the z hint and the wall counts, not the curvature rule, fix the circle resolution.
- **The gap is one ring, one cell across** (46 or 48 cells per layer; width 0.0084 against 0.056 along the circle, 2.0 along z: aspect about 7 in plane and about 240 with the layer). The clad is one ring (0.057 wide, in plane square, 35 with the layer). E7 (`rings: 2`) makes it 62,550 cells and lowers the determinant minimum (0.0092 to 0.0033).
- **Guide tube outer water** is a 0.03 strip inside a 0.6 circle and a 0.63 wall, 120 cells per layer: the worst cell determinants of the mini (0.0092, 10 places) are there; a paved version cannot be made at all (E5).
- **Moderator**: no irregular nodes (it is not paved); the irregularity is the ogrid diagonal seam, where the max faces are.
- The two counts 362/384 for equal fuel pins and 92/96/138/144 for equal water cells mean the plan is not symmetric across equal pins (n differs by the neighbour), which is also why the worst faces sit in four of the eight pin cells.

## 5. What this does not settle

- 17x17 not run: the plan (which schemes) and the quality localisation are measured on the mini only. Scheme choice is inferred to be the same.
- The worst 7,007 faces of m8 are localised only for the top 100 (the report stops there), the 1,270 faces of the 17x17 not at all.
- Which of the ogrid rows (balance, even sum, corner rule) fixes n = 48 against 46 was read from the request list only; the cause of the angle 103 / 77 degree seam failures in m8 is not isolated.
- E8's cost and wedge cells not explained; `subdivide_pin` on the moderator, ogrid `ratio`/`phase`, or an explicit n on the circles not tried.
- Timing is at load 100 to 220 (T runs) and 280 to 420 (earlier runs); user CPU moves by 2x with load here (69 to 80 s against 33 s for the same script). The split (98 %) is from one sampled run.

## 6. Recommendation (proposal, not measured except where stated)

Quality of the hex mesh:
1. Keep `ogrid`; it is already the structured route. Add `orth: true` on moderator caps as default in `default` (measured: mini max non-orth 65.2 to 63.1, mean 5.29 to 4.58, 0 fails either way) and look at the 70+ degree faces of the no-z-hint run separately: they sit in the first water layer at the clad cylinder and `orth` does not move them (7,007 both).
2. Fix the circle counts by hand (equal on all equal pins, a multiple of 4 and 8, from the curvature rule: n = 76 or 80 at r = 0.41): that removes the 46/48 split (equal pins, equal meshes, which also allows instancing) and puts the circle on the tolerance; whether it lowers the 65 degrees is **not measured** (proposal for the next run).
3. For a quality-asserting exit test use the wedge route (m11: 0 fails, max non-orth 61.9), or the hex route with the fails reported, not asserted.

Run time:
1. **Evaluate the size field once.** 98 % of the CPU is the thickness field evaluated in `edge_size_goal` from `Planner::sizing_constraints`, twice. Cache the plan between `mesh.auto` and `mesh.run` (measured gain on the mini: 33 s to 16 s with explicit schemes), then evaluate the 142 edges in parallel and in a fixed order (inferred 10x on 10 cores for that phase), then the goal tolerance (exit-assembly: 63.7 s to 2.2 s at 1e-4 with the identical mesh).
2. Reuse results for the 7 distinct shapes once the interval counts per pin type are equal (inferred).

## 7. Files in `exit-quality/`

`q.sh` (assembles head + parts and runs one script with CPU and load), `stagerun.py`, `head.smesh`, size files `size_thick_z.txt`, `size_thick.txt`, `size_thick_z_wedge.txt` (copied from `exit-assembly/`), `sel.smesh` (face classes by area), experiments `e_*.smesh` (orth, map, submap, polar, pave, pave2, rings2, explicit, split, mapdisc, submapdisc), parts `auto_default.smesh`, `run_info.smesh` (run, info, validate, quality with worst 100 and clusters), `dump.smesh` (plan rows with alternatives, face and volume geometry), `dump_int.smesh` (planned intervals), `q_loc.smesh` (non-orth counts at 50/60/70), `t_*.smesh`, `timing.sh`, `sample.sh`, drivers `exp.sh`, `round2.sh`, `round3.sh`, `round3b.sh`, `round4.sh` (the batches as they were run), analysis `analyze.py` (localisation), `summ.py` (metric tables), `sampleparse.py` (sample call tree to inclusive counts). Order of the runs: base, E1 to E5 (`exp.sh`), round2 (m8, m11, E6, E7), round3/3b (localisation, timing), sample, round4 (E8 to E10).
