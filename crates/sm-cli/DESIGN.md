# sm-cli: the `smesh` binary

**Positioning.** `smesh` is similar to the Cubit/Trelis journal-driven batch mode (`cubit -batch
script.jou`) and to `git`'s verbs over a content-addressed history: one binary, scripts as the primary
input, every command scriptable. It differs in that it is a thin *client of a wire protocol* rather
than a front end linked to the modeling kernel: each subcommand is exactly one `sm_protocol::Request`
against a `dyn Endpoint`, and the same endpoint serves the MCP loop (`smesh mcp`) and JSON-RPC lines
(`smesh serve`). That gives one artifact in which the CLI, MCP and script paths can be checked against
each other (plan §4: equal state hashes), and a CLI with no modeling, meshing or workspace logic of
its own to get wrong.

## Layering

```
main.rs            wires stdin/stdout/stderr and `connect_standard` into `run`
lib.rs  run()      parse (clap) -> Settings -> connect -> [session.open] -> dispatch -> [session.save]
args.rs            the clap grammar (doc comments are the --help text)
render.rs          human output, `--json` output, error rendering
help.rs            `smesh help [op]` over the catalog
```

`run(args, connect, io)` takes the endpoint *factory* and the three streams as parameters, so tests
drive it with a recording fake endpoint, and the binary passes `connect_standard`
(`sm_server::standard()` + `--author` + `--fixed-time`, wrapped in `Server::new`, i.e. in memory).
`-p dir` is `session.open`, not a different constructor, so the CLI does not build a `Workspace`. One
F13 exception, through `sm-engine`'s public API: `history` / `new --history` edit the closed project's
setting. (`session.script` is answered by `sm-server` itself, F14 item 4, so every client gets it.)

## Commands

| Command | Request(s) |
|---|---|
| `new <dir> [--history path\|process]` | `session.open{create}`, `timeline.status`, `session.save`; with `--history process` the setting is then written to the closed project (`sm_engine::set_project_history`), recorded as the journal's first entry |
| `run <script> [--print-hash]` | `script.run{text, path, includes}`. The script's header line `// project setting: validity "flat\|sound"` (every export writes it, `flat` too) is applied to the project first, so the replay judges as its source did; a project `run` creates starts with it; a script that fails puts the project's validity back and says so on stderr (`note: the run failed; validity put back to <prev>`, or `warning: the run failed and validity could not be put back to <prev>: <error>`); a script with no such line (by hand) leaves the setting as it is; so does a line that names a value other than `flat\|sound` (`bogus`, `Sound`), with a stderr note; a value without quotes counts as no such line, without a note |
| `script [--view path\|journal] [--branch b] [--check none\|tips\|every] [--verify] [-o file]` | `session.script{view, branch, check, verify}` (answered by `sm-server`) |
| `history [path\|process]` | no request: reads or sets `history` in `project.toml` of the closed project (a warm server is retired first), `sm_engine::{project_history, set_project_history}` |
| `apply <op> <json\|->` | `apply{op, params, version?}` |
| `query <name> [json\|-] [--at rev]` | `query{name, input, at?}` |
| `log [-n N] [--from hash]` | `timeline.status` + `timeline.log` (one combined JSON object) |
| `status` | `timeline.status` |
| `hash [--at rev] [--layers]` | `session.hash{at?}` |
| `checkout <rev>` / `fork <name> [--at hash]` / `undo` / `redo` | `timeline.checkout` / `.branch` / `.undo` / `.redo` |
| `adopt <branch> --into <b>` / `branch --delete <name>` | `timeline.adopt` / `timeline.delete` (see "Working together on one mesh") |
| `export <file> [--mesh id] [--format f] [--provenance] [--source mesh\|model] [--regions lattice,ring,sector]` | `session.export` (`--regions` is sugar for `options.regions.split`) |
| `import-openmc <geometry.xml> [--materials f] [--overlap error\|first-wins\|report] [--max-cells n] [--no-reuse-lattices] [--align-seams]` | stages the files, then `apply{model.import_openmc}`; `--align-seams` sets `options.align_seams` (opt-in, omitted when unset); diagnostics print on stderr, exit 1 on `csg.overlap` |
| `stage <file>` | `script.run{"session.stage(<abs path>)"}` (the protocol has no stage method); prints the event's `{sha256, bytes}` |
| `validate [--mesh id] [--criterion flat\|sound]` | `query{mesh.validate, {mesh?, criterion?}}` (default: the project's `validity` setting); exit 1 when `valid` is false (the report is still printed); the text line ends `; criterion <name>, <n> information` |
| `quality [--mesh id] [--profile p] [--worst n]` | `query{mesh.quality, {mesh?, profile?, worst_n?}}` |
| `serve [--stdio]` | loop of `Endpoint::handle_text`, one reply line per request line |
| `serve --ws addr` | HTTP (viewer assets) plus WebSocket JSON-RPC on `addr` (default `ws` feature). A browser `Origin` must match the served address, else 403; at most 64 live connections (`MAX_LIVE_CONNECTIONS`), else 503 |
| `mcp` | `sm_mcp::run_stdio` |
| `warm stop`, `warm status` | no request: stop (retire) or report the warm per-project server; `warm serve` is the server itself (hidden) |
| `help [op]` | `catalog` |

Under a project (`-p`, or one discovered by walking up to a `project.toml`) the session is opened
first, and `session.save` follows every command that can change it (`new`, `run`, `apply`,
`checkout`, `fork`, `undo`, `redo`, `serve`, `mcp`). A read-only command sends no `session.save` of
its own, with one exception: under `batch_saves` (every project command but `serve` and `mcp`) it
saves right after `session.open` when the open reports `dirty: true`, because the repairs an open
makes (a missing `.cache/HEAD`, rebaselined nodes, a dropped redo stack) are not on disk until a
save; a clean project is never written by a read-only command. `--memory` forces
an in-memory session; `-p` and `--memory` conflict.

### One save per command (S22)

Every project command except `serve` and `mcp` runs with `Settings::batch_saves`: the builder has
autosave off, so the ops of a script are recorded in memory and written by the single
`session.save` that ends the command (`Workspace::save`, with `Durability::Full`). The save is also
sent when the command fails, so the ops that succeeded before the failing one are kept, as they were
with per-op saves; the command's own error is the one reported. Durability is promised at these
points only: the end of a command (success or failure), a `session.save()` statement in a script,
`session.open` switching project, the repairs `open` leaves undone under batched saves (when the open
reply says `dirty`, as for a project cloned without `.cache`, the command sends one `session.save`
right after the open, so even a read-only command leaves the project as the autosaving `serve`
path does), and the end of a `serve` or `mcp` request (those two keep a save
after every op, since a client of a long-lived session expects each reply to be durable). A process
killed in the middle of a script leaves the project exactly as it was before the command (nothing is
written until the save), and a crash inside the save leaves the old or the new tip, never a state in
between (`tests/crash.rs`, `crash_during_the_one_save_of_a_batch_*`). What is lost compared with
per-op saves: the progress of a script that is killed before it finishes.

Revisions (`checkout`, `hash --at`, `query --at`): `empty`, a 64-digit lowercase hex node hash, or a
branch name. A branch literally named `empty` or spelled as 64 hex digits cannot be addressed by name.

Export paths are passed to the server unchanged. The rule (plan T10) is: relative paths resolve
against the project root under `-p`, otherwise against the working directory; absolute paths are
used as is. The format comes from `--format` (`smsh|vtu|exodus|openfoam`) or the `.smsh`/`.vtu`/`.exo` extension (`openfoam` writes a directory and always needs `--format`); anything else is a usage
error before any request is sent.

`run` scans the script for `include "path"` lines and sends the files (read next to the script,
nested up to the language's depth of 16) in `script.run.includes`, so in-memory runs resolve includes;
a project run also finds them in the project directory. Unreadable includes are left for the server to
report with the language's own diagnostic.

## Two modes of use, and getting from one to the other (F13)

`smesh` is used two ways. **Scripted (cold):** `smesh run build.smesh -p proj` takes a script in and
gives the result out, every time. **Interactive (warm):** `smesh --warm -p proj ...` (or `serve`,
or `mcp` on the warm server) keeps one live session; you look, ask, undo, fork, try. A good
interactive session bootstraps a scripted one, so the session returns its script:

```
smesh -p proj script                       # the lean script: the ops from the root to the tip
smesh -p proj script --branch alt          # ... to the tip of another branch
smesh -p proj script --view journal -o process.smesh   # everything that happened, in order
smesh -p other run process.smesh --author it --fixed-time 2026-12-01T00:00:00Z
```

* `--view path` (default) is the clean way from the start to the result: undone and abandoned
  work is left out. `--view journal` is the full process: every op as applied, and undo, redo,
  checkout and branch as statements, so a replay reproduces the same timeline nodes, refs and tip
  (pass the source's `--author` and `--fixed-time`: node hashes cover them; the header says
  which). The path view of a project rebuilt from a journal is the path view of the source, so a
  journal can always be reduced to the lean script.
* Staged inputs (a STEP file, an OpenMC deck) are named in the script by relative path and
  content hash: it opens with `session.stage("inputs/<sha256>.stp")` and an assert on the hash.
  Copy the project's `inputs/` into the new project; a missing or changed input is an error
  before the first op, never a different result.
* `--verify` replays the script in a scratch session first and exits 1 unless the states agree.
* **What the project keeps of the process** is a setting, `history` in `project.toml`: `path`
  (default; usually only the outcome matters) or `process` (recording the process is a deliberate
  choice: every undo, redo, checkout and branch is kept in `timeline/journal/`, committed with the
  project). Set it with `smesh new --history process` or later with `smesh history process`
  (`smesh history` prints it); the switch is itself recorded. On a `path` project the journal view
  works from this checkout's log while it covers the whole process, else it says that the process
  was not recorded (error `process-not-recorded`).

`session.script` is a protocol method (`sm-protocol`) that `sm-server` answers from
`Workspace::export_script` (read-only), so the in-process server, the warm server, the MCP private
session and the Python `Host` all have it. This crate holds no wrapper for it.

## Output and exit codes

| Code | Meaning |
|---|---|
| 0 | success (including `--help`/`--version`) |
| 1 | an op, script or server error (`RpcError`), a malformed reply, or I/O on a project |
| 2 | usage: bad flags (clap), unreadable script, malformed JSON argument, bad hash/rev/format, bad `--fixed-time`, unknown name for `help` |
| 3 | only with `--seen`: the command succeeded, on the mesh it had seen, and is saved on a side branch (a conflict) |

Human mode prints results on stdout and errors as `error[kind]: message` (plus the error's `data`
pretty-printed) on stderr. `--json` prints the server's result value verbatim as one compact line;
a failure prints `{"error": {code, kind, message, data?}}` on stdout with the same exit code. Usage
errors found by clap itself are the same object on stdout when `--json` appears among the arguments,
and text on stderr otherwise. The exceptions to "verbatim" are `log --json`, which
is `{head, position, branches, nodes}` because `timeline.log` returns nodes only, `help --json`
(catalog, or one entry plus `"kind": "op"|"query"`) and `query` (pretty JSON in human mode).

`--print-hash` prints the script's output, then the 64-hex state hash as the last stdout line.

## Warm per-project server (S21)

Every cold call replays the stored script, and a replay re-runs `mesh.run`: 1.2 to 1.7 s on the
mini hex project, 21 to 30 CPU s on the tet 2x2 project, for any command that needs state. A warm
server keeps the replayed `Workspace` in a process and turns later calls into one round trip. The
whole mechanism lives in `sm-cli` (`src/warm.rs`); no contract crate changes, and the server is
the same `Endpoint` that a cold call builds in process (`connect_standard`), so a warm result is
the cold result by construction. The cold path stays: it is the default, the fallback, and the
oracle of `tests/it/warm.rs`.

**Opt in.** `--warm` (or `SMESH_WARM=1`) lets a command start a server for its project. Without it
a command still *uses* a live server of its project (the project lock is held by that server, so
a cold call could not open the project anyway) but never starts one. Unix only (a Unix domain
socket); elsewhere every call is cold. The default is off because a background process that
outlives the command and holds the project lock is a user-visible behaviour change; the user
decides when it becomes the default.

**Which mode (F13).** Interactive entry points are warm by nature: `mcp` and `serve` (stdio,
WebSocket, the viewer) on an existing project attach to its warm server, starting it on demand,
whether or not `--warm` is given (`SMESH_WARM=0` keeps a private in-process session; so does a call
without a project, `--memory`, or a platform without Unix sockets). One-shot commands (`run <script>`,
`apply`, `status`, ...) stay cold unless `--warm` or `SMESH_WARM=1`; they still use a live server
of the project, since it holds the project lock. See "MCP and the viewer on the warm server" below.

**Which commands.** `status`, `log`, `hash`, `query`, `export`, `validate`, `quality`, `checkout`,
`fork`, `undo`, `redo`, `apply`, `import-openmc`, `stage`, `record`, `script` and `run` on a project that already
exists (`project.toml` present). `new`, `run` that would create the project, `help` and `--memory`
are cold; `serve` and `mcp` are the per-call sessions described below. Metadata commands still replay (survey item S24 needs a ruling and
is not done here).

**Where.** One directory per user, `<temp dir>/smesh-warm-<n>/`, or the same under `/tmp` when the socket
path would not fit in `sun_path` (see below) (mode 0700; refused unless the directory is owned by the caller), and per project `<key>.sock` and `<key>.lock` with `key` the
first 16 hex digits of the SHA-256 of the canonical project path. The socket is not under the project
because `sun_path` holds about 104 bytes and project paths are longer; when even this path is too
long, or the bind fails, the call is cold.

**Who is the server.** `smesh -p <dir> warm serve` (hidden from `--help`; `warm stop` and `warm status` are the user's), started by the
client with `Stdio::null()` on all three streams, its own process group (it survives Ctrl-C of the
client) and the project root as working directory. It first takes an exclusive lock on `<key>.lock`
and keeps it for its life: that lock is the election (two racing clients start two servers, the
loser fails the lock and exits without touching the socket) and the liveness test (a lock that can
be taken means no live server, whatever files are left; a kill -9 leaves a stale socket and a free
lock, and the next client removes the socket and starts again). It then binds the socket and only
then opens the project, so a client that connects while the replay runs simply waits for its reply.

**Protocol.** Newline-delimited JSON, one connection per CLI command. The first line is a private
`{"smesh-warm":1,"op":"hello","identity":"<sha256>"}`; the reply is `{"ok":true}` or
`{"ok":false}`. After that the lines are the JSON-RPC envelopes of `sm-protocol`, answered by the
server's `Endpoint::handle_text`; the client side is an `Endpoint` that wraps `Request` in an
`Envelope`, so `run()` is unchanged. The identity is the hash of: the canonical project root, `--author`,
`--fixed-time`, the version line, and the path, size and mtime of the binary (a rebuilt binary is a
different identity). Mismatch: the client sends `{"op":"retire"}`, the server answers, drops its
workspace and exits, the client waits for the lock to be free (up to 30 s) and starts afresh or goes
cold. **Exception: clients are attached.** A call with another `--author` or `--fixed-time` does not
retire a server that others are attached to: the author and the clock are part of what the shared
mesh's nodes are made of, so the call cannot be served beside them, and retiring would take the live mesh
from under the writers. The server answers `{"ok":false,"attached":[names]}`, stays up, and the call
fails (exit 1, nothing ran) naming who is attached; the way forward is the same options, or `smesh warm
stop` once they are done. A retire is also what `smesh warm stop` sends, and what every cold command that opens the
project (including `serve` and `mcp`) sends first when a socket exists, so the project is never
locked by a server that the caller did not know about.

**Concurrency.** The serving thread serves one connection (a whole CLI command: `session.open`,
the request, `session.save`) at a time; other clients queue. Two concurrent mutating commands
therefore run one after the other, never interleaved. Every connection is accepted and first
answered on a thread of its own (F12 item 5): `ping` (`smesh warm status`) is answered at once, from
the server's activity record, and a `hello` that has to queue is answered with beats (below).

**Changes on disk.** Before serving a connection the server fingerprints the files that make up the
project: `project.toml`, every `timeline/refs/` file (name and bytes), the file names of
`timeline/ops/`, and `.cache/HEAD` and `.cache/redo.json`. A fingerprint that differs from the one
taken when the workspace was opened, or right after the server's own last save, in both cases
before the client has its reply and never at the end of a connection (the client may already be
gone, and a change on disk in that window must not become the baseline), as after a `git pull`,
an edit or another tool, makes the server
drop its workspace and reopen from disk: the cost of a cold call, never a stale answer. An edited
node file of an unchanged name is not seen (nodes are content addressed; the reopen of a cold
call would reject it, a warm one keeps its replayed copy until the next change).

**What a crash or a kill leaves.** The server runs with autosave off like every project command
(S22), so memory is ahead of disk only between the start of a mutating request and the `session.save` that the
client sends after it (also after a failed command). A connection that ends while a state-changing
request has not been followed by a successful save (the client was killed, the save failed) makes
the server drop its workspace: the next command reopens the project as it is on disk, which is the
state a killed cold command would have left. A server that is killed leaves a project that opens
(the crash sweeps of S22 apply) and a stale socket that the next client removes.

**When it exits.** After 600 s without a connection (`SMESH_WARM_IDLE_SECS`) **and with no client
attached** (an attached MCP or viewer keeps it up; the clock starts when the last one leaves), when
`project.toml` disappears, when its socket file is removed, and on `retire`. It holds the replayed state for that
time (the tet 2x2 project measured 343 to 347 MB RSS); `smesh warm stop` ends it at once.

**Liveness (every wait outside a request is bounded).** The server serves one connection at a time, so a client that
stalls (suspended, or blocked writing its own full stdout) would hold every later call. After the
hello the server therefore reads and writes with a timeout (`SMESH_WARM_READ_SECS`, default 30 s;
time spent inside a request does not count). A timeout ends the connection like a hang-up, so the
unsaved rule above covers the workspace: work not followed by a save is discarded and the next call
reopens from disk. A server that is **busy with a command is waited for** (F12 item 5): a queued
`hello` or `retire` gets a beat every 250 ms, `{"wait":{"state","op","client","elapsed_ms","pid"}}`, and
the client waits without bound for as long as the beats say `state: running` (a request, or the replay of
the project, in progress; encoding and sending a big reply count as running). The waiting user sees on
stderr, at the first beat and then every 10 s, `smesh: the warm server pid N is busy (cli: running
script.run for 12 s); waiting for it`. The bound `SMESH_WARM_WAIT_SECS` (default 60 s) applies to a
server that does **not** answer (no beat and no reply within it: stopped, or wedged) and to one that is
`held` by a client between its requests (a client that stalls; the server drops it after
`SMESH_WARM_READ_SECS`): the call then fails with `project busy: warm server pid N` (the pid is
read from the lock file) and exit 1. It does not fall back to cold: the live server holds the project
lock, so a cold open could only fail with `Locked`, and breaking the lock would let two writers
touch one project. A waiting call is cancelled with Ctrl-C: it only closes its socket, the
server notices at the next beat (or when it takes the connection up) and goes on, and nothing of the
cancelled call has been applied (it had not sent its request). A server that died closes its socket: the client reports "the server closed the
connection" (a request that may have changed the project is never re-run, see the retry rule), and a
dead server's stale socket and free lock make the next call start a new one. Input that the client
itself waits for (`apply <op> -`, `query <name> -`: stdin) is read before the client connects, so a
slow producer never counts against the server's read bound.
Inside a request the client waits without a bound for the reply, since a request may take minutes;
only a dead server, which closes its socket, ends that wait (a server stopped with SIGSTOP in the
middle of a request still hangs its client; the call that is only queued does not, see above). A read-only command that prints between requests with
its stdout in a slow pager for more than `SMESH_WARM_READ_SECS` has its connection dropped and ends
with "the server closed the connection" after partial output; this is safe, since it is read-only
and nothing is re-run.

**Retry rule.** A client falls back to cold only before it has written a request that can change the
project; once such a request is written a dead connection is an error, never a re-run.

**Not done.** Metadata commands without replay (S24, needs a ruling). A persisted mesh store so a
restart avoids the replay (S27, needs `sm-layer-api`). Windows.

**Relative `-p`.** The server's working directory is the project root, not the caller's, so the client
sends `session.open` with the path made absolute (`std::path::absolute`, not resolved), and output
that prints the project path prints that absolute form where a cold call would print the relative one.
The server keeps the spelling of the first `session.open` it served (a later call through another
symlink to the same directory prints the first spelling). The oracle tests use absolute paths.

**Tests.** `tests/it/warm.rs` runs one command list on a cold and a warm copy of a project (run,
status, hash, log, validate, quality, two exports, apply, run of a second script, undo, redo, a
script that fails after one op, record) at `RAYON_NUM_THREADS=1` and at the default and compares
exit code, stdout and every project file after each step; and kill -9 of the server, a ref moved on
disk behind a live server, another `--author`, a cold `serve` stepping a server aside, and six
concurrent `apply` calls (six nodes, none lost), a call queued behind a command longer than its bound
(it waits and succeeds), a SIGSTOPped server (the typed busy error within the bound), a waiting call
cancelled with SIGINT, MCP and warm CLI calls on one session (both directions, the stamp, a conflicting
write) and the attached list of `warm status`. `warm::imp::tests` drives `Server::connection` over
a socket pair with a fake endpoint for the discard rule.

## MCP and the viewer on the warm server (F13)

`smesh -p proj mcp` and `smesh -p proj serve` (stdio, `--ws`, the viewer) do not hold a private
session: they attach to the project's warm server (`Warm::Mcp`, `Warm::Serve` in `warm.rs`), so an
MCP client, shell commands with `--warm` (or any command, which uses a live server) and the viewer
act on **one** live session. An op applied through one is seen by the others at once, and the state
hash equals a cold replay of the same ops (test `mcp_and_warm_calls_act_on_one_live_session`).

* **One connection per call.** The server serves one connection at a time, so a long-lived MCP
  session must not hold one. Every tool call is one connection: `session.open`, the request,
  `session.save` when the request can change the project, a `stamp`. That makes each call atomic against every
  other client; the MCP process keeps only a *presence* connection (control op `attach`), which the
  server answers on its own thread and which lists the client in `smesh warm status`
  (`attached: mcp (pid N, 40 s) as agent`) until it hangs up; the server grants it a writer name there.
* **What an MCP client sees when another client changed the state.** Every tool reply (and the `data`
  of every application error) carries an additive field `session`:
  `{"server": <pid>, "rev": <n>, "state": "<state hash>", "position": "<node>"|null, "nodes": <n>}`, taken on
  the same connection right after the call. `rev` is a counter of this server **process**: it goes up by one for
  every request that can change the project (whatever its outcome, so a refused op counts), for every opening of the
  workspace (the start, a reopen after the project changed on disk) and for a discard of unsaved work, and it
  restarts from 0 when the server does. It means "something may have moved since you last looked, within this
  server's life"; with `server` it names a point in that life, and it is not a position in the project: after a
  restart it says nothing. What a writer last saw is a node hash (below). `state` is the quantized state hash.
  `position` is the position of **this writer** (two writers, below). A client that compares the stamp of its
  reply with the last one it saw detects that another client moved the state; `session_status` is the
  cheap way to ask. Nothing is pushed: there is no silent staleness in what a reply says, because each
  call reads the live state, but an entity id an agent remembers may have gone.
* **Two writers.** Each call is atomic on the server (one connection at a time), and several clients may
  work on the mesh. The rules are in "Working together on one mesh" below: each client is a *writer* that
  carries where it stands and what it last saw, the server checks a command against what changed in between,
  and a command that uses what changed runs on the mesh its writer saw and is saved on a side branch. There is
  no silent merge: the engine never replays an edit on another base, because entities would be renumbered.
* **Fallback.** Without a project (`--memory`, no `-p`, a project that does not exist yet), with
  `SMESH_WARM=0`, or where the server cannot be reached for lack of Unix sockets, `mcp` and `serve`
  run today's private in-process session, unchanged: no stamp, and the golden transcripts of the MCP
  crate are those of that path.
* **If the server goes.** A call whose server was retired (a rebuilt binary, `smesh warm stop`) or
  idled out (600 s without a connection; the presence line is not a connection) starts a new one at the next
  call; the project on disk is the state, since every changing call saved, so only the replay is paid.
* **Tool `session_script`.** The MCP crate exposes `session.script` (views `path` and `journal`) as
  the tool `session_script`, so an agent hands back the script of an interactive session; it runs
  from cold to the same state (test `warm_status_lists_attached_clients_and_session_script_returns_to_cold`).

## Working together on one mesh (F14 item 3, F15; `docs/design/w6/two-writers.md`)

An agent (MCP), the shell and the viewer can work on one live mesh. The server serves one call at a time,
and each call is atomic, so what could go wrong is not two calls overlapping but one writer acting on an
entity or a place that the other writer changed since it last looked. Four things used to happen with no
warning: an id was reused after an undo (the agent's `mesh.size` on volume 2 landed on the other's sphere);
one writer's fork moved where the other's next op landed; undo took back the other's op and any new op cleared
the one redo stack; a script that failed part-way left its first ops applied.

**The rules.**

* **A writer carries its position.** The MCP process, `serve` and the viewer are *writers* with a name
  (`SMESH_WRITER`, else `agent` / `viewer`; the server grants a unique one when they attach, `agent-2` if a
  live client holds `agent`; `user` is the command line's). Each sends, with every command, where it stands
  (its branch), the node it last saw and its own redo stack. That position is a node hash, so it survives a
  restart of the client (it is kept in `.cache/writers/<name>.json`, gitignored) or of the server. No tool
  schema changes: the context is invisible to the agent.
* **The command line acts on the mesh as it is now**, unless you say what you last saw: `--seen <node>`
  (or `SMESH_SEEN`; `smesh status` prints the node).
* **If the mesh moved, the server asks whether it matters.** It compares the node you saw with where the
  mesh stands now: which ids were born, which are gone, which are *reborn* (the same number, a different
  entity), and which rows differ. If nothing your command uses has changed, it is applied where the mesh is,
  and the reply says what changed in between. If something it uses changed, or the check cannot tell, it is a
  conflict. A command whose ops have not been taught what they use counts as using everything, so it conflicts
  whenever the mesh moved: coarse, never wrong.
* **A conflict is saved, not refused.** The command runs on the mesh you saw and the result is saved on a side
  branch `<branch>.<you>.<n>` (`main.agent.1`); the shared branch is untouched and you are put on the side
  branch. If the command fails on the mesh you saw, nothing is kept. The reply names what conflicted and how
  to go on: look at both (`timeline_log`, `timeline_checkout`), run it again on the shared branch, **adopt**
  the result (`timeline_adopt` / `smesh adopt <branch> --into <b>`; if the target moved on, its work is kept as
  `<b>.kept.<n>`; ask the others first), drop it (`timeline_delete` / `smesh branch --delete`), or keep working
  there. There is no automatic merge.
* **Fork, checkout, undo and redo are yours.** A fork or checkout moves only the writer that made it. Undo
  takes back the writer's own newest step; if someone built on top of it, it is refused (`undo-built-on`) and
  says who and how to branch instead. Redo brings the step back exactly where it was or is refused
  (`redo-built-on`), and keeps your redo stack. Another writer's new op does not clear it.
* **A script on a shared mesh is all or nothing.** While another writer is attached (or the mesh moved since the
  writer saw it), a script that fails rolls back every statement, and one that uses what changed is run again
  as a whole on the mesh you saw. A lone writer keeps today's behaviour (the statements before a failure stay
  applied), cold or warm; that keeps the cold-versus-warm oracle.
* **A call with another `--author` or `--fixed-time` is not served beside attached clients** and does not retire
  their server: it fails naming who is attached (see "Warm per-project server").

**Where it shows.** An MCP reply carries `session.moved` (what changed in between: steps by whom, taken back,
born, gone, reborn ids as complete ranges, rows that changed) and, for a conflict, `session.conflict`
(what it used, the branch, the shared branch). They are absent when nothing moved, so a lone writer sees no
difference. The text of the reply leads with one line: `CONFLICT: ...` with the way forward, or `applied; the
mesh changed since you last looked: 2 steps by user (mesh.size, ...)`. On the command line with `--seen` the same
goes to stderr (`note:` / `conflict:`), `--json` carries `session`, and a conflict exits 3.

**Worked example 1: it lands.** The agent sized volume 9 while the user sized volume 1 in another terminal.
The agent's command does not use volume 1's size, so it is applied on `main`:

```text
applied; the mesh changed since you last looked: 1 step by user (mesh.size). This command does not use what
changed. Ids you remember from before may now name other entities: see session.moved.
```

**Worked example 2: it conflicts.** The agent made volume 2 (a brick). The user typed `smesh undo` and then
`smesh apply model.create_sphere '{"radius":1}'`: the sphere is volume 2 again. The agent now sizes volume 2:

```text
CONFLICT: the mesh changed since you last saw it, and this command uses what changed (TopoVolume#2 is a
different entity now: taken back and created again). It ran on the mesh as you saw it and is saved on branch
main.agent.1; main is untouched. You are now on main.agent.1. Choose with the user: ...
```

The user's `main` still holds the sphere. The agent asks; the user either drops the brick's size
(`timeline_checkout rev=main`, `timeline_delete name=main.agent.1`) or takes it (`smesh adopt main.agent.1
--into main`; the sphere's work is kept as `main.kept.1`).

**Limits, stated.** Names are not stable across restarts when two clients share a default name: give each agent
its own `SMESH_WRITER` (a suffixed name reads no stored position, and says so on stderr). A literal entity id in
a script that falls in the range where the two meshes number differently conflicts (the interpreter marks each
entity value as bound, from an op's delta or outputs, or literal: written, a string, arithmetic, a query), so a
script that only names ids it bound itself does not conflict because of the numbering. A typed `smesh undo`
takes back the tip of the shared branch, also an agent's step, and says so on stderr (`note: this undid agent's
mesh.size on Volume 7 (smesh redo puts it back).`; the JSON result has the typed field `undid`). A script that was
rolled back because another writer works on the mesh leads with one line saying that nothing of it was kept, and
lists its statements under `undone_events`, not `events`. The warm socket lives under the temporary directory, or
under `/tmp` when that path would not fit in `sun_path`, so a deep `TMPDIR` still gets a shared server; when no
socket path is usable a `--warm` command says why on stderr before it falls back to a private session.

The warm server learns that the user is a writer at the user's first change request of the endpoint's
life: after a restart, or a reopen caused by a change on disk, a named writer's script that fails part-way is
not all or nothing until the user types another change, and then it is the user who sees the half-applied
state.

## Determinism

The CLI adds no nondeterminism: no map iteration (only `BTreeMap`/sorted output), no time (the clock
is the server's, pinned by `--fixed-time`), no threads. `--fixed-time` and `--author` configure the
builder before the server exists, so node metadata (part of the node hash) is reproducible. Tests
compare the binary's bytes over repeated runs, `RAYON_NUM_THREADS` 1 vs 3 and concurrent runs.

## Testing

- `tests/it/commands.rs`: every command against a recording fake endpoint (exact requests, stdout,
  exit codes, `--json` shapes parsed back into the typed `sm_protocol` results).
- `tests/it/binary.rs`: the real binary and `standard()` server for what is independent of the other W2
  crates (usage, catalog/help, hash, transports, error mapping, determinism).
- `tests/it/cli_full.rs`: full flows on the real distribution (no longer ignored).
- `tests/it/p0_rows.rs`: P0 capabilities (interval count, auto size, default size, scheme selection, firmness) through the real binary and MCP on `standard()`.
- `tests/data/{milestone,fork}.smesh`: the plan §4 scripts, for the integration phase's `milestone*.rs`.
