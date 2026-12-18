# W6-9 DESIGN-1/2: copies from a set of faces to one face

Ruling F16 item 2: a swept volume may have caps that are partitioned differently, and it must stay
conformal with its neighbours. This note designs the copy constraint that makes this possible. The
design is not implemented here.

**Sources.** Only public decks are used: the repo fixture `crates/sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3`
(371 volumes) and the BEAVRS assembly of the corpus (12,043 volumes).

**Base.** `f258746a` (F16 fix 1 merged).

**Probe.** All measurements come from a throwaway probe test, saved as `face-sets/probe.patch`;
`face-sets/probe-bignear.patch` (apply after it) prints the full-deck near volumes and their spacing.
- Apply on the base with `git apply`, then run:
  `cargo test -p sm-mesher --all-features --test it w69_probe -- --ignored --nocapture`.
- Optional environment: `W69_DECK=<dir>` picks another deck; `W69_FULL=1` skips the sweep cross-check and the triangle count.
- A number without a job id is from the **local debug run on the mini fixture** (probe v5).
- Full-deck numbers come from job `20261216-150339-w69-design-probe4` (c3d-standard-8, `W69_FULL=1`)
  and job `20261216-163248-w69-critic-bignear` (c3-standard-4, the 48 volumes of §5.2).

**Revision 2 (critic).** The critic's review changed six things; §9 lists every attack and its outcome.
1. A set copy has **one target face** (every one of the 2,311 differing volumes is N-to-1), so `parts` is gone.
2. A coarse edge that is a chain of fine edges is an **assembled curve**: an interval row alone left its node positions to its own curve scheme.
3. Identical chains from two volumes onto one edge (Volume#1033 and #674 share one) are **one producer**, not a conflict.
4. The near rule is **geometric**: h after the interval solve is not known when the sweep plans.
5. The full deck has **48 near volumes whose slits sit at different corners** (§5.2). They need carried slits, step 6, which is no longer optional.
6. A refusal of a set copy must drop **one volume** in `prism`; today any error other than `NoApplicableScheme` aborts the whole strategy.

**Finding that changes the premise.** The task expects the 18 "neither side finer" 2-2 volumes of the mini fixture to need a
common refinement. Measured, they do not:
- Their two caps have the **same topology**.
- Their cuts are offset by δ = 3.40e-4 cm, which is 0.018 of the local edge spacing.
- A common refinement there would make slivers about 3,500:1.

They are merged by a **morph** (§5). On the full deck 48 more 2-2 volumes have the same offset plus one slit each
that the other cap lacks; they need the morph plus carried slits (§5.2, step 6).

## 0. What the refused volumes are (measured)

The sweep refuses 71 mini volumes (`beavrs_sweep.rs:57`). For every volume the probe takes the two
horizontal cap planes and compares the cuts of each:
- A **cut** is an edge with two coedges in one cap: an edge between two faces, or a slit (bridge) walked both ways in one face.
- Each cap's **outer boundary** is compared on its own.
- Distances are one-sided Hausdorff distances in xy: 12 samples per edge, measured against the other cap's edges.

The 71 differing volumes are exactly the 71 the sweep refuses: the ids match one for one.

| class | mini | full deck | what they are | example (mini) |
|---|---|---|---|---|
| nested, no chains | 35 (1-2: 9, 1-3: 8, 2-1: 10, 3-1: 8) | 1,155 (1-2: 289, 1-3: 288, 2-1: 290, 3-1: 288) | pin and guide-tube pieces whose rings start or stop at the plane: plugs, pellet stack, plenum, dashpot | Volume#1010, z 35–36.748: bottom disc r 0.45720; top = disc 0.39218 + ring 0.39218–0.40005 + ring 0.40005–0.45720 |
| nested with boundary chains | 18 (1-2: 9, 2-1: 9) | 578 (289 + 289) | pin-cell water at a grid's lower or upper edge: the fine cap carries the grid strap's frame, and its outer edges are split at the strap corners | Volume#1033, z 35–37.1621: bottom = one face (square − disc); top = frame strip + inner face; the edge x = −0.6299 is split at y = −0.6101 on the top only |
| near-coincident, same topology | 18 (2-2) | 530 | pin-cell water between two grids of different strap thickness: frame at half-width 0.6101/1.8700 on one cap, 0.6105/1.8703 on the other | Volume#1017, z 40.52–98.025; Volume#1137 |
| near-coincident, slits at different corners | 0 | **48** (24 guide-tube cells × 2 grids) | as the row above, but the frame's slit is at another corner on each cap (§5.2) | full deck: Volume#397, z 40.52–98.025 |
| neither side finer, real cuts | 0 | 0 | | |
| total differing | **71** | **2,311** (1,733 with different face counts) | | |

Notes on the table:
- Every nested volume, mini and full, is **N-to-1**: the coarse cap is one face. No REL line has two faces on the coarse side.
- In every nested volume each fine face lies inside the one coarse face (0 exceptions, mini and full). The cuts in the nested volumes are concentric circles. Two circles nearer than 1e-3 cm: none.
- The near offsets: δ = 3.40e-4 cm in 18 of 18 (mini) and in 530 of 578 (full). These are the 1.220 against 1.221 boxes of `profile-beavrs.md` §3. The other 48 have the same 3.40e-4 offset on every matched edge; their Hausdorff distance of 9.7e-3 cm is the slit (§5.2).
- An earlier version of the probe classed 36 volumes as "neither". That came from comparing exact edge signatures: boundary edges that neighbours split at different points, and the 3.4e-4 offsets, both looked like missing cuts. Compared geometrically, there is no volume where both sides carry real region boundaries the other lacks.

## 1. The constraint

### 1.1 Rejected: claim plus verify

A sweep could write the coarse target itself, through a claim (as `many_to_one.rs` `m2one` does), and the
copy class would then verify it. This is rejected for three reasons:
- The partition stays hidden in the sweep's private data.
- A claimed target ranks **before** unclaimed ones in `root_key` (`classes.rs:89`, the key is `!claimed` under `min_by_key`). The claimed coarse face would then be the root of its class, and every 1-to-1 member (the pulled faces of §3) would be a copy of a face the planner cannot see the inside of.
- F16 asks for an explicit constraint that the planner and the reviewers can see.

### 1.2 The set copy

The design adds a new record next to `CopyConstraint`. `CopyConstraint` keeps its fields and its frozen
golden JSON (`tests/it/freeze.rs:97`); it is 1-to-1 by contract (`problem.rs:300`). The only change to
it is the `fit` field of §5, which skips serialisation when exact.

```rust
/// The face `target` is assembled from the images, under `transform`, of the faces `sources`,
/// which partition it: a copy from a finer partition of one region onto the coarser one.
/// A coarse cap of several faces is one `SetCopy` per coarse face. Persisted in
/// `MeshingProblem.set_copies`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SetCopy {
    /// Source faces (the finer partition of `target`), ascending, at least two.
    pub sources: Vec<EntityId>,
    /// The target face.
    pub target: EntityId,
    /// Placement (the sweep transform of the pair; may be improper).
    pub transform: Transform,
    /// `(source vertex, target vertex)` for the source vertices that land on a target vertex, ascending.
    pub vertex_map: Vec<(EntityId, EntityId)>,
    /// Each edge of `target` as the chain of source edges it is made of. Ascending by target edge;
    /// every target edge once (a 1-to-1 edge is a chain of length 1).
    pub chains: Vec<EdgeChain>,
    /// Source edges and vertices strictly inside `target` (the cuts of the finer side, including
    /// every edge between two sources, and the vertices that no target vertex matches), ascending.
    /// Every source edge is in a chain or here, every source vertex is in `vertex_map`, here, or a
    /// chain joint: the key table of §1.3 keys nothing else.
    pub inner: Vec<EntityId>,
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

All of it is **explicit**: the partition (`sources`, `inner`), the transform, the vertex correspondence
(`vertex_map`) and the edge correspondence (`chains`). Nothing is derived geometrically at
generation time. The sweep computes these lists once, at discovery (§1.4), and the planner checks them
(§4.2).

**Why one target.** The first draft had `targets: Vec` and `parts: Vec<(source, target)>`. No volume of
either deck has more than one face on the coarse side, and a coarse cap of several faces is several
records, one per coarse face, each with the fine faces inside it. One target per record needs no
point-in-face test to assign parts. It is the smaller contract and says the same.

**Serde.**
- `MeshingProblem` (`sm-scheme-api/src/problem.rs:470`) gets `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub set_copies: Vec<Record<SetCopy>>`. `MeshingProblem` has a private field (`next`), so no crate builds it by literal and the field is not breaking.
- `Plan` carries it through `Plan.problem` (`sm-scheme-api/src/plan.rs:90`); **no second field** on `Plan`. The pattern is that of `Plan.instances` (`plan.rs:113`).
- The sweep's scheme data `Columns` (`sm-scheme-sweep/src/discover.rs:29`, persisted in `TargetPlan.data`) gets `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub sets: Vec<ConstraintId>` and `pub inner: Vec<[EntityId; 2]>` (inner source vertex, target face), as `more` and `interior` already do.
- A plan without set copies serialises to the same bytes as before. Test: the freeze golden and the 17x17 / w3b hashes do not change (§7).
- `Selection` (`problem.rs:387`, `#[non_exhaustive]`) gets a last variant, `Assembled { set: ConstraintId }`. It is used for assembled faces and for assembled curves (§1.3).

**Ids.** Set copies take their `ConstraintId` from `next_id` (`problem.rs:498`), like every other record.

**Requirements.** `Requirements::copy_set(SetCopy) -> ConstraintId` (next to `copy`, `problem.rs:750`)
checks `child_ok(source, false)` for every source and `child_ok(target, true)` for the target (`problem.rs:675`), as `copy` does.

**Closure.** The planner derives from a set copy:
- **Chains of length 1.** An ordinary curve copy, with `CopyReason::Closure { parent }` and the same interval equality as today (`planner.rs:336-345`; the closure itself is in `refresh_copies`, `planner.rs:623-651`).
- **Longer chains.** One `IntervalConstraint::Linear` row, `n(target) − Σ n(source_i) = 0`, **and** an assembled curve (§1.3): the target edge's nodes are the images of the chain's nodes. A count row alone is not enough: the target edge would be meshed by its own curve scheme, so its node `n(e_1)` would not sit at the image of the joint. The fine-side triangles that the assembled face keeps would then be stretched across the 0.0198 cm strap strip of Volume#1033 (§9, attack 4).
- **One source.** A target face with exactly one source, chains of length 1 only and no inner entity is emitted as a plain 1-to-1 `CopyConstraint` with reason `SweepTarget`, not as a set copy. So every set copy has at least two sources.

### 1.3 Node keys of an assembled face and of an assembled curve

**Face.** A target face `F` owns the nodes that its sources and its inner entities bring. Call these
the contributors `c_0 … c_{m−1}` of `F`, ordered:
1. the sources, by id;
2. then the inner edges, by id;
3. then the inner vertices, by id.

A node `(c_j, k)` becomes `(F, base_j + k)`, where `base_0 = 0` and `base_{j+1} = base_j + 1 + max k of c_j`
(for an edge, `n(c_j) − 1`; for a vertex, 0). The bases are read from the patches at generation time.
- The map is injective and deterministic: the counts it reads are those of the plan and of the source patches, which are bit-identical for 1 and N threads.
- Sums use `checked_add`; an overflow is a typed `SchemeError`, never a panic.
- **Rejected:** `(F, k·m + j)` (the first draft). It overflows `u32` as soon as a contributor has a large index, for example the carried nodes of §2 on a face that is itself a source of another set copy.

Every other source node maps as follows:
- A vertex in `vertex_map` maps to the target vertex.
- A **chain joint** is a source vertex inside a target edge `E`, where source edges `e_i` and `e_{i+1}` meet. It maps to `(E, Σ_{l≤i} n(e_l))`, counted in `E`'s sense.
- A node of a chain edge maps to `(E, offset + i)`, or to `(E, offset + n_i − i)` when the senses are reversed.

This is `KeyMapper::map` (`copy.rs:355`), extended to a table keyed by source owner. The table is built
once per set copy, one `Vec` sorted by owner.

**Curve.** The target edge `E` of a chain of length two or more is generated by the driver, not by a curve
scheme (`Selection::Assembled`): its nodes `(E, 1..n(E)−1)` are the images, under the set copy's
transform, of the chain's nodes and joints, keyed as above. This satisfies the curve rule of
`check_patch` (`driver.rs:1264-1269`: nodes `1..=n−1` in the edge's own direction). `E` is the root of
its curve copy class (§4.1).

### 1.4 What the sweep emits

Today's refusal sites, each of which the nested and chained volumes hit (traced on Volume#1010, #1034,
#1011, #1146, #1033, #1032; §9 table):

| site | today | change |
|---|---|---|
| `find_columns` (`scheme.rs:100`) | strict pairs, relaxed pairs, then `cap_set_columns` | a fourth pass, **after** the three: unequal cap sets. Existing choices do not move, so no hash moves. |
| `cap_set_columns` (`scheme.rs:73`) | needs two opposite planar groups of the **same size, at least two**; source = the cap facing down | the fourth pass takes groups of different sizes (one may have one face); source = the finer group |
| `discover_sets_with` (`discover.rs:242`) | "the sets differ in size" | allowed in the fourth pass when the finer side refines the coarser |
| `prefilter` (`discover.rs:135`) | refuses different vertex counts | skipped in the fourth pass |
| `match_bare_vertices` (`discover.rs:458`) | a bare vertex needs a target vertex one translation away, within `tol.linear` | a bare vertex whose image lies strictly inside the target face is an **inner** vertex; one whose image lies inside a target edge is a **chain joint** |
| face pairing (`discover.rs:393-424`) | "not the vertices of exactly one unused face" | replaced by the set copy |
| `pair_transform` (`scheme.rs:171`) | fits from `face_vertex_map`, which includes bare pairs | fits from the columns only (vertices with a vertical edge); inner vertices and joints have no image vertex |

**Refinement test.** The finer cap refines the coarser one when:
- every edge of the coarser side is a chain of edges of the finer side: the chain's ends are mapped vertices, and every chain edge's samples lie on the coarse edge within `tol.linear`;
- every other fine edge and every fine vertex not on a chain lies strictly inside the coarse face (one sample point per edge, mapped by the transform).

`requirements` (`scheme.rs:330`) emits either the 1-to-1 copies (`scheme.rs:348`) or one `copy_set` per
coarse face. Roles: `SweepSource` on every fine face, `SweepTarget` on the coarse face.

**Generation.** The emitter looks up every column end in the key table instead of computing it. That
covers all three branches of `tops` in `emit.rs:303-321`: a source-face node (today `NodeKey::new(*g, k.index)`
at `:306`), an inner vertex (today `interior`, `:307-313`) and a node of an edge shared by two source
faces (today `shared_edge_top`, `:313-318`, and `closed_edge_top` for circles).

`sm-mesher/src/prism.rs:159` accepts `src.len() != tgt.len()` when the plan holds a set copy for the volume.

## 2. Which side is meshed first

**The finer side first, always.** A coarse mesh does not contain the fine cuts, so a copy from coarse
to fine cannot conform.

The direction is chosen per volume. A stack may then sweep in both directions. `prism.rs:163` already
allows this ("sweeps that run in opposite directions through one stack"). Measured on the pin column:
- Volume#1010 (35–36.748), Volume#1034 (36.748–402.508) and Volume#1035 (402.508–417.164) are top-finer, top-finer and bottom-finer.
- So the pellet stack's top cap at 402.508 (Face#2581) is a source of both Volume#1034 (downwards) and Volume#1035 (upwards). It is meshed once.

**Assembly is a DAG.** A set copy has at least two sources, each of strictly smaller area than the target,
and 1-to-1 members are congruent. So a face can never be assembled, directly or through others, from itself.
- The schedule already levels jobs by Kahn and refuses a cycle with "dependency cycle" (`schedule.rs:191-204`; a cycle through a scheme read is blamed at `planner.rs:416-450`). The assembled job's reads (`schedule.rs:106-118`) get its sources, its inner edges and vertices and its chain edges; the assembled curve's reads get its chain edges. A cycle is then the existing `SchemeError::Schedule`, with the set copy's id added to the listed constraints. **Rejected:** a second topological sort in the class builder (first draft): the schedule's is enough.
- A morph (§5) changes areas by up to `max_shift · perimeter` (0.0981 against 0.0964 on Volume#1017), so the area argument alone is not the proof; the schedule check is.
- Measured: 0 cycles; assembly depth 1 for 37 classes and 2 for 16 (mini), 1 for 1,157 and 2 for 576 (full, job probe4).
- Example of depth 2: Volume#1010's target is assembled from Volume#1034's assembled target and two rings.

**When neither side is finer.** No volume of either deck has two real region boundaries that the other cap lacks.
The 48 full-deck volumes of §5.2 have one **slit** each that the other cap lacks; a slit is not a region boundary
(both its sides are one face). The carried cuts below are therefore needed for slits only (step 6).
- **Carried cuts.** Each cut of the other cap that lies inside a source face `S` is carried into `S` as a chain.
  - **Ends:** a carried cut must end at vertices of `S` (directly, or through the morph's vertex match of §5). A carried cut that needs a new vertex inside `S` or crosses a real edge is refused: "face S: the cut A of the other cap would need a new vertex; not supported". All 48 slits end at matched vertices (§5.2).
  - **Owner and keys:** the interior nodes of a carried chain are owned by `S`. `GenCtx::carried(face) -> Vec<Vec<(NodeKey, Point3)>>` (new, next to `embedded`, `sm-scheme-api/src/scheme.rs:508`) gives them the keys `(S, 0..c−1)`, and the face scheme numbers its own nodes from `c` on. A face without carried cuts has `c = 0` and keeps its bytes. The `1 << 31` reserved range of the first draft is withdrawn (it overflowed in §1.3).
  - **Positions:** the inverse transform of the nodes of the real edge on the other cap, which is meshed first (a dependency of the face job).
  - **Counts:** the carried chain has exactly the real edge's interval count. In a copy class, every slit at one position (the same corner, up to the transforms and the morph) is one chain of the root, so the planner adds `sum_equal` rows between the slits of one position. Closure does not tie them: on the guide-tube column of Volume#397 the right-corner slits below 40.52 and above 411.806 are joined only through members whose slit is at the left corner.
  - **Contract:** which edges are carried is explicit: `CopyFit::Morph` gets `carried: Vec<(EntityId, EntityId)>`, `(slit edge, face it is carried into)`, both directions, ascending; empty for the 530 + 18 plain near volumes.
  - **Meshing:** trimesh already conforms to embedded chains (`sm-scheme-tri/src/scheme.rs:239`). Map and pave do not; a carried cut on a face they mesh is refused at plan time: "face F needs carried cuts; scheme S cannot take them".
  - **Copying, both ways:** a carried key maps to the key of the real slit's node on the other side, and a real slit's node maps to the carried key of the other face. Today `edge_map_for` refuses a source edge with no image edge ("edge e has no image", `copy.rs:133`), and `KeyMapper` and the closure in `refresh_copies` go through it; both skip the edges listed in `carried` and use the carried table instead.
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
  - a face meshed by its own scheme (`classes.rs:190-196` then refuses: see §4).

**Lateral neighbours.** A cut inside a cap never reaches a vertical face, so nested content does not travel
sideways. A chain does: the chained coarse edge is shared by the lateral neighbour's cap and by two
vertical faces, which all see the joint node. On BEAVRS the lateral neighbour is itself a chained volume
with the same chain (Volume#1033 and #674 share the edge x = −0.6299 at z = 35, both split at y = −0.6101 at
z = 37.1621), so nothing new reaches it (§4.1).

**Measured travel through faces.**

| | mini (local) | full deck (job probe4) |
|---|---|---|
| assembled faces | 53 | 1,733 |
| receiving faces (assembled ones included) | 126 | 4,260 |
| equal volumes whose caps receive content | 73 | 2,527 |
| planes reached per class: 1 / 2 / 3 / 4 | 16 / 7 / 24 / 6 | 576 / 51 / 842 / 264 |
| largest z span | 40.296 cm | 40.296 cm |
| classes with two producers | 0 | 0 |

- Receiving planes, both decks: bottom nozzle and end plug z = 0, 20, 35, 36.748; top plug and nozzle z = 417.164, 419.704, 423.049, 431.876, 460.
- **No face between z = 37.16 and 415.16 receives content.** Travel ends because every class reaches the model boundary or a finer cap within at most 4 planes.

**Travel through volume interiors.** A swept volume carries its fine cap's content over its whole height.
Three are long: the pellet stack (Volume#1034, 365.76 cm, the r 0.06459 circle), the guide-tube water
(Volume#1158, 39.958–423.049, 383.09 cm, the dashpot rings r 0.50419 and 0.54610) and the plenum (14.66 cm). This is
where most of the wedge growth below comes from.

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
874,741 (+21 %). The real layer counts come from the interval solve. The full deck was not meshed.

## 4. Classes

### 4.1 Joining the equivalence classes

The 1-to-1 classes stay as they are (`classes.rs:54`, union-find over `CopyConstraint`). A set copy is
not an edge of that relation: it is a directed producer.
- **Roots.** `ClassInput` (`classes.rs:17`) gets `assembled: &BTreeMap<Target, ConstraintId>` (target to its set copy; faces only until step 4). An assembled target ranks first in `root_key` (`classes.rs:89`, a new first key), so it is always the root of its class. An assembled face with no 1-to-1 neighbour is in no class at all; its plan row is `Selection::Assembled` and `plan_target` finds it through the set copies, not through `class_ix`. `rebuild_classes` (`planner.rs:851`) builds it from `set_copies`; it must keep assembled targets out of `resolved` (`planner.rs:853-859`), which today counts every selection but `Claimed` and `Copy`.
- **When.** Classes are built once after all volumes are planned (`planner.rs:317-319`) and before any face is planned, so no face is resolved under an old root. A replan rebuilds them from scratch.
- **Producers of one class.**
  - Two set copies whose targets are one face, or two assembled faces in one class: `CopyConflict` "two set copies write one class". Measured 0 (mini and full).
  - Two chains onto **one target edge** with the same source edges, senses and transform (within `tol`) are **one producer**; the records are merged by `(target edge, chain)`. This is real: Volume#1033 and #674 both chain the edge x = −0.6299 at z = 35 from the same two edges at z = 37.1621. Different chains onto one edge, or two assembled curves in one class that disagree under the composed transform, are a `CopyConflict` naming both set copies.
  - An assembled target next to a resolved face in its class: the existing path (`classes.rs:190-196`).
- **Redundancy.** Where an assembled target's class also holds 1-to-1 constraints that close a loop, they are checked as today (`classes.rs:146`) with the assembled target as the root.

### 4.2 Plan-time checks

At plan time each set copy is checked once (`check_set_copy`; W6-10 SET-DRIVER tightened the second rule and added the fourth to sixth):
- The sources cover the target: the sum of their areas equals the target area within `tol · perimeter`.
- Every source edge is in exactly one chain **or in `inner`**. A cut between two sources is `inner` too: the first version let it go unlisted, and the driver, which keys only the sources, `inner` edges and `inner` vertices, would then have found unkeyed nodes at generation. Every `inner` edge is a source edge walked at least twice.
- Every chain is connected and runs from the target edge's start vertex to its end vertex; a closed edge (a circle) has the same vertex at both ends, so its flag is checked against the tangents.
- The chain targets are exactly the edges of the target face.
- Every `inner` vertex is an end of a source edge and is neither on the outer boundary of the union (an end of a chain edge) nor in the vertex map.
- Every end of a source edge is in the vertex map, `inner` or a chain joint.

A failure is `SchemeError::CopyMismatch` naming the set copy and the first offending entity; the planner turns it into the refusal of §4.6.

### 4.3 Volume instancing

`volume_maps_for` (`copy.rs:215`) requires equal face counts (`copy.rs:230`). A volume touching a set copy
(as source, target or a member of a receiving class) is **excluded** from `InstanceMode::Detect`. It is
counted under a new `InstanceStats` reason, "face-set copy".
- **Rejected:** instancing with assembled faces. The instance map would have to carry the sources.
- Cost: on the mini fixture the 71 differing volumes and the 73 pulled ones; on the full deck 2,311 and 2,527. `mesh.auto` turns instancing off in its scratch plan (`auto.rs:333`), so the `prism` route does not lose anything. (The first draft said instancing is the full deck's stall; it is not: the stall is `plan.solve`, `w68-report.md` §3.)

### 4.4 Deck (periodic) pairs

Deck copies stay ordinary 1-to-1 edges of the classes.
- On BEAVRS the caps are not deck faces: the deck boundaries are the reflective x and y planes.
- A deck face that receives assembled content is fine: its deck partner is in the same class and is copied from the assembled root.
- A deck partner that is assembled from a different partition is a second producer of the class: refused (§4.1).
- A z-periodic deck (top cap paired with bottom cap) through a nested stack closes a loop: refused by the schedule's cycle check (§2).

### 4.5 Schemes on the source side and on the target

An assembled face takes the elements of its sources unchanged, with their keys mapped. So the scheme of a source can be anything
that produces a patch: trimesh, map or pave. The hex route works with no further change.

**The coarse face and an assembled curve never get a scheme of their own.**
- A hard intent on either is a `CopyConflict`, as today (`classes.rs:190-196`).
- A soft or auto choice yields to `Selection::Assembled`, as a copy member's does today.
- `prism` forces `trimesh` only on class roots that are not wedge targets (`prism.rs:193`); an assembled face is a wedge target, so it is skipped. Its `all_targets` and `forced` lookups are linear scans of `Vec`s inside a loop over the wedges: the new code uses sorted sets (§6).

**Impositions on the target.** Example: a neighbouring hex sweep requires `Caps::QUAD | Caps::BLOCK_STRUCTURED`
on a face that is assembled.
- The assembled face's caps are the intersection of the caps its sources produce, minus `STRUCTURED` and `BLOCK_STRUCTURED`: two grids side by side are not one grid.
- An imposition outside those caps is refused at plan time: "face F is assembled from sources S…; it cannot be block-structured".
- `QUAD` alone is accepted when every source gives quads.
- On BEAVRS no cap carries such an imposition. Linking faces carry it (`scheme.rs:345`), and linking faces are never assembled.

### 4.6 What a refusal does

Every refusal of this design names the volume that contributed the set copy or the morph (`Origin::Scheme { target }`), and
that volume alone falls back.
- **Plan time** (two producers, a cycle, an imposition, a mismatch, a near pair out of rule): `prism`'s probe loop (`prism.rs:115-147`) today drops a volume only on `NoApplicableScheme` and turns every other error into `SchemeError::Input` for the **whole** strategy (`prism.rs:140`). The planner therefore reports these refusals as `NoApplicableScheme { target: volume, tried: [the conflict as the message], imposed_by: [(volume, scheme)] }`: `imposed_by` is what `Driver::mesh` blames (it rejects that pair and re-plans) and `prism` reads `target`. Of two conflicting producers, the one with the higher constraint id is dropped. Implemented as `Planner::refuse_set`; it covers a failed `check_set_copy`, a target written twice, two assembled faces in one class, a hard or `copy` intent or a claim on an assembled face, an imposition its sources cannot give, a chain edge not in the vertex map, a chain of more than one source edge (until step 4), and a dependency cycle that lists a set copy. Each drop is one more probe plan; both decks have 0.
- **Generation time** (an assembly that fails `check_patch`, a morph that fails its quality check): under the `default` strategy the failure is charged to `(contributing volume, sweep)` in the rejections and the replan drops that sweep. Under `prism` the sweep is a hard choice, and a failure in a wedge volume is the run's error (`prism.rs:26-27`); the probe plan never generates, so it cannot catch it. The error names the volume, so the user can exclude it. Demoting such a volume inside `prism` (catch, mark as fallback, rerun the scratch plan) is possible but is a change to `prism`'s contract with its caller, left to the user (question 5).
- The fallback is the default lists' choice (tets), which is **not conformal** with swept neighbours (`profile-beavrs.md` §2.2). A refusal is a failure to report, not a way out.

## 5. Geometry tolerances: near-coincident cuts and slivers

Let `δ` be the distance from a vertex of one cap to its matched vertex on the other cap (after the
transform), and `ℓ` the length of the shortest model edge at either of the two vertices. Both are known
when the sweep plans. **Rejected:** `h`, the planned spacing after the interval solve (first draft): the
sweep's `requirements` run before the solve (`planner.rs:317-345`), and `prism`'s probe plan runs with the
sizing off (`prism.rs:112`), so the two plans could classify a volume differently.

**Order of the tests.** The refinement test of §1.4 comes **first**. A thin ring that the finer side really has
is never treated as "near": for example the 0.0079 cm fuel-clad gap. The rule below applies only
to caps that do not nest. It has three cases:

1. **Same:** `δ ≤ tol_linear` (1e-6 here). A copy, as today.
2. **Near:** `tol_linear < δ ≤ κ·ℓ` with `κ = 0.1`, every vertex matched one to one and every edge matched to the edge between the matched ends, except slits between matched vertices, which are carried (step 6; until then the volume is refused). The two caps are **merged by morphing**:
   - The copy is an ordinary 1-to-1 `CopyConstraint` with a new field `fit: CopyFit`, where `CopyFit` is `Exact` (the default) or `Morph { max_shift }`. `#[serde(default, skip_serializing_if = "CopyFit::is_exact")]`, so the golden is unchanged.
   - Its `vertex_map` is explicit (the near matches): `derive_vertex_map` (`copy.rs:57`) would fail at `tol_linear`.
   - The transform is fitted from the columns only; `pair_transform` (`scheme.rs:171`) must not see the near pairs, or `fit_target_transform` refuses the target as "not an affine image".
   - Edge nodes keep their normalised arc-length parameter on their own curve. The curve copies that the closure derives from a morph copy carry `Morph` too.
   - Face nodes get the transform plus a displacement: the boundary displacement extended by 20 Jacobi sweeps of the graph Laplacian over the source patch, in node order (linear, deterministic).
   - After the morph, every element must keep its orientation and at least half of its minimum angle; otherwise the generation fails and the volume falls back (§4.6).
   - A closed curve is not morphed (a circle's seam is a vertex only while it does not move; see 7c): a pair whose closed edges would have to be morphed is refused.
3. **Real:** otherwise. A set copy if one side refines the other. A slit whose ends are matched vertices is carried (§2, step 6). Anything else is refused with the volume, both edges and `δ/ℓ` in the message.

**No snapping.** Nodes are never moved onto the other curve: that would take nodes off their own CAD
curves and change the volumes.

### 5.0 Morph inside the copy classes

A `Morph` constraint is an edge of the 1-to-1 relation like any other.
- **Members.** A member whose path from the root (`CopyMember.constraints`) holds a `Morph` edge is generated as:
  1. the root patch under the composed rigid `from_root` (as today);
  2. plus a correction: each boundary node goes to the node of the same key on the member's **own** edges, which are meshed first in their own classes; the interior gets the harmonic extension of these boundary residuals (the 20 Jacobi sweeps above).
- A member whose path holds no `Morph` edge is today's copy, byte for byte. The test is the path, not whether the residuals are exactly zero (first draft): float equality is not a contract.
- **Curves.** A curve member whose path holds a `Morph` edge keeps the root's normalised arc length on its own curve. On a curve of uniform speed (a line, a circle: `|C'|` equal at seven samples of the range to 1e-12) the arc-length fraction is the parameter fraction, which is used as it stands, so the nodes of every line and circle keep their bits (the BEAVRS hashes, and every other plan, are those of the parameter fraction). On any other curve (a spline, an ellipse) the fraction is the arc length from the edge's start, and the node on the member is found by a bracketed Newton root find of its arc length (`morph_curve`, `param_at_arc` in `copy.rs`); test `an_ellipse_member_gets_equal_arc_length_spacing`. Every curve of the two decks is a line or a circle, so no deck node takes the root-find path.
- **Example.** A pin-cell water column holds two near volumes, Volume#1017 (40.52–98.025) and Volume#1031 (364.725–411.806). Its frame class holds two morph edges. Every member past the first is corrected against its own boundary, never through a composed morph.
- **Checks.** `verify_copy` (`copy.rs:584`) and the redundancy check (`classes.rs:146`) use the tolerance `tol + Σ max_shift` along the member's path.

### 5.1 Measured on the mini fixture

- **The 18 near volumes:** every matched edge is offset by 3.40e-4 cm (measured). A frame corner moves in x and in y, so its vertex δ is √2 · 3.40e-4 = 4.8e-4 cm; a split vertex on the outer edge moves along the edge by 3.4e-4. ℓ = 0.0194 cm (the frame's corner segment). So **δ/ℓ ≤ 0.025** (arithmetic from the printed coordinates, not a probe measurement). Against the trimesh spacing on their cuts (h 0.0188 to 0.0788), the measured offset is 0.018 of h.
- **The 53 nested volumes** never reach this rule (they pass the refinement test). For the record: the smallest distance from a fine cut to the nearest coarse edge is 0.00787 cm (the fuel-clad gap ring), 0.498 of the spacing there.

### 5.2 The 48 full-deck volumes with slits at different corners

Job `20261216-163248-w69-critic-bignear` printed the 48 and meshed their 192 cap faces (0 failures).
- They are the 24 guide-tube cells at the two grids of the other strap thickness: z 40.52–98.025 and 364.725–411.806 (Volume#397, #409, #11973 … #12809).
- Both caps have a frame strip (annulus, a = 0.0981 and 0.0964) and an inner face (square − disc r 0.60198). The frame is cut open by a 0.0198 cm **slit**, an edge walked both ways in the strip.
- On Volume#397 the bottom's slit is `(-3.1694,-8.1692)–(-3.1496,-8.1692)` (right-hand corner) and the top's is `(-4.4094,-8.1695)–(-4.3900,-8.1695)` (left-hand corner). The Hausdorff distance of 9.7e-3 cm is the slit's distance to the other cap's edges. Every other edge is offset by exactly 3.40e-4 (min gap 3.40e-4, δ/h = 0.018 on all 48).
- Each slit ends at vertices the other cap also has, within 3.4e-4: the outer edge is split at the slit's height on both caps (a neighbour put the vertex there), and the inner corner exists on both.

So these volumes are case 2 (the morph, δ/ℓ ≤ 0.025 as in §5.1) **plus** one slit each way that is case 3. They need
the morph and two carried slits, each between two matched vertices: no new vertex, `n(slit) − 1` carried
nodes (0 when the slit has one interval, which the measured spacing of 0.0188 to 0.0329 cm against a
slit of 0.0198 cm suggests). The class of the frame strip spans the grids from 37.16 to 415.16, so its root carries the slits
of every member; each member's mesh then has its own slit as a real edge and the others as carried chains.

The first draft gated step 6 on "different" volumes; the probe labels by `d < 1e-2` and called these 48 "near",
so the gate was blind to them.

## 6. Cost on 12,043 volumes

Every step is linear in the size of the model, with small factors bounded by one cap's face count:
- **Discovery** per differing volume: the refinement test is O(e_fine · e_coarse) sample-to-edge distances with at most 14 cut edges per cap (Volume#1017), plus chain walking, O(edges). The fourth pass of `find_columns` runs only for volumes the first three refuse, and `cap_groups` is O(faces) per volume.
- **Near matching:** O(v_b · v_t) per volume, at most 14 × 14. If a cap ever has more than 64 vertices, sort by bounding box first.
- **Classes:** union-find as today, plus a `BTreeMap` from target edge to its merged chain. The cycle check is the schedule's existing Kahn levelling (§2).
- **Generation:** assembly is O(nodes + elements) of the sources; the morph is O(20 · patch); carried cuts add the real edge's nodes once.
- **`prism`:** the new lookups (`all_targets`, `forced`, the set-copy volumes) use `BTreeSet`s. Today's `Vec::contains` in the loop over the wedges (`prism.rs:184-197`) is quadratic in the wedge count; it is pre-existing, and the step that touches it fixes it.
- **Not added:** no all-pairs search over faces or volumes, no per-element heap allocation. The key table is one sorted `Vec` per set copy, searched by binary search.
- **Interval solve.** The current full-deck stall is `plan.solve` (`w68-report.md` §3). Set copies add one `Linear` row per chained edge (one or two per chained volume, 578 such volumes on the full deck, fewer after merging) and join the interval components of the chained edges with their neighbours. The effect on the solve is not measured here; it must be measured with the solver task's per-component timing before step 4 merges.

Measured: the classification probe takes 0.09 s for the set-copy model (V2) and 13.3 s in all on the full deck
(job probe4, release), most of it the probe's own class building over 15,800 cap faces.

## 7. Order of implementation

Each step ends in a named test. Steps 1–5 do the 71 mini volumes and 2,263 of the 2,311 full-deck ones; step 6 does the last 48.

| step | what | crates | end (test) | mini refused after | full deck won |
|---|---|---|---|---|---|
| 1 | `SetCopy`, `EdgeChain`, `MeshingProblem.set_copies`, `Selection::Assembled`, `Requirements::copy_set`, plan-time checks (§4.2), the `Columns` fields | sm-scheme-api (F16 item 4), sm-scheme-sweep (types only) | serde round trip; a plan without set copies keeps its bytes (freeze golden, 17x17 hashes `5f5845765a12fe83 c756d7e30cfdff37`, w3b hashes unchanged); check errors on synthetic bad sets | 71 | 0 |
| 2 | **Done (W6-10 SET-DRIVER).** Key table (§1.3, chains of length 1); closure of the chain edges as curve copies; assembled faces in the driver (`assemble.rs`); schedule reads; `assembled` in `ClassInput` and out of `resolved`; producer rules (§4.1); refusals as `NoApplicableScheme` on the volume (§4.6); instancing exclusion (`InstanceStats::excluded_face_sets`). Chains of two or more source edges, and so assembled curves and joint keys, are refused by name until step 4 | sm-scheme-api | analytic: a unit disc split into disc + ring meshed by trimesh, assembled onto the whole disc: exactly the elements of both, keys mapped, area = π within the polygon deficit, `check_patch` clean; a synthetic two-producer case refused on one volume; bit-identical with 1 and N threads | 71 | 0 |
| 3 | **Done (W6-10 SET-SWEEP).** Sweep: the fourth pass, refinement test, inner vertices, the key table in `tops`, `pair_transform` from columns, `prism.rs`; and the declaration of `mesh.run` (two-writers.md 3) | sm-scheme-api (`GenCtx::set_keys`, `SetKeys`), sm-scheme-sweep, sm-mesher | `beavrs_sweep`: REFUSED 71 → 36; `nonconformal_faces` empty; wedges only; one and N threads; `nested_caps` (analytic volumes) | 36 | +1,155 (nested) |
| 4 | **Done (W6-10 SET-CHAINS).** Chains: joints, `Linear` rows, **assembled curves**, merged identical chains, joint columns across the linking face | sm-scheme-api, sm-scheme-sweep | `beavrs_sweep`: REFUSED 36 → 18; a synthetic box whose top edge is split on one cap only: the joint node of the coarse edge sits at the joint's image within `tol`; two boxes sharing that wall give one producer | 18 | +578 (grid-edge water) |
| 5 | **Done (W6-10 MORPH).** `CopyFit::Morph`, the near rule of §5 (geometric κ·ℓ), explicit near vertex maps, morph closure on curves | sm-scheme-api, sm-scheme-sweep | REFUSED 18 → 0; all 371 volumes wedges; `nonconformal_faces` empty; CAD volume check of `beavrs_sweep` as today | 0 | +530 (between-grid water) |
| 6 | **Done (W6-10 SLITS); the full deck generates: see §7d.** Carried slits (§2, §5.2): `CopyFit::Morph.carried`, `GenCtx::carried`, trimesh numbering from `c`, key maps both ways around `edge_map_for`, `sum_equal` rows per slit position, class roots carrying their members' slits | sm-scheme-api, sm-scheme-tri, sm-scheme-sweep | synthetic: a frame strip with a slit at one corner on one cap and at another on the other; then the full-deck classification with 0 refusals | 0 | +48 (guide-tube cells) |

- **Ordering.** Steps 1–4 are the smallest addition that does the 53 different-count mini volumes (1,733 on the full deck). Step 5 solves a different problem (no set copy) and can run in parallel with steps 3–4 if a second worker is free; step 6 needs step 5.
- **Full deck.** The steps are tested on the mini fixture. The full deck stalls in `plan.solve` before generation (`w68-report.md` §3), so its "won" column is the classification, not a mesh.
- **Bigger meshes.** After step 5, `the_sweepable_mini_beavrs_volumes_mesh_as_wedges_with_their_cad_volumes` covers all 371 volumes; validity at the default planarity is the red test `the_mini_beavrs_mesh_is_valid_at_the_default_planarity` (ruling F19). Its cell counts rise by roughly the §3 figures.

## 7a. What step 3 found (W6-10 SET-SWEEP)

Measured on the mini fixture (local, then cloud); the design held except for the points below.
- **Declaration of `mesh.run` (F18 item 6, corrected).** The premise that a set copy makes `mesh.run` read farther than a face neighbour does not hold for a run of one volume: on a state whose plan holds a set copy (the cylinder stack, sweep with two sources and one target), a size on, a cut of, the deletion of, or an interval count on an edge of the far volume of the stack all leave the run of the nested volume unchanged. The stack widening of `run_uses` is kept as a conservative declaration; see two-writers.md section 3.
- **Result.** 71 → 36 refused, exactly the 18 chained and the 18 near volumes; 335 volumes mesh as 849,965 wedges, every volume within 3.8e-12 of its CAD volume, `nonconformal_faces` empty, one and four threads bit-identical. Full deck: the same two classes remain, so 1,156 of 12,043 are expected to stay refused (578 + 530 + 48); `classify.sh` counts them (job id in the report).
- **One coarse face.** The fourth pass takes a group of two or more coplanar faces against a group of exactly one. A coarse side of several faces is not built (neither deck has one; §10 question 6).
- **Chains of length one only.** A bare vertex on the boundary of the union of the fine faces is a chain joint: the volume is refused by name ("a coarse edge made of several fine edges is not supported yet"), as is a second fine edge on one coarse edge and a slit. Steps 4 and 6 lift these.
- **The transform of a single column.** A disc has one column (its seam vertex), so the bounding box of the fitted points is a point and the relative tolerance `1e-9 · diag` is zero: a translation with a rounding residual of 7e-15 was refused ("tolerance 0.000e0"; Volume#253, #950, #992). The transform of a set copy gets an absolute floor of 1e-12. A 1-to-1 sweep keeps its tolerance, so no existing decision moves.
- **`SetKeys`.** The emitter needs the key table that the driver builds for the assembled face. `GenCtx::set_keys(set)` returns it (`assemble.rs` builds it once; the face and the sweep read the same table), so the two cannot disagree on a base.
- **Which nodes are interior.** In a sweep of nested caps a source node is interior when its owner is a fine face, an inner vertex (`Columns.inner`) or an edge shared by two fine faces; its top is `SetKeys::key`. Nodes of a chain edge or a mapped vertex keep their columns from the linking face. `shared_edge_top` and `closed_edge_top` are not used.
- **`prism`.** A volume has several sources and one target when its target face is the target of a set copy of the plan (`prism.rs`). The probe plan already reports a refused set copy as `NoApplicableScheme` on the volume.
- **The volume-preserving move.** `mesh.preserve_volume` moves the nodes of a cylinder face and its circles and leaves the interior alone. The circle that a nested cap cuts into the coarse cap bounds the pellet's cylinder one plane away; the nodes of that circle move, the interior column under them does not, and the quads next to it become slightly non-planar (deviation 1.7e-5 to 3e-5 cm on the mini fixture, 26 of 335 volumes; `geom.planar` at 1e-6 is the only code that fires, and the mesh is valid at 1e-3). Before the nested caps every swept column was a column of its cylinder. The check `final_valid` of `beavrs_sweep` is rewritten to the new truth (only `geom.planar`, and valid at 1e-3). A real fix is in `volfit.rs`: move the interior column with its end nodes.
- **A synthetic sweep may pick the wrong axis.** A brick has three equally valid sweep axes and the automatic search takes the lowest pair of face ids, so a small brick between two wide ones is swept sideways and meets the trimesh forced on its caps. Decks of cylinders are not affected; `nested_caps` uses a cylinder.

## 7b. What step 4 found (W6-10 SET-CHAINS)

- **Result.** Mini fixture: 36 -> 18 refused (the 18 near volumes; 14 say "source and target share a vertex", 4 "vertex needs exactly one linking edge"). 353 volumes mesh as 926,744 wedges, every volume within 3.8e-12 of its CAD volume, `nonconformal_faces` empty, one and four threads identical. The synthetic box (`sm-scheme-sweep/tests/it/chained_caps.rs`): the joint of the coarse top edge is a node of the assembled curve at the image of the fine joint; two boxes sharing the wall give one producer and one `Linear` row.
- **Pieces.** `SetKeys` has `edge` (source edge to target edge, sense, offset, count) and `joint` (joint vertex to key `(E, offset)`); `chain_keys` fills them without reading patches; `assemble_curve` builds the coarse curve from the source edges' patches (nodes at the transform images, joints included), so the curve job reads only its chain's edges and not the faces generated in the same wave. `close_set_copies` registers each chain of two or more edges as an assembled curve and adds `n(E) = sum n(e_i)` (a `Linear` row on the set copy's origin). A second volume with the same chain (same target edge, same sources and senses, images within tolerance) adds nothing; a different chain is a `CopyConflict` and refuses that volume. The linking face over a chain is a pentagon: the joint is a flat vertex, a side node of the `map` face, and the column from it is `strip_from(linking, joint)`, which must end at the table key (a named error otherwise).
- **The frame strip has a slit.** BEAVRS draws the fine cap's frame strip as an annulus with a bridge edge walked twice by one face (Volume#1033: edge 3412 in Face#2531). Where the coarse face has no such bridge this is just an inner edge of the set copy. So the "slit refusal" of step 3 is removed: any fine edge walked twice is inner. This is not the carried slit of step 6, where the coarse cap has its own slit at another corner.
- **The chain row alone makes a bad trimesh.** With `n(E) = n(e_1) + n(e_2)` the solve (smallest maximum relative deviation) lowered the count of a thin fine edge to what its coarse edge's goal allows: Face#223 (a 0.02 cm strip) got 1 interval and failed the 12 degree gate (8.95 degrees). Each source edge of a chain now keeps a `Range` of at least its own goal, rounded, unless a count was asked for it (`keep_fine_edges`, charged to the set copy). The coarse edge follows the fine side. Without a goal on the source the row is not added. The floor applies to every source edge of every set-copy chain, including the step-3 chains of length 1, so it changes the plans of nested volumes too. It is a preference, not a constraint: when the solve is infeasible with the floors (a hard count on the coarse edge, or on anything tied to a source edge by a copy equality or a chain row, against goals of 5 + 5 for a hard 4), the planner drops the floor rows and solves again (test `a_hard_count_on_the_coarse_edge_beats_the_fine_edge_floors`).
- **Full deck (classify job `20261217-111446-w610-chains-classify`, c3d-highmem-8).** 578 of 12,043 volumes refused (was 1,156 after step 3, 2,311 at the base): the 530 near volumes and the 48 near volumes with slits at different corners (264 + 265 "source has 2 vertices / source and target share a vertex", the rest "vertex needs exactly one linking edge"). The 578 chained volumes plan.
- **Interval solve (job `20261217-105123-w610-chains-legs`, c3-standard-8, 3 interleaved rounds on the mini fixture, one on the full deck; old = this tree with `chains.patch` reversed).** One search of the solve, steps and wall time of the whole test: mini fixture 103 variables and 35 rows, 3,283,354 steps (old: 87 variables, 23 rows, 2,913,186 steps, +12.7 %), 21.2 s against 20.0 s; full deck 3,331 variables and 1,177 rows, 3,771,433 steps (old: 2,563 variables, 649 rows, 3,497,168, +7.8 %), 64.6 s against 61.0 s (import 12.6 s, plan 51.6 s). The chain rows add classes and rows, not effort per row. The full-deck test stops after the solve: `mesh.auto` over all volumes ends on a refused near volume (Volume#158 new, Volume#239 old: both "source and target share a vertex"), the same stop as before step 4; the solve itself ran on the volumes that plan.
- **`DEFAULT_MAX_STEPS`.** 20e9 -> 500e6: 130 times the largest search seen (3.9 million, full deck at W6-9), about two to three minutes on a c3 machine. The default guard test keeps a margin of 100 over the reproducer.
- **Open.** `CopyConflict` between an assembled curve and a one-to-one copy member is not converted to a volume refusal by `producer_refusal` on every path; no mini or full-deck volume reaches it.

## 7c. What step 5 found (W6-10 MORPH)

- **Result.** Mini fixture: 18 -> 0 refused. 371 volumes mesh as 1,008,957 wedges, every volume within 3.8e-12 of its CAD volume, `nonconformal_faces` empty, 1 and 4 threads bit-identical (hashes `f167e544e1d512bf d2143661b23abd92`). Full deck (classify job `20261217-132428-w610-morph2-classify`, c3d-highmem-8): 48 of 12,043 refused, all "near but not one topology" (the slit-at-another-corner volumes, step 6); no "tolerance 0.000e0" row. Crates job `20261217-132421-w610-morph2-crates` green; downstream job `20261217-133124-w610-morph2-down`.
- **Shape.** `CopyFit::{Exact, Morph{max_shift}}` on `CopyConstraint`; `CopyMember.max_shift` is the sum along the class path; `verify_copy` and the redundancy check allow `tol + max_shift` and nothing else, so an exact copy off by the same amount still fails. A near pair is found by a new last pass (`Reach::Near`), so no earlier choice moves; ambiguity (two candidates within the limit) is refused. A refusal beyond the limit names both distances (`delta` and the limit `0.1 * shortest edge`). The face pair must have a complete edge map; a cut that only one cap has is refused ("near but not one topology") and stays for step 6.
- **Morph members.** Curves keep the root's fraction of the parameter on their own curve (closed curves are refused; a seam is a vertex only as long as it does not move). Faces take the member's own edge nodes on the boundary and 20 Jacobi sweeps of the graph Laplacian inside, in node order, with a quality gate (orientation, smallest angle at least half of before). Cap nodes lie on their own curves to 2.8e-14 over all 50,628 edge-classified nodes (test `morph_caps`).
- **Design corrections.** (1) `prism.rs`: the root of a class is forced to `trimesh` unless a set copy assembles it; the old "not a target of a copy" test let `map` mesh a merged root and hexes appeared in the stacks. (2) A slit edge (walked twice by one face) counts as a shared edge in `emit.rs`; no mini volume has slit nodes (one interval), so this branch is not exercised by a deck test. (3) The sweep's transform of a near pair is fitted from the exact columns only; near pairs are carried in `Columns.near`.
- **Planarity.** The slanted columns of a near volume (shift 3.4e-4 over a layer) make 37,801 quads non-planar at 1e-6 before the move; all of them belong to the 18 near volumes, none is off by 1e-3 (`morph_caps`, and `early_loose` in `beavrs_sweep`).
- **Open.** A morphed closed curve is refused. (W6-11: `note_near` now keeps the message of the closest pair beyond the limit, the smallest `delta / limit`; an ambiguity message ranks after those.)

## 7d. What step 6 found (W6-10 SLITS)

- **Result.** Synthetic strip (`tests/it/slit_caps.rs`, three planes with slits at A, B, A, slit counts 2 and 3 intervals, and a one-interval variant): valid, conformal, wedges only, volume exact, every slit a chain of mesh edges in every cap, 1 and 4 threads bit-identical. Full-deck classification (job `20261217-143752-w610-slits-classify`, c3d-highmem-8): 12,043 volumes, 0 refused (was 48). Crates job `20261217-143052-w610-slits-crates` (tests and 1 thread green; clippy fixed after it), downstream job `20261217-143759-w610-slits-downstream` green.
- **Shape.** `CopyFit::Morph.carried: Vec<(slit edge, face it is carried into)>` (so `CopyFit` is no longer `Copy`). Slit positions are class-wide, not pairwise: `CopyClass.slits: Vec<SlitPos>` keyed by the unordered pair of ROOT vertices (inverse composed vertex maps); a face holds a position as its own real edge or as a carried chain. `SlitMap` is the key map between two faces; `KeyMapper` consults it first, and `edge_map_skipping` leaves the carried edges out (`edge_map_for` is unchanged). A chain of `c = n - 1` interior nodes is owned by the face that carries it, numbered `(face, 0..C)` BEFORE the scheme's own nodes (`GenCtx::carried`, `GenCtx::carried_count`; the trimesh chart numbers from `C`). Own nodes map by shifting (`i - C_x + C_y`), so unequal carried counts cannot collide.
- **Ownership swap.** A copy root to member turns nodes into references and the reverse where a position is real in one face and carried in the other. With interior nodes (`c > 0`) `copy_patch_fit` rebuilds the patch through `PatchBuilder` (`copy_across_slits`); `morph_face` now pins by ownership over the output (references pinned, created nodes free). With `c = 0` the old path runs; the only change is the forced segment.
- **Rows and schedule.** `sum_equal` rows tie the real slit edges of one position (after the classes are final); the class root's job reads the real slit curve of each position it carries.
- **Corrections to the design.** (1) The carried pairs are per pair of caps, but the counts must be per class: a third cap with the slit at a third corner gives a chain through the root. (2) A face with carried chains can only be meshed by a scheme that conforms to embedded segments; the planner passes over everything but `trimesh`, `tridelaunay`, `triadvance` for the root of such a class (since W6-11 the trait method `Scheme::takes_carried_cuts`, true for the three triangle schemes; it replaced a name list). (3) Refusals of carried pairs are volume-level (`NoApplicableScheme` through `refuse_set`), as for set copies.
- **Additions beyond the design's list.** `CopyClass.slits`, the public `SlitPos`, `SlitHold`, `SlitMap`, `face_slits`, `GenCtx::{carried, carried_count, slit_map}`, `copy::edge_map_skipping`, the dev-dependency of sm-scheme-sweep on sm-scheme-tri.
- **Generation of the full deck** (FULLDECK `20261217-170004-w610-fulldeck-probe3`, repeated on the W6-10 combined tree in `20261217-173816-w610-combine-beavrs`, both c3d-highmem-8, identical counts): 12,043 of 12,043 volumes meshed, 30,639,096 wedges, 0 nonconformal topology faces; the only invalid code is `geom.planar` at the default planarity 1e-6 (910,824 findings); valid at 1e-3. See `w610-beavrs/full-deck.md` and `w610-report.md`.

## 7e. What W6-11 TIDY found

- **Leftovers of W6-10 (report section 10, items 4 and 5).** `#[non_exhaustive]` on `SlitPos`, `SlitHold`, `CopyMember`, `CopyClass`; `Scheme::takes_carried_cuts` (default false, true for the three triangle schemes) replaces the name list; `copy_across_slits` returns a `Correspondence` error instead of indexing; `check_fit` also refuses a morph whose declared `max_shift` is more than the measured vertex shift plus the tolerance (a generous declaration loosened `verify_copy` for the whole class); `census.rs` and `plan_query.rs` name an assembled face; `note_near` keeps the refusal of the pair nearest the limit (smallest `delta / limit`).
- **The `walked` clause of the nested-caps branch (review).** Both slit clauses of the sweep emit's `tops` came in with W6-10 MORPH. The non-set one is pinned by `slit_caps` (slits of 4 and 5 intervals, a slit repeated in consecutive planes). The set-copy one (`inner_edge`, `walked.get(&k.owner)`) was reached by no test: all sweep tests passed with it deleted. The test `a_slit_walked_both_ways_by_a_fine_source_of_a_set_copy_has_a_column_at_every_interior_node` (`slit_caps.rs`) builds a box whose bottom is a frame strip cut open by a corner-to-corner slit of 3 intervals plus the inner square, and whose top is one face assembled by a set copy; the strip walks the slit both ways, the slit has no linking face and is no edge of the top. Mesh valid, conformal, 4.0 in volume, the slit a mesh path in both caps, each interior slit node the foot of a column to the top. With the clause deleted the sweep fails (`edge TopoEdge#5 has no linking face`), so the branch is reached and pinned.
- **The floor retry.** A set chain's source edge with a size goal of two or more intervals gets a floor (`Range { min, max: None }`, `keep_fine_edges`). The retry now happens only on a proven infeasibility (a reason that starts with a machine code such as `mesh.iia_effort` or `mesh.iia_node_budget` proves nothing and is not retried) whose conflict names a floor, drops only the floors it names, and records each as an attempt of the scheme `set-chain-floor` on the source edge. A conflict that names no floor is the plan's error. Tests: `set_floors.rs`.
- **Interval search of the full deck (item 9, measure only).** Jobs `20261218-080752-w611-tidy-effort` (3 rounds, ablations) and `20261218-100246-w611-tidy-effort2` (outcome labels), c3-standard-8, script `face-sets/effort.sh` and `effort-probe.patch`.
  - Per search: 2,563 variables, 649 rows, 3,901,223 steps in 0.93 s (W6-9, `5f6f2ee0`); 3,019 variables, 1,441 rows, 10,393,466 steps in 5.74 s (now). 4.2 and 1.8 million steps a second: the row growth makes each step dearer, so steps grew 2.7 times and seconds 6.2 times. At the guard of 5e8 steps the search would run about 275 s (not the two to three minutes of the rustdoc).
  - `capped: false` is phase 1 (minimize the maximum deviation, then the sum), `capped: true` is phase 2 (minimize the sum under the global maximum `D*`). Both searches of the one giant component end with the node budget exhausted (`max_nodes` = 400,000): the outcome is `Exhausted` with an incumbent in both phases and at both commits, so both step counts are the work of spending that budget, equal to the step. The answer is the better of the incumbent and the reference solver's answer, then polished: not proven optimal at W6-9 either. A capped search can only keep or improve the phase-1 answer (`pick` takes a candidate only if it is smaller within `D*`), so it never returns a worse one.
  - Which rows. Removing, one at a time and all together, the floors, the slit `sum_equal` rows and the assembled-edge `sum_equal` rows leaves the search at 3,019 variables, 1,441 rows and 10,393,466 steps in every leg: the rows and floors of W6-10 are not the growth.
  - Measured attribution (job `20261218-112236-w611-tidy-effort3`, c3-standard-8, `effort.sh`, `effort-refuse.patch`). The sweep is given only the passes it had at W6-9 (no nested, no near pass; env `W611_W69_SWEEP`), on this tree. `classify.sh` on that tree: 12,043 volumes, **2,311 refused**, the count of section 0. The plan of the full deck then has 213,613 interval rows (240,163 now) and the one searched component has **2,563 variables, 649 rows, 3,901,223 steps** in both phases: the same three numbers as W6-9 (`5f6f2ee0`, same job: 2,563, 649, 3,901,223, 0.93 s). So refusing those volumes again reproduces the W6-9 search exactly, and the growth (+456 variables, +792 rows, 2.7 times the steps) is the 2,311 volumes that the sweep refused at W6-9 and now meshes. It is needed: their edges and layer sums are part of the problem, not an inefficiency of sm-scheme-api or sm-scheme-sweep. Nothing was changed.
  - Steps per deck (`SM_IIA_STEPS=1`; job `20261218-115231-w611-tidy-decks`, c3-standard-8). Full deck: 10,393,466 steps per search, 5.7 s (1.8 million steps a second), guard 5e8 is 48 times. Mini fixture (`beavrs_sweep`, 371 volumes): 93 variables, 41 rows, **9,529,479 steps** per search, in every search of the file (10 pairs): the guard is 52 times; seconds not taken. 17x17 exit run (`milestone_w6_exit::assembly_17x17`, three rounds): **no search reports steps**: every interval problem is decided before the node search. The small mini problem needs almost as many steps as the full deck; the outcome of the mini searches was not labelled, so whether they too end on the node budget is not measured.
  - The guard claim ("100 to 130 times the largest search") is now 48 times on the full deck; `DEFAULT_MAX_STEPS`, its rustdoc and its test were not touched (question for the user).

## 8. Open items

- **Interval solve.** The effect of the chain rows on the stalled `plan.solve` (§6).
- **Generic carried cuts.** Carried cuts that need a new vertex or cross a real edge are refused; no volume of either deck needs them.
- **Mixed near and nested.** A cap pair that nests except for a near-coincident cut fails both tests and is refused. Neither deck has one.

## 9. Attacks tried

Each attack, the volumes it was checked on, and the outcome. "Broke" means the first draft failed it and this revision fixes it.

| # | attack | checked on | outcome |
|---|---|---|---|
| 1 | The imprint travels in a circle | the DAG argument; mini and full depth histograms | **holds**. Sources are strictly smaller than their target and 1-to-1 members are congruent; depth ≤ 2 on both decks. A cycle (only possible through a z-periodic deck or a morph) is the schedule's existing "dependency cycle" error. The first draft's second Kahn sort was redundant: removed. |
| 2 | The imprint travels both ways in one stack | Volume#1034 (down) and #1035 (up) share Face#2581 at 402.508 | **holds**. A shared fine face is a source twice and meshed once; `prism` forces `trimesh` on it once. |
| 3 | A coarse face shared by two sweeps with different fine sides | all 1,733 full-deck set copies | **holds**: measured 0 such faces; it would be "two set copies write one class" on the later volume (§4.6). |
| 4 | A cut that ends on a vertex only one cap has (chain joint) | Volume#1033: the edge x = −0.6299 at z = 35 against its two pieces at z = 37.1621, joint at y = −0.6101 | **broke**. The first draft tied only the counts, so the coarse edge's node `n(e_1)` was placed by its own curve scheme, not at the joint's image; the copied strap-strip triangles (0.0198 cm wide) would invert, and the sweep columns from the joint would slant. Fixed: assembled curves (§1.2, §1.3). |
| 5 | The same chained edge from two volumes | Volume#1033 and #674: both chain x = −0.6299 at z = 35 from the same two edges | **broke**. The first draft had no producer rule for curves; its face rule ("two producers write one class: conflict") applied to curves would refuse every chained volume that shares a chained wall with its neighbour. Fixed: identical chains are one producer (§4.1). |
| 6 | Circles inside a cap | Volume#1010: inner circles r 0.39218 and 0.40005 and their seam vertices | **holds** once all three `tops` branches use the key table (§1.4); the first draft named only `emit.rs:306`. The seams of nested circles need no match; near arcs need matched seams (§5). |
| 7 | A class whose root must change | Face#2572 (pellet bottom): assembled by #1034 and a source of #1010; the 22-plane frame class of TopoFace#223 | **holds**. Classes are built once after all volumes (`planner.rs:317-319`), so no face is resolved under an old root. `rebuild_classes` must keep assembled targets out of `resolved`, or the root rule meets the `classes.rs:190-196` conflict. The first draft's reason in §1.1 read `root_key` backwards (claimed targets rank first): corrected. |
| 8 | A deck pair on the same face | BEAVRS caps are not deck faces | **refused by rule**: an assembled partner of a different partition is a second producer; a z-periodic loop is a schedule cycle (§4.4). No BEAVRS case. |
| 9 | Near-coincident cuts | mini: 18 at δ = 3.4e-4; full: 530 at 3.4e-4 and 48 at 9.7e-3 | **broke twice**. (a) The rule used `h` after the interval solve, which the sweep cannot see: now `κ·ℓ`, geometric. (b) The full deck has 48 volumes whose slits sit at different corners; the first draft's gate for step 6 could not see them. Fixed: §5.2, step 6. |
| 10 | Two morph edges in one class | the pin-cell water class with Volume#1017 (40.52–98.025) and #1031 (364.725–411.806) | **holds**, with a change: a member is corrected when its path holds a `Morph` edge, not when its float residuals are exactly zero. |
| 11 | A refusal in `prism` | `prism.rs:140` | **broke**: any error other than `NoApplicableScheme` aborts the whole strategy. Fixed: refusals name the volume (§4.6). |
| 12 | Key overflow | `(F, k·m + j)` with the `1 << 31` carried range | **broke** (a face with carried nodes that is a source of another set copy overflows). Fixed: per-contributor bases (§1.3) and carried keys from 0 (§2). |
| 13 | 1 thread against N | the key table, the merge of chains, the morph | **holds**: every list is sorted, chains merge through a `BTreeMap`, Jacobi sweeps run in node order, the bases come from plan counts. Steps 2 and 3 test it. |
| 14 | Is it minimal and byte-neutral? | the REL lines of both decks | **changed**: one target per record (§1.2). Byte neutrality holds: `set_copies`, the `Columns` fields and `fit` all skip when empty or exact; `MeshingProblem` cannot be built by literal outside its crate. `CopyFit::Morph` is a second change to the frozen copy contract, outside F16 item 2: question 1. |
| 15 | Cost | §6 | **holds**, with two notes: `prism`'s existing `Vec` scans are quadratic in the wedges, and the solve is unmeasured. |
| 16 | A slit that one member has and the class root does not | full-deck Volume#397's frame class | **broke** (found after the first fix). `edge_map_for` refuses an edge with no image (`copy.rs:133`), so neither the closure nor the copy of the root works across a morph edge whose two caps have their slits at different corners, and nothing ties the counts of slits at one corner. Fixed in step 6: explicit `carried` pairs, key maps both ways, `sum_equal` rows per position (§2). |
| 17 | A generation-time refusal under `prism` | `prism.rs:26-27` | **broke**: the first revision said a replan drops the sweep, but under `prism` the sweep is hard and a wedge failure ends the run. Now stated, with the demotion left to the user (question 5). |

**The design against real volumes, one per kind** (mini fixture ids; the full deck repeats the same 9 kinds):

| volume | kind | caps (bottom / top) | what the design does |
|---|---|---|---|
| #1010, 35–36.748 | nested 1-3 | disc 0.45720 / disc 0.39218 + rings to 0.40005 and 0.45720 | top is the source; one set copy onto the bottom with 2 inner circles and their seam vertices; outer circle a chain of length 1; depth 2 (the disc is #1034's target); pulled: #1009 below, to z = 0 |
| #1034, 36.748–402.508 | nested 1-2 | disc 0.39218 / annulus 0.06459–0.39218 + disc 0.06459 | top is the source; the r 0.06459 circle runs 365.76 cm through the wedges; the top annulus is also the source of #1035 |
| #1011, 417.164–419.704 | nested 3-1 | disc 0.06459 + rings to 0.40005 and 0.45720 / disc 0.45720 | bottom is the source; depth 2 (the middle ring is #1035's target); pulled: #1012 above, to z = 460 |
| #1146, 423.049–431.876 | nested 2-1 | ring 0.56134–0.60198 + disc 0.56134 / disc 0.60198 | bottom is the source; depth 2 (the disc is #1158's target, which carries the dashpot rings 383 cm) |
| #1033, 35–37.1621 | chains 1-2 | square − disc 0.45720 / frame strip + inner face | top is the source; two chained outer edges (x = −0.6299 and x = −1.8898, joints at y = −0.6101); the x = −0.6299 chain is shared with #674 and merged |
| #1032, 415.164–423.049 | chains 2-1 | frame strip + inner face / square − disc | bottom is the source; chained outer edges as #1033, upwards; the source strip's class runs down to 411.806 and, after step 5, through the morph edges of #1031 and #1017 to 37.16 |
| #1017, 40.52–98.025 | near 2-2 | frame 0.6101 / frame 0.6105 | morph, δ/ℓ ≤ 0.025; explicit vertex map; transform from the columns |
| full #397, 40.52–98.025 | near 2-2, slits apart | frame with slit right / frame with slit left | morph plus one carried slit each way (step 6) |

## 10. Questions for the user

1. **The near volumes (530 + 18 mini).** Their caps have the same topology with cuts 3.4e-4 cm apart. (a) Merge by a morph: each side's nodes stay on their own curves; this adds `CopyFit::Morph` to the frozen `CopyConstraint` and loosens `verify_copy` by `max_shift` along a morphed path, a second contract change beyond F16 item 2. (b) A common refinement: slivers about 3,500:1. (c) Refuse them: tets, not conformal. Recommended: (a).
2. **The 48 guide-tube volumes with slits at different corners** (full deck only). (a) Step 6, carried slits between matched vertices, on top of the morph: no new vertex, but a `carried` list in `CopyFit::Morph`, key maps both ways around `edge_map_for`, and `sum_equal` rows tying the slits of one position across the frame class (§2). (b) Leave them refused (tets, not conformal with their swept neighbours). Recommended: (a), after steps 1–5 have merged; it is a medium step, not a small one.
3. **κ.** `δ ≤ 0.1 · ℓ`, δ the distance between matched vertices, ℓ the shortest model edge at them. On every near volume of both decks δ/ℓ ≤ 0.025 (arithmetic: edges offset by a measured 3.4e-4 cm, corner segment 0.0194 cm). Confirm 0.1, or give another value. Recommended: 0.1, no absolute floor.
4. **Instancing.** Volumes touched by a set copy are left out of `InstanceMode::Detect` (2,311 + 2,527 on the full deck). `mesh.auto` does not use instancing, so the wedge route loses nothing. Recommended: accept.
5. **Generation failures under `prism`.** A morph or assembly that fails at generation is the run's error under `prism` (a wedge choice is hard). (a) Keep that, with the volume named. (b) Let `prism` demote the volume and rerun its scratch plan. Recommended: (a) for now; no volume of either deck is known to fail, and (b) changes `prism`'s behaviour for every wedge failure.
6. **One target per record.** F16 item 2 says "from a set of faces to a set of faces". The record here is a set of faces to one face; a set-to-set copy over nested partitions is several records, one per coarse face, and no volume of either deck has more than one coarse face. Confirm this reading. Recommended: yes.
