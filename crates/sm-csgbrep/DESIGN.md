# sm-csgbrep

CSG deck to B-rep import, checks and oracle (W4 tasks CSG-*): reads an OpenMC-style CSG deck and builds the B-rep model, with the checks and the oracle comparison that validate it. It is a layer-3 crate under the server and must not depend on `sm-server` (the test-only dev-dependency in `tests/it/mesh_roundtrip.rs` is the one exception). The `csgbrep` plugin is registered in `sm_server::standard()` and registers `model.import_openmc`.

## `model.import_openmc` (W4-CSG-CORE)

One op, one history node (`docs/design/w4/csgbrief.md`). `{geometry, materials?, options?}`; both files are `sm_cadio::Source` values (`{sha256}` read through `StepInputs`, or `{inline}`), resolved by a local copy of the 25-line loader with `csg.*` error codes.

Pipeline (all geometry inside one `topo_txn`, so one `commit_topology`):

1. `sm_csgio::openmc::import` reads the deck into the IR.
2. `deck::place` flattens universes and lattices into cells over canonical global surfaces. It mirrors `sm-csgio`'s `instantiate` (sm-csgio's `ImportedCsg` keeps its surface store private, and the core is frozen) but keeps regions as expressions, so there is no DNF term cap. Surfaces are placed with `SurfaceDef::transformed`, planes and cylinders are canonicalised (a cylinder shifted along its axis is the same surface), a quadric that classifies as a plane, sphere, cylinder, elliptic cylinder or cone is replaced by the exact surface, and everything else (ellipsoid, hyperboloid, paraboloid, elliptic torus) is `csg.unsupported` naming the deck surface. W5 INT-TOOLS-WIRE: spheres, circular tori and elliptic cylinders are canonicalised (default frame, axis sign, axis point nearest the origin) and cut as the kernel tools; a deck cone (both nappes) is placed as the apex plane plus the two one-nappe surfaces of `classify`, and `-cone` becomes `(+apex & -n0) | (-apex & -n1)` (`+cone` the complement, both `Stored::region`), so the apex plane is cut first (planes sort first) and a nappe is only cut on its own side. `bounds_of` has arms for a negative sphere, torus (exact for any orientation), elliptic cylinder (axis-aligned) and nappe; a nappe is bounded through a context box (`bounds_in`): in an `And`, the siblings that need no context fix the box the others are read in, and an empty box is `Bounds::NONE`. Known kernel limits (decks stay refused with `csg.kernel`, tests `known_limit_*` in `tests/it/tools_wire.rs`): concentric spheres, a cone apex at the centre of a piece face, a sphere that touches a cut plane at one point (`lattice3d`, `rotations`, `translated`).
3. `partition::build` cuts a start box (the hull of the cell bounds; ten percent larger on every side that is not an axis-aligned deck plane, so a curved extreme is never tangent to a box face) with `sm_boolean::webcut` (`merge: true`, so every cut face is shared and the result is conformal). A piece is cut by a surface only while some cell that can still own it changes value with that surface (three-valued evaluation of the cell expressions on the piece's sign vector); an untouched piece reports its side, so the sign is exact either way. Planes are cut before cylinders (canonical order), so a lattice splits into boxes first.
3b. Lattice reuse (D4, `reuse.rs`, `op.rs::build_reusing`), in three transactions because `model.copy` opens its own: (a) `build_subset` cuts one prototype element per distinct universe of each reusable lattice (the element at its first slot) and the remainder (the cells outside reusable lattices, with the array boxes reserved: pieces no cell owns there are dropped silently); `commit_topology`; (b) `model.copy` (`TypedOp::apply`) places the other slots as translations of all the prototype's bodies in one call (so the sharing inside the element is kept), in runs along x, then y, then z from slots already placed, the leftovers straight from the prototype; the copies are the live bodies new since the call and are mapped to the cell of their slot by deck origin; (c) merge of the copies, `imprint_bodies` (with merge) of each remainder body against each element body that shares a hull side plane with it (a probe grid just outside the side finds the sides a remainder cell touches), a last merge over everything, then the exterior faces on flagged surfaces (read after the merge, when a face with one volume is exterior).
4. Each finished piece is classified by evaluating the cell expressions: one owner keeps it, none drops it (beyond a one-sided boundary-flagged surface, or outside the bounds: silently; inside: `import.gap` warning with the volume), two or more are an overlap (`csg.overlap` by default; `first_wins` and `report` are options).
5. Pieces of one cell that share a face are united (`boolean::Unite`, breadth-first in ascending order), so the `outer` ring of a lattice is one volume and a cell cut only by planes other cells use stays one volume. A cell that stays disconnected is several volumes in one block.
6. Blocks (`fem.block_add`, numbered from 1 in region-name order, named after the region), sidesets (`fem.sideset_add`: `vacuum` 1, `reflective` 2, `white` 3, on the exterior faces that lie on flagged surfaces), then in one `model_txn` the lattice frames `lat<deck id>` (parents first) and a region tag per volume inside lattice elements, carrying the deck indices (ruling D9).

`TypedOp::apply` of `BlockAdd` and `SidesetAdd` is called with the import's own context (disambiguated from the `Op` blanket impl). The roles they record, `block` and `sideset`, are declared `Many`; the result roles are `deck_volumes` and `deck_bodies` (ascending). The nested `model.copy` records `volumes` and `bodies`: they are declared `Many` and documented as intermediate (the copies, whose faces a later merge changes); consumers read `deck_volumes` and `deck_bodies`.

Diagnostics: `import.partition` (info: kernel cuts, webcut calls, pieces, unions, volumes; work counters, no clock), `import.regions`, `import.gap`, `import.overlap`, `import.reflective_curved`, `import.lattice_rotated`, `import.lattice_multi_placement`, `import.reuse_skipped` (info: the given bounds cut into a lattice array, so reuse is skipped and the flat partition applies them; asserted in `tests/it/bounds_reuse.rs`).

## Known limits and deviations

- **Lattice reuse (D4) is limited to leaf lattices.** `reuse::plan` reuses a lattice that is placed once, without rotation, has no lattice in its elements, whose element boxes lie inside the enclosing cells (provable from the box corners: planes on one closed side, cylinders with every corner inside) and whose slots of one universe place the same cells. Anything else (nested lattices such as an assembly in a core lattice, a lattice placed several times, a rotated one, one clipped by a curved parent) is cut flat as before; nested reuse (one prototype per assembly universe, itself reusing its pin lattice) is open work for the core decks (D8). A deck where every slot has its own universe also stays flat (nothing to reuse).
- **Cells of the remainder that reach into a reused array** are an overlap (`csg.overlap`, naming `the lattice array`) under the default policy; under `first_wins`/`report` the piece is dropped and the lattice wins. Membership is exact: a remainder piece (owned or not) whose box (vertices and curve samples, enlarged by the largest chord sagitta so a shallow curved straddle between samples is still seen) meets the array box interior is cut by the box planes first, so each part is wholly in or out: the overlap volume of an owned part and the gap volume of an unowned part (reported as `import.gap`, not hidden under the array) are the part's. The margin only makes the test conservative; the cuts settle membership.
- **Ring unite (kernel fixed in W4-BOOL-TOOLS).** Uniting the four pieces of an `outer` ring around a 9 x 9 array used to be refused by the kernel; it now returns `Ok` and `tests/it/reuse.rs` asserts the volumes analytically.
- **Flat classification is O(pieces x cells)** (every piece evaluates every cell of its build). Reuse keeps each build small (one element, or the remainder), which is what makes 17 x 17 cheap; a core deck of flat assemblies would still pay it per assembly.
- **Seam turn.** Cylinder tools are cut with their x reference turned by 1 rad about the axis (the surface is unchanged, the canonical form used for ordering and dedup is not). With the default frame the real PWR gap (fuel 0.4096, clad 0.418 to 0.475; clearance 0.0084) fails with `cannot find a point inside a fragment`, the W4-REGIONS-CUT finding; with the turn it imports (`the_real_pwr_gap_imports`, the 17 x 17 test). W5 INT-TOOLS-WIRE measured it: with the turn at 0 `the_real_pwr_gap_imports` also passes, so the turn is no longer needed there; it stays because removing it would move the canonical hash of every cylinder import (nothing else was re-measured). Spheres, tori, cones and elliptic cylinders are cut unturned.
- **Tangent pin.** A pin tangent to its element box (line contact) is a typed `csg.unsupported` refusal (kernel `Unsupported`, W5 INT-CODES) naming the deck surface, pinned in `tests/it/import.rs`.
- **Frame names follow the deck lattice id** (`lat<id>`), so renumbering a lattice id moves the state hash; renumbering surfaces, cells, universes and text order does not (`tests/it/determinism.rs`).
- **Placed-surface dedup** is by exact bits first, then planes (equal normal) and cylinders (equal axis) that differ by at most 1e-7 (below the kernel's linear tolerance) are one surface; the representative is the smaller definition key and the smaller deck id, so text order does not move the hash (`tests/it/check.rs`). A pin whose clad starts exactly at the fuel radius (two ids, equal radius) therefore has no zero-width cylinder sliver.
- A deck whose cells have no finite bounds needs `options.bounds`.

- **Thin planar pieces (kernel fixed in W4-BOOL-TOOLS).** The cut at x = 0.01 of 10 and the draft's CHECK rows (gap 1e-3 in a box of 10, overlap sliver 1e-4) now import with exact volumes (`tests/it/check.rs`, no longer `#[ignore]`d). The sagitta margin of a curved remainder cell is still tested on `meets_interior` itself.
- **Unsplit pieces (fixed by W4-BOOL-KFIX).** `webcut` by a z-cylinder used not to split a body whose cap faces already carry the cylinder's circle (the bodies above and below it were cut first and share the cap planes). In `ref_beavrs_assembly` this left every grid layer's box unsplit and the import returned `Ok` with 10.3% of the fuel missing (41854.96 against 46657.44 cm3). The import checks every piece it gives to a cell (a vertex strictly outside the cell's region, beyond 1e-6 of every deck surface, means a cut left the piece unsplit and the import fails with `csg.kernel`); the guard stays, unweakened, but no committed deck trips it now. `ref_beavrs_assembly` imports: Fuel 1.6% is the analytic 46657.4 cm3 and the 600 oracle points equal OpenMC's (the ignored test of `tests/it/oracle.rs`; release 68 s, debug 941 s). The repro `tests/it/beavrs_repro.rs` (a pin cell with one grid layer, the bare kernel cut, and one real BEAVRS pin cell with its fuel and end-grid Inconel) now asserts exact volumes.
- **`locate_point` false `In` (fixed by W4-BOOL-KFIX).** Without the bounding-box prefilter 3 of the 600 oracle points of `ref_mini3x3_h2` were claimed by two volumes and the 13608-point partition probe found 15; both are 0 now (`CONTESTED = 0`, and `no_point_around_the_mini3x3_h2_pins_is_in_two_volumes` runs by default).

## Oracle against OpenMC (W4-CSG-ORACLE)

Lattice floors of `IMPORTING` (`oracle.rs`): 590 for the three lattice decks whose `oracle.json` records OpenMC's lattice paths (`ref_mini3x3_h2`, `ref_assembly17_h2`, `ref_assembly17`); `ref_mini3x3` has a lattice in its deck but its committed `oracle.json` predates the path recording (no `lattices` key), so its floor is 0 and regenerating it would move its hash (C3).

Fixtures: `crates/sm-csgio/tests/fixtures/openmc/<name>/{geometry.xml,materials.xml,oracle.json}`, written by `gen.py` (OpenMC 0.16.0, conda env `openmc`; not needed at test time). `gen.py` now resets OpenMC's auto ids per model (a subset run writes the same bytes as a full run; the existing fixtures were generated before and are left as committed, so their ids and the sm-csgio hashes do not move), exits 143 on SIGTERM and records, per point, the lattice elements of OpenMC's own cell path (`lattices: [[id, ix, iy, iz]]`, from `Geometry.determine_paths`). New models: `quadric_cyl` (a quadric that is a z-cylinder off the axes, 0.2 high), `disconnected` (planes, one cell of two parts), `placed_z` (translation and a 35 degree rotation about z), and the W4-REFCORPUS decks copied byte for byte from the corpus (`ref_pin`, `ref_mini3x3`, `ref_assembly17`, `ref_beavrs_assembly`; `SM_REFCORPUS_DIR`) plus `_h2` variants with the z planes moved to +-1 (the kernel cannot cut the 20 cm tall PWR pin yet: `csg.kernel`, deck surface 2; BEAVRS fails at deck surface 36, `cannot find a point inside a fragment`).

Tests:

- `tests/it/oracle.rs`: membership at the 600 points through `sm_boolean::locate_point` (a bounding-box prefilter, cross-checked against all volumes at every 25th point; every deck of `IMPORTING` is run, `ref_pin`, `ref_mini3x3` and `ref_assembly17` included, and all agree at 600 of 600 points), the lattice index of OpenMC's path against the region tag (ruling D9; 600 comparisons each in `ref_mini3x3_h2` and `ref_assembly17_h2`), the unfiltered `locate_point` check of `ref_mini3x3_h2` (no contested point, see the findings above), `ref_beavrs_assembly` (imports and agrees at 600 of 600, an ignored slow test), and `the_fixtures_are_not_a_vacuous_oracle` (six reader-bug mutations, each must contradict OpenMC at some points).
- `tests/it/oracle_mesh.rs`: planar chords through the `.smrt` equal OpenMC's to 2e-9 and block volumes are exact; the curved quadric deck stays inside OpenMC's circle and within `C h^2` of it (`C = pi/6` for volume, `1/R` for chords); the all-tet mesh (`mesh.auto {strategy: "tet"}`) of a pin and of a 2 x 2 lattice goes through `mesh.to_poly`, `.smsh` and VTU are written, block volumes agree to 1e-12 and `mesh.validate` is empty; the exports are bit-identical for 1 and many threads. The committed `pin` fixture at gap resolution (600k tets, about 130 s) is `#[ignore]`d.
- Deviations from the draft: (1) the curved mesh is not the inscribed-polygon prism: the tet mesher adds nodes on the cylinder between the circle's nodes (even at a height of one interval), so only the circle bound and the `C h^2` closeness are asserted, not 2e-9 equality with the polygon; (2) `lattice2d`, the corpus decks and every other lattice deck fail in `mesh.auto` (outer-ring face: `trimesh` `points ... coincide`; clad annuli: quality gate), so the polyhedral row uses the generated `pin_lattice` decks (wide gap); (3) `sm_boolean::locate_point` returned `In` for a thin annulus at a point 0.2 outside it (found in `ref_mini3x3_h2`, direction dependent); the bounding-box prefilter hides it from the oracle and the cross-check did not hit it. It is still present (see "`locate_point` false `In`" above). The polyhedral row ran on the tet mesh only; the hex mesh waits for POLY-MIXED.

## Quadric classifier

`quadric.rs` (W4-CSG-CLASSIFY): the ten coefficients are divided by a power of two near the largest before the Jacobi sweeps, so tolerances hold at any magnitude. Its `classify_with_tol` rustdoc lists the two fail-safe limits (`k_zero` relative to the translation terms only; radius/offset floor about 3e-5).

## Hexagonal lattices (W4-CSG-HEX, ruling D8)

`model.import_openmc` imports `<hex_lattice>` in both orientations (`deck::place` places the elements as
hexagonal prisms, `Placed::hex_elements`; the frame is `lat<id>` with `Layout::Hex` and the matching
`HexOrient`, the tag of an element volume is the centred axial `(q, r)` and the layer).

**Why not the plane partition.** Cutting the model box by the walls of a tiling does not work on this
kernel: every corner of a hexagonal tiling is a line where three wall planes meet, so the third wall always
runs through two vertical edges of a convex piece (the 60/120 degree walls leave rhombi, and the wall
`x = p/2` is their diagonal). `sm_boolean::webcut` then refuses (`a cut lies on neither side of the cut just
inserted`) or the unite of the pieces fails, depending on round-off in the third digit of the pitch or the
centre (about half of the pitch/centre combinations tried failed, and the 7-ring decks all did).

**What is built** (`op.rs::build_hex`, no prototype copies yet):
1. every element is cut alone: the brick of its hexagon (10% larger) cut by what its cells' regions use
   (its six walls, the layer walls, pin cylinders, enclosing surfaces), as the rectangular prototypes are;
2. the rest of the deck is cut as before, but the cells of a hex lattice's `outer` universe are cut with
   `PCell::core`, the region without the exclusion of the array (the clips and the cell's own region), so no
   hex wall is a cutter there;
3. the array is a union of whole prisms (`partition::hex_prism`: one brick cut by the six walls of that one
   hexagon, all layers of a column in one prism), united per connected component, and subtracted from the
   cells of 2 (`model.subtract` semantics with `keep`);
4. everything is merged (`merge`), so the faces the prisms share with the elements are single faces.

**Cells that abut the array in a z plane** (a slab above or below the layers; `tests/it/hex.rs`, fixture
`slab_hex7`): the faces on the plane are imprinted pairwise, remainder body against element body. Since W5
INT-ARRANGE-LOOPS the arrangement supports a cut from an inner loop back to the same inner loop, so the slab's
contact face splits into one face per hexagon plus the outer remainder (volumes analytic to 1e-9, every
interface face shared by two volumes). The typed refusal remains only for what the kernel still refuses
(`csg.unsupported`, `hex_lattice: the kernel could not imprint ...`).

Limits, all reported or typed: a hex lattice inside the element of another is `csg.unsupported`; the gap
warning of an element reports only a hexagon its cells do not cover (volume sum against the prism); an
element crossed by a surface of the enclosing cell is cut by it, and the part beyond is not in the array
solid's complement either, so it shows as an `import.gap` of that element. Overlaps between a rest cell and
a hex element are not detected (the rectangular `reserved` box has no hexagonal analogue); the tracker
import (`ImportedCsg::import`) does check overlaps.

Tests (`tests/it/hex.rs`): the 600 OpenMC points of `hex_x`, `hex_y`, `hex_x3d`, `hex_y3d` against the B-rep
(block and element tag), the tracker (material) and OpenMC; the frames and `frame.locate(centroid)` equal
the tags; 7 rings give 127 prisms of area `sqrt(3)/2 p^2` (volume `area h` to 1e-9, 8 faces each) and the
rest of the box in the gas, both orientations.
