# sm-cadio error and diagnostic codes (`step.*`)

Every code below is stable. A test (`tests/errors_catalogue.rs`) greps the sources for each
quoted `"step.<code>"` and fails when one is missing here. An error fails the op as
`OpError::Refused` with the legacy kind in `code()` (`invalid-params`) and the machine code in
`refusal()`; its text reads `invalid op parameters: step.<code>: <message>` as before. Notes are
diagnostics of a successful import.

## Errors

| Code | Raised when | What to do |
|---|---|---|
| `step.syntax` | the Part 21 text is malformed | re-export the file; the message gives the offset |
| `step.truncated` | the file ends before `END-ISO-10303-21;` | the file was cut off; re-export or re-download |
| `step.too_deep` | entity nesting exceeds the parser depth limit | not a CAD export; check the file |
| `step.too_large` | a size limit was hit (entities, parameters, inline bytes) | split the file or raise the limit in the caller |
| `step.missing_entity` | a `#id` reference has no definition | the file is incomplete; re-export |
| `step.wrong_type` | a reference points at an entity of the wrong type | re-export; report the producer |
| `step.bad_param` | an entity parameter has the wrong shape or value | re-export; the message names the entity |
| `step.cycle` | entities refer to each other in a loop | re-export |
| `step.too_many_instances` | assembly flattening would create more instances than the file size allows | import the parts separately or pass `solids` |
| `step.decode_budget` | the estimated decode cost exceeds the budget for the file size | the file repeats bodies too often; import fewer solids |
| `step.unsupported` | a surface, curve or construct the reader does not support | the message names the entity; export it as a supported type |
| `step.units` | length units are missing (and `assume_unit` unusable) or inconsistent | pass `assume_unit` |
| `step.geometry_mismatch` | a vertex is off its edge curve by more than `weld_tol`, or a closed edge cannot be parametrized | raise `weld_tol` (at most the model's `linear_max`) or repair the file |
| `step.open_shell` | a solid shell is open (edges that do not cancel) and `repair` is absent or could not close it; also for an open sheet with `repair` that could not be closed and no solid | import with `repair: "tolerant"`, or fix the model in the CAD system |
| `step.topology` | realizing the model into the topology store failed | report; the message carries the store error |
| `step.inline` | an `inline` source is malformed base64 or over 8 MiB | stage the file and use `{sha256}` |
| `step.bad_sha256` | a `{sha256}` source is not 64 lowercase hex digits | fix the digest |
| `step.input_missing` | the staged blob for `{sha256}` was not found | stage it first |
| `step.input_mismatch` | the staged blob does not hash to its name | restage the file |
| `step.bad_option` | an option is invalid: a solid ordinal out of range, `weld_tol` not finite/positive/at most `linear_max`, `sew_tol` not finite, positive and at least `weld_tol` | fix the option |
| `step.no_solids` | the file holds nothing to import. When it holds sheets the text is `the file contains no solid but N open shell(s) / M sheet(s); import with repair: "tolerant"` | pass `repair: "tolerant"` or `sheets: true` |
| `step.sheet_undecoded` | with `repair`, no solid came through and a sheet could not be decoded (also a note, below) | the sheet uses an unsupported surface or a missing reference |
| `step.validate` | `check: true` found a validator error in the imported cells (first 20 listed) | fix the file or pass `check: false` |
| `step.split_closed_face` | with `check`, a closed NURBS face could not be split (also a note) | pass `check: false` to import it anyway |
| `step.attributes` | with `attributes: true`, writing the imported groups or colors into the model failed | the message carries the model error; import with `attributes: false` |
| `step.export` | the writer cannot export the selection, or an I/O error | the message says which |
| `step.unknown_cell` | an export selection names a cell that is not alive | select live cells |
| `step.empty_selection` | an export selection is empty or has no volume | select a body or volume |

## Notes (diagnostics, the import succeeded)

| Code | Severity | Meaning |
|---|---|---|
| `step.units` | info (warning if undeclared) | detected length and angle unit, uncertainty, conversion applied |
| `step.inverted_solid` | warning | a shell had inward normals and was flipped |
| `step.welded` | info | counts of welded vertices and merged duplicate edges |
| `step.sheets_skipped` | info | sheet entities present and not imported |
| `step.unsupported_entity` | warning | solid-like entities that are not imported |
| `step.validate` | warning | one per validator warning, with the cell id |
| `step.edge_gap` | warning | a vertex off its edge curve by more than `weld_tol` |
| `step.edge_sense` | warning | `EDGE_CURVE.same_sense` repaired from the geometry |
| `step.assembly_transforms_ignored` | warning | the file is an assembly whose placements could not be applied |
| `step.assembly_flattened` | info | placements were applied, one solid per instance |
| `step.split_closed_face` | info / warning | a closed NURBS face was split (or could not be) |
| `step.attributes` | info | counts of colors, PMI and tessellation entities not imported |
| `step.attr_groups` | info | groups created from STEP names (with `attributes`) |
| `step.attr_colors` | info | volume colors created (with `attributes`) |
| `step.attr_ignored` | info | face-only colors ignored (with `attributes`) |
| `step.attr_skipped` | warning | a name or color clash skipped (with `attributes`) |
| `step.repaired` | warning | `repair: "tolerant"` closed an open shell with a planar cap, or promoted a closed surface model to a solid |
| `step.repair_failed` | warning | `repair: "tolerant"` could not close an open sheet; the sheet is dropped |
| `step.sewn` | warning | `repair: "tolerant"` identified two free edges of different sheets (one note per edge pair): the text gives the distance between them and the largest vertex move in the group, both at most `sew_tol` |
| `step.sheet_undecoded` | warning | with `repair`, a sheet could not be decoded and was dropped |
