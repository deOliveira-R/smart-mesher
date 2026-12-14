# W6 speed survey, area CODE: a sweep of the whole workspace

Base `fab97be8` (main `b85ec0e3` plus the rulings). Rule F8 item 4: a candidate enters the plan only with a measured
share on a named workload. Nominations that were only read are listed as `unmeasured` and ranked last.

## 0. Method, and what this sweep is

- Release binary, `CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`, `RAYON_NUM_THREADS=1` for every number below
  (`run1.sh`, `samp.sh`). The laptop was at load 80 to 200 the whole time, and user seconds moved by +-30 % between
  identical runs (the same wedge run: 8.2 to 12.1 s user). **So the gains below are in instructions retired**
  (`/usr/bin/time -l`, Apple silicon): identical to 0.1 % between repeats (145.9, 145.9, 146.0 G for three runs of the
  stock path), immune to load. Shares come from `sample <pid> 600 1` (1 ms) read by `incl.py`, `under.py`, `desc.py`
  (all threads, idle waits excluded; shares are of busy samples).
- The sweep went profile-first, not by reading 234 kLOC: three workloads were sampled whole, the hot functions read,
  then the code was grepped for the same pattern. Section 4 lists the twenty nominations with what became of each.
- Logs cited below are in the scratchpad as `/private/tmp/claude-501/s/606246766085/scratchpad/w6s-code-sample-{n5hex,n5wedge,p1sample,tetpoly,ops}.log`
  (sample files; `p1sample` = N5 wedge with F1), `w6s-code-time-{ab-stock1..3,ab-proto1..3,fl-a1..3,fl-b1..3,gr-1,gr-2,tet-a,tet-b,mini-a,mini-b}.log`
  (`/usr/bin/time -l` output with instructions retired) and `w6s-code-counters-{size,measure}.log`. (In the text `ab-stock1.err` etc. mean these.)
- Workloads (the scripts are in `code/`; the decks are generated: `python3 docs/design/w6/exit-assembly/gen_deck.py 5 10 <dir>` for the 5 x 5 deck,
  taken here from the HEX survey's copy, and the TET survey's `n2z0.05` deck, copied; the z half-height 10 is inferred from `hex.md`): **N5 wedge** = the 5 x 5 lattice deck of the HEX survey (`gen_deck.py 5 10`,
  25 pin cells, 307,620 wedges) with `n5-wedge.smesh` (default size thickness, vertical edges at 10 intervals,
  caps `trimesh`, volumes `sweep`, `mesh.auto`, `mesh.run`, `mesh.info`, `mesh.validate`, `mesh.quality`, CAD volumes);
  **N5 hex** = the same without the caps lines (142,050 hexes); **tet n2z0.05** = the TET survey's 2 x 2 deck at
  z half-height 0.05, `tet-n2z005-poly.smesh` (`mesh.auto(strategy: "tet")`, `mesh.run`, `mesh.to_poly`, 49,753 tets);
  **N5 ops** = N5 hex then six `session.export` calls (vtu, smsh, exo, msh, inp, openfoam) and `mesh.smooth`
  (`n5-ops.smesh`).
- Prototypes and counters are not applied: `m1-smooth-measure.patch` (the clean F1 change, 3 files, compiles, `cargo check`),
  `instrumented-all.patch` (F1 plus the counters and the `SM_STOCKMEASURE` toggle used for the A/B) and `no-gain-prototypes.patch`
  (the two prototypes that did not pay, section 1; re-created from the edits after the fact, same code as measured, not rebuilt).
  The tree is clean apart from this document and `code/`.

## 1. Ranked findings

Factors are for the named workload at one thread; "proto" = a throwaway binary, instructions retired A/B in one session.

| # | finding | workload | measured share | change | factor | output | owner / contract |
|---|---|---|---|---|---|---|---|
| F1 | `Cdt::optimize`'s smoothing calls `measure()` twice per ring triangle, and `measure()` always evaluates the size field at the centroid, but the smoothing reads only `sin_min`, which does not depend on the size. 820k of the 2.2M size-field calls of the run are thrown away | N5 wedge; tet n2z0.05 (its surface `trimesh`) | N5 wedge: 27.4 % of busy samples (5,432 of 19,800) are `SizeField::size` under `optimize`; tet deck: `Cdt::optimize` 14.8 %, `refine::measure` 18.2 %; 819,920 of about 2.2 M size calls (counter) | `measure_angles()` without the size call in `optimize.rs:89-90`, `front.rs:242`, `refine.rs:173` | **N5 wedge 1.34x** (145.9 G to 109.2 G instructions, 33.9 G to 25.1 G cycles); **tet deck 1.27x** (75.6 G to 59.6 G); mini wedge 49.3 G to 37.7 G instructions (1.31x; the proto side also carried the `live()` prototype, +1 %); hex route 1.0x (it does not use `trimesh`) | **bit-identical**: topology and geometry hash equal on N5 wedge (`efd08d01997dde37 1ab173975f1f071f`), mini wedge (`910a6bbe643a1b18 a8f367ca428398f3`, the pin of the HEX survey), tet deck (`17e5504633aaefb7 0da9126325602d2a`); proved by reading: `h` feeds only `r_over_h` | `sm-scheme-tri`; no frozen contract; about 2 hours with a test that `measure_angles` equals `measure` bit for bit on angles. **Absolute saving depends on W6-2**: the generation (`mesh_from_plan`, hence the smoothing) runs twice today, once in `mesh.auto`'s dry run (21.9 % of busy samples under `scratch_plan`, main thread, inclusive) and once in `mesh.run` (23.1 %); the sample cannot split the pool-thread work by caller, so the two passes are read as equal. If the in-flight plan reuse also keeps the dry run's generated mesh, one pass is left and the saving is about -12 % of today's instructions on N5 wedge (the ratio on the generation part stays); if it reuses only the plan, the full -25 % stands |
| F2 | every export hashes its whole output with the crate `sha2` 0.10.9 at 250 MB/s; the hardware path is not taken on aarch64 macOS (also not with `-C target-feature=+sha2`: 266 MB/s). System SHA-256 does 1.6 GB/s | N5 ops (six exports of the 142k-hex mesh, 140 MB) | 527 of 8,885 busy samples = **5.9 % of the script, 38 % of `SessionHost::export`** (1,358 samples); elsewhere 0.5 to 0.9 % | hash through an accelerated implementation (newer `sha2`, its `asm` feature, or a platform call), or hash while writing | microbench `shabench` (same bytes, same digest `d9b2...`): 0.31 s for 79 MB vs 0.05 s with `openssl`: 6x on the hash, about 1.05x on this script; on the Colab Xeon the figure is not measured (no SHA-NI before Ice Lake) | bit-identical (same digest, checked) | `Hash256::of` is in `sm-op-api` (frozen `*-api` crate): the dependency line and the helper are the orchestrator's; `sm-server/src/host.rs:655`; an hour |
| F3 | `mesh.validate` and `mesh.quality` after the run are serial | N5 wedge after F1 | `validate_with` 472 of 6,104 busy samples = **7.7 %**, `quality_report` 3.6 %; N5 hex before F1: 3.8 % and 1.6 % | parallel loops in `sm-diag` `validate_with` and the `sm-mesh-api` validators (the second is frozen) | **unmeasured**, estimate: 4 cores save two thirds of 7.7 %, 1.06x | bit-identical if the reduction order is fixed | `sm-diag`; `sm-mesh-api` frozen; half a day |

Measured and **not worth doing** (so nobody tries them again):

| nomination | workload | what was measured |
|---|---|---|
| `live()` in the size-field BVH computes a scaled hypot (3 divisions, a square root) for every node: add a cheap reject by the largest axis gap first (`index.rs:172`) | N5 wedge | **no gain**: 113.1 G vs 114.3 G instructions (the test costs more than it saves), same hash; samples show `Local::min_with` self 12.5 % unchanged |
| `Graded::query` computes `box_d2` three times per visited node (`grade.rs:56`): pass the parent's value down | N5 wedge | 109.2 G to 108.5 G (**0.6 %**), same hash; the compiler already shares it |
| the six exports other than the hash | N5 ops | vtu, smsh, exo, msh, inp, openfoam together 1,358 samples = 15 % of the script, 0.2 s each for 9 to 79 MB: no outlier; `SmshWriter` 331, abaqus 135, gmsh 154 |
| `mesh.smooth` (laplacian) | N5 ops | 528 samples = 5.9 % of the script on 142k hexes, of which `smooth::quality` 326: proportionate |
| `MeshBuilder::find_face` | N5 wedge | 1.3 to 2.7 % self; already an open-addressed index (`builder.rs:278`) |
| `NodeKey` hashing with `RandomState` | N5 hex | 54 samples = 0.4 % |
| `server::event_json` | N5 hex | 121 samples = 0.8 % |

## 2. Where the time is now, and what the in-flight items leave

- N5 wedge, stock, busy samples: edge size goals (`sizing_constraints`) 37.4 %, `trimesh` on the caps 34.9 % (of which
  `Cdt::optimize` 27.7 %, almost all size-field calls), interval solve 0.0 %, `mesh.validate` 5.0 %, `quality` 2.9 %,
  size-field builds 3.8 %, commit and the rest of the mesh build 6 %. **`Both::size` (the thickness field) is 72.5 % of
  all busy samples** (51.5 % on N5 hex, 36.1 % on the tet deck); its own cost is `PlanarThin::at` 32.6 % self,
  `Local::min_with` 14.8 %, `Graded::query` 8.7 %, `Both::size` 5.3 %, `sincos` 3.7 %.
- After F1 (sample of the prototype, 6,104 busy samples): `Both::size` is still 59.6 % (goals 50.4 %, `refine` 9 %),
  `trimesh` 11.6 %, validate and quality 11.3 %, the rest of mesh generation 12 %, builds 5 %.
- Counters on N5 wedge: every `PlanarThin::at` call that passes the box test reaches the exact loop (1.88 M calls,
  1.88 M exact, 517 segments each, 9.7e8 segments scanned); 0.9 calls per size query. The HEX survey's F3 (a hint and
  block boxes) and F2 (the sawtooth of the 256-gon, 11,245 evaluations per circle) act on this; **neither touches F1**,
  because F1 is in the generation jobs (`trimesh`), not in the plan. The size field once, parallel goals and the cap work of
  W6-2 do not touch F1; plan reuse halves its absolute saving only if it also drops the dry run's generation (see the F1 row).
- On the tet route the same field is the largest cost (36.1 % of the tet deck) and the TET survey's items (the
  refiner's `size_at` at 11.2 %, `mean_ratio`'s `fm_powf` at 8.6 %, `geom.rs:128`) sit on top of it. `fm_powf(2/3)` can be
  replaced by a cube root squared only by moving pins, so it is a ruling, not a free change.

## 3. Evidence per finding

**F1.** `n5wedge.sample.txt` (stock): `triangulate_chart_with` 6,907 samples, `cdt::refine::measure` 6,857 under it,
`Cdt::optimize` 5,491 (27.7 %). `under.py ... cdt8optimize SizeField4size` = 5,432 of 19,800 (27.4 %); `measure` under
`optimize` 5,451, so 99.6 % of those `measure` samples are the size call. Read: `refine.rs:73` `measure()` computes
`h = g.size(centroid)` unless a metric map exists; its `r_over_h` is the only use; `optimize.rs:89-90` uses `.sin_min`;
`front.rs:242` uses `.sin_min`; `refine.rs:173` `min_angle()` uses `sin_min` and `cos_min`. Counters (`instrumented-all.patch`,
`cnt1.txt`, `mcnt1.txt`): `measure` calls 1.05 M or more, of which 819,920 from the smoothing; `Both::size` calls 2.10 to 2.36 M
before and 1.31 to 1.57 M after (the counter prints every 2^18 calls). Instructions retired (`ab-stock{1,2,3}.err`
with `SM_STOCKMEASURE=1` against `ab-proto{1,2,3}.err`): 145,970 / 145,886 / 146,026 M against 109,209 / 109,110 / 109,153 M;
cycles 33.9 / 33.5 / 34.8 G against 25.7 / 25.0 / 25.1 G. Tet deck (`tet-a.err`, `tet-b.err`): 75,599 M against 59,572 M.
User seconds at the same time were 12.1, 11.3, 15.3, 14.2, 16.1, 15.7 (stock) against 11.6, 8.9, 10.7, 11.4, 11.5, 11.6
(proto): 1.27x on the minima, 1.33x on the medians, consistent with the instruction ratio but with a +-30 % scatter.
Why it is bit-identical: when `metric_map` is `None` the old code computed `g.size(centroid)` and used it only as
`h` in `r_over_h`; `size()` is a pure function of the chart (`chart.rs:615`). When a metric map exists `h` was already 1.0.
The three hashes above were compared stock against prototype in one session at one thread. Not run: more than one thread
(the change touches no ordering), the pave front (`front.rs:242`) on a deck that uses it, and the pin suite.

**F2.** `ops.sample.txt`: `finish_file` 474 samples under `export`; `sha2::compress256` 527 samples, all under
`SessionHost::export` (`under.py`); `host.rs:655` `Hash256::of(bytes)` hashes the full buffer after `write_atomic`.
`openssl dgst -sha256 o.smsh`: 0.05 s user for 79,286,000 bytes. `shabench` (a throwaway example inside `sm-op-api`, removed):
0.317, 0.320, 0.309 s (250 MB/s); with `RUSTFLAGS="-C target-feature=+sha2"` 0.299, 0.293, 0.295 s (269 MB/s). Digest equal to
`openssl`'s prefix `d9b2`. The gain on a real script is small (the hash is 5.9 % of six exports of one mesh); it grows
with mesh size, and every `session.export` pays it. Not measured: the Colab Xeon (the baseline box), where SHA-NI may be
absent, and `sha2` 0.11 or the `asm` feature (not tried).

**F3.** `desc.py n5wedge.sample.txt Host5query` and `p1sample.sample.txt`: `validate_with` 992 of 19,800 (5.0 %) stock, 472 of 6,104
(7.7 %) after F1; `quality_report` 566 and 220. N5 hex: validate 574 of 15,098 (3.8 %), quality 246 (1.6 %). The wait at
`LockLatch::wait_and_reset` under the query is `quality` handing work to the pool; `validate` has no parallel loop.

## 4. The twenty nominations

Measured here: 1 to 10. Read only (`unmeasured`, ranked last): 11 to 20.

1. `sm-scheme-tri/src/cdt/optimize.rs:89-90`: size lookup in the smoothing test. **F1.**
2. `sm-scheme-tri/src/front.rs:242`: the same in the paving front's `quality()`. In the F1 patch; the pave route is not in any workload here.
3. `sm-scheme-tri/src/cdt/refine.rs:173`: `min_angle()` evaluates the size field per triangle for a diagnostic. In the F1 patch; unmeasured.
4. `sm-server/src/host.rs:655`: serial SHA-256 of every export. **F2.**
5. `sm-sizing/src/thickness.rs:168` `PlanarThin::at`: 517 segments per call. Measured 18 to 33 % self; the HEX survey's F3 owns it.
6. `sm-sizing/src/index.rs:172` `live`: divisions per node. Measured, **no gain**.
7. `sm-sizing/src/grade.rs:56` `query`: repeated `box_d2`. Measured, **0.6 %**.
8. `sm-diag/src/validate.rs:278` `validate_with` and `sm-mesh-api/src/validate.rs:175` `validate`: serial. **F3**, share measured, gain not.
9. `sm-sizing/src/iia.rs:118` `key_f`: `f64 as u128`, 6.9 % self on N5 hex (`__fixunsdfti`); the HEX survey's F5.
10. `sm-topo-api/src/geometry.rs:476` `classify_point_on_face`: 5.4 % of an N5 hex run; the HEX survey's F4.
11. `sm-scheme-tet/src/geom.rs:128` `mean_ratio`: `fm_powf(2/3)`, 8.6 % of the tet deck self (834 samples). Pins move if replaced. TET survey.
12. `sm-scheme-tet/src/refine.rs:119` `badness` evaluates the user size for every pushed tet; `size_at` is 11.2 % of the tet deck. Needed for the heap key; a cache by tet is the only way. TET survey.
13. `sm-scheme-api/src/planner.rs:573`, `:632` `rebuild_classes` after each `refresh_copies`: the HEX survey's F8.
14. `sm-boolean/src/webcut.rs:193, 209, 351, 363`: `old_bodies.iter().find(|(_, vs)| vs.contains(&v))` per vertex (a scan inside a loop). The IMPORT survey found the merge pair search not slow; not on any measured path here.
15. `sm-op-api/src/engine.rs:71`, `session.rs:110, :373, :446, :506`: `state.clone()` per op and per snapshot; whether the clone is shallow (the layers are shared) was not read to the end. SESSION survey.
16. `sm-op-api/src/timeline.rs:138` `Check::of_with` (a `BTreeMap<String, Hash256>` rebuilt per commit): 0.9 % on N5 hex (134 samples). SESSION survey.
17. `sm-smooth/src/smooth.rs:84` `quality`: 3.7 % of the ops script; proportionate.
18. `sm-scheme-api/src/target.rs:142` `NodeKey` in a `HashMap<_, _, RandomState>` (SipHash): 0.4 %; the iteration order would have to be checked against the determinism rule before any change.
19. `sm-poly/src/dual.rs:183` `run` (`dualize`): 963 samples = 9.9 % of the tet deck at one thread (`polydata::build` 331, of which `slot_path` `polydata.rs:385` 219; `par_extend` 319; `finish` 141). The baseline puts `to_poly` at 41 s on tet-N2 at one thread, so this share will be larger there. Gain unmeasured; owner `sm-poly`.
20. `sm-topo-api/src/geometry.rs:299, :301, :308` `sample_face`: a `Vec` for the panel order and a `Vec` of Gauss nodes allocated per edge panel, so `classify_point_on_face` (nomination 10) allocates about 17 vectors per edge per call; folded into nomination 10's 5.4 %, not separated.
(Also read and dismissed with a measured share: `find_face` `sm-mesh/src/builder.rs:534`, already an open-addressed index, 1.3 to 2.7 %; `event_json` `sm-server/src/server.rs:338`, 0.8 %.)

## 5. What I could not measure, and how thin the reading was

- Wall time on a quiet machine: the laptop never fell below load 80, so every figure that matters is instructions retired
  or a share; the Colab job was not used. Instructions are not time: a change that removes calls to a memory-bound routine
  gains more or less than its instruction share (here cycles moved with instructions, 1.33x against 1.34x).
- F1 at more than one thread (the generation wave is parallel on the wedge route; the change removes work inside a job and
  cannot change the schedule, but the ratio at 4 or 8 threads was not run), on the paving route, and against the pin suite.
- F2 on the Colab Xeon, and any Rust replacement of the hash.
- F3's gain, and the other unmeasured nominations (11 to 20).
- The reading sweep is thinner than the brief asks. Pattern classes that were **not** searched: debug checks left in release
  paths, `format!`/string building in hot paths, per-element allocation in loops other than the one in nomination 20, and
  whole-model `clone()` (one grep was tried and failed on a shell glob, then not repeated). What was done: three profiles
  read to the bottom, then code read at the hot spots and grepped for the same pattern (`contains(&` inside loops across
  `sm-boolean` and `sm-cadio`: only the `webcut.rs` ones are plausible; `par_iter` is present in 40 files, so a serial
  loop over independent work is found by the profile, not by absence of rayon).
- The commit trailer names Opus 5.5 as the task instructs; the session's attribution reminder names Sonnet 5.5. I followed the task.
- The real 17x17: only through the HEX survey. This sweep used the generated 5 x 5 deck and the TET survey's small deck.
- `sample` at 1 ms undercounts when the machine is loaded (busy samples 19,800 against 17.0 s user in one run, 6,104 against
  8.2 s in another); shares are used inside one run only.
