# W6-11 SHIFT: options for the planarity of the gradual shift

Base `b6bf5465` (W6-11 PLANAR). Public decks only: the fixture `ref_beavrs_mini3x3` (the corpus deck is not re-run here; the PLANAR report holds its counts). This is a set of options for the user to choose from (ruling F20 item 1). No crate file is changed; the prototypes are `shift-planarity/shift.rs` (a test module that `run.sh` copies into `crates/sm-mesher/tests/it/`) and the logs in `shift-planarity/logs/`.

Jobs (all `c3d-standard-4`, `--profile smart-mesh --profile gate`, spot): `20261218-111018-w611-shift-proto1b` (first harness), `20261218-112224-w611-shift-proto2` (adds the per-volume table, the least-squares planarizer), `20261218-113343-w611-shift-proto3` (the refined spread). Command inside: `bash docs/design/w6/shift-planarity/run.sh [variants]`. The mesh is made as the BEAVRS runs make it (`mesh.auto prism`, `mesh.run`, then `mesh.preserve_volume` on the cylinders), 371 volumes, 1,008,957 wedges; every variant edits a clone of it (`set_point`) and measures that clone: 37,801 findings at 1e-6 in the base, as in the red gate.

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

(c) *Split the quad into two triangles* (`split`, `...proto2`). What it does: no node moves; the 37,801 non-planar quads become 75,602 triangles (a diagonal chosen from the global node index, so the two cells that share the face agree); a wedge with such a face is an 8-face polyhedron, no longer a wedge. Counts: **37,801 faces, 37,013 cells** (3.7% of the mesh's cells, 45% of those of the 18 volumes; none outside them, because the quads on the lateral walls lie in CAD planes), 18 owners. Planar by construction, volumes and conformity unchanged (a face is the same for both cells). On the full deck: 910,824 faces, in the near volumes' 2.17 million cells (7% of the mesh), about half of them split. Splitting the cell into tets instead (`split`, tets, diagonals by the lowest vertex index of Dompierre et al., 1999, so that no cyclic pattern occurs): 111,039 tets from the 37,013 cells; Joe-Liu quality min 3.8e-4, mean 1.7e-3, because the cells are slabs 0.02 by 0.02 by 9.6 cm (the wedges have the same aspect). Tets are worse than the wedges in shape and do not conform to the wedge neighbours across a planar quad without the same splits (a cascade through every wedge connected by quads, so the tet route needs polyhedra at its edge as well): not recommended.
*What it means for the exporters.* OpenFOAM: a polyhedral cell is native, and the exporter already has the option `split_warped_faces` (`crates/sm-meshio/src/foam/warp.rs`, W3c: warped faces become planar triangles about the face centre, volumes conserved); it asks for no change to the mesh. libMesh (OpenMC's unstructured-mesh route and MOOSE): a Prism6 is a mapped trilinear element and needs no planar faces (section 5); a polyhedron needs libMesh's polyhedron elements, a smaller support. MOAB through OpenMC: tets only (`src/mesh.cpp` of OpenMC: `MOABMesh` warns on non-tets, `get_tet`, barycentric data; its write routine marks anything but 4 or 8 nodes unsupported). VTK/Exodus: polyhedra are there with face-based connectivity. *A wedge-only mesh is lost for these cells* (by the option's nature).
*Cost.* A change in the mesh model or in `validate` (a quad that is split is not a quad) and in each exporter that wants wedges: the contract crates are the orchestrator's. Not in the sweep.

### Option 3. Move the cap nodes so that both caps agree

*What.* The near volume's columns become vertical: the nodes of the top cap move to the xy of the bottom (`vertical_bottom`) or both to the middle (`vertical_mid`).

*Why it is not correct as it stands.* The cap nodes on the cut curve are shared with the volumes above and below, which have the cut at their own position (a vertical wall of the strap above the cap plane). Moving them takes them off the curve and moves the defect into the neighbour.

*Measured (`...proto1b`).* `vertical_bottom`: no finding left in the near volumes (their columns are vertical), but **17,813 findings in the neighbour volumes, worst 4.149e-4**, nodes **3.4e-4 off their own curve**, and the volume of a neighbour (Volume#880) off by **8.611e-3** relative to its CAD volume (the base is within 3.6e-12). `vertical_mid`: 34,492 findings (worst 2.929e-4), volumes off by 4.306e-3, nodes 2.35e-4 off their curves. The moved nodes are shared with thin neighbours (Volume#880 is the worst; I did not look up what it is), and the shift is 3.4e-4 against pieces a tenth of a centimetre thick. Fails the exact-volume principle of F18 item 1 and design section 5 ("no snapping") by three orders of magnitude over everything else. **Not viable as a mesh operation.**

### Option 4. Heal the CAD (imprint the curve of one cap on the other)

*What.* Make the caps equal in the model: extend the cut of the lower cap through the volume as a vertical wall (`model.webcut_surface` is there), so that the near volume is split into an inner prism (vertical columns, equal caps) and an outer one, and the other cap plane gets the curve of the lower one as a new edge.

*Why it was not done in F18 (face-sets section 10 question 1b: slivers about 3,500:1).* The new edge cuts, in the plane of the upper cap, a band 3.4e-4 cm wide between the old curve and the new one. That band is a face of the inner prism (below) and of the strap above, and the strap's bottom cap now differs from its top cap: a nested cap, a set copy, the sliver the sweep must mesh all the way up the strap, then through every volume that shares that plane (design section 3: how far imprints travel). In plane the band's triangles have a minimum angle of about 1 degree (arctan of 3.4e-4 over 0.02); the cell shape would be worse than the 13.97 degrees of the near volumes now. It makes every swept volume exact and every quad planar (vertical columns), at the price of a face and cells per near volume that do not exist in the model.
*Heal.* `model.heal` welds gaps between cells *within a tolerance* (it raises the tolerance and merges near cells); the two cut curves are in planes 57 cm apart and are not a gap between cells: nothing to weld. Moving the strap's inner wall by 3.4e-4 is a change of the model (it changes the grid's metal volume by 0.35 percent), not a healing.
*Measured.* **Not prototyped**: the op that cuts a volume by the extruded curve exists (`model.webcut_surface`) but the propagation up the stack and the sliver band need the imported deck's face ids for the curve, a model edit per volume, 18 here and 578 on the full deck; I report it as open with this reason, with the derivation above and the existing estimate of face-sets (3,500:1).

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

**Option 2c for the 37,801 faces (split the non-planar quads into two triangles, the cells become polyhedra), if the user keeps 1e-6 as the contract of the mesh type.** Reasons: it is the only option that is exact (planar by construction), keeps every volume exact (no node moves, 0 change), keeps the mesh conformal, touches 37,013 cells of 18 of 371 volumes (3.7%), and has a precedent in the code (the OpenFOAM exporter's `split_warped_faces`). The price is real: those cells are no wedges, so the wedge-only property is lost for them (the mesh of the mini deck would be "wedges, plus 37,013 polyhedra"), and the exporters that want wedges (libMesh Prism6, so OpenMC through libMesh) need the cells back, or need the polyhedron support.

**If the user instead wants wedge-only and 1e-6 both, there is no cheap option**: Option 1 and `lm` cannot (about 13,000 layers); Option 3 breaks volumes by 8.6e-3; Option 4 is a CAD-level change that carries slivers up the stack and was not prototyped.

**If the user decides that the contract is the geometry rule and not planarity** (5c), the right criterion is the flatness or twist angle of section 4, argued there and not from this mesh, and the red gate changes with it by the user's decision.

Option 1 (the even spread) is worth doing in either case: it costs no cell, cuts the worst measure by L, takes the nodes off the jump in one layer (twist about 1.3 degrees to about 0.26) and leaves volumes exact (`spread_free`). It does not close the gate.

## 6. Questions for the user, in plain words

1. **What is the planarity for?** Is "faces of the mesh are planar polygons, to 1e-6 of sqrt(area)" a contract of the mesh type that you want kept (then the near volumes need polyhedral cells or a change of the CAD), or a safeguard for consumers (then I found none that needs it: OpenFOAM warns at flatness 0.8, libMesh maps the element, MOOSE's check is optional)? I did not change any criterion.
2. **Is a wedge-only mesh a requirement?** If yes for OpenMC through libMesh, say which output (Exodus with Prism6?) and I will cost option 2c against what libMesh does with a polyhedron; if wedge-only and planar are both required, the only exact ways are options 3 and 4, with the costs above.
3. **May the mesh model carry a face that is split in two triangles** (a change in `sm-mesh-api`/`validate`, so an orchestrator change, and the exporters)? Or only at the export (the OpenFOAM exporter has it)?
4. **Option 1 anyway?** It costs no cell and cuts the worst measure by the layer count, but it doubles the findings (and the gate stays red). I would do it as part of any of the above; say if you want it separately.

## Pins and rows

No crate file changed; no pin moved. If Option 1 or 2c is built: the mini BEAVRS and full-deck geometry hashes move (not pinned; printed); `tools/platform/expected.txt` rows with a swept near volume: none of the 120 identity rows has one (the 17x17 exit hashes `5f5845765a12fe83 c756d7e30cfdff37` are asserted in sm-cli and a near volume is not in them: PLANAR's downstream job is green with them unchanged); `census-base.txt`: not run.

## Files

`docs/design/w6/shift-planarity/shift.rs` (the harness, variants `base spread spread_free vertical_bottom vertical_mid planarize lm_xyz lm_xy split spread_refine`), `run.sh`, `logs/p1.txt`, `p2.txt`, `p3.txt` (the `SHIFT|` rows, the per-layer rows of the big volumes cut), `logs/layers-401-170.txt`.
