# sm-scheme-pave codes (`mesh.*`)

A code rides on the `Attempt` the driver records for a failed `pave` generate (`Attempt::code`,
`GenerateFailure::code`); the kind of the failure is unchanged.

| Code | `FailureKind` | Raised when | What to do |
|---|---|---|---|
| `mesh.pave_budget` | `Geometry` (fallback allowed) | the kernel reached a work budget: the vertex bound (soft, per attempt, or the absolute 2 000 000 of an absurd size request, `PaveError::TooLarge`) or the row-count bound (`PaveError::Budget`) | use a coarser size on the face, or fewer and larger features; the driver falls back to the next scheme |

## Classification of the "Internal" sites of this crate

`FailureKind::Internal` (no fallback) is used only for plan or scheme inconsistencies that
`applicability` already rules out: `generate` on a non-surface, a loop-node lookup error, a face
without boundary loops, a boundary node of an earlier wave that is missing. None of them is a
budget; they are unchanged.

The kernel's `PaveError::Internal` and `CdtError::Internal` sites are invariant checks (point
location, edge recovery, matching): they surface as `FailureKind::Geometry` (the driver falls
back), message `internal error: ...`, no code. Two of them were budgets and now are
`PaveError::Budget`: the soft vertex bound (`vertex budget`) and the row-count bound
(`row count`); the kernel retries them exactly as it retried `Internal`.
