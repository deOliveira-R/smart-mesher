# sm-mesher error codes (`mesh.*`)

Codes are stable. A coded error is an `OpError::Refused` (see `OpError::refusal()`): its Display
is `<code>: <message>` and `OpError::code()` keeps the legacy kind below. The prefixes
`mesh.run:`, `mesh.preserve_volume:` and `mesh.smooth:` in other messages name the op and are
context, not codes.

## Errors

| Code | Kind | Raised when | What to do |
|---|---|---|---|
| `mesh.non_manifold_surface` | `failed` | the face meshes of a volume cover themselves or each other (an edge shared by more than two triangles); the tet scheme sets the code, the message names the face and the edge | remesh the named face with a smaller size so curved or periodic walls get enough nodes, or merge coincident faces |
