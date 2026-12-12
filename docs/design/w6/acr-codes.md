# W6-0b ACR design: typed refusal codes, BL-7, BL-8, BL-13 (read-only study)

Worktree `orch-b1` at `250e2bfb`. Nothing built or run. Counts come from grep, so treat every count as an
**estimate**. Paths are relative to the repository root.

## 0. Corrections to "what is already known"

| Claim | Verdict | Evidence |
|---|---|---|
| `OpError::{Unsupported,Failed}(String)`; `code()` gives `"unsupported"`/`"failed"` | true | `crates/sm-op-api/src/error.rs:388-395, 422-423`. Both Display as `"{0}"`, so the code is the first token of Display. |
| Refusal codes travel only in `Unsupported`/`Failed` | **incomplete** | Most codes ride in `OpError::Invalid`, whose Display is `"invalid op parameters: {0}"` (`error.rs:345`). These include every `step.*` (`sm-cadio/src/error.rs:220`, `op.rs:180-202`, `source.rs:83-91`), `csg.invalid`, `csg.unbounded` and `csg.too_large` (`sm-csgbrep/src/error.rs:47-53`), and all the `csg.*` input codes (`op.rs:184-197`). The design must therefore carry both the **kind** and the **code**. |
| sm-mesher matches `"surface is non-manifold"` | true | `sm-mesher/src/mesh_ops.rs:163, 170-186`. It matches `GenerateFailure.reason` and `Attempt.message`. It must also accept `FailureKind::Rejected`, because the planner re-records the failure as text (`sm-scheme-api/src/planner.rs:948-954`). |
| BL-7 means `RestoreReport` on `Patch` | true, but no written request exists | The type lives in `sm-scheme-tet/src/lib.rs:264`. The tet scheme computes it and then drops it (`scheme.rs:349` sets `restore_delaunay`, and only `quality_diagnostics` reach notes, `scheme.rs:684`). OR-ag/OR-ak only say "an optional report on Patch". |
| BL-8 means cooperative cancellation of `tetrahedralize` | true, and it needs more than sm-scheme-api | `ApplyCtx` does not expose the `CancelToken`; it is reachable only through `ApplyCtx::scope()` (`op.rs:526`) via `ApplyCtxScope::step` (`op.rs:192`). Neither `Driver` nor `GenCtx` has a slot for it (`driver.rs:157-168`, `scheme.rs:307-319`). |
| `conform_loop` drops a re-mesh error | true | `sm-mesher/src/mesh_ops.rs:538-541` reads `let Ok(m) = again else { stop = "remesh_failed"; break; }`. |
| The csgbrep importer ignores merge statuses | true | `sm-csgbrep/src/op.rs:526, 550-551, 557, 899-900, 905-906, 916-917, 921` read only `r.merged.len()` and `o.merge.map_or(0, ...)`. `MergeReport.pairs[].status` (`Near`, `Overlapping`, `Conflict`; `sm-boolean/src/merge.rs:65-75, 123`) is never inspected. `ImprintOutcome` (`sm-boolean/src/imprint.rs:30`) carries only `faces`, `edges` and `merge`. |
| The review findings for items 6-7 are in the repo | **no** | `docs/design/w6/` holds only `rulings.md`, `testbin.md` and `profile-lattice*`. The rulings point to the Review tab of the concept-graph page. The located list of caps and wrong kinds has to come from there; this study does not audit all 86 `const MAX_*` in `crates/*/src`. |

## 1. Inventory: codes carried as message text

### 1a. Codes emitted (crate, kind, file:line)

| Code(s) | Crate | OpError kind | Where |
|---|---|---|---|
| `csg.unsupported` | sm-csgbrep | Unsupported | `src/error.rs:45` |
| `csg.unsupported` | **sm-rt** | **Failed** (wrong kind, item 7) | `src/overlaps_query.rs:91` |
| `csg.invalid`, `csg.unbounded`, `csg.too_large` | sm-csgbrep | Invalid | `src/error.rs:47-53`, `op.rs:411-420, 955, 971` |
| `csg.overlap`, `csg.kernel` | sm-csgbrep | Failed | `src/error.rs:49-52` |
| `csg.merge`, `csg.imprint` | sm-csgbrep | Failed | `src/op.rs:526, 550, 557, 899, 903, 921` |
| `csg.copy`, `csg.frame`, `csg.tag`, `csg.inline`, `csg.bad_sha256`, `csg.input_missing`, `csg.input_mismatch`, `csg.utf8` | sm-csgbrep | Invalid/Failed | `src/op.rs:175-197, 288-291, 445-508` |
| 20 `step.*` from `StepError::code()` | sm-cadio | Invalid | `src/error.rs:189-212, 220` |
| `step.open_shell`, `step.sheet_undecoded`, `step.no_solids`, `step.split_closed_face`, `step.validate`, `step.attributes`, `step.bad_sha256`, `step.input_*` | sm-cadio | Invalid | `src/op.rs:180-202, 249, 329`; `source.rs:83-91` |
| `mesh.non_manifold_surface` | sm-mesher | Failed | `src/mesh_ops.rs:160, 191` |
| `htet.inverted_tet` | sm-modify | sm-modify's own error Display, then OpError | `src/htet.rs:72` |
| Typed `BuildIssue.code` (`facet.*`, ...) flattened into text | sm-rt, sm-server | Invalid/Failed | `sm-rt/src/plugin.rs:127, 136`; `sm-server/src/mesh_export.rs:604, 613` |

These prefixes look like codes but are context: `mesh.run:` (`sm-mesher/src/polyscheme.rs:67,74`),
`mesh.preserve_volume:` (`volfit.rs:116`, `voltet.rs:35`), `mesh.smooth:` (`sm-smooth/src/op.rs:177`),
`project.toml:` (`sm-engine/src/project.rs:90,95`) and `model.xml:` (`sm-csgio/src/openmc/mod.rs:209`). The intake
`parse_error` would read each of them as a code (false positives today). This is the main argument against
any text-parsing design.

Typed already, so out of scope for this ACR: `RtError::code() -> i32` (`sm-rt-api/src/error.rs:974`) and
`BuildIssue.code` (`:830`). Export loss notes are a separate path: they are typed `LossItem.code`, but sm-server
round-trips them through text (`sm-server/src/mesh_export.rs:45-51`) and then `starts_with("export.")`. That
path concerns notes, not errors, and the fix is in sm-server without a contract change.

ERRORS.md files: `crates/sm-csgbrep/ERRORS.md` and `crates/sm-cadio/ERRORS.md`. They are the source of documented codes for the intake test.

### 1b. Who reads text and who reads `code()`

| Consumer | How | Where |
|---|---|---|
| sm-mesher | `contains("surface is non-manifold")` on `GenerateFailure.reason` / `Attempt.message` | `src/mesh_ops.rs:170-186` |
| sm-mesher | rewrites text: `(OpError::Failed(m), Some(h)) => Failed(format!("{m}. {h}"))` | `src/auto.rs:532` |
| sm-rt | matches `Err(OpError::Invalid(m))` | `src/plugin.rs:292` |
| sm-boolean | `TopoError::NotCoincident(m) if m.contains("not adjacent")`; the string comes from frozen `sm-topo-api/src/join.rs:140` | `src/regularize.rs:263` |
| sm-csgbrep | `BooleanError::Unsupported(m) if m == PINCHED_RESULT \|\| m.starts_with("the cut curves branch")` (not a frozen type) | `src/partition.rs:216` |
| sm-lang | `HostError{code: e.code(), message: e.to_string()}`; the diagnostic text is `failed [{code}]: {message}` | `src/host.rs:252,260`; `interp.rs:827, 952, 1007`; `record.rs:572, 591` |
| sm-lang | `quoted_batch_ref` parses `'$...'` out of an error message | `src/interp.rs:2592-2595` |
| sm-server | `SessionError::new(e.code(), e.to_string())` becomes `RpcError.kind` | `src/error.rs:94, 116, 133-138`; `host.rs:609` |
| sm-protocol | `RpcError{code:i64, kind: code() string, message, data}`; no parsing | `src/error.rs:22-44` |
| sm-mcp | passes `kind` and `code` through; `lift` formats `"{kind} ({code}): {message}"` | `src/server.rs:41, 53-55, 251-255` |
| sm-py | Python class from `(rpc code, kind)`; `NativeError(code, kind, message, data)` | `src/errors.rs:12-23`; `py.rs:26-35` |
| sm-cli | renders JSON `code` fields; no parsing | `src/render.rs:96, 138-140, 228` |
| sm-rt-capi | `RtError::code()` as i32 status; no OpError | `src/status.rs:72-77`; `ffi/mod.rs:101` |
| intake test | Parses `diagnostics[0].message` as `... failed [kind]: [invalid op parameters: ]code: text`. It detects Internal by `"(Internal)"` in the text (GenerateFailure Display) and checks codes against the two ERRORS.md files plus `EXTRA_DOCUMENTED = ["mesh.non_manifold_surface"]`. | `crates/sm-cli/tests/milestone_w5_intake.rs:41, 159-175, 216-227, 497-531` |
| `tools/intake/manifest.json` | 16 rows `expect: refused:<code>` (6 `csg.unsupported`, 3 `csg.kernel`, 2 `csg.too_large`, 2 `step.no_solids`, 1 `csg.overlap`, 1 `csg.unbounded`) | the file |
| `tools/census` | Uses only diagnostic codes (`census.py:149`, `mesh.auto_tet`), not error codes | the file |
| Tests | About 250 `contains("csg.\|step.\|mesh....")`-style assertions in 16 crates (estimate): sm-cadio 40, sm-csgbrep 39, sm-mesher 36, sm-diag 33, sm-cli 31, sm-modify 16, sm-rt 15, ... A few let-else destructure `OpError::Failed/Invalid`: `sm-mesher/src/mesh_ops.rs:738,747,751`, `mesh_ops/non_manifold_tests.rs:127,168,181`, `sm-cadio/tests/it/op_level.rs:45`, `bad_files.rs:132` | the files listed |

## 2. Blast radius of the text

- **Pinned hashes:** none cover an OpError Display. Errors discard the op, and diagnostics are not part of timeline nodes. `MeshEntry.plan` (which holds `Attempt`s) is documented "Not hashed" (`sm-layer-api/src/mesh.rs:25`).
- **Goldens in census-base:**
  - `golden-reviewed` rows pin sm-lang `op_failed.txt` (`failed [invalid-params]: invalid op parameters: ...`), `op_failed_wrong_kind.txt` (`[wrong-kind]`) and `session_unsupported.txt`.
  - They also pin sm-mcp `session.out.jsonl`/`.respell.jsonl`, whose error objects carry only uncoded errors, and sm-protocol `rejected.json`, which holds protocol-level errors only.
  - These goldens pin the **`code()` string** and the Invalid Display. They do not pin any dotted code.
- **Census data row:** `census-base.txt:34` pins sm-csgio `ImportError` Display (`error: unsupported (line 7): ...`). It is not a frozen type, and it moves only if sm-csgio text changes.
- **`tools/platform/expected.txt`, `pins.env`:** no error text.
- **`tools/intake/manifest.json`:** the 16 `refused:<code>` rows are asserted through the text parse above.
- **Conclusion:** an ACR that keeps (i) every Display byte-identical and (ii) `OpError::code()` unchanged for all errors moves no pin. Keeping Display byte-identical is feasible under designs A and B below. Changing `code()` to return dotted codes would change `RpcError.kind`, the `[kind]` in sm-lang text and the intake kind parse. Do not do it.

## 3. Contract change

### 3a. Machine-readable code on OpError

Construction and match sites in `crates/*/src` (estimate, `OpError::X\b`):

| Variant | src | tests | non-call uses (`map_err(OpError::Failed)` etc.) |
|---|---|---|---|
| Failed | 104 | 55 | 5 |
| Unsupported | 21 | 7 | 2 |
| Invalid | 246 | 30 | 14 |

Coded emitters are only a small subset: about 50 sites in sm-csgbrep, sm-cadio, sm-mesher, sm-rt and sm-modify (estimate).

| | A: new variant `Refused(Refusal)` | B: code field on the existing variants | C: typed enum of codes in sm-op-api | D: accessor that parses the prefix |
|---|---|---|---|---|
| Source compatibility | Additive (`OpError` is `#[non_exhaustive]`). Step 1 touches only sm-op-api. | Breaks about 370 src + 90 test references in about 20 crates. Loud but huge. | A closed set in a frozen crate: about 70 codes today, and every new code needs an ACR. Contradicts crate ownership. | Zero edits |
| Match sites | **Silent hazard:** about 10 sites stop matching without a compile error (listed in 1b). They need a grep checklist in step 2. | Compile errors find them all | as A or B | none |
| Wire (sm-protocol) | Unchanged (`code()` returns the legacy kind). Optional `data.refusal` in step 2. | same | same | same |
| Determinism | Static strings, no maps | same | same | same |
| Display byte-identical | Yes, by construction (below) | Yes | Yes | trivially |
| Ambiguity | none | none | none | **False positives:** `mesh.run:`, `mesh.preserve_volume:`, `mesh.smooth:`, `project.toml:` |

**Recommendation: A.** Proposed signatures (sm-op-api `error.rs`):

```rust
/// The legacy kind a refusal is reported under (keeps `code()` and Display unchanged).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RefusalKind { Invalid, Unsupported, Failed }

/// A refusal with a stable machine code (`<area>.<snake>`, the op-name grammar).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Refusal {
    pub kind: RefusalKind,
    pub code: std::borrow::Cow<'static, str>,
    pub message: String,
}
impl std::fmt::Display for Refusal {          // byte-identical with today's emitters
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.kind {
            RefusalKind::Invalid => write!(f, "invalid op parameters: {}: {}", self.code, self.message),
            _ => write!(f, "{}: {}", self.code, self.message),
        }
    }
}

// in enum OpError:
    /// A typed refusal: `code()` is the legacy kind's code, `refusal()` the machine code.
    #[error("{0}")]
    Refused(Refusal),

impl OpError {
    pub fn invalid_code(code: impl Into<Cow<'static, str>>, message: impl Into<String>) -> Self;
    pub fn unsupported_code(code: impl Into<Cow<'static, str>>, message: impl Into<String>) -> Self;
    pub fn failed_code(code: impl Into<Cow<'static, str>>, message: impl Into<String>) -> Self;
    /// The typed refusal, if any.
    pub fn refusal(&self) -> Option<&Refusal>;
    /// Payload text of Invalid/Unsupported/Failed/Refused without the code (for re-wrap sites).
    pub fn detail(&self) -> Option<&str>;
}
// code(): OpError::Refused(r) => match r.kind { Invalid => "invalid-params", Unsupported => "unsupported", Failed => "failed" }
// pass-throughs: ApplyError::refusal(), TimelineError::refusal() (Op/Apply arms; RegistryError::Query source).
```

A contract unit test should pin each of the three Display forms against the legacy `format!` text. It should
also add `debug_assert!` on the code grammar inside the constructors.

Other frozen enums (checked):

| Enum | Kind carried as text today? | Action |
|---|---|---|
| MeshError, ModelError, LayerError, GeomError, QueryError, RtError | No (`String` / `&'static str` payloads, no code prefixes or text matches found) | none |
| TopoError | `NotCoincident(&'static str)` matched by text at `sm-boolean/src/regularize.rs:263` | Optional: `pub const RANGES_NOT_ADJACENT: &str` in `sm-topo-api` (`join.rs:140`); the consumer compares `==`. No variant is needed, and the conformance tests assert the static strings already (`sm-testkit/src/topo_conformance/join.rs:257`). |
| LayerError to OpError | Flattens to `Failed(to_string())` (`sm-layer-api/src/error.rs:97-101`) | none |
| SchemeError, GenerateFailure, Attempt | Yes (BL-13) | 3b |

### 3b. BL-13: a typed failure code on Attempt and GenerateFailure

Both types are `#[non_exhaustive]` and derive `Serialize`, `Deserialize` and `Eq`. `Attempt` also has
`PartialEq`. `&'static str` cannot be deserialized, so use `Cow`:

```rust
// Attempt and GenerateFailure, new field:
    /// Stable machine code of the failure (`mesh.non_manifold_surface`, ...), when the scheme gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<std::borrow::Cow<'static, str>>,
// builders:
impl Attempt { #[must_use] pub fn with_code(self, code: impl Into<Cow<'static, str>>) -> Self; }
impl GenerateFailure { #[must_use] pub fn with_code(self, code: impl Into<Cow<'static, str>>) -> Self; }
```

The propagation sits in the orchestrator's crate. Without it, sm-mesher still needs text matching:

- `driver.rs:630`: the `Attempt` literal gets `code: code_of(&e)`, which is the `GenerateFailure.code` of `SchemeError::Generate`.
- `planner.rs:948-954`: the re-recorded `Rejected` attempt copies `prev.code`.
- The other literals get `code: None`: `planner.rs:728, 761, 832, 870, 921`, `error.rs:65, 78` (estimate).
- Display of GenerateFailure (`error.rs:1129`) is unchanged.

Bytes stay the same because of `skip_serializing_if`, and only the tet non-manifold failure will set a code. No
pinned plan output contains such an attempt (no `"NotApplicable"`/`"phase"` hits in any golden or data file).

A typed enum `FailureCause` was rejected for the same reason as design C.

### 3c. BL-7 and BL-8: same window?

The contract part of each is additive and compile-neutral, so both can ride in the step-1 commit. Neither needs
an implementing crate to change in the same commit, provided that:

- `Patch` (non_exhaustive, `patch.rs:297-298`) and `GenCtx` (non_exhaustive, `scheme.rs:307`) are built outside sm-scheme-api only through `::new`;
- `Driver` (NOT non_exhaustive, `driver.rs:157`) has no struct literal outside sm-scheme-api (grep: none);
- `DriverOptions` is `Copy` (`driver.rs:26`), so it must NOT receive a token.

BL-7 (needs the written request that OR-ag never produced):

```rust
// Patch, new field (Patch::new sets None):
    /// Scheme-specific run report (for tetmesh the restore/protect reports); never affects the mesh, not hashed.
    pub report: Option<Params>,
impl Patch { #[must_use] pub fn with_report(self, r: Params) -> Self; }
```

It is generic, so no tet type enters the contract. The consumer reads it through
`Meshed.patches` (`driver.rs:626`). Open question: sm-mesher re-measures encroachment itself
(`mesh_ops.rs:486-499`), so BL-7 may be moot. The alternative is to rule it closed.

BL-8 needs three frozen points plus two implementers (in a later step):

```rust
// sm-op-api (op.rs): expose the token without progress side effects
impl ApplyCtxScope<'_> { pub fn is_cancelled(&self) -> bool; }
// sm-scheme-api
pub struct Driver<'r> { ..., pub cancel: Option<ApplyCtxScope<'r>> }   // + #[non_exhaustive] while here
impl<'r> Driver<'r> { #[must_use] pub fn with_cancel(self, s: ApplyCtxScope<'r>) -> Self; }
pub struct GenCtx<'a> { ..., pub cancel: Option<ApplyCtxScope<'a>> }   // GenCtx::new unchanged (None)
impl GenCtx<'_> { pub fn is_cancelled(&self) -> bool; }
pub enum SchemeError { ..., /// Cancellation was requested; no fallback, no replan.
    #[error("operation cancelled")] Cancelled }
```

The driver checks the token between waves and, after any job error, returns `SchemeError::Cancelled` before
`blame`/replan. Do NOT add `FailureKind::Cancelled`: `allows_fallback()` (`error.rs:1075`) would let it replan.

Implementers later:

- sm-scheme-tet: a cancel hook in `TetOptions` (its own type). 25 `TetOptions {..}` literals exist, all with `..d()`/default per grep.
- sm-mesher: passes `ctx.scope()` and maps `SchemeError::Cancelled` to `OpError::Cancelled` in `failed()` (`mesh_ops.rs:189`).

## 4. Staging plan

**Step 1 (orchestrator, one commit; no pin can move).**

- Crates: sm-op-api (`error.rs` variant, struct, accessors and pass-throughs; `op.rs` `is_cancelled`) and sm-scheme-api (`error.rs`, `driver.rs` about 5 sites, `planner.rs` about 7, `patch.rs` 1, `scheme.rs` 1).
- Optionally sm-topo-api (1 const).
- Edits outside these crates: 0 (estimate, reasoning from `#[non_exhaustive]`; not compiled).
- No behaviour or text change: nothing emits `Refused` yet.
- Gate: full workspace build, clippy, the contract Display test, and a census compare with zero diff.

**Step 2 (emitters and consumers switch; Display identical; no pin should move).** Workers with disjoint crates:

| Worker | Crates | Work (estimate) |
|---|---|---|
| W-a | sm-csgbrep, sm-rt | About 28 csg sites switch to `*_code(...)`, keeping today's kind (the sm-rt kind fix waits for step 3). sm-rt `plugin.rs:292` matches via `code()`/`detail()`. |
| W-b | sm-cadio, sm-modify | `From<StepError>` (1), op/source (about 10), htet (1). Tests `op_level.rs:45`, `bad_files.rs:132` move to `refusal()`. |
| W-c | sm-scheme-tet, sm-mesher | The tet `explain()` sets `.with_code("mesh.non_manifold_surface")` (`scheme.rs:600-601`). sm-mesher's `non_manifold_reason` matches `code`. `failed()` emits `failed_code`, `auto.rs:532` re-wraps `Refused` too, and 6 let-else tests are updated. |
| W-d | sm-engine, sm-lang, sm-server, sm-cli (tests) | `EngineError::refusal()`; `HostError.refusal: Option<String>` (14 literals in sm-lang, 2 in sm-py, 2 in sm-server); `SessionError` puts `data.refusal` only when present. The intake `parse_error` reads the typed code and asserts it equals the text parse. W-d merges **last**. |

- Pins: none should move. Error goldens hold only uncoded errors, so `data.refusal` is absent there.
- Combine check: grep for `OpError::(Failed|Invalid|Unsupported)\(` patterns in `matches!`/let-else across the workspace finds the silent misses.

**Step 3 (located behaviour fixes; pins and intake rows MAY move, each move ruled).**

| Worker | Crates | Fix |
|---|---|---|
| W-e | sm-boolean | BL-9: a coverage check in the one-pass imprint, using `ImprintOutcome.faces`/`edges` against the expected interface. The ignored test `one_pass_slab_over_hexagons_with_pins` becomes live. |
| W-f | sm-csgbrep | Merge statuses: after each `merge`/`imprint_bodies(merge:true)`, any `Near`/`Overlapping`/`Conflict` pair becomes a `csg.merge` refusal or a note (needs a ruling). Intake rows can flip. |
| W-g | sm-mesher, sm-scheme-tet | `conform_loop` keeps the error (`"remesh_error": {code, message}` in the conform report, an info diagnostic, not hashed); the BL-8 hook; BL-19 cap accounting. |
| W-h | sm-rt (+ others from the review list) | `csg.unsupported` under Unsupported (`overlaps_query.rs:91`); caps that stop silently, taken from the Review tab. |

## 5. Rulings needed

1. **Design A over B.** Accept the silent-match hazard (about 10 sites plus a combine grep), or pay for B (about 460 edits, loud).
2. **Code ownership and namespace.**
   - Does the tet scheme emit the op-level code `mesh.non_manifold_surface` directly, or a scheme code that sm-mesher maps?
   - Are codes always `<area>.<snake>`, and which ERRORS.md lists `mesh.*`/`htet.*`? Today `EXTRA_DOCUMENTED` in the intake test hard-codes it.
3. **Wire exposure.** Add `data.refusal` in step 2, or keep the code internal for now? The first choice changes MCP/py/JSON output for coded errors only.
4. **BL-7.** Is it still needed (sm-mesher re-measures)? If yes, is the shape `Option<Params>` or a typed struct?
5. **BL-8 scope.** `ApplyCtxScope` in `Driver`/`GenCtx` (progress plus cancel) or a bare cancel flag. Progress from parallel jobs is nondeterministic in order (UI only).
6. **Item 6 policy.** Is a non-`Mergeable` merge pair after import a refusal or a warning note? It decides which intake rows may flip.
7. **Is `csg.too_large` under Invalid the "right kind"?** It is a cap, not a bad parameter. Changing it changes `code()` and the `[kind]` text, but not the intake `expect` value.
