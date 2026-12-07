# W5 scout: transport meshes (circumcentric gate, convex orthogonal cells, volume-matched tessellation)

Scope: E1 theme "Better transport meshes" (W5). Measurements and numbers only; **it decides nothing**. Ruling E2 (CONFORM before
VORO-CLIP, circumcentric stays opt-in, `CONVEX_CHECK_MAX` unchanged) is taken as given and not reopened.

## Provenance (read first)

- Code: `673fd1b` (main after W4-INT), release `smesh` built from the worktree. The tet pipeline reproduces the pinned milestone hash
  (`h_tet` `7a49f60f...` = `tools/w4_poly.smesh` pin Q8), so the milestone mesh below is the shipped one.
- The milestone numbers differ from the ones quoted in `backlog-w5.md` / `w4-report.md` section 6 (58264 faces, 5891 non-Delaunay, 5602 outside)
  because those were measured **before** the curvature sizing of OR-j. At `673fd1b` the milestone tet mesh is **57145 tets, 10160 nodes,
  113300 interior faces, 9056 non-Delaunay (8.0%), 8833 tets (15.5%) with an outside circumcentre** (exact, from `mesh.poly_info`). This is the re-measure the W4 report asked for.
- The four refcorpus rows are the `int/measure.md` recipe (`model.import_step`, `mesh.size`, `mesh.auto tet`) re-meshed at `673fd1b`; they are not
  the `measure.md` meshes (pin 0.1: 44506 tets here, 44573 there; cladded pin 64242 vs 64272; spacer 0.3: 51775 vs 51945; can 0.5 identical at 60147).
  Sizes: pin 0.1, cladded pin 0.1, assembly can 0.5, grid spacer 0.3. "pin deck" below is the OpenMC `pin` fixture through `tools/w4_poly.smesh`
  (volumes: Volume#2 water, #5 fuel, #6 clad, #7 void gap).
- Delaunay is Qhull (scipy 1.x, float, default options), not exact. Cross-check of my float re-implementation of the sm gate on the source meshes:
  outside circumcentres match sm exactly on all five (8833, 22, 808, 927, 19); non-Delaunay faces agree to a tolerance band
  (pin deck 9025 vs exact 9056; the 31 are faces within a relative 1e-12 of cospherical; the other four meshes: 3859, 5722, 4736, 4736 float vs 3859, 5732, 4736, 4738 exact). Many nodes are cocircular
  (circle seams), so the Delaunay of these node sets is not unique; Qhull picks one. Tets with volume below 1e-9 h^3 are dropped as flat (119 / 7476 / 10851 / 200 / 184
  on pin deck / pin / cladded pin / can / spacer).
- Domain restriction: a Delaunay tet is kept when its centroid lies in the source mesh (point location in the source tets). "Region" of a Delaunay tet = region of that centroid.
- Scripts, logs and JSON: `/private/tmp/claude-501/s/606246766085/scratchpad/w5-scout-transport-*` (`delaunay_scout.py`, `reflex.py`, `tessvol.py`, per-mesh logs) and `.../w5/` (meshes as `.vtu`, run scripts).

## Question 1: if every interior face were Delaunay, how many circumcentric refusals remain?

### Method

For each tet mesh: take its node set, build the Delaunay tetrahedralisation, keep the tets inside the source domain, and count with the same two criteria as
the gate (`crates/sm-poly/src/measure.rs`): non-Delaunay interior faces, and tets whose circumcentre lies across a *walled* face (domain boundary or region interface) of the tet.
Because the gate's outside test only looks at the tet's own walls (a lower bound, per `dual_eligibility` docs), I also count the stronger geometric test: circumcentre outside the domain,
and circumcentre inside the domain but in another region. Also: are the source's wall triangles (boundary plus interface triangles) faces of the Delaunay (boundary conformity), are
they Gabriel (no other node strictly inside the triangle's smallest circumsphere, which guarantees presence in the Delaunay), and how many tets sit on a wall.

### Results

| mesh | nodes | source tets | source non-Del faces / interior | source outside cc (tets) | Delaunay non-Del faces | wall triangles missing in Delaunay | wall edges missing | wall triangles Gabriel-encroached | wall nodes / nodes |
|---|---|---|---|---|---|---|---|---|---|
| pin deck (`w4_poly`, 4 regions) | 10160 | 57145 | 9056 / 113300 (8.0%) | 8833 (15.5%) | 0 | **4010 / 11910 (33.7%)** | 2126 / 17757 (12.0%) | 8289 / 11910 (69.6%) | 5849 (57.6%) |
| cladded pin 0.1 (2 regions) | 17250 | 64242 | 5732 / 115788 (4.9%) | 808 (1.3%) | 0 | **10614 / 25392 (41.8%)** | 7861 / 38088 (20.6%) | 12286 / 25392 (48.4%) | 12702 (73.6%) |
| pin 0.1 (1 volume) | 9909 | 44506 | 3859 / 84424 (4.6%) | 22 (0.05%) | 0 | 0 / 9176 | 0 / 13764 | 22 / 9176 (0.24%) | 4590 (46.3%) |
| assembly can 0.5 (1 volume) | 20426 | 60147 | 4736 / 99883 (4.7%) | 927 (1.5%) | 0 | 0 / 40822 | 0 / 61233 | 946 / 40822 (2.3%) | 20411 (99.9%) |
| grid spacer 0.3 (1 volume) | 12064 | 51775 | 4738 / 97053 (4.9%) | 19 (0.04%) | 0 | 0 / 12994 | 0 / 19491 | 19 / 12994 (0.15%) | 6481 (53.7%) |

The Delaunay of the same nodes has 0 non-Delaunay faces everywhere (tolerance 1e-9; the Delaunay itself, so this is a check of the construction, not a finding).

Circumcentre refusals that remain **on the Delaunay tets**:

| mesh | Delaunay tets kept | Delaunay conforms to the walls? | tets with outside circumcentre (gate walled-face test) | union incl. circumcentre outside domain or in another region | of those, tets with a wall face | poor tets in the set (R / shortest edge > 2) |
|---|---|---|---|---|---|---|
| pin 0.1 | 46109 | yes (0 missing; kept volume = domain volume to 1e-16) | 22 | **22 (0.048%)** | 22 of 22 | 0 |
| grid spacer 0.3 | 53851 | yes (kept volume = domain) | 19 | **19 (0.035%)** | 19 of 19 | 0 |
| assembly can 0.5 | 62812 | yes (0 missing; kept volume = domain to 1e-16) | 958 | **961 (1.53%)** | 958 of 961 | 0 |
| pin deck | 61259 | **no** (33.7% of wall triangles absent, 20.2% of tets straddle a region interface or wall) | 6566 | 8096 (13.2%): 786 outside the domain, 6276 inside but in another region | 7668 of 8096 | 881 of 8096 (1886 poor tets in total) |
| cladded pin | 84879 | **no** (41.8% absent, 23.6% of tets straddle; kept volume is 1.018 x the domain) | 763 | 800 (0.94%) | 787 of 800 | 71 of 800 |

Reading, in two units. In *meshes*: 5 of 5 are **still refused** after a perfect Delaunay restoration of the interior. In *tets*: 0.04% to 1.5% of tets on the three single-volume meshes, and
13% on the pin deck (that last number is a count on a non-conforming tetrahedralisation: it is not "refusals remaining" of a valid mesh; the finding there is the missing and encroached counts).
For the cladded pin the circumcentre rows are of the same kind and should be read the same way. I did not diagnose why its kept volume is 1.8% above the domain beyond the missing walls (10614 absent triangles); treat its circumcentre counts as indicative.

Findings from the table:

1. **On meshes whose Delaunay conforms (single volume), the remaining refusals are the boundary tets and nothing else, and they track the Gabriel-encroached wall triangles
   one to one**: 22 vs 22, 19 vs 19, 961 vs 946 (can). So protection of encroached boundary triangles (split them until none is encroached) is the repair, and it touches 0.15% to 2.3% of the wall triangles.
2. **On multi-region meshes the Delaunay does not conform.** 34% to 42% of the wall triangles, and 12% to 21% of the wall edges, are not Delaunay faces/edges; 48% to 70% of the wall triangles are encroached.
   The cause is geometric: the pin deck's void gap is 0.02 thick while its cylinder facets are 0.09 to 0.17 long (6+30 intervals on 0.4..0.46 circles with curvature sizing), so
   the diametral ball of an interface triangle contains nodes of the neighbouring interface. Protection by Gabriel balls would need interface facets of about gap size. **Estimate, not measured:** edge 0.1 -> 0.02
   is a factor of about (0.1/0.02)^2 = 25 in wall nodes on the cylinders. Whether this is acceptable is the central cost question of CONFORM on multi-region transport meshes.
3. **Non-Delaunay faces are not removed by the optimizer knob alone.** The pin deck with `tetmesh params {optimize: 0}`: 59737 tets, 5114 non-Delaunay faces of 118484 (4.3%), 9922 outside (16.6%);
   `optimize: 1`: 9558 / 113344 (8.4%), 9465 outside; `radius_edge: 1.2`: 9246 / 115440 (8.0%), 8867 outside (default optimize 2: 9056, 8833). So 4.3% of faces are non-Delaunay before any optimization (boundary recovery, Steiner removal, relocation:
   `crates/sm-scheme-tet/src/pipeline.rs` 375-401) and the quality optimization adds about the same again. CONFORM needs an explicit Delaunay-restoration pass or a quality-floor-aware flip policy, not a flag flip.
4. **The wall nodes are most of the mesh.** 46% to 100% of the nodes lie on a wall (can: 20411 of 20426; the part is a thin shell at size 0.5). The cells of those nodes are the boundary-closed cells of the dual (the strict dual
   closes them with the circumcentres of boundary triangles). Interior nodes whose Voronoi cell is entirely unclipped, with every incident circumcentre valid: 29% (pin deck), 54% (pin), 15% (cladded pin), 0 (can), 46% (spacer)
   of the nodes, which is 41%, 81%, 42%, 0 and 67% of the volume; these cells have 14.9 to 16.3 faces on average (max 24), far below `CONVEX_CHECK_MAX = 64`, and are convex and exactly orthogonal by construction.

### Convexity is a separate requirement (reflex region edges)

Passing the gate does not give convex cells at region boundaries: a cell next to a reflex edge of its region is non-convex whatever the construction. `crates/sm-poly/tests/voro.rs::acc6_lshape_passes_the_gate_and_is_refused_at_the_reflex_edge`
pins this, and `drafts/poly.md` says VORO-CLIP is convex only where the region is locally convex. Count of wall (edge, region) pairs whose interior dihedral angle in that region exceeds a threshold
(source tets, angle sum of the region's tets around each boundary edge; a triangulated curved surface alternates slightly convex and slightly reflex edges, so the weak ones are mostly that):

| mesh | wall (edge, region) pairs | interior angle > 180.001 | > 181 deg | > 185 deg | max |
|---|---|---|---|---|---|
| pin deck | 32760 | 14785 (45%) | 12873 (39%) | **6408 (19.6%)** | 202 deg |
| cladded pin | 38088 | 15855 (42%) | 13556 (36%) | **5270 (13.8%)** | 270 deg |
| pin 0.1 | 13764 | 4104 (30%) | 3217 (23%) | 115 (0.8%) | 188 deg |
| grid spacer | 19491 | 956 (4.9%) | 943 | 882 (4.5%) | 208 deg |
| assembly can | 61233 | 160 | 160 | 160 (0.26%) | 270 deg (true concave corners) |

So for round fuel/clad/void interfaces about one wall edge in five is a 185 deg fold or worse (36-interval circles: 10 deg per facet) and every cell touching one is non-convex under any
dual of these nodes that puts cell faces on the interface. This is **not** measured as "cells made non-convex"; it is the number of wall edges that make them so.

### What is needed for convex, orthogonal polyhedra

1. **Delaunay alone (CONFORM interior restoration): necessary, not sufficient.** It removes 4.4% to 8.0% non-Delaunay faces (measured), but after it all 5 meshes are still refused (22 to 961 tets on
   conforming single-volume meshes; 13% on the pin deck's non-conforming Delaunay), and the Delaunay of the node set does not respect interfaces on 2 of the 2 multi-region meshes.
2. **Delaunay plus boundary protection (Gabriel conforming Delaunay, as `poly.md` CONFORM already scopes it): sufficient to pass the strict gate on single-volume meshes** (the refusal set equals the encroached
   set, 0.15% to 2.3% of wall triangles). On thin-gap multi-region meshes protection needs wall facets at gap scale (about 25x nodes on the cylinders, an estimate above). Exact orthogonality of the boundary-closed cells follows from the strict dual on the protected mesh.
3. **Clipping (VORO-CLIP) is not a substitute for protection.** The restricted Voronoi of the nodes is valid on any tet mesh but is orthogonal to the Delaunay edges, not to the mesh's own edges: with 4.4% to 8.0% non-Delaunay faces
   and 12% to 21% of wall edges absent from the Delaunay, the clipped diagram's adjacency differs from the tet adjacency, and on the pin deck 20% of Delaunay tets straddle an interface so many cells would be cut by one. Where VORO-CLIP is needed anyway: cells at reflex region edges (above), which are non-convex by any construction; there the choice is the exact-fan slow path in `sm-rt`, or a construction that puts mirrored node pairs on both sides of each interface facet so that the facet plane is itself a bisector and the region's reflex corner is covered by more than one convex cell (VoroCrust style, cited in `poly.md`; this last step is a design inference, not something measured here).
4. **RVD (free generators) and power diagrams are not needed for the measured failures.** The interior failures are 4% to 8% of faces and are repaired by flips (restoration); the boundary failures are not about weights. Power diagrams
   extend the strict dual to regular (not Delaunay) triangulations; they would only pay if CONFORM's quality-floor flips cannot be reverted. Keep POWER and RVD at W6+.

Recommended order for W5 (a measurement-backed reading, not a decision): CONFORM = interior Delaunay restoration option plus Gabriel boundary protection on single-volume meshes first; measure the pin deck at gap-scale facets separately; do not start VORO-CLIP before
those numbers; for round multi-material pins keep the hex/polar route (Question 2) as the convex transport mesh.

## Question 2: convex, orthogonal polyhedral meshes available today, and their quality

Quality by `mesh.quality {profile: "openfoam"}`; "non-orthogonality" is the OpenFOAM `checkMesh` angle between the face normal and the cell-centre line, degrees. Convexity from `mesh.poly_info` (`convex_cells`, `fast_path_cells`).

| mesh | cells (shapes) | convex / fast path | faces per cell | non-orthogonality mean / max | skewness max | verdict |
|---|---|---|---|---|---|---|
| `w4_pin_ogrid` (3x3 pin lattice, hex_only, ogrid n = 16, **after VOLFIT**) | 2160 hex | 100% | 6 | 5.26 / 28.0 deg | 0.516 | pass, 0 warn, 0 fail |
| `w4_pin_enclosed_hex` (**after VOLFIT**) | 400 hex | 100% | 6 | 5.13 / 28.0 deg | 0.516 | pass |
| `w3c_pin` (through pin) | 648 hex | 100% | 6 | 2.17 / 8.9 deg | 0.695 | pass |
| polar pin lattice: `ogrid` `mode: "polar"` on the 9 fuel discs, annuli by the default ogrid (**before VOLFIT**) | 1755: 1728 hex + 27 polyhedra (16-gon prisms) | **100%** (`convex_cells` 1755, `max_cell_convexity` 8.9e-15, planarity 3.6e-15) | 6 to 18 (mean 6.18) | 4.31 / 28.0 deg | 0.516 | pass |
| circumcentric dual, analytic Kuhn block / BCC lattice only (`crates/sm-poly/tests/voro.rs`, `shapes.rs`) | cube lattice; truncated octahedra | convex, planarity < 1e-14 | 6; 14 | 0 by construction (equidistance 1e-12) | - | passes only analytic fixtures; L-shape refused at the reflex edge |
| barycentric dual of the pin deck tet mesh (default `mesh.to_poly`) | 16320 polyhedra | **309 (1.9%)**; 1931 cells over 64 faces; 95.6% hub-split | mean 45.9, max 111 | **27.0 / 89.07 deg** (6078 faces fail the profile) | max 4.40 | **fail** (also 814 concave faces) |
| the pin deck tet mesh itself | 57145 tets | tets | 4 | 23.5 / 83.7 deg (262 fail) | 0.735 | fail |

Notes. (a) All-hex and polar meshes are convex by construction and are the only convex transport meshes of real geometry today; they are not exactly orthogonal. The 28.005 deg maximum of the polar run belongs to
the moderator annulus blocks (worst cells in `Volume#17` to `#20`, `ogrid_annulus_quad`), not to a fuel disc, and is the same 28.005 as in the ogrid and enclosed-hex rows (same annulus kernel); the VOLFIT state differs between rows (polar was run before VOLFIT), so means are not strictly comparable, the maximum is. I did not
measure per-disc orthogonality of the polar fuel cells separately. (b) `w3c_pin` is the older non-ogrid hex pin. (c) `w4_regions` was not run (the 117-region split changes labels, not geometry). (d) The barycentric dual's `max_nonplanarity` is 2.1e-14 (planar by the hub-split rule) but its cells are not convex; `sm-rt` takes them through the exact fan-walk path.
(e) Sweeps of box-shaped bodies give exact 0 deg (the `min` of every hex row is 0.0, from the brick and moderator-slab cells).

## Question 3: volume-matched tessellation (ruling D4 option c) state, and what `sm-tess` would need

### State today

- **VOLFIT (D4 option b) exists**: `mesh.preserve_volume` (`crates/sm-mesher/src/volfit.rs`) moves circle nodes to the equal-area radius and makes every swept (hex) round region exact to 1e-12. It **refuses meshes that are not a sweep of the circle**: node of a cylinder face "is not in a column of a node of its circle" (`volfit.rs:383`), so it does not apply to tets. `mesh.volume_check` (VOLDIAG) reports the deficit on any mesh.
- **Tet route, pin deck at `673fd1b`** (`mesh.volume_check`, model minus mesh): fuel 2.01062 vs 1.99578 mesh (**-0.74%**), clad 0.44234 vs 0.44038 (-0.44%), void gap 0.20609 vs 0.20652 (+0.21%), water 3.69136 vs 3.70772 (+0.44%); total exact to 8e-17. The error moves volume between neighbours, so a material-wise (not total) match is the question.
- **`sm-tess` today** is a display tessellator: `f32` positions, `u32` indices, `chord_tol` / `angle_tol` / `max_edge`, boundary-only sampling for non-grid curved faces (flagged `boundary_only`), inscribed (always inside) for circles. Only `sm-server` (the `view.tessellate` query) and `sm-rt-bench` depend on it
  (`Cargo.toml` grep): it is **off the meshing path**; the tet mesher (`sm-scheme-tri` / `sm-scheme-tet`) builds its own surface triangulation. Measured enclosed volume of the fuel cylinder (`view.tessellate`, positions read back, divergence sum from the axis point):

| `chord_tol` | triangles | volume | exact `pi r^2 h` | relative |
|---|---|---|---|---|
| default (0.00415) | 88 | 1.98559 | 2.01062 | **-1.24%** |
| 0.001 | 180 | 2.00435 | 2.01062 | -0.31% |
| 0.0025 | 112 | 1.99487 | 2.01062 | -0.78% |
| 0.01 | 84 | 1.98313 | 2.01062 | -1.37% |

The tessellation deficit at `chord_tol 0.0025` (-0.78%) is the same as the tet route's fuel deficit (-0.74%, with curvature sizing `tol 0.0025`). Both are the inscribed-polygon error.

### What a volume-matched tessellation needs

1. **A volume target per region from the model**: `TopologyView::volume_moments` (analytic, already used by `mesh.volume_check`). Exists.
2. **A surface-mesh volume functional and a shared-node adjustment**: for each region the divergence-theorem volume of its closed shell, and node offsets along the surface normal (or radial for circles) so every region's volume equals its target, with nodes shared by two regions moving once (what VOLFIT does for circles in closed form: `r' = r sqrt((2 pi / n) / sin(2 pi / n))`). For coaxial cylinders the system is triangular (inside out, one scalar per cylinder);
   for general B-rep faces it is a sparse system (one offset field per surface, Newton on the region volumes). Not built.
3. **Precision**: `sm-tess` outputs `f32`. A match to 1e-12 (VOLFIT's standard) is impossible in `f32` positions (about 1e-7 relative). Option (c) as written ("in `sm-tess`") therefore only yields a **display/ray-tracer-grade** match; a mesh-grade match needs an `f64` surface path
   in the mesher (where the nodes are made), which means the work belongs next to `sm-scheme-tri`/`sm-mesher` (an opt-in op that extends `mesh.preserve_volume` to tet and tri surface meshes), with `sm-tess` at best calling the same `f64` routine for the display. This is a **crate-placement question for the orchestrator**, not an implementation detail.
4. **Validity**: no inverted cell after the move (the VOLFIT guard), bounded shift (VOLFIT: 1.3% of the radius at 16 nodes per circle; for the pin deck's 6+30 intervals the equal-area scale is f = sqrt((2 pi/n) / sin(2 pi/n)) about 1.0025 at a uniform n = 36, so about 0.25% of the radius), and the sagitta bound
   no longer holds (nodes leave the B-rep, as with VOLFIT; conformity is kept because interface nodes are shared).
5. **Faces that are not parameter rectangles** (`boundary_only` in `sm-tess`) have uncontrolled interior chord error, so a volume match there needs interior sampling first; this limits option (c) to grid faces (plane, cylinder, cone, sphere, torus, revolved/ruled) until that is done.
6. **Where the user needs it**: a tet transport mesh of the pin deck (error 0.2% to 0.7% per region, not from the nodes' count but from the chord error of a 36-interval circle), and DAGMC/`.smrt` surfaces. Hex pins are already exact after VOLFIT.

Prerequisite check for E1: none of the Question 1 or 2 items depends on option (c). Option (c) is an item of "Better transport meshes" on its own (tet routes only).

## Reproduction

```
smesh --memory run <script>        # scripts: tools/w4_poly.smesh truncated before the dual + mesh.poly_info + session.export("tet.vtu")
python -I delaunay_scout.py tet.vtu <label>   # venv under target/ with numpy + scipy; Delaunay of the nodes, restriction, gate counts, walls, Gabriel, Voronoi cells
python -I reflex.py tet.vtu <label> ...       # reflex wall (edge, region) pairs
python -I tessvol.py tess_<tol>.json          # `smesh -p proj query view.tessellate '{"entities":["TopoVolume#5"],"chord_tol":...}'` after `smesh -p proj import-openmc`
```

Refcorpus rows: `session.stage("~/.cache/smart-mesh/refcorpus/step-clean-<n>/step-clean-<n>.step")`, `model.import_step`, `mesh.size`, `mesh.auto(strategy: "tet")`, `mesh.run`. The VTU's `class_entity` cell array is the region. Counts of Delaunay tets are one thread-independent Qhull run each (not re-run with `RAYON_NUM_THREADS=1`; the `smesh` side of the numbers is the already-pinned deterministic pipeline).

## Not measured

- Exact-predicate Delaunay (Qhull is float; sm's `insphere` is exact); cospherical ties are broken arbitrarily by Qhull.
- A boundary-protected mesh itself (node insertion loop): only the encroached counts and the 25x estimate.
- Per-cell non-convexity count of a clipped dual; the reflex table counts wall edges, not cells.
- Hex-dominant or mixed-mesh duals (`W4-POLY-MIXED`), `w4_regions`, per-disc orthogonality of polar fuel cells.
- A cause for the cladded pin's 1.018 kept-volume ratio beyond the missing walls.
