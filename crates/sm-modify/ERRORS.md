# sm-modify error codes

Codes are `<area>.<snake>`. A coded refusal reaches callers as `OpError::Refused` with the legacy
kind in `code()` and the machine code in `refusal()`; its text reads `<code>: <message>` as before.
A test in `src/convert.rs` checks that every code below has a pinned text.

| Code | Kind | Raised when | What to do |
|---|---|---|---|
| `htet.inverted_tet` | `invalid-params` | `mesh.htet` or `mesh.qtri` cuts a cell whose fixed diagonal choice gives a tetrahedron of zero or negative volume (a folded or concave face); the message names the cell | repair or re-mesh the named cell, or change the deck root labeling that picks the diagonals |

Diagnostic codes of successful runs (`htet.report`, `refine.*`, `*.deck_mismatch`) are notes, not errors.
