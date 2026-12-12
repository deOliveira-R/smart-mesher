# sm-poly: whole-mesh tet -> polyhedral conversion

## Positioning

Similar to OpenFOAM's `polyDualMesh` and the STAR-CCM+ polyhedral conversion (one cell per
primal vertex, one face per primal edge, tet centroids as dual points, boundary polygons from
fans of boundary triangles), `sm-poly` differs in four ways, giving a dual a transport code and a
ray tracer can use directly:

1. **Features come from the model, not from an angle.** A boundary edge is a feature when its two
   triangles lie on different `TopoFace`s (the `TopoEdge` it lies on comes from the source edge
   table, the model topology or the vertex classes), so curves and corners are preserved
   exactly and a gently curved face is never mistaken for a crease.
2. **Classification is carried, never recomputed.** Every dual vertex, face and cell lies on the
   model entity it came from, so side sets, blocks and `mesh.validate` keep working.
3. **Multi-material aware.** Dual cells are keyed `(vertex, region)`; a vertex on an interface
   gets one cell per volume and the interface polygons of the two cells coincide.
4. **Planar and conservative.** Every emitted face is planar within the default `GeomTol`
   (non-planar polygons are split into planar pieces that both cells share), total volume equals
   the tet volume to rounding, and the output passes `validate` and `validate_geometry`. A
   dual cell that is not star-shaped about its volume centroid (at a reflex interface or
   boundary edge) is split into wedges of tet corners, see "Concave cells". Planar faces give
   ray tracing exact plane tests.

It is an IR -> IR mesh pass (`MeshRead -> MeshBuild`), not a `VolumeScheme`: a scheme sees one
target's patch, never a finished mesh (`sm-scheme-api` DESIGN, "Transforms").

## The dual rule

A *region* is the set of tets with one cell classification (`TopoVolume`). A triangle is
*region-boundary* if the region has exactly one tet on it (a model boundary face or an interface
between two volumes). For every vertex `v` and every region `R` that has a tet at `v` there is one
dual cell `(v, R)`.

Dual points (the vertices of the output):

| point | where | lies on |
|---|---|---|
| tet centroid `c_t` | vertex mean of the tet | the tet's `TopoVolume` |
| boundary-triangle centroid `fc_f` | vertex mean; one per face, shared by the two regions of an interface | the triangle's `TopoFace` |
| edge midpoint `m_e` | of every region-boundary edge | the `TopoFace` if both triangles lie on it, else the feature `TopoEdge` |
| primal vertex `v` | only where a polygon needs it (feature vertices, per-triangle quads) | the vertex's own class |
| hub `h_e` | midpoint of an interior edge, only for a non-planar edge face in `Planar` mode | the region's `TopoVolume` |

Faces of the cell `(v, R)`:

* **Edge face.** Every primal edge `(v, w)` of the region gives exactly one face shared by the
  cells `(v, R)` and `(w, R)`. For an interior edge it is the closed ring of tet centroids around
  the edge; for a region-boundary edge it is the open path
  `fc_in, c_1 .. c_k, fc_out`, closed by `m_e`:

  ```
        interior edge e = (v, w)          boundary edge e = (v, w), surface below
        c_3 ----- c_2                      c_1 ---- c_2 ---- c_3
       /  (axis      \                    /                     \
      c_4   v -> w    c_1                fc_in ......m_e...... fc_out      (on the surface)
       \             /                      (m_e is on the edge, the polygon closes through it)
        c_5 ----- c_6
  ```

  The ring is walked topologically: a right-handed rotation about `v -> w` leaves a tet through
  the face whose outward loop traverses `v -> w`. The walk starts at the lowest tet (closed ring)
  or at the tet entered through a region-boundary face (open path), so the polygon winds
  counterclockwise about `v -> w`, i.e. its normal points from the lower cell to the higher one.
  The geometric check is a `debug_assert`.
* **Boundary face.** The region-boundary triangles around `v` are linked through edges that are
  not *split edges*. A split edge is a boundary edge whose triangles lie on different
  `TopoFace`s, whose class in the source edge table is a `TopoEdge`, or whose two triangle planes
  differ by more than `1e-9` (relative, fixed). Each connected piece is one polygon: the closed
  ring `m_e1, fc_t1, m_e2, ...` inside a smooth patch, or `v, m_e1, fc_t1, ..., m_ek` for a fan
  that ends at feature edges, so curves and corners are kept exactly. A vertex with exactly one
  split edge in a region is a seam or a dangling curve: `PolyError::UnsupportedFeature`.

```
   smooth patch (closed fan)          fan ended by two feature edges
        m1 --- fc1 --- m2                  v ---- m1
       /  \           /  \                 |  fc1  |
     fc6   \   v     /   fc2               |       fc2 ... m_last
       \    \       /    /                  \  feature curve = v-m1, v-m_last
        m6 -- fc5 -- m3                      (v is a vertex of the polygon)
```

### Counts

For a Kuhn block of `n = (a, b, c)` cells per axis (`tet_block`), `s = ab + bc + ca`:

| quantity | formula | `n = 3` |
|---|---|---|
| dual cells | `(a+1)(b+1)(c+1)` | 64 |
| edge faces (= primal edges) | `a(b+1)(c+1) + b(a+1)(c+1) + c(a+1)(b+1) + ab(c+1) + bc(a+1) + ac(b+1) + abc` | 279 |
| boundary polygons | `2[(a-1)(b-1)+(b-1)(c-1)+(a-1)(c-1)] + 2*4(a+b+c-3) + 3*8` | 96 |
| dual points | `6abc + 4s + 6s + 4(a+b+c-3) + 8` | 464 |

where the edge faces are 144 axis edges + 108 face diagonals (one per lattice face) + 27 body
diagonals. Boundary polygons = 24 face-interior vertices x 1 + 24 edge vertices x 2 + 8 corners x 3. Dual
points = 162 tet centroids + 108 boundary-triangle centroids + 162 boundary-edge midpoints + 24
curve vertices + 8 corners, by class 162 `TopoVolume` + 234 `TopoFace` + 60 `TopoEdge` (36
midpoints + 24 vertices) + 8 `TopoVertex`. `Keep` mode has `279 + 96 = 375` faces. Volumes: the
8 interior cells are 1 each, the 24 face-interior boundary cells 1/2 (the Kuhn lattice is
invariant under translation and under point inversion through the box centre).

### Why interior face centroids are not dual points

The full barycentric subdivision also puts a point at the centroid of every interior triangle;
each edge face is then a fan of `2k` planar triangles. That doubles the vertex count and makes
every edge face a triangle fan. Here the edge face is the single polygon through the `k` tet
centroids. It is generally non-planar, so:

* in `Keep` mode it stays one polygon (geometry follows `smartmesh.fan_vertex_mean.v1`), except
  next to a split cell (see "Concave cells");
* in `Planar` mode (the only mode of the op) a polygon whose planarity measure
  (`GeomTol::planarity` metric) exceeds the default is replaced by hub triangles
  `(h_e, p_i, p_{i+1})`. The hub is the edge midpoint (`m_e` itself for an open path), a new mesh
  vertex only then. Both cells of the face use the same triangles, so every cell stays closed and
  total volume is conserved exactly; two cells can then share several faces. A planar polygon
  stays whole, which is why `Planar` has 627 faces on the 3x3x3 block against 375 in `Keep`
  (`375 - 90 + 342`).
* a non-planar boundary fan is split into one quad `v, m_e1, fc_t, m_e2` per triangle (planar,
  since it lies in the triangle).

Hub splitting keeps the vertex set small, keeps most faces whole, and needs no vertex motion
(which would break exact boundary tiling and classification).

## Implementation

`prep.rs` analyses the source once, in parallel, into position-ordered chunks:

1. regions (sorted `TopoVolume` ids), tet corners and centroids;
2. `6T` `(edge, region, tet)` triples sorted into **slots**, one per (edge, region): the faces
   of the dual;
3. per slot: the ring (closed or open), the split flag and feature class of an open path, the
   planarity decision;
4. dual cells `(region, vertex)` sorted, slot -> cell maps;
5. boundary fans per cell (outward triangle loops rotated to start at the vertex, linked
   counterclockwise).

`polydata.rs` numbers the points (tets, boundary triangles ascending, midpoints by sorted vertex
pair, primal vertices, hubs; only used ones) and records faces and cells serially in
`(region, vertex)` order as plain data (`PolyData`): the lower cell of an edge face gets
`Side::Left`, the higher one `Side::Right`; an interface polygon is found again by its canonical
point cycle so the second region reuses the first one's face (the wedges of a split cell follow
their cell in wedge order; `concave.rs` checks the cells and plans the wedges, and `dualize`
rebuilds the `PolyData` until no cell fails, see "Concave cells"). `commit` then feeds the builder
(`add_face`, `add_cell`) after the optional agglomeration pass (`agglom.rs`) has dropped merged
faces and unused points. Cell shapes are inferred by
`finish`: a dual cell with hex topology (all four cells of one tet) comes out as `Hex`; the
block-level element type `POLYHEDRON` belongs to the fem/export layer, not to this crate.
Such fast-path cells (`Tet`: the dual of a vertex with four neighbours; `Hex`, `Wedge`,
`Pyramid`: single-corner wedges) would be rejected by a `POLYHEDRON` block, so with
`PolyOptions::all_polyhedra` (set by `mesh.to_poly`) one face of each is subdivided, in the
neighbour too: a quad along a diagonal, a triangle into three about its centroid (a new point on
the face, so faces stay planar). The triangle is the first face of the tet whose neighbour stays
valid (the extra point shifts the neighbour's vertex mean, which `Starness` uses). Without the
option only single-corner wedges of split cells are broken.

Classification set explicitly: vertices (see table), boundary and interface polygons (their
`TopoFace`), cells (the region). Interior faces are left to `finish`. With an edge table
(`edges`, default: the source has one) the dual edges whose endpoints are both on a model vertex
or edge take the class of their curve end; `finish` derives the rest.

### Determinism

No hash map is iterated. Sorts are total orders on unique keys. Parallel stages write into
per-chunk buffers concatenated in chunk order; reductions use fixed chunks. Output is bit
identical for 1 and N threads (`acc7_determinism`), and the op replays cold without `Diverged`.
The planarity decision of an interface polygon is evaluated on a canonical rotation of the point
cycle, so both regions decide identically.

### Performance (informational, S1)

`tet_block([40,40,40])`, 384 000 tets, release, 4 cores, `lattice::tet_kuhn` source:
`Planar` 0.46 s, `Keep` 0.38 s (68 921 cells, 529 246 / 472 606 faces); 1 thread
(`RAYON_NUM_THREADS=1`) 0.99 s / 0.88 s (noisy shared VM: 0.34-0.46 s seen for the same run).
Peak RSS of the dualization is about 115 MB over the resident source (377 MB peak with the
263 MB source and fixture resident). The serial builder commit is not separated; bulk commit is
W3b. `cargo bench -p sm-poly` times 48k and 384k tets in both modes;
`cargo test --release -p sm-poly --test perf -- --ignored --nocapture` prints the figures above.

## Concave cells (wedge split)

`validate_geometry` requires every cell to be star-shaped about its volume centroid: each fan
side tetrahedron `(apex_f, a, b, g)` is positive. A dual cell at a reflex edge of its region
spans more than 180 degrees around that edge, so its kernel is the narrow wedge between the two
face planes. The Kuhn lattice makes the corner cubes unequal (a vertex on the cube diagonal
belongs to all 6 tets of that cube, other corners to fewer), so when the heavy cube is next to
the missing quadrant the centroid leaves the kernel: `tet_block([4,4,4])` with region 2 =
`{x<2, y>2}` put the region-1 cells 12 and 96 (vertices `(2,2,0)`, `(2,2,4)`) on the wrong side
of the interface kite in `y = 2`. Notches against the other diagonal pass; perturbed meshes
fail at any orientation. It is a property of the dual cell, not a winding or planarity bug.

Repair, after the dual is built (`concave.rs`, `dual.rs`):

1. **Detect.** Every output cell is checked in parallel with the validator's rule (fan rule,
   vertex-mean apex). The finished mesh sorts a cell's faces and rotates loops, which changes
   rounding only, so a side tetrahedron within `1e-12 V` of zero also counts as failing.
2. **Corners.** A failing cell `(v, R)` is rebuilt from the corners of its tets: the region
   `{lambda_v >= lambda_w}` of tet `t` (barycentric). A corner is a convex hexahedron with
   planar quads: three edge kites `(m_vw, fc, c_t, fc')` (in the planes `lambda_v = lambda_w`)
   and three quads `(v, m_vw, fc_f, m_vx)` in the faces of `t`. The corners tile the cell once
   its edge faces are *refined*: each edge face of the cell becomes one kite per ring tet
   (`c_1, fc_12, c_2, ...` with the hub at the edge midpoint), on both cells of the face.
3. **Wedges.** Corners are grouped greedily: seeds by ascending tet, each wedge grown over shared
   faces (candidates by ascending tet, repeated passes) while it stays edge-manifold and
   star-shaped about its own centroid with margin (`side tet > 1e-9 V`). Each wedge is an
   output cell (class `R`); the quads between wedges are new interior faces; boundary and
   interface polygons at `v` become one quad per triangle in every region, so an interface quad
   stays shared. A cell whose corners all fit one wedge is only refined (`wedges` counts it once).
4. **Bent triangles.** Refining bends the dual edge of every interior triangle at `v` through
   the triangle centroid. Every other edge face around such a triangle passes through that
   centroid too (and is hub-split again if that makes it non-planar), so cells stay closed.
5. **Rounds.** The neighbours whose faces bent are checked again; a failing one is split in the
   next round. The failure can cascade along a model edge (10 rounds on a tet-meshed 10x10x6
   brick, with 8 allowed 6 bad cells were left), so the cap is 256. Wedges are valid by
   construction.

Star-shapedness is judged by both rules: about the volume centroid (`validate_geometry`'s side
tetrahedra) and about the mean of the cell's distinct vertices (sm-quality's `Starness`, the
`quality.inverted` criterion). Detection and wedge growth use both, so boundary-corner cells whose
vertex mean sees a face from behind are split too. When any cell is split, `dualize` adds the cell
tag `poly.wedges` (wedge count of the originating dual cell, 0 if unsplit); `poly_stats` /
`mesh.poly_info` read `wedges` and `split_cells` back from it. The conformance warnings of
OpenFOAM `checkMesh -allGeometry` (concave cells by face planes, low interpolation weights) are
intrinsic to the barycentric dual with bent edge faces and are not addressed by the repair.

Faces only subdivide space, so the total volume is unchanged. `DualReport::split_cells` and
`wedges` count the repair; `cells = (vertex, region) pairs + wedges - split_cells - merges`,
which matters to anyone asserting the pair count. Measured on `tet_block([4,4,4])`
(`reflex_interface_edges_are_split_into_valid_wedges`): the unfavourable notches split 2 cells
into 4 wedges (`Keep`: 5 into 7), a single-tet inclusion refines 4 cells without splitting, the
3-concave corner `{x<2,y<2,z>1}` and each octant inclusion at `(2,2,2)` split 2 cells into 4;
perturbed notches (`perturbed_reflex_notches_are_valid`, amplitude 0.3, 4 seeds) split 28 cells
in all. Every case passes `validate` and `validate_geometry(default)`, volume to 1e-12. Inputs
with no failing cell are unchanged (the stage-0 fixtures and all count tests above).

## Op, query and the `ambiguous-mesh` consequence

`mesh.to_poly {mesh, keep_source?: bool = true}` converts a whole all-tet mesh entry into a NEW
entry (role `mesh`), copying `selection`, `plan`, `quanta` and `stale`, and records the
succession `source -> [source, new]` (`source -> [new]` with `keep_source: false`) in the delta.
Refusals (`OpError::Invalid`, no state change): not a 3D mesh, a non-tet cell (this includes a
mesh that is already polyhedral), a `NonConformal`/`PartitionCut` face, a region that is
not edge-manifold (`OpenRing`: the region's tets around an edge form more than one chain, e.g. a
checkerboard where two volumes alternate around an edge, or two tets of one volume touching
only along an edge), an unresolvable feature edge. `OpError::Unsupported`: a vertex with exactly one feature edge.
`mesh.poly_info {mesh}` returns `PolyStats` (faces per cell, vertices per face, planarity,
volumes, boundary area).

With the default `keep_source: true` the volume has **two** mesh entries. `session.export`
without a mesh named then returns the existing `ambiguous-mesh` error (decision 8), and the
`mesh.run` neighbour guard sees the derived mesh. Scripts and exports must name the mesh
(`mesh: pm.mesh[0]`); `keep_source: false` leaves one.

## Comparing with `polyDualMesh` (integration harness)

`polyDualMesh` keys cells by point and has no regions, and it is not the same dual (it also uses
face centres and a feature angle), so only invariants are compared, on the same tet mesh
(`tetbox`, 10x10x6, volume 600):

1. total volume of both duals equals the tet volume within 1e-9;
2. boundary area per patch (sum of boundary faces per set) equal within the chord error, exact
   for planar patches;
3. `checkMesh`: both `Mesh OK.`, ours with zero non-planar faces, face count and skewness only
   reported;
4. cell counts: ours = number of (vertex, volume) pairs (one volume: the point count of the tet
   mesh), `polyDualMesh` = points.

Cell and face counts are reported, never compared exactly. The comparison runs in the
integration harness (`tools/conformance.sh`), which has Docker (`opencfd/openfoam-default:2506`)
and the OpenFOAM exporter; this crate has neither as a dependency.

## Agglomeration (library option, stretch S2)

`PolyOptions::agglomerate = Some(Agglomerate { min_volume_ratio, max_concavity = 0.1,
max_rounds = 4 })`, off by default and not an op argument. Serial greedy matching on the
`PolyData`: cells below `ratio * median` volume (visited by ascending `(volume, index)`) merge
with the same-region neighbour of largest shared face area (ties lowest index; the first
neighbour that passes is taken) when the shared faces form one disc patch (their boundary is one
simple cycle), the merged cell has positive volume and positive side tetrahedra, and its
concavity `max_{f,v} (x_v - apex_f) . n_f / V^(1/3)` is within `max_concavity`. Each cell merges
once per round; the lower cell index survives. Faces are only removed, so every face stays
planar, interface faces and classes survive, and the volume sum is unchanged.

**Measured limit.** In `Planar` mode the unmerged cells already have concavity 0.14 (median) and
0.235 (max) on `tet_block([4,4,4])`, because hub triangles bulge (0.043 / 0.084 in `Keep`). The
default 0.1 therefore merges nothing there; 0.75 or more admits 20 merges at ratio 0.75 (125 ->
105 cells), nothing merges at or below 0.5. The tests pin both facts rather than relaxing the
default.

## Coarse levels: `mesh.agglomerate` (W4-POLY-AGG, ruling D3)

The library option above merges small cells inside `dualize`. The op `mesh.agglomerate` is the
reachable form for CMFD and multigrid: it takes ANY finished 3D mesh (typically the polyhedral
dual), groups its cells, builds a new coarse mesh entry and links the two with a `LevelMap`
(fine -> coarse, with the face map) through `MeshLayer::link` (ACR-LEVELMAP). Code: `agg.rs`
(op, grouping modes), `coarsen.rs` (partition -> coarse mesh, merge gate).

**Modes.** `target {cells}`: greedy pairwise merging (ascending volume, most shared area, ties
lowest id; one merge per group per round) within a model volume until about `cells` remain.
`blocks {size, origin}`: axis-aligned bins of the cell centroids, split into face-connected
parts per volume; a group failing the convex rule is left as single cells. `per_pin {group,
cells_per_group}`: one coarse cell per model volume (`group: volume`) or per lattice position
(`group: lattice`, the D9 region-tag slots of the volume, ring and sector ignored, so a
subdivided pin is one group); above one cell per pin the pin is split by the greedy rule inside
the pin. A pin must be face-connected. A coarse cell takes the class of the volume holding most
of its volume (a pin spans several volumes).

**Gate.** The exact `sm-rt` convex rule (planar outer faces, every vertex inside every outer
face plane within `1e-9 * diam`; same arithmetic as `sm_quality::cell_convexity`) on the union,
checked before every greedy merge and again on the result for every merged cell (`convex:false`
lifts it for `blocks` and one-cell `per_pin`; the coarse mesh must still pass `validate` and
`validate_geometry`). There is no concavity number. The 64-face cap is an eligibility matter,
not a merge gate.

**Coarse faces.** Edge-adjacent coplanar fine faces between the same two groups and the same
model entity merge when their boundary is one simple cycle and the merged polygon stays
star-shaped about its vertex mean after collinear vertices are dropped (else the fine faces stay
separate faces). A vertex is dropped when it is collinear in every coarse face loop that holds it
and is not a model vertex, so a merged face has no hanging vertices and a 2x2x2 block of dual
hexes is a hex template cell again. `per_pin` merges across model entities and gives the merged
face the class with the most area. Edge classes are copied when the source has an edge table.
The face map sends each fine face to the coarse face that carries it (none for a face inside a
group), and `LevelMap::new` checks it against both meshes.

**Measured** (tests/it/agg_op.rs): circumcentric Kuhn `6x6x6` (343 dual cells), `blocks` size 2 from
0.5 gives the hand count 64 cells / 240 faces / 125 vertices, 8 interior cubes of volume 8, all 64
cells convex hexes (min scaled Jacobian 1, max edge ratio 4 from the 0.5 x 2 boxes), volume 216 to
1e-12. A 3 x 3 pin lattice (4 x 4 x 2 hexes per pin, fuel plus moderator volumes) gives 9 coarse
cells with `per_pin lattice` (min scaled Jacobian 1, edge ratio 2) and 36 with `cells_per_group:
4` (2 x 2 x 2 cubes).

**Limits.** No size field yet (`blocks` is a uniform one). Cell sets and tags of the fine mesh
are not carried to the coarse mesh. With `keep_source: false` no link is recorded (a map needs
both meshes). Hex and face geometry of the fine mesh are used as they are: smoothing either mesh
later keeps the map valid (it checks connectivity) but a fine cell may leave its parent.

## Risks

**Reflex edges (resolved by the wedge split).** Formerly open: dual cells at a reflex interface
edge failed `GeomSideTet` (cells 12, 96 of the `{x<2,y>2}` notch; also `{x>2,y<2}`,
`{y<2,z>2}`, the 3-concave corner, a single-tet inclusion and, in `Keep`, an enclosed cube).
All pass now, see "Concave cells". Residual risks: (1) a wedge is accepted with a relative
margin of 1e-9 against a validator that uses a different origin, so a near-degenerate corner
(a sliver tet at the vertex) could in principle still fail; a lone corner is convex, so this
needs a degenerate tet; (2) the repair stops after 256 rounds; neither was observed. The tolerance
was not loosened (decision 12).

## Measurements (W4-POLY-MEASURE)

`PolyStats` (`mesh.poly_info`) gained: `convex_cells`, `fast_path_cells`, `over_cap_cells`, `convex_over_cap_cells`, `max_cell_convexity` (from `sm-quality`'s convexity rule, planarity tolerance `RT_PLANARITY_TOL = 1e-9` as in `sm-rt`), `multi_face_pairs` and `hub_split_share` (the share of interior faces that belong to a pair of cells sharing more than one face; hub triangles always do), and, for an all-tet mesh only, `dual_eligibility`. All have `serde(default)`; `dual_eligibility` is omitted when absent.

`dual_eligibility(mesh)` (`src/measure.rs`) counts, with exact predicates and without constructing a circumcentre: interior faces that are not locally Delaunay (`insphere` of the far vertex of one tet in the circumsphere of the other, cospherical accepted), and tets whose circumcentre lies strictly outside across one of their own faces that is a boundary face or faces another region. The second test uses the sign of `N = |B|^2 (C x D).n + |C|^2 (D x B).n + |D|^2 |n|^2` in expansion arithmetic (`B, C, D` the edge vectors from one face vertex, `n = B x C`): `N < 0` iff the circumcentre is on the other side of the face from the opposite vertex. A circumcentre that leaves through a facet of another tet is not seen, so the outside-circumcentre count is a lower bound, not exact. The counts are sums over fixed chunks.

Numbers and the pin list: `W4_POLY_MEASURE.md`.

## Circumcentric (Voronoi) dual (W4-POLY-VORO)

`mesh.to_poly {dual: "circumcentric"}` / `PolyOptions::with_dual(DualPoints::Circumcentric)`. Opt-in; the default (`"barycentric"`) is omitted from the op params and from the serialized options, so no existing hash moves.

**Construction.** The topology machinery (ring walk, slots, boundary fans, classification) is unchanged. Tet centroids become tet circumcentres, boundary-triangle centroids become triangle circumcentres (in the triangle's plane), edge midpoints stay. Every point of an edge face is then equidistant from the edge's two endpoints, so the face lies in their bisector plane: no hub triangles (`hub_split_faces = 0`), one face per neighbour pair, planar and exactly orthogonal on Delaunay input. Boundary fans still fall back to one quad per triangle where the surface is curved (as in `Planar`).

**Exact welding (`src/circum.rs`).** No tolerance. Two tets of one region sharing a face are one group when `insphere` of the far vertex is exactly 0; a boundary triangle is welded with an edge midpoint when it has an exact right angle opposite that edge (expansion dot product), and with an adjacent tet when that tet's circumcentre is exactly in the triangle's plane (`circumcentre_side == 0`). The anchor of a group (midpoint over triangle over tet, then lowest id) supplies the coordinates, so welded points are bit-identical. After welding, loops lose consecutive repeated points; a loop left with fewer than three distinct points is dropped (`DualReport::zero_faces`, an interface polygon counted once). A loop that keeps three or more collinear points stays: dropping it would leave its neighbours' edges unmatched. `welded_points` counts used virtual points merged into another. On `tet_block([a,b,c])` the hand values are `5abc + 4(ab+bc+ca)` welded points and `ab(c+1) + bc(a+1) + ac(b+1) + abc` zero faces (face diagonals and body diagonals), pinned by `tests/voro.rs`; the dual is the `(a+1)(b+1)(c+1)` cube lattice, interior cells exactly 1, face/edge/corner cells 1/2, 1/4, 1/8.

**Strict gate.** Before anything is built, `dual_eligibility`'s two exact counts must be zero, else `PolyError::NotOrthogonalDual { non_delaunay_faces, outside_circumcentres, first_at }` (op: `OpError::Failed`, state unchanged). The outside count is a lower bound (a circumcentre that leaves through another tet's boundary facet is not seen), so the result is also checked by the existing star-shape test and a failing cell is refused with `UnrepairedCell`. There is no non-strict mode and no wedge repair: the repair rebuilds a cell from centroid kites, which would not be conformal with neighbours whose faces run through circumcentres (the circumcentric analogue is VORO-CLIP). A flat tet (exact `orient3d` zero) has no circumcentre: `DegenerateTet`. The L-shape (a Kuhn lattice with a reflex edge) passes the gate; W4 refused it at the reflex edge with `UnrepairedCell` (3 cells), W5 OR-am builds it (next paragraph).

**Reflex and wall cells (W5-DUAL-WALL, OR-am).** The refusals after CONFORM `protect` have four causes, found on two setups. The *real* one (`tests/it/dual_wall.rs`, data in `tests/data/lprism_h*.txt`) is the L-prism the way users and CONFORM-B build it: `brick(2,2,1)` minus `brick(1,1,1)` moved by `(0.5,0.5,0)`, `mesh.size h`, `trimesh` faces, `tetmesh {delaunay: "protect"}`, `mesh.run` with `conform {protect: true}`. Its walls are unstructured. Before the fix the validator rejects, at `h = 0.3` (1013 tets, 284 cells) 32 cells (4 reflex-edge, 4 wall-edge, 24 wall-face; `classify_dual_cells`) and at `h = 0.2` (1747 tets, 446 cells) 45 (2, 10, 33); the tests pin both. The structured one (an L of three unit squares, every facet split `n x n` with alternating diagonals) fails only at the reflex edge (`n + 1` cells), which is why it hid the others.

1. *Wall-midpoint spike* (all the wall-face and wall-edge cells). A wall edge is an open path `c_in .. tet circumcentres .. c_out, midpoint` in the dual. When a boundary triangle is obtuse opposite the edge, both triangle circumcentres lie on the same side of the edge midpoint, so the path runs out to the midpoint and back over itself: the bisector face and both wall caps carry a zero-width spike, and the fan about the vertex mean of those faces has non-positive triangles. `remove_spike_points` drops a wall-class point that is a doubling-back vertex (collinear to a sine of 1e-9) in every loop that holds it; the three faces keep matching edges and no area changes.
2. *Points apart in the last bits* (`h = 0.22`, `h = 0.1`). The exact welding leaves two circumcentres apart that differ by 1e-16, which gives a zero-area triangle or sliver face. `weld_near_points` merges loop neighbours closer than 1e-12 of the bounding box diagonal, keeping the point on the lower-dimensional model entity, and removes the loops that lose their area. This is the one tolerance in the dual and it runs only on the failure path (the default path keeps its exact welding).
3. *L-shaped bisector face* at a reflex edge: the face between two reflex-edge cells has its vertex mean in the missing quadrant. `split_non_star_faces` cuts such a face along internal diagonals (fewest failing halves, then most balanced; no point is added) into pieces that each pass; both cells list all pieces.
4. *Reflex-edge end cell*: the L-shaped cell at the end of the reflex edge can have its volume centroid on the void side of a wall plane (the centroid is `y = +0.003` for a wall at `y = 0`), so every fan triangle of that wall face fails. No face edit changes that; the cell would have to be split into two convex wedges. It is not repaired and is refused (below).

The three passes run in that order on the failure path only (a circumcentric build with a failing cell and the gate on); input that needed none takes the old path byte for byte (`DualReport::{near_welded_points, spike_points, star_split_faces}` are 0). The failing set is then judged by the validator's side-tetrahedron rule alone: a cell that only fails sm-quality's vertex-mean `Starness` (a reflex cell is L-shaped) is accepted and counted as non-convex (W5 OR-e). Measured through the real `mesh.to_poly` (circumcentric): `h = 0.4, 0.35, 0.28, 0.22, 0.2, 0.15, 0.12, 0.1` build; `h = 0.3` is refused (1 cell, class reflex-edge); `h = 0.25` and `0.18` are refused by the strict gate before any cell is built (2 and 1 tets with an outside circumcentre, a CONFORM matter). Built cases: `h = 0.2` gives 446 cells (31 spikes dropped, 1 face cut, volume 3 to 1e-15, tets 3 to 1e-12, 6 non-convex cells, exactly the 6 reflex-edge cells, max non-orthogonality 22.3 deg, planarity 1.4e-14); `h = 0.22` gives 746 cells (1 point welded, 26 spikes, 2 faces cut, 6 non-convex = the reflex-edge cells, 20.3 deg, 3.9e-14). On the structured prism `n = 3, 4, 5` give 956 / 1982 / 3624 tets, 234 / 455 / 792 cells, volume 3 to 1e-15, no cell split, `n + 1` non-convex cells (the reflex ones, max convexity metric 0.77 / 0.72 / 0.76), all other cells convex.

A mesh whose failing cells remain after the passes is refused with a typed error. `PolyError::UnrepairedCell { vertex, class, by_class, region, at, count }` names the first cell's node, its `DualCellClass` (interior, wall-face, wall-edge, wall-corner, reflex-edge: the planes of the wall faces at the node within 5 degrees, an end of a `reflex_wall_edges` edge first) and the failing cells by class. `PolyError::SliverTet { cell, quality, at, count }` names the worst tet (`|volume| / longest_edge^3 < 1e-8`) touching a failing cell, because remeshing, not repair, is the fix.

**Generator tag.** The circumcentric dual adds three `f64` cell tags `poly.generator.x/.y/.z` (`GENERATOR_TAGS`): the primal vertex whose Voronoi cell the output cell is. With them the `.smsh` reader can recover the generator/neighbour geometry (face = bisector plane of two generators).

**`.smsh` (ruling D2).** The `.smsh` writer computes the geometry cache (`gc_*`, `compute_geometry_cache`) for any mesh with polyhedral cells that carries none; cached volumes and centroids equal `cell_volume_centroid` (what `validate_geometry` evaluates) to 1e-12 relative. Meshes without polyhedra are written exactly as before.

**Triggers for VORO-CLIP and POLY-CONFORM (ruling D1/D10), from `W4_POLY_MEASURE.md`.** On the four real tet meshes the strict gate refuses all (non-Delaunay interior faces 4.9 to 7.6 percent, outside circumcentres 0.07 to 8 percent of tets). Non-Delaunay faces dominate on `polydual` (442 faces against 3 tets) and `w3a_poly` (1504 against 51): the POLY-CONFORM trigger (refusals dominated by non-Delaunay interior faces) fires. On the enclosed pin both are material (102 faces, 59 tets = 8 percent): the VORO-CLIP trigger (outside circumcentres) fires there. Both stay unbuilt; the choice and the scope go to the orchestrator.

**Finding (a1 review): `mesh.to_poly` on the sm-diag rig cylinder.** The refusal 'cannot resolve the feature edge between faces TopoFace#1 and TopoFace#2' is correct and the defect is in the rig, not sm-poly. `cylinder_rig` models a cylinder (`CreateCylinder`; `sm_topo_api::fixtures::cylinder`: TopoFace#1 = bottom cap, #2 = top cap, #3 = lateral; the caps share no edge). Its mesh comes from `InsertCylinderMesh`, which classifies through `sm_testkit::meshes::build_mesh`; that numbers one TopoFace per boundary plane group, so a 12-gon tet prism lands on TopoFace#1..#14. Those ids do not match the model, and the `TopologyResolver` looks for an edge between model faces #1 and #2 (the two caps), finds none and refuses (`AmbiguousEdge`). The fix belongs in the sm-diag test rig: classify the cylinder mesh on the fixture's 3 faces and 3 edges, or use a `Pair` resolver as `volume.rs` already does (the current workaround). Nothing to change in sm-poly.

**Acceptance 8 on the BCC patch (a1 review request).** Not possible: `sm-rt` refuses to build on the ungated BCC dual with `mesh.degenerate_face` (144 zero-area faces). The boundary-pyramid circumcentres are h/4 outside the box, so the hexagonal faces next to the boundary fold about the box plane (e.g. y = 0.5 face with z = -0.25 and z = 0 vertices) and have a zero area vector, even though cell volumes are positive and sum to the box volume. Kuhn stays the substitute for the fast-path and track-length check (`tests/voro_rt.rs`); the interior truncated octahedra are verified geometrically in `tests/voro_patch.rs`, and `bcc_ungated_dual_is_refused_by_sm_rt_for_degenerate_boundary_faces` pins the refusal. Real duals therefore need the strict gate (orthogonal boundary) before `sm-rt` can use them.

**Follow-ups after the a2 review (W4-POLY-MIXED step).** (1) The circumcentric output is validated after the build (`validate_geometry`, default tolerances) and an invalid mesh is refused with `PolyError::InvalidOutput` (op: `Failed`), because the strict gate counts outside circumcentres as a lower bound and does not look at obtuse boundary triangles, so folded or zero-area faces like those of the BCC boundary can pass it; the allocator is untouched on refusal (`with_gate_off_circumcentric` exercises it). (2) With `agglomerate`, a merged cell is no longer the bisector cell of one generator, so the generator tags are skipped when `merges > 0`. (3) Acceptance 2 now also asserts the ungated total volume `n^3`; acceptance 3 is a seeded proptest (`sm_testkit::strategies::config`) asserting the total volume equals the tet volume. **Deviation:** to 1e-8, not 1e-12: the circumcentres of the sliver tets of a random Delaunay set amplify rounding (observed up to 1e-9), and the deep-cell count threshold is 10 for the varying seeds. (4) Acceptance 8, fast-path half on BCC: the interior truncated octahedra of the ungated dual, rebuilt as a mesh of their own, take the `sm-rt` fast path (`bcc_interior_truncated_octahedra_take_the_fast_path`); the whole-patch refusal stays pinned.

**Test hook.** `with_ungated_circumcentric` (feature `test-hooks`, doc-hidden) disables the gate and the `UnrepairedCell` refusal on the calling thread, so the interior cells of patches whose boundary is not orthogonal (a BCC block, whose boundary-pyramid circumcentres are h/4 outside; Delaunay of random points) can be inspected. On the BCC patch the interior cells are truncated octahedra: 14 faces (6 squares, 8 hexagons), volume `h^3/2` to 1e-12, every face in the bisector plane of its two generators, every cell fast-path eligible.

## Mixed meshes (W4-POLY-MIXED, ruling D1)

`dualize` (and so `mesh.to_poly`) accepts a mesh with tets and other cells (hexes, wedges, pyramids, polyhedra). The tet region is dualized, every non-tet cell is kept as a polyhedron, and each transition triangle (a face between a tet and a non-tet cell) is cut into its dual sub-faces. This is the sub-face cut only, not a general conformize.

- **Route.** `mixed::split` copies the tets into a tet-only sub-mesh in which the transition triangles are boundary faces, so the unchanged all-tet machinery (rings, slots, fans) runs on it. A transition face classified on a volume (dimension 3, as inside one volume) is given one synthetic model face in the sub-mesh and `Prep` reads its true class from `inner`; against a model face it makes the edge midpoint lie on that face. The vertices of transition triangles are forced to emit one kite `(vertex, mid, centroid, mid)` per triangle. `mixed::stitch` then appends the non-tet cells: each takes the three kites in place of the triangle (as the right side of the dual cell's face), and every other face of a non-tet cell that holds a transition edge gains that edge's midpoint as a collinear vertex, so all faces stay shared. Faces between two non-tet cells are copied once.
- **Cell order.** Dual cells first (as for all-tet), then the non-tet cells in source order. Unchanged non-tet cells keep their inferred shape (a hex stays a hex); a cell that touches a transition becomes a `Polyhedron`.
- **Volume.** The kites tile the triangle exactly and non-tet cells keep their geometry, so the total equals the source's; the transition is a pure face cut.
- **Edges.** A source edge table is carried to the sub-mesh and to the non-tet face edges. Without a table, feature edges of non-tet faces between two model faces get their curve from the resolver.
- **Refused** (typed `PolyError::Mixed`): the circumcentric dual (its faces run through circumcentres), agglomeration, a tet next to a non-triangular face. A mesh with no tets stays `NotTet`. The all-tet path is unchanged (state hashes pinned in `tests/mixed.rs`, taken at 212689e).
- **Limits.** An edge whose tets form several separate groups around it (tet, hex, tet, hex) is not edge-manifold for the tet region and is refused as `OpenRing`-class errors by the sub-mesh analysis, or yields an invalid mesh the builder refuses.
- **Report.** `DualReport::kept_cells` counts the non-tet cells.

## Known gaps (W3b)

Circumcentric duals on non-Delaunay meshes (VORO-CLIP / CONFORM triggers above), vertex-moving
planarization, projection of boundary dual points onto the CAD surface (curved bodies deviate by
the chord error), seam edges and a vertex with one split edge, a bulk builder
commit, concavity repair beyond the agglomeration guard (wedges are star-shaped, not
near-convex), merging the per-tet kites of a split cell's faces back into polygons, a persistent (state) mark that the poly
mesh is derived from its source (the delta records the succession only; see the report).
