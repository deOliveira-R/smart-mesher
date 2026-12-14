# W6-2 INST: design study for W6-BL-26 (lattice-element conformity) and instancing

Base `fab97be8` (main `b85ec0e3` plus the F8/F9 rulings). A design study: no library code is committed. Everything under
`docs/design/w6/instancing/` is a script or a measurement driver; `instrumentation.patch` (timers, a debug print, and the
`regularize` experiment) is **not applied** to the tree, it only reproduces the numbers of section 5.

Words: **measured** = a number a command in this document printed; **inferred** = reasoning from code or from measured numbers, not run.

## 0. Answers in short

1. **The import records no copy relation, and neither does the scripted lattice.** `model.copy` keeps no lineage and the importer writes lattice
   frames and slot tags only; the mesher does not read either. The "45 of 249 copied surface jobs" of `tools/w4_regions.smesh` are **sweep
   targets** (the top cap of each of the 45 swept volumes is a copy of its own bottom cap), not lattice copies. `profile-lattice.md` sections 1 and 5
   state the wrong cause for them. Today a copy relation exists only between faces and curves; `CopyConstraint` refuses a volume.
2. **Equal pins are meshed differently because the interval problem is a global min-max with no symmetry in it.** Distinct (shape, interval assignment)
   classes of volumes against 7 shapes (all measured on the stock binary at `fab97be8`): hex route mini 17, 5x5 24, 11x11 24; wedge route mini 14, 5x5 15,
   real 17x17 20. The class count **saturates** with lattice size (24 at N = 5 and N = 11); it does not grow with the cell count. The rule "every wall
   of the same outline gets one count" gives 7 classes at every size, at a measured price: the guide tube loses its own circle count (60 to 48 on the hex route),
   real cell counts change by -4.1 % to +2.0 % (hex) and +0.1 % to +0.9 % (wedge). It also changes the solver's problem: the real 17x17 hex plan, which the stock
   binary cannot solve ("search budget exhausted"), solves once the walls are fixed.
3. **BL-26's premise is not what the code does.** The first failing pair in BEAVRS is two copies of the **same** universe (fuel, 15), not two different
   neighbours. In the flat (conformal) partition every element-to-element interface has the same 21 faces on the same 22 z levels whatever the two universes
   are. The prototype's wall faces carry extra vertices (at the strap offset 0.0194 cm from the corner) on one side and not on the opposite side, so a prototype
   and its translate disagree. A pairwise imprint would fix it; a cheaper fix is one shared subdivision of the walls (section 3). Either way, **a lattice
   element does not become a different shape because of its neighbour universe** in the measured deck.
4. **Design: detect translation-congruent volumes after the interval solve and mesh each class once.** The unit is the *planned* class (shape plus the
   interval assignment), so imprinting (BL-26) cannot invalidate it and BL-26 does not have to precede it. It needs one sharpening of `sm-scheme-api` (volume
   copy classes with a stated closure onto faces, edges and vertices) and nothing in `sm-model-api`, `sm-mesh-api` or `sm-topo-api`.
5. **The gain depends on the route and is smaller than `profile-lattice.md` said.** On the hex route the generation jobs are about 1 to 3 % of a 5x5 run; the plan (size
   field and interval solve, done twice because `mesh.auto` meshes first) is the bulk. On the wedge route (the route of exit test W) the surface jobs (trimesh) are the generation
   cost, and instancing removes most of them. Details and the bound in section 5.

## 1. How the importer builds a lattice and what a "copy" is today

**Import** (`crates/sm-csgbrep/src/op.rs`, `reuse.rs`).
- `options.reuse_lattices` (default true). `reuse::plan` accepts a lattice that is rectangular, a leaf, placed once, translation only, with every element a whole box inside the
  cells that enclose it, every slot present, and the elements of one universe placing the same cells. It skips a lattice where every slot has its own universe. Hex lattices keep the flat partition.
- `build_reusing`: phase A cuts **one prototype element per distinct universe** (`partition::build_subset`, a flat cut of that element) and the remainder of the deck; phase B places the other
  slots with `model.copy` translations (runs along x, then y, then z); phase C merges the elements, imprints the remainder on the elements it touches, merges again and, since W6-0b, reads the statuses of the last merge
  (`judge_merge`). **The elements are merged, never imprinted on each other.**
- `reuse_lattices: false` cuts every element flat. It is conformal and, measured by F5, did not finish on the 17x17 in 900 s. Measured here on a 3x3 BEAVRS lattice (375 volumes, z 0 to 460): 8.1 CPU s.
- After the import the model holds real bodies with shared faces, lattice frames `lat<id>` and per-volume slot tags (`write_frames_and_tags`). The `Instancing` tables of `sm-model-api`
  (prototypes, placements, a virtual flatten) are not used: they never produce shared faces, which a conformal mesh needs.

**Why no copy relation is recorded.** `ModelCopy` says in its own rustdoc "a copy has no lineage link to its source beyond `Created`". The importer calls it and records only the slot. The scripted
`model.copy(..., lattice: "lat20")` does the same: it tags slots from centroids. Neither the tags nor the frames are read by `sm-scheme-api` or `sm-mesher` (no `lattice` in either crate).

**What the mesher does with a copy.** The planner builds `CopyConstraint`s from exactly four sources (`planner.rs`): deck boundary pairs (`CopyReason::Deck`), the target caps of a sweep (`SweepTarget`), a user
`copy` scheme in the intent (faces and edges only, `user_copies`), and the closure that adds the edge copies implied by a face copy (`Closure`). `refresh_copies` rejects any copy whose ends are not
faces or edges, and `KeyMapper::new` says "only curve and surface copies are supported". The classes (`Plan.copies`: a root and members with `from_root` and a vertex map) become `Selection::Copy`; the member's job is
`copy::copy_patch`, which maps node keys through the vertex and edge correspondences, moves the points by the transform and flips the winding if the transform is improper; no scheme runs. Members written by a parent scheme are only verified.

**The 45 of 249, measured.** `tools/w4_regions.smesh` up to `mesh.auto(hex_only)`, then `mesh.plan(targets: all volumes)`:

| rows of the plan | count |
|---|---|
| surface rows with scheme `copy` | 45 |
| of them, `copy of Surface(...)` with the target at z = +0.5 and the source a face of the same volume (the bottom cap) | 45 of 45 |
| curve rows with scheme `copy` (the closure) | 132 |
| volumes: `map` 72, `sweep` 45; faces: `map` 384, `ogrid` 9, `pave` 36 | 117 volumes |

So the 45 are the 45 sweep targets. There is no lattice copy in the plan. The same is true of the generated lattices: a 5x5 hex run has 99 surface copies and 134 curve copies (the sweep targets of 99 volumes), and no volume copy.
Cost of a copy job against a scheme job (g5, hex route, 233 surface scheme jobs against 99 copy jobs): 0.1 thread-s against 0.002 thread-s (loaded laptop, indicative).

## 2. Why identical pins are meshed differently, and what an equal-class rule does

**Method.** `dump_plan.smesh` prints, from a `mesh.plan(targets: all volumes)` of the stock release binary, every volume, face and edge (measure) with the planned count of every edge; `classes.py` groups the volumes by
a translation-invariant **shape** signature (volume, and every face's and edge's size and position relative to the volume's bounding box corner, rounded to 1e-5) and by shape **plus the count of every edge**. A face or an edge is
classed the same way for the job counts. The size set-up is that of `exit-assembly` (`size_thick_z.txt` for the hex route with `mesh.auto(default)`, `size_thick_z_wedge.txt` for the wedge route), z = +-10, 10 axial intervals.

**Distinct classes today (measured).**

| deck | route | volumes | shapes | (shape, assignment) classes | generation jobs now (volumes + faces + edges) | job classes |
|---|---|---|---|---|---|---|
| mini 3x3 | hex | 35 | 7 | **17** | 297 | 61 |
| mini 3x3 | wedge | 35 | 7 | **14** | 297 | 45 |
| 5x5 | hex | 99 | 7 | **24** | 809 | 79 |
| 5x5 | wedge | 99 | 7 | **15** | 809 | 47 |
| 11x11 | hex | 483 | 7 | **24** | 3,833 | 80 |
| 17x17 (real deck) | wedge | 1,131 | 7 | **20** | 8,921 | 54 |
| 17x17 (real deck) | hex | | | stock binary refuses: `infeasible: search budget exhausted, feasibility unproven` (66 CPU s) | | |

Where the classes come from (mini, hex route; `classes.py --detail`): the fuel disc has two classes (circle count 46 on the four corner pins, 48 on the four pins next to the guide tube), the gap and clad two each, and the moderator
cell of each of the 8 pins is its own class (four corner cells have the multiset of counts 10 x5, 11 x4, 12 x4 and 46 x2 but with the walls 11 and 12 in different places, which a translation does not map). Wall edges are 9, 11, 12 and 15; the circle is the sum
of the four wall counts of its cap (ogrid row `n = m0 + m1 + m2 + m3`, `crates/sm-scheme-ogrid/src/scheme.rs`), and the interval solver's objective is the lexicographic minimum of the maximum relative deviation, then the sum, then the smallest vector (`iia.rs`). Nothing in it asks that two
congruent edges differ by zero, so the minimiser breaks symmetry wherever the sizing goals (which depend on the distance to the guide tube) differ a little. This is measured, not new: `exit-quality.md` found the 46 and 48.

**What constraint makes equal shapes get equal counts.** Two forms, both with edges in a class forced equal (the solver already merges single-edge equalities into classes, `IiaSolver`):
- **U1, "one count per wall orbit"**: the in-plane edges of the caps that are translates of each other (all x walls; all y walls) share one count. Applied by hand with `mesh.intervals` on the wall edges (`walls.py`, `exp_walls.py`; stock binary, nothing in the library changed):

| deck, route | walls set to | feasible | classes | circle counts | real cells (`mesh.run`), base then U1 | est. cells (`mesh.plan`), base then U1 |
|---|---|---|---|---|---|---|
| mini, hex | 12 | yes | 7 | all 48 (guide tube 60 to 48; corner pins 46 to 48) | 55,030 then 52,800 (-4.1 %) | 625,287 then 621,605 |
| mini, hex | 12 on guide-tube walls 15 elsewhere 12 | **no**: the pins next to the guide tube get walls 15+12+12+12 = 51, odd | | | | |
| mini, hex | 15 | yes | 7 | all 60 | | 971,257 (+55 %) |
| mini, wedge | 9 | yes | 7 | circles unchanged (77, 78, 82, 92) | 109,240 then 109,380 (+0.1 %) | 1,648,530 then 1,645,305 |
| 5x5, hex | 12 | yes | 7 | all 48 | 142,050 then 144,960 (+2.0 %) | 1,689,923 then 1,767,640 |
| 5x5, wedge | 9 | yes | 7 | unchanged | 307,620 then 310,320 (+0.9 %) | 4,607,467 then 4,609,629 |
| 11x11, hex | 12 | yes | 7 | all 48 | | 8,009,919 then 8,643,849 (+7.9 %, estimate only) |
| 17x17, hex | 12 | **plan solves** (53 CPU s) and the budget then refuses it (2.012e7 against 2e7 estimated) | | | | |

  (Estimated cells are `Driver::estimate_cells`, known to be 2.4x to 11x high on these decks (`exit-assembly.md`); only the relative change is of use. The volumes of the real meshes are equal: 285.768 and 793.8.)
  **Which pins move** (mini, hex): 60 of 142 edge counts change, every cell changes: wall 9 to 12 (8 edges), 11 to 12 (16), 15 to 12 (8); circles 46 to 48 (24 edges, the four corner pins), 60 to 48 (4 edges, the guide tube). Wedge: 32 of 142 (walls 8 and 15 to 9); no circle moves.
  The guide tube then has 48 divisions where today it has 60. The curvature rule would ask for far more (n = 76 at r = 0.41, `exit-quality.md`); 46 and 48 already exceed the tolerance, so this is a quality change in degree, not a new defect, but it is a change of the guide tube's resolution on the hex route. Uniform 15 would keep the guide tube and cost 55 % more cells.
- **U2, "class by neighbourhood"** (keep the guide tube's 15 walls, the pins' 9s and 12s, but tie equal neighbourhoods): classes would be the (universe, neighbour signature) pairs; `neighbours.py` bounds them: mini 9 (4 face neighbours) or 7 (which faces differ), 17x17 14 or 10, 28 with corners. The by-hand test above (guide-tube walls 15 against 12 elsewhere) fails on parity, so a U2 rule cannot be a count per wall class; it has to be a symmetry of the whole solution about the guide tube (equal counts for edges that are images under the lattice symmetries that fix the deck, 8 for a centred guide tube). **Not run** (needs solver and planner code); inferred to give about 9 classes at 5x5 and to need rotation and mirror copies, which `copy_patch` supports for surfaces (improper transforms are legal) but not for volumes.

**Today's classes need no constraint to be exploited.** The assignment is what the solver produced, so volumes with the same shape and the same counts **are** the same mesh up to translation (same scheme, same inputs). Instancing by the planned class (section 4) therefore moves no pin by itself; U1 only makes the classes fewer (24 to 7), and a smaller interval problem as a side effect.

**Effect on the solver (measured).** The real 17x17 hex plan: stock, 66 CPU s and `search budget exhausted, feasibility unproven`; with every in-plane wall fixed to 12, 53 CPU s and a solved plan (then the budget refusal). F9 item 2 lists the solver's 512-class cap as a need of exit test W; fixing counts per wall orbit removes the cause of it
(the coupled component), whatever else is done to the cap. (The same plan on the wedge route solves today, 69 CPU s.)

## 3. BL-26: where neighbouring elements meet, and what an imprint costs

**Reproduction.** `gen_beavrs_small.py` writes a BEAVRS-assembly deck (same cells, surfaces, 1.25984 pitch) with a small lattice. 2x2 `15 15 / 27 33` (fuel, fuel / guide tube, instrument tube) with `reuse_lattices` on: `csg.merge`, first pair
`Face#36 (cell 1253[0,1,0]/80/28)` and `Face#2071 (cell 1253[1,1,0]/80/28)`: **slots [0,1,0] and [1,1,0] hold the same universe 15**, cell 80 is the same cell, one is the prototype and one a translate. With the debug print of `instrumentation.patch`
(`SM_W62_DBG`): **110 overlapping face pairs on this single adjacency**, all on the box wall and the grid straps. The pairs have different coedge counts (4 against 6, 5 against 4, ...). The vertex lists of the first three pairs
(z in cm, y relative to the element's lower edge, box side 1.25984):

| pair (cell) | face A (prototype side) | face B (translate side) |
|---|---|---|
| 80/28 (water, z 415.164 to 423.049) | corners plus y = 1.2401 on its bottom edge | corners |
| 80/12 (water, z 35 to 37.1621) | corners plus y = 1.2401 | corners |
| 80/24 (water, z 312.528 to 359.01) | corners | corners plus y = 0.0194 on the top and the bottom edge |

0.0194 = 0.62992 - 0.61049: where the plane of the grid strap's inner side (surfaces 11 to 14, +-0.61049) meets the box wall. So the faces' footprints are equal and the **edge subdivisions differ**, and differ asymmetrically between the two opposite walls of one prototype.

**The flat partition (conformal) has no such vertices.** `interface_faces.smesh` after `reuse_lattices: false` on the 3x3 deck (375 volumes): each of the 6 interior interface planes (three rows, two planes; pairs 15-15, 15-27, 15-33 among them) has **21 faces on the same 22 z levels**
(the 16 grid planes, 1, 4, 5, 6, and the two ends), area 579.53 each; `corner_edges.smesh`: every interior and exterior corner line has 21 vertical edges on the same 22 levels. So the true outline of the interface does not depend on which two universes meet, in this deck (inferred for
the three universes of this deck because all of them take their outer cells from the same grid universe 6; not measured for a deck whose universes differ at the wall).

**The "4096 overlapping pairs" of F5 are not reproduced.** 110 per adjacency measured; the 17x17 has 544 adjacencies, so about 6e4 pairs would be the figure (extrapolated). the number 4096 occurs in the importer only as the cap of a Fourier-Motzkin elimination in `deck.rs` (`extent_along`), which is unrelated; where F5 took the figure from is not known to me.

**An experiment that failed (uncommitted prototype).** Calling `sm_boolean::regularize_volumes` on each prototype before the copies (`SM_W62_REG` in the patch) joined 3 to 4 edges and **0 faces**, and the refusal is unchanged (same pairs). The extra vertices are not
degree-2 leftovers; they are real splits of the strap faces' neighbours that the prototype keeps and the flat cut does not.

**Costs and the two fixes.**
| fix | what it does | cost | effect on distinct element shapes |
|---|---|---|---|
| (a) pairwise element imprint | `imprint_bodies` on each adjacent pair of elements (and merge) | one kernel call per adjacency: 544 on the 17x17, 110 face pairs each; the existing imprint of the remainder on elements is what the 17x17 and BEAVRS imports already spend part of their 44 CPU s (to the refusal, `profile-lattice.md`) on. Per-pair cost **not measured** (the import cannot be taken past the refusal to time it) | an element gets its neighbour's vertices on the shared wall: the shape depends on the universes of its four neighbours. Upper bound by `neighbours.py`: BEAVRS 3 universes become 19 (4 face neighbours, the lattice wall counted), 11 (only which faces differ), 37 (with corners). Here the true count is lower, since the opposite walls' vertex sets are equal |
| (b) one shared subdivision of the walls | before the copies, split the wall edges of **every prototype** at the union of the vertex positions of all prototypes' walls (and their opposite walls); copies are then identical to each other and conform with no imprint | O(universes) edge splits, no per-adjacency kernel call (inferred; **not built**) | no change: one subdivision for every element of the lattice, shapes = universes (3 for BEAVRS; 2 for the OpenMC corpus decks, where the walls have no splits) |

Recommendation (inferred, to be tested in step 1 of section 6): (b), with (a) as the general fallback when two universes' walls differ in *geometry*, not only in subdivision. After either, `mesh.auto` sees a conformal B-rep and the class detection of section 4 runs on whatever came out.
**Consequence for the order of F6 item 1.** Imprinting changes which elements are identical only under (a) with different wall vertex sets; the design in section 4 detects identity *after* the B-rep and the plan exist, so it does not depend on BL-26. They can be built in either order or in parallel.

## 4. The instancing design

**4.1 Unit of reuse.** Not the universe, and not universe plus neighbour signature: the **planned class** = a set of volumes with equal translation-invariant shape, equal scheme and parameters on the volume and every boundary face and edge, and equal planned counts on every boundary edge
(measured sizes in section 2). It contains the neighbour signature when the plan makes it matter, and ignores it when it does not. A guard: the *vertex-level* correspondence must exist (`derive_vertex_map` with the model tolerance); a class that fails it is split.
With U1 the class is the shape (7). The detector is a pure function of the topology, the carriers and the plan: signature hash of the quantised relative geometry (quantum = model linear tolerance) in a `BTreeMap`, root = lowest id, members ascending; no `HashMap` iteration, no thread-dependent step.

**4.2 Where the copy happens.** `Plan` gets volume copy classes next to the face and curve classes it has. The existing machinery is reused as is:
1. Detection runs after the interval solve and before scheduling (`Plan::copies`, `Selection::Copy`). Adding the equalities of a class that already holds changes no count: the minimiser of the objective is unique, so a solution that already satisfies the extra rows is the solution of the constrained problem. So detection after the solve is exact, not a re-plan. (U1 is the other order: detect by *shape* first, then solve; that is the version that moves pins.)
2. **Curves and surfaces**: the member's job is `copy_patch` (exists). The classes of the faces and edges of a volume class are the images of the root's, so `refresh_copies` must add, for a volume copy, the face, edge and vertex copies it implies (the `Closure` already does this from a face to its edges).
3. **Volumes**: new `copy_patch` for `Target::Volume` (a `KeyMapper` over the vertex, edge and face correspondences; interior nodes are owned by the volume and keep their index; boundary nodes are owned by faces, edges and vertices, which are shared entities with their own patches).
4. **Sweep targets, claimed targets, groups.** A face written by its parent volume's scheme (`Selection::Claimed`, the sweep's linking faces) has no job of its own; when the parent is a member, the claimed children of the root are mapped with it. Groups (`Target::Group`) are refused as a copy source today ("groups cannot be copied"); they stay refused in step 1 (inferred hazard, not measured).
5. **Commit.** Unchanged: `Driver::commit` still adds every cell of every patch to the `MeshBuild`. This is the Amdahl limit of section 5. `sm-mesh-api` has `InstancedView` and `flatten`, but `MeshLayer::insert_view` returns `Unsupported` and `views()` is empty, so instanced storage in the store is not available and nothing downstream (validate, quality, export, `to_poly`) reads it; making them read it is a separate, large item.

**4.3 Determinism and 1 thread = N.** The copy is a pure function of the root patch (`transform.apply_point`, key maps), run as an ordinary job in the existing wave order (the root is a read dependency, as for a surface copy today) and merged in job order, so the node order of the `PatchSet` and the cell order are the same for any thread count, exactly as for the 45 surface copies now. Class detection orders by entity id. The mesh of a member is *defined* as the translated root, not as a fresh generation; the two differ at the last bits, so
lattice meshes' coordinate hashes can move at that level (unknown whether `HashQuanta` hides it; to be measured in step 3, section 6). Boundary nodes that sit on a model vertex keep the B-rep's coordinate (`NodeKey::vertex`), interior nodes are root + t: the mismatch is of order 1e-15 and inside `copy_tolerance`. A test per crate: run twice, `RAYON_NUM_THREADS=1` against default, equal hashes.

**4.4 Conformality at the element interfaces.** By construction, not by welding: a face between two elements is one model face, a member of a face class, meshed once with its own node keys; both neighbouring volume patches reference those keys. The rule that makes this valid is the closure of 4.2: for a volume copy, every boundary face of the member must be in the same face class as the matching boundary face of the root, with the node indices aligned (copy hops keep the index; an edge reversal uses `n - k`, as `KeyMapper` does).
For translations this closure always exists when the classes were detected by the plan (the face's mesh was generated from the same shape and counts), and it is what turns "periodic walls" into one class for free. Where a neighbour is another class (a guide tube next to a pin) the shared face is a member of the face class of whichever side is the root of lower id; the other side only consumes it. A detected class whose closure is inconsistent (a face with two different images) is split (inferred; the translation-only case has none).

**4.5 Contract changes** (each judged under F6 item 2: the hard problem stays solved, the contract becomes more precise, no obligation is removed; none is needed in `sm-model-api`, `sm-topo-api`, `sm-mesh-api`).
| # | crate | change | proposed signature | ground |
|---|---|---|---|---|
| C1 | `sm-scheme-api` | a copy constraint may relate two volumes | `CopyConstraint::new(Target::Volume(a), Target::Volume(b), transform, CopyReason::Instance { class: u32 })` accepted by `refresh_copies`; `copy::copy_patch(...)` accepts `Target::Volume`; new `copy::volume_maps(t: &dyn TopologyView, c: &CopyConstraint) -> Result<VolumeMaps>` with `VolumeMaps { vertices: Vec<(EntityId, EntityId)>, edges: Vec<(EntityId, EntityId, bool)>, faces: Vec<(EntityId, EntityId)> }` | today's text says the mesh of the target is the image of the mesh of the source and then refuses volumes; the sharpened text states it for volumes and adds the closure as an obligation. It adds a check, removes none |
| C2 | `sm-scheme-api` | the reason | `CopyReason::Instance { class: u32 }` (the enum is `#[non_exhaustive]`) | additive |
| C3 | `sm-scheme-api` | the switch | `DriverOptions::instances: InstanceMode { Off, Detect, ImposeByShape }` (`DriverOptions` is `#[non_exhaustive]`; default `Off` until ruled) | additive; `ImposeByShape` is U1 |
| C4 | `sm-scheme-api` | classes in the plan | none: `Plan.copies` already holds `CopyClass { root, members }`; the `Plan` gains no field (volume classes are rows of the same table) | keeps `Plan` serialisation |
Not needed: a model-level copy record (detection replaces it; recording would only help `model.copy`, and the importer would still have to call it), a change of `MeshBuild`, a change of `Driver::estimate_cells` (a class still counts its cells in the estimate, instancing is not a cell saving).

## 5. Where a run's time goes and what instancing can save

[[SECTION5]]

## 6. Build plan, pin impact, questions

[[SECTION6]]
