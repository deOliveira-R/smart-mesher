# sm-rt refusal codes

sm-rt owns no new code names. It emits two families as coded `OpError`s (`Refused`), with the text
`<code>: <message>` unchanged (Invalid refusals print with the `invalid op parameters: ` prefix).

| Code | Op error kind | Raised by | Notes |
|---|---|---|---|
| `csg.unsupported` | `Unsupported` | `rt.check_overlaps` when the CSG bridge cannot represent the model (`overlaps_query.rs`) | Code owned by sm-csgbrep (`crates/sm-csgbrep/ERRORS.md`). Kind change (W6-0b part 2): was `Failed`, so `code()` was `failed` and is now `unsupported`; the text `csg.unsupported: unsupported: ...` is unchanged. `csg.too_large` stays under `Invalid` (F3 item 7). |
| `boundary.*`, `deck.mismatch` | `Invalid` | `boundary_spec` (`plugin.rs`) when `BoundarySpec::add_model_face` refuses a face | The code is the `BuildIssue.code` of sm-rt-api (`boundary.unmapped_response`, `boundary.bad_albedo`, `deck.mismatch`). `rt.check` reads it back with `OpError::refusal()` and reports it as a located issue. |

An unknown boundary record name stays an uncoded `Invalid` (`rt.check` reports it as
`boundary.invalid`).
