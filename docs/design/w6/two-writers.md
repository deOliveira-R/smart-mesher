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
   writer position, only a cache of the states writers last saw (section 2.3). Each request from a writer carries an envelope field `writer`:
   `{name, head, seen, redo}`. The MCP process fills it in by itself. On the command line it
   is optional, and a typed command without it acts on the mesh as it is now (F15 item 1).
2. **Requests run inside the writer's own head.** For the length of one request, the server
   swaps the writer's head and redo stack into the `Session`, runs the request with today's
   code (apply, undo, fork, checkout, script), reads the writer's new position back, and
   restores the shared HEAD. No reflog entry is written for the swap. Forks and checkouts
   therefore move only the writer that made them (item 5).
3. **The check compares states, not stored deltas.** When `seen != tip`, the engine compares
   the two states S and N: which ids were born, which are gone, which were **reborn** (live in
   both but allocated independently on the two sides, hazard (a)), and, layer by layer, which
   rows differ (a new layer hook `LayerType::changes`, safe default "cannot tell"). It also
   asks the command what it uses, through a new op hook (`TypedOp::reads`, safe default
   "everything"). If nothing the command uses (reads or overwrites) changed and none of its
   ids changed identity, the command is applied at N, and the reply lists what changed in
   between. Otherwise there is a conflict.
4. **A conflict lands on a side branch.** The engine runs the command on S. Only if it
   succeeds there is the branch `<shared>.<writer>.<n>` created at the result and the writer
   put on it. The shared branch is untouched. The reply names the conflict and the branch, and
   the user chooses what to do with it (a new `timeline.adopt`, a new `timeline.delete`, run
   it again on the shared branch, or keep working).
5. **Undo and redo use the writer's own steps.** Each reflog entry records which writer made
   it (a new optional field `ReflogEntry.writer`). A writer's undo takes back the newest step
   it made itself **on the line it last saw**. If another writer built on top of that step, or
   already took it back, the undo is refused and says so. The redo stack is carried by the
   writer.
6. **A script on a shared mesh is all or nothing.** The engine marks the session before the
   script (`Session::mark` / `rollback`, in memory, before any save). A failure, or a conflict
   found at any statement, rolls everything back. On a conflict the whole script is then run
   again on S, and kept on a side branch if it succeeds.
7. **`seen` only moves past what the writer was told.** A reply advances the writer's `seen`
   only when it lists every change in between (born, gone and reborn ids are listed as
   complete per-kind ranges, never capped). The client stores its context in
   `.cache/writers/<name>.json`, so an MCP restart does not forget what its agent saw.

A single writer sees no change in its replies, its exit codes, node hashes or committed files.
With no `writer` field, nothing new runs. With one, the seen node always equals the tip, so
the check never fires. Section 1.6 lists the differences that are not in replies (gitignored
`.cache` files only) and why each is wanted.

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
client gets the name of one that has gone. The names `user` (the default writer's label in
side-branch names) and `viewer` are reserved for those clients: an MCP client asking for
`user` is granted `user-2`. Names are a guard against accidents, not a security boundary: all
clients run as the same OS user.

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

**A reply moves `seen` forward only past what it told.** Every reply whose position differs
from the writer's `seen` carries `moved` (section 7.2). `seen` advances to the new position
only when `moved` is **listed**: born, gone and reborn ids as complete per-kind ranges, the
changed rows of every layer whose hook can tell (complete ranges, never capped), and the names
of the layers that cannot tell. Listing needs the state at S (section 2.3). A read-only
request whose S is not in memory does not pay a replay: it answers, its `moved` carries only
the steps (a timeline walk, no state) with `listed: false`, and `seen` stays where it was. The
writer's next changing command then computes the full check. So no command of a writer is
ever exempted from the check by a reply that did not tell it what changed.

**Edge cases of the context itself:**

* **`seen` unknown to the server.** The node is not in the timeline: the timeline was replaced
  on disk, or a client did not follow the failed-save rule below. A changing request is
  refused with `seen-unknown` and nothing runs. The reply's text says that anything may have
  changed and that every id the writer remembers must be looked up again. Its `seen` is the
  tip. This is the one case where `seen` advances without a list, because there is nothing to
  list against, and the refusal says so in place of a list. A read answers the same way.
* **A failed save after a reply:** the warm `Session` client sends `session.save` after the
  request (`warm.rs:599-604`). If that save fails, the client keeps its previous context and
  discards the one in the reply, because the server drops the unsaved node.
* **A reply without `writer`** to a request that carried one (an endpoint that does not
  support writers) is treated as unprotected: the client reports `writer-unsupported` instead
  of the result's success. The warm server and client are the same binary (the `hello`
  identity, `sm-cli/DESIGN.md:195-205`), so in practice this only guards a future endpoint.

**Rejected: writer state kept on the server.** That needs a registry with persistence (the
warm server idles out after 600 s even with an MCP client attached, `sm-cli/DESIGN.md:232`). It
also needs garbage collection for writers that have gone, and a way to rebind after an MCP
restart. A client-carried position survives server restarts for free and leaves nothing to
clean up. The server stays what it is today: one `Workspace` plus a serving loop. (It does
keep a cache of the states at writers' `seen` nodes, section 2.3; losing it costs a replay,
never a wrong answer.)

**The client persists its context.** An MCP process can restart while the agent's
conversation, and the ids it remembers, live on. A context held only in memory would then be
lost, the next request would carry no `seen`, and hazard (a) would be back unchecked. So the
warm `Session` client writes `{name, head, seen, redo}` to `.cache/writers/<name>.json`
(gitignored, written atomically after each reply whose save succeeded) and reads it back when
it is granted that name. A new conversation that is granted the name of a gone one inherits
its context. The worst case is a conflict on its first changing command, if the mesh moved
since. This file is written and read only by the client, never by the server or a cold
command. The server's fingerprint of the project reads only `.cache/HEAD` and
`.cache/redo.json` in `.cache/` (`warm.rs:663-670`), so these writes never force a reopen.

**The limit: names are not stable across restarts.** Two MCP clients that both default to
`agent` are granted `agent` and `agent-2` in the order they first call. After a restart of
both, the order can flip. Then each reads the other's file and gets a `seen` that is not its
own. If that `seen` is newer than its real view, its next command is checked against the
wrong view and can be applied unchecked. The rule that covers this: each agent sets
`SMESH_WRITER` to a name of its own. The client warns at start when it is granted a suffixed
name (`agent-2`) without `SMESH_WRITER` set, and then reads no file, so its first command
carries no `seen`. Question 6 asks about this.

### 1.3 How a request runs inside the writer's head (the swap)

`Session` has one `head`, `at`, `state` and `redo` (`session.rs:126-143`). Rather than running
several sessions, the engine swaps the writer in for one request:

```text
enter(head_w, redo_w)     park (head, at, state, redo) of the shared HEAD (the state moves into
                          Parked, so nothing is lost); resolve head_w; its state from the parked one
                          when the positions are equal, else the pinned or cached state (section 2.3),
                          else replay; set head/at/state/redo; set the writer label for reflog
                          entries.  No reflog entry, no validation of redo_w (Session::redo checks
                          parent == at itself, session.rs:702).  Fails only here: then nothing changed.
  ... the request runs with today's code: apply / commit / undo / fork / checkout / script ...
  ... whenever the parked branch's ref moves (commit, undo, redo, an attached reset), the Session
      refreshes the parked (at, state) from its own, at that moment: the writer stands at the new
      tip then, because those calls move only the attached branch ...
leave()                   cannot fail: read the writer's (head, at, state, redo); put back the parked
                          (head, at, state, redo), which is current by the rule above; clear the label.
```

`Parked` lives inside the `Session` between `enter` and `leave`, which is how the refresh can
happen. A request may hold several steps: a script that applies on `main`, then checks out
another branch and goes on. A check at `leave` only would find `main` moved while the writer
stands elsewhere. The refresh at the moment of each move does not have that problem.

A named writer is refused (`branch-in-use`) any step that would move the parked branch's ref
while it is not attached to it: deleting or renaming that branch, or a reset of it from
elsewhere. Adopt into it first checks it out (section 4).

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
| Writer head, seen and redo | the client's memory, and the client's file `.cache/writers/<name>.json` (gitignored) |
| Nodes and refs (including side branches) | `timeline/ops/`, `timeline/refs/heads/` as today (`timeline.rs:295-296`), committed |
| Which writer made each step | new optional `writer` on each reflog entry in `.cache/reflog.jsonl` (gitignored, trimmed at 10,000 entries, `workspace.rs:582-587`). Not in the journal: journal files carry no author by design (`journal.rs:15-17`) |
| Shared HEAD and redo stack | `.cache/HEAD` and `.cache/redo.json`: the default writer's, as today |

**A cold command** (no warm server; the project lock means a cold command never runs beside a
live one) is the default writer. It sees the shared HEAD and every side branch as an ordinary
branch, and nothing of the other writers' positions.

**A writer that goes away** leaves nothing the server must clean up:

* Its position stays in its `.cache/writers/` file, for a client granted the same name.
* Its side branches stay, as saved work, until someone adopts or deletes them (section 4).
* Nodes it made while detached can be reached by hash and from the reflog, as with a detached
  HEAD today.
* Its reflog labels stay. A later client that is granted the same name inherits them as its
  own steps for undo. The worst case is that a new agent undoes a step an earlier agent of the
  same name made, and the reply shows it.

**A writer whose branch is gone** (another writer deleted or adopted it) is not acted for in
that request. The command is refused with `head-lost` and nothing runs. The writer is moved to
where the newest reflog entry for that ref leads: the `into` branch of an adopt, or else the
`<shared>` part of a side-branch name if that branch exists, or else the shared HEAD. The reply
carries `moved` from its `seen` to there, and `seen` advances only if that is listed (section
1.2). Running the command anyway would act on a branch the writer did not choose.

**Rejected: tagging nodes with the writer** (`Meta.author` or a new `Meta` field). `author` is
hashed into the node (`timeline.rs:57-75`) and shown by `log`, so a lone MCP writer's nodes and
log would change. It would also make script export carry writer names to reproduce nodes.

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
  * Its head starts equal to the shared HEAD, so the swap only exchanges redo stacks. Its own
    undo then redo behaves as today's. Its redo stack survives an MCP restart and a server
    restart through its `.cache/writers/` file, as today's survives through `.cache/redo.json`
    (`workspace.rs:995`).
  * The stamp's `Request::Status` call (`warm.rs:607`) carries the writer context too, so the
    stamp shows the writer's own position.
  * Replies, committed files, node hashes, state hashes, the journal and exit codes are
    unchanged.
* **What does differ, in gitignored `.cache` files only, and is never shown to the lone
  writer:**
  * `writer` on its reflog entries in `.cache/reflog.jsonl`, and its `.cache/writers/` file.
  * `.cache/redo.json` is not written by its undos, because that file is the default
    writer's.
  * After its own fork or checkout, `.cache/HEAD` stays where the shared HEAD was. A later
    typed or cold command therefore acts on that branch, not on the agent's fork. This is F15
    item 5 seen from the other side: the agent's fork does not move the user. It shows only to
    a second client.
* **Scripts:** all-or-nothing applies only on a shared mesh (section 6.1), so a lone writer
  keeps today's partial-state behaviour (sm-protocol `request.rs:241-249`).

---

## 2. The check "does it matter"

### 2.1 Definitions

* **Rows.** Each layer holds rows about entities: an intent row on `TopoVolume#7`, a mesh
  entry `Mesh#2` about volumes `[V2]` and their faces, a model cell. A row is **about** the ids
  it is keyed on and the ids it names. A layer may also hold **global** rows about no entity:
  the default size and cell budget of `intent` (sm-mesher `intent_layer.rs:34-38`). A row
  that changed is about the ids it names before **and** after the change. **Counters**
  (`MeshLayer.alloc`, `ModelLayer.next_op` in sm-layer-api `model.rs:78-79`, the command
  sequence numbers intent rows carry, `CommandSeq` in sm-scheme-api `intent.rs:482`, and the
  entity table's `next`) are neither rows nor global rows. They only name or order what an op
  creates, and the guarantee holds up to that naming (section 2.5). A layer's `changes` hook
  must ignore them.
* **Equal** means equal at the quantization of the state hash. That is the system's own
  notion of the same state: a node's `Check` compares it on replay (`timeline.rs:78-102`).
* **`changes(S, N)`** is computed from the two states, never from stored deltas:
  * **Identity, from the entity table, generically** (`state.rs:47-61`, `189-212`):
    * `born`: ids live in N and not in S.
    * `gone`: ids live in S and not in N.
    * `reborn`: ids live in both whose serial is at or above the common ancestor's `next` for
      their kind. Along one path counters only grow and a retired serial is never live again,
      so such an id was allocated separately on the two sides. It is a different entity even
      when its content is equal.
    * **Cost.** All three are kept as per-kind serial ranges. They are computed from the two
      `next` counters and the difference of the two `retired` sets, so a million new cells is
      one range and no id is materialized. `reborn` needs only the common ancestor's counters.
      It is empty when S is an ancestor of N (the common case) or N is an ancestor of S (a pure
      undo). In both cases the ancestor is S or N itself.
  * **Rows.** A layer is skipped when its `Arc` is shared by S and N, or when its memoized
    hash is equal (`state.rs:27-29`), so untouched layers cost nothing. For any other layer,
    the layer's `changes` hook returns either `Rows { ids, global }` or `Unknown`. `ids` are
    the ids that every differing row is about; `global` says whether a global row differs. The
    default is `Unknown`.
* **`uses(C, X)`** is what command C reads **or overwrites** in state X. It is returned by the
  op's `reads` hook: either `Everything` (the default), or per layer a set of ids, a `global`
  flag or `all`, plus `live` (ids whose existence and kind C checks). Blind writes count as
  uses. Without that, a lost update would pass the check: A and B both set the default size,
  and A's value silently wins.
* **`C` conflicts with `(S, N)`** when any of these holds:
  * `uses(C,S)` or `uses(C,N)` is `Everything` and `changes(S,N)` is not empty, or
  * some layer that differs is `Unknown` and is used by C, or C uses it `all`, or its row ids
    meet C's ids, or C uses its global rows and a global row differs, or
  * C's ids, across all layers and `live`, meet `born ∪ gone ∪ reborn`.

  For a single command, `uses` is taken in both states, which costs nothing more because both
  states are needed for `changes` anyway. Script statements can only be checked in the current
  state. That is sound because of the self-certifying obligation below.
* **Obligations of a `reads` that is not `Everything`.** These are new contract text on
  `TypedOp::reads`. The per-op conformance test of section 2.5 checks them.
  1. **Covering.** It names everything the op reads or writes: rows, global rows and the
     existence of ids.
  2. **Self-certifying.** The rows that decide which ids are used are themselves used. If no
     row in `uses(C, X)` differs between X and Y and none of its ids is born, gone or reborn,
     then `uses(C, Y) = uses(C, X)`. For example, B deletes V8, a face neighbour of V9. Then
     the coboundary of the shared face, which `mesh.run V9` uses, changed. The op cannot miss
     V8 just because V8 is no longer in its neighbourhood at N.
  3. **Renaming-invariant.** Apart from the names and sequence numbers it draws from counters,
     the op's result does not depend on counter values or on the serials it allocates: no seed,
     hash or tie-break taken from them. Allocation keeps order (section 2.4), so sorting by id
     is allowed.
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
| `mesh.run {targets}` | `live`: targets. `model`: the closure K of the targets, with the coboundary of every cell of K (which volumes and faces it bounds), which is what decides the neighbours (self-certifying). `intent`: the rows of every entity of the **star** (K and every volume or face whose closure meets K, since a size set on a neighbour can reach a shared edge), every group, transform or interval-relation row that names an id of the star, and the rows of the ids those name; global (default size, `max_cells`). `mesh`: the entries whose anchors meet K. Those are what the guards read: a meshed face neighbour, a surface mesh on a face of a target (`mesh_ops.rs:33-37`, `run_guards`). The run plans and generates only the targets (`MeshInput::new(.., &targets)`, `mesh_ops.rs:569`). With a default sizing spec set, the size field is built by `MesherConfig::build_size_field` from the targets (`mesh_ops.rs:429-480`). Whether that builder reads geometry beyond the targets is not established here, so `model` is `all` while a sizing spec is set, until OPS shows locality with the conformance test. That changes no row of section 3, where B's steps do not touch `model`., so a mesh that only touches a neighbour's far side is not read. |
| `mesh.auto {targets}` | as `mesh.run`, plus what its strategy reads (the default strategy reads the geometry of the star) |
| `mesh.auto` without targets, `model.merge` and `model.imprint` on everything, `model.import_*` | `Everything` (whole-model commands read everything) |
| `mesh.delete` | `mesh`: the named meshes, or the entries about the targets |
| `model.webcut_*`, `model.move` and the other transforms | `model`: star of the target; `intent`, `mesh`, `fem`: every row about the closure of the target (the reactions `on_succession` and `on_retired` rewrite those rows, sm-op-api `layer.rs:190-200`) |
| `core.batch` | the union of its members' `uses` at the initial state, if every member's ids are pre-existing and no member uses a star; else `Everything` (a member can change the neighbourhood a later member reads) |
| queries inside a script | `Everything` (a query's result can steer the script) |

The default stays `Everything` for every other op, so they are safe from the first day.

### 2.3 Where `changes(S, N)` comes from after a restart

Deltas are not stored, and the design does not need them. The check needs the two states.
N is the session's current state, or the writer's swapped-in state. S comes from, in this
order:

1. **the seen pins** (new, in `sm-engine`, no contract change): `Workspace` keeps the state at
   the `seen` it last returned to each writer name, at most 8 names, the least recently used
   dropped first. A `State` clone shares every `Arc` layer (`state.rs:85-94`), so a pin costs
   only the layers that changed since. For example, if B deleted a big mesh, the pin holds
   that one mesh. It is a cache: losing it costs a replay, never a wrong answer.
2. the recent-positions cache (8 states, `session.rs:166`),
3. the depth snapshots and persisted snapshots (`workspace.rs:361-395`),
4. replay from the nearest cached ancestor (`Session::state_at`, `session.rs:516-542`).

`reborn` also needs the counters at the common ancestor, only when S and N have diverged (an
undo followed by new work). That ancestor is the node the undo went back to. The next commit
on it remembers its state in the recent cache (`session.rs:401-404`).

**Cost.** A check needs S on both outcomes: the clean path to list `changes`, the conflict path
to run the command. With the pins, S is in memory unless the server restarted since the
writer's last reply. After a restart, it is one replay from the nearest persisted snapshot,
the same as a checkout of S. That can include a `mesh.run` (minutes on the BEAVRS assembly). It
is paid once, by the writer's next changing command, and never by a read (section 1.2). When
seen equals the tip, nothing is computed.

At a million cells, the comparison itself costs:

* the entity table: two counters and a retired-set difference per kind;
* the mesh layer: one `Arc` comparison per entry;
* the intent layer: a map difference over its rows;
* the model layer: a pointer-equality shortcut when untouched, else a pass over its cells (at
  BEAVRS scale, about 12,000 volumes and their faces).

None of these walks the cells of a mesh.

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
  the sphere at V2. It is in `reborn`. Any command whose ids or `live` set contain V2 conflicts,
  even `mesh.size` without `auto`, which reads no `model` row of V2.

  Differing rows alone would not catch it. `mesh.size V2` uses only `live {V2}` and the intent
  row of V2, and neither the brick nor the sphere has one. Identity comes from the entity
  table, generically, and needs no hook.

  If the reborn entity is identical in content (B made the same 1x1x1 brick again), it is
  still a conflict. It is B's brick, not the writer's, and when in doubt the check conflicts.
* **Renumbering.** C at N allocates from N's counters, not S's, so the ids it creates differ.
  The writer could not know them in advance. Its later statements bind them from the reply,
  or through `$i.role` inside a batch.

  The map φ from ids created at S to ids created at N is order-preserving per kind. Both are
  consecutive runs above every id of their state (sm-op-api `op.rs:324-355`, `state.rs:212`).
  So an op that sorts or ties by id sees the same order. The same holds for command sequence
  numbers: C's is the newest on both sides.

  **A renumber collision.** When B took back an entity, N's counter may be lower than S's.
  C's new entity can then get a number the writer remembers for something else, an id in
  `gone`.
  * For a single command, the reply lists that id both in `moved.gone` and as C's in
    `delta.created`, so the writer is told before it can use the number again.
  * Inside a script, a later statement cannot have been told. The script was written against
    S's numbering, so a **literal** id is ambiguous whenever S's and N's counters differ for
    its kind. Take K with `next_K(S) != next_K(N)`. A literal id of kind K with a serial at or
    above `min(next_K(S), next_K(N))` can mean S's entity or one numbered differently at N:
    * backwards: B took back A's V10, and the script's new brick is V10 at N;
    * forwards: B created a brick, so the script's first brick is V11 at N, while `mesh.size(11)`
      meant its second.

    Such a script conflicts at statement 0, before anything runs (rows 25 and 27). Ids bound
    from replies (`b = model.create_brick(..)`, then `b`) follow φ and are fine. The
    interpreter marks every entity value as bound (taken from an op's delta or outputs) or
    literal (anything else, including arithmetic). Section 7.4 puts this in CLIENT, in
    sm-server's host, with the flag in sm-lang.

### 2.5 The guarantee, in one sentence a property test can check

> **A command applied at a tip that moved since its writer's last view makes exactly the change
> it would have made on that view, up to the numbers it draws from counters, and acts on no
> entity whose identity, rows or settings changed in between.**

Here the writer's last view is the `seen` of the last reply that listed what moved (section
1.2).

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
4. No id in C's params or `live` set is in `reborn(S, N)`. This is hazard (a) as a property.

It also asserts:

* A conflicting command left the shared branch's ref and the other writer's state hash
  unchanged.
* A command that failed on S left no ref, no node and no reflog entry.
* A writer's `seen` never advanced through a reply with `listed: false`, except a
  `seen-unknown` refusal.

Rows are compared modulo counter values (allocated serials and command sequence numbers), with
φ in allocation order per kind.

**A per-op conformance test** checks every op that declares `uses`:

* Take a random state X and a random perturbation P that changes only rows outside
  `uses(C, X)` (sizes on other volumes, new bodies, meshes elsewhere) and never touches the
  identity of an id in it.
* Assert that `uses(C, P(X)) == uses(C, X)` (self-certifying), and that `C(X)` and `C(P(X))`
  agree in the sense of assertions 1 and 2. P also bumps every counter, which tests renaming
  invariance.

This is how a wrong declaration is caught. The default `Everything` passes trivially.

**Why it holds:**

1. Ops are pure functions of their params and of the state and services
   (`op.rs:21-25`, the determinism rule).
2. A declared `uses(C, X)` covers everything C consults or writes at X. It is
   self-certifying and renaming-invariant (section 2.1). Those are the op's contract, and the
   conformance test checks them.
3. The `changes` hooks never under-report (a contract like `references_any`'s
   "must not return false when", sm-op-api `layer.rs:201-205`). Their default `Unknown` cannot
   under-report. `born`, `gone` and `reborn` are exact, from the entity table.
4. So when the check passes, every id C names or consults has the same identity in S and N,
   and every row C consults has equal content. By self-certification C consults the same set
   in both. C consults no counter except through allocation, and allocation renames
   monotonically (section 2.4). C therefore runs the same computation at N as at S, up to φ.
   That gives assertions 1 and 4. The rows it writes are in its uses, and those are unchanged
   between S and N, so C overwrites nothing that changed. That gives assertion 3. Everything
   else in C(S) and C(N) is what S and N already had. That gives assertion 2.
5. For a script, the same argument holds statement by statement, by induction. After k clean
   statements, `changes(S_k, N_k)` is `changes(S, N)` up to φ. The statements' own new ids
   are numbered above both counters, unless they collide, which is a conflict (section 2.4).
   So checking `uses(op_k, N_k)` against `changes(S, N)` suffices.

The derived cache cannot break this: a hit never changes an op's output (`op.rs:514`).

### 2.6 Additions to `sm-op-api` (a sharpening under F6 item 2)

All of these are additive, and each has a safe default (the full list is in section 7.1):

* `TypedOp::reads(&self, state: &State) -> Uses`, default `Uses::Everything`; the same on `Op`
  (blanket forward).
* `LayerType::changes(&self, before: &Self) -> Option<RowChanges>`, default `None` ("cannot
  tell").
* `State::changes_since(&self, before: &State, ancestor: Option<&State>) -> StateChanges`,
  with `born`, `gone` and `reborn` as per-kind serial ranges.

The contract is sharpened, not loosened: an op that says nothing promises nothing and gets
conflicts. An op that declares `reads` takes on three new obligations (covering,
self-certifying, renaming-invariant), and the conformance test checks them. No obligation is
removed.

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
| 3 | `mesh.size V1` | `mesh.run V9` | intent {V1} | intent: star(V9) = V5, V6, V8, V9 and their closures (V1's closure does not meet V9's), global; mesh: entries meeting closure(V9) | **applied** |
| 4 | `mesh.size V5` | `mesh.run V9` | intent {V5} | intent: star(V9) includes V5 | **conflict**: V5's size can reach the edge it shares with V9 |
| 5 | `mesh.run V1` | `mesh.size V9` | born {Mesh#1, cells...}, mesh {Mesh#1, V1, faces of V1} | intent {V9} | **applied** |
| 6 | `mesh.run V1` | `mesh.run V2` | mesh {Mesh#1 about closure(V1), which holds F12, the shared face} | mesh: entries meeting closure(V2), which holds F12 | **conflict**: at N the guard refuses (a meshed face neighbour), at S it meshes |
| 7 | `mesh.run V1` | `mesh.run V9` | mesh {Mesh#1 about closure(V1)} | mesh: entries meeting closure(V9); closure(V1) and closure(V9) are disjoint | **applied**. With the mesh layer also used over the star, as first drafted, this conflicted: V5 is in star(V9) and shares an edge with V1. The run reads no mesh beyond its guards, so the narrower use is exact. |
| 8 | `model.create_brick` (new body V10) | `mesh.auto` (all) | born {V10, ...}, model {V10..} | Everything | **conflict**: at N it would also mesh V10; A's run lands on `main.agent.1` at S |
| 9 | (A's `mesh.auto` is running; B waits, section 6.3) then B: `model.create_brick` with `seen` from before | — | (B's view) mesh: everything A meshed | nothing | **applied** for B; reply: "agent meshed V1..V9" |
| 10 | `model.webcut_plane V5` (the plane misses V1's edge) | `mesh.size V1` | model {V5, new V10, new faces in V5, imprinted faces of V2, V4, V6, V8, and the edge V1 shares with V5: its coboundary changed} | live {V1}, intent {V1, and the rows of every cell whose reach meets V1's edges, V5 among them (implementation, OPS2)} | **conflict** (implementation, OPS2): V5 is gone at N and its size row steers how `mesh.size V1` resolves ties on the shared edge. The first draft said applied. |
| 11 | `model.webcut_plane V1` | `mesh.size V1` | model {V1, V10, ...}, intent {V1} (carried over) | intent {V1} | **conflict** |
| 12 | `mesh.size V1`, then B's undo | `mesh.size V9` (A had seen B's size) | intent {V1} (taken back) | intent {V9} | **applied**; reply: "taken back: mesh.size V1 by user" |
| 13 | `mesh.default_size 2` | `mesh.size V9` | intent global | intent {V9} | **applied** |
| 14 | `mesh.default_size 2` | `mesh.run V9` | intent global | intent global | **conflict** |
| 15 | `mesh.budget 5e7` | `mesh.run V9` | intent global | intent global | **conflict** (the check cannot tell whether the estimate is near the budget) |
| 16 | `model.merge` (all) | `mesh.size V1` | model {many, incl. V1's faces} | live {V1}, intent {V1, and the rows of every cell whose reach meets V1's edges (implementation, OPS2)} | **conflict** (implementation, OPS2): the merge replaced faces V1 reaches its edges through. The first draft said applied. |
| 17 | `timeline.branch alt` (fork) | `mesh.size V9` | nothing: A's head is still `main` | — | **applied on main**, with no check (hazard b gone) |
| 18 | A created V2 (brick); B (CLI) undid it and created a sphere, which is V2 | `mesh.size V2` | reborn {V2} (allocated after the common ancestor on both sides), model {V2} | live {V2}, intent {V2} (no model row) | **conflict** (hazard a), through `reborn`, not through the model row, which `mesh.size` does not use. The brick is sized on `main.agent.1`. |
| 19 | `mesh.size V1` (B's step on top of A's last step T) | A: `timeline.undo` | — | — | **refused** `undo-built-on`: "user built on top of your step T: mesh.size V1". It offers a fork at T's parent, or the inverse command (for a mesh, `mesh.delete`). |
| 20 | — (A's step T is the tip) | A: `timeline.undo` | — | — | **applied** as today; T goes on A's redo |
| 21 | `mesh.size V1` | A: `timeline.redo` (of T, undone before) | — | — | **refused**: T's parent is no longer the tip; A's redo stack is kept |
| 22 | B's script failed at statement 3, with another writer attached | — | nothing (rolled back) | — | B's first two ops are not on main (hazard d gone) |
| 23 | A made T1 then T2; B (CLI) typed `smesh undo`, taking back T2 | A: `timeline.undo` | gone: T2's ids | — | **refused** `taken-back`: "your last step T2 was taken back by user". A's newest step on the line it saw is T2, which is no longer on the branch. Walking down from the tip would have undone T1, which A did not ask for. |
| 24 | `model.delete V8` (V8 shares a face with V9) | `mesh.run V9` | gone {V8, ...}; model: the coboundary of F89 changed | model: coboundary of closure(V9), which holds F89 | **conflict**. At S the guard looks at V8; at N it has nothing there. This is the self-certifying obligation at work. |
| 25 | B undid A's brick V10 (next: S 11, N 10) | A's script: `b = model.create_brick(..)`, then `mesh.size(10)` | gone {V10} | literal 10 >= min(11, 10) | **conflict** at statement 0 (literal-id rule): the script runs on S, where `mesh.size(10)` names A's own old brick, as A meant |
| 27 | B created a brick (next: S 10, N 11) | A's script: three `model.create_brick`, then `mesh.size(11)`, meaning its second brick | born {V10} | literal 11 >= min(10, 11) | **conflict** at statement 0. At N, 11 is the script's first brick. Written as `mesh.size(b2)`, with the bound value, it is applied at N. |
| 26 | A's conflict left `main.agent.1`; the user types `smesh adopt main.agent.1 --into main` | A: `mesh.size V3` | (A is on `main.agent.1`, which is gone) | — | **refused** `head-lost`; A is moved to `main`, whose tip is A's side tip, so `moved` is empty and `seen` advances. A's retry is clean. |

**Count.** Of the 16 everyday editing pairs (rows 1 to 16), the first draft had 9 applied and 7 conflicts. The implementation (OPS2) has 7 applied and 9 conflicts: rows 10 and 16 conflict, because `mesh.size` reads the rows of the cells whose reach meets the edges of its target (`resolve_latest_wins`), not only the row of the target.
Every conflict is a case where the command's result at N would differ from its result at S,
or would overwrite B's setting (rows 2, 4, 6, 8, 11 and 14), or where the check cannot tell
(row 15). The pairs that act on different parts of the model land. Whole-model commands
(row 8: `mesh.auto` with no targets) conflict whenever anything moved, rightly: their result
depends on everything. For those, the reply's first suggested resolution is to run the
command again on the shared branch (section 7.3).

**W6-10 SET-SWEEP: far cuts, vertex rows and set copies (declaration of `mesh.run` and `mesh.size`).**
The conformance lab (`crates/sm-mesher/tests/it/conformance.rs`) now states the outcome of a webcut far from Volume 1:

| B did | A's command | before | now |
|---|---|---|---|
| `model.webcut_plane` of V3, V6 or V9 (a plane through its middle) | `mesh.size V1` | applied (V3, V6, V9) | **applied** |
| the same | `mesh.run V1` | **conflict** through the vertex and edge rows of the closure of V5 (V5 is in the star of V1 and shares a vertex or an edge with V3, V6 and V9) | **applied** |
| `model.webcut_plane` of V7 or V8 | `mesh.run V1` | conflict | conflict, as before: V4 and V5 are in the star of V1 and the cut imprints their faces |
| `model.webcut_plane` of V2, V4 or V5 | `mesh.size V1`, `mesh.run V1` | conflict | conflict (they share a face or an edge with V1) |

What changed: `size_uses` declares no vertex row unless the op is `auto` (an interval request reads the
faces and edges that bound a cell, never a vertex position), and `run_uses` declares the closure of the
targets only, with the rows (not the closures) of the star and of the ids the rows it reads name. The
random conformance test passes with its default seed (0x5eed0000) and always also runs seeds 424242, 31337 and 777777
(`NAMED_SEEDS`) through the judge. `SM_CONF_SEED` does not add a seed: it replaces the default primary seed, and the
non-vacuity checks (inside at least once, C succeeds at both states at least 3 times) run on that primary seed only.
It does **not** pass with every seed: `mesh.delete` reaches inside its declared uses in only about 1 case in 60 per seed
(0 to 4 measured; 1 at the default seed), so some primary seeds fail the non-vacuity check with
`mesh.delete: no perturbation ever landed inside the declared uses`, with no declaration narrowed, at N threads and at 1
(job `20261218-094803-w611-small-rev-seeds`; at the W6-12 tree, job `20261219-231809-w612-small-conf` for the default,
424242, 777777 and 31337). Of the twelve primary seeds tried, three fail (2, 31337 and 4242, one in four; 4242 from the
W6-12 reviewer's job `20261219-235746-w612-small-rev-conf`) and nine pass (the default 0x5eed0000, 424242, 777777, 1, 99,
123456789, 2718281828, 5550123 and 8675309, the last from the same reviewer's job). The check is unchanged: a
primary seed that fails it is a seed the lab does not reach `mesh.delete` with, and `SM_CONF_SEED=2` or `=31337` as the
primary seed is therefore expected to be red on that line (31337 still runs through the judge as a named seed). That
is a limit of the lab's reach for `mesh.delete`, not a judge failure, and the assertion is unchanged. The named three once failed on `model.webcut_plane` with a `delta`
violation: the judge compared `Delta.removed` literally, including the ids C created and retired again inside the op,
which differ between the two runs only by the allocator's renaming. The judge now compares the removed ids that exist
in the input state literally, and the ones C made by kind and count. A declaration was not at fault, so no pair of
commands conflicts that did not before. A narrowed declaration still fails under each of those seeds, taken alone: with the intent
rows dropped from `rewrite_uses` (sm-boolean), `webcut_plane` fails with `delta` at 424242 (case 8), 31337 (case 5) and
777777 (case 23), and at the default seed (case 2) (jobs `20261218-085425-w611-small-narrow3`, `...-081910-w611-small-narrow2`; the same narrowing rerun at the W6-12 tree in job
`20261219-232632-w612-small-narrow`).
Five other narrowings (no owners, no colors or boundaries, no shape handles, the targets' closure instead of its star, no
mesh entries) are caught by no seed, the default included: the lab does not reach them.

*Set copies.* A volume that two opposite planar groups of different face counts make a candidate for a
set copy (face-sets.md) declares its **stack**: the volumes reached through the planar faces parallel to
that axis, their cap faces and the closure of those faces, in the model, intent and mesh rows. F18 item 6
assumed that a set copy makes `mesh.run` read farther than one face neighbour. **The evidence says it
does not, for a run of one volume**: the plan of `mesh.run` reads the faces of its targets only (the
stored sweep names its source and target faces; a set copy's sources, target, inner entities and chains
are children of one volume). The stack declaration is therefore a conservative widening, kept for the
runs that name several volumes of one stack and so as not to bet on a plan that reads more, and it costs
conflicts a far edit does not need.

How it was tested (`conformance.rs`, `stack()`: the cylinder stack of `nested_caps.rs`, a wide brick B, a
cylinder S, a wide brick C, sized, with `mesh.auto(strategy: "prism")` in the setup; `mesh.run` of B
succeeds and its sweep has two source faces and one target face, which is the set copy):

* Far perturbations of C (a size on C, a cut of C, the deletion of C, an interval count on an edge only C
  has) are inside the uses of the run of B with the stack declaration. With the declaration cut back to
  the star of B (the declaration before the stack), they are outside it, the run is judged by running it
  at both states, and **it gives the same mesh each time (all four agree)**:
  `far_perturbations_of_a_stack_never_change_the_run_of_a_nested_volume`.
* The perturbations that do change the run are neighbours of B and are inside the star: `mesh.run` of S
  first makes the run of B refuse (a shared face is meshed). A cut of S was seen to make the sweep of B refuse
  in a probe, but no test backs it (`cut_body_of` cuts at x = 0.7, which misses S). A
  declaration without the mesh entries is caught through that result (succeeds at X, refused at PX), in a
  state whose plan holds a set copy:
  `a_declaration_without_the_neighbour_of_a_set_copy_volume_is_caught_by_the_run`.
* An earlier draft of the case put a small brick for S: there the run of B always failed ("map needs
  exactly 6" faces), no set copy was made and the tests returned before running anything. That case showed
  only that the declaration holds a thing, not that a lost update is seen; it was replaced.

So no narrowing of the stack fails through a different result: the widening is conservative. It stays until
a run that names several volumes of one stack has been judged the same way; if that also shows no plan of
`mesh.run` reading beyond its targets' faces, the widening can be dropped.

**The first refinement that made this true:** split `uses` into `live` (exists, of this kind)
and per-layer rows. With `mesh.size` declared as "reads the model row of its targets", rows 10
and 16 conflicted, because a webcut or merge elsewhere rewrites V1's faces in the `model`
layer. `mesh.size` without `auto` never looks at geometry.

**A webcut conflicts with any change of the intent settings, and with sizes on what it rewrites.**
`rewrite_uses` (the `uses` of the webcut and the other rewriting ops in sm-model and sm-boolean)
declares the intent layer's global rows (defaults, budgets), besides the intent rows of the
closure `k`, of `named` (the color and boundary records of the cells of the closure and of their
deck mates) and of the owning bodies, because the reactions `on_succession` and `on_retired` may
rewrite those. So a webcut by one writer conflicts with every change of the intent global rows by
the other (a default size, a budget), and with a size on a cell it rewrites; a size on an
unrelated cell does not conflict with it.

**Coarse until the hooks exist.** Before section 7.4 lands, every layer says `Unknown` and every
op says `Everything`, so rows 1, 3, 5, 7, 10, 12, 13 and 16 conflict too. It is safe, but in
that state nearly every command of an agent working beside the user would land on a side
branch. Turning `seen` off meanwhile would leave hazard (a) open, against F14 item 3. So the
order is ENGINE, then OPS, then CLIENT's merge. CLIENT can be built in parallel with OPS, but
it merges after OPS. If it must merge first, it still sends `seen`, which is safe and noisy,
never off.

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

**How a conflict lands** (inside the swap, all within one `Session::mark`):

1. `mark`.
2. `checkout(Rev::Node(S))`, or `Rev::Empty` when S is the empty state (`session.rs:555-575`).
   This detaches the writer's swapped-in head at S, with the state from the seen pin.
3. Run the command with the ordinary `apply_json_with` (`workspace.rs:855-864`). The detached
   commit records node n on S (`session.rs:399`).
4. On success, `branch(name)` (`session.rs:578-585`): it creates the ref at n and attaches the
   writer to it.
5. If the command fails on S, `rollback(mark)`. That leaves no ref, no node, no reflog or
   journal entry, and the writer's head and redo as they were. The reply is the command's own
   error, with `conflict` naming what changed and `moved` listing it. The writer's `seen`
   advances (it was told), so a retry is checked against the tip.

No new commit primitive is needed. `create_branch_at` is not used here: on a failure it would
leave an empty branch and a `branch`/`delete-branch` pair in the journal, which marks the
journal view incomplete (sm-engine `script.rs:573-587`).

**Where the writer stands afterwards:** on the side branch. Its next commands extend it. The
check still runs, because another writer may have checked out the same branch, but on a side
branch it never fires unless someone else does. Its mental model (the brick at V2) stays true.
To go back it uses `timeline_checkout main`.

**A detached writer** never meets a conflict. No other writer can move a detached head, so its
`seen` always equals its position. If its node is gone (`seen-unknown`, section 1.2), nothing
runs.

**Cost of a long mesh run:**

* The run happens once, on S. The cost is `state_at(S)` plus the run, which is the same as it
  would have cost at N. `state_at(S)` is a seen pin or cached (section 2.3), or one replay
  after a server restart.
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
  * The journal view records the divert as it ran: a detached `checkout` to S, the `apply`,
    then `branch`. All three are steps the walk already supports. The journal walk (sm-engine
    `script.rs:457-600`) gains a per-ref position. In strict mode it refuses a step whose
    `from` is not the replay's position (`script.rs:458-460`). So when the next entry starts
    from another writer's position, it emits `timeline.checkout(<ref>)`, or the node binding
    when that writer was detached.
  * The swaps log nothing, so the journal holds the writers' real steps, interleaved in the
    order they happened.
  * `adopt` writes `reset` and `delete-branch` entries. Since W6-8 LANG they are statements, so
    after an adopt the journal view stays complete (combine: the strict walk follows each writer's
    HEAD, `script.rs` `Walk::turn`; test sm-engine `two_writers::journals_with_a_default_divert_an_adopt_and_a_writers_export_are_complete`).
* **History = process:** the journal is the process, so a two-writer session records both
  writers' steps. The journal has no writer names, by design. The reflog cache has them.

**Cleanup:** never automatic. A side branch is saved work (F15 item 3). It goes away by:

* `timeline.delete {name}`: new, `Workspace::delete_branch`, `workspace.rs:963-967`. It is
  refused for the requester's own branch (`HeadOnBranch`, `session.rs:607-614`, applied to the
  swapped-in head) and for the shared HEAD's branch (`branch-in-use`). The server does not
  know other writers' heads. A writer whose branch is deleted under it gets `head-lost` at its
  next request (section 1.4) and loses nothing: the nodes stay in the timeline, reachable by
  hash, as today.
* `timeline.adopt`, below.

**Adopting:** `timeline.adopt {branch, into}` (new) makes `into` point at `branch`'s tip:

* If `into`'s tip is an ancestor of `branch`'s tip, it is a fast-forward.
* Otherwise, `into`'s old tip is first kept as `<into>.kept.<n>` (`create_branch_at`). Nothing
  anyone did leaves the refs.
* Then `checkout(Ref(into))`, then `reset_branch(into, tip)` (`session.rs:646-664`), then
  `delete_branch(branch)`. The checkout comes first for two reasons:
  * the adopter usually stands on `branch` (the CONFLICT reply suggests exactly that), and
    `delete_branch` refuses the branch HEAD is on (`session.rs:607-610`);
  * a reset of an attached branch moves the session with it, so the parked state is
    refreshed (section 1.3).
* The adopting writer ends attached to `into`, at the adopted tip. That is what keeps
  `leave` infallible (section 1.3).
* Other writers on `into` see a moved tip at their next command and are checked as usual. The
  writer that was on `branch` gets `head-lost` and is moved to `into`, whose tip is its seen,
  so its retry is clean (row 26).
* **The user at the CLI sends no `seen`.** A typed command acts on `main` as it is now (F15
  item 1). After an agent's non-fast-forward adopt into `main`, the user's next typed command
  acts on the adopted tip. `main.kept.<n>` holds the old one. The CONFLICT text therefore tells
  the agent to ask the user before adopting into a branch the user works on. The engine does
  not refuse it.

All of this is built from existing `Session` calls.

---

## 5. Undo and redo per writer

### 5.1 Ownership

The writer of a step is the `writer` label on the **newest** reflog `apply` entry whose `to`
is that node. The label is a new field, written through `Session::set_writer` while the swap
is active. Newest, because `Timeline::insert` returns an existing node unchanged
(`timeline.rs:314-324`). With a fixed clock, the same op on the same parent by two writers is
one node with two `apply` entries, and the one who made it last owns it. The default writer's
entries carry no label. Entries lost to trimming, or to a lost `.cache`, are unowned.
**Unowned steps belong to no named writer**, and the CLI's undo treats them as today.

### 5.2 A named writer's undo (`timeline.undo` with a `writer` field)

Let `b` be the writer's head branch with tip `t`. The step to undo is chosen **on the line
the writer saw**, not on the tip's: walk from the writer's `seen` towards the root to the first
node this writer owns. Call it `T`. Walking from `t` instead would, after another writer took
back the writer's newest step, silently undo an older one (row 23).

* **`T == t`:** today's `Session::undo` (`session.rs:674-693`) inside the swap. The branch
  moves to T's parent, and T goes on the **writer's** redo stack (the swapped-in one). Other
  writers see the moved tip through the check.
* **`T` is an ancestor of `t`** (someone built on top): **refused**, typed error
  `undo-built-on`, nothing changes. The error names the steps above T, with their writers and
  ops, and offers `timeline_branch at=<T's parent>` to continue without T on the writer's own
  branch. Undoing T from under later work would mean replaying that work onto T's parent,
  which is a rebase, and F15 item 7 forbids it (ids renumber).
* **`T` is not on the path of `t`** (someone took it back, or the branch was reset past it):
  **refused**, typed error `taken-back`, naming who took it back from the reflog. Nothing
  changes. The writer's `seen` advances with a listed `moved`, so the writer knows the state.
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
* The default writer's persisted stack is checked lazily, at its redo, the same way.
* **At `open`, a stale stack is kept, not dropped.** Today an open drops a stack whose top's
  parent is not the HEAD position, with a warning (`workspace.rs:404-406`). With two writers,
  a stale stack is normal: the agent appended after the user's undo. Dropping it at the next
  server restart (600 s idle) would bring hazard (c) back. So `Workspace` keeps a stack that is
  a valid chain of known nodes but stale, outside the `Session`, and writes it back unchanged.
  It hands the stack to `Session::set_redo_stack` (`session.rs:338-356`) when the default
  writer redoes and the top's parent is the tip again. Otherwise that redo is refused with
  today's error kind for the default writer, and its message names the steps now on top. A new op, checkout or fork by the default writer clears the kept stack.
  A stack with an unknown node is still dropped with today's warning. A lone writer's stack is
  stale only after an outside change (a `git pull`); then the open still warns, and its redo
  is refused as today's empty stack would be.

**Rejected: moving the writer to a side branch at T's parent (undo) or at T (redo) instead of
refusing.** It gives the writer a model without the other writer's later work. That is rarely
what "undo my step" means. The refusal costs nothing and the reply offers the fork.

---

## 6. All-or-nothing scripts on a shared mesh

### 6.1 When a mesh is shared

A script is all or nothing when any of these holds:

* the request sets `atomic: true` (a new optional `script.run` field, available to any client),
* the warm server has an attached writer other than the requester (its presence list,
  `warm.rs:732-736`), or it has served a request carrying a `writer` with a name other than
  the requester's since it started,
* the request carries a `writer` whose `seen` differs from its tip.

The warm server sets `atomic` on the request line when the second condition holds. It already
parses every line (`warm.rs:701-708`).

**The race in "attached".** A presence attaches only after its client's first call
(`warm.rs:605-630`), and a restarted server has none until each client calls again. So a typed
CLI script can run non-atomically beside an idle agent. Two things keep that safe:

* The agent's next request carries its `seen` and is checked against the half-applied
  result, which is just more changes in between. The agent is never misled.
* The half-applied state is visible only to the script's own author, who gets today's
  single-writer behaviour.

Hazard (d) is about the other writer, and the check covers it with or without atomicity.

A lone writer, cold or warm, keeps today's behaviour: the first ops stay applied (sm-protocol
`request.rs:241-249`, `sm-cli/DESIGN.md:67-69`). That keeps the cold-versus-warm oracle
unchanged: `warm_and_cold_calls_agree_on_every_command_*` (`tests/it/warm.rs:175-180`) runs
`bad.smesh`, a script that fails after one op. **Question 2** in the return asks whether the
user wants all-or-nothing always.

### 6.2 How

* `Session::mark()` records `(head, at, state, redo, refs, reflog length)` and starts
  recording which nodes are inserted new. `Session::rollback(mark)` restores all of these and
  removes the nodes that were new since the mark. They are leaves, unreferenced once the refs
  are restored.
* `Workspace::rollback` also drops them from `dirty` (`workspace.rs:129-130`).
* The warm server runs with autosave off and saves only after the request (S22), so nothing
  is on disk yet: a rollback is purely in memory.
* A `session.save()` statement inside an all-or-nothing script is deferred to the
  connection's save, with a note.
* **What a rollback does not undo:** files outside the timeline.
  * `session.export` and `session.stage` outputs.
  * The `model.export` query files the script host writes into the project
    (sm-server `host.rs:487`).
  * A persisted snapshot taken by `Workspace::commit` when `snapshot_every` is set
    (`workspace.rs:823-830`).

  The snapshot is keyed by node hash, so a snapshot of a removed node is never read (open
  reads only snapshots on HEAD's path, `workspace.rs:365-394`). The engine still skips
  `snapshot_now` while a mark is open and takes the snapshot after the save instead. Exports
  and query files are listed in the reply as "written by a run that was rolled back".
  On a conflict re-run, the second run writes the same literal paths again from S's state.

**The per-statement check.** With `seen != tip`, `changes(S, N)` is computed once at the start.
Before each op of the script, `uses(op, current state)` is checked against it. That suffices
because `reads` is self-certifying (section 2.5, point 5). Nothing is excluded: the script's
own new ids are not live in S or N, so they never meet `changes`. Before the first statement,
the **literal-id rule** of section 2.4 runs: a literal id in the counters' ambiguous range
conflicts at statement 0 (rows 25 and 27).

* At the first statement that conflicts, the server rolls back and runs the **whole script**
  again on S, as for a single command (section 4: detached at S, and `branch` at the end only
  if it succeeds). Its reply carries the script's normal result, plus `conflict.statement`,
  the `file:line` that conflicted.
* A script containing a query, or an op without `reads`, conflicts at that statement whenever
  anything moved (`Everything`).
* **Cost:** a script that conflicts late runs twice, the partial run at N and the full run at
  S. The worst case is twice the script's time. A literal-id pre-scan can move most conflicts
  to statement 0, before anything runs. It is an optimization only: the per-statement rule is
  what decides.

**Timeline statements inside the script** (undo, redo, branch, checkout) act on the writer's
swapped-in head, with the rules of sections 1.3 and 5, and are inside the mark. A failure or
conflict therefore restores refs, head and redo as well.

* After an explicit `checkout` or `branch` statement, later ops act where the script moved,
  as typed. The seen check guards the ops up to the first such statement.
* An undo that is refused (`undo-built-on`, `taken-back`) fails the script, which rolls back.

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
    pub live: BTreeSet<EntityId>,                              // must exist, same identity, this kind
    pub layers: BTreeMap<&'static str, LayerUse>,              // layer name -> rows used
}
pub struct LayerUse { pub ids: BTreeSet<EntityId>, pub global: bool, pub all: bool } // Default
trait TypedOp {
    /// What the op reads or writes in `state`. Not `Everything` only when covering,
    /// self-certifying and renaming-invariant (two-writers.md 2.1); default `Everything`.
    fn reads(&self, _state: &State) -> Uses { Uses::Everything }
}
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
pub struct IdRanges(BTreeMap<EntityKind, Vec<(u64, u64)>>);     // per kind, half-open serial runs, sorted
impl IdRanges { pub fn contains(&self, id: EntityId) -> bool; pub fn is_empty(&self) -> bool;
                pub fn ranges(&self) -> impl Iterator<Item = (EntityKind, u64, u64)> + '_ }
pub struct StateChanges { pub born: IdRanges, pub gone: IdRanges, pub reborn: IdRanges,
                          pub layers: BTreeMap<String, Option<RowChanges>> }       // #[non_exhaustive]
impl State {
    /// `ancestor`: the state at the common ancestor of `self` and `before` (only its counters
    /// are read). Pass `None` when one is an ancestor of the other: `reborn` is then empty.
    /// `None` for two diverged states counts every id live in both as reborn (safe, coarse).
    pub fn changes_since(&self, before: &State, ancestor: Option<&State>) -> StateChanges; // shared Arc or equal memo hash: skipped
    pub fn next_serial(&self, kind: EntityKind) -> u64;                                    // the `next` counter
}
impl StateChanges { pub fn is_empty(&self) -> bool;
                    pub fn meets(&self, uses: &Uses) -> Option<Vec<EntityId>> }  // Some(ids hit); Everything -> all

// session.rs
pub struct ReflogEntry { ..., #[serde(default, skip_serializing_if = "Option::is_none")] pub writer: Option<String> }
impl Session {
    pub fn set_writer(&mut self, w: Option<String>);                 // label for new reflog entries
    /// Park the shared HEAD inside the session and swap the writer in. `known`: a state for
    /// the writer's position (a seen pin), used when it matches. Refuses a second enter.
    pub fn enter(&mut self, head: Head, redo: Vec<Hash256>, known: Option<(Hash256, State)>, ctl: &Control<'_>) -> Result<(), TimelineError>;
    /// Put the parked HEAD back (kept current at every move of its branch); infallible (1.3).
    /// Returns the writer's head, position, state and redo stack. No-op when not entered.
    pub fn leave(&mut self) -> Option<(Head, Option<Hash256>, State, Vec<Hash256>)>;
    // While entered: a delete, rename or unattached reset of the parked branch -> HeadOnBranch.
    pub fn mark(&mut self) -> Mark;                                  // starts recording new nodes
    pub fn rollback(&mut self, m: Mark) -> Result<Vec<Hash256>, TimelineError>; // returns the removed nodes
}
pub struct Mark;                                                       // opaque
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
    pub changed: BTreeMap<String, Vec<IdRange>>, // layer -> ids, complete, as runs
    pub settings: Vec<String>,        // layers whose global rows changed
    pub born: Vec<IdRange>, pub gone: Vec<IdRange>, pub reborn: Vec<IdRange>, // complete, as runs
    pub unknown: Vec<String>,         // layers that cannot tell which rows
    pub listed: bool,                 // false: S not in memory on a read; then `seen` did not advance
}
pub struct IdRange { pub kind: EntityKind, pub first: u64, pub end: u64 } // serials first..end
pub struct MovedStep { pub node: Hash256, pub op: String, pub writer: Option<String> }
pub struct Conflict {
    pub uses: Vec<EntityId>,          // what the command uses that changed (capped)
    pub settings: Vec<String>, pub everything: bool,
    pub branch: Option<String>,       // None when the command failed on S (nothing kept)
    pub shared: String, pub at: Rev,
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
| `taken-back` | `{step, by: MovedStep}`: the writer's newest step on the line it saw is no longer on the branch |
| `nothing-of-yours` | the writer has no step of its own on this line to undo |
| `head-lost` | `{was, now, why}`: the writer's branch is gone (deleted, adopted); nothing ran |
| `seen-unknown` | the writer's `seen` is not in the timeline; nothing ran |
| `writer-unsupported` | the endpoint cannot act for a named writer |
| `bad-writer` | invalid name or head |
| `branch-in-use` | a named writer's delete, rename or reset of the branch the shared HEAD stands on |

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
unchanged. The stamp's own `Request::Status` call (`warm.rs:607`) is sent with the writer
context, so `session.position` is the writer's position, not the shared HEAD's.

A conflict is not an error: the command ran, on the side branch, so `isError` is false. The
text content leads with one line, so a model reading only text cannot miss it:

```
CONFLICT: the mesh changed since you last saw it, and this command uses what changed
(TopoVolume#2 is a different entity now: taken back and created again by user). It ran on the
mesh as you saw it and is saved on branch main.agent.1; main is untouched. You are now on
main.agent.1. Choose with the user: run it again on main (timeline_checkout rev=main, then
the same command), adopt this result (timeline_adopt branch=main.agent.1 into=main; main's
current work is kept as main.kept.1, and main is where the user works, so ask first), drop it
(timeline_checkout rev=main, then timeline_delete name=main.agent.1), or keep working here.
```

When the command failed on the mesh as the writer saw it, nothing is kept, and the error's
text leads with:

```
CONFLICT: the mesh changed since you last saw it, and this command uses what changed (...).
On the mesh as you saw it, it fails: <the op's error>. Nothing was changed; you are still on
main, and session.moved lists what changed. Look again before you retry.
```

The clean case gets a one-line `NOTE` before the JSON only when `moved` is present:

```
NOTE: the mesh changed since you last saw it: 2 steps by user (mesh.size on TopoVolume#7,
model.webcut_plane on TopoVolume#3), 1 taken back (mesh.size on TopoVolume#1). This command
does not use what changed and was applied on main. Ids you remember from before may now name
other entities: see session.moved (born, gone, reborn).
```

Refusals of a named writer's undo, as the error text of the tool:

```
undo-built-on: user built on top of your last step (mesh.run on TopoVolume#9): mesh.size on
TopoVolume#1. Nothing was changed. To remove your mesh and keep the user's step, use mesh_delete;
to continue without your step on a branch of your own, use timeline_branch at=7d0e22b1.

taken-back: your last step (mesh.size on TopoVolume#7) was already taken back by user. Nothing
was changed; session.moved lists the mesh as it is now.

head-lost: branch main.agent.1, where you stood, was adopted into main by user. Nothing ran;
you are now on main, at the same node. Send the command again.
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
* A typed command without `--seen` is never refused or diverted by this design. Its exit codes
  are today's.

### 7.4 Who does what

**ENGINE** (`sm-op-api`, `sm-engine`, `sm-protocol`), first:

* **`sm-op-api`:**
  * everything in 7.1, with unit tests for:
    * `changes_since`: born, gone and reborn as ranges, a million-cell `next` jump as one
      range, and reborn after undo-then-create;
    * `meets`;
    * `enter`/`leave`: no reflog entry; the shared HEAD restored after the writer advanced
      the shared branch; and after an apply on the shared branch followed by a checkout
      elsewhere, in one entered span;
    * `mark`/`rollback`: refs, head, redo and reflog restored, new nodes removed, nodes that
      existed before kept;
    * `common_ancestor`;
  * `Batch::reads`.
* **`sm-protocol`:** everything in 7.2, with round-trip tests, and `handle` routing to
  `call_as` only when `writer` is present (a golden test that an envelope without `writer`
  serializes and dispatches exactly as before).
* **`sm-engine`:** the writer turn on `Workspace`:
  * `enter_writer(&WriterContext) -> Turn` and `leave_writer(Turn) -> WriterReply`. Turn
    holds S, the lazily computed `changes(S, N)` and the `moved` report.
  * The seen pins (section 2.3), and the `listed` rule for advancing `seen` (section 1.2).
  * `admit(&mut Turn, &OpRecord) -> Admit` (`Clean` or `Conflict { uses }`), and the
    renumber-collision rule for script statements (section 2.4).
  * `divert(&mut Turn)`: mark, detached at S, apply, `branch(name)` on success, rollback on
    failure (section 4).
  * `undo_as` / `redo_as`, with the undo target chosen on the line the writer saw (section 5).
  * `adopt(branch, into)`; `branch-in-use` and `head-lost`.
  * `mark` / `rollback`, keeping `dirty` in step and holding back `snapshot_now` while a mark
    is open.
  * The stale default redo stack kept at open (section 5.4).
  * The journal walk's per-ref position and inserted checkouts (section 4).
  * The two-writer property test of section 2.5, and the single-writer test (an
    `enter`/`leave` round trip with the writer equal to the shared HEAD changes no file and no
    reply).

**OPS** (needed for section 3's numbers; touches `sm-layer-api`, which is frozen, so the
orchestrator applies it or authorizes it under F6 item 2, plus `sm-mesher`, `sm-model`,
`sm-boolean`, `sm-fem`). It runs in parallel with CLIENT once ENGINE has landed the hooks, and
it merges before CLIENT:

* `LayerType::changes` for `intent` (per-entity rows and the global `max_cells` and default
  size), `mesh` (per entry by `Arc` identity, then content; anchors are the mesh id and every
  id in its selection and their closures), `fem`, and `model` (per cell through the
  canonical-visit words, with a pointer-equality shortcut on `topo` and `model`; a cell whose
  coboundary changed counts as changed, which `mesh.run`'s self-certification needs; `next_op`
  ignored). The `model` hook is the largest piece. Until it lands, `model` says `Unknown`.
  Every hook ignores counters and command sequence numbers (section 2.1).
* `reads` on the ops in the table of 2.2.
* The per-op conformance property test, including self-certification and the counter bump.
* A grep audit of the meshers and schemes for any seed, hash or tie-break taken from an
  allocated serial or a counter (renaming invariance). An op that has one keeps
  `Everything` until it is fixed.

**CLIENT** (`sm-server`, `sm-cli`, `sm-mcp`, `sm-py`), after ENGINE; it merges after OPS:

* **`sm-server`:**
  * `Endpoint::call_as`. Per request: `enter_writer`; for apply, `admit`, and on a conflict
    `divert` and apply; for `script.run`, mark, run with `admit` before each op in the host's
    `apply` (`host.rs:444-450`), and on a conflict roll back, divert and run again; on a
    failure with `atomic`, roll back; for undo and redo, `undo_as` / `redo_as`;
    `leave_writer`.
  * Dispatch of `timeline.adopt` and `timeline.delete`.
  * Deferral of `session.save()` inside an atomic script.
* **`sm-cli`:**
  * The warm `Session` keeps `{name, head, seen, redo}`, sends it (also on the stamp's
    `Status` call), merges `moved` and `conflict` into the stamp, and writes the leading
    CONFLICT or NOTE line.
  * It persists the context in `.cache/writers/<name>.json` after each reply whose save
    succeeded, keeps the previous context when the save fails, and reads the file back when
    granted the name.
  * It always sends `seen`. It merges after OPS (section 3, "Coarse until the hooks
    exist").
  * The presence `attach` asks for and gets a name (`user` and `viewer` reserved).
  * The warm server sets `atomic` when another writer is attached, or one with another name
    has been served since it started (section 6.1).
  * `Remote::call_as` forwards `writer` both ways.
  * `--seen`, exit code 3, `smesh adopt <branch> --into <b>`, `smesh branch --delete <name>`,
    and the human texts of 7.3.
* **`sm-lang` and the `sm-server` host:** the bound-or-literal flag on entity values and the
  literal-id rule at statement 0 (section 2.4). `sm-lang` is a crate outside the three named
  tasks, so the orchestrator assigns it to CLIENT.
  * `tests/it/warm.rs` gains the four hazards (a) to (d) as tests, each with the outcome of
    this design, plus rows 23, 25 and 26 of section 3 and an MCP restart between two calls.
    The existing single-writer oracle rows (`warm_and_cold_calls_agree_on_every_command_*`)
    must not move.
* **`sm-mcp`:** the fixed tools `timeline_adopt` and `timeline_delete` (no other tool schema
  changes; the context is invisible to tools), and golden transcripts for them.
* **`sm-py`:** no change in W6-8. Its in-process `Host` is a single writer. If it later
  attaches to the warm server, it sends the same `writer` field.

---

## 8. Attacks tried

Each line is a sequence by two writers, A (an agent) and B (the user at the CLI or another
agent), what the first draft of this design did, and what the design does now. "Fixed"
means that this document changed because of the attack.

**Acting on an entity other than the one the writer saw**

1. **Reuse through a use that reads no row (hazard (a) itself).** A creates brick V2. B undoes
   it and creates a sphere, which is V2 again. A sends `mesh.size V2`.
   * First draft: V2 is live in both S and N, so it is neither born nor gone. `mesh.size`
     without `auto` uses only `live {V2}` and the intent row of V2, which neither side has.
     The model row differs, but `mesh.size` does not use it. **Applied to the sphere**, while
     the table claimed a conflict.
   * Fixed: `reborn` comes from the entity table, because the serial is at or above the
     common ancestor's `next` (section 2.1). Any id in a command's params or `live` set that
     is in `reborn` conflicts (row 18, property assertion 4).
2. **Reuse after a server restart, through a read.** The server idles out. B reuses V2. A
   reads `session_status`.
   * First draft: the read replied with `listed: false` (S not in memory) and still moved
     `seen` to the tip, so A's next `mesh.size V2` was not checked at all.
   * Fixed: `seen` advances only through a listed `moved` (section 1.2). The read leaves it
     where it was, and A's next changing command pays one replay of S and is checked.
3. **Lists capped at 50.** B's webcut changes 300 faces. A's clean command gets
   `moved.changed` truncated, and its `seen` advances past ids it was never told about.
   * Fixed: every list is complete, as per-kind serial runs (`IdRange`). A million new cells
     is one run.
4. **A literal id in a script, after a renumber.** B undid A's brick V10. A's script runs
   `b = model.create_brick(..)` and then `mesh.size(10)`, meaning the old V10.
   * First draft: the new brick is V10 at N. The id was excluded from the check as
     "script-created", so the size landed on the new brick.
   * Fixed: a literal id in the counters' ambiguous range conflicts at statement 0 (row 25).
     There is no exclusion any more.
   * The critic's first fix, "a statement that allocates below S's `next` conflicts", missed
     the mirror case. B created a brick, so the script's bricks number one higher at N, and
     `mesh.size(11)`, meant for its second brick, lands on its first. The literal-id rule
     covers both directions (row 27).
5. **A neighbour removed, a script checking only at N.** B deletes V8, a face neighbour of V9.
   A's script runs `mesh.run V9` as statement 2.
   * First draft: `uses` at N no longer contains V8, and a script statement is checked at N
     only, so the guard difference went unseen.
   * Fixed: `reads` must be self-certifying, and the coboundary of F89 is part of what
     `mesh.run` uses (rows 24, section 2.5 point 5). The conformance test checks the
     obligation.
6. **A seed taken from a serial.** If a mesher seeded its randomness or broke ties from
   `alloc0` or a mesh id, `mesh.run V9` at N would differ from S by more than renaming.
   * Survived only by making it a rule: renaming invariance is an obligation of a
     non-`Everything` `reads`, the conformance test bumps every counter, and OPS audits the
     meshers. The tie-breaks seen in `sm-scheme-tet` sort by geometry, not serials.
7. **Sub-quantum change.** B sets a size 1e-12 away from the old one. The layer hash is
   equal, so the layer is skipped.
   * Survived: equality is the system's own notion of the same state, the quantized hash
     that replay checks (section 2.1). A command whose result differs only below the
     quantum is the same node result on replay.

**Losing work**

8. **A diverted command that fails on S.** B creates V10. A, with `seen` from before, sends
   `mesh.size V10` (V10 does not exist in A's view).
   * First draft: `create_branch_at` at S, then the apply fails. That left an empty side
     branch, moved A onto it, and the journal later marked itself incomplete on the cleanup.
   * Fixed: divert runs under a mark, detached at S, and creates the branch only on success
     (section 4). The failure leaves nothing.
9. **Undo after the other writer undid A's newest step.** A made T1 then T2. B typed
   `smesh undo`, which took back T2. A sends `timeline_undo`.
   * First draft: the walk started at the tip, found T1 and undid it. A lost a step it never
     asked to undo.
   * Fixed: the walk starts at A's `seen`, so it finds T2, which is no longer on the branch:
     `taken-back` (row 23).
10. **The default writer's redo across a restart.** B undoes U. A appends. The server idles
    out and reopens. B types `smesh redo` after A undoes its append.
    * First draft: the open dropped B's stack as stale (`workspace.rs:404-406`), so the
      redo was lost: hazard (c) by way of the restart.
    * Fixed: a stale but valid stack is kept outside the `Session` and used once it fits
      again (section 5.4).
11. **An MCP restart.** A's MCP process restarts mid-conversation. The agent still remembers
    V2 as its brick.
    * First draft: the context lived only in memory. The new process sent no `seen`, so the
      next command was not checked, and A's redo stack was lost, which today's
      `.cache/redo.json` keeps.
    * Narrowed: the client persists its context in `.cache/writers/<name>.json` (section
      1.2). That holds when the name is stable, which `SMESH_WRITER` guarantees. Two clients
      sharing the default name can swap files after a restart, so a suffixed default name
      reads no file and warns (question 6).
12. **A failed save.** A applies an op. The connection's `session.save` fails, and the server
    drops its workspace (`warm.rs:1039-1045`).
    * First draft: the client kept the reply's `seen`, a node that is now gone.
    * Fixed: the client keeps its previous context on a failed save. A `seen` the server
      does not know is refused with `seen-unknown` (section 1.2).
13. **Adopt from the side branch.** A conflicted, stands on `main.agent.1`, and adopts it.
    * First draft: `delete_branch(main.agent.1)` failed with `HeadOnBranch`
      (`session.rs:607-610`), because A stood on it.
    * Fixed: adopt checks out `into` before deleting (section 4).
14. **A late conflict in a long script.** The script's statement 1 is a 10-minute
    `mesh.run`; statement 5 conflicts.
    * Survived with a cost: rollback, then the whole script runs again on S, so twice the
      time at worst. A literal-id pre-scan moves most conflicts to statement 0 (section 6.2).
    * No work is lost.

**Moving the other writer**

15. **Fork (hazard (b)).** B forks; A's next op.
    * Survived: A's head travels with A, and the swap restores B's (row 17).
16. **Rename or delete of the branch the shared HEAD stands on, by a named writer.** While B
    is parked, `Session::delete_branch` checks only the swapped-in head (`session.rs:608`).
    A rename would leave the parked head on a name that no longer exists, and the user's
    next typed op would start an unborn branch from the empty state.
    * Fixed: `branch-in-use` (section 1.3). No protocol method renames today, but the rule
      also covers future ones.
17. **A's branch deleted under it.** B deletes `main.agent.1` while A stands on it. A's next
    `mesh.size V3`.
    * First draft: A was put on the shared HEAD and the command ran there, on a branch A did
      not choose.
    * Fixed: `head-lost`, nothing runs, and A is told where it now stands (section 1.4,
      row 26).
18. **Non-fast-forward adopt into `main` by the agent.** B, at the CLI, sends no `seen`.
    * Survived by design: by F15 item 1, a typed command acts on `main` as it is now. The
      old tip is kept as `main.kept.<n>`, and the CONFLICT text tells the agent to ask the
      user first. Question 5 asks whether the engine should refuse it instead.

**Disk and memory differing**

19. **Rollback leaving files.** An atomic script exports, writes a `model.export` query
    file, and passes a snapshot depth, then fails.
    * Survived, with explicit rules: the snapshot is held back while a mark is open, and
      exports and query files are listed in the reply as written by a rolled-back run
      (section 6.2). Nothing in the timeline, refs or `.cache/HEAD` differs.
20. **`leave` failing, or restoring a wrong state.** The first draft re-resolved the shared
    HEAD in `leave` with a possible replay, so an error there would have left the parked
    head unrestored.
    * The critic's first fix assumed one step per request: "if the tip moved, the writer
      stands at it". A script that applies on `main` and then checks out another branch
      breaks that assumption. `leave` would have given the shared HEAD the other branch's
      state, and the user's next commit would have recorded a wrong check.
    * Fixed: `Parked` lives in the `Session` and is refreshed at each move of the parked
      branch, when the writer stands at the new tip. `leave` only puts it back (section 1.3).
21. **A stamp from the wrong head.** The MCP stamp came from a separate `Status` call
    without the writer (`warm.rs:605-610`), so a writer on a side branch was shown `main`'s
    position.
    * Fixed: the stamp's call carries the writer context.
22. **Ownership tie.** With `--fixed-time`, A and B apply the same op on the same parent:
    one node, two `apply` entries (`timeline.rs:314-324`).
    * Fixed: the newest entry owns the node (section 5.1).

**Everyday pairs and cost**

23. **Everyday pairs.** Section 3 walks 26 sequences. Of the 16 everyday editing pairs, 9 land
    and 7 conflict. Each conflict either changes the result or overwrites the other writer's
    setting.
    * One row moved: row 7 (two meshes on far corners). With the mesh layer used over the
      whole star, it conflicted through an edge shared with a diagonal volume. `mesh.run`
      reads meshes only through its guards, so its `mesh` use is the entries meeting the
      targets' closure, and row 7 now lands.
    * Before OPS lands, every moved pair would conflict. So CLIENT merges after OPS, and
      never ships with `seen` off (section 3).
24. **A million cells.** B's `mesh.run` makes 1e6 cells; A's next `mesh.size V9`.
    * The entity diff is one range per kind. The mesh layer compares entries by `Arc`, and
      the intent and model layers are untouched (shared `Arc`).
    * S is A's seen pin, which shares every layer except the mesh layer and holds the
      pre-run mesh layer, not a copy of the new one.
    * The check costs microseconds to milliseconds and no replay.
    * After a server restart, S costs one replay from the nearest persisted snapshot. That
      is paid only by A's next changing command.

**A single writer**

25. **A lone writer sees no change.** Checked for:
    * replies (no `moved` and no `conflict` ever, since `seen` equals the tip);
    * exit codes (a typed command without `--seen` is never diverted);
    * node hashes (no `Meta` change);
    * the journal (the swap writes no reflog entry);
    * the cold-versus-warm oracle (scripts stay partial when not shared);
    * redo across restarts (the writer file).

    What differs is only in gitignored `.cache` files, listed in section 1.6, and one effect
    visible to a second client: after a lone agent's fork, a typed command acts on the
    branch the user was on (F15 item 5).

**Code claims checked**

26. **Every file:line in this document was opened.** Corrected:
    * `MeshInput::new` is at `mesh_ops.rs:569`;
    * the undo keeps the undone tip in the recent cache, not the parent, so `reborn`'s
      ancestor comes from the next commit (`session.rs:401-404`);
    * `delete_branch` is at `workspace.rs:963-967`;
    * the hello identity is `sm-cli/DESIGN.md:195-205`;
    * the failed-script save rule is `sm-cli/DESIGN.md:67-69`;
    * `request.rs` is sm-protocol's, `script.rs` is sm-engine's, `layer.rs` is sm-op-api's;
    * the cold-versus-warm oracle is `warm_and_cold_calls_agree_on_every_command_*` at
      `tests/it/warm.rs:175-180` (its `bad.smesh` fails after one op).

    `PROTOCOL_VERSION` is 0 at sm-protocol `lib.rs:39`. `Check.layers` holds per-layer
    quantized hashes per node (`timeline.rs:87-91`). They tell which layers differ without
    any state, but not identity or rows, so S is still needed.
