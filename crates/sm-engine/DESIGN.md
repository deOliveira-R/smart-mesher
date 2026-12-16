# sm-engine: design

## Positioning

`sm-engine` is similar to **git's storage model** (immutable content-addressed objects, one small
file per ref, a per-checkout HEAD and reflog) and to **Cubit's journal/undo** (every modeling
action is recorded and replayable). It differs in what is versioned and when it is saved: the
project stores the **op DAG itself**, each node carrying the hash of the state it produced, and it
saves **after every action** with crash-safe incremental writes, not on an explicit "save" or by
appending to one linear journal file. That gives:

- fork, checkout, undo and replay that reproduce state hashes bit-for-bit; every open replays and
  verifies each node's recorded hash from the nearest valid snapshot (or from the root when there
  is none), where snapshots are trusted up to their own node (see Open);
- project files that git merges without conflicts when independent branches are added (node files
  are never rewritten, each branch owns one ref file; the only possible text conflict is two
  writers moving the same branch);
- one JSON facade (`Workspace`) over registered plugins, so a server, an MCP adapter or Python
  bindings drive the same operations without knowing any op type.

## Scope

The contract crate `sm-op-api` owns ops, layers, state, hashing, the timeline DAG and `Session`
(replay, undo, branches). It performs no I/O. `sm-engine` adds, per W0a decision 7:

| Piece | Module |
|---|---|
| Project directory format, `project.toml` | `project`, `fs` |
| Atomic writes, write lock, crash injection | `fsio` |
| `.cache/`: HEAD, reflog, redo stack, snapshots | `cache` (private) |
| Durable process journal (`history = "process"`) | `journal` |
| Script export: the `path` and `journal` views | `script` |
| Diagnostics policy, clocks | `policy` |
| Facade: plugins, apply/query/checkout/fork/undo, autosave, open | `workspace` |

## On-disk format (format version 1)

```
<project>/
  project.toml                 format, name, [units], [history], [tolerances], [metadata], unknown keys kept
  .gitignore                   "/.cache/" (written at create)
  timeline/ops/<hash>.toml     node files, text exactly as Timeline::node_file
  timeline/refs/heads/<name>   "<hash>\n"; nested names are directories
  timeline/journal/<seq>-<h>.toml   the process, one file per step; only with history = "process"
  .cache/                      gitignored, per checkout; never required
    HEAD                       one line of JSON: {"ref":"main"} | {"node":"<hash>"} | "empty"
    reflog.jsonl               append-only, one ReflogEntry per line (newest 10 000 kept at open)
    redo.json                  redo stack, bottom first
    snapshots/<node>.snap      state snapshot (binary container, SHA-256 trailer)
    lock                       advisory lock held while the project is open for writing
```

`project.toml` is validated so that it survives a CRLF checkout (no control characters in
strings) and has no timestamps, so it does not change when nothing changed. Unknown top-level keys
are kept in `ProjectConfig::extra` and written back; a `format` newer than 1 is refused
(`unsupported-format`). Node and ref text come from `Timeline::node_file` / `ref_file`, so the
files equal `Timeline::to_files`, and `Timeline::from_files` re-hashes every node against its
file name on load.

HEAD is per checkout (W0a decision 1), so it lives in `.cache/`. ARCHITECTURE §4 still shows
`timeline/HEAD` and needs the orchestrator's amendment (see the report).

## Two modes of use, the history setting and script export (ruling F13)

A project is used in two ways, and neither is "the default". **Scripted (cold):** a script goes in,
an answer comes out, and a replay does it all again. **Interactive (warm):** a live session
(`smesh --warm`, the MCP server on the warm server) on a project. A good interactive session
bootstraps a scripted one, so a session can return its script, and that script runs from cold to
the same state: `Workspace::export_script` (protocol `session.script`, `smesh script`).

**Two views, selectable.** `path` (default) is the lean script, the ops on the chain from the root
to a branch tip, written by `sm_lang::record_script`; undone and abandoned work is not in it.
`journal` is the full process in order: every op as applied, and `timeline.undo()`,
`timeline.redo()`, `timeline.checkout(..)`, `timeline.branch(..)` as statements. Running a journal
on a fresh project reproduces the timeline nodes, the refs and the tip. The states, the node graph,
the refs and where HEAD stands always reproduce; the node *hashes* also do when the replay uses the
source's `--author` and `--fixed-time` (a node hash covers author, time and message; the script's
header says which values the source used, or that they varied). The script never carries a node
hash: a node it must address (`timeline.checkout(node: ..)`, `timeline.branch(.., at: ..)`) is bound
to a variable (`let jn0 = timeline.head().node`) when the replay stands on it, so a replay under
other metadata still runs. A journal replays to the same lean
script: the `path` view of a project rebuilt from a journal equals the `path` view of the source.

Export is a pure function of the timeline and the steps. The journal export follows the steps
through a model of HEAD and the refs and checks each against where the process says it stood; at
the end the model must equal the session's refs, HEAD and position. If it does not (a trimmed or
foreign log, journals of clones that diverged) the export fails with `journal-incomplete` (or
`process-not-recorded` on a `path` project, see below): a partial process is never returned as if
it were whole. `ScriptOptions::verify` also replays the text in a scratch session, the way `smesh
run` would (one author and time for every node), and compares the state after every op, every ref's
tip state, and HEAD and the position's state.

A *durable* journal describes the project, not one checkout: HEAD is per checkout (a fresh clone
stands on `main` wherever the origin ended), so for it only the refs must end equal, and a step that
starts elsewhere than the model stands gets the checkout it implies (written as `// implied
checkout`). A log of this checkout (cache or memory) is strict: every step of one writer must
start where that writer's step before it ended. With two writers on one live mesh each writer has
its own HEAD: the cache log keeps the reflog's `writer` label (journal files never carry it), a
named writer's steps are followed from where each starts, and before the default writer's next
step, and at the end, the script checks out the shared HEAD again (or, inside a named writer's
turn, that writer's HEAD).

Every ref edit has a statement: `timeline.reset`, `timeline.delete_branch`,
`timeline.rename_branch` and `timeline.branch(.., switch: false)`, so today's journals export with
`complete = true`. A step the language could not say would be written as a `// NOT REPRODUCED ...`
comment, with `complete = false` and a note.

**Staged inputs** are named in the ops by content hash only. The export lists them (`inputs`,
and `// requires input sha256:..` in the header) and, when the source project holds the blob,
starts the script with `let inputN = session.stage("inputs/<sha256>.stp")` and `assert
inputN.sha256 == "<sha256>"`: copy `inputs/` next to the script's project and it runs anywhere. A
missing file is an `io` error and a changed one fails the assert, both before the first op, so an
input can never silently produce a different result. (The scan finds every `{"sha256": ..}` in an
op's params, so OpenMC decks are covered as well as STEP files.)

**`history = "path" | "process"`** in `project.toml` (default `path`, and then omitted from the
file, so a project made before the setting is written back byte for byte):

* `path`: the outcome is the project. Nothing is written beyond the timeline. Undo, redo and
  checkouts live in the gitignored `.cache/reflog.jsonl` (newest 10 000 steps, never
  authoritative). The journal view of such a project works from that log while it covers the
  whole process; otherwise (a fresh checkout, a trimmed log) it fails with
  `process-not-recorded`, saying plainly that the process was not recorded.
* `process`: recording the process is a deliberate choice. Every apply, undo, redo, checkout,
  branch and reset is appended to `timeline/journal/` and committed with the project. One small
  TOML file per step (`seq`, `action`, `ref`, `from`, `to`; `value` for a `history` entry), named
  `<seq, 10 digits>-<12 hex of the entry hash>.toml`, written once, never edited: concurrent
  clones only ever add files, so a git merge cannot conflict. No time and no author are stored
  (the file is a pure function of the step; the nodes keep their own metadata), so the same session
  writes the same bytes. The log order is `(seq, file name)`.
* Switching is itself recorded: a `history` entry with `value = "path"` or `"process"`. Switching
  to `process` first writes the steps the journal lacks, taken from this checkout's cache log when
  it is complete and agrees with the journal (`journal::switch_steps`). Switch with
  `Workspace::set_history`, `smesh history <value>` (closed project), or `smesh new --history`.

Where it lives in `persist`: after nodes and refs, the journal entries first, then the cache log,
each counted separately so a failure between them never writes a step twice. Known limits, all of
which fail closed (`journal-incomplete`, never a script that differs silently):

* A crash between the ref write and the journal append leaves a step in the project that the
  journal lacks (the writes cannot be atomic across files). The project opens and works; its journal
  view is refused from then on. (`tests/it/history.rs` sweeps every write point.)
* Switching to `process` on a project whose cache log is absent or incomplete (a fresh clone, a log
  trimmed at 10 000 steps) cannot recover the earlier process: the journal starts mid-way and is
  refused. A baseline entry (refs and HEAD at the switch, exported as a refs-style record first)
  would fix this and is not built. Use `smesh new --history process` to record from the start.
* Journals of clones that diverged are interleaved by `(seq, file name)`; if the interleaving does
  not lead to the refs, the export is refused, not repaired.

## Atomic writes and the crash argument

Every file is written by `atomic_write`: temp file in the same directory (`<name>.<pid>-<n>.lock`),
`fsync` (with `Durability::Full`), `rename` over the target, directory `fsync`. A reader or a
crash sees the old file or the complete new one. Temp names end in `.lock`, which no ref name may
(`valid_ref_name`) and no node file name matches (`<64 hex>.toml`), so they can never be loaded as
data; `open` deletes them (the write lock makes that safe).

`Workspace::save` (also run after each mutating call when autosave is on) writes in this order:

1. node files for the nodes recorded or re-baselined since the last save (immutable, so a crash
   cannot damage an existing node);
2. refs that clash with a ref being written (file versus directory, or case-only) are deleted;
3. new and moved ref files; then **HEAD**; then the remaining deleted refs;
4. redo stack; reflog append.

Consequences, each pinned by a test: a ref never points at a node that is not on disk; a branch is
never lost to a rename or delete (the new name is written before the old is removed); HEAD never
names a branch that is already gone; after a crash at any point the project opens, every branch tip
replays to its recorded state hash, and the workspace accepts further ops. The one exception is
documented: renaming a branch across a file/directory shape (`a` to `a/b`) must delete `a` first,
so a crash in between loses that name (its nodes stay).

Node files are written parents first, one depth level at a time (a level in parallel when it is
large), so the files on disk are closed under "parent" after a crash or a failure at any point of
a save of many nodes: a node whose parent is missing does not load. Within a level the directory
is synced once, not per file, and before any ref names the nodes. A script that records N ops with
autosave off and saves once (`smesh` does this for every project command except `serve` and `mcp`)
therefore pays N file syncs plus one directory sync per level and three small writes for the refs,
HEAD and reflog, instead of about six syncs per op. A chain (every level one node) still syncs the
directory per node: the parent has to be durable before the child, and a file `fsync` does not
promise that for its directory entry. `tests/crash.rs` sweeps one save of a four-op batch
(`crash_during_the_one_save_of_a_batch_*`); the first version of that sweep found a save of several
nodes written in hash order leaving a child without its parent.

Incrementality: autosave touches one node file, one ref file, and appends one reflog line,
independent of timeline length (`autosave_writes_only_what_changed` counts the I/O points).
The dirty node set is explicit (`apply` and re-baseline add to it); refs are diffed against what
is on disk, which costs O(branches).

`FaultInjector` makes this testable: each atomic write has three points (half-written temp,
complete temp, renamed) and each delete one. `tests/crash.rs` runs a scenario once to count the
points, then once per point, killing the writer there. Writes run sequentially while an injector is
installed, so numbering is deterministic. Mutation checks confirm the sweeps catch refs-before-nodes
and HEAD-after-deletes orderings.

`Durability::Fast` skips `fsync` (process crashes stay safe, power loss may leave a ref ahead of its
node). The default is `Full`.

## Open

1. read and validate `project.toml`; take the lock (not for read-only); sweep temp files;
2. read `timeline/` (files in parallel with rayon, results collected in path order so the first
   error reported never depends on scheduling), `Timeline::from_files`;
3. HEAD from `.cache/HEAD`. A damaged or dangling HEAD (a branch deleted by a pull, a node that no
   longer exists) falls back to `Timeline::default_head` with a warning. An unborn branch is kept
   only for an empty project or when the redo stack shows the branch was undone to its root;
4. reflog (a torn tail is tolerated and the file rewritten), redo stack (dropped with a warning if
   it no longer chains to the position);
5. snapshot seed: the nearest ancestor of HEAD that has a *valid* snapshot file. A snapshot is
   valid when (a) it decodes (SHA-256 trailer), (b) every `op:<name>` / `layer:<name>` / `service:<name>` version
   recorded with it still equals the current `impl_version` / `DIGEST_VERSION` / injected
   `Services::versions()` entry (the recorded ops and services are those in the checks on the path
   from the root to the snapshot's node, nested batch ops included; the layers are those in the
   snapshot; a service no longer injected counts as changed), (c) `Registry::restore` succeeds and the
   restored state matches both its stored hash and the node's recorded `check.state` (our check,
   before `Session::seed_state`, so it holds under every replay policy). A snapshot failing (b) was
   written by other code, not damaged: it is ignored with a warning and kept on disk, and the search
   continues with an older ancestor, else the root. One failing (a) or (c) is deleted with a warning.
   Snapshot files carry the magic `SMSNAP02`; older containers fail (a) and are dropped;
6. `Session::open_with` replays from the seed, strictly by default (`Diverged` / `Upgraded` stop
   the open). `ReplayPolicy::Warn` / `Rebaseline` are available through the builder; re-baselined
   node files are rewritten.

Verification guarantee: ops after the seed are replayed and each node's hash is compared with
its recorded check, so every node *after* the seed is verified on every open. Nodes up to the seed
are not replayed: the snapshot is trusted up to its own node, checked only against that node's
recorded `check.state`. A full re-verification is a replay from the root (delete `.cache/snapshots`).

A missing or garbage `.cache/` is always survivable: nothing there is authoritative.

## Project tolerances

`project.toml` `[tolerances]` (`linear` in project units, `angular` in radians) is an
engine-level *default* recorded with the project; the engine itself never reads it for replay and
it is not part of any hash. A consumer that needs a `sm_model_api::Tolerance` builds it as
`Tolerance { linear: t.linear, angular: t.angular, relative: Tolerance::default().relative }`:
`linear` and `angular` map one to one and the relative tolerance is not stored, so it keeps the
`sm_model_api` default (1e-9). With no `[tolerances]` table the whole `Tolerance::default()` applies.
Ops that carry their own tolerance parameter override it.

## Branches, undo, redo

`fork(name, at)` = `create_branch_at` + checkout of the new branch (rolled back if the replay
fails or is cancelled). `delete_branch`, `rename_branch`, `reset_branch`, `checkout(Rev)`, `undo`,
`redo` delegate to `Session` and then save. Undo moves the branch ref (git reset) and keeps the
node, the redo stack is persisted, so undo/redo survive a restart. The facade refuses to create or
rename onto the name of the unborn branch HEAD is attached to (the session would otherwise keep an
empty position under a born branch; see the report).

## Diagnostics policy

`DiagnosticPolicy { verbosity, stop_on_warning, suppress }`. Diagnostics are not part of any hash,
so policy never changes node or state hashes. `apply` runs `Session::prepare`, looks at the
`Delta`, and only then `commit`s: with `stop_on_warning` a non-suppressed warning fails the call
with `stopped-on-warning`, nothing is recorded, the state and id counters are untouched. Per call,
`accept_warnings` overrides the stop. `verbosity` and `suppress` only filter what the
`ApplyReport` shows (`hidden_diagnostics` counts the rest).

## Facade

`Workspace::builder().plugin(..).services(..).policy(..).clock(..).durability(..)` then
`memory()`, `create(path, config)` or `open(path)`. JSON entry points: `apply_json(op, params,
&ApplyOptions)` (params canonicalized, migrated, re-encoded before hashing, so JSON and typed
clients record the same node), `query`, `query_at(rev)`, `catalog_json`, `status`, `log`;
`Status`, `ApplyReport`, `LogEntry`, `ApplyOptions` are `Serialize` (and `ApplyOptions`
`Deserialize`) for a server. Long ops can run off-thread: `prepare_base()` then
`commit_prepared()`. Errors carry stable kebab-case `code()`s. If saving fails after an op was
recorded, the error is `not-persisted { node }`: the op is in memory, `dirty()` is true, and
`save()` retries from where it stopped.

## Determinism

No `HashMap` iteration influences output; everything is `BTreeMap`/sorted. Parallelism is limited
to reading and writing independent files; results are collected in index order and errors are the
first in index order. `tests/determinism.rs` runs a 200-op, three-branch session under
`sm_testkit::determinism::check` (repeat, 1 vs 4 rayon threads, concurrent runs) and compares every
state hash and a hash of all project files; a fixed clock makes node hashes reproducible too.
Wall-clock time only enters through the `Clock` (node `time`), and temp-file names (never observable
after success) use pid and a counter.

## Performance

Criterion bench `benches/engine.rs` (4-core sandbox, noisy disk, so treat I/O figures as
indicative):

| Bench | Time |
|---|---|
| `apply` in memory (typed / JSON) | 12 µs / 11 µs |
| JSON query | 0.44 µs |
| `apply` with autosave, no fsync | 0.33 ms |
| `apply` with autosave, full fsync | 2.0 ms |
| bulk save 5 000 nodes, tmpfs, 1 vs 4 threads | 97 ms vs 57 ms |
| `load_timeline` / `open` with replay, 5 000 nodes | 116 ms / 136 ms |
| `open` with snapshot at the tip, 5 000 nodes | 124 ms |

Open time is dominated by reading and hashing node files (`Timeline::from_files` verifies every
hash single-threaded); snapshots remove the replay but not that. One file per node is the known
scaling limit (see the report).

## Tests (`cargo test -p sm-engine`)

`history`: a project from before the setting (`tests/data/pre_f13_project`, written by the code
before the setting existed) is byte-identical after open, status and an op, and gets no journal;
one file per step and the same bytes for the same session; the switch is recorded and backfills;
the journal view from the durable log in a fresh clone, from the cache log, and the typed
`process-not-recorded` / `journal-incomplete` refusals; `verify` of both views.


| File | What it pins |
|---|---|
| `tests/timeline.rs` | fork/checkout/replay bit-identical; cold derived cache; JSON = typed node; plugin order independence; branch rules; off-thread prepare |
| `tests/persistence.rs` | layout, open round trip, incremental autosave, undo/redo/branch persistence, snapshots (seed, prune, stale), damaged cache, lock, read-only, project.toml, tampering and re-baseline, junk files, HEAD fallback |
| `tests/crash.rs` | exhaustive crash-point sweeps for apply, fork, rename/delete, undo/redo, attached-branch rename, shape change, project creation |
| `tests/git.rs` | real `git`: commit, clone (also `autocrlf=true`), merge of independent branches, same-branch conflict confined to one ref file, older checkout under a stale cache |
| `tests/policy.rs` | verbosity, suppression, stop-on-warning |
| `tests/determinism.rs` | bit-identical across runs and 1/N threads; scheduling-independent errors |
| `tests/property.rs` | random op/fork/checkout/undo/redo/branch sequences: disk = memory = twin, with mid-sequence restarts |
| unit tests | snapshot codec (every truncation and bit flip), atomic write at every crash point, lock, RFC 3339, policy, config |

The demo plugin set (a counter layer, ops and queries split over two plugins) lives in
`tests/common/mod.rs` and is used only by tests and the bench.
