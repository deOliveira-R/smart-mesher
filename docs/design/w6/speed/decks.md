# W6 speed survey: the 80-deck intake table (area DECKS)

Base: `fab97be8` (code identical to main `b85ec0e3`; the later commits are docs). Release build with line tables.
Machine: Apple silicon laptop, shared, load average 100 to 300 during the runs. Wall time is not read; user+sys CPU
seconds and `sample` shares are. One thread (`RAYON_NUM_THREADS=1`) unless said. Rows 1 to 80 of
`tools/intake/manifest.json`, one row per run (`SM_INTAKE_ONLY`, one job), script `decks/rows.sh`; raw numbers in
`decks/data/rows-main.tsv` (id, real/user/sys). Absolute CPU seconds moved by up to 20% with the machine load (rows
that no change touched dropped 20% between two runs hours apart), so every gain below is an A/B of two binaries run
back to back (`decks/ab.py`, `decks/data/ab.txt`), not a difference of two table runs.

## 1. How the table is built (answers to the questions)

* Rows run in parallel by design: `run_rows` in `crates/sm-cli/tests/milestone_w5_intake.rs` starts
  `SM_INTAKE_JOBS` (default 4) row workers, each spawning one `smesh --json run` per script. The table is
  throughput-bound: total row CPU 381 s here (`sum`), 4 jobs on 4 cores. That is why 1 and 8 threads give the same
  192 to 199 s on Colab: four processes already fill four physical cores, and the imports inside a row are serial.
  In-row parallelism cannot shorten the table; less CPU can.
* Inside a row: every import is serial (hex and lattice build, imprint and merge, the model copy). Only the tet
  stage of a mesh row uses the rayon pool (about 55% of a mesh row).
* An asserted mesh row runs its import twice (the VOLUMES script, then the mesh script re-imports); `mx-*` rows import
  the `model.xml` and its geometry+materials pair (two more imports). Some decks are in the manifest twice (sha256 of
  `geometry.xml` equal): `beavrs-assembly` and `fx-ref_beavrs_assembly`; the cube-with-detectors deck is imported by
  `fx-ex_random_ray_three_region_cube_with_detectors`, by `mx-...` (model.xml) and by its pair: three times.
* `table_is_deterministic` runs the 11 `det` rows three times (together 8 CPU s); negligible.
* Budgets: no row timed out. Worst wall under load 270 (not a quiet machine): `fx-ref_mini3x3_h2` 371 s of 900,
  `fx-ref_beavrs_assembly` 149 of 900, `fx-ref_pin` 119 of 300, `mx-random_ray_three_region_cube_with_detectors`
  96 of 300 (two 300 s budgets, one per import). CPU for the same rows is 64, 37, 39, 34 s: the budgets hold 2.4x
  to 14x headroom in CPU terms and are only close when the host is oversubscribed.

## 2. Ranking of the rows (CPU s, 1 thread, `data/rows-main.tsv`)

| # | row | CPU s | what it runs | stage split (sampled share of the run) |
|---|---|---|---|---|
| 1 | fx-ref_mini3x3_h2 | 64.0 | thickness-sized tet mesh, 243k tets | auto scratch plan 44%, mesh.run 36%, to_poly 10%, sizing_constraints 6% |
| 2 | fx-ref_pin | 39.5 | thickness-sized tet mesh, 185k tets | auto scratch plan 35%, mesh.run 37%, to_poly 19%, mesh.validate x2 6% |
| 3 | fx-ref_beavrs_assembly | 37.0 | import then csg.merge refusal | model copy 61%, merge check 13%, classify 11% |
| 4 | beavrs-assembly | 36.9 | same deck as 3 | same |
| 5 | mx-random_ray_three_region_cube_with_detectors | 34.0 | 12x12x12 lattice, 1731 volumes, imported twice (model.xml and pair) | see row 9 |
| 6 | openmc-hex-y-7ring | 19.2 | hex lattice import, 509 volumes | build_hex 64% (imprint pair work on the pool 46%), lineage cut_outcome 9.6% self |
| 7 | openmc-hex-x-7ring | 18.4 | same family | same |
| 8 | openmc-hex-y-mixed | 17.5 | same family | same |
| 9 | fx-ex_random_ray_three_region_cube_with_detectors | 16.9 | the cube deck, one import | build_reusing: imprint 56%, model copy 31%, volume_moments 25% |
| 10 | fx-pin | 12.4 | size 0.08 tet mesh, 119k tets | auto scratch plan 32%, mesh.run 32%, to_poly 20%, validate 12% |

Top ten = 295 of 381 CPU s (77%). The other 70 rows are 86 s (largest: testkit-loft_bspline 7.9, mx-pwr_assembly 7.6,
fx-pin-thin 7.2, fx-ref_pin_h2 6.9, step-clean-grid-spacer 6.7, step-clean-cladded-pin 5.6); these were not sampled.
The 18 asserted-mesh rows are 151 s of the 381.

## 3. Findings, ranked by measured gain (CPU, 1 thread)

Already in flight in W6-2 and not repeated: plan reuse auto/run (it is the 35 to 44% "auto scratch plan" share above),
size field built once, parallel edge goals (the 6% sizing_constraints), passed faces across replan, interval solver at
lattice scale, swept cell estimate, wedge, instancing.

| # | finding | measured on | gain, how | output |
|---|---|---|---|---|
| F1 | O(model) scans per curve/surface in the model copy (`replace_curve`, `replace_surface`, shape-handle scan in `transform_cells`) | beavrs import 29 to 36 -> 11.5 to 12 s; cube 12 to 14 -> 9.7 to 10.7 s | 2.5 to 3x on the BEAVRS rows, 1.3x on cube; prototype A/B | bit-identical (hash of the run output equal) |
| F2 | imprint volume-conservation measures (`Measures::take` + `check_volumes`) | cube 10.2 -> 6.0 s after F1 | 1.7x on lattice-cube imports; prototype (check skipped = ceiling) | bit-identical |
| F3 | table runs the same import up to 3 times (duplicate decks, pair import) | per-row CPU, arithmetic | about 70 s of 381 (18%) | table lines unchanged if memoized; pins move if rows are dropped |
| F4 | `mean_ratio` uses `pow(x, 2/3)`: libm `pow` is 11% self of a tet mesh | fx-pin mesh 10.4 to 11.2 -> 8.9 to 9.1 s | 1.15 to 1.2x on tet rows, prototype `fm_cbrt` | mesh counts equal; coordinates may differ in the last bits: treat as pins-move |
| F5 | `LineageLog::cut_outcome` quadratic `replaced()` | hex-y-7ring import 19.6 -> 17.0 to 18.4 s | 1.07 to 1.15x on hex rows, prototype | bit-identical |
| F6 | size-field evaluation inside tet refine and cdt | sample: `SizeField::size` 30.6% (mini3x3_h2), 15.8% (ref_pin) of the mesh worker | estimate 1.1 to 1.25x on thickness rows | bit-identical if memoized per point |
| F7 | `to_poly` and `mesh.validate` after `mesh.run` | sample: 10 to 20% to_poly (`concave::bad_cells` 4 to 7%, `polydata::build` 4%), 5 to 12% validate | unmeasured factor | unknown |
| F8 | `overlap_of`/`poly2::intersection_area` allocation churn in merge | cube after F1: 27% inclusive, `RawVec::grow_one` 10% | estimate 1.1x on lattice imports | bit-identical |
| F9 | row order: slow rows run in manifest order | none | unmeasured | n/a |

### F1. Quadratic scans in the model copy (measured, prototype)
* Workload: `smesh --json run import.smesh` for `beavrs-assembly` (generated by `decks/gen.py beavrs-assembly OUT SMESH`),
  1 thread, sampled with `decks/sampl.py` (5 ms), parsed with `decks/top.py`.
* Share: `transform_cells` 61% of the run (23 s of 37); of it `replace_curve` 40.7% and `replace_surface` 13.9%
  inclusive, the id helpers (`EntityId::kind`, `from_u8`, closure `call_mut`) are the rest of the same loops. On the cube
  deck `transform_cells` is 31% (the shape-handle scan 17% self, `replace_curve` 7%, `replace_surface` 4%).
* Cause: `crates/sm-topo/src/ops.rs:1630` `replace_curve` filters every edge of the model to mark the edges of one
  curve dirty; `:1646` `replace_surface` does the same over all faces and volumes; `crates/sm-model/src/xform.rs:452`
  scans `topo.cells(Dim::Edge)` and `(Dim::Face)` of the whole model on every call. `transform_cells` calls
  `replace_curve`/`replace_surface` once per curve and surface of the copied closure, and the lattice import copies an
  element many times, so the cost is copies x curves x model size.
* Change: keep a reverse index handle -> users inside `TopoStore` (updated in `set_carrier_raw` and the undo journal), so
  `replace_curve`/`replace_surface` visit only the users; in `transform_cells` build the "every user inside the
  selection" check from that index. Marking of dirty cells is unchanged, so output stays bit-identical.
* Prototype (uncommitted, not kept): the three scans removed (an upper bound, it also drops the dirty marking). A/B
  back to back: beavrs 36.0 and 29.0 s -> 12.0 and 11.5 s; cube 12.1 and 14.0 -> 10.7 and 9.7 s; identical output hash;
  hex-y-7ring unchanged (no copy). Table sum of the import rows with it: beavrs rows 37 -> 14 s each.
* Owner: `sm-topo` (ops.rs) and `sm-model` (xform.rs). The `-api` trait `TopologyEdit::replace_curve` keeps its
  signature; `sm-topo-api/src/complex/ops.rs:1720` (the CellComplex fixture) has the same scan but is not on this path.
  No frozen contract changes. Size: about 1 day (index plus undo).
* Larger decks gain more: the cost is quadratic, so the 17x17 assembly import path (it also copies) benefits most.

### F2. Imprint conservation measures
* Workload: cube-with-detectors import (`decks/gen.py mx-random_ray_three_region_cube_with_detectors OUT SMESH`).
* Share after F1: `imprint_bodies` 81% of the run; `Measures` (take + check_volumes) 41.8% inclusive, of which
  `check_volumes` 20.7%; `volume_moments` 42.8% inclusive in all.
* Cause: `crates/sm-boolean/src/imprint.rs:213` `take` and `:260` `check_volumes` compute `volume_moments` of every body of
  every active group before and after each imprint call (`:224`, `:231`, `:262`).
* Change: measure only bodies that own a split face, or reuse moments of untouched bodies between the two passes; keep
  the check (it guards correctness).
* Prototype (uncommitted): volumes not measured at all = ceiling. Cube 10.4 and 10.0 -> 6.1 and 5.9 s (the real change
  gets part of that); hex-y-7ring: no change (hex build does not reach it). Owner `sm-boolean`, no contract. Half a day.

### F3. Duplicate imports in the table (test harness)
* Evidence: sha256 of `geometry.xml` per row; row CPU. `beavrs-assembly` = `fx-ref_beavrs_assembly` (36.9 + 37.0 s);
  the cube-with-detectors deck: fx row 16.9 s, mx row 34.0 s (model.xml + pair); `fx-pin` = `fx-pin-thin` import.
  Redundant: one BEAVRS import (37 s) and two cube imports (34 s) = 71 s of 381 (19%). Applies on top of F1/F2 only
  partly: after F1 the BEAVRS pair costs 28 s and the cube trio 39 s (second table run).
* Cause: `run_row` imports once for the volumes check and again in `mesh_script`; the `pair` leg and the manifest rows
  re-import identical decks (`milestone_w5_intake.rs:500`, `:588`, `:605`).
* Change: memoize one `smesh` import result by sha256 of its inputs and options inside the harness (outputs are
  prints, so the table text is identical); or share one session per deck. Owner: `crates/sm-cli/tests` and
  `tools/intake` (outside the engine crates). Hours. Bit-identical table digest if memoized; dropping the duplicate row
  moves the digest and the 14/11/9 counters.

### F4. `mean_ratio` and `pow`
* Workload: `decks/gen.py fx-pin OUT SMESH`, `mesh.smesh`. Sample: `libm::pow` is 11.4% self (mini3x3_h2) and 13.1%
  (ref_pin); `mean_ratio` inclusive is 14.5%, 15.9%, 22.4% (fx-pin) of the mesh worker thread. Callers:
  `plan_edge_removal` 420, `flip_optimize` 398, `respace_vertex` 123, `plan_flip23` 103 samples (mini3x3_h2).
* Cause: `crates/sm-scheme-tet/src/geom.rs:128` `(3 |v|).fm_powf(2/3)`. The portable libm `pow` is far slower than `cbrt`.
* Change: `c = (3|v|).fm_cbrt(); 12 c c / s`. Prototype: fx-pin mesh CPU 10.4 and 11.2 -> 9.1 and 8.9 s; the printed
  cells/valid lines and the run-output hash were equal. Last-bit differences in quality values can move a flip
  decision, so treat the tet pins as possibly moving (re-bless). Owner `sm-scheme-tet`; no contract; 2 hours plus pins.
* A larger variant (cache quality per tet in `plan_edge_removal`, the same tets are rescored) is not measured.

### F5. `cut_outcome` quadratic
* Workload: `openmc-hex-y-7ring` import. Sample: `LineageLog::cut_outcome` 9.6% self; under `commit_topology` 7.3%.
* Cause: `crates/sm-topo-api/src/lineage.rs:204`; the closure `replaced(e)` scans all records of the op for every
  `Deleted` record: O(records^2) per op.
* Change: one `BTreeSet` of replaced entities built once. Prototype: 19.6 and 19.7 -> 18.4 and 17.0 s, identical hash.
  Owner: the file is in `sm-topo-api` (a frozen `-api` crate): no signature changes, but only the orchestrator may edit it.
  An hour. Grows with the record count, so bigger hex decks lose more.
* What is left of the hex rows (64% in `build_hex`, 46% on the pool in the imprint pair work `PairSpec`/`curve_curve`
  of `sm-boolean/src/pieces.rs:185`) is not understood here: the pool is entered (the main thread waits 72% on
  `latch::wait_and_reset`) yet the baseline shows wall = CPU at 1, 2, 4, 8 threads. Granularity (tiny `par_iter` per
  element) is the guess; unmeasured.

### F6. Size-field evaluation
* Workload: `fx-ref_mini3x3_h2`, `mesh.smesh`. Sample: `thickness::PlanarThin::at` 16.6% self, `grade::query` 7.0%,
  `curvature min_with` 6.5%, `SizeField::size` 3.7% self; inclusive `SizeField::size` 30.6% of the worker thread
  (ref_pin 15.8%). Callers: `sm_scheme_tet::refine::size_at` (inside `badness`) 2055 samples, `cdt::refine::measure` 1073.
* Cause: `crates/sm-scheme-tet/src/refine.rs:71`/`:95` re-evaluate the field for the same tet each time `badness` runs;
  `crates/sm-sizing/src/thickness.rs:168` loops over every polyline segment of each thin face that passes the box test.
* Change (estimate, not prototyped): memoize size per tet centroid/vertex in refine; an index over segments in `at`.
  Estimated 1.1 to 1.25x on thickness rows. Not touched by the "size field built once" item (that is construction, this
  is evaluation). Owner `sm-scheme-tet`, `sm-sizing`; no contract.

### F7. to_poly and validate (share measured, factor unmeasured)
* Sample, main thread: `mesh.to_poly` (`dualize`) 9.7% (mini3x3_h2), 19.3% (ref_pin), 19.8% (fx-pin); inside it
  `sm_poly::concave::bad_cells` 4.3 to 6.7%, `polydata::build` 4%, `MeshBuild::finish` 2 to 4.5%. `mesh.validate`
  (twice) 5 to 12%. Baseline measured `to_poly` +41 s on tet-N2. Not in the in-flight list. No prototype.

### F8, F9
* F8: after F1, `overlap_of` 26.9% inclusive, `intersection_area` 19.8%, `RawVec::grow_one` under it 10%
  (`crates/sm-boolean/src/merge.rs:548`, `poly2.rs:77`). Reuse buffers: estimate, not prototyped.
* F9: unmeasured: schedule longest rows first (`fx-ref_mini3x3_h2` is 17% of table CPU) to trim the tail of the
  4-job pool. No gain expected on a table that is CPU-bound.

## 4. Totals
Applying F1, F2, F3 (memoized), F4, F5 to the table: BEAVRS rows 74 -> about 24 s CPU, cube rows 51 -> about 39 s with F1 alone (second table run), less with F2, one import each with F3, hex rows -10%, mesh rows -12%. Measured sum of the F1 binary alone over all 80
rows: 381 s -> 285 s, but that comparison crossed a change of machine load (see top); use the A/B figures.

## 5. Not measured
* Row times at 8 threads, or any quiet-machine wall time; Colab was not used (the laptop sufficed for CPU and shares).
* The 70 rows below rank 10 (86 s CPU) were not sampled: STEP/CAD rows (curvature sizing), `testkit-loft_bspline`,
  `mx-pwr_assembly`.
* The cause of the hex build not scaling with threads (F5 note); F6, F7, F8 gains; the cache variant of F4.
* Sample shares come from 5 ms `sample` runs of the main binary at 1 thread; the pool thread is read by `THREAD=1`.
  The `sm_*` frames carry no line numbers in this build (only function names), so file:line comes from reading the code.

## 6. Scripts (decks/)
`rows.sh` per-row CPU of the table; `gen.py` rebuilds a row's import and mesh scripts; `sampl.py` runs and samples one
pid and reports rusage; `top.py` prunes a `sample` call tree (modes `self`, `incl`, `callers`, env `THREAD`);
`ab.py` alternates two binaries and compares user CPU and output hash. Prototype patches were not kept.
