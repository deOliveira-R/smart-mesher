# W6-8: two writers on one live mesh (ruling F15 items 1 to 7)

Base: `3ce757aa` (F15). The hazards were reproduced on `d942079e` (F14 item 3). In none of
them is a warning given:

* **(a) Id reuse.** A creates volume 2 (a brick). B undoes it and creates a sphere, which is
  volume 2 again, because ids are a function of the prior state only (`op.rs:324-329`). A's
  `mesh.size` on volume 2 then lands on the sphere.
* **(b) Shared HEAD.** B forks, and A's next op lands on B's fork.
* **(c) Shared undo and redo.** A's undo takes back B's op, and any new op clears the one redo
  stack.
* **(d) Partial scripts.** A script that fails part-way leaves its first ops applied.

Each single call is already atomic: apply is copy-on-write, the server serves one connection
at a time, and the save goes on the same connection. This document does not change that.

Notation: **S** is the node the writer last saw, **N** is the tip it now stands on, and **C**
is the command. "Writer" means one client identity: the CLI user, one MCP process, or one
viewer.

## 0. The design in one page

1. **The writer keeps its own position and sends it with each request.** The server holds no
   writer state. Each request from a writer carries an envelope field `writer`:
   `{name, head, seen, redo}`. The MCP process fills it in by itself. On the command line it
   is optional, and a typed command without it acts on the mesh as it is now (F15 item 1).
2. **Requests run inside the writer's own head.** For the length of one request, the server
   swaps the writer's head and redo stack into the `Session`, runs the request with today's
   code (apply, undo, fork, checkout, script), reads the writer's new position back, and
   restores the shared HEAD. No reflog entry is written for the swap. Forks and checkouts
   therefore move only the writer that made them (item 5).
3. **The check compares states, not stored deltas.** When `seen != tip`, the engine compares
   the two states S and N layer by layer, through a new layer hook (`LayerType::changes`, safe
   default "cannot tell"). It also asks the command what it uses, through a new op hook
   (`TypedOp::reads`, safe default "everything"). If nothing the command uses (reads or
   overwrites) changed, the command is applied at N, and the reply lists what changed in
   between. Otherwise there is a conflict.
4. **A conflict lands on a side branch.** The engine creates `<shared>.<writer>.<n>` at S with
   the existing `create_branch_at`, puts the writer there, and runs the command with the
   ordinary path. The shared branch is untouched. The reply names the conflict and the branch,
   and the user chooses what to do with it (a new `timeline.adopt`, a new `timeline.delete`,
   or keep working).
5. **Undo and redo use the writer's own steps.** Each reflog entry records which writer made
   it (a new optional field `ReflogEntry.writer`). A writer's undo takes back the newest step
   it made itself. If another writer built on top of that step, the undo is refused and says
   so. The redo stack is carried by the writer.
6. **A script on a shared mesh is all or nothing.** The engine marks the session before the
   script (`Session::mark` / `rollback`, in memory, before any save). A failure, or a conflict
   found at any statement, rolls everything back. On a conflict the whole script is then run
   again on the side branch.

A single writer sees no change at all. With no `writer` field, nothing new runs. With one, the
seen node always equals the tip, so the check never fires, the swap is a no-op, and replies,
files, node hashes and exit codes are unchanged (section 1.6).

---

## 1. Writer identity and per-writer position

### 1.1 What a writer is

A writer is named by a short, ref-safe label: `[A-Za-z0-9_-]{1,32}`, with no dot, so that the
side-branch names in section 4 can be parsed back.

| Client | Name | Sends `writer`? |
|---|---|---|
| CLI typed command | none (the **default writer**, "the user") | no; optional `--seen <node>` (section 1.5) |
| `smesh mcp` (warm) | `SMESH_WRITER` if set, else the MCP `clientInfo.name` cleaned to the alphabet, else `agent` | always, by itself |
| `smesh serve` / viewer (warm) | `viewer` | from the viewer's JS client, when it starts sending it; until then it is the default writer |
| `sm-py` | none | no. Its `Host` is in process and holds the project lock (`sm-py/src/core.rs:78-84`), so it is a single writer by construction |

**Names are unique among live writers.** The warm server grants names when a client attaches.
The MCP process already opens a presence connection with control op `attach`
(`warm.rs:551-574`). It now sends the name it wants, and the server answers with that name, or
with `<name>-2`, `<name>-3` and so on when a live presence already holds it. The rule is first
come, first served, so the result is deterministic in tests. After a server restart, presences
attach again and ask for their granted names. Section 1.4 covers what happens when a new
client gets the name of one that has gone.

### 1.2 What travels with each request (envelope field `writer`)

```json
{"jsonrpc":"2.0","id":7,"method":"apply","params":{...},
 "writer":{"name":"agent","head":{"ref":"main"},"seen":{"node":"3f2a..."},"redo":[]}}
```

* `name`: the granted name.
* `head` (a `Rev`, optional): where the writer stands. It is a branch (attached), a node
  (detached) or `"empty"`. When absent, the server uses the shared HEAD, which is how a writer
  starts.
* `seen` (a `Rev` restricted to `node` or `"empty"`, optional): the position in the reply the
  writer last received. When absent, there is no check: act on the mesh as it is now.
* `redo` (a list of hashes): the writer's own redo stack, bottom first, with the same meaning
  as `Session::redo_stack` (`session.rs:324-331`).

The reply carries the writer's new values in a new optional response field:

```json
{"jsonrpc":"2.0","id":7,"result":{...},
 "writer":{"name":"agent","head":{"ref":"main"},"seen":{"node":"9c01..."},"redo":[],
           "moved":{...},"conflict":{...}}}
```

The client stores `head`, `seen` and `redo` and sends them back with its next request. `moved`
and `conflict` appear only when they are not empty (section 7.3).

**Every reply moves `seen` forward, including read-only replies.** Every reply whose `seen`
differs from the position at the start of the request carries `moved` (what changed between
the two). So a writer is told every change in between at least once, before any later command
can rely on its view.

**Rejected: writer state kept on the server.** That needs a registry with persistence (the
warm server idles out after 600 s even with an MCP client attached, `sm-cli/DESIGN.md:232`). It
also needs garbage collection for writers that have gone, and a way to rebind after an MCP
restart. A client-carried position survives server restarts for free and leaves nothing to
clean up. The server stays what it is today: one `Workspace` plus a serving loop.

### 1.3 How a request runs inside the writer's head (the swap)

`Session` has one `head`, `at`, `state` and `redo` (`session.rs:126-143`). Rather than running
several sessions, the engine swaps the writer in for one request:

```text
enter(head_w, redo_w)     park (head, at, redo) of the shared HEAD; resolve head_w; state_at(it)
                          (recent cache, session.rs:461-466); set head/at/state/redo; set the
                          writer label for reflog entries.  No reflog entry, no validation of redo_w.
  ... the request runs with today's code: apply / commit / undo / fork / checkout / script ...
leave()                   read the writer's (head, at, redo); restore the parked head, re-resolved:
                          an attached shared branch follows its tip (the writer may have advanced it),
                          state from the recent cache; restore the parked redo; clear the label.
```

The swap covers only the request line, never the `session.open` and `session.save` around it
(`warm.rs:576-636`). So `.cache/HEAD` and `.cache/redo.json` always belong to the default writer
(`workspace.rs:554-566`). When the writer's head equals the shared HEAD, only the redo stack and
the label are swapped.

This gives F15 item 5 with no new commit path. A writer's `timeline.branch` (that is,
`Workspace::fork`, `workspace.rs:943-960`) or `timeline.checkout` moves the writer's swapped-in
head, and `leave` restores everyone else's.

### 1.4 What is on disk, what a cold command sees, and a writer that goes away

| Item | Where it lives |
|---|---|
| Writer head, seen and redo | the client's memory only; nothing on disk |
| Nodes and refs (including side branches) | `timeline/ops/`, `timeline/refs/heads/` as today (`timeline.rs:295-296`), committed |
| Which writer made each step | new optional `writer` on each reflog entry in `.cache/reflog.jsonl` (gitignored, trimmed at 10,000 entries, `workspace.rs:582-587`). Not in the journal: journal files carry no author by design (`journal.rs:15-17`) |
| Shared HEAD and redo stack | `.cache/HEAD` and `.cache/redo.json`: the default writer's, as today |

**A cold command** (no warm server; the project lock means a cold command never runs beside a
live one) is the default writer. It sees the shared HEAD and every side branch as an ordinary
branch, and nothing of the other writers' positions.

**A writer that goes away** leaves nothing to clean up:

* Its position is forgotten.
* Its side branches stay, as saved work, until someone adopts or deletes them (section 4).
* Nodes it made while detached can be reached by hash and from the reflog, as with a detached
  HEAD today.
* Its reflog labels stay. A later client that is granted the same name inherits them as its
  own steps for undo. The worst case is that a new agent undoes a step an earlier agent of the
  same name made, and the reply shows it.

**A writer whose branch was deleted or adopted** is put on the shared HEAD. Its reply says so
(`moved.head_lost`). Its next command is checked against its `seen` as usual. After an adopt
its seen equals the new tip, so the command is clean.

**Rejected: tagging nodes with the writer** (`Meta.author` or a new `Meta` field). It would
change node hashes for a lone MCP writer on the warm server (`timeline.rs:57-75`). Script export
would then have to carry writer names to reproduce nodes.

### 1.5 The default writer (CLI)

A typed `smesh` command sends no `writer` field. It acts on the shared HEAD as it is now, with
today's code and today's output. `--seen <node>` (or `SMESH_SEEN`) opts in to the check. Without
a name, its side branches are called `<shared>.user.<n>`, and a conflict moves the shared HEAD
(which is the CLI's own head) to the side branch. It exits with code 3 (section 7.3).

The CLI's undo stays "undo the tip" (section 5.3).

### 1.6 Why a single writer sees no change

* **No `writer` field:** no swap, no check, no label. This is byte for byte today's path.
* **A lone MCP writer:**
  * Its `seen` is always the position of its last reply, which is still the tip, so the check
    never fires and `moved` and `conflict` never appear.
  * Its head equals the shared HEAD, so the swap only exchanges redo stacks. Its own undo then
    redo behaves as today's. `.cache/redo.json` is no longer written by MCP undos, since that
    file is the default writer's. That is the one file difference, and nothing displays it.
  * The only other trace is `writer` on its reflog entries in `.cache/reflog.jsonl`.
  * Replies, committed files, node hashes, state hashes, the journal and exit codes are
    unchanged.
* **Scripts:** all-or-nothing applies only on a shared mesh (section 6.1), so a lone writer
  keeps today's partial-state behaviour (`request.rs:241-249`).

---

## 2. The check "does it matter"

### 2.1 Definitions

* **Rows.** Each layer holds rows about entities: an intent row on `TopoVolume#7`, a mesh
  entry `Mesh#2` about volumes `[V2]` and their faces, a model cell. A row is **about** the ids
  it is keyed on and the ids it names. A layer may also hold **global** rows about no entity:
  the default size and cell budget of `intent` (`intent_layer.rs:34-38`). **Counters**
  (`MeshLayer.alloc`, `ModelLayer.next_op`, the entity table's `next`) are neither rows nor
  global rows. They only name what an op creates, and the guarantee holds up to that naming
  (section 2.5).
* **`changes(S, N)`** is computed from the two states, never from stored deltas:
  * `born`: ids live in N and not in S. `gone`: ids live in S and not in N. Both come from the
    entity table, generically (`state.rs:189-212`).
  * For every layer whose memoized hash differs (`state.rs:28-34`, so untouched layers cost
    nothing), the layer's `changes` hook returns either `Rows { ids, global }` (the ids of every
    row that differs, and whether a global row differs) or `Unknown`. The default is `Unknown`.
* **`uses(C, X)`** is what command C reads **or overwrites** in state X. It is returned by the
  op's `reads` hook: either `Everything` (the default), or per layer a set of ids, a `global`
  flag or `all`, plus `live` (ids whose existence and kind C checks). Blind writes count as
  uses. Without that, a lost update (A and B both set the default size, and A's value silently
  wins) would pass the check.
* **`C` conflicts with `(S, N)`** when either:
  * `uses(C,S)` or `uses(C,N)` is `Everything` and `changes(S,N)` is not empty, or
  * some layer that differs is `Unknown` and is used by C, or C uses it `all`, or its row ids
    meet C's ids, or C uses its global rows and a global row differs, or
  * C's ids, across all layers and `live`, meet `born ∪ gone`.

  `uses` is taken in both states because a neighbourhood can change between them. For
  example, B merges V10 into V1's neighbourhood. At N it is in `uses(C, N)` and is `born`.
* **When in doubt, conflict.** The op default is `Everything` and the layer default is
  `Unknown`. An op or layer that has not been taught the hooks therefore conflicts whenever
  the mesh moved, which is safe and coarse.

### 2.2 Which entities a command uses

An op declares what it uses, because only the op knows what it consults beyond its params.
`mesh.run` consults neighbours (its guards refuse a volume that shares a face with a meshed
volume not in `targets`, `mesh_ops.rs:33-37`) and global intent (the budget). `mesh.auto` with
no targets consults every unmeshed volume (`auto.rs:668-671`).

The ids in the params are found generically: a helper walks the params with the
`x-entity-kind` annotations of the op's schema (`registry.rs:198-202`). That helper is a
building block an op may return when its uses are exactly its named ids. It is not the
default, because params alone miss neighbours, globals and discovery.

| Op (the everyday set) | `uses` |
|---|---|
| `model.create_*` | nothing: no existing row is read, only ids allocated |
| `mesh.size`, `mesh.intervals`, `mesh.scheme`, `mesh.interval_relation` | `live`: targets; `intent`: targets (firmness check and overwrite); with `auto`, also `model`: closure of the targets (the size is computed from the geometry) |
| `mesh.default_size`, `mesh.budget` | `intent`: global |
| `mesh.run {targets}` | `model`, `intent`, `mesh`: the **star** of the targets (the targets, their closure, and every volume or face whose closure meets it, with their closures); `intent`: global |
| `mesh.auto {targets}` | as `mesh.run`, plus what its strategy reads (the default strategy reads geometry of the star) |
| `mesh.auto` without targets, `model.merge` and `model.imprint` on everything, `model.import_*` | `Everything` (whole-model commands read everything) |
| `mesh.delete` | `mesh`: the named meshes, or the entries about the targets |
| `model.webcut_*`, `model.move` and the other transforms | `model`: star of the target; `intent`, `mesh`, `fem`: closure of the target (the reactions `on_succession` and `on_retired` rewrite those rows, `layer.rs:190-200`) |
| `core.batch` | the union of its members' `uses` at the initial state, if every member's ids are pre-existing and no member uses a star; else `Everything` (a member can change the neighbourhood a later member reads) |
| queries inside a script | `Everything` (a query's result can steer the script) |

The default stays `Everything` for every other op, so they are safe from the first day.

### 2.3 Where `changes(S, N)` comes from after a restart

Deltas are not stored, and the design does not need them. The check needs the two states.
N is the session's current state, or the writer's swapped-in state. S comes from
`Session::state_at(S)` (`session.rs:516-542`), in this order:

1. the recent-positions cache (8 states, `session.rs:166`, which covers a writer a few steps
   behind),
2. the depth snapshots and persisted snapshots (`workspace.rs:361-395`),
3. replay from the nearest cached ancestor.

After a restart this is the replay that a checkout of S would cost.

**The conflict path needs S anyway**, because the command then runs on S. So the check adds no
replay beyond what the outcome needs. When seen equals the tip, nothing is computed.

**Not an ancestor.** After an undo, S may not be an ancestor of N. Comparing states covers this
by construction: a change on the taken-back side (between the common ancestor and S) and a
change on the new side (between the common ancestor and N) both show as rows that differ
between S and N.

The `moved` report (section 7.3) lists the nodes on both sides, by walking `path_to_root` of
S and N to their common ancestor (`timeline.rs:371-381`). That walk is cheap and needs no
state.

**Rejected: the union of per-node deltas through the common ancestor.** It has three problems:

* `Delta` has no "modified" list (`op.rs:114-140`). `mesh.size` creates and removes nothing,
  and `touched_layers` names only the layer. So the union is layer-grained, and two sizes on
  two different volumes would conflict.
* The union over-reports: a size changed and changed back counts as a change.
* It needs every node's delta on both sides: stored (a new `.cache` store, invalidated by
  rebaselines) or replayed (more than reconstructing S alone).

### 2.4 Id reuse, and renumbering of the ids the command creates

* **A reused id** is live in both S and N but is a different entity: hazard (a), the brick and
  the sphere at V2. It shows as differing rows of that id (the `model` row of V2), so any
  command that uses V2 conflicts.

  If the reused entity is identical in content (B made the same 1x1x1 brick again), no row
  differs, and the command does at N exactly what it would have done at S. That is correct,
  not a miss.

  The `moved` report marks an id as `reused` when the state at the common ancestor is cached
  and its counter shows that the id was allocated after it on both sides. Otherwise the id is
  listed as `changed`.
* **Renumbering.** C at N allocates from N's counters, not S's, so the ids it creates differ.
  The writer could not know them in advance. Its later statements bind them from the reply,
  or through `$i.role` inside a batch.

  The map φ from ids created at S to ids created at N is order-preserving per kind. Both are
  consecutive runs above every id of their state (`op.rs:324-355`, `state.rs:212`). So an op
  that sorts or ties by id sees the same order.

  One reuse is new and is reported. When B took back an entity, N's counter may be lower than
  S's, and C's new entity can get the number the writer remembers for something else. The
  `moved` report then lists that id as `gone`, and the reply's `delta.created` lists it as
  C's. Both reach the writer in the same reply.

### 2.5 The guarantee, in one sentence a property test can check

> **A command applied at a tip that moved since its writer's last view makes exactly the change
> it would have made on that view, up to the numbers of the ids it creates, and changes nothing
> that changed in between.**

**Property test** (`sm-engine/tests/two_writers.rs`, `sm_testkit::strategies::config(n)`):

* A small merged model (a 3x3 lattice of bricks).
* Two writers with random op streams from the everyday set, plus undo, redo, fork and checkout.
* Random interleavings.

For every command that the check applied at `N != S`, run C again on a clone of `state_at(S)`
and assert:

1. C succeeds at N if and only if it succeeds at S, and `Delta(N) == φ(Delta(S))` (created,
   removed, outputs, successors and touched layers, with φ in allocation order per kind).
2. `changes(C(S), C(N)) ⊆ changes(S, N) ∪ created_S ∪ created_N`: C adds no difference of its
   own.
3. `changes(N, C(N)) ∩ changes(S, N) = ∅` over pre-existing ids and global rows: C neither
   reads nor overwrites anything that changed in between.

It also asserts that a conflicting command left the shared branch's ref and the other writer's
state hash unchanged.

**A per-op conformance test** checks every op that declares `uses`:

* Take a random state X and a random perturbation P that changes only rows outside
  `uses(C, X)` (sizes on other volumes, new bodies, meshes elsewhere).
* Assert that `C(X)` and `C(P(X))` agree in the sense of assertions 1 and 2.

This is how a wrong declaration is caught. The default `Everything` passes trivially.

**Why it holds:**

1. Ops are pure functions of their params and of the state and services
   (`op.rs:21-25`, the determinism rule).
2. A declared `uses(C, X)` covers everything C consults or writes at X. That is the op's
   contract, and the conformance test checks it.
3. The `changes` hooks never under-report (a contract like `references_any`'s
   "must not return false when", `layer.rs:201-205`). Their default `Unknown` cannot
   under-report.
4. So when the check passes, every row C consults has equal content in S and N. C consults no
   counter except through allocation, and allocation renames monotonically (section 2.4). C
   therefore runs the same computation at N as at S, up to φ. That gives assertion 1. The rows
   it writes are in its uses, and those are unchanged between S and N, so C overwrites nothing
   that changed. That gives assertion 3. Everything else in C(S) and C(N) is what S and N
   already had. That gives assertion 2.

The derived cache cannot break this: a hit never changes an op's output (`op.rs:514`).

### 2.6 Additions to `sm-op-api` (a sharpening under F6 item 2)

All of these are additive, and each has a safe default (the full list is in section 7.1):

* `TypedOp::reads(&self, state: &State) -> Uses`, default `Uses::Everything`; the same on `Op`
  (blanket forward).
* `LayerType::changes(&self, before: &Self) -> Option<RowChanges>`, default `None` ("cannot
  tell").
* `State::changes_since(&self, before: &State) -> StateChanges`.

The contract is sharpened, not loosened: an op that says nothing promises nothing and gets
conflicts. No obligation is removed.

---

## 3. How often it lands (walk-through)

**Model:** a 3x3 lattice of merged pin cells, `V1`..`V9` (V5 in the centre). Volumes in a row
or column share a face. Diagonal volumes share one vertical edge. V1 and V9 share nothing.

**Method:** writer B acts first. A's command comes next, with `seen` taken from before B's
step. A is an agent. B is the user at the CLI or another agent. The layer hooks of `model`,
`intent` and `mesh` are in place (section 7.4, task OPS).

| # | B did (in between) | A's command | `changes(S,N)` | A uses | Outcome |
|---|---|---|---|---|---|
| 1 | `mesh.size V1 0.5` | `mesh.size V9 0.3` | intent {V1} | intent {V9} | **applied**; reply: "B sized V1" |
| 2 | `mesh.size V1 0.5` | `mesh.size V1 0.3` | intent {V1} | intent {V1} | **conflict**: A would silently overwrite B's size; A's size lands on `main.agent.1` |
| 3 | `mesh.size V1` | `mesh.run V9` | intent {V1} | star(V9) = V5, V6, V8, V9 and their closures; intent global | **applied** |
| 4 | `mesh.size V5` | `mesh.run V9` | intent {V5} | star(V9) includes V5 | **conflict**: V5's size sets the interval count of the edge it shares with V9 |
| 5 | `mesh.run V1` | `mesh.size V9` | born {Mesh#1, cells...}, mesh {Mesh#1, V1, faces of V1} | intent {V9} | **applied** |
| 6 | `mesh.run V1` | `mesh.run V2` | mesh {.., F12 (shared face)} | star(V2) includes F12 and V1 | **conflict**: at N the guard would refuse, or the result would differ |
| 7 | `mesh.run V1` | `mesh.run V9` | mesh {Mesh#1, V1, closure(V1)} | star(V9) | **applied** |
| 8 | `model.create_brick` (new body V10) | `mesh.auto` (all) | born {V10, ...}, model {V10..} | Everything | **conflict**: at N it would also mesh V10; A's run lands on `main.agent.1` at S |
| 9 | (A's `mesh.auto` is running; B waits, section 6.3) then B: `model.create_brick` with `seen` from before | — | (B's view) mesh: everything A meshed | nothing | **applied** for B; reply: "agent meshed V1..V9" |
| 10 | `model.webcut_plane V5` (the plane misses V1's edge) | `mesh.size V1` | model {V5, new V10, new faces in V5, imprinted faces of V2, V4, V6, V8} | live {V1}, intent {V1} | **applied** |
| 11 | `model.webcut_plane V1` | `mesh.size V1` | model {V1, V10, ...}, intent {V1} (carried over) | intent {V1} | **conflict** |
| 12 | `mesh.size V1`, then B's undo | `mesh.size V9` (A had seen B's size) | intent {V1} (taken back) | intent {V9} | **applied**; reply: "taken back: mesh.size V1 by user" |
| 13 | `mesh.default_size 2` | `mesh.size V9` | intent global | intent {V9} | **applied** |
| 14 | `mesh.default_size 2` | `mesh.run V9` | intent global | intent global | **conflict** |
| 15 | `mesh.budget 5e7` | `mesh.run V9` | intent global | intent global | **conflict** (the check cannot tell whether the estimate is near the budget) |
| 16 | `model.merge` (all) | `mesh.size V1` | model {many, incl. V1's faces} | live {V1}, intent {V1} | **applied** (V1 is alive and its intent row is unchanged) |
| 17 | `timeline.branch alt` (fork) | `mesh.size V9` | nothing: A's head is still `main` | — | **applied on main**, with no check (hazard b gone) |
| 18 | A created V2 (brick); B (CLI) undid it and created a sphere, which is V2 | `mesh.size V2` | model {V2} (brick vs sphere), reused | intent {V2}, live {V2} | **conflict** (hazard a): the brick is sized on `main.agent.1` |
| 19 | `mesh.size V1` (B's step on top of A's last step T) | A: `timeline.undo` | — | — | **refused**: "B built on top of your step T (mesh.size V1)"; offers a fork at T's parent |
| 20 | — (A's step T is the tip) | A: `timeline.undo` | — | — | **applied** as today; T goes on A's redo |
| 21 | `mesh.size V1` | A: `timeline.redo` (of T, undone before) | — | — | **refused**: T's parent is no longer the tip; A's redo stack is kept |
| 22 | B's script failed at statement 3, with another writer attached | — | nothing (rolled back) | — | B's first two ops are not on main (hazard d gone) |

**Count.** Of the 16 everyday editing pairs (rows 1 to 16), 9 are applied and 7 conflict.
Every conflict is a case where the command's result at N would differ from its result at S,
or would overwrite B's setting (rows 2, 4, 6, 8, 11 and 14), or where the check cannot tell
(row 15). The pairs that act on different parts of the model land.

**The first refinement that made this true:** split `uses` into `live` (exists, of this kind)
and per-layer rows. With `mesh.size` declared as "reads the model row of its targets", rows 10
and 16 conflicted, because a webcut or merge elsewhere rewrites V1's faces in the `model`
layer. `mesh.size` without `auto` never looks at geometry.

**Coarse until the hooks exist.** Before section 7.4 lands, every layer says `Unknown` and every
op says `Everything`, so rows 1, 3, 5, 7, 10, 12, 13 and 16 conflict too. It is safe, but it
is a second-best that the OPS task removes.

---

## 4. Side branches

**Name:** `<shared>.<writer>.<n>`.

* `<shared>` is the branch the writer was attached to.
* `<writer>` is its granted name (`user` for the CLI).
* `<n>` is the smallest positive integer for which `Timeline::check_ref_name` accepts the name
  (`timeline.rs:422-439`), including the case-insensitive and file-versus-directory rules.

Examples: `main.agent.1`, `feat/pins.agent.2`. A dot cannot appear in a writer name, so
the last two segments parse back. `main/...` cannot be used, because it would clash with the
ref file `main`. The name depends on the inputs only: the branch, the name, and the refs that
exist.

**How a conflict lands:**

1. `create_branch_at(name, S)` (`session.rs:590-595`), with no HEAD move. When S is the empty
   state the branch is left unborn, and the first commit creates it, as `commit` does for an
   unborn ref (`session.rs:391-399`).
2. Set the writer's head to `Ref(name)` inside the swap.
3. Run the command with the ordinary `apply_json_with` (`workspace.rs:855-864`).

No new commit primitive is needed.

**Where the writer stands afterwards:** on the side branch. Its next commands extend it, with no
further check, since nobody else writes there. Its mental model (the brick at V2) stays true.
To go back it uses `timeline_checkout main`.

**Cost of a long mesh run:**

* The run happens once, on S. The cost is `state_at(S)`, usually cached (section 2.3), plus
  the run, which is the same as it would have cost at N.
* Storing the result costs one ref and one node file.
* Adopting is a ref move with no re-run.
* Moving the work onto the new tip means issuing the command again there. There is no
  automatic replay, because a replay renumbers entities (F15 item 7).

**How side branches show:**

* `timeline.status`: in `branches`, as any branch. For a writer, status is computed inside its
  swap, so `head` shows where the writer stands.
* `log`: as any branch (`smesh log --from <tip>`, or `timeline_log` while on it).
* `session.script`:
  * The path view takes `--branch main.agent.1` (the lean script of the side result).
  * The journal view records `branch` (from `create_branch_at`) and the applies on that ref.
    The journal walk (`script.rs:457-600`) gains a per-ref position. When the next entry's ref
    differs from the replay's head, it emits `timeline.checkout(<ref>)`, or the node binding
    when the writer was detached.
  * The swaps log nothing, so the journal holds the writers' real steps, interleaved in the
    order they happened.
  * `adopt` writes `reset` and `delete-branch` entries, which the walk already marks
    unsupported (`script.rs:573-587`). After an adopt the journal view is marked incomplete,
    and the path view stays complete.
* **History = process:** the journal is the process, so a two-writer session records both
  writers' steps. The journal has no writer names, by design. The reflog cache has them.

**Cleanup:** never automatic. A side branch is saved work (F15 item 3). It goes away by:

* `timeline.delete {name}`: new, `Workspace::delete_branch`, `workspace.rs:962-967`. It is
  refused for the branch some writer's swapped-in head is on, and for the shared HEAD's branch
  (`HeadOnBranch`, `session.rs:607-614`). The nodes stay in the timeline, reachable by hash,
  as today.
* `timeline.adopt`, below.

**Adopting:** `timeline.adopt {branch, into}` (new) makes `into` point at `branch`'s tip:

* If `into`'s tip is an ancestor of `branch`'s tip, it is a fast-forward.
* Otherwise, `into`'s old tip is first kept as `<into>.kept.<n>` (`create_branch_at`). Nothing
  anyone did leaves the refs.
* Then `reset_branch(into, tip)` (`session.rs:646-664`) and `delete_branch(branch)`.
* The adopting writer ends attached to `into`.
* Other writers on `into` see a moved tip at their next command and are checked as usual. The
  writer that was on `branch` gets `head_lost` and lands on `into`, whose tip is its seen: it
  is clean.

All of this is built from existing `Session` calls.

---

## 5. Undo and redo per writer

### 5.1 Ownership

The writer of a step is the `writer` label on the reflog `apply` entry whose `to` is that node
(new field, written through `Session::set_writer` while the swap is active). The default
writer's entries carry no label. Entries lost to trimming, or to a lost `.cache`, are unowned.
**Unowned steps belong to no named writer**, and the CLI's undo treats them as today.

### 5.2 A named writer's undo (`timeline.undo` with a `writer` field)

Let `b` be the writer's head branch with tip `t`. Walk from `t` towards the root to the first
node whose `apply` entry carries this writer's name. Call it `T`.

* **`T == t`:** today's `Session::undo` (`session.rs:674-693`) inside the swap. The branch
  moves to T's parent, and T goes on the **writer's** redo stack (the swapped-in one). Other
  writers see the moved tip through the check.
* **`T` is an ancestor of `t`** (someone built on top): **refused**, typed error
  `undo-built-on`, nothing changes. The error names the steps above T, with their writers and
  ops, and offers `timeline_branch at=<T's parent>` to continue without T on the writer's own
  branch. Undoing T from under later work would mean replaying that work onto T's parent,
  which is a rebase, and F15 item 7 forbids it (ids renumber).
* **No `T`:** typed error `nothing-of-yours`, nothing changes.
* **Detached head:** as today, `not-attached`.

### 5.3 The CLI's undo

A typed `smesh undo` means "act on the mesh as it is now" (F15 item 1): it undoes the tip, as
today. When the tip was a named writer's step, the human output adds:
`note: this undid agent's mesh.size on Volume 7 (redo with smesh redo)`. The agent finds out
through its `moved.taken_back` at its next call.

With `--seen`, the CLI follows 5.2, owning the unlabelled steps. **Question 1** in the return
covers this choice.

### 5.4 Redo

* A named writer's redo uses the redo stack it carries. If the top entry's parent equals the
  tip, it is today's `Session::redo` (`session.rs:696-715`).
* If another writer moved the branch since, it is **refused** with `redo-built-on`, naming the
  steps now on top, and **the stack is kept**. Today `redo` clears the stack in that case
  (`session.rs:702-705`). The writer check runs in the engine before `Session::redo` is called,
  so `Session::redo` is unchanged. If the other writer undoes its work, the redo works again.

  The meaning is honest: "redo" brings the step back exactly where it was, or not at all.
  Putting it back on top of someone else's later work would be a rebase.
* A new op by the writer clears its own redo stack only (inside the swap, `session.rs:406`).
  The shared redo stack, parked during the swap, is untouched: hazard (c) is gone.
* The default writer's persisted stack is checked lazily, at its redo, the same way. At
  `open` a stale stack is still dropped with a warning (`workspace.rs:404-406`).

**Rejected: moving the writer to a side branch at T's parent (undo) or at T (redo) instead of
refusing.** It gives the writer a model without the other writer's later work. That is rarely
what "undo my step" means. The refusal costs nothing and the reply offers the fork.

---

## 6. All-or-nothing scripts on a shared mesh

### 6.1 When a mesh is shared

A script is all or nothing when any of these holds:

* the request sets `atomic: true` (a new optional `script.run` field, available to any client),
* the warm server has an attached writer other than the requester (its presence list,
  `warm.rs:732-736`),
* the request carries a `writer` whose `seen` differs from its tip.

The warm server sets `atomic` on the request line when the second condition holds. It already
parses every line (`warm.rs:701-708`).

A lone writer, cold or warm, keeps today's behaviour: the first ops stay applied
(`request.rs:241-249`, `sm-cli/DESIGN.md:66-71`). That keeps the cold-versus-warm oracle
(`tests/it/warm.rs`, "a script that fails after one op") unchanged. **Question 2** in the
return asks whether the user wants all-or-nothing always.

### 6.2 How

* `Session::mark()` records `(head, at, state, redo, refs, reflog length)` and starts
  recording which nodes are inserted new. `Session::rollback(mark)` restores all of these and
  removes the nodes that were new since the mark. They are leaves, unreferenced once the refs
  are restored.
* `Workspace::rollback` also drops them from `dirty` (`workspace.rs:129-130`).
* The warm server runs with autosave off and saves only after the request (S22), so nothing
  is on disk yet: a rollback is purely in memory.
* A `session.save()` statement inside an all-or-nothing script is deferred to the
  connection's save, with a note. Files written by `session.export` or `session.stage` stay:
  staged inputs are content-addressed, and exports are not part of the timeline.

**The per-statement check.** With `seen != tip`, `changes(S, N)` is computed once at the start.
Before each op of the script, `uses(op, current state)` is checked against it. The ids the
script itself created are excluded: they are new on both sides.

* At the first statement that conflicts, the server rolls back, puts the writer on a new side
  branch at S, and runs the **whole script** again there. Its reply carries the script's normal
  result, plus `conflict.statement`, the `file:line` that conflicted.
* A cheap pre-scan of literal entity ids in the script text finds most conflicts before the
  first statement runs.

**Timeline statements inside the script** (undo, redo, branch, checkout) act on the writer's
swapped-in head, with the rules of sections 1.3 and 5, and are inside the mark. A failure or
conflict therefore restores refs, head and redo as well.

* After an explicit `checkout` or `branch` statement, later ops act where the script moved,
  as typed. The seen check guards the ops up to the first such statement.
* An undo that is refused (`undo-built-on`) fails the script, which rolls back.

### 6.3 Long scripts and long runs: what stays

* The server keeps serving **one connection at a time** (`sm-cli/DESIGN.md:207-211`).
* The other writer **waits**. Its call queues and gets the busy beats of F12 item 5 (`smesh:
  the warm server pid N is busy (mcp: running script.run for 40 s); waiting for it`). Its
  request runs after, with the `seen` it had, so the check sees the script's whole result
  (row 9 of section 3).
* The connection-drop rule stays (`warm.rs:1039-1045`): a client that dies mid-script leaves
  no partial state, as today.

**Rejected: running the other writer's commands meanwhile**, by preparing them off-thread on
`PrepareBase` (`session.rs:93-123`) and committing with the check instead of `StaleBase`
(`session.rs:388-390`). A prepared state cannot be moved onto a different base, so every
moved commit would mean a re-run. It would also break the serving model that F12 settled.
This becomes worth doing only if waits are measured to hurt.

**Also rejected: a failed shared script drops the workspace** (the existing unsaved-discard
path, `warm.rs:1039-1045`) and reopens from disk. That needs no new engine code, but it costs a
full replay after every failure: minutes on the BEAVRS assembly.

---

## 7. The contracts, the wire, the reply texts and the work split

### 7.1 `sm-op-api` additions (all additive; recorded under F6 item 3)

```rust
// op.rs
pub enum Uses { Everything, Some(UseSet) }                     // #[non_exhaustive]
pub struct UseSet {                                            // #[non_exhaustive], Default
    pub live: BTreeSet<EntityId>,                              // must exist with this kind
    pub layers: BTreeMap<&'static str, LayerUse>,              // layer name -> rows used
}
pub struct LayerUse { pub ids: BTreeSet<EntityId>, pub global: bool, pub all: bool } // Default
trait TypedOp { fn reads(&self, _state: &State) -> Uses { Uses::Everything } }   // default
trait Op      { fn reads(&self, _state: &State) -> Uses { Uses::Everything } }   // blanket forwards
impl Uses { pub fn named_params(params: &Value, schema: &Schema) -> BTreeSet<EntityId> } // x-entity-kind walk
// batch.rs: Batch::reads per section 2.2.
// registry.rs
impl Registry { pub fn uses_of(&self, rec: &OpRecord, state: &State) -> Uses }   // decode failure: Everything

// layer.rs
pub enum RowChanges { Rows { ids: BTreeSet<EntityId>, global: bool } }   // #[non_exhaustive]
trait LayerType { fn changes(&self, _before: &Self) -> Option<RowChanges> { None } } // None = cannot tell
trait Layer     { fn changes_dyn(&self, before: &dyn Layer) -> Option<RowChanges>; } // blanket: downcast, else None

// state.rs
pub struct StateChanges { pub born: Vec<EntityId>, pub gone: Vec<EntityId>,
                          pub layers: BTreeMap<String, Option<RowChanges>> }       // #[non_exhaustive]
impl State { pub fn changes_since(&self, before: &State) -> StateChanges }        // equal memo hash: skipped
impl StateChanges { pub fn is_empty(&self) -> bool;
                    pub fn meets(&self, uses: &Uses) -> Option<Vec<EntityId>> }  // Some(ids hit); Everything -> all

// session.rs
pub struct ReflogEntry { ..., #[serde(default, skip_serializing_if = "Option::is_none")] pub writer: Option<String> }
impl Session {
    pub fn set_writer(&mut self, w: Option<String>);                 // label for new reflog entries
    pub fn enter(&mut self, head: Head, redo: Vec<Hash256>, ctl: &Control<'_>) -> Result<Parked, TimelineError>;
    pub fn leave(&mut self, p: Parked, ctl: &Control<'_>) -> Result<(Head, Option<Hash256>, Vec<Hash256>), TimelineError>;
    pub fn mark(&mut self) -> Mark;                                  // starts recording new nodes
    pub fn rollback(&mut self, m: Mark) -> Result<Vec<Hash256>, TimelineError>; // returns the removed nodes
}
pub struct Parked; pub struct Mark;                                    // opaque
// timeline.rs
impl Timeline { pub fn common_ancestor(&self, a: Option<Hash256>, b: Option<Hash256>) -> Option<Hash256>;
                pub(crate) fn remove_leaf(&mut self, h: Hash256) -> Result<(), TimelineError>; }
```

Nothing changes `NodeBody`, `Meta`, `Check`, node hashes or the state hash. Rust
compatibility:

* `ReflogEntry` gains a field, so a struct literal outside `sm-op-api` would break. There is
  none today: it is built only in `session.rs`.
* `ReflogEntry` is read from `.cache/reflog.jsonl` with the field defaulted, so old caches still
  load.

### 7.2 `sm-protocol` additions (all additive on the wire)

```rust
pub struct WriterContext {                     // envelope field "writer"; deny_unknown_fields
    pub name: String,
    #[serde(default)] pub head: Option<Rev>,
    #[serde(default)] pub seen: Option<Rev>,   // Node or Empty only
    #[serde(default)] pub redo: Vec<Hash256>,
}
pub struct WriterReply {                       // response field "writer"
    pub name: String, pub head: Rev, pub seen: Rev, pub redo: Vec<Hash256>,
    #[serde(skip_serializing_if = "Option::is_none")] pub moved: Option<Moved>,
    #[serde(skip_serializing_if = "Option::is_none")] pub conflict: Option<Conflict>,
}
pub struct Moved {
    pub from: Rev, pub to: Rev,
    pub steps: Vec<MovedStep>,        // common ancestor -> to, oldest first
    pub taken_back: Vec<MovedStep>,   // common ancestor -> from, oldest first
    pub changed: BTreeMap<String, Vec<EntityId>>, // layer -> ids (capped at 50 per layer)
    pub settings: Vec<String>,        // layers whose global rows changed
    pub born: Vec<EntityId>, pub gone: Vec<EntityId>, pub reused: Vec<EntityId>,
    pub unknown: Vec<String>,         // layers that cannot tell
    pub truncated: u64, pub listed: bool, // listed=false: state of `from` not in memory (reads only)
    #[serde(skip_serializing_if = "Option::is_none")] pub head_lost: Option<String>,
}
pub struct MovedStep { pub node: Hash256, pub op: String, pub writer: Option<String> }
pub struct Conflict {
    pub uses: Vec<EntityId>,          // what the command uses that changed (capped)
    pub settings: Vec<String>, pub everything: bool,
    pub branch: String, pub shared: String, pub at: Rev,
    #[serde(skip_serializing_if = "Option::is_none")] pub statement: Option<String>, // scripts: file:line:col
}
// envelope.rs
pub struct Envelope { ..., #[serde(default, skip_serializing_if = "Option::is_none")] pub writer: Option<WriterContext> }
pub struct Response { ..., #[serde(default, skip_serializing_if = "Option::is_none")] pub writer: Option<WriterReply> }
trait Endpoint {
    /// Default: no writer support. `writer: Some` fails with kind `writer-unsupported`
    /// (a writer must never believe it is protected when it is not).
    fn call_as(&mut self, req: Request, writer: Option<&WriterContext>) -> (Result<Value, RpcError>, Option<WriterReply>);
    // handle(): routes to call_as when env.writer is Some, else call() exactly as today.
}
// request.rs: new variants (Request is #[non_exhaustive]) and one new field
Request::Adopt  { branch: String, into: String }   // "timeline.adopt"  -> StatusResult
Request::Delete { name: String }                   // "timeline.delete" -> StatusResult
Request::ScriptRun { ..., #[serde(default, skip_serializing_if = "is_false")] atomic: bool }
METHODS += "timeline.adopt", "timeline.delete"
```

**New error kinds** (the `RpcError.kind` strings; `data` carries the details):

| Kind | Meaning |
|---|---|
| `undo-built-on` | `{step, above: [MovedStep]}` |
| `redo-built-on` | `{step, above}` |
| `nothing-of-yours` | the writer has no step of its own on this line to undo |
| `writer-unsupported` | the endpoint cannot act for a named writer |
| `bad-writer` | invalid name or head |
| `branch-in-use` | delete or adopt of a branch the shared HEAD stands on |

**Rust compatibility:**

* `Envelope` and `Response` gain fields, so struct literals must use their constructors
  (`Envelope::new` and `Response::ok`/`err` already set `None`).
* The two `Request::ScriptRun { text, path, includes }` patterns in `sm-server`
  (`server.rs:317` and its dispatch) need `..` or the new field.
* `PROTOCOL_VERSION` stays 0 (`lib.rs:39`).

### 7.3 Reply texts

**For an agent (MCP).** The warm `Session` (`warm.rs:576-636`) keeps the writer context, sends
it, and puts the reply's `moved` and `conflict` into the `session` stamp it already adds:
`session.moved` and `session.conflict`. A lone writer never gets either, so its replies are
unchanged.

A conflict is not an error: the command ran, on the side branch, so `isError` is false. The
text content leads with one line, so a model reading only text cannot miss it:

```
CONFLICT: the mesh changed since you last saw it, and this command uses what changed
(TopoVolume#2 is a different entity now: taken back and created again by user). It ran on the
mesh as you saw it and is saved on branch main.agent.1; main is untouched. You are now on
main.agent.1. Ask the user whether to adopt it (timeline_adopt branch=main.agent.1 into=main),
drop it (timeline_checkout rev=main, then timeline_delete name=main.agent.1), or keep working here.
```

The clean case gets a one-line `NOTE` before the JSON only when `moved` is present:

```
NOTE: the mesh changed since you last saw it: 2 steps by user (mesh.size on TopoVolume#7,
model.webcut_plane on TopoVolume#3), 1 taken back (mesh.size on TopoVolume#1). This command
does not use what changed and was applied on main. Ids you remember from before may now name
other entities: see session.moved.
```

**For a person (CLI).** Only `--seen`, or a named writer's undo through the CLI, produce these.
They go to stderr, and stdout keeps the command's normal output:

```
note: the mesh changed since node 3f2a1c0d (2 steps by agent: mesh.size on Volume 7,
      model.webcut_plane on Volume 3). Your command does not use what changed; applied on main.

conflict: the mesh changed since node 3f2a1c0d and your command uses what changed
          (Volume 2 was taken back and created again by agent: it is a different volume now).
          It ran on the mesh as you saw it and is saved on branch main.user.1; main is untouched.
          You are now on main.user.1.
          keep main:      smesh checkout main && smesh branch --delete main.user.1
          take this one:  smesh adopt main.user.1 --into main   (main's work is kept as main.kept.1)

note: this undid agent's mesh.size on Volume 7 (smesh redo puts it back).

error[undo-built-on]: agent built on top of your last step (mesh.size on Volume 1):
      mesh.run on Volume 9. Nothing was changed. To continue without your step on a branch of
      your own: smesh fork <name> --at 7d0e22b1
```

**Exit codes:**

* 3 is new: the command succeeded on a side branch (conflict). It is reachable only with
  `--seen`.
* 1 is used for the refused undo and redo.
* `--json` prints the result with `writer` (`moved`, `conflict`) merged in, as the MCP stamp
  does.

### 7.4 Who does what

**ENGINE** (`sm-op-api`, `sm-engine`, `sm-protocol`), first:

* **`sm-op-api`:**
  * everything in 7.1, with unit tests for `changes_since`, `meets`, `enter`/`leave` (no
    reflog entry, shared HEAD restored and re-resolved after the writer advanced the shared
    branch), `mark`/`rollback` (refs, head, redo and reflog restored; new nodes removed; nodes
    that existed before kept), and `common_ancestor`;
  * `Batch::reads`.
* **`sm-protocol`:** everything in 7.2, with round-trip tests, and `handle` routing to
  `call_as` only when `writer` is present (a golden test that an envelope without `writer`
  serializes and dispatches exactly as before).
* **`sm-engine`:** the writer turn on `Workspace`:
  * `enter_writer(&WriterContext) -> Turn` and `leave_writer(Turn) -> WriterReply`. Turn
    holds S, the lazily computed `changes(S, N)` and the `moved` report.
  * `admit(&mut Turn, &OpRecord) -> Admit` (`Clean` or `Conflict { uses }`).
  * `divert(&mut Turn) -> branch` (side-branch naming, section 4).
  * `undo_as` / `redo_as` (section 5).
  * `adopt(branch, into)`.
  * `mark` / `rollback`, keeping `dirty` in step.
  * The journal walk's per-ref position and inserted checkouts (section 4).
  * The two-writer property test of section 2.5, and the single-writer test (an
    `enter`/`leave` round trip with the writer equal to the shared HEAD changes no file and no
    reply).

**OPS** (needed for section 3's numbers; touches `sm-layer-api`, which is frozen, so the
orchestrator applies it or authorizes it under F6 item 2, plus `sm-mesher`, `sm-model`,
`sm-boolean`, `sm-fem`). It can run in parallel with CLIENT once ENGINE has landed the hooks:

* `LayerType::changes` for `intent` (per-entity rows and the global `max_cells` and default
  size), `mesh` (per entry by `Arc` identity, then content; anchors are the mesh id and every
  id in its selection and their closures), `fem`, and `model` (per cell through the
  canonical-visit words, with a pointer-equality shortcut on `topo` and `model`). The `model`
  hook is the largest piece. Until it lands, `model` says `Unknown`.
* `reads` on the ops in the table of 2.2.
* The per-op conformance property test.

**CLIENT** (`sm-server`, `sm-cli`, `sm-mcp`, `sm-py`), after ENGINE:

* **`sm-server`:**
  * `Endpoint::call_as`. Per request: `enter_writer`; for apply, `admit`, and on a conflict
    `divert` and apply; for `script.run`, mark, run with `admit` before each op in the host's
    `apply` (`host.rs:444-450`), and on a conflict roll back, divert and run again; on a
    failure with `atomic`, roll back; for undo and redo, `undo_as` / `redo_as`;
    `leave_writer`.
  * Dispatch of `timeline.adopt` and `timeline.delete`.
  * Deferral of `session.save()` inside an atomic script.
* **`sm-cli`:**
  * The warm `Session` keeps `{name, head, seen, redo}`, sends it, merges `moved` and
    `conflict` into the stamp, and writes the leading CONFLICT or NOTE line.
  * The presence `attach` asks for and gets a name.
  * The warm server sets `atomic` when another writer is attached.
  * `Remote::call_as` forwards `writer` both ways.
  * `--seen`, exit code 3, `smesh adopt <branch> --into <b>`, `smesh branch --delete <name>`,
    and the human texts of 7.3.
  * `tests/it/warm.rs` gains the four hazards (a) to (d) as tests, each with the outcome of
    this design. The existing single-writer oracle rows must not move.
* **`sm-mcp`:** the fixed tools `timeline_adopt` and `timeline_delete` (no other tool schema
  changes; the context is invisible to tools), and golden transcripts for them.
* **`sm-py`:** no change in W6-8. Its in-process `Host` is a single writer. If it later
  attaches to the warm server, it sends the same `writer` field.
