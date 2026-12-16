# W6-9 DESIGN-1: copies from a set of faces to a set of faces

Ruling F16 item 2: a swept volume may have caps that are partitioned differently, and it must stay
conformal with its neighbours. This note designs the copy constraint that makes this possible. The
design is not implemented here.

**Sources.** Only public decks are used: the repo fixture `crates/sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3`
(371 volumes) and the BEAVRS assembly of the corpus.

**Base.** `f258746a` (F16 fix 1 merged).

**Probe.** All measurements come from a throwaway probe test, saved as `face-sets/probe.patch`.
- Apply it on the base with `git apply`, then run:
  `cargo test -p sm-mesher --all-features --test it w69_probe -- --ignored --nocapture`.
- Optional environment: `W69_DECK=<dir>` picks another deck; `W69_FULL=1` skips the sweep cross-check and the triangle count.
- Unless a job id is given, a number is from the **local debug run on the mini fixture** (probe v5, which adds the edge spacing `h`).

**Finding that changes the premise.** The task expects the 18 "neither side finer" 2-2 volumes to need a
common refinement. Measured, they do not:
- Their two caps have the **same topology**.
- Their cuts are offset by δ = 3.40e-4 cm, which is 0.018 of the local edge spacing.
- A common refinement there would make slivers about 3,500:1.

This design therefore merges them by a **morph** (§5) and keeps the common refinement (carried cuts, §2) as a
described but deferred step. That is question 1 of the return.

## 0. What the 71 refused volumes are (measured)

The sweep refuses 71 mini volumes (`beavrs_sweep.rs:57`). For every volume the probe takes the two
horizontal cap planes and compares the cuts of each:
- A **cut** is an edge shared by two faces of the same cap. The probe counts coedges, so a bridge counts too.
- Each cap's **outer boundary** is compared on its own.
- Distances are one-sided Hausdorff distances in xy: 12 samples per edge, measured against the other cap's edges.

The 71 differing volumes are exactly the 71 the sweep refuses: the ids match one for one.

| class | volumes | what they are | example |
|---|---|---|---|
| nested, no chains | 35 (1-2: 9, 1-3: 8, 2-1: 10, 3-1: 8) | pin and guide-tube pieces whose rings start or stop at the plane: plugs, pellet stack, plenum, dashpot | Volume#1010, z 35–36.748: bottom disc r 0.45720; top = disc 0.39218 + ring 0.39218–0.40005 + ring 0.40005–0.45720 |
| nested with boundary chains | 18 (1-2: 9, 2-1: 9) | pin-cell water at a grid's lower or upper edge: the fine cap carries the grid strap's frame, and its outer edges are split at the strap corners | Volume#1033, z 35–37.1621: bottom = one face (square − disc); top = frame strip + inner face; the edge x = −1.8898 is split at y = −0.6101 on the top only |
| near-coincident, same topology | 18 (2-2) | pin-cell water between two grids of different strap thickness: both caps carry a frame, one at half-width 0.6101/1.8700, the other at 0.6105/1.8703 | Volume#1017, z 40.52–98.025; Volume#1137 |
| neither side finer, real cuts | **0** | | |

Notes on the table:
- The near-coincident volumes all have the same offset, δ = 3.40e-4 cm, in every case (18 of 18). These are the 1.220 against 1.221 boxes of `profile-beavrs.md` §3 (table at line 123).
- In every nested volume, each fine face lies inside exactly one coarse face (0 exceptions). The cuts in the nested volumes are concentric circles. Two circles nearer than 1e-3 cm: none.
- An earlier version of the probe classed 36 volumes as "neither" (`profile-beavrs.md` counts 18 2-2 volumes). That came from comparing exact edge signatures: boundary edges that neighbours split at different points, and the 3.4e-4 offsets, both looked like missing cuts. Compared geometrically, there is no volume where both sides carry real cuts the other lacks.

**Full deck.** Job `20261216-150339-w69-design-probe4` (c3d, gate profile) runs the same classification on
the BEAVRS assembly with `W69_FULL=1`. See §8 for its state.

## 1. The constraint

### 1.1 Rejected: claim plus verify

A sweep could write the coarse target itself, through a claim (as `many_to_one.rs` `m2one` does), and the
copy class would then verify it. This is rejected for three reasons:
- The partition stays hidden in the sweep's private data.
- The class root preference (`classes.rs:89`, claimed targets rank after unclaimed ones) breaks verify
  when the coarse face is also a deck or instance member.
- F16 asks for an explicit constraint that the planner and the reviewers can see.

### 1.2 The set copy

The design adds a new record next to `CopyConstraint`. `CopyConstraint` itself stays unchanged:
- It is 1-to-1 by contract (`problem.rs:300`).
- Its golden JSON is frozen (`tests/it/freeze.rs:97`).

```rust
/// The faces `targets` are each assembled from the images, under `transform`, of the source
/// faces that lie in them: a copy between two partitions of one region where the source
/// partition refines the target one. Persisted in `MeshingProblem.set_copies`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SetCopy {
    /// Source faces (the finer partition), ascending.
    pub sources: Vec<EntityId>,
    /// Target faces, ascending.
    pub targets: Vec<EntityId>,
    /// Placement (the sweep transform of the pair; may be improper).
    pub transform: Transform,
    /// `(source face, target face it lies in)`, ascending by source. Every source face once.
    pub parts: Vec<(EntityId, EntityId)>,
    /// `(source vertex, target vertex)` for the source vertices that land on a target vertex, ascending.
    pub vertex_map: Vec<(EntityId, EntityId)>,
    /// Each target edge as the chain of source edges it is made of, in order along the target edge.
    /// A 1-to-1 edge correspondence is a chain of length 1. Ascending by target edge.
    pub chains: Vec<EdgeChain>,
    /// `(source edge or vertex, target face)` for the source entities strictly inside a target face
    /// (the cuts of the finer side), ascending by source.
    pub inner: Vec<(EntityId, EntityId)>,
    /// Why.
    pub reason: CopyReason,
}

/// A target edge and its source chain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EdgeChain {
    /// The target edge.
    pub target: EntityId,
    /// `(source edge, same sense as the target edge)`, from the target edge's start to its end.
    pub sources: Vec<(EntityId, bool)>,
}
```

All of it is **explicit**: the partition (`parts`, `inner`), the transform, the vertex correspondence
(`vertex_map`) and the edge correspondence (`chains`). Nothing is derived geometrically at
generation time. The sweep computes these lists once, at discovery (§1.4), and the planner checks them
(§4.2).

**Serde.**
- `MeshingProblem` (`sm-scheme-api/src/problem.rs:470`) gets `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub set_copies: Vec<Record<SetCopy>>`.
- `Plan` carries it through `Plan.problem` (`sm-scheme-api/src/plan.rs:90`); no second field. The pattern is that of `Plan.instances` (`plan.rs:113`).
- A plan without set copies serialises to the same bytes as before. Test: the freeze golden and the 17x17 / w3b hashes do not change (§7).
- `Selection` (`problem.rs:387`, `#[non_exhaustive]`) gets a last variant, `Assembled { set: u32 }`.

**Ids.** Set copies take their `ConstraintId` from `next_id` (`problem.rs:498`), like every other record.

**Requirements.** `Requirements::copy_set(SetCopy) -> ConstraintId` (next to `copy`, `problem.rs:750`)
checks `child_ok` (`problem.rs:675`) for every target face.

**Closure.** The planner then derives three kinds of constraint from a set copy:
- **Chains of length 1.** An ordinary curve copy, with `CopyReason::Closure { parent }` and the same interval equality as today (`sm-scheme-api/src/planner.rs:334`, the closure itself at `:648`).
- **Longer chains.** One `IntervalConstraint::Linear` row, `n(target) − Σ n(source_i) = 0`.
- **1-to-1 parts.** A target face with exactly one part is emitted as a plain 1-to-1 `CopyConstraint` with reason `SweepTarget`, not as a set copy. So every assembled face has **at least two parts**.

### 1.3 Node keys of an assembled face

A target face `F` owns the nodes that its parts and its inner entities bring. Call these sources the
contributors `c_0 … c_{m−1}` of `F`. They are ordered as follows:
1. the parts, by id;
2. then the inner edges, by id;
3. then the inner vertices, by id.

A source node `(c_j, k)` becomes `(F, k·m + j)`. For vertex nodes `k = 0`, so they become `(F, j)`.
- The map is injective and deterministic, and it does not need the node counts.
- Overflow is checked with `checked_mul`. It returns a typed `SchemeError`, never a panic.

Every other source node maps as follows:
- A vertex in `vertex_map` maps to the target vertex.
- A **chain joint** is a source vertex inside a target edge, where source edges `e_i` and `e_{i+1}` meet. It maps to `(E, Σ_{l≤i} n(e_l))`, counted in the target edge's sense.
- A node of a chain edge maps to `(E, offset + i)`, or to `(E, offset + n_i − i)` when the senses are reversed.

This is `KeyMapper::map` (`copy.rs:355`), extended to a table keyed by source owner. The table is built
once per set copy.

### 1.4 What the sweep emits

`discover_sets_with` (`sm-scheme-sweep/src/discover.rs:242`) stops refusing sets of different sizes **when one side refines
the other**:
- Every face of the finer side lies in exactly one face of the coarser side. The test uses one interior point per face, mapped by the transform (the probe's test).
- Every edge of the coarser side is a chain of edges of the finer side.

The finer cap becomes the source; this direction choice is §2. Source vertices without a vertical edge
are already handled as `interior` (`discover.rs:51`, `match_bare_vertices` `:458`). There are two new
kinds:
- **Inner vertices**, whose column ends at an assembled node of a target face.
- **Chain joints**, whose column ends at a node of a target edge.

Both columns end at the key of §1.3. The emitter changes only where `tops` is computed (`sm-scheme-sweep/src/emit.rs:306`,
`NodeKey::new(*g, k.index)`). It looks the key up in the set copy's table instead.

`requirements` (`sm-scheme-sweep/src/scheme.rs:330`) emits either the 1-to-1 copies (`sm-scheme-sweep/src/scheme.rs:348`) or, for an unequal
pair, one `copy_set`.

`sm-mesher/src/prism.rs:159` accepts `src.len() != tgt.len()` when the plan holds a set copy for the volume.

## 2. Which side is meshed first

**The finer side first, always.** A coarse mesh does not contain the fine cuts, so a copy from coarse
to fine cannot conform.

The direction is chosen per volume. A stack may then sweep in both directions. `prism.rs:163` already
allows this ("sweeps that run in opposite directions through one stack"). Measured on the pin column:
- Volume#1010 (35–36.748), Volume#1034 (36.748–402.508) and Volume#1035 (402.508–417.164) are top-finer, top-finer and bottom-finer.
- So the pellet stack's top cap at 402.508 is the source of both Volume#1034 (downwards) and Volume#1035 (upwards).

**Assembly is a DAG.** An assembled face has at least two parts (§1.2), and each part has a strictly
smaller area. So a face can never be assembled, directly or through others, from itself. The
schedule (`schedule.rs`) orders a set copy after the classes of all its parts, and the classes of
its targets after the set copy.
- A morph edge (§5) changes areas by up to `max_shift · perimeter` (0.0981 against 0.0964 on Volume#1017). So the plan does not rely on the area argument alone:
  - the schedule orders the set copies with a topological sort (Kahn) over the DAG `set copy → classes of its parts`;
  - a cycle is refused with `CopyConflict` "set copies form a cycle", naming the first set copy on it.
- Measured: 0 cycles; assembly depth 1 for 37 classes, depth 2 for 16 (local).
- Example of depth 2: Volume#1010's target is assembled from Volume#1034's assembled target and two rings.

**When neither side is finer.** There are 0 such volumes on the mini fixture (§0), and none of the 71 needs this. The
design below is complete, but it is step 6 of §7, gated on the full-deck count.
- **Carried cuts.** Each cut of the target cap that lies inside a source face `S` is carried into
  `S` as a chain of new interior nodes.
  - **Owner:** `S` owns them, in a reserved index range `CARRIED_BASE = 1 << 31`, so they never meet trimesh's own numbering.
  - **Positions:** the inverse transform of the nodes of the real target edge. Its patch already exists: it is meshed first, as a dependency of the face job.
  - **Counts:** the carried chain has exactly the real edge's interval count. It is the same nodes seen from the other side, so no new interval row is needed.
  - **Meshing:** trimesh already conforms to embedded chains (`sm-scheme-tri/src/scheme.rs:239`, `SegmentKind::Embedded`). A new `GenCtx::carried(face) -> Vec<Vec<(NodeKey, Point3)>>` (next to `embedded`, `sm-scheme-api/src/scheme.rs:508`) supplies the chains as new PSLG points.
  - **Assembly:** a carried key maps to `(e, j)` of the real edge. A source face split by carried chains sends each connected component of its elements to the target face that contains it.
- **Rejected:** imprinting the other cap's cuts into the model, using the decomposition overlay or
  virtual embedded edges. That is a model edit: classification would move from the CAD faces to
  partition entities, and every neighbour would see new topology.

## 3. Effect on neighbours, and how far imprints travel

**The neighbour that shares the coarse face.** Usually this is the next volume of the stack, whose
caps are equal. Its cap is in the assembled face's 1-to-1 copy class, so it receives the same mesh.
- If that volume is swept, its other cap is a further member of the class. The fine content therefore travels through every equal-partition volume until the class ends.
- A class ends at:
  - the model boundary (z = 0, 460);
  - a cap whose own volume is nested and finer, where the class meets a source;
  - a face meshed by its own scheme (`classes.rs:196` then refuses: see §4).

**Measured travel (local, mini).** The fine content of the 53 assembled faces reaches:
- 126 faces in 53 classes;
- 73 pulled equal volumes.

| planes reached per class | 1 | 2 | 3 | 4 |
|---|---|---|---|---|
| classes | 16 | 7 | 24 | 6 |

- Largest z span: 40.296 cm.
- Receiving planes:
  - bottom nozzle and end plug: z = 0, 20, 35, 36.748;
  - top plug and nozzle: z = 417.164, 419.704, 423.049, 431.876, 460.
- **No face between z = 37.16 and 415.16 receives content.** Travel ends because every class reaches the model boundary or a finer cap within at most 4 planes.

**Triangle counts (local, mini).** Each of the 488 cap faces was meshed alone by trimesh with the W6 profile
size field (`thickness k 0.25, tol 0.00035, h_max 0.65`). The faces were run in edge-connected groups, with 0 failures.

| | triangles |
|---|---|
| all cap faces, each meshed alone | 184,526 |
| the 126 receiving faces, alone | 50,774 |
| the 126 receiving faces, assembled (sum of their sources' content) | 109,452 |
| change | +58,678 (+31.8 % of all cap triangles) |

The largest growth is the guide-tube positions in the nozzles: a disc of r 0.60198 meshed with 264 triangles
receives the dashpot's three rings, giving 1,102. Some faces shrink: 543 becomes 519 where the source rings are meshed coarser
than the coarse face alone.

A wedge estimate (arithmetic, not a mesh) takes each volume's bottom cap times ⌈dz/10⌉ layers: 722,539 becomes
874,741 (+21 %). The real layer counts come from the interval solve.

## 4. Classes

### 4.1 Joining the equivalence classes

The 1-to-1 classes stay as they are (`classes.rs:54`, union-find over `CopyConstraint`). A set copy is
not an edge of that relation: it is a directed producer.
- **Roots.** `ClassInput` (`classes.rs:17`) gets `assembled: &BTreeSet<Target>`. An assembled face is treated like `resolved` (it has its own generator) and ranks first in `root_key` (`classes.rs:89`), so it is always the root of its class.
- **Conflicts.**
  - Two assembled faces in one class give `CopyConflict` with the reason "two set copies write one class".
  - An assembled face and a resolved face in one class take the existing path (`classes.rs:196`).
  - Measured: 53 classes with an assembled face, 0 with two producers (local).
- **Redundancy.** A set copy is checked like a redundant constraint (`classes.rs:146`). If a target face is also reached by a 1-to-1 path from another member, the composed transform must agree within `tol`, and so must the vertex map restricted to the target's vertices.

### 4.2 Plan-time checks

At plan time each set copy is checked once:
- The parts cover the targets: the area of the parts equals the target area within `tol · perimeter`.
- Every source edge is in exactly one chain or in `inner`.
- Every chain is connected and runs from the target edge's start vertex to its end vertex.

A failure is `SchemeError::CopyMismatch` naming the set copy and the first offending entity.

### 4.3 Volume instancing

`volume_maps_for` (`copy.rs:215`) requires equal face counts (`copy.rs:231`). A volume touching a set copy
(as source, target or a member of a receiving class) is **excluded** from `InstanceMode::Detect`. It is
counted under a new `InstanceStats` reason, "face-set copy".
- **Rejected:** instancing with assembled faces. The class root would then have to be an assembled face, which needs its own generator, and the instance map would have to carry the parts.
- Cost of the exclusion on the mini fixture: the 71 differing volumes and the 73 pulled ones. Instancing of the full deck is the planner's stall (`profile-beavrs.md` §7), so this does not make it worse. This is question 2 of the return.

### 4.4 Deck (periodic) pairs

Deck copies stay ordinary 1-to-1 edges of the classes.
- On BEAVRS, the caps are not deck faces: the deck boundaries are the reflective x and y planes of the mini fixture.
- A deck face that receives assembled content is fine: its deck partner is in the same class and is copied from the assembled root.
- A deck pair between two **different** partitions is refused at discovery. Deck partners are congruent faces by construction.

### 4.5 Schemes on the source side

An assembled face takes the elements of its sources unchanged, with their keys mapped. So the scheme of a source can be anything
that produces a patch: trimesh, map or pave. The hex route works with no further change.
- Only the **carried cuts** (§2, step 6) need a source scheme that accepts new interior points with embedded segments. That means trimesh, or pave once it accepts embedded chains.
- Any other source scheme is refused at plan time: "face F needs carried cuts; scheme S cannot take them".

**The coarse (target) face never gets a scheme of its own: no map, pave or trimesh.**
- A hard intent on it is a `CopyConflict`, as today (`classes.rs:196`).
- A soft or auto choice yields to `Selection::Assembled`, as a copy member's does today.

**Impositions on the target.** Example: a neighbouring hex sweep requires `Caps::QUAD | Caps::BLOCK_STRUCTURED`
on a face that is assembled.
- The assembled face's caps are the intersection of the caps its parts actually produce, minus `STRUCTURED` and `BLOCK_STRUCTURED`. A node grid (`Patch.grid`) cannot survive assembly: two grids side by side are not one grid.
- An imposition outside those caps is refused at plan time, with the message "face F is assembled from parts P…; it cannot be block-structured".
- `QUAD` alone is accepted when every part's scheme gives quads (map or pave parts).
- On BEAVRS no cap carries such an imposition. Linking faces carry it (`sm-scheme-sweep/src/scheme.rs:345`), and linking faces are never assembled.

## 5. Geometry tolerances: near-coincident cuts and slivers

Let `δ` be the one-sided Hausdorff distance from a cut on one cap to the nearest edge of the other cap.
Let `h` be the smallest planned spacing (length / intervals, after the interval solve) of the cuts of the two
caps.

**Order of the tests.** The exact nesting test of §1.4 comes **first**. A thin ring that the finer side really has
is never treated as "near": for example the 0.0079 cm fuel-clad gap, with δ/h = 0.498. The rule below applies only
to caps that do not nest. It has three cases:

1. **Same cut:** `δ ≤ tol_linear` (1e-6 here). A copy, as today.
2. **Near:** `tol_linear < δ ≤ κ·h` with `κ = 0.1`. The two cuts are **merged by morphing**:
   - Condition: the two caps' partitions must match one to one under the nearest-edge matching.
   - Then the copy is an ordinary 1-to-1 `CopyConstraint` with a new field `fit: CopyFit`, where `CopyFit` is `Exact` (the default) or `Morph { max_shift }`. The field has `#[serde(default, skip_serializing_if = "CopyFit::is_exact")]`, so the golden is unchanged.
   - Morph rule for edge nodes: they keep their normalised arc-length parameter on their own curve.
   - Morph rule for face nodes: they get the transform plus a displacement. The displacement is the boundary displacement, extended by 20 Jacobi sweeps of the graph Laplacian over the source patch: linear in the patch size, fixed order, deterministic.
   - After the morph, every element must keep its orientation and at least half of its minimum angle; otherwise the copy is refused with a message.
   - `verify_copy` (`copy.rs:584`) compares positions under the same rule.
   - The redundancy check compares vertex maps only, with `max_shift` as the positional tolerance.
   - If the partitions do not match: refuse, naming both edges and `δ/h`.
3. **Real:** `δ > κ·h`. A set copy if one side is finer. Otherwise carried cuts (step 6), and only if no carried cut comes within `κ·h` of a real edge of the receiving face. If one does, refuse with "carried cut of edge A runs δ = … (δ/h = …) from edge B of face F: a sliver".

**No snapping.** The carried or copied nodes are never moved onto the other curve: that would take nodes off their own CAD
curves and change the volumes.

**Measured (local, mini).** `h` was taken from trimesh meshes of every cap face with the profile size field:
- **The 18 near volumes:** δ = 3.40e-4 cm, h on their cuts from 0.0188 to 0.0788, so **δ/h = 0.018** in all 18. Their partitions match one to one (2-2, same topology).
- **The 53 nested volumes:** the smallest distance from a fine cut to the nearest coarse edge is 0.00787 cm (the fuel-clad gap ring), with h = 0.0158 there, so **δ/h = 0.498**.
  - Grid-edge water with chains: 0.0181 / 0.0192 = 0.95.
  - Largest: 49.

So `κ = 0.1` sits 5.5× above the near cases and 5× below the smallest real cut, even though the nesting test
already keeps the real cuts out of this rule. Question 3 asks the user to confirm κ.

**Rejected:** a common refinement of the near caps. It would make slivers 3.4e-4 wide and 1.2 long (aspect about 3,500).

**Morph inside the copy classes.** A `Morph` constraint is an edge of the 1-to-1 relation like any other.
- **Members.** A class that contains one or more morph edges generates **every** member as follows:
  1. the root patch under the composed rigid `from_root` (as today);
  2. plus a correction. Each boundary node goes to the node of the same key on the member's **own** edges, which are meshed first in their own classes. The interior gets the harmonic extension of these boundary residuals.
- A member whose boundary residuals are all exactly zero (every member reached only through `Exact` edges) skips the correction. Its bytes are those of today's copy.
- **Example.** A pin-cell water column holds two near volumes: Volume#1017 (40.52–98.025) and Volume#1031 (364.725–411.806). Its class can therefore hold two morph edges. Every member past the first is morphed against its own boundary, never through a composed morph. (The undirected probe class of that column, root TopoFace#223, spans 22 planes.)
- **Checks.**
  - `verify_copy` (`copy.rs:584`) applies the same rule, with tolerance `tol + Σ max_shift` along the member's path.
  - The redundancy check (`classes.rs:146`) uses the same tolerance.

## 6. Cost on 12,043 volumes

Every step is linear in the size of the model, with small factors bounded by one cap's face count:
- **Discovery** per differing volume:
  - one interior point per fine face, tested against the coarse faces: O(f_fine · f_coarse), with f at most 4 on the mini fixture;
  - chain walking: O(edges).
- **Near detection:** O(c_b · c_t) sample-to-edge distances per volume. The largest cap (Volume#1017's 14 cuts) gives 196 pairs. If a cap ever has more than 64 cuts, sort by bounding box first.
- **Classes:** union-find as today. The assembled faces add one topological sort over the set-copy DAG: O(sets + parts).
- **Generation:**
  - assembly is O(nodes + elements) of the sources;
  - the morph is O(20 · patch);
  - carried cuts add the real edge's nodes once.
- **Not added:** no all-pairs search over faces or volumes, and no per-element heap allocation. The key table is one `Vec` per set copy, sorted by owner and searched by binary search.

Measured: the whole classification probe took under 1 s on the mini fixture (local debug). The full-deck time is in job
`20261216-150339-w69-design-probe4` if it finished (§8).

## 7. Order of implementation

Each step ends in a named test. Together, steps 1–5 do all 71 volumes. Step 6 is not needed for them.

| step | what | crates | end (test) | volumes won (REFUSED, `beavrs_sweep.rs:57`) |
|---|---|---|---|---|
| 1 | `SetCopy`, `EdgeChain`, `MeshingProblem.set_copies`, `Plan.set_copies`, `Selection::Assembled`, `Requirements::copy_set`, plan-time checks (§4.2) | sm-scheme-api (F16 item 4) | serde round trip; a plan without set copies keeps its bytes (freeze golden, 17x17 hashes `5f5845765a12fe83 c756d7e30cfdff37`, w3b hashes unchanged); check errors on synthetic bad sets | 71 → 71 |
| 2 | Key table (§1.3); assembled generation in the driver; schedule after parts; `assembled` in `ClassInput`; conflicts; instancing exclusion | sm-scheme-api | analytic: a unit disc split into disc + ring meshed by trimesh, assembled onto the whole disc. the assembled patch has exactly the elements of both parts, with keys mapped; area = π within the polygon deficit; `check_patch` clean; bit-identical with 1 and N threads | 71 → 71 |
| 3 | Sweep: discovery of nested sets with no chains; columns for inner vertices; `tops` from the key table; `prism.rs:159` accepts unequal sets | sm-scheme-sweep, sm-mesher | `beavrs_sweep`: REFUSED 71 → 36; `nonconformal_faces` empty; wedges only | **+35** (pin and guide-tube pieces) |
| 4 | Chains: chain joints, `Linear` rows, joint columns across the linking face | sm-scheme-api, sm-scheme-sweep | REFUSED 36 → 18; a synthetic box whose top edge is split on one cap only. These volumes nest, so the §5 rule never sees them (δ/h 0.95). | **+18** (grid-edge water) |
| 5 | `CopyFit::Morph` and the near rule of §5 (discovery matches near-coincident cut vertices by nearest edge, with κ = 0.1; δ/h printed) | sm-scheme-api, sm-scheme-sweep | REFUSED 18 → 0; all 371 volumes wedges; `nonconformal_faces` empty; CAD volume check of `beavrs_sweep` as today | **+18** (between-grid water) |
| 6 | Carried cuts (§2), only if the full deck has "different" volumes | sm-scheme-api, sm-scheme-tri | synthetic: a box with a diagonal cut on the top cap and a perpendicular cut on the bottom | 0 on the mini fixture |

- **Ordering.** Steps 1–4 are the smallest addition that does the 53 different-count volumes. Step 5 is smaller in code but solves a different problem (no face-set copy), so it can run in parallel with steps 3–4 if a second worker is free.
- **Bigger meshes.** After step 5, `the_sweepable_mini_beavrs_volumes_mesh_valid_with_their_cad_volumes` covers all 371 volumes. Its cell counts will rise by roughly the §3 figures.

## 8. Open items

- **Full deck.** The full-deck classification is job `20261216-150339-w69-design-probe4`. It was still queued
  (Compute Engine full) when this note was committed. Its `full.txt` gives the REL histogram and the NEARD offsets
  for all differing volumes. If it shows "different" volumes, step 6 is needed and is sized by that count.
