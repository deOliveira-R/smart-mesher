# sm-csgio design (W3c-CSG-CORE)

OpenMC is the only target (ruling C6): there is no `mcnp` module and nothing in the core is
shaped after MCNP. The core is frozen after merge; `src/openmc/` (W3c-CSG-OPENMC) fills the IR.

## Pipeline

`openmc::import(geometry, materials) -> CsgIr` then `ImportedCsg::instantiate` (flatten, no
sampling) or `ImportedCsg::import` (flatten, sampled check, reject overlaps).

1. **IR** (`ir.rs`): `BTreeMap`s of surfaces (`SurfaceDef` plus boundary flag), cells (region
   `Expr`, material, universe, `Fill`), rectangular lattices, materials.
2. **DNF** (`dnf.rs`): De Morgan and distribution; contradictory terms and repeats dropped; cap
   `MAX_TERMS = 4096` per cell (`TooManyTerms { cell }`).
3. **Instantiation** (`instantiate.rs`): depth-first placement. A placed cell's region is its own
   region AND the regions of every cell it was reached through AND the box of its lattice
   element, so infinite universe cells are clipped where used. `outer` fills the container outside
   the array box. Cycles: `UniverseCycle`; depth cap 64; cell cap `ImportOptions::max_cells`
   (default `MAX_FLAT_CELLS`).
4. **Canonical order**: surfaces deduplicated by definition bytes (`-0.0` as `0.0`; planes
   normalised to a unit normal with first nonzero component positive), unreferenced surfaces
   dropped, survivors sorted by definition bytes and renumbered; literals within a term and terms
   within a region sorted; flat cells sorted by (name, terms, source). `content_hash` is computed
   on that form, so it does not depend on deck ids or text order (test `canonical.rs`).
5. **Check** (`ImportedCsg::check`): `sm_rt::check_overlaps` (default 100 000 points, 2 000
   chords, seed 0; never below the op's 10 000 and 500) over two leaves. The plain tracking leaf
   yields overlaps, an unbounded leaf and build issues; sm-rt caps its report at a few distinct
   pairs, so `<outside>` pairs must never compete for those slots. A second, check-only leaf adds
   one `<outside>` cell (the outer half-spaces of boundary-flagged surfaces that every flat cell
   uses on one side only) and yields the gaps, so space beyond a vacuum or reflective surface is not
   a gap. It is built only when such a one-sided flagged surface exists and the leaf is bounded;
   otherwise gaps come from the plain leaf. An overlap becomes `ImportError::Overlap` naming the
   deck cells and lattice elements; gaps and an unbounded leaf are warnings (`import.gap`,
   `import.unbounded`). The check leaf never reaches the tracker or `content_hash`.

## Conventions (IR level; format readers convert)

| Item | Convention |
|---|---|
| Surface sign | negative side is `f < 0` (inside a sphere or cylinder, below a plane along its normal) |
| `Fill::Universe` transform | maps a universe point `u` to `xf(u)` in the carrying cell's frame |
| Lattice element `[i, j, k]` | box from `lower_left + [i, j, k] * pitch`; `i` along +x, `j` +y, `k` +z |
| Lattice universe origin | element centre |
| Lattice `universes` order | `i` fastest, then `j`, then `k` (readers reverse any top-to-bottom row order) |
| Infinite pitch | allowed on an axis with one element; no clip there, centre coordinate 0 |
| `outer` universe | IR core: placed once with the lattice frame origin, fills container minus array box. OpenMC instead looks `outer` up in the frame of each virtual out-of-range element, i.e. tiles it at the lattice pitch (`outer_structured`); the OpenMC reader therefore accepts only a position-independent `outer` (cells without region, recursively) and refuses the rest as Unsupported |
| Region names (C9) | material `name` if non-empty, unique, not `void`, not another material's fallback; else `material_<id>`; no material is `void`; override map wins; two materials with one name is an error |
| Boundary flags | vacuum: `Respond(Vacuum)`; reflective: `Reflect` (warning `import.reflective_curved` unless planar); white: `Respond(White)`; others: default vacuum |

The OpenMC reader confirmed (against OpenMC itself, ruling C7) the lattice row order, the
rotation convention and the `outer` frame; see "OpenMC reader" below.

## Known limits

* The gap check samples the bounding box of the placed cells (or `ImportOptions::bounds`). Space the
  deck leaves open outside that box, for example a lattice container outside an array without
  `outer`, is not examined unless the container is given as `bounds`.
* Sampling cannot prove disjointness; a thin overlap sliver can be missed.
* The overlap finding's cell indices are read from the check's message (`cells {a} and {b}`) because
  `sm_rt::check_overlaps` returns no structured indices. `world.rs` pins the format in a unit test;
  an unparsable message becomes a `Build` error, never a lost finding.
* A lattice flattens to N copies of its universe cells; cold locate is O(cells).
* Periodic boundaries and DAGMC universes are not in the IR. Hex lattices are (ACR-CSG-HEXIR, W4-CSG-HEX,
  "Hexagonal lattices" below) and are flattened into hexagonal prisms.

## Refusal list (core)

Undefined surface, material, universe or lattice; a universe that contains itself; DNF over 4096
terms; more than `max_cells` flat cells; malformed lattices (zero dimensions, wrong universe
count, non-positive pitch); a deck with no cell left; check effort below the op's defaults.

# OpenMC reader (W3c-CSG-OPENMC)

`src/openmc/` (`mod.rs` walk and lattices, `surfaces.rs`, `region.rs`, `xform.rs`) reads
`geometry.xml` and an optional `materials.xml` with `roxmltree` (DTDs refused, element depth capped
at 64 by a pre-scan, 8 M nodes, 256 MiB of text). Every field is accepted as an attribute or as a
child element. Errors carry the 1-based line (`Parse { line, col }`, `Unsupported { line }`,
`Invalid("line N: ...")`).

## Confirmed against OpenMC itself (ruling C7)

`tests/fixtures/openmc/gen.py` builds small models, writes `geometry.xml` and `materials.xml`, and
asks OpenMC 0.16.0 (the `openmc` conda env's python) what is where on exactly those files:
`openmc.lib.find_cell` at 600 random points, and chords (each ray stepped at 0.002 and every cell
change bisected to about 1e-12). No nuclear data is configured on this machine, so the models use
materials with a one-group dummy multi-group library written on the fly (`openmc.MGXSLibrary`,
`energy_mode = multi-group`); `openmc.lib.init` then accepts the committed XML (the committed
`materials.xml` lacks only the `<cross_sections>` line the oracle run adds). The answers are
committed as `oracle.json`; `tests/it/openmc_oracle.rs` compares the import against them (material at
every point; chord per material to 2e-9) and needs no OpenMC. Mutating the lattice row order or
the rotation transpose in the reader fails five of the eleven oracle tests.

| Item | Convention (confirmed by fixture) |
|---|---|
| Surface sense | negative side is `f < 0` for every type; cones are the double cone, quadrics keep `f` as written, `plane A B C D` is `Ax+By+Cz-D` (`surfaces`) |
| Cylinder, cone, torus coefficients | `x-cylinder y0 z0 r`, `y-cylinder x0 z0 r`, `z-cylinder x0 y0 r`; the general `cylinder` and `cone` types are not OpenMC geometry.xml types (OpenMC 0.16.0 Python writes a quadric, its C++ layer has no such type) and are refused as Unsupported; `x-cone x0 y0 z0 R^2`; tori `x0 y0 z0 A B C` with `B == C` (`surfaces`) |
| Region grammar | `~` over juxtaposition (and) over `\|`; `+n` and `n` are the positive side; parentheses nest (`grammar`) |
| Lattice `universes` text | layers `k` from the lowest `z` up; within a layer rows from the highest `y` down; each row left to right in `+x` (`lattice2d`, `lattice3d`) |
| Lattice element | box from `lower_left + [i,j,k] * pitch`; the universe's origin is the element centre; a 2-D lattice has no `z` extent (`lattice2d`, `lattice3d`) |
| `outer` | a homogeneous `outer` fills the container outside the array box (`lattice2d`, `lattice_xf`; these cannot see an origin). A structured `outer` is tiled at the lattice pitch by OpenMC (`outer_structured`, OpenMC 0.16.0 `find_cell`), which the reader does not reproduce: Unsupported |
| `translation t`, `rotation M` | OpenMC's `u = M (r - t)` from cell frame `r` to the filled universe frame `u`; the IR transform is `r = M^T u + t` (`rotations`, `translated`) |
| `rotation` angles | three angles `(phi, theta, psi)` in degrees give `M = Rz(-psi) Ry(-theta) Rx(-phi)`; nine entries are `M` row-major (`rotations`: single-axis, three-axis, negative angles, the matrix form) |
| Nested fills | the transforms compose outer to inner as in OpenMC (`nested`) |
| Lattice in a transformed cell | the lattice frame is the cell frame after the transform (`lattice_xf`) |
| Root universe | the one universe no cell, lattice element or `outer` fills (OpenMC's Python API writes `universe="1"` for its root, so `0` is not assumed) |
| Void | `material="void"` (a cell with no material and no fill is an error) |

To rerun: `gen.py [--out DIR] [MODEL ...]` with that python; it writes `<model>/geometry.xml`,
`materials.xml` and `oracle.json` and leaves nothing else behind (OpenMC runs in a temporary
directory, one subprocess per model). Ray origins are nudged 5e-3 into the model because a start on
a surface is ambiguous in every code.

## Names and materials

Region names follow C9 (`names.rs`): the material `name` of `materials.xml` when non-empty and
unique, else `material_<id>`; `void` for void cells; `ImportOptions::material_names` renames. Without
`materials.xml` every material id a cell uses becomes an unnamed material. Densities, nuclides,
`temperature` and `volume` are dropped and listed in `CsgIr::dropped`. A material named `void` gets
`material_<id>` (that name is the void region's).

## Single-file `model.xml` (W5 INT-MODELXML)

`openmc::import_model(text)` reads OpenMC's `<model>` root (what `Model.export_to_model_xml` writes):
`<geometry>` and `<materials>` like the two files, everything else (`<settings>`, `<tallies>`,
`<plots>`, ...) is not read. `openmc::import` dispatches on the root, so a `<model>` text passed as the
geometry works wherever a `geometry.xml` does (`smcsg`, `model.import_openmc`); its own `<materials>`
wins, the second argument is used only when the model has none. A `<model>` without `<geometry>` is
`Invalid` naming it. The unread children are one `CsgIr::dropped` entry (prefix
`import.ignored: `); `ImportedCsg::instantiate` turns it into one `import.ignored` warning and keeps it
out of `ImportReport::dropped`. No IR type changed, and no hash of a two-file deck moved.
Fixtures: `tests/fixtures/openmc_model/<name>/` (`gen_model.py`: the model.xml and the same model as
two files, all nine `openmc.examples` decks), `tests/fixtures/openmc/ex_<name>/` (the eight small ones
with an oracle, `gen.py`) and `tests/fixtures/openmc_hex/slab_hex7/` (`gen_hex.py`).

## Refused (`Unsupported` with element and line)

`dagmc_universe` (`hex_lattice` is read, see "Hexagonal lattices"), other geometry elements, periodic boundaries, a `material` list,
tori with `B != C` or `A <= B`, general `cylinder`/`cone` surfaces, a lattice `outer` with position-dependent cells, unknown surface types, a lattice used as an element or as the
`outer` of another lattice (the IR holds universes there), rotation matrices that are not proper
orthonormal. Invalid: duplicate ids, wrong coefficient or `universes` counts, a cell with both or
neither of `fill` and `material`, translation or rotation on a material cell, bad regions, zero or
several root universes.

## Differences from the draft (`drafts/csg-import.md`)

* Acceptance 17: an oversize pin (r = 1.2 in a pitch 2 lattice) is not an overlap. OpenMC looks a
  point up only inside its own element, so the spill is clipped; the importer does the same
  (`openmc_reader.rs`, `oversize_pins_are_clipped_...`).
* Acceptance 19: the fallback region name is `material_<id>` (C9), not `m<id>`.
* Multi-row lattices and multi-axis rotations are supported, not refused: both are confirmed.

# Hexagonal lattices (ACR-CSG-HEXIR, ruling D8)

The IR gained `HexLattice` (`ir.rs`), kept in `CsgIr::hex_lattices` next to the rectangular
`lattices`; the two share one id space, and a cell reaches either through `Fill::Lattice { id }`
(no new `Fill` variant, so no existing `match` on `Fill` changes). This is an additive change to the
frozen core, approved by the orchestrator as ACR-CSG-HEXIR; W4-CSG-HEX (W4c) adds the flattening below.

| Item | Convention |
|---|---|
| `pitch` | flat-to-flat, which is also the neighbour centre distance; `z_pitch` is the layer pitch (`INFINITY` without z extent, i.e. no `n_axial` in the deck) |
| `orientation` | `X` = OpenMC `orientation="x"`: rows along x, flats at `x = +-p/2` of the centre; `sm-rt-api` `LatticeKind::Hex`, `sm-model-api` `HexOrient::XRows`. `Y` = `"y"` (OpenMC's default): rows along y, flats at `y = +-p/2`; `LatticeKind::HexYRows`. Same map as `crates/sm-rt/DESIGN.md` "Index map to OpenMC 0.16.0" |
| Axial `(q, r)` | centred, `max(abs q, abs r, abs(q + r)) < n_rings`; OpenMC's own path index `l50(q, r)` (`determine_paths`); sm-rt's array index is `(i, j) = (q + n - 1, r + n - 1)` for `n` rings |
| Element centre | `X`: `center + p (q + r/2, sqrt(3)/2 r)`; `Y`: `center + p (sqrt(3)/2 q, r + q/2)`; z of layer `k`: `center.z + z_pitch (k + 1/2 - n_axial/2)` (no z for a lattice without z extent). sm-rt places layer `k` at `origin.z + k z_pitch`: take `origin.z = center.z - z_pitch (n_axial - 1)/2` when mapping |
| Universe origin | the element centre |
| `universes` order | OpenMC (Python API) order: layer `k` from the lowest z up (confirmed: the oracle's layer 0 is below layer 1); within a layer ring 0 (outermost, radius `n - 1`) to ring `n - 1` (the centre element); within a ring from OpenMC's start position, clockwise |
| Ring start and walk | radius `R = n - 1 - ring`; start `(R, 0)` for `X`, `(0, R)` for `Y`; `R` steps along each of the six directions `X`: `(0,-1) (-1,0) (-1,1) (0,1) (1,0) (1,-1)`, `Y`: `(1,-1) (0,-1) (-1,0) (-1,1) (0,1) (1,0)`; a ring holds `6R` elements, the centre 1; a layer `3n(n-1)+1` (`HexLattice::ring_axial`, `ring_position`, `flat_index`, `universe_at`) |
| `geometry.xml` text | OpenMC writes a row picture, not ring order: `X`: rows from the highest y down, each left to right (`r` descending, `q` ascending); `Y`: picture lines from the highest y down (`2r + q` descending), each left to right (`q` ascending); layers from the lowest z up. The reader converts it to ring order (`hex_text_order`) |
| `n_axial` | present means three-dimensional (OpenMC): `pitch` has 2 values, `center` 3, `n_axial >= 1` (1 allowed); absent: `pitch` 1 value, `center` 2, one layer without z extent |
| `outer` | homogeneous, as for the rectangular lattice (position-dependent: Unsupported) |
| Out-of-array points | OpenMC's `outer`; without `outer` OpenMC aborts at such a point |

## Reader entry points, flattening and guards (W4-CSG-HEX)

* `openmc::import` reads `<hex_lattice>` (both orientations, `n_axial >= 1`) into `CsgIr::hex_lattices`.
  `openmc::import_hex` is kept as an alias of it (W4-0c review item: the two entries were merged; every
  caller, `sm-csgbrep`, `smcsg`, `sm-rt-bench` and the census probe, now reads hex decks). Rectangular
  decks are read exactly as before (`content_hash_golden.rs`).
* `ImportedCsg::instantiate` places a hex lattice: element `(q, r, k)` is the intersection of its six
  walls and (with z extent) its two layer walls, the universe is placed at the element centre, the path
  element of a flat cell is `[q, r, k]`. The three wall directions are `HexLattice::wall_normal`; the
  wall of an element is at `pitch * m / 2` from the lattice centre with `m = HexLattice::wall_m(..) -+ 1`
  (an exact integer), so two neighbours compute the wall they share from the same integer and the planes
  are bit-identical in the flat store.
* `outer` fills the space outside the array. The union of the elements is a hexagon with a zigzag
  outline, so the outside is not `NOT(hexagon)`: it is the `6 n` hexagons of the first ring outside
  (`HexLattice::outside_ring`), the space beyond the six hull planes (the wall normals of the other
  orientation at `sqrt(3)/2 n p`, through the centres of those hexagons: `hull_normal`, `hull_offset`) and
  the space beyond the layers. No element of a further ring reaches the hull; tested against a brute-force
  locator on `n = 1, 2, 7` (`tests/it/openmc_hex.rs::the_outer_universe_fills_exactly_...`) and against
  OpenMC at 600 points per fixture (about a third of the `outer` points are in notches).
* Guards: `HexLattice::ring_len` is 0 and `flat_index` is `None` for a ring, position or layer out of
  range (no underflow); `ring_position` is a closed form (`O(1)`, six sides), `ring_offset` replaces the
  per-element sum, and `elements_per_layer` saturates. A hostile `n_rings` costs no more than its
  `universes` text.

## Hash

`ImportedCsg::content_hash` is byte-identical to before for every rectangular deck (golden test
`content_hash_golden.rs`, macOS arm64, plus `import_hex == import` on every fixture). A hex deck's
section is `CsgIr::hex_section_hash() -> Option<ContentHash>`: `None` when `hex_lattices` is empty
(rectangular decks never emit it), else a hash over tag `csgio.hex.v1` and, per lattice in id order,
orientation, rings, layers, pitches, centre, `outer` and the universes in OpenMC order. The flat model of
a hex deck appends this section to its `content_hash` only when it is `Some` (`ImportedCsg::content_hash`).

## Confirmed against OpenMC 0.16.0 (ruling C7)

`tests/fixtures/openmc_hex/gen_hex.py` (run with the `openmc` conda env's python) writes `geometry.xml`,
`materials.xml` and `oracle.json` for `hex_x`, `hex_y` (3 rings, 19 elements) and `hex_x3d`, `hex_y3d`
(3 rings, 2 layers), every element its own universe, the lattice off-centre. Before writing, the script
asserts against OpenMC: the path indices of every element (`determine_paths`) equal the ring/position map
above, the layer index equals `k`, and `find_cell` at each element centre (formulas above) is that
element's cell. `tests/it/openmc_hex.rs` (no OpenMC needed) checks the reader's ring-order reading of the row
picture, the index map and the centres against the recorded values, and an independent brute-force locator
over the IR (hexagon test against every element centre) against `find_cell` at 600 points per model
(uniform and within 5e-3 of flats and corners; points within 1e-9 of a face are skipped). Swapping the
`Y` centre formula fails two of the ten tests.

W4-CSG-HEX adds, in `tests/it/openmc_hex.rs`, the same 600 points against the flattened deck and the analytic
tracker (`the_flattened_hex_deck_agrees_with_openmc_at_every_oracle_point`: the material at every point
OpenMC answered at, the fuel disc of every element centred on its element, and the `(q, r, k)` of every
fuel cell). The OpenMC evidence is the fixtures `gen_hex.py` made for ACR-CSG-HEXIR (no new generator).
`crates/sm-rt/DESIGN.md` uses the same orientation map (`LatticeKind::Hex` = x-rows = `HexOrientation::X`,
`HexYRows` = y-rows = `Y`); `sm-csgbrep` writes the frame with `HexOrient::XRows` / `YRows` accordingly.
