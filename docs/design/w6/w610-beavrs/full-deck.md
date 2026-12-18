# W6-10 FULLDECK: the full BEAVRS deck meshes

Base `6ff1b136` (W6-10 SLITS). Deck: the public BEAVRS assembly of the corpus, 12,043 volumes. Settings as `profile-beavrs.md`: thickness field k 0.25, tol 3.5e-4, h_max 0.65, 10 cm axial, `mesh.auto(strategy: "prism")`, budget 1e8 (not raised), no tolerance or quality gate changed.

**Result: a conformal mesh of all 12,043 volumes, 30,639,096 wedges, valid at planarity 1e-3 and with 910,824 `geom.planar` findings at the default 1e-6. No code change was needed: the sweep, the face-set copies, the morph and the carried slits of W6-10 carry the whole deck.** The first run (job `20261217-160659-w610-fulldeck-probe1`) stopped only in the harness: `full.rs` of W6-9 printed `pl.failure`, a field `mesh.plan` no longer has. The harness in this folder drops it.

## Runs

| Job | Machine | What | Result |
|---|---|---|---|
| `20261217-160659-w610-fulldeck-probe1` | c3d-highmem-8 | W6-9 harness | mesh.auto and generation fine; harness error after plan (`failure`) |
| `20261217-162856-w610-fulldeck-probe2` | c3d-highmem-8 | harness fixed, per-stage memory | meshed, validate, quality, CAD volumes (log `full-p2.log`) |
| `20261217-170004-w610-fulldeck-probe3` | c3d-highmem-8 | plus validity by code, conformity, `preserve_volume`, again | all below (log `full-p3.log`) |

Command: `job submit --profile smart-mesh --profile gate --backend gce --machine c3d-highmem-8 --retry --time-cap 120 --worktree . --name w610-fulldeck-probeN -- 'FULLCAP=6000 bash docs/design/w6/w610-beavrs/full.sh'`. Machine: AMD EPYC 9B14, 8 vCPU (4 cores), 62 GB. 63 GB was enough: no larger machine was needed.

## Numbers (job probe3, one run; probe2 agrees on every common row)

**Cells.** 30,639,096, all `Wedge`; 15,620,908 vertices. The plan estimated 75,462,396 (2.5x too high, under the 1e8 budget, `status will_run`). The interval search is 10,393,466 steps per search (free and capped), guard 5e8.

**Time and memory per stage** (wall s; RSS and peak RSS after the stage; one test thread, wedge generation parallel):

| Stage | wall s | RSS GB | peak GB |
|---|---|---|---|
| import | 12.6 | | |
| script setup + `mesh.auto` (size field 17.0, plan 35.4, generate 110.8 with the scratch mesh dropped, total 198) + `mesh.plan` | 707.7 | 9.6 | 25.8 |
| `mesh.run` + info (size field 0.0, plan 35.4, generate 110.8; the rest is storing the mesh) | 201.6 | 26.9 | 30.8 |
| validate (twice: 1e-6 and 1e-3) | 145.1 | 18.9 | |
| quality (openfoam) | 15.2 | 18.5 | |
| conformity (`nonconformal_faces`) | 0.8 | 18.5 | |
| `preserve_volume` on all cylinder faces | 31.7 | 24.1 | |
| validate again | 140.9 | 23.9 | |
| quality again | 14.7 | 23.9 | 31.7 |
| CAD volumes (12,043 `model.measure`) | 14.1 | | |
| `mesh.info` | 13.6 | | |

Total 1301 s wall, 1946 s user + 60 s system CPU (158% of one core on average), peak RSS 31.7 GB. Cost per cell at the peak: 1,036 bytes of RSS per wedge (31.7 GB / 30.6M); the stored mesh alone is 26.9 - 9.6 = 17.3 GB, 565 bytes per wedge. The 25.8 GB peak of the setup stage is the scratch `mesh.auto` (generation, then dropped). The 700 s of the first stage are mostly the script's own loop (the rest after the scratch run is the script's loop over all edges and `mesh.plan`; not timed separately).

**Validity.** At the default planarity 1e-6 the mesh has 910,824 violations, all `geom.planar` (quads whose four nodes are not coplanar to 1e-6 sqrt(area)); at planarity 1e-3, 0 violations (`valid true 0`). After `mesh.preserve_volume` 1,306,402 at 1e-6 and 0 at 1e-3. This is exactly the state of the mini fixture's test (`beavrs_sweep.rs`: only `geom.planar` at 1e-6, valid at 1e-3), which attributes the slanted quads to the gradual shift of the near volumes (F18 item 1; 3.4e-4 cm over a layer) and, after `preserve_volume`, to the nested caps next to a cut circle. The ten owners with most findings (3,526 to 3,528 each) include Volume#397, the carried-slit volume of face-sets.md. I did not classify all 910,824 findings by owner on the full deck (the report lists ten): that every one belongs to a near or nested volume is the mini result extended, not measured here. The default tolerance 1e-6 is not loosened anywhere; it is not met.

**Conformity.** `nonconformal_faces` (every topology face carries interior mesh faces only when both sides are meshed, boundary faces of one volume otherwise): 0 faces nonconformal of the whole deck.

**Quality** (openfoam profile; reported, as on the mini fixture):

| metric | fails | max |
|---|---|---|
| non_orthogonality | 10,431,167 faces | 89.90 deg |
| cell_determinant | 3,532,368 cells (11.5%) | min value 0.3436 |
| skewness, interpolation_weight, face_flatness, face_concavity | 0 | 2.75 / 0.5 / 1.0 / 0 |

After `preserve_volume`: 10,436,229 and 3,532,768. These are the beavrs-quality.md causes (staggered layers, ring pairs, 10 cm axial helium cells), unchanged here. They were not worked on in this task.

**CAD and mesh volume per material** (every one of the 12,043 volumes is meshed; mesh volume as `mesh.run` leaves it and after `preserve_volume`; sum over the material, relative):

| Material | volumes | CAD cm3 | mesh, before | max one volume | mesh, after | max one volume |
|---|---|---|---|---|---|---|
| Air | 1 | 8.994260437 | -1.081e-3 | 1.081e-3 | -2e-15 | 2e-15 |
| Air TH | 2 | 244.6732651 | -1.081e-3 | 1.081e-3 | -3e-15 | 3e-15 |
| Borated Water | 6407 | 130,492.0660 | +5.080e-4 | 1.587e-3 | -4e-16 | 4.8e-13 |
| Fuel 1.6% | 264 | 46,657.43854 | -1.081e-3 | 1.081e-3 | 2e-15 | 1.3e-14 |
| Helium | 528 | 3,786.007473 | -2.862e-4 | 8.600e-4 | -3.7e-13 | 9.5e-13 |
| Inconel 718 | 842 | 241.0440904 | -1.535e-3 | 7.295e-3 | -3.6e-13 | 3.6e-12 |
| SS SPN | 528 | 4,130.813692 | -1.028e-3 | 1.028e-3 | -2e-14 | 2.3e-14 |
| Water SPN | 629 | 6,787.595286 | +6.270e-4 | 1.240e-3 | 7e-15 | 2.1e-13 |
| Zircaloy 4 | 2842 | 18,653.31337 | -7.578e-4 | 1.788e-3 | 7e-14 | 2.4e-12 |

The CAD per material is the analytic value of beavrs-quality.md's test; the faceting error before the move is the same order (1e-3) as on the mini fixture.

## Pins and global rows

No file of the repository other than this folder changed. No pin inside my crates moved (no crate edited). No global row is expected to move. No new test; `tools/ci/onethread.txt` needs nothing from me. The harness `full.sh` and `full.rs` copy the test into `sm-mesher/tests/it` on the cloud machine only.

## Open items for the combine

1. The default planarity 1e-6 reports 910,824 `geom.planar` findings on the full deck. If the exit criterion for BEAVRS is `valid true` at the default, the near-volume shift needs a remedy (one set of layer heights per swept piece, F18 item 4, is the planned one for the slanted cells); this is a design question, not a defect found here.
2. Non-orthogonality and determinant fail (10.4M faces, 3.5M cells = 11.5%) as on the mini fixture (beavrs-quality.md causes 1 to 3).
3. The estimate (75.5M) is 2.5x above the 30.6M generated; the 1e8 budget is checked against the estimate, so a deck 1.3x larger would be refused though it would fit.
4. The first stage (708 s) was not split into script loop, `mesh.auto` (198 s) and `mesh.plan`; a split would need timers around the plan.
