# W6 speed survey: the session and command-line path (area SESSION)

Base: main `b85ec0e3` (worktree detached at `fab97be8`, docs only on top). Release binary of `sm-cli`
(`CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`). Probe scripts: `docs/design/w6/speed/session/`
(they hard-code the scratchpad paths of this run; logs are copied to
`/private/tmp/claude-501/s/606246766085/scratchpad/w6s-session-*.log`).

Machine note: Apple silicon laptop, shared. `uptime` showed load 50 to 210 during the runs, so user
CPU seconds are inflated and noisy (the same `status` read 1.26 to 1.73 s). Ratios inside one
interleaved block are more reliable than absolute numbers. Threads: `RAYON_NUM_THREADS=1` for the
hex mini and the op-count probes, 4 for the tet N2 project. The one allowed Colab job (tet N2) ran
no measurement: `colab.sh` called `/usr/bin/time`, which that image lacks (all 8 calls rc=127). I did
not retry (one job per agent), so every number below is local.

## 1. Findings, ranked by measured gain

| # | Finding | Measured share | Change | Factor (basis) | Output |
|---|---------|----------------|--------|----------------|--------|
| 1 | Every CLI call re-meshes: the stored script is replayed at open | 100% of every call that needs state: hex mini 1.2 to 1.7 s of 1.7 s; tet N2 21 to 30 CPU s (6 to 11 s wall at 4 threads) of 28 to 30 s. Export, query, validate, quality, appended op add 0.0 to 0.3 s on top | A warm per-project session: `smesh` talks to a per-project server process (socket) that holds the replayed `Workspace`; the one-shot CLI becomes a client | Per extra call: hex 1.7 s to about 0.04 s, tet 28 s to about 0.13 s (prototype: the existing `smesh serve --stdio`, open once then queries) | bit-identical |
| 2 | `status`, `log`, `hash`, `record` replay although they need no state | Same 100% as 1: `status` 1.2 to 1.7 s (hex), 21 to 28 CPU s (tet); the floor is 0.02 to 0.09 s (measured as `status` with HEAD at the import or `mesh.auto` node) | Open timeline-only (no replay) for the read-only metadata commands; replay on first state access | hex 50x, tet 300x on these commands only (prototype proxy: HEAD at an early node) | bit-identical, except these commands stop detecting a diverged node (strict replay is skipped) |
| 3 | `fsync` per op: every op of a `run -p` script persists with full durability | 400 trivial ops: 12.0 to 15.0 s wall, 0.57 s sys, 0.28 s user; 99% of wall is the syncs. Exit scripts have 5 to 6 ops: 0.15 s (3%) | One durability barrier at the end of a script (and on error), or `Durability::Fast` inside a `script.run` | 12 to 15x on op-loop scripts (prototype: standard distribution built with `Durability::Fast`: 15.0 and 11.9 s to 1.03 and 0.96 s) | bit-identical |
| 4 | State hashing is portable-code SHA-256 (sha2 without `asm`) | 400 `model.move` ops: 94% of run time under `Check::of` and `ModelLayer::digest` (sample, n=800); mesh replay: 3% (tet) to 12% (hex mini, of which about half is SHA) | `sha2 = { version = "0.10", features = ["asm"] }` in `crates/sm-op-api/Cargo.toml` (aarch64 hardware SHA; on x86 without SHA-NI the asm fallback) | model-op loops 3.3x (3.2 and 4.3 s to 0.95 and 1.38 s); mesh scripts 1 to 3%; no change on the exit workloads (measured: mini full run 3.54 s vs 3.52 s) (prototype) | bit-identical (state hash and a 100-op output compared equal) |
| 5 | `undo` and `checkout`/`query --at` replay twice | tet N2: `undo` 49.9 CPU s against `status` 21.4 and 28.4 (about 2x); `redo` 30.2 | After replay, keep the state before the last op in the `recent` cache (`Session::replay` keeps only every 16th depth) | undo 2x to 1x (prototype: not built; the 2x is measured, the fix is estimated to be one `State` clone, which is `Arc`-shared) | bit-identical |
| 6 | Model-layer digest is O(model + lineage log) per op, so N ops cost O(N^2) | `model.move` on the 35-volume mini model: 50 ops 0.16 s, 100 0.43, 200 1.35, 400 4.43, 800 16.55 s (x3.7 per doubling); 93% under `Check::of` (15966 of 17104 main-thread samples at n=800); rss 43 to 574 MB | Hash the model layer incrementally (per-cell hashes plus the append-only lineage log as a chained prefix) | O(model + lineage) to O(touched) per op; at n=800 up to about 8x beyond finding 4 (estimate) | pins move (digest framing and `DIGEST_VERSION` change; every recorded node check changes) |
| 7 | Mesh store on disk (persisted mesh layer, replay skips `mesh.run`) | Replay of `mesh.run` is 100% of 1 (tet N2: `mesh.auto` replays in 0.00 s, `mesh.run` 28 to 30 CPU s) | Layer snapshot and restore for `MeshLayer` plus a seeded replay (needs `ModelLayer` too, see section 3) | tet N2 about 28 CPU s to about 1 to 2 s per cold call (estimate; reader cost not measured) | bit-identical if it falls back to replay on any mismatch; pins unchanged |

Reading order for the orchestrator: 1 and 2 together remove the cost the user saw (80 CPU s per call
on a 2x2 deck); 3 to 5 are one-line to one-day changes; 6 matters only for scripts with hundreds of
model ops; 7 is the only one that survives a restart without a process, and the most expensive.

What is left after W6-2 (in flight: plan reuse between `mesh.auto` and `mesh.run`, size field once,
parallel edge goals, passed faces kept, interval solver at lattice scale, swept cell estimate, wedge
strategy, instancing): none of that touches these findings. Plan reuse does shorten the first
`run` (tet N2 `run` 56.9 CPU s against a 28 s replay, so the first run pays the plan twice), but the
replay of `mesh.run` re-plans inside `mesh.run` on every later call, so findings 1, 2 and 7 stay.

## 2. Evidence

### 2.1 What a CLI call costs (hex mini, `m1.sh`, `m5.sh`)

Project built by `smesh -p proj run hexfull_abs.smesh` (the mini hex script of
`docs/design/w6/exit-assembly/mk.py`: import, default_size, intervals, auto, run, then queries):
first run 3.52 s user, 5 nodes.

```
status            user 1.73   (1 thread; 1.26 to 1.73 over 6 repeats)
log               user 1.73
hash              user 1.67
export .vtu       user 1.74   (5.2 MB)
export .smsh      user 2.00   (30.8 MB)
query mesh.info   user 1.78
validate          user 1.88
quality           user 1.72
apply mesh.size   user 1.71   (appended node)
status after      user 1.74
```

Every call costs the replay; the call's own work is 0.0 (log, hash), 0.05 (apply), 0.1 (mesh.info,
quality), 0.15 (validate), 0.27 (export `.smsh`), about 0 (export `.vtu`). `export` itself is below
the noise, as `profile-lattice.md` section 6 found.

Replay by prefix (`m2.sh`; HEAD moved to each node, then `status`):

```
import_openmc   0.02 s     default_size 0.16     intervals 0.16     mesh.auto 0.16     mesh.run 1.24
```

`mesh.auto` costs nothing on replay: its op record carries the resolved `assignments`
(`timeline/ops/*.toml`), so the replay applies a table. All the cost is `mesh.run`.

Sample of the hex `status` (`w6s-session-hex-status.sample.txt`, 521 main-thread samples):
`Engine::apply_record` 457 (88%), under it sizing (`iia::Search::row_extra`, `thickness`), ogrid,
sweep, and `MeshLayer::content_hash` 64 (12%, the replay's result check).

### 2.2 Tet N2 project (`m8.sh`, `m2tet.sh`, `m10.sh`; 4 threads)

```
run-script        user 56.86  real 21.3  rss 638 MB   549078 tets
status            user 28.06  real  8.6               (later repeats 21.4, 26.1, 28.4)
export .vtu       user 27.66  real  8.4  (25.7 MB)
query mesh.info  user 28.61
apply mesh.size   user 29.83
prefix replay:    import 0.03  default_size 0.09  mesh.auto 0.09  mesh.run 30.15  (+ mesh.size 29.6 at HEAD)
undo              user 49.94  real 14.9  rss 500 MB
redo              user 30.20
```

`run` is 2 x replay: `mesh.auto` plans (about 28 CPU s) and `mesh.run` plans again. That part is the
in-flight plan reuse. The replay keeps the `mesh.run` plan. The mesh layer check hash is 165 of 5242
main-thread samples (3.1%), `hash_connectivity` 68 of them (`w6s-session-tet-status.sample.txt`).
The remainder is the mesher (`libm pow` 3026 samples in sizing grading, tet optimize and flips),
which other areas own. The "80 CPU s" of `profile-lattice.md` is on the Colab x86 box; on this
laptop with 4 threads it is 21 to 30 CPU s, same structure (every call one full `mesh.run`).

### 2.3 Warm session (`m9.sh`): the existing `smesh serve --stdio`

One `session.open` then N `mesh.info` queries in one process:

```
hex mini  open 1.11 s user; +1 query 1.14; +9 queries 1.42     (about 0.035 s per query)
tet N2    open 23.1 s user; +1 query 26.5 (first query +3.4 s, lazily built); +9 queries 27.5 (0.13 s each)
```

So a long-lived process already removes the replay for later calls; the CLI is the only front end
that throws the session away after one command (`sm-cli/src/lib.rs`: it builds an in-process
`Server` per invocation, `session.open`, one request, `session.save`).

### 2.4 Why there is no persisted state today (finding 7)

`Workspace::snapshot_now` and the seeding in `Workspace::open_with` exist (`.cache/snapshots`,
checked against the node's recorded state hash and the op/layer/service versions). They are never
used: `State::can_snapshot` is true only if every non-empty authoritative layer reports
`LayerType::supports_snapshot`, and `ModelLayer` and `MeshLayer` (`crates/sm-layer-api`) do not
implement `snapshot`/`restore` (only test layers do). `snapshot_every` defaults to `None`. The
derived cache (`DerivedCache`) is in-process, type-erased (`Arc<dyn Any>`), and only `sm-rt` uses it;
`mesh.run` is not cached even in a process.

What a persisted store has to respect:

* Determinism: a node hash fixes the script prefix, so `(node hash, op/layer/service versions)` is a
  sound key. `versions_current` already exists for that. Every restored state is compared with
  `node.check.state`; on any mismatch fall back to replay. A wrong or stale file cannot change output.
* History and fork: nodes are content addressed, so a fork shares the cache of its common prefix;
  `prune_snapshots` (keep 4 by default) bounds disk. 187 MB `.smsh` for tet N2 means a mesh store is
  large; keep one or two nodes.
* Cost: `MeshLayer` serialization must round-trip bit-exact (coordinates, classification bits, F64
  tags, edges, links, quanta, selection). `.smsh` import returns arrays, not a `Mesh`
  (`sm-meshio` DESIGN), so a Mesh must be rebuilt from arrays. `ModelLayer` holds
  `Arc<dyn TopoHost>` plus `Model` plus overlay: no serializer exists, and a state snapshot needs
  all layers. The cheaper route is a per-op node store (cache the `mesh.run` result keyed by node
  hash, seeded into replay), but replay then needs the op's `Delta` (minted ids, retired ids) too.
  Both are changes in the frozen `sm-op-api` / `sm-layer-api`. A warm process (finding 1) costs a
  lifecycle (spawn, lock, stale socket, version mismatch) but touches no contract and no hash.

### 2.5 `fsync` per op (`m3.sh`, `m7.sh`)

```
400 mesh.size ops, in memory         user 0.18 s                  (0.45 ms per op)
400 mesh.size ops, `-p` project      user 0.25, sys 0.47, real 12.06     (30 ms per op)
same, standard build with Durability::Fast   user 0.20-0.25, sys 0.20-0.24, real 1.03 / 0.96
(stock rerun: real 15.01, 11.91)
```

`Durability::Full` syncs every file and its directory for each node, ref, HEAD and reflog write
(`fsio.rs` lines 87 and 103: `sync_all`); on macOS that is a full flush, about 30 ms per op.
Linux/ext4 is cheaper; not measured here.

### 2.6 Many small ops (`m3.sh`, `m4.sh`, `m6.sh`)

Intent-only ops are cheap: 400 `mesh.size` in memory 0.18 s user. Ops that change the model are not:

```
model.move x N on the 35-volume mini model, in memory, user s / rss MB
N=50  0.16/43   100 0.43/98   200 1.35/248   400 4.43/447   800 16.55/574
-p project, N=400: user 4.46, reopen (`status`) 4.62 s
```

Sample at N=800 (`w6s-session-move800.sample.txt`): `Workspace::commit` 16135 of 17104 main-thread
samples, of which `Session::commit` -> `Check::of_with` 15966 (93%): `ModelLayer::digest` calls
`TopoStore::canonical_visit` (crates/sm-topo/src/hash.rs `visit_words`): every cell, every
down-incidence row, shapes, pcurves, and the whole lineage log, one SHA-256 update pair (tag byte
plus 8 bytes) per word. The lineage log only grows, so N ops cost N^2. 800 ops left 574 MB
resident: the model store is copy-on-write at whole-store granularity (`ModelLayer` doc), and the
session keeps 8 recent states and up to 64 depth snapshots. A mesh-only script is not affected: an
untouched layer keeps its memoized hash (`Slot::hash`), as the 5-op hex and tet scripts show.

A/B of the `asm` feature (`m6.sh`, interleaved, 1 thread, same machine state):

```
status (hex mini)      stock 1.73 1.27 1.26   asm 1.46 1.26 1.21
model.move x400        stock 3.22 4.33        asm 0.95 1.38
mini full run          stock 3.54             asm 3.52
state hash of the project: identical; ops_move_100 output: identical
```

On aarch64 `sha2 0.10.9` without the `asm` feature compiles the portable `soft` compress
(`sha256.rs` cfg), although this CPU reports `FEAT_SHA256`. The Colab Xeon has no `sha_ni` in
`machine.txt`, so x86 also takes the soft path there; the asm fallback gain on x86 is not measured.

## 3. What I could not measure

* Any Colab number: the one job failed on my script (`/usr/bin/time` missing, rc=127) and the rule
  allows one job. Linux fsync cost, x86 `sha2` asm gain and the 1-thread tet replay (about 100 CPU s
  expected from `w6s-baseline.txt`) are therefore unmeasured.
* The warm-daemon CLI itself (finding 1) was not built; the factor comes from `serve --stdio`,
  which is the same `Server` and `Workspace`.
* Finding 5's fix and finding 6's incremental digest were not prototyped; the 2x and the N^2 are
  measured, the factors of the fixes are estimates.
* Finding 7: neither a layer codec nor the read cost of a 187 MB mesh was measured; an estimate
  from the `.smsh` write (0.27 s for 31 MB) only.
* The 17x17 assembly in a project (plan 528 s hex / 90 s wedge): too long for this survey; the
  replay would repeat the plan on every call, which makes findings 1, 2 and 7 matter more there.
* Memory per op for a lattice-size model (574 MB at 800 ops on 35 volumes suggests O(model) per
  retained state); not measured on a larger model.
* Machine noise: load 50 to 210, so absolute CPU seconds are +-30%.
