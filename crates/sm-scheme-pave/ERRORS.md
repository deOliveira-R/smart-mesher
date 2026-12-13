# sm-scheme-pave codes (`mesh.*`)

A code rides on the `Attempt` the driver records for a failed `pave` generate (`Attempt::code`,
`GenerateFailure::code`); the kind of the failure is unchanged.

| Code | `FailureKind` | Raised when | What to do |
|---|---|---|---|
| `mesh.pave_budget` | `Geometry` (fallback allowed) | the kernel reached a work budget: the vertex bound (soft, per attempt, or the absolute 2 000 000 of an absurd size request, `PaveError::TooLarge`) or the row-count bound (`PaveError::Budget`) | use a coarser size on the face, or fewer and larger features; the driver falls back to the next scheme |

## Classification of the `Internal` sites of `src` (30 at the base: 4 `FailureKind::Internal` in `lib.rs`, 26 kernel `Internal` values; a fifth `Internal` match in `lib.rs` is a comment)

Result: no `FailureKind::Internal` site is a budget; two kernel sites were budgets and are now
`PaveError::Budget`. `PaveError::Internal` and `CdtError::Internal` surface as
`FailureKind::Geometry` (the driver falls back), message `internal error: ...`, no code.

| Site | What | Class | Now |
|---|---|---|---|
| `lib.rs` generate: not a surface | `generate` called on a non-surface target | plan inconsistency (applicability rules it out) | `FailureKind::Internal`, unchanged |
| `lib.rs` generate: `cx.loops` error | an edge of the face has no interval count | plan inconsistency | `FailureKind::Internal`, unchanged |
| `lib.rs` generate: face without boundary loops | no loops | applicability already answers "no" for it, so unreachable | `FailureKind::Internal`, unchanged |
| `lib.rs` generate: boundary node of an earlier wave missing | the driver did not provide a node it planned | driver inconsistency | `FailureKind::Internal`, unchanged |
| `front.rs`: `vertex budget exhausted` (soft per-attempt vertex bound) | work budget | **user-fixable (coarser size)** | `PaveError::Budget("vertex budget")`, code `mesh.pave_budget` |
| `front.rs`: `too many rows` (1 000 000 passes) | work budget | **user-fixable** | `PaveError::Budget("row count")`, code `mesh.pave_budget` |
| `front.rs`: `point insertion failed` | CDT insert of a placed point failed | invariant | `PaveError::Internal`, unchanged |
| `matching.rs`: `matched pair is not convex` | matching returned a non-convex pair | invariant | `PaveError::Internal`, unchanged |
| `mod.rs`: `no strategy ran` | initial value of the ladder's last error | invariant (the ladder always runs once) | `PaveError::Internal`, unchanged |
| `cdt.rs` x15: `insert at a vertex or outside`, `insert on a constrained edge`, `point outside the super triangle`, `point on the super triangle hull`, `bad location`, `vertex without triangle`, `edge lost`, `degenerate triangle`, `edge recovery did not converge`, `crossing edge vanished`, `apex`, `constraint not recovered`, `boundary edge lost`, `unconstrained boundary edge` (+ the enum declaration) | triangulation invariants (point location, edge recovery, boundary check) | invariant | `CdtError::Internal` -> `PaveError::Internal`, unchanged |
| `mod.rs` x7 (declaration, `From<CdtError>`, three retry arms, doc) | plumbing | n/a | the three retry arms also accept `PaveError::Budget` (same behaviour as before for the two budget sites) |

Planner consequence: unchanged. The two budget sites were `Internal` at the `PaveError` level
and `Geometry` at the `FailureKind` level before (the generate adapter maps every kernel error
but the two constraint ones to `Geometry`), so the driver already fell back; the new code rides on
the rejected `Attempt` (test `an_absurdly_small_size_field_is_a_typed_failure`: coded, fallback to
`tri`; `a_size_field_steers_the_interior_through_generate`: no coded attempt on normal sizes).
