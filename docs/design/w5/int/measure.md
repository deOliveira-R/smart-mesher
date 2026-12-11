# W5-INT-MEASURE: report (no product code)

Base: `0e14b968` (W5 base). Comparison commit: `673fd1b` (W4 INT). Machine: Darwin arm64, 10 cores,
shared with other agents (load average 40 to 540 during the runs). Harness and scripts:
`docs/design/w5/int/measure-scripts/` (`measure_pin.rs` is copied into `crates/sm-mesher/tests/` to run and
removed again; `runall.sh`, `timecli.sh`, `ab.sh`). Raw logs: `/private/tmp/claude-501/s/606246766085/scratchpad/w5int-measure-*.log`.

Profile for every number below: the `test` profile with `opt-level=3`, `debug-assertions=true`,
`overflow-checks=true`, `debug=line-tables-only`, `CARGO_INCREMENTAL=0`. This is not `--release`
(no assertions off). At the W5 base it is `Cargo.toml`'s `[profile.test]`. `673fd1b` has no such
section (its tests were unoptimized), so the same four settings were given there as
`CARGO_PROFILE_TEST_OPT_LEVEL=3 CARGO_PROFILE_TEST_DEBUG_ASSERTIONS=true CARGO_PROFILE_TEST_OVERFLOW_CHECKS=true CARGO_PROFILE_TEST_DEBUG=line-tables-only`.

## 1. MEASURE fields on the w4_poly mesh (W5 base)

The mesh is the all-tet mesh of `tools/w4_poly.smesh` (OpenMC `pin` deck, 6+30 intervals per circle,
curvature tol 0.0025). The harness re-runs the same script text through `model.import_openmc`, `mesh.auto tet`,
`mesh.run` and reads `sm_poly::dual_eligibility` and the two list functions. Cross-check: the milestone
test itself prints `NOTE Q1 eligibility: 9056 non-Delaunay faces of 113300, 8833 outside circumcentres of 57145 tets`
and its `h_tet` / `h_mesh` hashes equal `PINS` (`7a49f60f...`, `2d851769...`).

| field | value |
|---|---|
| tets / interior faces | 57145 / 113300 |
| `non_delaunay_faces` | **9056** (7.99%), same as `673fd1b` |
| `outside_circumcentres` | **8833** (15.46%), same as `673fd1b` |
| `outside_circumcentres_domain` | 11917 (20.9%; 3084 more than the own-wall count) |
| `interface_non_delaunay_faces` | 3491 (38.5% of the non-Delaunay faces) |
| `wall_triangles` | 11910 |
| `encroached_wall_triangles` | 8289 (69.6% of wall triangles; scout said 70%) |
| `encroached_near_ties` | 288 |
| `reflex_wall_edges` (185 degrees) | 6408 pairs on 5061 vertices |
| encroacher kind | 7581 by a wall node, 708 by an interior node |
| encroached faces on region interfaces | 7638 of 8289 |
| encroached faces with a corner on a reflex-edge vertex | 7674 of 8289 (all 7581 wall-node cases, plus 93 interior-node cases) |

The a1 baseline (9056 / 113300 / 8833) is reproduced exactly at the W5 base: pin these values in
`milestone_w4_poly.rs` as the plan says. `circumcentric` is refused with "9056 non-Delaunay interior face(s), 8833 tet(s) with an outside circumcentre".
Log: `w5int-measure-pin-m4-none.log`.

## 2. CONFORM-B acceptance 6 (pin deck, facet 0.02, protect; cap 2e6 tets or 600 s)

Result: **not reached** (OR-al, OR-am). The tet cap is exceeded by the first mesh, before any protection round.
`mesh.run conform` has no cancellation, so the 600 s clock was never the binding one (every run below finished in under 600 s).

How "facet size 0.02" was set (none of this is the W4 milestone's hand-set intervals, which the loop cannot refine):
`c<k>`: `mesh.size` k on the fuel, void and clad volumes (every edge of them), 0.15 on the water, no `mesh.intervals`;
`u02`: `mesh.size 0.02` on all four volumes (the scout's timeout case). All through `model.import_openmc`.

| deck | conform | tets | nodes | mesh.run s (loaded) | encroached | by interior node | by wall node | non-Delaunay | interface non-Delaunay | outside circ. | reflex edges |
|---|---|---|---|---|---|---|---|---|---|---|---|
| m4 (milestone) | none | 57145 | 10160 | 3.6 | 8289 | 708 | 7581 | 9056 | 3491 | 8833 | 6408 |
| c08 (0.08) | none | 90072 | 16109 | 2.0 | 9313 | 284 | 9029 | 12346 | 3947 | 9337 | 8153 |
| c04 (0.04) | none | 421448 | 72432 | 13.3 | 12445 | 5599 | 6846 | 41446 | 1682 | 13138 | 715 |
| **c02 (0.02)** | none | **2103112** | 357345 | 84.8 | 20508 | 20484 | 24 | 205897 | 154 | 20393 | 0 |
| **c02 (0.02)** | protect | **2103112** (round 0 kept) | 357345 | 59.1 | 20508 | 20484 | 24 | 205897 | 154 | 20393 | 0 |
| u02 (uniform 0.02) | protect | 3082370 (round 0); round 1 4083125 | 561806 | 217.2 | 18750 | 18739 | 11 | 278969 | 151 | 18689 | 0 |

- 0.02 facets on the cylinders give 2.10 M tets, over the 2e6 cap by 5%; uniform 0.02 gives 3.08 M. Cap exceeded: "not reached".
  The nodes grow 35x from the milestone mesh (10160 to 357345), which is the draft's "about 25x" estimate, now measured.
- With the default tet scheme the failure at gap scale is interior encroachers: 20484 of 20508 encroached wall triangles are
  encroached by an interior node, so surface refinement cannot cure it (CONFORM-B's own documented limit).
- Protection on the loop as shipped, at every scale (`mesh.run conform` with `delaunay` off): `kept_round` 0, i.e. no round
  beat the unprotected mesh. m4: round 1 has 214009 tets and 14238 encroached (from 8289); c08: 292948 tets and 17013 (from 9313);
  c04: 919184 tets and 15972 (from 12445). Round 1 creates interior encroachers (708 to 3062, 284 to 6963, 5599 to 15571).
  The loop then stops on `refinement_point_cap` (20000) because it accumulates points across rounds (8289 + 14238 > 20000).
  Circle edges with user intervals (m4) are not refinable at all (documented).
- `to_poly circumcentric` is refused at every row (strict gate).

### With the CONFORM-A/C scheme options (`delaunay`), evidence only

Same decks with `mesh.scheme(... tetmesh, params {delaunay: ...})` before `mesh.auto`. `restore` (CONFORM-A) changes only
m4 (9056 to 8295 non-Delaunay, interface non-Delaunay 3491 to 3727); c08 and c04 give byte-identical mesh counts to the default. `protect`
(CONFORM-C: protect interior points, then restore) removes every interior encroacher:

| deck | conform | tets | encroached (all by wall nodes) | non-Delaunay | interface non-Del. | outside circ. | reflex edges | mesh.run s |
|---|---|---|---|---|---|---|---|---|
| m4 | none | 57171 | 7616 | 8635 | 4410 | 8476 | 6408 | 2.6 |
| m4 | protect | 57171 (round 0 kept) | 7616 | 8635 | 4410 | 8476 | 6408 | 33.2 |
| c08 | protect | 662748 (kept round 2) | 1382 | 56387 | 240 | 1002 | 503 | 45.9 |
| c04 | protect, 6 rounds | 749367 (kept round 6) | 281 (338, 292 ... falling slowly) | 60718 | 30 | 246 | 68 | 188.5 |
| c02 | none | 2088792 | 59 | 154353 | 0 | 53 | 0 | 39.3 |
| c02 | protect | 2088792 (round 0 kept) | 59 | 154353 | 0 | 53 | 0 | 68.6 |

Even then `to_poly circumcentric` stays refused: non-Delaunay faces remain in the thousands (3.7% to 7.6%) at every scale
(154353 at 0.02). The wall encroachers go to 59 at 0.02 but only because the first mesh is already at gap scale.
For c02 the loop's round 1 re-mesh has only 60159 tets (versus 2088792 in round 0) after 59 refinement points, while c04 and c08 grow
(417629 to 674051, 90010 to 282273). This looks like the re-mesh not keeping the `mesh.size` volume requests at 0.02. I did not isolate it (outside a report-only task);
it is a W6 lead for `conform_loop` (`crates/sm-mesher/src/mesh_ops.rs:471`). Logs: `w5int-measure-pin-*-dprotect.log`, `*-restore.log`.

## 3. Post-CONFORM residual and whether it is reflex-bound (evidence only; E4: VORO-CLIP not needed)

- Milestone mesh (m4, intervals fixed): the residual is reflex-bound. All 7581 wall-node encroachers (and 7674 of 8289 triangles) have a corner
  on one of the 5061 reflex-edge vertices; 0 wall-node cases are away from a reflex edge. The 708 interior-node encroachers are CONFORM-C's.
  With `delaunay: protect` the residual is 7616, all by wall nodes, all 7616 touching reflex vertices. The loop cannot shrink it
  (round 1: 11625 encroached) because circle intervals are user-fixed and the 185-degree reflex edges sit on the 36-gon facets themselves.
- Gap-scale decks: the reflex-edge count falls with facet size (6408 at m4, 8153 at c08, 715 at c04, **0** at c02 and u02), and the residual
  stops being reflex-bound. At c04 with `protect` (6 rounds): 281 encroached triangles, **0** touch a reflex-edge vertex (68 reflex pairs remain elsewhere);
  at c02: 59 encroached, 0 touch reflex vertices, reflex edges 0.
- Reading: on a round pin the reflex edges are the facet-to-facet corners of the polygon approximation. They disappear once facets are fine enough
  that the dihedral between neighbours is under 185 degrees (about c04 and finer), at 6x to 35x the tets. The remaining blocker of the strict
  circumcentric gate at gap scale is non-Delaunay faces (3.7% to 7%), which CONFORM-A's restoration does not clear on the pin deck, not reflexness.
  Under E4 (hex/polar is the transport mesh for the pin) none of this is needed; it is evidence for W6 only.

## 4. Wall times of the W4 milestones, `673fd1b` vs the W5 base

Same machine, same explicit profile (see top). The machine was heavily loaded by other agents, so wall times swing 2x to 3x between
runs of the same binary; user CPU is steadier but includes the thread pool. Each milestone ran twice per commit
(first / second run; the A/B pair below was run alternately to cancel load).

| milestone test | tests | `673fd1b` wall s (run1 / run2) | W5 base wall s (run1 / run2) | `673fd1b` user CPU s | W5 base user CPU s |
|---|---|---|---|---|---|
| `milestone_w4_poly` | 1 | 321.6 / 99.5 | 433.5 / 169.5 | 368.7 / 266.5 | 453.1 / 342.2 |
| `milestone_w4_regions` | 4 vs 5 | 51.5 / 16.7 | 90.1 / 31.6 | 74.1 / 49.3 | 89.0 / 45.5 |
| `milestone_w4_pin` | 2 | 22.0 / 12.8 | 47.2 / 23.0 | 10.1 / 6.6 | 14.0 / 7.8 |

The test files are not the same code (the W5 versions have +385 lines of rows, and `regions` gained a test), so those rows measure
test plus product. The Python leg dominates `milestone_w4_poly` (380 s of 432 s in the loaded first W5 run). The product-only comparison uses
the unchanged scripts through the built `smesh` binary (`--memory run tools/w4_poly.smesh`, 5 alternating pairs, `ab.sh`):

| `tools/w4_poly.smesh` via `smesh` | `673fd1b` | W5 base |
|---|---|---|
| user CPU s (5 runs) | 9.81, 9.62, 9.78, 9.72, 9.87 (mean 9.76) | 11.45, 11.89, 11.22, 11.37, 11.45 (mean 11.48) |
| real s | 6.21, 5.28, 5.29, 5.28, 5.54 | 7.14, 7.84, 5.76, 5.88, 6.42 |
| `h_mesh` | `2d851769...` | `2d851769...` (identical) |

W5 is **+17.6% user CPU** on the poly pipeline (consistent with sm-fmath routing; the plan's estimate was 1.1x to 1.7x per call).
`tools/w4_pin_ogrid.smesh` (0.25 s) and `tools/w4_pin_enclosed_hex.smesh` (0.07 s CPU) show no measurable change and identical `h_mesh` hashes
at both commits (`w5int-measure-cli-673.log`, `...-w5.log`). `tools/w4_regions.smesh` changed between the commits, so it has no script-only pair.
The third-party-load caveat applies to the wall column; the CPU column and the `ab.sh` pairs are the comparison to trust.
