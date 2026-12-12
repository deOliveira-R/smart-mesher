# W6-0b ACR contract as landed (part 1)

Branch `w60b1/ACR-1`. Commits per crate (op-api, scheme-api, topo-api) plus this doc. The contract change alone: nothing emits the
new forms yet, so no text, `code()` value, pin or golden moves. Workspace compile, clippy
(`--workspace --exclude sm-py --all-targets --all-features -D warnings`), `cargo build -p sm-py`,
rustdoc (`-D warnings`) and the tests of sm-op-api, sm-scheme-api, sm-topo-api (also with
`RAYON_NUM_THREADS=1`), sm-testkit, sm-engine, sm-mesher and sm-lang pass. **Zero edits outside
the three contract crates.**

## sm-op-api (`error.rs`, `op.rs`, `lib.rs`)

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)] #[non_exhaustive]
pub enum RefusalKind { Invalid, Unsupported, Failed }

#[derive(Clone, Debug, PartialEq, Eq)] #[non_exhaustive]
pub struct Refusal { pub kind: RefusalKind, pub code: Cow<'static, str>, pub message: String }
// Display: Invalid -> "invalid op parameters: {code}: {message}"; Unsupported/Failed -> "{code}: {message}"

// OpError (still #[non_exhaustive]): new variant
#[error("{0}")] Refused(Refusal),

impl OpError {
    pub fn invalid_code(code: impl Into<Cow<'static, str>>, message: impl Into<String>) -> Self;
    pub fn unsupported_code(..) -> Self;   // same shape
    pub fn failed_code(..) -> Self;        // same shape
    pub fn refusal(&self) -> Option<&Refusal>;
    pub fn detail(&self) -> Option<&str>;  // Invalid/Unsupported/Failed payload; Refused message (no code)
}
impl RegistryError { pub fn refusal(&self) -> Option<&Refusal>; }   // Query { source } arm
impl ApplyError    { pub fn refusal(&self) -> Option<&Refusal>; }   // Op { source } and Registry arms
impl TimelineError { pub fn refusal(&self) -> Option<&Refusal>; }   // Apply arm
impl ApplyCtxScope<'_> { pub fn is_cancelled(&self) -> bool; }      // token only, no progress report
```

- `OpError::code()` maps `Refused` to the legacy kind string (`invalid-params`, `unsupported`,
  `failed`).
- The constructors `debug_assert!` the code with the existing `valid_op_name` (registry.rs; the
  regex `^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+$`, no `__`, at most 64 bytes mangled). Reused, not
  duplicated. Note the grammar therefore also requires at least two segments and rejects a code of
  `a__b`.
- `Refusal`, `RefusalKind` are re-exported from the crate root.
- Test `tests/it/refusal.rs`: all three forms against the legacy `OpError::{Invalid,Unsupported,Failed}(format!("{code}: {msg}"))`
  (text and `code()` equal), accessors, pass-throughs, grammar assertion (debug builds).

## sm-scheme-api

- `Attempt.code` and `GenerateFailure.code`: `Option<Cow<'static, str>>`,
  `#[serde(default, skip_serializing_if = "Option::is_none")]`, builders `with_code`. `Attempt::new`
  and `GenerateFailure::new` set `None`.
- Propagation: `driver.rs` `mesh_loop` builds the recorded `Attempt` with `code_of(&e)` (the code of
  `SchemeError::Generate`); `planner.rs` `try_candidate` copies `prev.code` onto the `Rejected`
  attempt it re-records. The study's `planner.rs:948-954` is that site (now ~948). The other
  four `Attempt { .. }` literals in `planner.rs` (soft imposition x2, overridden x2) and `att()` set
  `code: None`. The study's `error.rs:65, 78` are the struct and `new`, not extra literals.
- Cancel slot (W6-BL-8): `Driver.cancel: Option<ApplyCtxScope<'r>>` plus `Driver::with_cancel`;
  `GenCtx.cancel: Option<ApplyCtxScope<'a>>` (`GenCtx::new` gives `None`, `GenCtx::with_cancel(Option<..>)`
  and `GenCtx::is_cancelled()`); the driver passes its own handle into both `GenCtx` literals.
  `SchemeError::Cancelled` (`"operation cancelled"`). Checks: top of each wave in `generate_with`,
  top of each `mesh_loop` iteration, and after any error in `mesh_loop` before blame/replan.
  No `FailureKind::Cancelled`. No `Patch.report` (F3 item 4).
- `Driver` is now `#[non_exhaustive]`: `grep -rnE "\bDriver *\{" crates` finds no struct literal
  outside `sm-scheme-api/src/driver.rs`, so nothing outside breaks (checked by a full workspace
  clippy with all targets). Build it with `Driver::new` and set fields afterwards.
- Dev-dependency `schemars = "1"` added to `crates/sm-scheme-api/Cargo.toml` (test op needs
  `JsonSchema` for `TypedOp` without the optional feature). Lockfile unchanged.
- Tests `tests/it/acr.rs`: code reaches the `Attempt` the driver records and the `Rejected` one the
  planner re-records, and survives JSON; serialized `Attempt`/`GenerateFailure` without a code equal
  pinned literal bytes (written from the field order of the base struct; the new field is skipped
  when `None`) and a coded value adds exactly `,"code":...`; a never-cancelled token replans and
  meshes; a pre-cancelled token returns `Cancelled`; a token cancelled inside a job (which would
  otherwise be recovered by a replan) returns `Cancelled`. The cancel tests drive the driver from
  inside a real op to obtain an `ApplyCtxScope`. None asserts a pinned hash or compares 1 thread with N,
  so `tools/ci/onethread.txt` needs no row.

## sm-topo-api

`pub const RANGES_NOT_ADJACENT: &str = "curve ranges are not adjacent"` in `join.rs`, re-exported at
the crate root and used at the `NotCoincident` site (`join.rs`, was line 140). The study's
`regularize.rs:263` consumer still uses `m.contains("not adjacent")`; switching it to `==` is for the
sm-boolean task. A second, different text `"join_edges: pcurve ranges are not adjacent"`
(`TopoError::Unsupported`, `join.rs:96`) is not what regularize matches and is left alone. Test
`tests/it/ranges_const.rs` pins the string.

## Deviations from the study

1. None on `Driver`: the study's "+ #[non_exhaustive] while here" was applied, after the grep above.
2. `ApplyError::refusal()` also passes through `Registry` (for `RegistryError::Query`), and
   `RegistryError::refusal()` was added, because `Query` wraps a `Box<OpError>`.
3. Study counts for the planner literals were right (4 literals + `att`), the `error.rs` literals were
   not literals.

## Match sites that will silently skip a `Refused` (checklist for the combine)

Found with grep for `OpError::(Failed|Invalid|Unsupported)` in pattern position (`matches!`,
let-else, `if let`, match arms, `source:` patterns). A site compiles unchanged and just does not
match once its emitter switches to `*_code`. Owner = later task that switches the emitter (the
site must move with it).

Library code (decides behaviour):

| Site | Matches | Owner |
|---|---|---|
| `crates/sm-rt/src/plugin.rs:292` | `Err(OpError::Invalid(m))`, then splits `code: text` out of `m` | W-a (sm-rt): use `refusal()`/`detail()` |
| `crates/sm-mesher/src/auto.rs:532` | `(OpError::Failed(m), Some(h)) => Failed(format!("{m}. {h}"))` | W-c (sm-mesher): re-wrap `Refused` too, keep text and code |
| `crates/sm-mesher/src/mesh_ops.rs:170-186` | text match on `GenerateFailure.reason`/`Attempt.message` (not an OpError pattern; moves to `code`) | W-c |
| `crates/sm-csgbrep/src/partition.rs:216` | `BooleanError::Unsupported(m)` text compare (not OpError) | W-a, optional |
| `crates/sm-boolean/src/regularize.rs:263` | `TopoError::NotCoincident(m) if m.contains("not adjacent")` | sm-boolean task: compare with `RANGES_NOT_ADJACENT` |
| `crates/sm-lang/src/host.rs:252,260`, `record.rs:572,591`, `interp.rs:827,952,1007` | `e.code()` and `e.to_string()` only (no variant patterns); gain `refusal` field later | W-d |
| `crates/sm-server/src/error.rs:94,116`, `host.rs:609` | same (`code()`/`to_string()`) | W-d |

Tests that destructure the legacy variants (will fail, not skip, once their emitter switches; each
moves with its emitter and is rewritten to read `code()`/`refusal()`/`detail()` asserting at least as much):

| Site | Owner |
|---|---|
| `crates/sm-mesher/src/mesh_ops.rs:738,747,751` (let-else `OpError::Failed(m)`) | W-c |
| `crates/sm-mesher/src/mesh_ops/non_manifold_tests.rs:127,168,181` | W-c |
| `crates/sm-mesher/tests/it/voltet.rs:439` (`OpError::Invalid(_)`) | W-c, only if `mesh.preserve_volume` is coded |
| `crates/sm-cadio/tests/it/op_level.rs:45,189,192` | W-b |
| `crates/sm-cadio/tests/it/bad_files.rs:132` | W-b |
| `crates/sm-boolean/tests/it/{tangent.rs:70,87; ops.rs:188,194; contact.rs:69,106; vtopo_guard.rs:147}` | only if sm-boolean ever emits coded refusals (none planned) |
| `crates/sm-poly/src/ops.rs:161-163`, `tests/it/{star_cyl.rs:118; ops.rs:177}` | none planned |
| `crates/sm-model/tests/it/transforms.rs:46`, `crates/sm-layer-api/tests/it/sketches.rs:181` | none planned |
| `crates/sm-op-api/tests/it/{roles.rs:89; polish.rs:126; api.rs:581}` | stay (they test legacy variants) |

Inside sm-op-api (contract, already handled): `OpError::code()`, `ApplyError::is_cancelled` (matches
`OpError::Cancelled`, unaffected). `OpError` and `RefusalKind` are `#[non_exhaustive]`, so downstream
exhaustive matches already carry a wildcard; the workspace compiled with no edits.

Other readers of refusal text not tied to an `OpError` pattern: `crates/sm-cli/tests/milestone_w5_intake.rs`
(`parse_error`, reads text, Display unchanged so it still passes) and `tools/intake/manifest.json`
(unchanged).
