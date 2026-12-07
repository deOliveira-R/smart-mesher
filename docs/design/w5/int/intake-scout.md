# W5 intake scout: where the reference corpus stops on the way to a polyhedral mesh

Scope: E1 themes "Better transport meshes" and "Geometry intake" (user rulings of 2026-12-07). Base commit `673fd1b` (W4 merged). Every number below was measured by running the models through `smesh --json run` scripts; the scripts are in `docs/design/w5/int/intake-scout-scripts/` (they hold scratchpad paths and need editing to rerun). Raw result JSON (6 MB) is not committed.

## Method

- Binary: `cargo build --release -p sm-cli` (release profile, macOS arm64, one build in the worktree `target/`, removed before returning). Times are release times; debug is slower. Three models ran in parallel, so times carry load noise.
- Inputs (102 runs, 93 rankable): the W4 reference corpus as built in `~/.cache/smart-mesh/refcorpus` (25 geometry models: 14 OpenMC decks, 11 STEP; `vtb-sefor-core-mesh` is a MOOSE input, not geometry, and is not run); the STEP and OpenMC fixtures already in the repo (7 `sm-testkit` STEP, 17 + 10 hostile `sm-cadio` STEP, 25 `sm-csgio` decks; the 2 `sm-rt/tests/fixtures/openmc_hex` decks differ from the `sm-csgio` copies at line 42 and were not run); the 9 model builders of `openmc.examples` in the conda env (OpenMC 0.16.0), exported as `geometry.xml` (9 decks) and as `model.xml` (9 probes, not ranked). User models were not used.
- STEP stages (fresh session each): `model.import_step` strict; `model.import_step {repair: "tolerant"}`; `model.heal_check` then `model.heal` then `heal_check` again; then `mesh.auto` (strategy `default`, no size set) + `mesh.run` + `mesh.validate`; then `mesh.auto {strategy: "tet"}` + `mesh.run` + `mesh.to_poly` (barycentric) + `mesh.validate`, on the raw import and on the healed import. The base import is strict, or tolerant where strict refused.
- OpenMC stages: `model.import_openmc` with default options; the same two mesh chains; where the first refusal was `csg.unbounded`, a second pass with `options.bounds` (infinite axes replaced by +-10 on z and +-max(12, 1.5 x finite extent) on x/y).
- "Default size" means no `mesh.size`, no `mesh.default_size`, no intervals. A second variant per model sets `mesh.default_size(function: "curvature", params: {tol: s/200, h_max: d/8})` with `s` the smallest bbox extent of any volume and `d` the model diagonal; this is my choice of setting, not a recommended default. Timeouts: 300 s (first pass), 240 s (curvature pass and bounds pass).
- Raw result JSON of this run: `/private/tmp/claude-501/s/606246766085/scratchpad/w5-scout-intake-results.json` (first pass, 102 models), `.../w5-scout-intake-results-bounds.json` (bounds pass), `.../w5-scout-intake-feat.json` (feature probes).
- Not covered: sheets, assemblies with several placements (the STEP fixtures that have them are included), DAGMC `.h5m` input (no importer exists), Linux, debug build, pass/fail of `mesh.run` quality beyond the op's own gate and `mesh.validate`.

## Headline numbers

- STEP intake itself is sound on this corpus: strict import accepts 9 of 11 corpus STEP and 16 of 17 good `sm-cadio` fixtures; `repair: tolerant` accepts all 11 and 17. The 3 strict refusals (`step-dirty-open-shell`, `step-dirty-tol-edge`, `cadio-sheet_open_box`) all say `step.no_solids` ("the file contains no solid"), not an open-shell code, and all 3 import after `repair: tolerant`.
- OpenMC B-rep import accepts 5 of 14 corpus decks with default options; 9 refuse. After supplying `options.bounds` a further 4 import (3 hex decks, `beavrs-pin`), which makes 9 of 14.
- **Meshing is the wall, not import.** At default size, 0 of 14 corpus OpenMC decks reach a polyhedral mesh, even when imported (9 of 14 import with `options.bounds` where needed). With curvature sizing, still 0 of 14 within 240 s. In total, 44 inputs that import cleanly (or after the repair/bounds fix) fail the default-size tet -> poly chain; with curvature sizing 9 of those 44 pass, 13 time out at 240 s, 13 fail the 12 degree surface-triangle gate, 4 hit the apex/pole refusal, 3 coincident points, 1 non-manifold tetmesh surface, 1 `mesh.to_poly` refusal.
- `model.heal` changed exactly one corpus model: `step-dirty-gap` (16/24/12/2 -> 12/20/11/2 entities, `gap_near` 1 -> none). It left `small_edge`, `small_face`, `sliver_face`, `small_hole` and `blend_candidate` findings unchanged (as documented: weld, orient, close only).
- Periodic composites (V2b) block **0** models; multi-face imprint (OR-h(2)) blocks **0** models. Neither refusal appears in any of the 93 runs, but neither is exercised by this path (see the ranking rows 16 and 17), so "0" means "not reached", not "measured absent".

## First-refusal ranking

"First refusal" = the first stage that refuses on the default path (strict STEP import or default OpenMC import, then default-size tet -> poly), exclusive: one class per model. "Anywhere" counts every model a cause blocks once earlier refusals are bypassed (repair mode, `options.bounds`); one model can appear in several rows. Counts are corpus (25) / all 93.

Classification rule: import refusals are classed by the typed code and its text. Meshing refusals are classed `default size too coarse` when the refusing face is a plain curved or thin feature with no `heal_check` flag. Rows 6 to 9 (blends, short edges, slivers, holes) are assigned **by fixture name**: each class has exactly one or two synthetic fixtures (`gen_step.py` or the testkit; no corpus STEP is a non-synthetic model), the label agrees with the model's `heal_check` flag (`blend_candidate`, `small_edge` + `small_face`, `sliver_face` + `small_edge`, `small_hole`), and the refusal persists under curvature sizing for notch, step and small-hole but not for the two blend fixtures (they pass with curvature sizing, so "blend" is a default-size effect there, not a blocker). With 1 or 2 models per class, rows 6 to 9 cannot be ordered against each other.

| rank | cause | first refusal, corpus / all | blocked anywhere, corpus / all | evidence |
|---|---|---|---|---|
| 1 | default size too coarse for curved or thin features (surface triangulation fails: min angle < 12 deg, loop < 3 nodes, coincident points) | 9 / 27 | 17 / 44 | `mesh.auto` -> `trimesh` quality or geometry failure; the same cause sits behind cause 2 for 7 of its 9 decks (once bounds are given; the 2 `ex-random_ray_*` decks stop at cause 10 first) and behind rows 6 to 9 (see section "Default size") |
| 2 | unbounded CSG (z or hex extent infinite, needs `options.bounds`) | 4 / 9 | 4 / 9 | `csg.unbounded`: `beavrs-pin`, 3 hex decks, `ex-pwr_pin_cell`, `ex-pwr_assembly`, `ex-random_ray_*` (2), `ex-slab_mg` |
| 3 | unsupported surface types in the B-rep import (sphere, cone, torus: "cut tool" missing) | 2 / 10 | 2 / 10 | `csg.unsupported: ... needs the sphere cut tool (W4-BOOL-TOOLS)`; 4 of the 23 public decks use a sphere (`vtb-htgr-assembly`, `openmc-triso-lattice`, `openmc-cone-torus`, `ex-sphere_with_shielded_pocket`) |
| 4 | unsupported surface types in the tet mesher (apex or pole, torus with no boundary edge) | 0 / 5 | 0 / 5 | `trimesh failed (Unsupported): surface with a pole or apex whose boundary has no collapsed edge` (cone, sphere x2, frustum with curvature); `degenerate input: boundary has zero length` (torus, frustum at default) |
| 5 | tolerance gaps and displaced faces (open shells) | 2 / 3 | 2 / 3 | strict `step.no_solids`; all 3 recovered by `repair: tolerant`; `step-dirty-gap` (`gap_near`) imports and meshes without any refusal and is fixed by `model.heal` |
| 6 | blends | 1 / 2 | 1 / 2 | `step-dirty-fillet`, `testkit-box_fillet1`: tri min angle 8.049 deg at default size; both pass with curvature sizing (0.78 s, 0.46 s). `cadio-block_fillet_nurbs` (a NURBS fillet) passes at default |
| 7 | short edges | 1 / 1 | 1 / 1 | `step-dirty-notch` (`small_edge` 9, `small_face` 3): min angle 0.006 deg default, 0.029 deg with curvature |
| 8 | sliver faces | 1 / 1 | 1 / 1 | `step-dirty-step` (`sliver_face` 2, `small_edge` 4): 0.006 deg default, 0.017 deg curvature |
| 9 | holes | 1 / 1 | 1 / 1 | `step-dirty-small-hole` (`small_hole` r 1e-3): 5.711 deg default; with curvature the tet mesher fails inside (`tetmesh (Internal): surface is non-manifold: edge [60, 458] shared by more than two triangles on Face#7`) |
| 10 | cylinder patch does not wrap (B-rep kernel) | 1 / 1 | 1 / 3 | `csg.kernel: cutting by deck surface N: ... the cylinder tool cuts a patch that does not wrap around it`: `vtb-startr-openmc` (surface 37; unchanged with padded bounds), then `ex-random_ray_lattice` and `ex-random_ray_pin_cell` once bounds are given (the `ex-random_ray_*` decks have 8 `plane` and 5 `z-cylinder` surfaces) |
| 11 | other: scale cap (flat model > 20000 cells) | 1 / 2 | 1 / 2 | `beavrs-core-2d`, `ex-pwr_core` (`csg.invalid`); out of W5 theme (full-core scale) |
| 12 | other: distributed material (`material="10 11 ..."`) | 1 / 1 | 1 / 1 | `vtb-htgr-assembly`: `csg.unsupported: cell 20733: a material list`; behind it the deck also has periodic boundaries and spheres (TRISO) |
| 13 | other: kernel union invalid | 0 / 1 | 0 / 1 | `ex-random_ray_three_region_cube_with_detectors`: `csg.kernel: uniting the pieces of cell 8: the unite result volume is invalid (open shell, non-positive volume or failed validation)` |
| 14 | other: structured lattice `outer` | 0 / 1 | 0 / 1 | `fx-outer_structured` (typed `csg.unsupported`, known) |
| 15 | other: malformed STEP (typed refusals as designed) | 0 / 9 | n/a | 9 of 10 hostile `sm-cadio/bad` files refused with a typed `step.*` code, 1 (`no_units`) imports with a `step.units` warning |
| 16 | periodic composites (V2b) | 0 / 0 | 0 / 0 | not exercised by this path: composites are made by virtual-topology ops that import, heal and mesh do not call, so no run could reach the refusal; the plan trigger ("periodic composites dominate") is not supported by intake data |
| 17 | multi-face imprint (OR-h(2)) | 0 / 0 | 0 / 0 | not exercised: no corpus deck has a slab abutting a hex lattice (text search for `imprint` in all results: 0 hits); `fx-hex_x3d`, `fx-hex_y3d` import (77 volumes) |
| - | concentric clearance (OR-h(1), as named) | 0 / 0 confirmed | - | `vtb-startr-openmc` is the OR-h(1) model. The refusal is on surface 37, the outermost vacuum cylinder (not a concentric pair), and is unchanged with `options.bounds` padded to +-35 and +-40 xy (so it is not a bounding box tangent to the cylinder); a lone vacuum cylinder with two z planes imports with default and with padded bounds; a cylinder crossing the box reproduces the message. Clearance trouble in later cuts is not excluded: the first error stops the import |
| - | no refusal on the default path | 1 / 19 | - | corpus: `step-dirty-gap`. The 19 include `cadiobad-no_units` (imported, never meshed) and `testkit-loft_bspline` (default hex-first mesh refused, tet chain passes, curvature variant timed out) |

Prerequisite note for the E1 rulings: causes 1, 3, 4 and 10 are in "Better transport meshes" and "Geometry intake" directly; cause 2 and 12 are intake; cause 11 is the excluded full-core-scale theme (not a prerequisite of anything above). Fixing intake alone does not produce a mesh: with the intake fixes applied (bounds, repair), 0 of the 14 corpus OpenMC decks reach a polyhedral mesh until cause 1 is also addressed, so cause 1 is a prerequisite of every intake item for the transport-mesh goal.

## Default size, measured (the cause behind ranks 1 and 6 to 9; ranks 2 and 12 reach it once their own refusal is bypassed)

`fx-pin` (the 4-volume PWR pin, fuel r 0.4, gap to 0.42, clad to 0.46, water 1.26 square, z in [-2, 2], the `tools/w4_poly.smesh` deck), tet -> poly, release build:

| sizing | result |
|---|---|
| default size | refused: `trimesh` (Geometry) degenerate input: loop with fewer than 3 nodes |
| `mesh.size 1.0` | refused: min angle 0.665 deg < 12 |
| `mesh.size 0.3` | refused: min angle 5.281 deg |
| `mesh.size 0.1` | refused: min angle 10.985 deg |
| curvature tol 0.004, h_max 2.5 / 0.5 / 0.2 | refused: min angle 9.887 deg in all three |
| curvature tol 0.0025 + `mesh.size 2.0` (the `w4_poly.smesh` settings, without its per-edge intervals) | refused: loop with fewer than 3 nodes |
| `mesh.size 0.08` | passes: 30 112 polyhedral cells, 6.9 s, valid |
| `mesh.size 0.06` | passes: 57 692 cells, 14.4 s |
| `mesh.size 0.04` | passes: 141 720 cells, 38.4 s |
| `mesh.size 0.02` | timeout at 250 s |

The gap annulus is 0.02 wide in this deck. Uniform sizes 0.04 to 0.08 pass, 0.1 and above fail (the threshold between 0.08 and 0.1 was not located), 0.02 times out. The failing face is identified for `openmc-pin` (same 4-volume pin, gap 0.4 to 0.418): `Face#18`, the bottom cap at z = -10, bbox +-0.418, area 0.02184 = pi (0.418^2 - 0.4^2), the fuel-clad gap annulus. The same 4.149 deg signature (`Face#18`, or `Face#56` in the layered deck) appears in `openmc-mini-3x3`, `openmc-pin-layered`, `fx-ref_pin_h2` and the other `fx-ref_*` pins; the face was not looked up in those. `ex-pwr_pin_cell` (3 volumes, no gap annulus, 16/22/12/3) passes with curvature sizing, which is consistent with the thin annulus being the blocker. `tools/w4_poly.smesh` passes with 6 + 30 hand-set intervals per circle. Across all 44 inputs that import cleanly, the default-size failures split: 25 min-angle gate, 9 loop < 3 nodes, 5 coincident points, 3 apex/pole, 2 zero-length boundary. Clean, simple STEP fails too: `step-clean-pin` (coincident points), `step-clean-assembly-can` (0.811 deg), `step-clean-cladded-pin`, `step-clean-grid-spacer` (4.399 deg; its default hex-first attempt also dies in `pave`: "no perfect matching: 52 triangles left unmatched"), `testkit-w3a_part` (11.310 deg, 0.69 deg under the gate), `testkit-cylinder_r2_h5`.

Time of the curvature variant where it passes: `step-clean-pin` 2.5 s (20 348 tets), `step-clean-cladded-pin` 4.3 s (40 527), `step-clean-grid-spacer` 11.9 s (37 299), `testkit-torus_R5_r1` 4.1 s (29 962), `cadio-block_fillet_nurbs` 39 s for 1 891 tets, `ex-pwr_pin_cell` with bounds 17 s (147 593 tets, 39 151 poly), `ex-random_ray_three_region_cube` 40 s (20 034 tets, 34 266 poly).

## Per-model tables

Column notes: V/E/F/Vol are vertices, edges, faces, volumes after import. "default mesh" is `mesh.auto` strategy `default` + `mesh.run`; "tet -> poly" is `mesh.auto {strategy: "tet"}` + `mesh.run` + `mesh.to_poly`. Failure text is the first scheme's typed cause from the `mesh.auto` attempt list, shortened. Times in seconds.

### STEP (35 non-hostile inputs; the 13 repo fixtures that pass every stage are one row; the 10 hostile files follow)

| model | V/E/F/Vol | strict import (s) | `repair: tolerant` (s) | heal_check before -> after `model.heal` (s) | default mesh (hex-first) | tet -> poly, default size | tet -> poly, curvature size (s) | first refusal (class) |
|---|---|---|---|---|---|---|---|---|
| `step-clean-assembly-can` | 16/24/10/1 | ok (0.04) | ok (0.03) | none -> none (0.07) | ok | [Quality] tri min angle 0.811 deg < 12 | [Quality] tri min angle 4.047 deg < 12 | default size vs curved/thin feature (tri gate) |
| `step-clean-cladded-pin` | 6/9/9/2 | ok (0.06) | ok (0.12) | none -> none (0.04) | [Geometry] tri: coincident points | [Geometry] tri: coincident points | ok (4) | default size vs curved/thin feature (tri gate) |
| `step-clean-grid-spacer` | 26/39/15/1 | ok (0.03) | ok (0.03) | none -> none (0.04) | [Geometry] pave: no perfect matching: 52 triangles left unmatched | [Quality] tri min angle 4.399 deg < 12 | ok (12) | default size vs curved/thin feature (tri gate) |
| `step-clean-pin` | 2/3/3/1 | ok (0.03) | ok (0.05) | none -> none (0.04) | ok | [Geometry] tri: coincident points | ok (2) | default size vs curved/thin feature (tri gate) |
| `step-dirty-fillet` | 10/15/7/1 | ok (0.04) | ok (0.05) | blend_candidate 1 -> blend_candidate 1 (0.03) | ok | [Quality] tri min angle 8.049 deg < 12 | ok (1) | blends |
| `step-dirty-gap` | 16/24/12/2 | ok (0.03) | ok (0.03) | gap_near 1 -> none (0.03) | ok | ok | ok (0) | none |
| `step-dirty-notch` | 14/21/9/1 | ok (0.04) | ok (0.04) | small_edge 9,small_face 3 -> small_edge 9,small_face 3 (0.05) | [Quality] tri min angle 0.006 deg < 12 | [Quality] tri min angle 0.006 deg < 12 | [Quality] tri min angle 0.029 deg < 12 | short edges |
| `step-dirty-open-shell` | 8/12/6/1 | step.no_solids (no solid in file) (0.03) | ok (0.03) | none -> none (0.04) | ok | ok | ok (0) | tolerance gaps / open shell (step.no_solids) |
| `step-dirty-small-hole` | 10/15/7/1 | ok (0.04) | ok (0.05) | small_hole 1 -> small_hole 1 (0.05) | ok | [Quality] tri min angle 5.711 deg < 12 | [Internal] tetmesh: surface non-manifold | holes |
| `step-dirty-step` | 16/24/10/1 | ok (0.06) | ok (0.04) | sliver_face 2,small_edge 4 -> sliver_face 2,small_edge 4 (0.04) | ok | [Quality] tri min angle 0.006 deg < 12 | [Quality] tri min angle 0.017 deg < 12 | sliver faces |
| `step-dirty-tol-edge` | 8/12/6/1 | step.no_solids (no solid in file) (0.03) | ok (0.04) | none -> none (0.05) | ok | ok | ok (0) | tolerance gaps / open shell (step.no_solids) |
| `testkit-box_fillet1` | 10/15/7/1 | ok (0.03) | ok (0.03) | blend_candidate 1 -> blend_candidate 1 (0.03) | ok | [Quality] tri min angle 8.049 deg < 12 | ok (0) | blends |
| `testkit-cone_r2_h3` | 2/3/2/1 | ok (0.03) | ok (0.02) | none -> none (0.03) | [Unsupported] tri: pole/apex surface unsupported | [Unsupported] tri: pole/apex surface unsupported | [Unsupported] tri: pole/apex surface unsupported | unsupported surface types (apex/pole, torus) |
| `testkit-cylinder_r2_h5` | 2/3/3/1 | ok (0.04) | ok (0.02) | none -> none (0.03) | ok | [Geometry] tri: coincident points | ok (0) | default size vs curved/thin feature (tri gate) |
| `testkit-loft_bspline` | 8/12/6/1 | ok (2.80) | ok (2.83) | none -> none (12.77) | [map] not applicable: a face has 0 logical sides | ok | timeout >240s | none |
| `testkit-sphere_r3` | 2/3/1/1 | ok (0.03) | ok (0.02) | none -> none (0.03) | [Unsupported] tri: pole/apex surface unsupported | [Unsupported] tri: pole/apex surface unsupported | [Unsupported] tri: pole/apex surface unsupported | unsupported surface types (apex/pole, torus) |
| `testkit-torus_R5_r1` | 1/2/1/1 | ok (0.03) | ok (0.03) | none -> none (0.04) | [Geometry] tri: boundary zero length | [Geometry] tri: boundary zero length | ok (4) | unsupported surface types (apex/pole, torus) |
| `testkit-w3a_part` | 26/39/19/3 | ok (0.03) | ok (0.03) | none -> none (0.03) | ok | [Quality] tri min angle 11.310 deg < 12 | ok (0) | default size vs curved/thin feature (tri gate) |
| `cadio-brick_inverted` | 8/12/6/1 | ok (0.04) | ok (0.04) | none -> none (0.06) | ok | ok | ok (0) | none |
| `cadio-frustum_r2_r1_h3` | 2/3/3/1 | ok (0.03) | ok (0.03) | none -> none (0.04) | ok | [Geometry] tri: boundary zero length | [Unsupported] tri: pole/apex surface unsupported | unsupported surface types (apex/pole, torus) |
| `cadio-sheet_open_box` | 8/12/6/1 | step.no_solids (no solid in file) (0.03) | ok (0.04) | none -> none (0.04) | ok | ok | ok (0) | tolerance gaps / open shell (step.no_solids) |
| `cadio-sphere_seam_r3` | 2/3/1/1 | ok (0.02) | ok (0.02) | none -> none (0.03) | [Unsupported] tri: pole/apex surface unsupported | [Unsupported] tri: pole/apex surface unsupported | [Unsupported] tri: pole/apex surface unsupported | unsupported surface types (apex/pole, torus) |
| `cadio-*` (13 repo STEP fixtures: assembly_mapped, assembly_pins, block_fillet_nurbs, brick_2x3x4, brick_ap203, brick_faceted, brick_faceted_dup, brick_inch, brick_unstitched, brick_with_void, brick_with_void_inward, named_colored, two_bricks) | 8..32 / 12..48 / 6..24 / 1..4 | ok (0.0 to 0.2) | ok (0.0 to 0.2) | none -> none (0.04 to 0.5) | ok | ok | ok (0.2 to 39) | none |

### STEP, hostile `sm-cadio/bad` files (10)

Strict import refuses 9 with a typed code, as designed; no panic, no untyped error.

| model | strict import: first refusal | `repair: tolerant` |
|---|---|---|
| `cadiobad-cyclic_ref` | step.cycle: #171 is part of a reference cycle | step.cycle: #171 is part of a reference cycle |
| `cadiobad-dangling_ref` | step.missing_entity: #13 references #12, which does not exist | step.missing_entity: #13 references #12, which does not exist |
| `cadiobad-face_off_surface` | step.validate: the imported cells have 4 validation error(s): Face#1 (GeometryMismatch): edge Edge#5 is 5e-1 off the surface; | step.validate: the imported cells have 4 validation error(s): Face#1 (GeometryMismatch): edge Edge#5 is 5e-1 off the surface; |
| `cadiobad-no_units` | ok | ok |
| `cadiobad-open_shell` | step.open_shell: solid #155 has an open shell: edge #36 (net -1 uses), edge #41 (net 1 uses), edge #56 (net 1 uses), edge #61 ( | ok |
| `cadiobad-truncated_no_endsec` | step.truncated: unexpected end of input at 178:1: expected an entity or ENDSEC; | step.truncated: unexpected end of input at 178:1: expected an entity or ENDSEC; |
| `cadiobad-unsupported_offset_surface` | step.unsupported: #171 OFFSET_SURFACE is not supported | step.unsupported: #171 OFFSET_SURFACE is not supported |
| `cadiobad-unterminated_string` | step.syntax: syntax error at 8:26: unterminated string | step.syntax: syntax error at 8:26: unterminated string |
| `cadiobad-wrong_param_type` | step.bad_param: #93 ADVANCED_FACE parameter 3: expected an enumeration value | step.bad_param: #93 ADVANCED_FACE parameter 3: expected an enumeration value |
| `cadiobad-zero_radius_cylinder` | step.bad_param: #41 CYLINDRICAL_SURFACE parameter 2: radius must be positive | step.bad_param: #41 CYLINDRICAL_SURFACE parameter 2: radius must be positive |

### OpenMC decks (48 shown; the 9 `model.xml` probes are below)

"after `options.bounds`" lists the second import and its default-size tet -> poly result; V/E/F/Vol then come from that import. `ex-random_ray_lattice` and `ex-random_ray_pin_cell` are refused again after bounds, by the cylinder-patch kernel error.

| deck | source | V/E/F/Vol | B-rep import (s) | default mesh | tet -> poly, default | after `options.bounds` | tet -> poly, curvature (s) | first refusal (class) |
|---|---|---|---|---|---|---|---|---|
| `beavrs-assembly` | corpus | 49975/89049/50282/12043 | ok (53.6) | [Quality] tri min angle 3.604 deg < 12 | [Quality] tri min angle 3.604 deg < 12 | - | timeout >240s | default size vs curved/thin feature (tri gate) |
| `beavrs-core-2d` | corpus | - | csg.invalid: >20000 flat cells (0.1) | - | - | - | - | other import: csg.invalid: >20000 flat cells |
| `beavrs-pin` | corpus | 20/27/15/4 | csg.unbounded (0.0) | - | - | import ok (0.1 s); default tet: [Quality] tri min angle 3.604 deg < 12 | [Quality] tri min angle 4.061 deg < 12 | unbounded CSG |
| `openmc-assembly-17x17` | corpus | 4016/5758/3716/1131 | ok (0.9) | [Quality] tri min angle 3.605 deg < 12 | [Quality] tri min angle 3.605 deg < 12 | - | timeout >240s | default size vs curved/thin feature (tri gate) |
| `openmc-cone-torus` | corpus | - | csg.unsupported: cone (cut tool missing) (0.0) | - | - | - | - | unsupported surface types (sphere/cone) |
| `openmc-hex-x-7ring` | corpus | 2124/3057/1825/509 | csg.unbounded (0.0) | - | - | import ok (30.9 s); default tet: [Quality] tri min angle 2.083 deg < 12 | timeout >240s | unbounded CSG |
| `openmc-hex-y-7ring` | corpus | 2124/3057/1825/509 | csg.unbounded (0.0) | - | - | import ok (30.9 s); default tet: [Quality] tri min angle 2.083 deg < 12 | timeout >240s | unbounded CSG |
| `openmc-hex-y-mixed` | corpus | 2096/3022/1804/502 | csg.unbounded (0.0) | - | - | import ok (29.6 s); default tet: [Quality] tri min angle 2.083 deg < 12 | timeout >240s | unbounded CSG |
| `openmc-mini-3x3` | corpus | 136/194/120/35 | ok (0.1) | [Quality] tri min angle 3.605 deg < 12 | [Quality] tri min angle 3.605 deg < 12 | - | [Quality] tri min angle 4.149 deg < 12 | default size vs curved/thin feature (tri gate) |
| `openmc-pin` | corpus | 20/27/15/4 | ok (0.1) | [Quality] tri min angle 3.605 deg < 12 | [Quality] tri min angle 3.605 deg < 12 | - | [Quality] tri min angle 4.149 deg < 12 | default size vs curved/thin feature (tri gate) |
| `openmc-pin-layered` | corpus | 27/37/21/7 | ok (0.2) | [Quality] tri min angle 0.174 deg < 12 | [Quality] tri min angle 0.174 deg < 12 | - | [Quality] tri min angle 4.149 deg < 12 | default size vs curved/thin feature (tri gate) |
| `openmc-triso-lattice` | corpus | - | csg.unsupported: sphere (cut tool missing) (0.0) | - | - | - | - | unsupported surface types (sphere/cone) |
| `vtb-htgr-assembly` | corpus | - | csg.unsupported: material list (1.6) | - | - | - | - | other import: csg.unsupported: material list |
| `vtb-startr-openmc` | corpus | - | csg.kernel: cylinder patch does not wrap (0.0) | - | - | - | - | cylinder patch does not wrap (kernel) |
| `fx-deck_o` | repo sm-csgio | - | csg.unsupported: sphere (cut tool missing) (0.0) | - | - | - | - | unsupported surface types (sphere/cone) |
| `fx-disconnected` | repo sm-csgio | 16/28/16/3 | ok (0.1) | ok | ok | - | ok (0) | none |
| `fx-grammar` | repo sm-csgio | - | csg.unsupported: sphere (cut tool missing) (0.0) | - | - | - | - | unsupported surface types (sphere/cone) |
| `fx-lattice2d` | repo sm-csgio | 58/92/53/13 | ok (0.2) | [Geometry] tri: coincident points | [Geometry] tri: coincident points | - | [Geometry] tri: coincident points | default size vs curved/thin feature (tri gate) |
| `fx-lattice3d` | repo sm-csgio | - | csg.unsupported: sphere (cut tool missing) (0.0) | - | - | - | - | unsupported surface types (sphere/cone) |
| `fx-lattice_xf` | repo sm-csgio | 44/69/38/9 | ok (0.1) | [Geometry] tri: coincident points | [Geometry] tri: coincident points | - | [Geometry] tri: coincident points | default size vs curved/thin feature (tri gate) |
| `fx-nested` | repo sm-csgio | - | csg.unsupported: sphere (cut tool missing) (0.0) | - | - | - | - | unsupported surface types (sphere/cone) |
| `fx-outer_structured` | repo sm-csgio | - | csg.unsupported: structured lattice outer (0.0) | - | - | - | - | other import: csg.unsupported: structured lattice outer |
| `fx-pin` | repo sm-csgio | 20/27/15/4 | ok (0.0) | [Geometry] tri: loop < 3 nodes | [Geometry] tri: loop < 3 nodes | - | [Quality] tri min angle 9.887 deg < 12 | default size vs curved/thin feature (tri gate) |
| `fx-placed_z` | repo sm-csgio | 22/33/15/3 | ok (0.1) | [Geometry] tri: loop < 3 nodes | [Geometry] tri: loop < 3 nodes | - | [Geometry] tri: coincident points | default size vs curved/thin feature (tri gate) |
| `fx-quadric_cyl` | repo sm-csgio | 12/17/9/2 | ok (0.1) | [Quality] tri min angle 3.814 deg < 12 | [Quality] tri min angle 3.814 deg < 12 | - | to_poly: dual cell not star-shaped (OpError::Failed) | default size vs curved/thin feature (tri gate) |
| `fx-ref_assembly17` | repo sm-csgio | 4016/5758/3716/1131 | ok (0.6) | [Quality] tri min angle 3.605 deg < 12 | [Quality] tri min angle 3.605 deg < 12 | - | timeout >240s | default size vs curved/thin feature (tri gate) |
| `fx-ref_assembly17_h2` | repo sm-csgio | 4016/5758/3716/1131 | ok (0.9) | [Geometry] tri: loop < 3 nodes | [Geometry] tri: loop < 3 nodes | - | timeout >240s | default size vs curved/thin feature (tri gate) |
| `fx-ref_beavrs_assembly` | repo sm-csgio | 49975/89049/50282/12043 | ok (66.9) | [Quality] tri min angle 3.604 deg < 12 | [Quality] tri min angle 3.604 deg < 12 | - | timeout >240s | default size vs curved/thin feature (tri gate) |
| `fx-ref_mini3x3` | repo sm-csgio | 136/194/120/35 | ok (0.1) | [Quality] tri min angle 3.605 deg < 12 | [Quality] tri min angle 3.605 deg < 12 | - | [Quality] tri min angle 4.149 deg < 12 | default size vs curved/thin feature (tri gate) |
| `fx-ref_mini3x3_h2` | repo sm-csgio | 136/194/120/35 | ok (0.1) | [Geometry] tri: loop < 3 nodes | [Geometry] tri: loop < 3 nodes | - | [Quality] tri min angle 4.149 deg < 12 | default size vs curved/thin feature (tri gate) |
| `fx-ref_pin` | repo sm-csgio | 20/27/15/4 | ok (0.0) | [Quality] tri min angle 3.605 deg < 12 | [Quality] tri min angle 3.605 deg < 12 | - | [Quality] tri min angle 4.149 deg < 12 | default size vs curved/thin feature (tri gate) |
| `fx-ref_pin_h2` | repo sm-csgio | 20/27/15/4 | ok (0.1) | [Geometry] tri: loop < 3 nodes | [Geometry] tri: loop < 3 nodes | - | [Quality] tri min angle 4.149 deg < 12 | default size vs curved/thin feature (tri gate) |
| `fx-rotations` | repo sm-csgio | - | csg.unsupported: sphere (cut tool missing) (0.0) | - | - | - | - | unsupported surface types (sphere/cone) |
| `fx-surfaces` | repo sm-csgio | - | csg.unsupported: sphere (cut tool missing) (0.0) | - | - | - | - | unsupported surface types (sphere/cone) |
| `fx-translated` | repo sm-csgio | - | csg.unsupported: sphere (cut tool missing) (0.0) | - | - | - | - | unsupported surface types (sphere/cone) |
| `fx-hex_x` | repo sm-csgio | 192/305/173/39 | ok (1.0) | [Geometry] tri: loop < 3 nodes | [Geometry] tri: loop < 3 nodes | - | timeout >240s | default size vs curved/thin feature (tri gate) |
| `fx-hex_x3d` | repo sm-csgio | 322/526/321/77 | ok (2.7) | [Geometry] tri: loop < 3 nodes | [Geometry] tri: loop < 3 nodes | - | timeout >240s | default size vs curved/thin feature (tri gate) |
| `fx-hex_y` | repo sm-csgio | 192/305/173/39 | ok (1.1) | [Geometry] tri: loop < 3 nodes | [Geometry] tri: loop < 3 nodes | - | timeout >240s | default size vs curved/thin feature (tri gate) |
| `fx-hex_y3d` | repo sm-csgio | 322/526/321/77 | ok (2.3) | [Geometry] tri: loop < 3 nodes | [Geometry] tri: loop < 3 nodes | - | timeout >240s | default size vs curved/thin feature (tri gate) |
| `ex-pwr_assembly` | env openmc.examples | 2960/4438/2924/867 | csg.unbounded (0.0) | - | - | import ok (9.6 s); default tet: [Quality] tri min angle 3.605 deg < 12 | timeout >240s | unbounded CSG |
| `ex-pwr_core` | env openmc.examples | - | csg.invalid: >20000 flat cells (0.3) | - | - | - | - | other import: csg.invalid: >20000 flat cells |
| `ex-pwr_pin_cell` | env openmc.examples | 16/22/12/3 | csg.unbounded (0.0) | - | - | import ok (0.1 s); default tet: [Quality] tri min angle 3.605 deg < 12 | ok (17) | unbounded CSG |
| `ex-random_ray_lattice` | env openmc.examples | - | csg.unbounded (0.1) | - | - | import csg.kernel: cylinder patch does not wrap (0.2 s); default tet: (import) | - | unbounded CSG |
| `ex-random_ray_pin_cell` | env openmc.examples | - | csg.unbounded (0.1) | - | - | import csg.kernel: cylinder patch does not wrap (0.1 s); default tet: (import) | - | unbounded CSG |
| `ex-random_ray_three_region_cube` | env openmc.examples | 2197/6084/5616/1728 | ok (4.8) | ok | ok | - | ok (40) | none |
| `ex-random_ray_three_region_cube_with_detectors` | env openmc.examples | - | csg.kernel: unite result invalid (0.1) | - | - | - | - | other import: csg.kernel: unite result invalid |
| `ex-slab_mg` | env openmc.examples | 8/12/6/1 | csg.unbounded (0.0) | - | - | import ok (0.0 s); default tet: [Quality] tri min angle 0.411 deg < 12 | [Quality] tri min angle 3.284 deg < 12 | unbounded CSG |
| `ex-sphere_with_shielded_pocket` | env openmc.examples | - | csg.unsupported: sphere (cut tool missing) (0.0) | - | - | - | - | unsupported surface types (sphere/cone) |

### `model.xml` (single-file OpenMC input)

`model.import_openmc` reads `geometry.xml` only. All 9 `openmc.examples` models exported with `Model.export_to_model_xml` were refused at the first byte: `csg.invalid: parse error at 1:1: the root element is <model>, expected <geometry>` (9 of 9). Their `geometry.xml` forms are the rows `ex-*` above.

## `model.heal` on the dirty corpus

| model | heal_check before | after `model.heal` | entities V/E/F/Vol before -> after |
|---|---|---|---|
| `step-dirty-gap` | `gap_near` 1 | none | 16/24/12/2 -> 12/20/11/2 |
| `step-dirty-notch` | `small_edge` 9, `small_face` 3 | unchanged | unchanged |
| `step-dirty-step` | `sliver_face` 2, `small_edge` 4 | unchanged | unchanged |
| `step-dirty-small-hole` | `small_hole` 1 | unchanged | unchanged |
| `step-dirty-fillet`, `testkit-box_fillet1` | `blend_candidate` 1 | unchanged | unchanged |
| `step-dirty-open-shell`, `step-dirty-tol-edge` (after `repair: tolerant`) | none | none | 8/12/6/1 |
| 4 clean corpus STEP, 17 good `sm-cadio` | none (no false positives) | none | unchanged |

`step-dirty-tol-edge` imports (tolerant) as a plain 8/12/6/1 brick: the import emits `step.repaired` ("closed an open boundary of 4 edge(s) with a planar face") and `step.repair_failed` for sheet #153 ("not repaired: open shell"), as the W5 backlog says. Its heal_check is `none`, so the displaced face (5e-5) is not seen after import. `heal` takes 0.03 to 0.5 s per model, except `testkit-loft_bspline` at 12.8 s (its import alone is 2.8 s).

## OpenMC feature probes

Twenty one-feature decks (a +-5 box, hand-written, in `docs/design/w5/int/intake-scout-scripts/feat.py`), run through the tracker import (`smcsg info`) and the B-rep import (`model.import_openmc` with `options.bounds` given). "Occurrence" counts the 23 public decks in hand (14 OpenMC corpus decks counting the 2 VTB ones, the 9 `openmc.examples` decks; the 25 repo fixtures are synthetic and excluded).

| feature | tracker import | B-rep import | occurrence in 23 decks |
|---|---|---|---|
| `z-cylinder`, `x/y/z-plane`, general `plane` | accepted | accepted | `z-cylinder` 17, `x-plane` 20, `y-plane` 18, `z-plane` 17, `plane` 8 |
| rotation on a fill cell, `temperature`, `volume`, void cell, nested lattice, `white`, `reflective`, `vacuum` | accepted | accepted | rotation 2, reflective 19, vacuum 18, white 0 |
| sphere | accepted | `csg.unsupported ... needs the sphere cut tool (W4-BOOL-TOOLS)` | 4 |
| `z-cone` (and quadric cone) | accepted | `csg.unsupported ... cone cut tool` | 1 (`openmc-cone-torus`) |
| ring `z-torus` | accepted | `csg.unsupported ... torus cut tool` | 1 |
| elliptic `z-torus` (B != C) | refused (`unsupported`) | refused (`csg.unsupported`) | 0 |
| quadric: elliptic cylinder | accepted | `csg.unsupported ... elliptic cut tool` | quadric 0 |
| quadric: ellipsoid | accepted | `csg.unsupported: unsupported quadric ... ellipsoid` | 0 |
| quadric: paraboloid | accepted | `csg.unsupported: unsupported quadric ... paraboloid or parabolic cylinder` | 0 |
| quadric: hyperboloid | accepted | `csg.unsupported: unsupported quadric ... hyperboloid` | 0 |
| periodic boundary | refused (`unsupported`, "periodic boundary") | refused (`csg.unsupported`) | 1 (`vtb-htgr-assembly`; the deck is stopped earlier by its material list) |
| `<dagmc_universe>` | refused ("no DAGMC universes") | refused (`csg.unsupported`) | 0 decks; 23 `.h5m` files exist under the env's `tests/` but they are DAGMC library tests, not OpenMC decks |
| distributed material (`material="1 2"`) | refused ("one material per cell") | refused (`csg.unsupported`) | 1 (`vtb-htgr-assembly`) |
| structured lattice `outer` | refused | refused | `fx-outer_structured` only |
| single combined `model.xml` | refused (root element) | refused | 9 of 9 example exports |
| region union of two overlapping cylinders, `(-1 \| -2)` | accepted | `csg.kernel: cutting by deck surface 2: ... a cut runs from an inner loop back to the same inner loop` | not counted |
| vacuum `z-cylinder` r 2 + two vacuum z planes, default bounds (box tangent to the cylinder) | accepted | accepted (also with padded bounds) | - |
| a cylinder that crosses the bounding box (one cylinder, no concentric gap) | accepted | `csg.kernel: ... the cylinder tool cuts a patch that does not wrap around it` | `vtb-startr-openmc` (surface 37, the vacuum `z-cylinder` of radius 34.32; same error with `options.bounds` +-35 and +-40 xy, z [-2.54, 92.787]), `ex-random_ray_*` after bounds |
| infinite z (2D decks, planes only in x/y) | accepted | `csg.unbounded` unless `options.bounds` | 9 decks (`beavrs-pin`, `openmc-hex-*` x3, `ex-pwr_pin_cell`, `ex-pwr_assembly`, `ex-random_ray_*` x2, `ex-slab_mg`) |

The OpenMC python examples in the env are generators in `openmc/examples.py` (`pwr_pin_cell`, `pwr_core`, `pwr_assembly`, `slab_mg`, `random_ray_pin_cell`, `random_ray_lattice`, `random_ray_three_region_cube`, `..._with_detectors`, `sphere_with_shielded_pocket`; the c5g7 helpers only feed `random_ray_*`). The env ships no `geometry.xml` decks; I exported these nine with `Geometry.export_to_xml` and `Model.export_to_model_xml`. Of the 9: 1 imports as is (`random_ray_three_region_cube`), 5 need bounds first (and 2 of those then stop at the cylinder patch), 1 is stopped by the sphere cut tool, 1 by the 20 000-cell cap (`pwr_core`), 1 by a kernel union error. Of the 23 decks in hand, 17 are refused at the first B-rep import with default options (9 of 14 corpus, 8 of 9 examples); whether that frequency holds for decks outside this set is not measured here.

## Discrepancies with earlier documents

- `refcorpus.md` and the manifest give `vtb-startr-openmc` as accepted by the tracker import and `csg.kernel` for the B-rep import; OR-h(1) attributes the `csg.kernel` to concentric cylinders closer than the kernel clearance (`drafts/csgbrep.md` item 6: near-tangent curved operands under about 1e-2 are `ResultInvalid`; tangent contact is `TangentContact`). Measured: the typed `csg.kernel` naming a deck surface holds, but the message is `cutting by deck surface 37: unsupported: the cylinder tool cuts a patch that does not wrap around it (not available yet)`, and surface 37 is the outermost vacuum cylinder (radius 34.32), not one of a concentric pair. It is not a bounding box tangent to that cylinder (same error with `options.bounds` padded to +-35 and +-40 xy; a lone vacuum cylinder with two z planes imports with default and with padded bounds). A cylinder crossing the box reproduces the message, and the two `ex-random_ray_*` decks (8 `plane` and 5 `z-cylinder` surfaces) fail the same way after bounds. So the clearance attribution is not supported by this run; whether clearance also fails after the patch case is fixed is unknown, because the first error stops the import.
- The W5 backlog says the hex decks fail with `csg.unbounded` without `options.bounds`: confirmed for all 3 corpus hex decks, which then import in 30 s (509 volumes, 2 124 vertices) and stop at the default-size mesh gate (min angle 2.083 deg).
- `docs/design/w4/drafts/csgbrep.md` and the `model.import_openmc` help say spheres, cones, tori and elliptic quadrics are refused "until the sm-boolean tools exist". They are still refused at `673fd1b`, with the text `(W4-BOOL-TOOLS)`; 10 of 93 inputs, 2 of 25 corpus models.
- The manifest `expected` for `step-dirty-tol-edge` was a design estimate (`gap_near`, `open_shell`); measured: strict `step.no_solids`, tolerant import closes it with a cap, `heal_check` then reports `none`.
- `w4_poly.smesh` passes with per-edge intervals; of the 9 sizing settings tried on the same pin without intervals, only a uniform size of 0.04 passed (section "Default size").

## Defect-like results (separate from the intake causes above)

- `tetmesh (Internal)`: `surface is non-manifold: edge [60, 458] is shared by more than two triangles on Face#7` on `step-dirty-small-hole` with curvature sizing (an internal consistency failure, not a typed geometry refusal).
- `mesh.to_poly` refuses a valid tet mesh: `dual cell of vertex 3 in region Volume#2 near (1.374, 1.395, 0.065) is not star-shaped and could not be repaired (4 such cell(s))` on `fx-quadric_cyl` with curvature sizing.
- `csg.kernel: uniting the pieces of cell 8: the unite result volume Volume#38 is invalid (open shell, non-positive volume or failed validation)` on `ex-random_ray_three_region_cube_with_detectors`.
- `csg.kernel: cutting by deck surface 2: ... a cut runs from an inner loop back to the same inner loop` for a union of two overlapping cylinders in one region (probe).
- `pave` fails on `step-clean-grid-spacer` at default size (`no perfect matching: 52 triangles left unmatched`), a clean 3x3-hole plate.
- `step.no_solids` ("the file contains no solid") is the strict refusal for three inputs that are open shells or sheets; they hold faces but no `MANIFOLD_SOLID_BREP`, and `repair: tolerant` imports all three.
- `testkit-loft_bspline` (8 vertices): import 2.8 s, `model.heal` 12.8 s, curvature variant timed out at 240 s; `cadio-block_fillet_nurbs` curvature variant 39 s for 1 891 tets.
- The default-size surface mesher refuses the clean `testkit-w3a_part` at 11.310 deg (0.69 deg under the gate) and `step-clean-assembly-can` at 0.811 deg.

## Reproduce

Scripts in `docs/design/w5/int/intake-scout-scripts/`: `drive.py` (all models, 3 workers), `drive_b.py` (bounds pass), `feat.py` and `probe2.py` (feature probes, startr bounds, tangent-box probe), `face.py` (failing-face lookup, 0.06/0.08 sizes), `sens.py` / `sens2.py` (sizing sweep on `fx-pin`), `mk.py` and `gen_tables.py` (classification and these tables), `gen_examples.py` (run with the conda env python: writes the `openmc.examples` decks). They expect a `smesh` and `smcsg` release build and a built refcorpus; paths at the top of each file are the scout's scratchpad and need editing.
