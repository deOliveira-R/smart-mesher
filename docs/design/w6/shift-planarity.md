# W6-11 SHIFT: options for the planarity of the gradual shift

Base `b6bf5465` (W6-11 PLANAR). Public decks only: the fixture `ref_beavrs_mini3x3` (the corpus deck is not re-run here; the PLANAR report holds its counts). This is a set of options for the user to choose from (ruling F20 item 1). No crate file is changed; the prototypes are `shift-planarity/shift.rs` (a test module that `run.sh` copies into `crates/sm-mesher/tests/it/`) and the logs in `shift-planarity/logs/`.

Jobs (`--profile smart-mesh --profile gate`, spot). First round, `c3d-standard-4`: `20261218-111018-w611-shift-proto1b` (first harness), `20261218-112224-w611-shift-proto2` (per-volume table, least-squares planarizer), `20261218-113343-w611-shift-proto3` (the refined spread). Second round (the review of the first), `c3d-standard-8`: `20261218-121433-w611-shift-splitmesh` (Option 2c built and validated: `run.sh shift split_mesh`), `20261218-122542-w611-shift-heal` (Option 4 on one stack: `run.sh heal`) and `20261218-122548-w611-shift-heal-reg` (the same with `HEAL_REG=1 HEAL_MESH=0`, the booleans with their default regularize). The model and planner part of the heal harness was first explored on the laptop (named test, a few seconds each); the numbers below are the cloud's and equal the laptop's. The mesh is made as the BEAVRS runs make it (`mesh.auto prism`, `mesh.run`, then `mesh.preserve_volume` on the cylinders), 371 volumes, 1,008,957 wedges; every variant edits a clone of it (`set_point`) and measures that clone: 37,801 findings at 1e-6 in the base, as in the red gate.

## 1. What the shift is, corrected

The task text and face-sets 7c say the shift is taken up "over a layer"; the PLANAR report says "over the height of the volume". The measurements say both, for different columns of the same volume, and neither says why the CAD has a shift.

**The CAD has no slanted wall.** For Volume#401, #1031 and #170 the faces are the lattice planes, one cylinder, and two cap planes with two faces each (z 40.52 and 98.025); every non-horizontal edge has dxy = (0, 0) (`logs/p1.txt`, rows `topology`). The two caps are cut along curves that are not equal, but the cut is an edge between two faces of the same cap, not a wall. That is why the nodes of the columns above the cut curve are **free** (classified in the volume): nothing of the CAD forces them.

**How the mesh takes up the 3.4e-4.** Volume#401, six layers of 9.58 cm (layer height against an in-plane edge of about 0.02 cm: a ratio near 500):
- the columns of the corners of the cut curve (class vertex) ramp linearly: 5.67e-5 per layer, 3.4e-4 in total (`logs/p1.txt`, rows `column`);
- the columns of the other nodes of the cut curve and of the interior stay vertical for five layers (7e-7 per layer) and **jump 4.81e-4 in the last layer**;
- by layer: mean xy shift of the vertical edges 8.0e-6 in layers 1 to 5, 2.1e-4 in layer 6 (`logs/layers-401-170.txt`).

So the quads of the last layer join a column that jumped to a neighbour column that ramped, or did not move: the twist between them is up to 4.4e-4 over a layer 9.58 cm tall.

All 37,801 findings are quads of the 18 near volumes whose nodes are classified in a volume or on a cap (face class volume): 7,053 with one free node, 18,442 with two, 12,306 with four (`logs/p2.txt`, rows `findings`). **None has all four nodes fixed.** The per-volume table: 1,326 to 3,522 findings per volume, worst 1.4e-4 to 2.5e-4 in every one of the 18 (the same size in the volumes with 6 layers and in those with several hundred z levels: those hundreds are the staggered layers of LAYERS, not more layers per column).

The base quality: non-orthogonality fails on 308,215 faces and the determinant on 103,470 cells in the whole mesh, **7,284 faces and 0 cells in the near volumes**. The shift options below move these two counts by at most 96 faces (7,284 to 7,188). They are the cost of the staggered layers (LAYERS), not of the shift; this document neither credits nor blames the shift for them.

## 2. The geometry of the defect (derived, then measured)

Take a quad of a wedge stack between two columns A and B, between two layer levels of height `h`, bottom edge `d0 = B0 - A0` and top edge `d1 = B1 - A1` (horizontal vectors, layers horizontal). Let `w = |d0|`.

- The four points are coplanar iff `d1` is parallel to `d0`. The distance of the fourth point from the plane of the other three is `|d0 x d1| / |d0|`, which does not depend on `h`.
- With `D` the part of `d1 - d0` perpendicular to `d0`, the validator's measure (distance to the best plane over `sqrt(area)`, area = `w h`) is about `D / (4 sqrt(w h))`.
- **Check on the mesh:** over all 37,801 findings, measure / (`D / (2 sqrt(w h))`) has minimum 0.433, median 0.500, maximum 0.583 (`logs/p2.txt`, row `derivation`): the factor 1/2 between the plane of three points and the best plane. The formula describes the defect.

Three consequences, all by the same algebra:

1. **All three quads of one wedge planar means the top triangle is a scaled and shifted copy (a homothety) of the bottom triangle.** The three edges keep their directions; with `lambda_i d_i` closing the triangle and `d_1 + d_2 + d_3 = 0`, the three `lambda_i` are equal. Through shared edges, the whole connected cap has the same scale and shift in one layer. If the displacement field between the caps is not a homothety (here: the cut curve moves, the circle and the outer boundary do not), **no placement of horizontal layers makes every quad planar.** The defect can be moved between layers, not removed.
2. **Spreading the shift over `L` layers at fixed layer heights divides the measure by `L`; refining the layers by `r` divides it only by `sqrt(r)`**, because the layer height falls by `r` as well, and the area with it. The 1e-6 criterion is dimensionless in `h`: it does not reward thin layers.
3. A relocation of free nodes cannot beat the even spread. The caps (and the nodes on the CAD) are fixed, there is one more interface of quads than layers of free nodes, and by the symmetry the least-squares optimum is the even spread. Measured below (`lm_xyz`).

## 3. The options, each with its measurement

All numbers: mini fixture, near volumes, mesh after the move. "Findings" are quads above 1e-6 in the whole mesh (all are in the 18 near volumes in the base). Base: **37,801 findings, worst 2.467e-4**, histogram 1e-6..1e-5: 24,969; 1e-5..1e-4: 10,830; 1e-4..1e-3: 2,002; none above 1e-3.

### Option 1. Spread the shift over all the layers of the piece

*What.* Along each column of a near volume the nodes between the end nodes are placed on the straight line between them (linear in z), instead of ramping in some columns and jumping in the last layer in the others.

*Why it is correct.* The nodes moved are those of the interior of the volume (or on the cut curve inside the volume's cap strip); the CAD does not constrain them. Volumes are preserved by the divergence theorem when only interior nodes move. For nodes on a model edge it moves them off the curve (variant `spread`), so the version to take is `spread_free` (interior nodes only).

*Measured (`spread`, `spread_free`, job `...proto1b`, `...proto2`).* Findings **77,223** (up from 37,801), **worst 4.968e-5** (down 5 times; 1/L with L = 6), histogram 1e-6..1e-5: 62,016; 1e-5..1e-4: 15,207; none above 1e-4. Moved nodes 34,791 (`spread_free`: 26,235, none off its own curve), largest displacement 4.04e-4; volumes change by at most 5e-15 (`spread_free`: 4.4e-15). Nodes off their own curve: 2.35e-4 for `spread`, 0 for `spread_free`. Cells <= 0: 0. Non-orthogonality (>70 degrees) 308,119 (base 308,215), determinant 103,470 (same).

*The refined spread (`spread_refine`, `...proto3`)*: the measure of the vertical quads of the near volumes with every layer cut into `r` sub-layers, nodes on the line between the column ends:

| sub-layers per layer `r` | layers of Volume#401 | worst measure | sub-quads above 1e-6 |
|---|---|---|---|
| 1 | 6 | 4.707e-5 | 59,037 |
| 4 | 24 | 2.356e-5 | 162,964 |
| 16 | 96 | 1.178e-5 | 350,942 |
| 64 | 384 | 5.892e-6 | 871,410 |
| 256 | 1,536 | 2.946e-6 | 2,452,668 |
| 1,024 | 6,144 | 1.473e-6 | 1,876,872 |

It falls as `r^(-1/2)`, as derived: the measure reaches 1e-6 at about 13,000 layers (extrapolating the `r^(-1/2)` line; cell height 0.004 cm in a 57 cm piece), about 2,200 times the cells of the near volumes. **Option 1 cannot reach 1e-6.** It cuts the worst measure 5 times for free (no cell added) but doubles the number of findings.

*Cost.* A change in `sm-scheme-sweep` (`generate_prism`: the column positions of created nodes, `place.rs` takes them from the boundary columns only; the nodes of a vertex-class column already ramp). No new cell. Changes node positions, so pins on geometry hashes of the near volumes move (the 17x17 exit hashes are not affected: no near volume there; the mini BEAVRS hashes are printed, not pinned).

### Option 2. Planar by cell type

(a) *An affine map per wedge.* A wedge's top triangle is always an affine image of its bottom one, but the quads next to it stay planar only if that map is a homothety (section 2, item 1). Where the displacement of the three nodes is the same, a pure translation, the quads are planar and nothing needs doing (this is why about 43,000 of the 102,079 vertical quads of the near volumes are already below 1e-6); where it differs by more than a homothety the map exists and the quad is warped. So the affine map per wedge does not exist exactly where it is needed. **Derived impossible; the numerical evidence is `lm_xyz`/`lm_xy` below.**

(b) *Least squares on the free nodes (`lm_xyz`, `lm_xy`, `...proto2`).* Damped Gauss-Newton with CG on the coplanarity of all 129,459 quads of the near volumes, over the 26,235 free nodes (78,705 unknowns, 52,470 with xy only), 30 outer iterations. Result for both: worst 4.963e-5, 77,178 findings: **the same state as the even spread**, with or without the freedom in z. This is the evidence for section 2, item 3: no placement of the free nodes does better than the even spread, with the caps fixed. (The projection-and-average planarizer, `planarize`, did worse: 81,052 findings.)

(c) *Split the non-planar quad into two triangles, built and validated* (`split_mesh`, job `20261218-121433-w611-shift-splitmesh`). The first version of this document only counted faces and scored a tet variant; it said "volumes unchanged" and "a change in the contract crates". Both statements are corrected below.

*What it does.* The whole moved mesh is rebuilt through `sm_mesh::MeshBuilder` (same vertices and cells, in the same order). Every non-planar quad (37,801) is replaced by two triangles about its lowest-index vertex (the diagonal depends only on the vertex set, so the two cells that share the face cut it the same way); a cell with such a face goes in as a polyhedron (`add_polyhedron`, outward loops), every other cell keeps its template corners. Vertex, face and cell classes are carried over. `finish` accepts it; the shape tag is derived (`Polyhedron`).

*Measured on the mini fixture (the base is the same mesh before the cut):*

| | base | split |
|---|---|---|
| faces | 2,546,506 | 2,584,307 (+37,801: each quad becomes two triangles) |
| cells | 1,008,957 | 1,008,957, of which **37,013 are polyhedra** (none outside the 18 near volumes) |
| faces of a polyhedron | 5 (wedge) | 6 in 7,145 cells, 7 in 21,147, 8 in 8,721 (one, two or three split quads; not "8 faces" for all) |
| `validate` (all codes) | none | none |
| `validate_geometry` at 1e-6 | `geom.planar` 37,801 | **none**: no `geom.planar` and no other code (not `GeomSideTet`, not `GeomNormal`, not `ShapeTag`) |
| `nonconformal_faces` | 0 | 0 |
| volume per owner | 3.6e-12 against CAD | 3.993e-15 relative to the base at worst (Volume#676); total 6.570994857984e3 in both |
| **volume per cell** (the 37,013 cells) | | **at most 7.006e-3 relative (cell 235929), mean 4.445e-4**; signed sum over them -4.4e-16; the other cells exactly 0 |
| smallest cell volume | 1.035e-4 | 1.035e-4 |
| openfoam profile on the faces of those cells (113,218 in the base, 151,019 in the split) | NonOrthogonality fails 2,807; Skewness, InterpolationWeight, FaceFlatness, FaceConcavity 0 | the same: 2,807, 0, 0, 0, 0 |
| CellDeterminant on those cells | 0 failures, worst 1.0274e-3 (limit 1e-3) | 0 failures, worst 1.0274e-3 |
| whole-mesh openfoam fails | NonOrthogonality 308,215; CellDeterminant 103,470 | the same two numbers |
| convex cells (`sm_quality::convexity_report`, tolerance 1e-9, the `sm-rt` notion) | 929,598 of 1,008,957; none of the 37,013 (their faces are not planar) | 932,563; **2,965** of the 37,013 convex and **34,048 concave**; largest outside distance over V^(1/3): 3.309e-3 (base 8.255e-4) |

The first version's "volumes unchanged (no node moves, 0 change)" was right per owner and wrong per cell. The diagonal split replaces the surface that `FAN_VERTEX_MEAN_V1` gives a warped quad (a fan about the vertex mean) by two triangles, so each of the 37,013 cells changes by O(dev x area), at most 7.0e-3 of the cell because these are thin slabs. The two cells on the two sides of a face change by opposite amounts and every owner's sum cancels to 4e-15. The mesh is exact per CAD volume, not per cell. A split quad is a fold: one of its two cells becomes locally concave (34,048 of the 37,013 are no longer convex).

*The cost, restated.* The mesh model already holds this: `CellShape::Polyhedron` is the general case (`sm-mesh-api/src/shape.rs`), cells are lists of face loops, `validate` handles polyhedra, `MeshBuilder::add_polyhedron` builds them and `sm-quality` grades them (table above). **No change in the mesh model, in `validate` or in another contract crate is needed**; the first version was wrong there. What costs is on the consumers' side, and the repo says what:
- OpenFOAM: a polyhedral cell is native (`sm-meshio` foam writer; its `split_warped_faces` makes the same kind of split at export when the mesh keeps the quad). Not run here: `sm-meshio` is not a dependency of `sm-mesher`.
- VTK (`sm-meshio/src/vtu.rs`, `VTK_POLYHEDRON`), Abaqus and Gmsh writers: a polyhedron is written, refused, dropped or decomposed by a policy (`PolyPolicy`), so a consumer that wants wedges does not get them from those writers.
- **Exodus for libMesh (OpenMC unstructured mesh, MOOSE): `sm-exodus` writes a polyhedron as `NFACED`, and the crate documents that libMesh 1.9.0-pre (`meshtool-opt`, the reader under MOOSE and Griffin) refuses such a file** (`key "NFACED" not found`; `crates/sm-exodus/src/options.rs`, `tests/libmesh.rs`). So for the libMesh routes the polyhedra do not work today. Those consumers need the wedges (`Prism6` is a mapped element and needs no planar face, section 4): the quad kept, or an export pass that joins the two triangles back (not written; the wedge's six vertices are the polyhedron's vertex set).
- `sm-rt` (ray tracing): 34,048 cells leave the convex fast path (`fast_path_eligible`). I did not run the transport code.
So the real choice is between two places for the split. In the mesh: planar faces everywhere, the validator rule stays as it is, and libMesh needs a rejoin at export. At export only: the mesh keeps the quad (a bilinear patch, `FAN_VERTEX_MEAN_V1` already defines its area and the volumes), OpenFOAM gets its split, libMesh its wedges; then the rule "every face is planar" is not what the validator checks for these faces, which is a change of the criterion and so the user's decision (section 4).

### Option 3. Move the cap nodes so that both caps agree

*What.* The near volume's columns become vertical: the nodes of the top cap move to the xy of the bottom (`vertical_bottom`) or both to the middle (`vertical_mid`).

*Why it is not correct as it stands.* The cap nodes on the cut curve are shared with the volumes above and below, which have the cut at their own position (a vertical wall of the strap above the cap plane). Moving them takes them off the curve and moves the defect into the neighbour.

*Measured (`...proto1b`).* `vertical_bottom`: no finding left in the near volumes (their columns are vertical), but **17,813 findings in the neighbour volumes, worst 4.149e-4**, nodes **3.4e-4 off their own curve**, and the volume of a neighbour (Volume#880) off by **8.611e-3** relative to its CAD volume (the base is within 3.6e-12). `vertical_mid`: 34,492 findings (worst 2.929e-4), volumes off by 4.306e-3, nodes 2.35e-4 off their curves. The moved nodes are shared with thin neighbours (Volume#880 is the worst; I did not look up what it is), and the shift is 3.4e-4 against pieces a tenth of a centimetre thick. Fails the exact-volume principle of F18 item 1 and design section 5 ("no snapping") by three orders of magnitude over everything else. **Not viable as a mesh operation.**

### Option 4. Heal the CAD (cut the volume along the lines of one cap, so that both caps agree)

*What.* Make the two caps of the near volume equal in the model: cut the volume by the vertical walls through the cut lines of one cap, so that the inner piece has the same cap at both ends. For Volume#401 (water, z 40.52 to 98.025, a pin cell of 1.25984 by 1.25984 cm with the pin's cylinder) the caps are, from the model (`logs/p5-heal.txt`): each cap has two faces, an inner face (the square of half-width 0.61015 minus the disc of radius 0.60198) and the strip of the grid strap's frame (0.0198 wide, with a slit). The four cut lines are x = 0.64969 and 1.86999, y = -0.61015 and 0.61015 on the lower cap, and 3.400e-4 further out on the upper cap (0.64935, 1.87033, -0.61049, 0.61049). Cutting along the rectangle of the lower cap gives an inner prism with equal caps (vertical columns, so every quad planar by construction) and a ring.

*Why it was not done in F18* (face-sets section 10, question 1b): the new edge is a model edit; classification moves from CAD faces to new entities and every neighbour sees new topology. That is still why it is not a free option. This round adds a measurement of the edit on one stack (`heal.rs`, job `20261218-122542-w611-shift-heal`); the first version had an estimate and an effort argument, which was not enough.

*Prototype, one stack of the mini fixture:* Volume#401 and the column of 38 volumes over its pin cell (z 0 to 460). Four steps.

1. **`model.webcut_plane` through the lines: refused.** `model.webcut_plane failed [unsupported]: tangent contact at Face#1018: a cut chain ends at a vertex where the face boundary touches itself ... perturb the tool by more than the model tolerance`. The plane x = 0.64969 lies along an existing cut edge of the lower cap and ends at the corner of the strip's slit. Moving the tool off the line by more than the tolerance would make a new sliver next to the old line, the problem again.
2. **A body tool works.** A brick on the rectangle of the lower cap's lines (x 0.64969 to 1.86999, y -0.61015 to 0.61015, taller than the volume), then `model.intersect(bodies: [volume, brick], keep: true)` (the inner piece) and `model.subtract(targets: [volume], tools: [brick])` (the ring), then `model.imprint(bodies: all bodies)` and `model.merge()`. About 1.5 s. The pieces: Volume#1173 (inner) 20.165968080 and Volume#1174 (ring) 5.639212621; **their sum is the volume of Volume#401 to 1.1e-14**. Inner piece: one face at each end, equal. Ring: one face at the bottom, two at the top (the band 3.4e-4 wide, and the strip).
3. **How far it propagates in the model.** With `regularize: false` on the two booleans: **one** other volume changes, Volume#477 (water above, z 98.025 to 103.74; its bottom cap goes from 1 to 2 faces, 10 to 18 cap edges). With the default `regularize` (job `20261218-122548-w611-shift-heal-reg`): **three**: #477 and two volumes of the grid strap, #538 (z 37.162 to 40.52) and #547 (z 98.025 to 103.74), which lose one vertex of a cap each (22 to 21 cap edges: the outer edge is merged across the end of the slit). The main run uses `regularize: false` for that reason.
4. **Meshing it (what the planner says).**
   - *The ring cannot be swept today:* `sweep is not applicable to Volume(#1174): no pair of faces gives columns (last: source and target share a vertex)`. Its caps are partitioned differently (one face against the band and the strip with its slit). The message is the last of several passes; I did not trace why the nested-cap and slit passes return nothing.
   - *The rest of the stack is refused as well, with the ring left out:* `mesh.auto prism` on the 37 other volumes fails with `trimesh failed on Surface(Face#897) (Quality): minimum angle 1.832 deg is below the gate 12.000 deg`. Face#897 is a strip at z = 103.74 (area 0.0964), a face of #405 and #547; its topology is unchanged by the cut, and I did not trace how the band's grading reaches it. This is the in-plane angle that the first version guessed at "about 1 degree": measured, **1.83 degrees**, and it stops the mesh.
   - *The inner piece alone meshes as wedges and is exact:* 5,856 wedges, **0 findings at the default planarity (`valid: true, 0`)**, volume against CAD 1.2e-14, smallest in-plane angle 25.9 degrees, `nonconformal_faces` 0; openfoam profile: no failure except **24 cells in CellDeterminant** (worst 9.69e-4 against the limit 1e-3). The same pipeline on the uncut volume alone: 7,188 wedges, **3,557 findings** (worst 2.312e-4), no CellDeterminant failure (worst 1.0115e-3). The inner piece is 78 percent of the volume; the ring, the other 22 percent, is not meshed.
   - *The cost in the plane, from the cap faces meshed alone by `trimesh` with the BEAVRS sizing:* the caps of the volume and of #477: **3,262 triangles uncut, 52,470 healed (16 times)**, smallest angle 14.085 degrees uncut, 13.553 healed (the sizing resolves the band, so the angle is fine and the count is the cost). The faces whose content changed go from 1,139 triangles (260 + 879) to 50,347 (21,004 + 22,163 + 7,180). A sweep multiplies them by the layers of every volume the band travels through (6 in Volume#401's ring, those of #477, and on). Not measured as cells, because the stack does not mesh.

*Verdict.* **Geometrically it works and is exact in the inner piece (volumes to 1e-14, vertical columns, 0 findings), and the stack cannot be meshed with the sweep and the planner as they are.** The ring needs a sweep for caps partitioned differently with a slit on one side; the band's mesh meets a strip that the trimesh gate (12 degrees) refuses. It is the only candidate that is both wedge-only and planar by construction, so it is the answer to question 2 if the user wants both; what it needs is work in the sweep (`find_columns`: the nested-cap and slit passes of face-sets 7), in the planner, and 16 times the cap triangles on the stack, with one to three more volumes touched per near volume (578 near volumes on the full deck). It is not a cheap option and not an impossible one.

### Option 5. Others, defended

(a) **Shape the displacement field to its smallest `D`.** `D` is the change, over one edge, of the shift between its two nodes. The morph's harmonic extension (20 Jacobi sweeps, face-sets 5.0) decides it. A smoother field (more sweeps, or a biharmonic one) lowers `D`, but the measure falls only linearly in `D`, and the base worst of 2.5e-4 needs a factor 250; that is not on offer from a field that has to go from 3.4e-4 to 0 across a frame 0.1 cm wide (the quads at the gradient of 3.4e-3). **Not measured, derived to be insufficient.**

(b) **Move only the jump into a layer that has its own cell type.** The jump is already in one layer. Option 2c applied only to that layer is what the count says: 37,013 cells, all of them in the last layer of the stack.

(c) **Decide that the face of a wedge is the bilinear patch of its four nodes** and say so in the data model (the mesh already records a geometry rule for faces, `FAN_VERTEX_MEAN_V1`, so a non-planar face has a defined area vector and the cell volumes add up to the CAD volume exactly: 3.6e-12). Then validity is not planarity of that face but the rule: the patch is shared by both cells, so the mesh has no gap or overlap. This is a change of the criterion, not of the mesh; see section 4. I do not recommend it for the reason that it was reached by the result (rulings F19 item 1); I list it because it is what the consumers do (section 4) and the user may want to argue it on those grounds.

## 4. The criterion, on its merits (not argued from the result)

The validator's planarity is `dev / sqrt(area) <= 1e-6` (`crates/sm-mesh-api/src/validate.rs`, `GeomTol`: "largest allowed distance of a face vertex from the face's best plane, relative to sqrt(|area|)"). No document in the repo says where 1e-6 comes from. What the consumers need:

- **OpenFOAM.** Its flatness is `|sum of fan-triangle area vectors| / sum of |fan-triangle areas|` (about the face centre; `primitiveMeshCheck.C`, `faceFlatness`; 1 is flat, 0 a butterfly). `checkMesh` reports it only with `-allGeometry`, with the threshold 0.8 (`checkGeometry.C`: `meshCheck::checkFaceFlatness(mesh, true, 0.8, &faces)`) and the line `// noFailedChecks++;` is commented out: warped faces are a warning, not a failure. For a quad with dev `d` and size `s` the flatness is `1 - O((d/s)^2)`. The worst face here has measure 2.5e-4 on a slender face (0.02 by 9.6 cm), a twist of about 1.3 degrees from end to end (my estimate, not a run of `checkMesh`): flatness near 0.9999. OpenFOAM's volumes use pyramids over the fan, so cell volumes add up exactly for a warped face; there is nothing for 1e-6 to guard.
- **libMesh (OpenMC unstructured mesh, MOOSE).** `Prism6` is a mapped element: its volume is a quadrature of the mapped Jacobian (`cell_prism6.C`, `Prism6::volume`, `cell_integral`), its containment test an inverse map (`Elem::point_test`). A warped quad is the bilinear patch of the four nodes, the same on both sides of the face: no gap, no overlap. MOOSE has an optional diagnostic, `examine_nonplanar_sides` (off by default, `NO_CHECK`), that tests the triple product of the side against zero with an absolute tolerance `TOLERANCE * TOLERANCE = 1e-12` (`MeshDiagnosticsGenerator::checkNonPlanarSides`, `MooseUtils::absoluteFuzzyEqual`). It is not scale-invariant (cm-cubed units) and would flag these faces (the triple product is about 2e-5); it is a diagnostic, not a gate. libMesh's own `TOLERANCE` is 1e-6 for double precision, used for floating-point equality; it is not a planarity rule.
- **OpenMC with MOAB.** Tets only (`src/mesh.cpp`, `MOABMesh`); a wedge mesh is not an input for that route in any case.

**So, plainly:** I found no consumer that needs planarity of 1e-6 for wedges. OpenFOAM's own threshold is a flatness 0.8 warning; libMesh needs none; MOOSE's check is off by default and in absolute units. If the criterion is to follow consumers, the correct one is a warp **angle or flatness** (scale- and aspect-independent: flatness against the OpenFOAM 0.8 as the outer limit, or a stricter value the user picks for the accuracy of face fluxes), not `dev / sqrt(area)`, which for the slender quads here (aspect 500) is some 100 times more demanding than the angle it stands for.
**But 1e-6 can also be right as something else:** a contract of the mesh type, that a face of the mesh is a planar polygon (so that a cell is a polyhedron with a geometry that does not depend on how a face is triangulated or on a geometry rule; the validator of this repo says so, and the mesh records its fan rule precisely because a non-planar face needs one). Under that reading 1e-6 is a tolerance for "planar up to rounding of coordinates of a size of 1" (rounding is about 1e-16; 1e-6 is a generous tolerance for that, not a consumer requirement), and the 37,801 faces are real violations of the contract, which options 2 to 4 fix and option 1 does not. That is the question for the user (Q1), and I do not argue for another value because the mesh fails this one.

## 5. Recommendation

Re-derived from the two measurements of the second round, not kept from the first.

**Option 2c, in the mesh, if the user keeps 1e-6 as the contract of the mesh type, with a rejoin at export for the libMesh routes.** Reasons, all measured: it is the only option that was built whole and validated: `validate` and `validate_geometry` report nothing (no `geom.planar`, no other code), the mesh is conformal, the openfoam profile has the same failures face for face and cell for cell, every CAD volume and every owner keeps its volume to 4e-15, and it touches 37,013 cells (3.7 percent) of 18 of 371 volumes. It needs no change in the mesh model or in a contract crate (the polyhedron is already there). Its price, measured or read from the code: each of those cells changes volume by up to 7.0e-3 (the owner's sum does not); 34,048 of them are concave and leave the `sm-rt` convex fast path; and **libMesh refuses `NFACED`** (documented in `sm-exodus`), so OpenMC-through-libMesh and MOOSE cannot take these cells as polyhedra: they need the two triangles joined back to the wedge at export (not written), or the mesh must keep the quad. OpenFOAM takes the polyhedron natively.

**If wedge-only and planar are both required, Option 4 is the only way, and it is work, not a switch.** Measured on Volume#401: the cut is exact (1.1e-14), the inner piece meshes as 5,856 wedges with 0 findings, and the stack does not mesh today (the ring is not sweepable; a strip at z = 103.74 fails the trimesh gate at 1.83 degrees against 12). It needs changes in the sweep and the planner and costs 16 times the cap triangles on the stack. Options 1 and `lm` cannot reach 1e-6 (about 13,000 layers); Option 3 breaks volumes by 8.6e-3.

**If the user decides that the contract is the geometry rule and not planarity** (5c), the right criterion is the flatness or twist angle of section 4, argued there and not from this mesh, and the red gate changes with it by the user's decision, not by this document.

**Option 1 (the even spread) is not worth doing with Option 2c**: it cuts the worst measure 5 times but doubles the findings (77,223), so it would double the faces to split. It is worth doing only if the criterion becomes an angle or flatness, where a smaller twist counts.

## 6. Questions for the user, in plain words

1. **What is the planarity for?** Is "faces of the mesh are planar polygons, to 1e-6 of sqrt(area)" a contract of the mesh type that you want kept (then the near volumes need polyhedral cells or a change of the CAD), or a safeguard for consumers (then I found none that needs it: OpenFOAM warns at flatness 0.8, libMesh maps the element, MOOSE's check is optional)? I did not change any criterion.
2. **Do you need wedges at the output for libMesh (OpenMC unstructured mesh, MOOSE)?** libMesh refuses polyhedra in Exodus, so with Option 2c these cells need a rejoin to the wedge at export (a small exporter pass, not written), or the mesh keeps the quad. If you need wedges and planar faces in the mesh itself, only Option 4 does it, and it needs sweep and planner work first (578 near volumes on the full deck).
3. **Where should the split live: in the mesh (planar faces, polyhedra, exact per CAD volume, but each of 37,013 cells off by up to 0.7 percent of its volume and 34,048 concave) or at export only (the mesh keeps the quad; the rule "every face planar" then is not what the validator checks)?** The mesh model can hold either as it is; this is a decision about what the mesh is, not an API change.
4. **Is a cell volume that differs by up to 0.7 percent from the wedge's, with the owner's volume exact, acceptable?** A consumer that uses the volume of each cell (a tally normalised per cell, a finite-volume solver) sees those cells differ by that amount from the wedge; the sums per CAD volume do not move.
5. **Option 4 as a project?** If wedge-only and planar are both wanted: do you want the sweep and planner work to make the healed stack meshable (the ring, and the band reaching the strip), before the full deck?

## Pins and rows

No crate file changed; no pin moved; no test added to the suite (the harnesses are `shift.rs` and `heal.rs` here, copied into the test tree by `run.sh` and not committed there, so `tools/ci/onethread.txt` is not touched). The red gate `beavrs_sweep::the_mini_beavrs_mesh_is_valid_at_the_default_planarity` was not run or edited; its counts are the base of the table above (37,801 before the move). If Option 2c is built in the mesher: the mini BEAVRS and full-deck geometry and topology hashes move (not pinned; printed), the per-cell volume of 37,013 cells moves (any test that pins a per-cell volume in a near volume), and `tools/platform/expected.txt` rows with a swept near volume: none of the 120 identity rows has one (the 17x17 exit hashes `5f5845765a12fe83 c756d7e30cfdff37` are asserted in sm-cli and a near volume is not in them: PLANAR's downstream job is green with them unchanged); `census-base.txt`: not run. If Option 4 is built: the CAD of the near volumes changes (a new volume per near volume), so every row that counts volumes of the BEAVRS deck moves.

## Files

`docs/design/w6/shift-planarity/shift.rs` (the harness; variants `base spread spread_free vertical_bottom vertical_mid planarize lm_xyz lm_xy split split_mesh spread_refine`), `heal.rs` (Option 4 on one stack; environment `HEAL_VOLUME HEAL_FROM HEAL_TOL HEAL_MESH HEAL_REG HEAL_STRATEGY`), `run.sh` (`run.sh shift [variants]`, `run.sh heal`), `logs/p1.txt`, `p2.txt`, `p3.txt` (the `SHIFT|` rows of the first round, the per-layer rows of the big volumes cut), `logs/layers-401-170.txt`, `logs/p4-split-mesh.txt` (Option 2c built, job `20261218-121433-w611-shift-splitmesh`), `logs/p5-heal.txt` and `logs/p5-heal-regularize.txt` (Option 4, jobs `20261218-122542-w611-shift-heal` and `20261218-122548-w611-shift-heal-reg`).

Not run: `tools/cloud/run.sh crates` and `downstream` (no crate file changed, so nothing in them can move); `RUSTDOCFLAGS=-D warnings cargo doc` (no new public item); clippy on the harness files (they live in a test module copied at run time; they compile in the cloud jobs). The OpenFOAM and Exodus exporters were not run on the split mesh.
