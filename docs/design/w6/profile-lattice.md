# W6-0a: profile of the lattice mesh run (W6-BL-24)

Base commit `d3f5e011` (main `d473ed90` plus the W6 rulings). Question from ruling F1: do the lattice and assembly OpenMC decks time out
because (A) every lattice cell is meshed again as its own B-rep copy (instancing is not wired), or (B) the size fields are slow
(`Local::size` in `crates/sm-sizing/src/curvature.rs` and the thickness field loop over every feature per query)?

Short answer: the 240 s timeouts are neither A nor B first. They are a third thing (C): the interval solver integrates the size field along
every edge to a relative tolerance of 1e-10, and the field has kinks, so each edge costs about 9,000 size-field queries. On top of that each
query is slow (B). Instancing (A) matters for the next step, meshing runs that do get past the planner, and for full-core scale. Numbers below.

## Method

- Binary: `cargo build --release -p sm-cli` (release, macOS arm64, 10 cores), `CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`.
- The machine was shared with other agents: load average 350 to 800 on 10 cores for the whole run. Wall times are therefore inflated by 2x to
  10x and noisy. **Where it matters I quote CPU seconds ("user", from `getrusage`), which are stable to about 10 to 20 %.** Wall times are marked "wall (loaded)".
- The tool prints only at the end of a script (no stage timer), so stage time came from three sources, all reported as such:
  1. Cumulative script prefixes, each in a fresh process (import; import + size set-up; + `mesh.auto`; + `mesh.run`; + `mesh.to_poly`).
  2. `sample <pid>` (macOS stack sampler, 1 ms) on the running process, attributed by inclusive frames (`sampan.py` in the scratchpad, outermost frame match).
  3. A temporary, uncommitted instrumentation patch (timers around each scheme `generate` call, plan, size-field build; counters in
     `Local::size` and `edge_size_goal`). Patch: `/private/tmp/claude-501/s/606246766085/scratchpad/w60a1-PROFILE-LATTICE-instrumentation.patch`
     (plus `...-prof.rs`). It was reverted; the worktree is clean apart from this file. The counters were checked against the sampler where both exist.
- A "B prototype" was also built in the same temporary patch: `Local::size` evaluates `Graded` first, then skips every feature whose lower
  bound `h_min_feature + grade * distance_to_feature_box` cannot beat the value found (still a linear loop over features, no tree). Verification
  mode ran both paths on 25.8 M queries: 192 differed (7 in a million), because the box used was the box of the feature's samples, not its exact box.
  So it is a measurement of the cost, not a finished fix. With it the mesh differs by 51 tets of 3.67 M.
- Size settings. `mesh.auto` with no size fails on the 12 degree surface-triangle gate (the 0.0084 cm fuel gap), so every run needs a field:
  - "scout setting" = what the W5 scout used (`docs/design/w5/int/intake-scout.md` line 10): `mesh.default_size(function: "curvature", params: {tol: s/200, h_max: d/8})`
    with s = smallest bbox extent (0.8192) and d = model diagonal (mini 20.70, 17x17 36.30): `tol 0.004096`, `h_max 2.5878` (mini) and `4.5374` (17x17). Strategy `tet`.
  - "success setting" = the smallest I found that meshes the gap: `thickness {k: 0.25, tol: 0.00035, h_max: 0.65}` (the tol advised in `thickness.rs` docs). It needs a short deck, because with z = +-10 it asks for 9.4e7 cells (budget 2e7).
    So the series below uses lattice decks I generated (`gen_deck.py`: same universes, pitch 1.26 and materials as the corpus decks, N x N, guide tube in the centre, z = +-0.5). The generator reproduces `openmc-mini-3x3` byte for byte at N=3, z=+-10.
- Interval-goal tolerance: the env var `SM_PROF_GOAL_TOL` (instrumented binary only) replaces the 1e-10 in `edge_size_goal`; "1e-4" is used where I say so.
- Commands (scripts copied to `docs/design/w6/profile-lattice/` with the instrumentation patch; first run from the scratchpad): `gen.py <deck> <size> <upto>` writes the cumulative scripts, `stagerun.py <dir> <script> <binary> <timeout>` runs one
  (`smesh --json run`) and prints wall, user CPU, prints, and the PROF lines; `sample <pid> 10 -file ...` at the timeout. Decks: `SM_REFCORPUS_DIR=/Users/rodrigo/.cache/smart-mesh/refcorpus` (`openmc-mini-3x3`, `openmc-assembly-17x17`, `beavrs-assembly`), `tools/w4_regions.smesh`.
  The cap was 20 minutes per run (1200 to 1226 s); runs that hit it are marked TIMEOUT and were sampled just before the kill.
- Logs: `/private/tmp/claude-501/s/606246766085/scratchpad/w60a1-PROFILE-LATTICE-{mini-goaltol,scaling,assembly17}.log`, `...-mini-auto.sample.txt`, `...-assembly17-t1200.sample.txt`.

## 1. Counts

| deck | cells x universes | V / E / F / volumes (after import) | curved features in the size field | graded samples (one build) | notes |
|---|---|---|---|---|---|
| `tools/w4_regions.smesh` (scripted 3x3) | 9 pins, one `lattice` copy chain | 117 volumes after `subdivide_pin` | none (constant size 0.3) | none | 249 surface jobs, 45 of them copies; 838 curve jobs, 132 copies |
| `openmc-mini-3x3` | 9 cells, 2 universes (8 fuel pins, 1 guide tube) | 84 / 142 / 120 / 35 | 78 | 10,894 | the W5 table says 136/194 for V/E; I count 84/142 right after import |
| generated N=2, z 0.5 | 4 cells, 2 universes | 40 / 66 / 53 / 15 | 33 | 4,609 | |
| generated N=3, z 0.5 | 9, 2 | 84 / 142 / 120 / 35 | 78 | 10,894 | |
| generated N=5, z 0.5 | 25, 2 | 220 / 378 / 332 / 99 | 222 | 31,006 | |
| `openmc-assembly-17x17` | 289 cells, 2 universes (264 fuel pins, 25 guide tubes) | 2,332 / 4,074 / 3,716 / 1,131 | 2,526 | 352,798 | |
| `beavrs-assembly` | (not meshed) | 40,533 / 79,607 / 50,282 / 12,043 | n/a | n/a | import only |

Distinct universes are 2 in every OpenMC deck here, so "copies per universe" is 4.5 (3x3) and 144.5 (17x17). Surfaces meshed: one `trimesh` call per face
(120 in the mini, 332 at N=5, 3,716 in the 17x17), curves one job per edge. In the successful runs **no job is a copy**: 0 of 120 surfaces and 0 of 35 volumes
(N=3) are taken from another cell. The scripted lattice has copies (45 of 249 surface jobs) only because its `model.copy(..., lattice:)` history records them; the OpenMC import does not.
Size-field queries and features per query are in section 3.

## 2. Wall time by stage

Import, imprint and merge are not the problem (the importer builds the B-rep with the lattice already merged; there is no separate imprint stage in `import_openmc`).

| stage (CPU s unless noted) | scripted 3x3 | mini-3x3 | 17x17 | beavrs-assembly |
|---|---|---|---|---|
| `import_openmc` (user) | n/a | 0.1 | 0.9 (wall 2.1) | 44.3 (wall 137, loaded) |
| scripted model: copy, imprint, merge, `subdivide_pin` x9 | 0.4 (wall 0.6) | | | |
| size set-up (`size_field` build) | 0 (constant) | 0.25 (wall) | about 10 each, built twice by `mesh.auto` (wall 25 to 55 loaded) | n/a |
| interval solve (plan), scout setting | 0.03 | 21.0 wall loaded; 3.96 M queries (1e-10) | **not finished in 20 min**, 290 to 790 CPU s | n/a |
| **control: constant size 0.3**, whole `mesh.auto(tet)` run, no curvature/thickness field | | 0.6 CPU (0.3 wall); refused at the 12 degree tri gate, Volume#7 | 19.7 CPU (21.5 wall); refused at the same gate, Volume#7 | n/a |
| same decks, scout curvature setting, whole `mesh.auto(tet)` run | | 233.8 CPU (111.1 wall); refused Volume#6 | more than 290 CPU, plan not finished (sampled at t=90 s, killed) | n/a |
| plan, goal tolerance 1e-4 | | 0.07 wall (29 k queries) | 60 total CPU for the whole refused run (275 k queries) | n/a |
| curve meshing | 0.8 thread-s | 0.03 | not reached | n/a |
| surface meshing (scout setting, 3 passes) | 0.01 | about 215 to 260 CPU, 95 % in the size field | not reached | n/a |
| volume meshing | 0.02 | not reached (fails the tri gate first) | not reached | n/a |
| export | measured with the project, see section 6 | | | |

The scripted 3x3 is fast end to end (3.4 s wall for model + `mesh.auto(hex_only)` + `mesh.run`, 1,998 cells), so it does not show the problem; its size is constant and the lattice copies are real copies.

**Constant-size control (review re-run, `mesh.size(targets: all volumes, size: 0.3)` then `mesh.auto(strategy: "tet")`, release build of d3f5e011, load about 915 on 10 cores).** Both OpenMC decks get through import, planning and into surface meshing at constant size and are then refused by the 12 degree triangle gate, so this is a control for the time to that point, not a full meshing run. Mini: 0.6 CPU s. 17x17: 19.7 CPU s (21.5 s wall). With the scout curvature field the same two decks take 234 CPU s (mini, 390x more) and more than 290 CPU s without finishing the plan (17x17, at least 15x more). The 17x17 deck has the same 289 copies and the same B-rep in both runs, so the copies cost about 20 CPU s and the rest is the size field. Log: /private/tmp/claude-501/s/606246766085/scratchpad/w60a1-PROFILE-LATTICE-review.log. Limits: the two runs are not meshed to completion (both stop at the tri gate), and the constant size 0.3 differs from the scout size, so the cell counts differ.

**Mini-3x3, scout setting, whole `mesh.auto` run** (reference, baseline binary): 90 to 110 s wall, 258 CPU s, then refused with "tri min angle 4.0 deg < 12" at Volume#6. The 12 degree refusal is real, not a timeout, so the mini never reaches volume meshing at this setting.
Of the 258 CPU s, the sampler at t=40 s (during surface meshing) put 94.9 % of busy time inside `SizeField::size` (74.0 % `Local::size`'s feature loop, 18.8 % the kd-tree `Graded::query`), 97.6 % inside `trimesh`, 77.8 % in its CDT `optimize`.
The surface wave ran 358 `trimesh` calls for 120 faces: the driver re-generated the whole surface wave 3 times after rejections. That multiplier is in every failing run.

**17x17, scout setting.** The sampler at 45 s and at the 1,200 s cap both show one thread (the others idle) inside `Planner::sizing_constraints` -> `geom::edge_size_goal` -> `Local::size`: 96.1 % of busy samples in the size field, 90.3 % in the `Local::size` loop, none in any scheme. So the "timeout in meshing" is a timeout in planning, before any surface is meshed.

**Successful runs (success setting, generated decks, goal tolerance 1e-4, `mesh.auto` + `mesh.run`, no export), baseline binary:**

| N (cells) | tets | user CPU s | CPU s per cell | wall s (loaded) |
|---|---|---|---|---|
| 2 (4) | 549,078 | 117 | 29 | 80 |
| 3 (9) | 1,292,651 | 359 | 40 | 237 |
| 5 (25) | 3,672,118 | 1,169 | 47 | 572 |

Stage split of the N=3 run (sum of job times over threads, loaded, `mesh.auto` scratch pass): plan 0.8 s, size-field build 1.5 s, curves 0.0, surfaces 33.5 s of wave wall (trimesh 300 thread-s), volumes 77.2 s of wave wall (tetmesh 818 thread-s). `mesh.run` repeats the same: surfaces 37.2, volumes 79.6.
Sampler on N=2 at three moments: the surface wave is 94 % size field; the volume wave is 99 % inside `tetmesh`, of which 14 to 16 % is the size field. Weighted by thread time, the size field is about 36 % of the generation work (a lower bound; the 1.9x of section 4 implies about 50 %).
`mesh.to_poly` adds 44 CPU s at N=2 (117 -> 161, 27 %) and about 54 CPU s at N=3 (359 -> 413, 13 %).

## 3. Size-field work

| run | queries | features in the field | features passing the box test, per query | features that gave a candidate, per query | per query CPU (est.) |
|---|---|---|---|---|---|
| mini, scout setting, 3 passes | 25.7 to 29.7 M | 78 | 40.7 | 39.8 | about 8 us |
| generated N=2 / N=3 / N=5 | 4.45 / 10.44 / 29.61 M (per pass) | 33 / 78 / 222 | 31 / 42 / 56 | 23 / 30 / 36 | |
| 17x17, scout setting, goal 1e-4 | 0.275 M (plan only) | 2,526 | 824 | 624 | about 150 us |

Why the box test does not help: each feature's box is padded by `eps = (h_max - h_min)/grade` (grade 0.5), which is 9 cm at `h_max 4.54`, so the box covers the whole 21 cm assembly. With the success setting (`h_max 0.65`) the reach is 1.3 cm and the count stays near 36 per query as N grows, which is why the cost there is linear in cells. With the scout setting the count grows with the number of cells, so the cost is quadratic in cells (queries x reach).

The queries are the same in the two passes (`mesh.auto` scratch and `mesh.run` both did exactly 10,439,299 for N=3, 29,609,395 for N=5): `mesh.auto` is a full dry-run mesh, so every run that calls `mesh.auto` then `mesh.run` pays the generation twice.

### The interval solver (C)

`geom::edge_size_goal` integrates `ds/h` over each edge with 5-point Gauss panels, doubling the panel count (to at most 2^14) until two estimates agree to 1e-10. The field is a minimum of terms, so it has kinks and the doubling goes deep.
Mini (142 edges, three plan passes = 426 goals):

| goal tolerance | size queries in the plan | plan wall, loaded |
|---|---|---|
| 1e-10 (now) | 3,961,560 (9,300 per goal) | 21.0 s |
| 1e-6 | 144,600 | 0.41 s |
| 1e-4 | 29,400 | 0.07 s |
| 1e-2 | 25,560 | 0.37 s (noise) |

17x17, 4,074 goals: at 1e-4, 275,160 queries (67 per edge), plan done and the run refused for 7.34e7 cells > 20 M. At 1e-10 (bounded-loop binary): 14.7 M queries and 1,735 of the 4,074 edges after 1,224 s wall / 292 CPU s, about 8,500 queries per edge, so about 34.5 M queries in all.
Baseline cost per query on the 17x17 is about 150 us (the same plan took 60.5 CPU s at 1e-4 against 22.6 CPU s with the bounded loop, 275 k queries), so the 1e-10 plan would need about 34.5 M x 150 us = 5,000 CPU s, single threaded: about 85 minutes. That matches the observation (no tick after 2 M queries in 294 CPU s; 790 CPU s on an earlier run).

## 4. B prototype (bound loop, no tree)

| run | baseline | bounded loop | factor |
|---|---|---|---|
| mini, scout setting, 3 pass failing run (CPU s) | 215 to 260 | 68.7 | 3.1 to 3.8 |
| N=3 success, full `mesh.auto` + `mesh.run` (CPU s) | 359 | 188 | 1.9 |
| N=5 success (CPU s) | 1,169 | 602 | 1.9 |
| 17x17 plan only at goal 1e-4 (CPU s, whole refused run) | 60.5 | 22.6 | 2.7 (plan part about 7x: 150 -> 19 us per query) |
| features evaluated per query, 17x17 | 624 | 5.8 | 108 |

After the bound, the remaining per-query cost on the 17x17 (about 19 us) is the linear loop over 2,526 features (the bound itself) plus `Graded::query` (11 % of busy). A box tree over feature boxes (or a loop over a feature list pruned by the `Graded` value) would cut that to the few features that can win, so close to the mini's 2.4 us per query. That is an estimate, not a measurement.

## 5. Reading

Gains as a factor on the 17x17 run, each measured or estimated from a measurement, applied alone to the 17x17 deck at the scout setting:

| change | what it fixes | factor on the 17x17 plan phase (the part that times out) | factor on a run that gets through (N=3, N=5 success decks) |
|---|---|---|---|
| (C) goal tolerance 1e-10 -> 1e-4 | the "timeout" | 125x fewer queries (34.5 M -> 0.275 M): 85 min -> 45 s CPU, then a typed refusal for the cell budget | none (plan is under 1 % there) |
| (B) bounded loop over features (measured) | per-query cost | 7x per query (150 -> 19 us); about 50x per query with a tree (estimate) | 1.9x end to end (measured), 3x on the surface wave |
| (A) mesh each universe once and copy | number of generated entities | none (the planner times out before any entity is meshed) | upper bound on the generate stage: copies / universes = 4.5x (3x3), 144x (17x17) |
| mesh.auto reusing its scratch mesh in `mesh.run` | double generation | none | up to 2x |
| no re-generation of passed faces after a rejection | failing runs only | none | 3x on the failing mini; 1x when nothing is rejected |

1. **The timeout is (C), then (B).** The constant-size control backs this: with the size field removed, the same 17x17 deck reaches surface meshing in 19.7 CPU s and the mini in 0.6 CPU s, against more than 290 CPU s and 234 CPU s with the scout curvature field. Copies of the geometry alone (A) therefore cost about 20 CPU s on the 17x17, an upper bound for what A could save before the gate; the size field accounts for at least 270 CPU s of the difference. On the 17x17 at the scout setting 96 % of busy time is the size field in the interval solver, 0 % in any scheme, and the same deck, with the same 7.3e7-cell plan, is refused by the budget in about a minute once the goal tolerance is loosened. So the decks W6-BL-24 calls "timeouts in meshing" are, for the ones I could run (mini-3x3, 17x17), "needs more than 20 M cells at this size, discovered after an estimated 85 minutes" (extrapolated, section 3; no run was left to finish). The three hex decks and `beavrs-assembly` were not run (see below); their scout timeouts at 240 s are also in the `curvature` pass, which is the planner path, so I expect the same.
2. **(B) is a constant-factor and a growth fix.** At the scout setting the cost per query grows with the number of cells (the reach covers the assembly), so the size field is quadratic in cells; at a short reach it is linear. A box or bound structure removes that growth. Measured end-to-end gain is 1.9x on runs that mesh and 3x on the surface wave, because the volume (tet) meshing is the other half: tetmesh is 99 % of its own wave and only 14 to 16 % of that is the size field.
3. **(A) is the only change that makes cost grow with distinct geometry instead of with cell count.** The jobs scale roughly linearly in cells (29, 40, 47 CPU s per cell at 4, 9, 25 cells; some superlinear growth, part of it load noise), no cell is shared, and for the 17x17 the generate stage would shrink by up to 144x. After that the work that still scales with total cells is the commit of the cells into the mesh, `mesh.to_poly` (13 to 27 % of the run today) and export, so the end-to-end gain of A is capped at about 4x to 8x until those are copy-aware too (1 / (0.13 to 0.27) = 3.7x to 7.7x). Whether commit and `to_poly` can be copy-aware is not known from this measurement.
4. **Other costs that dominate somewhere:** the 3x replan after a rejection (358 `trimesh` calls for 120 faces); `mesh.auto` as a full dry run (2x); `size_field` built twice per `mesh.auto` (counter 156 vs 78 features; about 10 CPU s each at the 17x17); import of `beavrs-assembly` at 44 CPU s for 12,043 volumes (13.5x the faces of the 17x17 cost 49x the time, so the import grows faster than linearly).
5. **Theme decision.** A W6 theme "cost proportional to distinct geometry" needs A. But on the evidence here the first W6 step is (C) (a typed refusal in seconds instead of an estimated 85 minute plan), then B (the growth term), and only then does A show on a deck that can be meshed. A and B are independent, and (C) is a small located change.

## 6. What I could not measure

- A successful 17x17 run. Every size setting I could mesh the gap with gives more than 2e7 cells on the real 17x17 (7.3e7 at the scout setting; the success setting would be about 4e7 tets at z +-0.5). The 17x17 numbers are therefore plan-only. The N=2, 3, 5 series is the stand-in; the extrapolation to 17 is by cell count and the reach argument, not a run.
- The three hex decks (`openmc-hex-*`, they need `options.bounds`, import 30 s per the W5 scout) and `beavrs-assembly` meshing (import only). Their cost shape should follow the 17x17 but I did not run them.
- Volume meshing at the scout setting: it never gets past the 12 degree triangle gate on these decks, so no volume time exists for that setting.
- Export in isolation. `smesh -p <project> export` and even `smesh -p <project> status` replay the stored script each time (about 80 CPU s for N=2); export of 549k tets to `.vtu`, `.smsh`, `.exo` cost 76, 82 and 77 CPU s against 80 for `status`, so the export itself is below the noise (a few seconds); file sizes 25.7 MB, 186.6 MB, 13.4 MB. The replay cost is its own finding for the project workflow (every CLI call re-meshes).
- Per-stage split inside `mesh_from_plan`: generate vs commit were not separated (both are in the "generate+commit" timer). Imprint and merge as separate stages exist only for the scripted lattice (inside the 0.4 s model build).
- A box tree. The prototype is a pruned linear loop; the tree factor is an estimate.
- Absolute wall times. The box ran at load 350 to 800; wall figures are 2 to 10x inflated. CPU seconds are quoted wherever a decision depends on them.
- Determinism of the bounded loop (it changed the mesh by 51 tets, see Method); the instrumented binary was never used for a pinned hash.
