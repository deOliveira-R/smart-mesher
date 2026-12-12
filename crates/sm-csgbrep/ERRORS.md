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
| `csg.unsupported` | `Unsupported` | a deck feature the builder does not implement (ellipsoids, paraboloids, hyperboloids, elliptic tori and other non-classifiable quadrics; the message names the deck surface and line), or one of three kernel limits (an allowlist; every other kernel message, even one typed `Unsupported`, is `csg.kernel`): a result that touches itself along an edge (`uniting the pieces of cell N: ... touches itself along an edge`; the importer fuses the pieces of a cell in another order to avoid it, so this remains only when every order pinches), cut curves that branch, a tangent contact (`cutting by deck surface N: tangent contact ...`) | change the deck (open or merge the touching surfaces, split the cell into separate cells), or split the cell into separate deck cells |
| `csg.invalid` | `Invalid` | the deck or an option is inconsistent: a malformed deck, `options.bounds` not a finite box, `options.bounds_x\|y\|z` not a finite interval, a lattice cell with no placed copy | fix the deck or the option named in the message |
| `csg.unbounded` | `Invalid` | a cell has no finite bound on an axis and `options.bounds` do not give one (2-D decks need `bounds_z`) | give `options.bounds` or `options.bounds_x\|y\|z` |
| `csg.too_large` | `Invalid` | the flat model would have more cells than `options.max_cells` (default 20000), for example the whole of `pwr_core` | raise `options.max_cells`, or import a part of the deck |
| `csg.overlap` | `Failed` | two cells own the same piece of space (the message names both cells by deck path and the volume of the piece) | fix the deck, or pass `options.overlap: "report"` or `"first_wins"` |
| `csg.kernel` | `Failed` | the geometry kernel refused a cut or a union with an error that is not a typed limit: an invalid result volume (the message names the deck surface being cut and the clearance hint), a projection from a sphere centre (concentric spheres, `openmc-triso-lattice`), a cone apex at the centre of a piece face, a piece left unsplit by a cut (guard), a union of several bodies | perturb the deck so the surfaces are not nearly tangent; concentric spheres and cone apexes on faces are known kernel limits (open: W6-BL-1 the shielded pocket, W6-BL-2 TRISO concentric spheres; [backlog-w6](../../docs/design/w5/backlog-w6.md)) |
| `csg.inline` | `Invalid` | an inline source is malformed base64 or over the size cap | stage the file and use `sha256` |
| `csg.bad_sha256` | `Invalid` | a `sha256` source is not 64 lowercase hex digits | fix the digest |
| `csg.input_missing` | `Invalid` | the staged blob for a `sha256` source was not found | stage it first |
| `csg.input_mismatch` | `Invalid` | the staged blob does not hash to its name | restage the file |
| `csg.utf8` | `Invalid` | `geometry.xml` or `materials.xml` is not UTF-8 text | re-save the file as UTF-8 |
| `csg.frame` | `Failed` | defining the frame of a lattice failed | report; the message carries the model error |
| `csg.tag` | `Failed` | setting a region tag failed | report; the message carries the model error |
| `csg.copy` | `Failed` | copying a lattice prototype did not give the expected bodies | report with the deck; retry with `options.reuse_lattices: false` |
| `csg.merge` | `Failed` | merging the copies of a lattice (or a hexagonal array and its surroundings) failed | report with the deck; retry with `options.reuse_lattices: false` |
| `csg.imprint` | `Failed` | imprinting the remainder on a lattice element failed | report with the deck; retry with `options.reuse_lattices: false` |

Measured outcomes of the committed decks (`tests/refusals.rs`, `tests/it/fixtures_probe.rs`):
`ex_pwr_assembly`, `ex_pwr_pin_cell`, `ex_random_ray_lattice`, `ex_random_ray_pin_cell`,
`ex_slab_mg` are `csg.unbounded` without bounds; `pwr_core` is `csg.too_large`;
`ex_random_ray_three_region_cube_with_detectors` imports (cell 8 is 15625, its pieces are fused in a non-chain order to avoid a pinch);
`ex_sphere_with_shielded_pocket` is `csg.kernel` (cutting by deck surface 1; W6-BL-1);
`openmc-triso-lattice` is `csg.kernel` (concentric spheres; W6-BL-2); `vtb-startr-openmc` is `csg.overlap`
(a genuine deck overlap of cells 33/29/25 and 33/29/26, volume 783.759). The coaxial-cylinder
probe of W4 OR-h(1) (radii 0.4 and 0.405) imports with analytic volumes, so no dedicated
"concentric clearance" code exists: the TRISO refusal is the sphere-centre projection, not the
clearance (the same spheres 1e-4 off-centre import).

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
| `import.reuse_skipped` | info | lattice reuse was skipped because the given bounds cut into an array |
