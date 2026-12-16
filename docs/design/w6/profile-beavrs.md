# W6-8 BEAVRS-PROFILE: what stops the BEAVRS assembly from meshing, and where the time goes

Task: ruling F15 item 8, worker `BEAVRS-PROFILE`, base `3ce757aa`. Public deck only
(the BEAVRS OpenMC model of the corpus). No library code is committed. The instrumentation
and one prototype fix are uncommitted patches in `docs/design/w6/profile-beavrs/`.

## 0. Short answer

1. **Nothing meshes today, on any route, and the first blocker is not speed.** About half of the
   volumes cannot be swept (205 of 371 on the mini fixture). The cause is not one thing: pieces of
   different axial extent imprint each other's caps, and automatic sweep discovery handles only
   the simplest cap layouts. The 205 split into four groups (2.1b): (a) 72 with one bottom and
   one top face, where a vertex put on a cap edge by a neighbour has no vertical edge to follow;
   (b) 17 single-cap volumes whose columns have different lengths; (c) 63 with the same number
   of faces (more than 1) on both caps, which automatic mode never tries as sets; (d) 53 true
   many-to-one volumes with different cap face counts. The first failing volume on the full deck,
   Volume#277, is group (a), not a many-to-one case. Many-to-one cases are in the lowest zone
   (z < 35, Volume#394, 1 against 3 cap faces) and the highest (z >= 419, Volume#414, 2 against 1),
   so no axial zone meshes by itself.
2. **The tet route is refused over budget on every size setting tried (4.2e8 to 4.4e10 cells
   against a ceiling of 1e8)**, and it takes 35 to 268 s of wall (up to 1744 CPU s) to find that out.
3. **The wedge and hex routes would fit the budget** (about 1.6e7 to 8e7 cells, arithmetic from the
   17x17 exit run, section 2) once the volumes can be swept.
4. **The biggest time sink is a quadratic loop in the planner** (`classes.rs:131`). It is 78% of
   the wedge run (185 of 237 s) and 98% of the hex run. A bit-identical fix (prototype here) cuts
   `mesh.auto` from 185 s to 2.8 s. It does not make the deck mesh by itself: the run then fails at
   the first non-sweepable volume after 40 s.
5. **Proposed follow-up: one task, "BEAVRS-SWEEP"** (section 6).

## 1. Method and jobs

All timings are from c3-standard-8 on GCE spot (8 vCPU = 4 cores, Xeon 8481C), jobs of profile
`smart-mesh`, release binary built with `-C force-frame-pointers=yes`, `CARGO_PROFILE_*_DEBUG=line-tables-only`.
Instrumentation (`instrumentation.patch`): wall and CPU spans on engine, driver, planner, mesh ops
and auto, a 5 s dumper of span totals and RSS (`PROFS`, `PROFM`, `PROFO`, `PROFP` rows), a histogram
of edge-goal jobs, and counters in `build_classes`. `perf record -F 97 -g` on selected legs. Scripts:
`legs.sh` (driver), `mk.py` (script generator), `reduce.py`, `gen_deck.py`, `stages.py`.

| Job id | Command (legs of `legs.sh`) | Used for |
|---|---|---|
| 20261215-223753-w68-beavrs-a1 | imp8 imp1 tetprint tetfine | import, tet estimates |
| 20261215-223800-w68-beavrs-a2 | prism10, hex10 | wedge and hex, stock (hex10 hit its 1800 s cap) |
| 20261215-231044-w68-beavrs-c2a | table, imp_*, sc_* (stock vs `_p`), m_*, p_mini_{map,sweep,tet} | scaling, mini routes, the mini sweep probe |
| 20261215-233615-w68-beavrs-c4a | prism10_p, probe_mini, hex10_p | fix 1 on the full deck |
| 20261215-234028-w68-beavrs-c4b | tetintake, tetintake1, tetscout, tetfine1 | tet at intake settings, 1 thread |
| 20261215-235116-w68-beavrs-c5a | inspect_mini, hex10s_p (perf), prism10_1, prism10_1_p, probe_beavrs_p | 1 thread, hex perf, topology |
| 20261216-001501-w68-beavrs-c7a | exit17, exit17_p, exit17_1_p | bit-identity check of fix 1 |
| 20261216-002758-w68-beavrs-c6b | zone_lt35_p, zone_ge419_p, zone_lt35_1_p, tet_E3, tet_E6 | zones, more tet settings |
| 20261216-004838-w68-beavrs-c8a | rr1_s rr1_p rr2_p rr2_s rr3_s rr3_p | 3 interleaved rounds, stock vs fix 1, wedge, 8 threads |
| 20261216-004957-w68-beavrs-c9b | table_a17, table_mini, p_mini_sweep | per-class join, 17x17 volume count |
| 20261216-014957-w68-beavrs-review-caps | (reviewer's) planar cap faces of every mini volume | groups of 2.1b |
| 20261216-020045-w68-beavrs-review-ex | (reviewer's) single-cap volumes re-planned with explicit bottom and top faces | groups of 2.1b |

Limits, stated plainly. The binding rule asks for at least 3 interleaved rounds per comparison in one
job. The headline comparison (wedge route, stock against fix 1, 8 threads) has them: job c8a, order
s p | p s | s p, one job, same machine:

| Round | Stock wall | Fix 1 wall | Stock `mesh.auto` | Fix 1 `mesh.auto` | Stock `refresh_copies` (2 calls) | Fix 1 |
|---|---|---|---|---|---|---|
| 1 | 219.76 s | 37.92 s | 184.57 | 2.76 | 91.08 | 0.130 |
| 2 | 220.15 s | 38.07 s | 184.79 | 2.81 | 91.16 | 0.134 |
| 3 | 220.16 s | 38.20 s | 184.81 | 2.81 | 91.09 | 0.136 |

Spread under 0.2%; speedup 5.8x on the whole run and 66x on `mesh.auto`. The other comparisons are
**single rounds**, in separate jobs: 1 thread against 8 threads, mini/n9/n13 stock against fix 1 (same job c2a,
two legs each), tet settings. For those the gaps are large (15x to 66x for stock against fix; 3x for threads);
differences under 20% are not established. The `n5` deck was run once with a bug in my generator
(no instrument tube; import failed), fixed afterwards and not rerun, so no `n5` number is used.
Two decks were generated (`gen_deck.py`): n9 (3,371 volumes) and n13 (7,003 volumes).

## 2. Question 1: which route is realistic

Counts: 12,043 volumes, 46,186 faces, 76,391 edges, height 460 cm. The volumes fall into 25
cross-section classes and 29 axial layers (dz from 1.75 to 388 cm). Smallest bbox extent 0.129 cm.
The fuel-clad gap is 0.0079 cm thick and 366 cm tall, 264 gaps.

### 2.1 What `mesh.plan` refuses, and why

| Route | Result | Refusal (code) | Count | Example |
|---|---|---|---|---|
| tet (`strategy: "tet"`) | refused before generating | `mesh.over_budget` | whole run | estimate 1.815e10 against 2e7 (intake script), see 2.3 |
| wedge (`prism`), full | fails in plan, no cells | `no applicable scheme` (map: "N faces; map needs exactly 6"; sweep: one of the messages of 2.1b, the "share a vertex" text is only the error of the last face pair tried; tetmesh: Rejected, "overridden by imposition ... Caps") | first failing volume is Volume#277 (10 faces), in every prism run; 205 of 371 (55%) on the mini fixture, four groups in 2.1b | Volume#277, z 37.16 to 40.52, 1.26 x 1.26: one bottom face and one top face (also on the full deck), group (a): "found 0" at `discover.rs:272` |
| wedge, zone z < 35 only | same refusal | same | first at Volume#394 (5 faces, z 20 to 35) | Volume#394: caps 1 against 3, true many-to-one, group (d) |
| wedge, zone z >= 419 only | same refusal | same | first at Volume#414 (4 faces) | Volume#414: caps 2 against 1, true many-to-one, group (d) |
| hex (`default` strategy) | replans once per failed volume | same as wedge, then a replan | stock: 50 plans in 1755 s, killed at the 1800 s cap (job a2, `hex10`); with fix 1: 373 plans in 246 s (job c4a, `hex10_p`, cancelled) and 245 plans in 164 s inside a 300 s cap (job c5a, `hex10s_p`); no run ended. The mini fixture fails at Volume#238 after 257 s (job c2a, `m_hex`) | Volume#238 (10 faces) |

Mini fixture (`ref_beavrs_mini3x3`, 371 volumes) probe with strategy forced to `sweep`
(leg `p_mini_sweep`, job c2a, one `mesh.plan` per volume):

- 205 volumes fail, 166 pass the sweep test at the volume level. The original run reported the
  failures as 182 "no pair of faces gives columns (last: source and target share a vertex)" plus 23
  "vertex needs exactly one linking edge" (`discover.rs:272`). **That split is not a cause
  breakdown.** The "share a vertex" text (`discover.rs:120`) is only the error of the LAST face pair
  `find_columns` tried (`scheme.rs:59-87`); in automatic mode it tries 1-to-1 pairs only. The review
  below (2.1b) replaces it.
- All failures lie in the active region z 35 to 423 on the mini fixture. On the full deck I measured
  only that the first failing volume in each zone (z < 35, z >= 419, and the first overall,
  Volume#277) fails; I did not count refusals per class on the full deck with the sweep strategy.

### 2.1b The 205 mini failures, four groups (review measurement)

The reviewer counted the planar cap faces of every mini volume (job `20261216-014957-w68-beavrs-review-caps`)
and re-planned every single-cap volume with its bottom and top faces given explicitly (job
`20261216-020045-w68-beavrs-review-ex`). I did not rerun these; the numbers are the reviewer's and
replace my earlier inferred split (182 "mismatch" and 23 "interior vertex"), which was wrong
because the "share a vertex" text was read as the cause.

| Group | Volumes | Cap faces (bottom, top) | Refusal | Example |
|---|---|---|---|---|
| (a) one cap face each, vertex on a cap edge without a vertical edge | 72 | 1 and 1 | `discover.rs:272`, "found 0" | Volume#277: Face#227 is split at y=-1.86999 on both its bottom and top edges (the split vertex comes from a neighbour); no vertical edge joins the two vertices |
| (b) single cap each, columns have different lengths | 17 | 1 and 1 | `discover.rs:301`, "columns have different lengths" | Volume#297, Volume#311 |
| (c) same number of faces (more than 1) on both caps | 63 | n and n, n > 1 | none tried: automatic mode (`scheme.rs:59-87`) tries 1-to-1 pairs only; the same volumes work as sets when given explicitly through `discover_column_sets` | Volume#170 (2 against 2) |
| (d) true many-to-one, different cap face counts | 53 | m and n, m != n | `discover.rs:202`, `:365` ("the sets differ in size ... many-to-one sweeps are not supported") | Volume#87 (1 against 3), Volume#253 |
| total | 205 | | | |
| sweep OK (volume level) | 166 | | | |

Per class, failures (a to d together; the group is not split per class, which I did not measure):

| Cross section (cm) | Mini volumes | Sweep OK | Fail |
|---|---|---|---|
| 1.260 x 1.260 | 189 | 36 | 153 |
| 0.914 x 0.914 | 54 | 30 | 24 |
| 1.221 x 1.221 | 54 | 54 | 0 |
| 1.220 x 1.220 | 18 | 16 | 2 |
| 1.204 x 1.204 | 17 | 6 | 11 |
| 0.800 x 0.800 (gap) | 12 | 6 | 6 |
| 0.784 x 0.784 (pellet) | 6 | 0 | 6 |
| 0.129 x 0.129 | 6 | 6 | 0 |
| 0.968, 1.123, 0.874, 1.008, 1.092 (5 classes) | 15 | 12 | 3 |
| total | 371 | 166 | 205 |

(Probe: forced `sweep` strategy, leg `p_mini_sweep`, jobs c2a and c9b; classes joined from leg `table_mini`.)

These counts are **from the mini fixture, not the full deck**, which has 25 classes (up to 12 have no mini
counterpart; mapping by bbox is only by class, not by axial layer, so layer-by-layer counts are not
claimed). On the full deck I measured, with `mesh.plan` per volume and the default strategy (leg
`probe_beavrs_p`, job c5a, 93 s), only the `map` refusal, which is the sole candidate there: all
12,043 volumes are infeasible for `map`, with the face count as the reason:

| Face count in the `map` refusal ("N faces; map needs exactly 6") | Volumes | Example |
|---|---|---|
| 7 | 3,444 | Volume#98 |
| 10 | 2,840 | Volume#236 |
| 9 | 2,023 | Volume#158 |
| 3 | 1,660 | Volume#99 |
| 5 | 842 | Volume#103 |
| 4 | 583 | Volume#253 |
| 18 | 264 | Volume#311 |
| 8 | 74 | Volume#395 |
| 19 | 24 | Volume#563 |
| other (20 faces, "face ... has inner loops") | 289 | Volume#896 |

This shows that no volume is a six-face block, as expected; it does not count the sweep refusals.
Full-deck sweep refusals by class need a sweep-strategy per-volume run, about 0.7 s per volume with
the fix 1 binary (about 2.3 h); I did not run it.

### 2.2 Why they fail (inspect leg, job c5a)

Concentric pieces (pellet, end plug, gap, clad) of the same pin have **different axial
extents**, so the cap of one piece is imprinted by the edges of its neighbours. That produces
all four groups of 2.1b: neighbours put vertices on cap edges (a, b), or split caps into
several faces (c, d). Only (d) is a true many-to-one sweep. Examples of (d): Volume#87 (bottom end plug, z 35 to 36.75) has one bottom disc and a top that
is split by imprints into the pellet disc (Face#381 sits below the pellet; the plug top carries Face#514 among them), a gap ring and a clad
ring. The face sets are 1 against 3 (`discover.rs:202`, "the sets differ in size ... many-to-one
sweeps are not supported"). Volume#253 (pellet, z 36.75 to 402.5): bottom Face#381, top split into
Face#483 (area 0.470) and Face#484 (0.0131). The 17x17 exit deck has aligned pins, which is why it meshes. Volume#277 (group a) is a different
mechanism: one cap face on each end, with an extra vertex from a neighbour.

**A tet fallback does not rescue these volumes.** Neighbouring swept volumes impose quad caps on the
shared faces (`overridden by imposition from Volume#...: Caps`), so a tet volume next to a swept one is
not conformal. The path is many-to-one sweep, not tet fallback.

### 2.3 Estimated cells against the budget (server ceiling 1e8)

| Route | Size setting | Estimate | Time to learn it | Source |
|---|---|---|---|---|
| tet | intake script (tol 6.46e-4, h_max 57.6, k 0.25) | 1.815e10 | 268 s wall, 1744 CPU s | `tetintake`, job c4b |
| tet | thickness k 0.25, tol 3.5e-4, h_max 0.65 | 4.351e10 | 97 s, 434 CPU s | `tetfine`, job a1 |
| tet | thickness k 0.5, tol 7e-4, h_max 1.3 | 1.721e10 | 94 s, 639 CPU s | `tet_E3`, job c6b |
| tet | curvature tol 0.004096, h_max 57.6 | 1.363e9 | 35 s, 167 CPU s | `tetscout`, job c4b |
| tet | curvature tol 0.01, h_max 5.0 | 4.216e8 | 35 s, 171 CPU s | `tet_E6`, job c6b |
| tet (mini fixture) | thickness k 0.25, 3.5e-4, 0.65 | 1.334e9 | seconds | `p_mini_tet`, job c2a |
| wedge | in-plane thickness k 0.25/3.5e-4/0.65, 10 cm axial | about 1.7e7 | not measured: plan fails first | arithmetic |
| wedge | same, 5 cm axial | about 3.3e7 | not measured | arithmetic |
| wedge | same, 2 cm axial | about 7.8e7 | not measured | arithmetic |

The wedge numbers are arithmetic, not measurements, with this basis. The 17x17 exit script head
(job c7a) has 1,131 volumes (leg `table_a17`, job c9b), 10 axial intervals each, and makes 3,531,240
wedges: 312 wedges per volume and interval. On BEAVRS, a volume of height dz gets
max(1, ceil(dz / hz)) intervals; summed over the 12,043 volumes that is 54,022 intervals at 10 cm,
104,315 at 5 cm and 249,271 at 2 cm. Times 312 gives 1.7e7, 3.3e7 and 7.8e7. This assumes the same
in-plane cells per volume as the 17x17 deck; BEAVRS has smaller pieces per volume (gaps and plugs),
so a factor of 2 either way is plausible. It is an order-of-magnitude figure. `mesh.plan` cannot
give a real one while any volume is infeasible (`estimated_cells` is absent then).

The tet estimate is dominated by the gaps: 264 gaps x 0.0196 cm^2 x 366 cm is about 1.9e3 cm^3, and one
tet across a 0.0079 cm gap is about 3e10 tets. No thickness setting that resolves the gap
gets near 1e8. A coarse curvature field still gives 4.2e8.

**Which size setting a physicist would use:** the in-plane thickness field (k 0.25, tol 3.5e-4,
h_max 0.65: one to two cells across the gap and clad, coarse in water) with 5 to 10 cm axial
intervals in the 366 cm active core on the wedge/hex route. The result is a few 1e7 wedges, inside
the budget, and it is what the 17x17 exit deck already uses. Tet at any gap-resolving size is
not possible below 1e10 cells.

## 3. Question 2: where the time goes

### 3.1 Wedge route (prism), full deck, the most realistic route

Stage wall seconds at 8 threads, stock binary (job a2) and with the prototype fix 1 (job c4a). The
run fails at the first non-sweepable volume in both.

| Stage | Stock 8t | Fix 1, 8t | Stock 1t (c5a) | Fix 1, 1t (c5a) |
|---|---|---|---|---|
| import | 12.7 | 12.9 | 12.9 | 12.7 |
| size field (`default_size`) | 19.2 | 18.5 | 18.4 | 18.5 |
| `model.measure` queries (in-op time) | 0.17 (76,391 calls) | 0.17 | 0.17 | 0.17 |
| `mesh.auto`: plan | 184.9 | 2.8 | 184.6 | 2.7 |
| of which `refresh_copies`, per call | 45.6 | 0.067 (0.134 over 2 calls) | 45.5 (91.1 over 2) | 0.06 (0.12 over 2) |
| generate, commit, validate | not reached | not reached | not reached | not reached |
| total wall | 220 to 237 (3 rounds: 219.8, 220.2, 220.2) | 37.9 to 39.9 | 220 | 37.6 |
| user CPU | 234 | 37.0 | 218 | 35.6 |
| peak RSS | 3.2 GB | 3.1 GB | 3.1 GB | 3.1 GB |

The 14.7 s seen earlier for 88,434 `model.measure` queries is the table script, which prints a row
per query; it is not planner time.

Generate, commit and validate are never reached on the full deck, so they cannot be profiled
there. The only data for those stages is the 17x17 exit script head (TRI, 3,531,240 wedges, job c7a),
stock binary, wall seconds (CPU in brackets):

| Stage | 8 threads | 1 thread (fix 1 binary) |
|---|---|---|
| import | 0.20 (0.22) | 0.20 |
| size field | 1.34 (1.34) | 1.34 |
| `mesh.preserve_volume` | 1.65 | 1.64 |
| `mesh.auto` total | 13.48 (30.06) | 18.49 |
| of which plan | 2.62 (7.57) | 3.28 |
| of which generate (incl. commit) | 8.91 (20.53) | 15.07 |
| `mesh.validate`, 2 calls | 17.63 (21.20) | n/a (not split out) |
| whole script | 54.5 | 70.5 |
| peak RSS | 4.8 GB | 4.7 GB |

The generate stage scales 1.7x from 1 to 8 threads, and validate is a large share of the script.
The full BEAVRS deck's generate time cannot be read off this table (volume counts differ; see 2.3).

Peak RSS per stage on the full deck: import 0.34 GB, size field 2.6 to 3.1 GB, `mesh.auto` 3.1 GB.
Import is serial (13.4 s at 1 thread against 14.8 s at 8). The size-field build is serial too.

### 3.2 Tet route (refused after the goals), job c4b

At the intake setting: 267.9 s wall at 8 threads, 1744 user CPU s, peak 5.16 GB. 1 thread:
860 s wall (14:20), 858 CPU s, same RSS. Stage wall at 8 threads: import 12.8, size field 24.4,
plan goals 211.7 (1691 CPU s over 76,391 jobs, 22 ms each; 24.7e6 size-field evaluations),
the rest is the refusal. The 8-thread run uses twice the CPU of the 1-thread run (SMT: 4 cores)
and gains a 3.2x speedup in wall.

### 3.3 Hex route

Stock (`hex10`): 50 plans in 1755 s, killed by the cap. `refresh_copies` took 1722 s (98%),
38 calls x 45 s. With fix 1 there are two separate runs. `hex10_p` (job c4a, cancelled): 373 plans in 246 s,
0.66 s per replan, `plan_volumes` 225 s of it and `refresh_copies` only 15 s. `hex10s_p` (job c5a,
300 s cap, perf): 245 plans in 164 s, still replanning at the cap, 2.9 GB. perf of `hex10s_p`: 56% of the time in
`Sweep::applicability` (`scheme.rs:189`) via `try_candidate` (`planner.rs:1150`), mostly
`discover_column_sets` and `TopoStore::boundary` allocations. Once the quadratic loop is gone, the
replan loop re-runs sweep applicability for every volume on each replan.

### 3.4 Scaling on the mini fixture, n9, n13 and the full deck (8 threads, stock)

| Deck | Volumes | Import | Size field | `refresh_copies` per call | `mesh.auto` | RSS |
|---|---|---|---|---|---|---|
| mini | 371 | 2.04 | 0.55 | 0.032 | 0.20 | 0.13 GB |
| n9 | 3,371 | 4.57 | 5.1 | 3.06 | 12.9 | 0.90 GB |
| n13 | 7,003 | 9.17 | 11.9 | 15.2 | 62.3 | 1.95 GB |
| full | 12,043 | 12.8 | 19.2 | 45.6 | 184.9 | 3.1 GB |

Exponents (log-log, n9 to full, ratio 3.57x in volumes):

- **`build_classes` (`refresh_copies`): 2.1.** Quadratic. n9 to n13: 2.19, n13 to full: 2.03.
- **Size field: 1.0.** Linear. Memory about linear (0.97).
- **Import: 0.8** above 3k volumes (a 1.9 s fixed start-up dominates the mini fixture).
- With fix 1, `refresh_copies` (total over 2 calls) falls to 0.03 s, 0.08 s, 0.13 s (n9, n13, full): exponent about 1.

An earlier claim of "49x time for 13.5x faces" is not reproduced: import and the size field are
linear, and the one quadratic stage is the copy-class build.

## 4. Question 3: ranked causes

| # | Cause | Measured share | Where | Bit-identical? | End state if fixed |
|---|---|---|---|---|---|
| 1 | Redundancy loop over all copy constraints, once per connected component: quadratic | wedge: 185 of 237 s (78%); hex: 1722 of 1755 s (98%); perf: `build_classes` self 77%, `binary_search` 74.8% | `crates/sm-scheme-api/src/classes.rs:131` (`build_classes` line 54, called from `Planner::refresh_copies`, `planner.rs:601`) | Yes by construction; verified on 17x17 exit deck: stock, fix, fix at 1 thread all give `5f5845765a12fe83 c756d7e30cfdff37` and 3,531,240 wedges | Wedge: fails at the first non-sweepable volume after 40 s total (was 237 s). Hex: 0.66 s per replan, still no end (needs cause 2). Does not mesh |
| 2 | Sweep discovery fails on imprinted caps; tet fallback is not conformal with swept neighbours. Four groups (mini, 205 of 371 = 55%; review jobs `20261216-014957-w68-beavrs-review-caps`, `20261216-020045-w68-beavrs-review-ex`): (a) 72 single-cap volumes with a cap-edge vertex that has no vertical edge (`discover.rs:272`); (b) 17 single-cap volumes with columns of different lengths (`discover.rs:301`); (c) 63 volumes with equal face counts above 1 that automatic mode never tries as sets (`scheme.rs:59-87`); (d) 53 true many-to-one (`discover.rs:202`, `:365`). Not measured: the run time of these (they are failures, not time), whether `emit.rs:219` (closed imprinted edges, the BEAVRS imprints are circles) blocks (c) and (d) once discovery passes | blocks every route; first failure on the full deck is Volume#277, group (a) | `crates/sm-scheme-sweep/src/discover.rs:202`, `:272`, `:301`, `:365`; `scheme.rs:59-87`; `emit.rs:219`; `params.rs:134` | No: new capability, but only where a run errors today, so every meshing deck keeps its output (to be proven with the 17x17 hashes and `downstream`) | With causes 1 and 2 fixed (all four groups, and `emit.rs:219` if it blocks) the deck can reach generate. Time and memory then unknown (not measured); the wedge count would be 1.6e7 to 8e7 |
| 3 | Edge goals before the budget check: 76,391 jobs of 22 ms, `Graded::query` is 70.7% self, the refusal comes after | tet: 211.7 of 268 s wall; 1691 of 1744 CPU s; 97% of perf in `edge_size_goal_within`; hot jobs: 10,614 edges of 5.715 cm cost 560 CPU s | `crates/sm-scheme-api/src/geom.rs:233` (`edge_size_goal_within`), `planner.rs:1482` (`sizing_constraints`), `crates/sm-sizing/src/grade.rs:56` (`Graded::query`); budget check at `driver.rs:713` | A cheap early refusal changes the refusal text (the number), so not bit-identical for refused runs; speeding `query` is bit-identical | Tet refusal in seconds instead of 268 s; the deck still does not mesh with tet (4e8 or more cells) |
| 4 | Size-field build is serial and allocates: 18.5 s, 2.6 GB | 18.5 of 40 s in the fixed wedge run (46%); 24.4 s at the intake setting | `crates/sm-sizing/src/thickness.rs:549` (`thickness_field_impl`, 47.6% of perf), `curvature.rs:189` (`curvature_field`, 39.4%), `grade.rs:39` (`Graded::new`, 10.3%) | Yes if reductions keep a fixed order | Saves up to about 15 s and 1 to 2 GB; the build stays linear |
| 5 | Import is serial | 12.8 s (32% of perf in `build_reusing`) | `crates/sm-csgbrep/src/op.rs:484` (`build_reusing`) | Yes if order kept | Saves under 10 s |
| 6 | Replan loop re-runs sweep applicability per volume per replan | hex: 56% of the time after fix 1 | `planner.rs:1150` (`try_candidate`), `crates/sm-scheme-sweep/src/scheme.rs:189` | Yes if cached | Only matters once cause 2 is fixed and replans are many |

Expected end state if the first is fixed: does not mesh (fails at Volume#277, 40 s, 3.1 GB).
If the first two are fixed: expected to reach generation; I did **not** measure time or memory for
generation, commit and validate on this deck, so none is claimed. The 17x17 deck (289 pins,
3.5M wedges) takes 54 s and 4.8 GB, which is a lower guide, not a prediction.

## 5. What the combine must know

- Correction after review: an earlier version of this report presented the cause-2 split (182 mismatch,
  23 interior vertex, "about 55%") as measured and attributed Volume#277 to multi-face caps. The
  per-volume cap counts were not measured by me; they are the reviewer's (2.1b). Section 6 is
  restated from them.
- Fix 1 prototype: `proto-classes.patch` (applies on top of `instrumentation.patch`). It groups the
  copy constraints by component once and passes only a component's own constraints to `build_one`.
  It is identical in output to the loop it replaces by construction and confirmed on the 17x17 exit
  script head (`mk.py --exit-script`, job c7a): stock, fix, and fix at 1 thread give the same hashes
  `5f5845765a12fe83 c756d7e30cfdff37` and 3,531,240 wedges. **This is not the W6-2 pin.** The pin
  `ef05c4498fc51634 0e74ba9b81aef51c` is for the full exit deck (TRI plus quad); `w65-report.md:52` says
  TRI alone is 3,531,240 wedges with `5f58...`, which is what I measured. The full milestone test
  (`milestone_w6_exit.rs`) must be run on the real change; I did not run it.
- `classes.rs` is in `sm-scheme-api`, a frozen `*-api` crate, so fix 1 is an **orchestrator edit**;
  the follow-up worker cannot make it.
- Attribution: the session reminder names Sonnet 5.5 as the co-author model, the task text names
  Opus 5.5. Commits use the task text's trailer.
- Pins: none moved. I did not touch `tools/platform/expected.txt`, `census-base.txt`,
  `intake/manifest.json`, `tools/ci/onethread.txt`. No tests added. I changed no crate, so
  `tools/cloud/run.sh crates` and `downstream` were not run (nothing to check). Global rows
  expected to move from this task: none. From fix 1: none (bit-identical). From fix 2: possibly the
  intake census rows for BEAVRS (from refused to meshing); the owner of fix 2 must list them.
- Open items: whether `emit.rs:219` rejects the circle imprints in (c) and (d) is untested (reading
  suggests so, not measured); the per-class split of groups (a) to (d); the full-deck count by group;
  the generation, commit and validate stages on BEAVRS were never reached;
  the wedge cell estimate is arithmetic; the 1-round limit in section 1; the `n5` deck was not rerun;
  `mesh.plan` per volume with the default strategy only offers `map`, so a per-volume census of
  sweep refusals on the full deck needs the sweep or prism strategy (a per-volume run with the sweep strategy was
  started and cancelled after 8 min with no output; the default-strategy run, `probe_beavrs_p`, finished in 93 s but every volume
  reports only the `map` refusal).

## 6. Proposal: ONE follow-up task, BEAVRS-SWEEP (restated from the corrected causes)

Owner crate: `sm-scheme-sweep` (`discover.rs`, `scheme.rs`, `emit.rs`, `params.rs`) and its tests.
Fix 1 is an orchestrator edit of `sm-scheme-api` and goes in first (section 5). Work in this order,
cheapest and largest first, each step measured on the mini fixture by the number of volumes that
leave the 205:

1. **Automatic cap face sets (group c, 63 volumes)**: let `find_columns` (`scheme.rs:59-87`) try
   equal-size face sets through `discover_column_sets`, not only 1-to-1 pairs, when the 1-to-1 pairs
   fail. Already shown to work when the sets are given explicitly (Volume#170).
2. **`emit.rs:219`**: it rejects closed imprinted edges, and the BEAVRS imprints are circles. It is
   likely to block even equal-count set sweeps, so check it with step 1, before step 3.
3. **Cap-edge vertex without a vertical edge (group a, 72 volumes, first full-deck failure
   Volume#277)**: `discover.rs:272` must follow a column through a vertex that a neighbour put on a
   cap edge (an extra vertex on bottom and top edges at the same position, no vertical edge).
4. **Columns of different lengths (group b, 17 volumes)**: `discover.rs:301`, examples Volume#297,
   Volume#311. The cause is not yet diagnosed.
5. **True many-to-one (group d, 53 volumes, e.g. Volume#87 1 against 3, Volume#253, and the zone
   volumes Volume#394, Volume#414)**: this may need a copy constraint from several source faces to
   one target face. `requirements()` emits one Surface-to-Surface `CopyConstraint` per pair, and
   `sm-scheme-api` is frozen, so the change may be an API change request to the orchestrator
   (`status: blocked_on_api`), not containable in `sm-scheme-sweep`. Containment has not been shown.
   Do steps 1 to 4 first; if step 5 needs the API, stop and send the request with the proposed
   signature.

The sweep keeps its caps conformal with swept neighbours (a tet fallback is not, section 2.2).

**Acceptance**, in order:
1. The 17x17 exit script head still gives `5f5845765a12fe83 c756d7e30cfdff37` (and the full exit
   pin `ef05c4498fc51634 0e74ba9b81aef51c`), at 1 and 8 threads.
2. `prism` on the mini fixture: after steps 1 to 4, the count of failing volumes drops from 205 by
   at most 152 (63 + 72 + 17); the 53 many-to-one remain with their reason. **All 371 volumes mesh
   only if step 5 is done.**
3. After step 5 (or its API request): zone z < 35 on the full deck, then the full deck at the in-plane
   setting of 2.3 with 10 cm axial intervals, under the 1e8 budget, with a stage table (import,
   size field, plan, each scheme, commit, validate) at 1 and 8 threads on c3-standard-8, 3
   interleaved rounds.

Size-field and import work (causes 4 and 5) comes after: about 30 s of a run that will take minutes.

## 7. Update: BEAVRS-FIX (steps 1 to 4 of section 6, done on the mini fixture)

Worker `BEAVRS-FIX`, base `e2ed8358`. Scope as ruled (A): steps 1 to 4; step 5 (true many-to-one) is
not done. Crates touched: `sm-scheme-sweep`, `sm-scheme-tri`, `sm-mesher` (strategy `prism`, tests).
Fix 1 (`classes.rs`) is not in this change; where a number below needs it, it is marked.

### 7.1 What changed

1. **Equal sets of cap faces, found automatically** (`scheme.rs`, `cap_set_columns`). When no pair
   of faces gives columns, planar faces are grouped by plane and outward normal; two opposite
   groups of the same size above one are tried through `discover_column_sets`, source = the cap
   that faces down along the first axis that matters (z, then y, x), so stacked pieces share a
   direction.
2. **Vertices without a vertical edge** (`discover.rs`, `match_bare_vertices`; step 3). A cap
   vertex that a neighbour put on a cap edge, or the vertex of a circle imprinted inside a cap, has
   no vertical edge. It is paired with the free target vertex one common translation away (all
   columns must share one translation, else the old refusal text, now with "(the columns are not
   one translation)"). Stored as `Columns::interior` (absent from the serialised form when empty).
   Generation: a vertex on a linking face follows the grid line of that face (`strip_from`), with
   interval rows that make the line reach its image (`bare_equalities`); a vertex inside a cap gets
   created column nodes.
3. **Closed imprinted edges** (`emit.rs`, `closed_edge_top`; step 2). The refusal at `emit.rs:219`
   did block the circle imprints: a closed edge shared by two source faces now maps to the closed
   target edge at the image vertex, orientation from the tangents at the start.
4. **Columns of different lengths on one piece** (step 4, `discover.rs`). Cause found: the
   cladding tube (Volume#1004, #1005 of the fixture) has its outer wall split into bands by
   neighbours of other extents, the bore is one face, so the seam columns have 17 and 1 edges.
   A single piece may now have columns of different edge counts; the rows are the sums.
5. **A bridge in a trimesh face** (`sm-scheme-tri/src/scheme.rs`). A ring cut open by an edge that
   the loop walks both ways (Face#1005 of the fixture, frame with a slit) gave "points coincide".
   Points met twice at the same chart point are merged, and a segment walked both ways becomes an
   interior constraint. Faces that met no duplicates are unchanged.
6. **`prism` strategy** (`sm-mesher/src/prism.rs`). With sweeps running in opposite directions
   through one stack, two source faces end up in one copy class and the forced `trimesh` on both
   failed ("requires copy, but the intent requires trimesh"). `trimesh` is now forced only on the
   root of each copy class of the sources; for consistent decks the root is the source it was.
7. **All of 1 to 4 are a fallback.** `find_columns` runs the strict search first (what the sweep
   always did, with its refusal text), then the relaxed pair search, then the cap sets. A piece that
   had a valid pair keeps it. (A first version tried the relaxed rules for every pair and moved the
   `w3b_milestone` hashes: the lowest-id pair of the moderator bricks changed. Found by the
   `downstream` job `20261216-041520-w68-beavrsfix-down`, fixed, see 7.4.)

### 7.2 Result on the mini fixture (`ref_beavrs_mini3x3`, 371 volumes)

| | before | after |
|---|---|---|
| volumes the sweep refuses | 205 | 71 |
| group (a), one cap face each, vertex without vertical edge | 72 | 0 |
| group (b), columns of different lengths | 17 | 0 |
| group (c), equal face counts above 1 | 63 | 18 |
| group (d), true many-to-one (1-2: 18, 1-3: 8, 2-1: 19, 3-1: 8) | 53 | 53 |

The 18 left in (c) have 2 faces on both caps (14 with Volume#1017 as example, 4 with Volume#1137)
cut along **different** curves at the two ends: the target vertex one translation away does not
exist. That is the same situation as (d): the partitions differ, so no sweep of the piece exists
without cutting it along the extruded imprint, or a copy constraint from a face set to a face set.

The 300 sweepable volumes mesh through `mesh.auto(strategy: "prism")` (in-plane thickness field k 0.25,
tol 3.5e-4, h_max 0.65, size goal 10 cm on exactly vertical edges): 511,624 wedges, `mesh.validate`
clean before and after `mesh.preserve_volume`; every volume against its CAD volume to 3.8e-12 relative
(cap 1e-9); the 300 volumes plus the 71 refused ones fill the box `(3 x 1.25984)^2 x 460` to 1e-9; no
interface between two meshed volumes is non-conformal (test `nonconformal_faces`, boundary faces of two
volumes on one topology face). Quality (`openfoam` profile, after the move): skewness, interpolation
weight, face flatness and face concavity have 0 failures; **non-orthogonality fails on 277,343 cells
(max 89.87 degrees) and the cell determinant on 97,171**. Before the move 277,335 and 97,150, so the move did not
cause it. I read it as the thin rings (the 0.0079 cm fuel-clad gap gets about one cell across with
this field), not measured per volume. The test prints the numbers and does not assert them.

### 7.3 Full deck and the 17x17 check (jobs)

- 17x17 exit script head, c3-standard-8, 8 threads, 3 interleaved rounds (base HEAD against the
  fix, one job, `20261216-044117-w68-beavrsfix-measure`, run on commit `b467cd89`): wall 54.49,
  54.60, 54.54 s base against 54.78, 54.82, 55.00 s fix (+0.4%, noise); peak 4.82 GB on both; hashes
  `5f5845765a12fe83 c756d7e30cfdff37`, 3,531,240 wedges, valid, on every run. 1 thread: 75.95 s
  against 76.58 s, same hashes. The later commit only makes the relaxed rules a fallback, which
  the exit deck never reaches (it had valid pairs), so it cannot be slower.
- Full BEAVRS deck, fix without fix 1 (same job, 8 threads, cap 100 min): **not finished in 100 min**
  (exit 124), 3.2 GB, user CPU 5999 s over 6000 s of wall (serial). With the instrumentation and the
  prototype of fix 1 (job `20261216-065605-w68-beavrsfix-full`, commit `a2e056ca`):
  the plan stages are fast (`plan_volumes` 5.5 s, `refresh_copies` 0.16 s, `plan_faces` 0.37 s,
  import 13.1 s, size field 18.6 s), then the run sits in `plan.solve` (the interval solver,
  `IiaSolver`) until the 3000 s cap of the leg: exit 124 at 50 min wall, user CPU 2999 s (one
  thread busy the whole time, so one component, not a parallel solve), 3.2 GB. **So after fix 1 the next stage that stops the
  deck is the interval solve, not the sweep.** What is not known: which component it is, and whether
  the sum rows I added for columns of different lengths (item 4) or the band structure itself make it
  hard; the stock binary never reached the solve (it stopped at the first refusal), so there is no
  earlier measurement to compare. The fixed-count scout script cannot be used here (fixed 10 on
  every vertical edge is infeasible against the band sums, section 7.2); the 17x17 deck's plan is 2.6 s.
  The mesh of the 71 refused volumes would also still have to fall back, which `prism` does by
  tets that are not conformal with swept neighbours (section 2.2).

### 7.4 Pins, tests, rows

- No pin moved in the end. During development the `downstream` job moved the seven `w3b_milestone`
  identity hashes of `tools/platform/expected.txt`; cause: the relaxed rules changed which pair the
  lowest-id search takes on the moderator bricks (`valid 2` against `valid 1`, pair 61-62 against
  63-64). Fixed by the fallback order of 7.1 item 7; the final `downstream` job
  (`20261216-054934-w68-beavrsfix-down2`) is green: sm-mesher 177 passed, sm-cli 148 passed.
- `crates` job `20261216-053248-w68-beavrsfix-crates3` (sm-scheme-sweep, sm-scheme-tri, sm-mesher): fmt, build,
  tests at N and 1 thread, both clippys, all rc 0.
- Tests added: `sm-mesher` `beavrs_sweep::{the_mini_beavrs_sweep_refusals_are_the_71_volumes_with_different_cap_partitions,
  the_sweepable_mini_beavrs_volumes_mesh_valid_with_their_cad_volumes,
  the_mini_beavrs_sweep_is_deterministic_across_runs_and_threads}` (the last compares 1 and 4 threads and two
  runs by state and mesh hashes: add to `tools/ci/onethread.txt`, row `sm-mesher`, as `beavrs_sweep::the_mini_beavrs_sweep_is_deterministic_across_runs_and_threads`);
  `sm-scheme-sweep` `mswp::automatic_mode_finds_the_equal_face_sets_of_an_imprinted_volume`,
  `imprint_twist::interior_vertex_on_a_translation_imprint_is_paired_with_its_image`;
  `sm-scheme-tri` `scheme::tests::{a_bridge_walked_both_ways_is_an_interior_constraint, plain_loops_are_unchanged}`.
- Rewritten, not weakened: `imprint_twist::interior_vertex_on_the_imprint_is_refused_with_a_clear_message`
  asserted the old refusal for a translation imprint; it is now the pairing test above, and a twisted
  imprint (twist 0.6) keeps the refusal, now naming "not one translation".
- Global rows expected to move: none from the checks that ran. The BEAVRS intake rows stay refused on the full deck (see 7.3).

### 7.5 Open

- True many-to-one (group d, 53) and the 18 two-against-two with different partitions: needs the
  face-set copy constraint of section 6 step 5 (`blocked_on_api`), or cutting the piece along the extruded imprint.
- Fix 1 (`classes.rs:131`) is still an orchestrator edit; without it the full deck spends 185 s per
  plan in `refresh_copies`.
- The full deck: see 7.3 for the stage that stops it.
- Non-orthogonality on thin rings (7.2) against the exit definition W5; the exit deck has no gap.
