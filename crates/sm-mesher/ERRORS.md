# sm-mesher error codes (`mesh.*`)

Codes are stable. A coded error is an `OpError::Refused` (see `OpError::refusal()`): its Display
is `<code>: <message>` and `OpError::code()` keeps the legacy kind below. The prefixes
`mesh.run:`, `mesh.preserve_volume:` and `mesh.smooth:` in other messages name the op and are
context, not codes.

## Errors

| Code | Kind | Raised when | What to do |
|---|---|---|---|
| `mesh.non_manifold_surface` | `failed` | the face meshes of a volume cover themselves or each other (an edge shared by more than two triangles); the tet scheme sets the code, the message names the face and the edge | remesh the named face with a smaller size so curved or periodic walls get enough nodes, or merge coincident faces |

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

## Not yet listed

The tet task of this sub-wave (new `mesh.*` codes of the tetrahedralisation) was not in this
branch's base; its codes still have to be added to the table above by the combine.
