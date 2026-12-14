# W6 speed survey: geometry intake (IMPORT)

Area: `model.import_openmc` and `model.import_step` (+ `model.defeature`) through sm-csgio, sm-csgbrep,
sm-boolean, sm-cadio, sm-topo, sm-model. Code base: main `b85ec0e3` plus the docs of `fab97be8`
(no code differences in the crates measured). Rule F8 item 4: a candidate enters the plan only with a
measured share. Reading-only nominations are at the end under "unmeasured".

## How it was measured

- Release binary with `CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`, `RAYON_NUM_THREADS` set explicitly.
- The laptop was at load average 250 to 340 the whole time, so wall times are noise. Every figure below is
  **user CPU seconds** (`getrusage` of the child, `run_import.py`) or **share of `sample` stacks**
  (`sample <pid>`, 1 ms; `selfsum.py`, `callers.py`, `tree.py` read the sample files).
- Output identity: `run_import.py` prints a sha256 of the `print` events (counts of vertices, edges, faces,
  volumes, and the volume of every volume at full double precision, or the refusal text). The prototypes are
  compared by that hash. This is not the session state hash; it covers topology counts, all volumes and the
  refusal text, so it is weaker than the pins and is said so per finding.
- Prototypes are throwaway (`prototypes.patch`, a diff against `b85ec0e3` crates; not applied, no crate
  changed in this commit). The Colab job was not used (see "not measured").
- Laptop CPU seconds are lower than the Colab baseline (beavrs 36 s here against 65 s there; hex 19 s here);
  the shares are what transfer.

Decks: `docs/design/w6/speed/import/run_import.py <smesh> <deck> [defeature]` (makes the stage and import
script, runs it, prints user/sys/wall and the hash), `sample.sh` (run plus `sample`), `proto.sh`, `envrun.sh`.

## Result table (ranked by measured gain)

| # | Finding | Workload | Measured | Change | Factor | Output | Owner | Size |
|---|---|---|---|---|---|---|---|---|
| 1 | Lattice copy scans the whole model per shape handle (quadratic in copies) | `beavrs-assembly` import, 1 thread | 36.1 s user; 94 % of samples under `transform_cells`: `replace_curve` 61 %, `replace_surface` 23 %, its own passes 7 % | store keeps (or is told) the users of a handle; `transform_cells` stops scanning every edge and face | **2.27x measured** (36.1 to 15.9 s) with only the two store scans removed; the rest (the 7 % own passes, and the dirty marking done properly) is estimated at 3 to 4x in all | bit-identical on the 4 decks checked (hash equal) | sm-topo (store), sm-model; no frozen contract if the index is internal; a batch `replace_curves` would change `TopologyEdit` in sm-topo-api | hours to 1 day |
| 2 | Coplanar face pairs test every edge against every edge with the numeric curve-curve solver | `openmc-hex-y-7ring` import (same cost in x-7ring and y-mixed), 1 thread | 53 % of user CPU (curve_curve 14582 of 27744 busy samples); 709k edge pairs per run, 252k of them numeric (circle or arc) | box test of the two edge ranges before `cc::curve_curve` in `coplanar_pieces` | **1.88x measured** (20.4 to 10.9 s user); 97.3 % of pairs skipped, 0 wrong in the 689k skipped (checked by running them anyway) | bit-identical on the deck (hash equal); the prototype box is not provably conservative, the real one must be (analytic arc extremes) | sm-boolean (`pieces.rs`) | hours |
| 3 | `LineageLog::cut_outcome` is quadratic in the records of one op | `openmc-hex-y-7ring`, 1 thread | 7.5 % of busy samples (2077); one call per import | build the set of replaced entities once | **1.07x measured** (19.4 to 18.1 s); grows with the square of records, so more on larger decks | bit-identical (hash equal) | sm-topo-api `lineage.rs` is a frozen contract file: the orchestrator edits; no signature change | under an hour |
| 4 | Serial per-piece `volume_moments` / `face_moments` on the main thread | `openmc-hex-y-7ring`, 1 thread | 7.6 % of busy samples (2110): `partition.rs:582` per piece, `op.rs:865` per group | `par_iter` over pieces (read only) | estimated 1.05x on 4 cores (share is 7.6 %, at most 1.08x); not prototyped | bit-identical if reduced in order | sm-csgbrep | hours |
| 5 | Union of the hex prisms is a fold (`boolean_ordered` `fuse2` per prism) that re-imprints and re-classifies the whole growing solid each step | `openmc-hex-y-7ring`, 1 thread | 7.4 % of busy samples (2064), of which `imprint_classify` 1442 | unite as a tree (pairs, then pairs of pairs) or classify only the touched faces | unmeasured (share 7.4 %, grows with prism count: 7 rings here, more rings are worse) | tree order moves the topology order: pins likely move | sm-boolean / sm-csgbrep | days |

Not findings (measured, below noise or no share): `import_step` + `defeature` on all 11 STEP decks (user 0.02 to
0.04 s each); `openmc-assembly-17x17` import (user 0.55 s at 4 threads; 1.4 to 1.5 s in the loaded
back-to-back runs); the merge pair search in sm-boolean (see "what is not slow"); `openmc-mini-3x3`,
`openmc-pin*`, `openmc-cone-torus`, `openmc-triso-lattice` (0.04 to 0.3 s).

Intake table, on the Colab baseline (192 s at 8 threads, 199 s at 1): the beavrs row (65 s) and the three hex
rows (about 19 s CPU each on this laptop) are about 60 % of the table. Findings 1 and 2 would take them to
about 30 s and 3 x 10 s.

## Evidence

### Per-deck cost (`rows1.log`, `rows2.log`; 4 rayon threads, user CPU)

| deck | user s | notes |
|---|---|---|
| openmc-hex-x-7ring | 19.65 | 1362 vertices, 509 volumes |
| openmc-hex-y-7ring | 19.01 | same model |
| openmc-hex-y-mixed | 18.78 | 502 volumes |
| openmc-assembly-17x17 | 0.55 | 1131 volumes |
| beavrs-assembly (1 thread) | 36.14 | ends in the `csg.merge` refusal |
| openmc-triso-lattice | 0.10 | |
| everything else openmc | 0.03 to 0.07 | |
| 11 STEP decks, import + defeature | 0.02 to 0.04 | |

The hex import costs 37 ms per volume against 0.5 ms per volume on the 17x17: the hex route builds one solid
by webcutting a box with every surface and uniting hexagonal prisms, with no prototype reuse
(`build_hex`, `op.rs:748`), so the whole deck goes through the general kernel.

### Finding 1: beavrs, 13.5x the faces for about 49x the time

`sample` of `beavrs-assembly` at 1 thread (`w6s-import-beavrs-assembly.sample.txt`, 87.6 k samples, main thread
97 % busy, the one rayon worker idle):

| frame (inclusive, main thread) | samples | share of busy |
|---|---|---|
| `sm_model::xform::transform_cells` | 80505 | 94 % |
| of which `TopologyEdit::replace_curve` (`sm-topo/src/ops.rs:1630`) | 51945 | 61 % |
| of which `replace_surface` (`ops.rs:1646`) | 19203 | 23 % |
| of which `transform_cells` itself (`sm-model/src/xform.rs:454-466`) | 5597 | 7 % |
| `build_subset` (the cuts) | 3495 | 4 % |

All of it sits under `build_reusing` (`op.rs:472`): the lattice copies (`model.copy` of a prototype, then
`transform_cells`, `sm-model/src/copy.rs:364`).

Cause (code): `replace_curve` finds the edges that use the curve with
`s.cells(Dim::Edge).iter().filter(carrier.curve == id)` (`ops.rs:1634`), and `replace_surface` scans every face
and volume the same way (`ops.rs:1657`), once per shape handle of the copied element, and `transform_cells`
first walks every edge and face of the model to decide whether a handle is shared (`xform.rs:454, 461`). So one
copy costs (handles in the element) x (cells in the whole model), and a lattice makes (copies) of them: the
product grows with the square of the lattice. The caller has already checked that every user of a handle is
inside the selection (`SharedShape`), so the users are the closure's own edges and faces.

Prototype (`prototypes.patch`, env `SM_PROTO_SCAN`): skip both scans. Same refusal text (hash `6f3c6fca7da2`
both), `beavrs-assembly` user CPU **36.14 s to 15.89 s**. Four other decks give equal hashes (17x17
`a5fed05f5126`, mini-3x3 `00c55be36004`, triso `8a13b2239677`; the dirty-edge marks are skipped in the
prototype, so a correct version must still mark the users dirty: from the closure, which is cheap). The
remainder (15.9 s) still holds the 7 % own passes and the imprint/merge work, so the full fix is estimated
to land at 3x to 4x; that part is not measured.

What it buys: beavrs still ends in `csg.merge` (W6-BL-26), so the gain is intake-table time now. It also
applies to every `model.copy` and `model.move` of a large selection in a big model (instancing, F8 item 5),
which share `transform_cells`. The 17x17 is not hit (0.55 s).

### Finding 2: coplanar edge pairs, the hex decks

`sample` of `openmc-hex-y-7ring` at 1 thread (`w6s-import-hex1.sample.txt`, 38.0 k samples): main thread busy 8000
(21 %), the single worker busy 19744 (52 %), the rest waiting. Worker frames: `pieces::coplanar_pieces` 15054,
`cc::curve_curve` 14582, `cc::dist_to_range` 12872, `libm sincos/atan2/rem_pio2` 4000+ (the circle evaluator),
malloc/realloc 3400 (a `Vec` per `project`). That is 52.6 % of all busy samples in `curve_curve`.

Cause: `coplanar_pieces` (`sm-boolean/src/pieces.rs:502`, the `Coincident` branch of `compute_pair`) takes every
boundary edge of face A against every boundary edge of face B (`for ie in &into_edges`, no box test) and runs
`cc::curve_curve` (`cc.rs`). Line/line is closed form; everything else is `numeric`: 161 samples of the first
curve, each a closest-point projection on the second, then golden-section (up to 80 steps) at every local
minimum. A circle against a circle costs hundreds of projections, and almost all pairs are far apart: pins
of one layer against the other pins of the same plane. Counted with the prototype counters (`SM_PROTO_LOG`):
709 k edge pairs per run, 252 k of them numeric. With a box prefilter (65 samples per edge, padded by
1e-3 of the box diagonal and 10 tolerances): 689 k pairs skipped (97.3 %), numeric pairs 252 k to 2.4 k.

| mode | user s (1 thread) | hash | skipped pairs | wrong skips |
|---|---|---|---|---|
| 0 counters only | 20.37 | `44f37c80001b` | 0 | n/a |
| 1 prefilter on | **10.86** | `44f37c80001b` | 689328 | n/a (not run) |
| 2 prefilter computed but pairs still run | 20.44 | `44f37c80001b` | 689328 | **0** |

Mode 2 is the check that the filter never drops a pair that has a hit or an overlap. The deck's hash (counts and
509 volumes) is equal. The real change needs a conservative box by construction: lines by their ends, circles and
ellipse arcs by the analytic extremes of the arc, NURBS by the control-point box; the sampled box of the prototype
is not a proof.

Scaling note: the same sample at 4 threads (`hex4.sample.txt`) shows the three extra workers at 1.5 % busy
each while the main thread waits (13143 of 19703 samples in the rayon latch). The parallel loop in
`pieces::compute` (`par_iter` over pairs) has a few huge coplanar pairs and thousands of tiny ones, so it does
not scale (matching the baseline: wall equals CPU at 1, 2, 4, 8 threads). After finding 2 the coplanar pairs
are cheap and the remaining serial parts decide the speed-up: findings 3, 4, 5.

### Finding 3: `cut_outcome`

`sm-topo-api/src/lineage.rs:209`: `replaced` is a closure that runs `records.iter().any(...)` for each record of
the op, so n records cost n^2. `commit_topology` (`sm-layer-api/src/model.rs:549`) calls it once with all the
records of the import (2077 main-thread samples, 7.5 % of busy). Prototype (set instead of scan, env
`SM_PROTO_LIN`): 19.42 s to 18.07 s user, hash equal. It is small on this deck (the records are in the tens of
thousands) and grows with the square of the records; it does not appear in the beavrs sample (that run is refused
before the final commit), so it is a hex and future-lattice item.

### Finding 4: serial moments

`partition.rs:582` (`topo.volume_moments(vol)` for every piece of every cut result) and `op.rs:865` (volume check of
every element) are read-only, independent per piece and run on the main thread: `TopologyView::volume_moments` and
`face_moments` 2110 samples. `par_iter` over the pieces with the results used in order keeps the output.

### Finding 5: the prism union fold

`build_hex` unites all the hexagonal prisms with one `boolean(Unite, [first], rest)` (`op.rs:910`); the boolean
folds (`boolean.rs:221-`): it fuses the grown solid with each remaining prism that touches it, so every step runs
`imprint_classify` on the whole accumulated solid (`volume_faces(va)` is every face so far, then every
fragment is classified again). 2064 main-thread samples (7.4 % of busy), 1442 in `imprint_classify`. Not
prototyped: a tree fold changes the order of the topology, so the pins would move.

### What is not slow (measured, so nobody re-nominates it)

- Merge pair search (`merge.rs` `vertex_pairs`, `edge_pairs`, `face_pairs`, x-sweep): 5 samples of 87615 on
  beavrs, 10 on the hex deck. The x-sweep in `face_pairs` is a plausible quadratic on a long lattice row but does
  not show at these sizes.
- `candidate_pairs` (BVH) is not the cost: 843 of 19703 main-thread samples in the 4-thread hex sample, under `imprint_classify`.
- STEP and defeature: 0.02 to 0.04 s per deck, nothing to survey.
- The 17x17 import: 0.55 s.

## Left after W6-2 items in flight

Plan reuse, size field once, parallel edge goals, passed faces across replans, the interval cap, the swept cell
estimate, the wedge strategy and instancing do not touch intake. What is left in this area is findings 1 to 5.
Finding 1 interacts with instancing: both go through `build_reusing` and `transform_cells`; do 1 first, because
instancing on the current store would still pay the scans per instance.

## Not measured

- No quiet-machine run (Colab not used; the laptop numbers are CPU seconds at load 250 to 340). Thread scaling
  of the hex import after finding 2 is unmeasured (a loaded laptop cannot show it).
- Finding 1's remaining 7 % (`transform_cells` own passes) and the correct dirty marking are not prototyped;
  the 3 to 4x total is an estimate. The beavrs refusal comes before the end of the full import, so the time
  after the first refusal point (the full 17x17-style post-import checks of beavrs) is not seen.
- The hash is of counts, volumes and refusal text; session state hashes and the pins were not run.
- Finding 4 is a share only; finding 5 has a share and no prototype.
- Unmeasured nominations from reading: `FaceCache` is built per pair in `compute_pair` (`pieces.rs`, one per pair, so a
  face in many pairs rebuilds its model; `build_model` is 562 self samples, 1.5 %); `build_subset` cuts one piece at
  a time through `&mut topo` so independent pieces cannot run in parallel without a store that allows concurrent
  edits (structural, days); `coplanar_pieces` could split over source edges with rayon once finding 2 is in.
- The hex route (o-grid sweep) and the mesher are other areas.

## Files

`run_import.py`, `sample.sh`, `proto.sh`, `envrun.sh` (runners); `selfsum.py`, `callers.py`, `tree.py` (read `sample`
output); `prototypes.patch` (the three throwaway patches: coplanar prefilter and counters, `cut_outcome` set,
store scan skip; against `b85ec0e3`). Logs: `/private/tmp/claude-501/s/606246766085/scratchpad/w6s-import-*`.
