# sm-csgbrep error and diagnostic codes (`csg.*`, `import.*`)

Every code below is stable. A test (`tests/it/errors_catalogue.rs`) greps the sources for each
quoted `"csg.<code>"` and `"import.<code>"` and fails when one is missing here (or when this
file lists a code the sources no longer raise). An error fails `model.import_openmc` with the
text `<code>: <message>`; the message names the deck surface, cell or line it is about.
The reader's own refusals (`sm-csgio`, text unchanged) arrive as `csg.unsupported` (a feature,
with the deck line) or `csg.invalid` (a malformed deck).

## Errors

| Code | Op error kind | Raised when | What to do |
|---|---|---|---|
| `csg.unsupported` | `Unsupported` | a deck feature the builder does not implement (ellipsoids, paraboloids, hyperboloids, elliptic tori and other non-classifiable quadrics; the message names the deck surface and line), or one of three kernel limits (an allowlist; every other kernel message, even one typed `Unsupported`, is `csg.kernel`): a result that touches itself along an edge (`uniting the pieces of cell N: ... touches itself along an edge`; the importer fuses the pieces of a cell in another order to avoid it, so this remains only when every order pinches), cut curves that branch, a tangent contact (`cutting by deck surface N: tangent contact ...`), or an incomplete imprint (`bool.imprint_incomplete` of the kernel, in a lattice or hexagonal-array import). The kernel's limits are recognised by their `BooleanError` variant (W6-0b part 2), not by text | change the deck (open or merge the touching surfaces, split the cell into separate cells), or split the cell into separate deck cells |
| `csg.invalid` | `Invalid` | the deck or an option is inconsistent: a malformed deck, `options.bounds` not a finite box, `options.bounds_x\|y\|z` not a finite interval, a lattice cell with no placed copy | fix the deck or the option named in the message |
| `csg.unbounded` | `Invalid` | a cell has no finite bound on an axis and `options.bounds` do not give one (2-D decks need `bounds_z`) | give `options.bounds` or `options.bounds_x\|y\|z` |
| `csg.too_large` | `Invalid` | the flat model would have more cells than `options.max_cells` (default 20000), for example the whole of `pwr_core` | raise `options.max_cells`, or import a part of the deck |
| `csg.overlap` | `Failed` | two cells own the same piece of space (the message names both cells by deck path and the volume of the piece) | fix the deck, or pass `options.overlap: "report"` or `"first_wins"` |
| `csg.kernel` | `Failed` | the geometry kernel refused a cut or a union with an error that is not a typed limit: an invalid result volume (the message names the deck surface being cut and the clearance hint), a cone apex at the centre of a piece face, a piece left unsplit by a cut (guard), a union of several bodies | perturb the deck so the surfaces are not nearly tangent; cone apexes on faces are known kernel limits (open: W6-BL-1 the shielded pocket; W6-BL-2 TRISO concentric spheres is fixed in sm-boolean; [backlog-w6](../../docs/design/w5/backlog-w6.md)) |
| `csg.inline` | `Invalid` | an inline source is malformed base64 or over the size cap | stage the file and use `sha256` |
| `csg.bad_sha256` | `Invalid` | a `sha256` source is not 64 lowercase hex digits | fix the digest |
| `csg.input_missing` | `Invalid` | the staged blob for a `sha256` source was not found | stage it first |
| `csg.input_mismatch` | `Invalid` | the staged blob does not hash to its name | restage the file |
| `csg.utf8` | `Invalid` | `geometry.xml` or `materials.xml` is not UTF-8 text | re-save the file as UTF-8 |
| `csg.frame` | `Failed` | defining the frame of a lattice failed | report; the message carries the model error |
| `csg.tag` | `Failed` | setting a region tag failed | report; the message carries the model error |
| `csg.copy` | `Failed` | copying a lattice prototype did not give the expected bodies | report with the deck; retry with `options.reuse_lattices: false` |
| `csg.merge` | `Failed` | merging the copies of a lattice (or a hexagonal array and its surroundings) failed, or the last merge of the import left a pair of vertices, edges or faces `Conflict` (the merge would be invalid) or `Overlapping` (coincident faces whose outlines differ: the imprint did not match them); the message names the two entities and their deck cells (W6-0b part 2). Where it fired in W6-0b (BEAVRS assembly, a mixed rectangular/hexagonal deck) the deck was valid: the importer had not imprinted two neighbouring lattice elements on each other, an import limit. The BEAVRS assembly no longer fires it (W6-BL-26): the prototypes of a rectangular lattice get one shared subdivision of their walls before they are copied (`walls.rs`), so copies of one universe and of different universes that differ only in wall vertices conform. It still fires for two universes whose walls differ in geometry (another face layout, not only another subdivision), and for the mixed rectangular/hexagonal deck. Not judged: an `Overlapping` face pair where either face has an inner loop (sm-boolean's overlap test reads outer loops only), so a mismatch on a holed face is still imported with open faces | retry with `options.reuse_lattices: false` (gives a conformal import for a rectangular lattice; the message offers it only on the rectangular lattice-copy path, not for a hexagonal array or a mixed rectangular/hexagonal deck, where it does not help); else report with the deck |
| `csg.imprint` | `Failed` | imprinting the remainder on a lattice element (or a hexagonal element) failed with an error that is not a typed kernel limit; the limits (an incomplete imprint, tangent contact, a pinched result, branching cuts) are `csg.unsupported` | report with the deck; retry with `options.reuse_lattices: false` |

Measured outcomes of the committed decks (`tests/refusals.rs`, `tests/it/fixtures_probe.rs`):
`ex_pwr_assembly`, `ex_pwr_pin_cell`, `ex_random_ray_lattice`, `ex_random_ray_pin_cell`,
`ex_slab_mg` are `csg.unbounded` without bounds; `pwr_core` is `csg.too_large`;
`ex_random_ray_three_region_cube_with_detectors` imports (cell 8 is 15625, its pieces are fused in a non-chain order to avoid a pinch);
`ex_sphere_with_shielded_pocket` is `csg.kernel` (cutting by deck surface 1; W6-BL-1);
`openmc-triso-lattice` imports (it was `csg.kernel`, concentric spheres, until the W6-BL-2 fix; W6-0b part 2); `vtb-startr-openmc` is `csg.overlap`
(a genuine deck overlap of cells 33/29/25 and 33/29/26, volume 783.759). The coaxial-cylinder
probe of W4 OR-h(1) (radii 0.4 and 0.405) imports with analytic volumes, so no dedicated
"concentric clearance" code exists (concentric spheres import with analytic shells since W6-BL-2).

## Notes (diagnostics, the import succeeded)

| Code | Severity | Meaning |
|---|---|---|
| `import.partition` | info | work counters of the build: kernel cuts, pieces, unions, volumes, lattice reuse |
| `import.regions` | info | the region names (blocks) created |
| `import.gap` | warning | a piece no cell owns inside the bounds was dropped (it is not part of the model) |
| `import.overlap` | warning | with `options.overlap: "report"`, two cells own a piece; kept by the first |
| `import.reflective_curved` | warning | a reflective surface is not planar; reflection is exact on planes only |
| `import.lattice_rotated` | warning | a lattice is placed with a rotation; its frame cannot describe it |
| `import.lattice_multi_placement` | info / warning | a lattice is placed several times (warning when the parents differ) |
| `import.merge_near` | warning | the last merge of a lattice or hexagonal-array import found pairs of vertices, edges or faces closer than the model's merge limit but farther than its tolerance; they were left unmerged (one note per rank, with the count and the first pair) |
| `import.reuse_skipped` | info | lattice reuse was skipped because the given bounds cut into an array |

## Kind and text changes (W6-0b part 2)

| Where | Before | After |
|---|---|---|
| hex-lattice imprint of a cell that abuts the array in a z plane (`op.rs`) | any kernel error was `csg.unsupported` (`Unsupported`) with the text `hex_lattice: the kernel could not imprint a cell that abuts the lattice in a z plane on the hexagons: {e}` | the typed limits are `csg.unsupported` (`Unsupported`), every other cause is `csg.kernel` (`Failed`); text `hex_lattice: imprinting a cell that abuts the lattice in a z plane on the hexagons: {e}` |
| lattice and hex-element imprints (`csg.imprint`) | every error was `csg.imprint` (`Failed`), text `imprinting ...: {e}` | typed kernel limits (incomplete imprint, tangent contact, pinched result, branching cuts) are `csg.unsupported` (`Unsupported`); the rest stays `csg.imprint` (`Failed`); text unchanged |
| `kernel()` limits (`partition.rs`) | `BooleanError::Unsupported(text)` matched on `PINCHED_RESULT` and the prefix `the cut curves branch` | `BooleanError::PinchedResult`, `BranchingCuts`, `TangentContact` and `ImprintIncomplete`; an untyped `Unsupported` with the same text would now be `csg.kernel` (none is raised) |
