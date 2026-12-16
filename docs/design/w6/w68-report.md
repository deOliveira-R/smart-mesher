# W6-8 report: two writers on one live mesh, `session.script` in the server, BEAVRS assembly meshing, tightened exit caps (combine)

Base: `3ce757aa` (main `ade9ead5` plus ruling F15). Main did not move. Merged tips, in order:

| Tip | Task(s) | Commit |
|---|---|---|
| CLIENT | design `661eca51`..`cd9d246c`, ENGINE `484cb4b4`..`3df8e65f`, CLIENT `4e8694e2`..`59ebacc3` | `59ebacc3` |
| BEAVRS-FIX | BEAVRS-PROFILE `7224e1c7`, `e2ed8358`; BEAVRS-FIX `64608696`..`19c51802` | `19c51802` |
| LANG | `954ead41`, `b9fade77`, `d5b86dbc` | `d5b86dbc` |
| SMALL | `beee7b00`, `4e6e5656`, `98802846` (the branch `w68/SMALL-1` points at `beee7b00`; the sha was merged) | `98802846` |

**All four merges were clean.** None of them had a textual conflict. `Cargo.lock` merged without one, and
`crates/sm-server/src/host.rs` too: LANG's four new arms of `SessionHost::timeline_command` sit
below CLIENT's gate block, and both compile together (`cargo check --workspace --all-targets`). No task was left out.

Combine commits on top:
1. `ece75db0`, `64c6a7f6`: the seam fix (section 5) and its tests.
2. `0071828b`, `86cd7ca3`: the `tools/ci/onethread.txt` rows and totals, and two DESIGN.md corrections the reviewers asked for.
3. `cf88d072`: the census bless (section 7).
4. `d0c78c16` and later: this report.

**For the user before the merge (F4 item 3): no intake row flips, and no mesh, model or state hash moves.**
The only global pins that move are the census guard rows of the four goldens that list protocol
methods and MCP tools (section 7).

**For the user: the "does it matter" check is built but still coarse (F15 item 2).** No op declares
what it reads yet, and no layer reports which rows changed. That work is the OPS task of the design
(section 7.4), which was not in this wave. So today every command a writer sends after the other
writer moved the mesh is a conflict. It lands whole on a side branch and nothing is overwritten, so
it is safe. But "applied, with a note of what changed in between" does not happen yet. See section 1
and question 4.

## 1. Two writers on one live mesh (F14 item 3, F15 items 1 to 7): ENGINE and CLIENT

The design is `docs/design/w6/two-writers.md`, with its critic's attacks and fixes in section 8.

**ENGINE** (`sm-op-api`, `sm-protocol`, `sm-engine`, `sm-server`):
- `sm-op-api` (additive, F6 item 3): `Uses`, `RowChanges`, `changes_since`, `common_ancestor`,
  the writer swap (`enter`/`leave`, parked HEAD), `mark`/`rollback`, and `ReflogEntry.writer`.
- `sm-protocol`: the envelope field `writer` (`WriterContext {name, head, seen, redo}`) and the reply
  `WriterReply` (head, seen, redo, `moved`, `conflict`). Two new methods, `timeline.adopt` and `timeline.delete`.
- `sm-engine`: the writer turn on `Workspace` (`enter_writer`, `enter_default`, `admit`, `divert`, `leave`),
  undo and redo per writer, `adopt`, the side branch `main.<writer>.<n>`, and the kept stale redo stack.
- Review fix 2 (`fb85738c`): a failed `divert` puts back the default writer's stale redo stack and its owed snapshots.

**CLIENT** (`sm-server`, `sm-cli`, `sm-mcp`):
- `session.script` is answered by sm-server (F14 item 4). The `ScriptingServer` wrapper in sm-cli is gone,
  so Python and every client get it (`crates/sm-py/tests/host.rs`).
- The MCP process sends its writer context by itself, with no tool schema changes (F15 item 1).
  `smesh` takes `--seen`, and exit code 3 means a conflict.
- New MCP tools `timeline_adopt` and `timeline_delete`. New CLI commands `smesh adopt` and `smesh branch --delete`.
- Warm server rules: attached clients keep it up, a shared server is not retired, and staging resolves from the caller's directory.
- Review fix (`a15ddeb6`, `59ebacc3`): the first change request without a writer registers the user as a writer.
  A named writer's failing script is then all or nothing even if the user never ran a script (hazard d with the roles reversed).

### The four hazards, before and after

"Before" is the reproduction on `d942079e` (F14 item 3). "After" is the test that now asserts the
fix, at three levels: engine, server protocol, and end to end (one MCP process plus warm CLI calls).

| Hazard | Before | After | Tests |
|---|---|---|---|
| (a) an id reused after an undo names the other writer's entity | the command silently acted on the other entity | **conflict**: the command runs on the mesh its writer saw and lands on `main.<writer>.1`; the shared branch is untouched; the reply names the conflict and the branch | sm-engine `two_writers::hazard_a_...`, `a_reborn_entity_with_equal_content_is_still_a_conflict`; sm-server `writers::a_reused_id_is_a_conflict_...`; sm-cli `warm::hazard_a_...` |
| (b) one writer's fork or checkout moves where the other's next op lands | it moved | each writer has its own HEAD; the shared HEAD stays | sm-engine `hazard_b_...`; sm-server `a_fork_moves_only_the_writer_that_made_it`; sm-cli `warm::hazard_b_...` |
| (c) undo takes back the other's op; any new op clears the shared redo | yes, both | undo takes back the writer's own newest step, or is refused (`undo-built-on`, `taken-back`, `nothing-of-yours`); each writer's redo stack is its own, and a refused redo keeps it | sm-engine `hazard_c_...`; sm-server `undo_takes_back_only_...`; sm-cli `warm::hazard_c_...` |
| (d) a script that fails part-way leaves its first ops applied | yes | on a shared mesh a failed script is rolled back whole (`data.rolled_back: true`); a lone writer keeps today's behaviour | sm-engine `hazard_d_...`; sm-server `a_script_that_fails_part_way_...`, `a_script_that_conflicts_lands_whole_on_a_side_branch`; sm-cli `warm::hazard_d_...` (both role orders) |

### What still conflicts, and why

- **Today nearly every command conflicts once the mesh has moved.** No op declares `reads` yet: the
  per-op hooks are the OPS task of design section 7.4, which was not in this wave. No layer reports `RowChanges` either.
  So every command "uses everything", and any step by the other writer in between makes it a conflict.
  This is safe (the command lands whole on a side branch and nothing is overwritten), but it is coarse.
  An agent working next to a user who types will mostly land on side branches until OPS lands. Of the
  16 everyday pairs of design section 3, 9 apply once the hooks exist; today all 16 conflict whenever the mesh moved.
- **Whole-model commands** (`mesh.auto` with no targets, default size, budget) will still conflict
  whenever anything moved, even after OPS. That is by design: their result depends on everything.
- **Literal ids in a script** that fall in the range where the two meshes number differently conflict,
  even when bound by an earlier statement. The interpreter cannot yet tell a literal from a bound id (sm-cli DESIGN.md "Limits, stated").
- **No automatic merge** (F15 item 7). `adopt` takes a side branch whole and keeps the replaced work as `main.kept.<n>`.
- **A rolled-back reply does not say so in words** (CLIENT reviewer). The MCP text is the error JSON,
  whose `events` still list the first op's delta. Only `data.rolled_back: true` and the node count
  show that nothing was kept. This is open item 3.
- **After a server restart** the user is registered as a writer only at its first change request. Until then a
  named writer's failing script is not all or nothing (now stated in sm-cli DESIGN.md "Limits, stated").

## 2. LANG: script statements for every timeline step

- New statements: `timeline.reset(name, to:)`, `timeline.delete_branch(name)`,
  `timeline.rename_branch(a, to:)` and `timeline.branch(name, at:, switch: false)`. They come with
  grammar, help, completion, LANGUAGE.md, and the sm-server host arms.
- sm-lang exposes `ReplayHost`, and the engine's journal check uses it.
- The journal export now writes every ref edit as a statement and exports `complete = true`.
  `// NOT REPRODUCED` is no longer written for today's steps.
- Review fix (`d5b86dbc`): a clone that deletes the branch the original stood on writes the
  implied `timeline.checkout(node: ..)` first.
- Tests: sm-lang `timeline_edit::*`; sm-engine `history::a_reset_is_a_statement_...`,
  `a_branch_delete_and_a_rename_are_statements`, `a_branch_created_without_switching_is_a_statement`,
  `a_project_mixing_every_ref_edit_exports_complete_and_replays_to_the_same_state`,
  `a_clone_deleting_the_branch_the_original_stood_on_still_exports_complete`.
- Cloud check: job `20261215-232124-w68-lang-crates3`, all steps rc=0.
- Fixed in the combine: `crates/sm-engine/DESIGN.md` still said ref edits were `// NOT REPRODUCED` (LANG reviewer).

## 3. BEAVRS assembly meshing (F15 item 8): BEAVRS-PROFILE, then BEAVRS-FIX

**Profile** (`docs/design/w6/profile-beavrs.md` sections 0 to 6). The measurement of where the time goes on the full deck
(12,043 volumes), wedge route, c3-standard-8, 8 threads, 3 interleaved rounds (job c8a of the profile):
- Stock: 219.8 s wall, of which `mesh.auto` 184.6 s, spent in `refresh_copies` (`sm-scheme-api/src/classes.rs:131`).
  It is quadratic, exponent 2.1.
- With fix 1 (prototype): 37.9 s wall, `mesh.auto` 2.8 s.
- Tet route at the intake setting: 268 s wall, 1744 CPU s (job c4b).

**Fix 1 is not merged.** It is an orchestrator edit of the frozen `sm-scheme-api`, and it is bit-identical (question 1).

The second cause is that the sweep refuses 205 of the 371 volumes of the mini fixture. On the full deck the
caps split as follows (reviewer job `20261216-014957-w68-beavrs-review-caps`):
- 8,287 volumes have one cap face each;
- 2,023 have equal face counts above 1 on both caps;
- 1,733 have different counts (many-to-one, 14%).

**BEAVRS-FIX** (`sm-scheme-sweep`, `sm-scheme-tri`, `sm-mesher`; report section 7):
- The sweep's automatic mode now tries, after the strict pair search finds nothing:
  - equal-size sets of cap faces;
  - cap vertices that have no vertical edge (paired with their image one translation away);
  - closed imprinted circles (`emit.rs:219`);
  - columns of different edge counts on one piece (the rows are the sums).
- Trimesh: a ring cut open by an edge walked both ways (a bridge) becomes an interior constraint.
- `prism`: `trimesh` is forced only on the root of each copy class.
- All of this is a fallback after the strict search, so a piece that already had a valid pair keeps
  it. The first version moved the seven `w3b_milestone` hashes; the final version moves none.

**BEAVRS in plain numbers:**

| | before | after |
|---|---|---|
| Mini fixture (3x3 assemblies, 371 volumes): volumes the sweep refuses | 205 | 71 |
| of which one cap face each (a) / different column lengths (b) | 72 / 17 | 0 / 0 |
| equal face counts above 1 (c) | 63 | 18 (partitions differ at the two ends) |
| true many-to-one (d) | 53 | 53 (needs a face-set copy constraint, question 2) |
| Mini fixture meshed by `prism` | no | 300 volumes, 511,624 wedges, `mesh.validate` clean, every volume equal to its CAD volume to 3.8e-12 relative; the 71 refused volumes fall back to tets that are **not conformal** with their swept neighbours |
| Quality of those 511,624 wedges (openfoam profile) | n/a | 0 failures in skewness, interpolation weight, face flatness, face concavity; **non-orthogonality fails on 277,343 cells (54%, max 89.87 deg), the determinant on 97,171 (19%)**; the cause is not measured (thin rings, or uneven layer heights from the relaxed columns) |
| Full deck (12,043 volumes) | times out (240 s intake cap) | **still does not mesh.** With fix 1 the plan stages take seconds, then `plan.solve` (the interval solver, one thread) runs until the 3000 s leg cap (job `20261216-065605-w68-beavrsfix-full`). Without fix 1: not finished in 100 min. |
| 17x17 exit deck | 54.49 / 54.60 / 54.54 s | 54.78 / 54.82 / 55.00 s, same hashes `5f5845765a12fe83 c756d7e30cfdff37` (job `20261216-044117-w68-beavrsfix-measure`, +0.4%, noise) |

The BEAVRS intake rows stay refused, so no intake verdict flips.

## 4. SMALL: exit caps (F14 item 2), `run.sh exitcaps`, report fixes

- `crates/sm-cli/tests/it/milestone_w6_exit.rs` caps (on a quiet machine only): 85 s wall at the default pool, 115 s wall and
  115 s CPU at one thread, and 7 GB peak per leg. The old caps were 300/600/400 s and 8 GB.
- `tools/cloud/run.sh exitcaps`: a release build, then 3 rounds with `SM_QUIET_MACHINE=1`. It refuses a CPU
  other than the Xeon 8481C unless `SM_EXITCAPS_FORCE=1`.
- Report fixes in `w65-report.md` and `w67-report.md`, and the carrierless-test comments.
- The composite-carrier test is still open (question 3).
- Combine exit-cap run: see section 8.

## 5. The seam between LANG and the writers' work (combine fix)

The task asked for a check that the new timeline statements act per writer and that the journal of a
project with a side branch exports complete and replays. The first half held. The second half did not.

**Statements per writer.** This held, and it is now tested. New test: sm-server
`writers::ref_edit_statements_in_a_writers_script_act_for_that_writer_only`. In a named writer's script on a shared mesh:
- `branch(.., switch: false)` and a fork move only that writer;
- `reset`, `delete_branch` and `rename_branch` of the shared branch are refused, and the user's HEAD and `main` stay;
- a script that creates, renames and deletes branches and resets its own, then fails, is rolled
  back with the ref table exactly as it was;
- renaming its own branch moves its HEAD only.

**Journal of a two-writer project: it failed.** Under `history = "path"` (the default) the journal view
refused any project where a named writer had forked, diverted to a side branch, or worked on its own HEAD:
`process-not-recorded ... the steps end at <writer's tip> ... not at this project's position`.
- Cause: the strict walk (this checkout's log) modelled one HEAD, but the log interleaves several
  writers' HEADs. `JournalEntry::of_reflog` also dropped the reflog's `writer` label.
- Design section 4 had planned "a per-ref position" for the walk; neither ENGINE nor LANG built it.
- `history = "process"` (the lenient durable walk) already passed.

The fix, in `crates/sm-engine/src/journal.rs` and `script.rs` (`ece75db0`):
- `JournalEntry` carries `writer` in memory only (`#[serde(skip)]`). Journal files still carry no
  writer names, as the design rules.
- In strict mode a named writer's steps are followed from where each starts. Before the default
  writer's next step the script checks out the shared HEAD again (`// back to the shared HEAD after
  another writer's steps`). At the end it checks out where the session that exports stands: the
  shared HEAD, or a named writer's own HEAD inside its turn.
- A log with no writer label takes exactly the old code path, so single-writer exports are byte for
  byte unchanged. No golden, census row or test expectation moved.
- Tests:
  - sm-engine `two_writers::a_project_with_writers_side_branches_exports_a_complete_journal_that_replays`.
    It covers a conflict to `main.agent.1`, a second writer's fork with an undo, the user's step on `main`,
    the agent's undo on its side branch, and a refused delete of `main`. It runs under both history settings
    and asserts `complete`, `verified == Some(true)`, refs equal to the project's, and the same text after a reopen.
    It failed before the fix.
  - sm-engine `two_writers::journals_with_a_default_divert_an_adopt_and_a_writers_export_are_complete`
    (`64c6a7f6`). It covers:
    - the default writer's own `--seen` conflict (an unlabelled divert that moves the shared HEAD to `main.user.1`);
    - an `adopt` of that branch into `main`, then more work;
    - the agent's conflict;
    - an export asked inside the agent's turn (it ends on the agent's HEAD);
    - a reopen, under both history settings, with the same text.

    The journal stays complete and verified at every step. After an adopt it is complete, not incomplete
    as two-writers.md section 4 had said; that bullet is corrected.
- The writer comment of an implied checkout is written in the strict walk only, so the text of a
  `process` project does not depend on whether its tail was flushed.
- Cloud checks:
  - job `20261216-081020-w68-combine-seam` (`crates sm-engine sm-server`, on `ece75db0`): fmt, build, test,
    test-1thread, clippy and clippy-libm all rc=0;
  - job `20261216-091341-w68-combine-seam2` (`crates sm-engine sm-server sm-cli`, on `64c6a7f6`): fmt, build, test (357 s), test-1thread, clippy and clippy-libm all rc=0.

## 6. Determinism rows added to `tools/ci/onethread.txt`

- sm-engine `two_writers::the_random_two_writer_runs_are_not_vacuous_and_equal_for_one_and_many_threads`
  (ENGINE's two-writer property test compares 1 thread with N).
- sm-mesher `beavrs_sweep::the_mini_beavrs_sweep_is_deterministic_across_runs_and_threads` (BEAVRS-FIX, 1 against 4 threads and two runs).
- Not added: LANG's history tests and sm-lang `timeline_edit` assert no pinned value (LANG reviewer). The new sm-server writer tests compare no threads.
- `tools/ci/onethread.sh --check`: rc=0, 51 packages, 236 filters, 816 of 5001 runnable tests (header updated).

## 7. Pin table

`tools/bless.sh --check --no-linux all` on macOS arm64 (log `w68-combine/bless-check-1.log`):

| Kind | Result | Moved rows | Task and cause |
|---|---|---|---|
| `expected` (`tools/platform/expected.txt`, 120 identity rows) | unchanged | 0 | none |
| `census` (`docs/design/w6/census-base.txt`) | 4 of 300 keys differ | `golden-reviewed` rows of `crates/sm-protocol/golden/requests.json` | ENGINE `bdfe8fa9`: the requests `timeline.adopt` and `timeline.delete` (+13 lines) |
| | | `crates/sm-mcp/tests/golden/tools.standard.txt` | CLIENT `c713d814`: the tools `timeline_adopt`, `timeline_delete` (+2 lines; 21 to 23 tools) |
| | | `crates/sm-mcp/tests/golden/session.out.jsonl` | CLIENT `c713d814`: `tools/list` in the transcript lists the two tools |
| | | `crates/sm-mcp/tests/golden/session.out.respell.jsonl` | CLIENT `861d941c`: the same, respelled |
| `golden` (test switches of kind 13) | every golden test passes | 0 (the four goldens above were committed by their tasks) | |
| `rtbench`, `flat`, `viewdist` | unchanged | 0 | |
| Linux rows | not checked locally (`--no-linux`); the GitHub gate asserts the 120 rows on Linux x86_64 | | |

Blessed with `tools/bless.sh --no-linux census`, with a `# note:` line naming the tasks (`cf88d072`).
No row of `tools/platform/expected.txt` moved, so no Linux row needed a bless. No hash literal in a test moved.
`tools/intake/manifest.json` is unchanged and no intake verdict flips.

BEAVRS-FIX's interim move of the seven `w3b_milestone` rows (development only) is gone in the final tip.
`expected` confirms it here.

## 8. Combine gate

Commits the jobs ran on:
- gate and default-features: `0071828b`;
- exitcaps: `86cd7ca3`;
- the second seam job: `64c6a7f6`.

What came after `0071828b`, and why no rerun:
- the census bless (`census-base.txt`) and the onethread header comment: neither is read by a test;
- the report;
- `64c6a7f6`: one more test, one comment condition in `script.rs`, and a test assertion. This is the
  sm-engine, sm-server and sm-cli code, checked by the second seam job. Logs are copied to
`/private/tmp/claude-501/s/606246766085/scratchpad/w68-combine/`.

| Check | Job | Machine | Result |
|---|---|---|---|
| `tools/cloud/run.sh gate` | `20261216-082345-w68-combine-gate` | c3d-standard-8 | **rc=0**, 2202 s. `ci` rc=0 (1635 s; `onethread.sh` included), `py` rc=0 (wheel for numpy 2.5.5 and 1.26.4, stubs drift check), `intake` rc=0 (`milestone_w5_intake`: manifest consistent, table deterministic, every verdict as in the manifest) |
| `tools/cloud/run.sh default-features` | `20261216-082352-w68-combine-defeat` | c3d-standard-8 | **rc=0**, 1092 s |
| `tools/cloud/run.sh crates sm-engine sm-server` (the seam fix) | `20261216-081020-w68-combine-seam` | c3d-standard-8 | **rc=0**: fmt, build, test, test-1thread, clippy, clippy-libm |
| `tools/cloud/run.sh exitcaps` (F14 item 2 caps) | `20261216-085415-w68-combine-exitcaps` | c3-standard-8, Xeon Platinum 8481C | **rc=0**, 3 rounds under every cap |
| `cargo fmt --all -- --check` | local | macOS arm64 | rc=0 |
| `tools/ci/onethread.sh --check` | local | macOS arm64 | rc=0 (51 packages, 236 filters, 816 of 5001 tests) |
| `tools/bless.sh --check --no-linux all`, census compare | local | macOS arm64 | section 7: before the bless 4 differing of 300 keys, after it 0 differing of 300 |

Exit test on the combined tree (17x17 assembly, wedge route), against the caps of F14 item 2:

| Round | Default pool, wall / CPU / peak (cap 85 s, 7 GB) | One thread, wall / CPU / peak (caps 115 s, 115 s, 7 GB) |
|---|---|---|
| 1 | 54.4 s / 94.1 s / 4708 MB | 76.3 s / 76.3 s / 4602 MB |
| 2 | 54.4 s / 94.2 s / 4716 MB | 76.0 s / 75.9 s / 4601 MB |
| 3 | 54.0 s / 93.6 s / 4708 MB | 75.9 s / 75.9 s / 4602 MB |

Every round: 3,531,240 cells (estimate 7,619,869), final hashes `5f5845765a12fe83 c756d7e30cfdff37`, the same as
on main `ade9ead5` (job `20261215-210016-exitcap-main`: 54.0 to 54.8 s, 75.8 to 76.1 s, 4.7 GB).
The GitHub checks of the pull request are listed in the PR.

## 9. Open items

1. **OPS** (design section 7.4): the per-op `reads` hooks and per-layer `RowChanges`. Without them every
   command after any move is a conflict (section 1). This is the next step of two writers.
2. **Fix 1** (`sm-scheme-api/src/classes.rs:131`, `refresh_copies` quadratic): an orchestrator edit, measured
   bit-identical, 219.8 s to 37.9 s on the full deck. Not merged (question 1).
3. **Rolled-back reply wording** (CLIENT reviewer): lead the MCP and CLI text with one line,
   "rolled back: another writer works on this mesh, so nothing of this script was kept".
4. **Full BEAVRS deck: the interval solve.** After fix 1 the deck stops in `plan.solve`, on one thread,
   for more than 3000 s. It is not known which component, or whether BEAVRS-FIX's sum rows make it
   harder: no run of the stock sweep ever reached the solve. Proposed: one leg of the base `e2ed8358`
   with the fix-1 prototype next to `a2e056ca`, same deck and cap.
5. **The many-to-one sweep** (53 volumes of group d plus 18 of group c on the mini fixture; 1,733 volumes, 14%, on the full deck).
   Needs a face-set to face-set `CopyConstraint` (question 2), or cutting each piece along the extruded imprint.
6. **Non-conformal fallback**: the 71 refused mini volumes mesh as tets that are not conformal with their swept neighbours.
7. **Quality on the mini fixture**: 54% of the wedges fail non-orthogonality (max 89.87 deg) and 19% the determinant.
   The cause is not measured. Split the failures by volume group (strict pass against relaxed or cap-set pass;
   gap and cladding rings against the rest).
8. **Volume check against the analytic oracle** (BEAVRS-FIX reviewer): the test compares each volume with its CAD
   volume after `mesh.preserve_volume`. Also report the error before the move against the faceting bound, and per material against
   `crates/sm-csgbrep/tests/it/oracle.rs`.
9. **Composite-carrier test in sm-csgbrep `walls.rs`** (SMALL): it cannot be reached through a `TopoStore`. It needs
   `smallvec` as a dev-dependency of sm-csgbrep (a draft is at the scratchpad path SMALL cited), or a test-only hook in sm-topo (question 3).
10. `cap_set_columns` returns a valid count of 1 even with `count_all` (BEAVRS-FIX reviewer, minor).
11. ENGINE: `divert` and `adopt` could share one `WsMark`-style save and restore helper, so the three
    rollback sites cannot drift apart again (ENGINE reviewer, optional).

## 10. Questions for the user

1. **Merge fix 1** (`classes.rs:131`, an edit of the frozen sm-scheme-api)? It is bit-identical, removes 182 s of
   the full deck's 220 s, and is the precondition for seeing the next stage (the interval solve).
2. **The many-to-one sweep: which route?**
   - (1) A face-set to face-set `CopyConstraint` in sm-scheme-api, with the coarse cap's partition explicit.
     Both reviewers read it as a sharpening under F6 item 2: caps stay conformal and the partition is stated.
   - (2) No contract change: cut each such volume along its extruded imprint, at the cost of more volumes and cuts that cascade into neighbours.
3. **Composite-carrier test**: allow `smallvec` as a dev-dependency of sm-csgbrep, or add a test-only hook in sm-topo?
4. **OPS next?** Until it lands, an agent beside a user who types will land most of its commands on side branches
   (safe, but noisy). Should OPS be the next two-writers task, before more BEAVRS work?
