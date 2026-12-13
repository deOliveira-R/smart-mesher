# sm-mesher error codes (`mesh.*`)

Codes are stable. A coded error is an `OpError::Refused` (see `OpError::refusal()`): its Display
is `<code>: <message>` and `OpError::code()` keeps the legacy kind below. The prefixes
`mesh.run:`, `mesh.preserve_volume:` and `mesh.smooth:` in other messages name the op and are
context, not codes.

## Errors

| Code | Kind | Raised when | What to do |
|---|---|---|---|
| `mesh.non_manifold_surface` | `failed` | the face meshes of a volume cover themselves or each other (an edge shared by more than two triangles); the tet scheme sets the code, the message names the face and the edge | remesh the named face with a smaller size so curved or periodic walls get enough nodes, or merge coincident faces |
| `mesh.coordinate_range` | `failed` | the tet scheme found a coordinate it cannot handle exactly: non-finite, above 2^100 in magnitude, or a non-zero one below 2^-100 in a model whose span is below 2^-48 (smaller ones in larger models are rounded to zero, W6-BL-15); the message names the point and axis (W6-0b part 2) | scale or move the model so every coordinate is zero or within 2^-100 .. 2^100 in magnitude |
| `mesh.steiner_budget` | `failed` | the tet scheme used up its Steiner point budget before the size or quality target was met (W6-0b part 2) | increase the element size or simplify the geometry |
| `mesh.boundary_recovery` | `failed` | the tet scheme could not recover a face triangle or edge of the boundary in the tetrahedralization (W6-0b part 2) | remesh the faces of the volume (smaller size near the reported nodes), or check for nearly touching faces |

## Cancellation

`mesh.run` hands the op's cancel handle to the scheme driver. A cancel request that arrives while
the driver plans or meshes ends the run as `OpError::Cancelled` (code `cancelled`), not as
`failed`; the driver stops at its next wave. No new code: the kind is the existing one.

## Diagnostics (not errors)

| Code | Severity | Raised when |
|---|---|---|
| `mesh.run.conform` | info | every `conform` run; the message is the JSON report (rounds, `stop`, `refinement_points`, `point_cap`, `point_cap_reached`, `remesh_error`) |
| `mesh.run.conform_residual` | warning | the loop kept a mesh with encroached wall triangles |
| `mesh.run.conform_remesh_failed` | info | a refinement re-mesh failed: the best earlier round is kept; the message names the error code and text, which are also in the report's `remesh_error` |

The `stop` value of the conform report is one of `clean`, `max_rounds`, `protect_off`,
`refinement_point_cap` (the collected points would pass `MesherConfig::max_refine_points`,
default 20000: `point_cap_reached` is `true`) and `remesh_failed`.

## Kind changes in sm-scheme-tet (W6-0b part 2, F4 item 4)

The tet scheme's `GenerateFailure` kind for these errors was `Internal` (fatal) and now lets
the driver fall back: `TetError::OutOfRange` / `CoordinateRange` are `Geometry`
(`mesh.coordinate_range`), `SteinerBudget` is `Constraint` (`mesh.steiner_budget`),
`RecoveryFailed` is `Geometry` (`mesh.boundary_recovery`). Text unchanged. A single-volume run that
fails this way now ends as `NoApplicableScheme`; the op's refusal carries the code and message.

## Precedence and codes that stay on the attempt

When several attempts carry a code, `mesh.non_manifold_surface` wins, then the order of the table.
`mesh.pave_budget` (sm-scheme-pave) stays on its `Attempt`: the driver falls back to another face
scheme, so it is not the op's refusal. `mesh.cancelled` is internal: the tet scheme sets it on a
cancelled generate, and the op reports `OpError::Cancelled` (code `cancelled`) instead.
