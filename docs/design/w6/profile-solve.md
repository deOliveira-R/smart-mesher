# W6-9 SOLVE-PROFILE: why the full BEAVRS deck sits in `plan.solve`

Task: ruling F16 item 7. Base `f258746a` (fix 1 merged). Public decks only (the corpus BEAVRS, the repo
fixture `ref_beavrs_mini3x3`, and `gen_deck.py` windows of the corpus deck). No library code is committed:
the instrumentation and the replay harness are uncommitted patches in `docs/design/w6/profile-solve/`.

## 0. Short answer

1. **99.7 to 99.9% of the solve is one function, `Search::row_extra` (crates/sm-sizing/src/iia.rs), and its
   cost per call is quadratic in the number of identical goal terms of a class.** `row_extra` (the row-aware
   sum bound of the branch and bound) calls `argmin_sum` for every variable of the four longest rows;
   `argmin_sum` tries about `4 x terms` candidate counts and evaluates each with `exact`, which loops over all
   `terms` goal terms of the class. A class shared by all pins of the lattice has one goal term per copy of the
   pin: 61 in the 3x3 fixture, 505 in the 9x9, 1,041 in the 13x13, 1,769 in the full deck. The terms are
   bit-identical floats (checked on the extracted components: 20,275 terms, 2,563 distinct values on the full
   deck). Time per `row_extra` call: 0.023 s (7x7), 0.062 s (9x9), 0.26 s (13x13), 0.76 s (full deck).
2. **The node budget does not bound that work.** `row_extra` is charged one node per 64 heap moves
   (`heap.len()/64 + 1`), about 45 moves per call, while a call takes up to 0.76 s. The budget of 400,000
   nodes is spent in about 19,000 branch nodes and 10,000 `row_extra` calls, and every large component
   exhausts it: nothing is proven optimal; the answer is the polished incumbent.
3. **It is one giant component.** The full deck has 13,430 classes; 10,867 are alone (no row) and are solved
   at once; one component has 2,563 classes and 649 rows (the sweep sum rows of the columns with different
   edge counts, all linked through the axial layer classes shared by every pin). The solve has two phases
   (free solve; capped re-solve of the unproven component), each spends the whole budget.
4. Stock full deck: about 10,700 calls per phase x 0.76 s x 2 phases = **about 16,000 s (4.5 h)**, estimated
   from the measured per-call cost and the call count of the fixed budget; not run to the end (the 3,000 s of
   w68 and the legs here end inside phase 1). **With identical goal terms merged into `(goal, multiplicity)`
   the same solve takes 2.6 s** (13x13 1.6 s, 9x9 0.9 s), with the same answers (hashes below).
5. Follow-up: one task in sm-sizing, section 5.

## 1. What was run (jobs, commands)

Instrumentation: `profile-solve/iia-prof.patch` (progress lines to `$SM_IIA_PROF`, dump of the solver input
with `SM_IIA_DUMP`, counters per search: dfs and feasibility nodes, propagations, row visits, candidates,
`row_extra` calls, moves and seconds; a heartbeat line every 20 s of a search) and the replay example
`iia_replay` (reads a dump, solves it with toggles, extracts the largest component, `--describe`).
`profile-solve/legs.sh` has the stages. All timings: one thread, release build with line tables,
`--profile smart-mesh --backend gce --machine c3-standard-8`.

| job | what |
|---|---|
| `20261216-142634-w69-solve-profile-1` | failed: the build stage built only the example (my script error); no data |
| `20261216-150013-w69-solve-profile-2` | build, dumps of mini, 9x9, 13x13, full; replay of mini and 9x9 (cancelled during the 9x9 second phase) |
| `20261216-153410-w69-solve-profile-3` | dumps of mini and 2x2 to full; component description and extraction; toggles on mini; replay with heartbeat of 4x4 to full (caps 200 to 400 s). `perf` produced no files (the stage's `perf` wrapper ran under `time`; I did not repeat it: the counters give the answer) |
| `20261216-155441-w69-solve-profile-4` | the production answers (default budget and 1,000 nodes) of mini, 4x4, 5x5, 7x7, 9x9 |

The solver is called once per plan (`planner.rs:362`), with all edges of the region; the dump of one call is
the whole problem. The call is `IiaSolver::default()` (`sm-server/src/standard.rs:181`): 512 classes gate,
400,000 nodes, reference solver first for components above the gate (it fails on them in 8 to 18 ms, then
the search runs).

## 2. Per component: variables, rows, bounds, work

The solver input of every deck has only three kinds of record: `Goal` (one per edge), single-edge equalities
(`x - y = 0`, they make the classes), and `Linear` equalities with rhs 0 (the sum rows). No `Fixed`, `Range`,
`<=`, `>=`, parity or layer-count row occurs: all variables have bounds `[1, 4.29e9]` (no bound but 1).

| deck (dump) | edges | classes | components | giant component: classes / rows / hubs | goal terms in it | max terms of a class |
|---|---|---|---|---|---|---|
| mini 3x3 assemblies (371 volumes) | 2,562 | 456 | 370 | 87 / 23 / 17 | 701 | 61 |
| 4x4 pins | 4,731 | 843 | 698 | 146 / 31 / 17 | 1,200 | 105 |
| 5x5 | 7,262 | 1,300 | 1,074 | 227 / 49 / 17 | 1,847 | 161 |
| 7x7 | 13,010 | 2,324 | 1,890 | 435 / 121 / 29 | 3,535 | 309 |
| 9x9 (3,371 volumes) | 21,294 | 3,822 | 3,100 | 723 / 161 / 21 | 5,795 | 505 |
| 13x13 (7,003) | 46,718 | 8,404 | 6,922 | 1,483 / 409 / 61 | 11,891 | 1,041 |
| full deck (12,043) | 74,542 | 13,430 | 10,868 | 2,563 / 649 / 61 | 20,275 | 1,769 |

Every deck has exactly one component with rows (the solver's own `COMPS` line: `heavy=1`); all other
components are one class with no row.

(A "hub" is a class that occurs in more than one row.) Row shapes (plus-terms, minus-terms): (15 to 17, 2) are a 15-layer pin column
against a 2-layer column, (3,2), (2,1) and (1,2) are the short ones: all `sweep` rows, `rhs = 0`, all
coefficients +-1. Goal sums of both sides of a row are equal (36.58 against 36.58), so the real-valued
problem is feasible; the forced maximum deviation is 23.1488 (a class with goal 0.0414 and the minimum
count 1) in every deck. In the giant component 70 to 97% of the classes are **private** (in exactly one row):
702 of 723 (9x9), 2,502 of 2,563 (full). The hubs are the axial layer classes shared by every pin.

Search phases of the giant component (identical in every deck): root propagation fixes nothing
(`fixed 0/n`, width 4.3e9); `coarse` finds `d = 32` after 7 windowed propagations, `bisect` `d = 23.1488` after
31; `levels = 50`; the first level (window 23.15) already holds a feasible point (`feasible_point -> found`, 0.002
to 0.2 s: 63 to 1,699 nodes); then `dfs` runs until the node budget is exhausted: `exhausted = true` in every
deck, mini included. Phase 2 (`UNPROVEN`, cap D*) repeats the same: feasible point at once, dfs to exhaustion.

## 3. Cause, with measured shares

Counters of the heartbeat and end lines (`results/*.prof`; `rowextra_secs` is the time inside `row_extra`):

| deck | search time so far | in `row_extra` | calls | s per call | moves per call | branch nodes |
|---|---|---|---|---|---|---|
| mini (87 classes), phase 1 end | 9.45 s | 9.30 s (98.5%) | 9,359 | 0.00099 | 22 | 19,008 |
| 7x7 (435), phase 1 end | 223.9 s | 223.2 s (99.7%) | 9,620 | 0.0232 | 42 | 18,010 |
| 9x9 (723), at 140 s | 140.2 s | 139.9 s (99.8%) | 2,273 | 0.0615 | 43 | 3,957 |
| 9x9, phase 1 end (job 2) | 633.6 s | | | | | 19,225 |
| 13x13 (1,483), at 181 s | 181.4 s | 181.2 s (99.9%) | 694 | 0.261 | 44 | 1,051 |
| full (2,563), at 382 s | 381.7 s | 381.4 s (99.9%) | 506 | 0.754 | 45 | 641 |

The seconds per call follow `terms^2` of the hub classes (61, 309, 505, 1,041, 1,769 terms): 0.00099 s x
(505/61)^2 = 0.068 s against the measured 0.062 s; x (1,769/61)^2 = 0.83 s against 0.754 s. Phase 1 of the
9x9 is 633.6 s against mini 9.45 s: 67x, and (505/61)^2 = 68.5.

| rank | cause | share | evidence |
|---|---|---|---|
| 1 | `row_extra` -> `argmin_sum` and `exact`/`lower` over duplicated goal terms | 98.5 to 99.9% of the search | table above; merging the terms removes it (section 4: 18.6 s to 0.26 s on mini) |
| 2 | The node budget does not charge that work (1 node per 64 moves, 22 to 45 moves per call) | the multiplier: 400,000 units are 19,000 branch nodes and about 10,000 `row_extra` calls | counters; a budget of 1,000 nodes ends in 0.2 s on mini but, on the big decks, refuses with `mesh.iia_node_budget` before any feasible point (0.25 to 0.75 s, jobs 4: 9x9, 13x13, full, 7x7): a small budget is not a safe guard |
| 3 | Nothing is proven: `exhausted = true` on every deck, so both phases (free, then capped) spend the whole budget | x2 | the same answer is already there at 1,000 nodes on mini, 4x4 and 5x5 (hashes below) |
| 4 | The branch and bound is a product, not a decomposition: 702 of 723 classes (full: 2,502 of 2,563) are in exactly one row; after the 21 (61) hub classes are fixed the rows are independent, but the dfs enumerates their alternatives jointly | why 3 never ends | structure, section 2; the root bound with hubs at their own optimum and rows relaxed is 18% below the production sum (`decomp_proto.py`, `ROOT_ONLY=1`: mini 758.3 against 937.5; 9x9 6,793.9 against 8,306.6), so the hubs are coupled (pure-hub rows such as `n(goal 0.34) = n(0.28) + n(0.06)` force them off their own optimum) and optimality is not shown by that bound |
| not a cause | number of components (one giant; the rest have no row), a slow pivot rule or cycling (there is no simplex: integer propagation and branch and bound), dense rows (longest row 19 terms), growing numbers (coefficients +-1) | | |

Toggles on the mini dump (job 3, one thread, default budget; `legs.sh toggles`):

| toggle | solve | hash | reading |
|---|---|---|---|
| none | 18.90 s | `3a22805a88799804` | |
| goals dropped (every class goal 1) | 1.19 s | `bd591b577fa61c07` | a different problem; the goals carry the cost |
| all sum rows dropped | 0.003 s | `693048b1d93af247` | they are the only rows; no component is left |
| sweep sum rows dropped | 0.003 s | the same | all sum rows are the sweep rows of w68 item 4 (columns of different edge counts); there are no others in this problem |
| preference goals dropped | 18.90 s | the base | none are present |
| node budget 1,000 / 5,000 / 25,000 / 100,000 / 400,000 | 0.20 / 0.42 / 1.47 / 4.99 / 18.90 s | all the base | time is linear in the budget; the answer does not change |

So the sum rows (item 4 of w68) are what makes the problem one component, but they do not make it slow: with the
goal terms merged the same rows solve in 0.26 s. The columns of different edge counts are not a defect.

Exponents. Calls per phase are fixed by the budget (about 10,000); the cost of a call is quadratic in the terms of a hub
class, which are the pins of the lattice. Measured phase-1 or total solve times (stock, one thread):

| deck | 4x4 | 5x5 | 7x7 | 9x9 |
|---|---|---|---|---|
| solve, 2 phases (c3-standard-4, job 6, 3 rounds) | 58.7 s | 126.5 s | 438.1 s | 1,322 s (job 4, other processes alongside) |

5x5 to 7x7: exponent 3.7; 5x5 to 9x9 with 2 x 633.6 s: 3.9. **Time ~ N^4 in the pins per side (terms^2, terms ~ N^2), and
~ classes^2 of the giant component** (87 to 723 classes: 2.0). For the full deck the same law gives the 4.5 h of section 0.
Not done: a `perf` profile (the `perf record` of job 3 captured samples, but its report step was cut by the leg's time cap; the
counters are inside the function and agree with wall to 0.1 to 1.5%).

## 4. Remedy measured: merge identical goal terms (bit-identical)

`iia-dedup.patch` (uncommitted, on top of `iia-prof.patch`): `Local` keeps, per class, the distinct goal values and
their multiplicities; `exact`, `lower` and `argmin_sum` loop over those (`sum += weight x key`, an exact
integer product, the maximum unchanged); `eps()` still counts the original terms and everything outside the hot
path (leaf comparison, polish) is untouched. Switch `SM_IIA_DEDUP=1`; stock and dedup are interleaved in one
job, 3 rounds, one thread, `--profile smart-mesh --backend gce --machine c3-standard-4` (job
`20261216-170523-w69-solve-profile-6`, a c3-standard-4 because the c3-standard-8 quota was full; the two sides
share the machine, so the ratio holds; absolute seconds are not comparable with the c3-standard-8 jobs above).

| deck | stock (3 rounds) | dedup (3 rounds) | speed up | answer hash, stock = dedup |
|---|---|---|---|---|
| mini | 18.61, 18.62, 18.62 s | 0.263, 0.263, 0.263 s | 71x | `3a22805a88799804` equal in all rounds |
| 4x4 | 58.76, 58.75, 58.72 s | 0.360, 0.359, 0.360 s | 163x | `b1ef6dbe99c1b5f6` |
| 5x5 | 126.60, 126.55, 126.52 s | 0.401, 0.400, 0.413 s | 316x | `bc4fb1875dd00419` |
| 7x7 | 438.0, 438.0, 438.3 s | 0.574, 0.574, 0.575 s | 763x | `879c031506b15cba` |
| 9x9 | 1,322 s (job 4) | 0.877 s | | `bc4191f478255a62` (job 4 stock, job 6 dedup: equal) |
| 13x13 | not finished (cap) | 1.606 s | | `4d049a8384c66ab0` |
| full | not finished (estimate 16,000 s) | **2.613 s** | | `80bb97c96ea5c479` |

For the two decks that stock cannot finish there is no stock hash to compare; the equality on the six decks that
finish, and the construction (the quantities `exact`, `lower`, `argmin_sum` return are equal as integers: a sum of `m`
equal integers is `m` times one), are the evidence. After the merge the full deck spends 0.08 s in `row_extra`
(10,671 calls), 1.2 s in phase 1 and 1.05 s in phase 2; what is left is the copy of the domain per child
(`domcopy` 53 million elements per phase) and `lb`/`ex` over all variables per node. Both phases still exhaust the
node budget (`exhausted-with-incumbent`): the answer is the same unproven incumbent as today, polished.

Reproducer: `reproducer-mini-component.json.gz` (the giant component of the mini fixture, 87 classes, 23 rows, 701
goal terms, 26 KB) with `repro.sh`: stock 18.6 s, `--max-nodes 25000` 1.5 s with the same profile, dedup 0.26 s.

## 5. Ranked remedies and the ONE follow-up task

| rank | remedy | effect (measured) | answers |
|---|---|---|---|
| 1 | Merge identical goal terms per class into `(goal, multiplicity)` in `Local` (`exact`, `lower`, `argmin_sum`, and `moved_pairs`/`window_of` where they loop over terms) | full deck 16,000 s (est.) to 2.6 s; 9x9 1,322 s to 0.9 s | **bit-identical** (same integers); equal hashes on 6 decks; no pin or hash of another crate can move, because any plan whose solve finishes today gets the same answer |
| 2 | Charge `row_extra` to the node budget by what it evaluates (terms x candidates), not by heap moves | makes the budget a real bound for any future input with many distinct goals | **pin-moving** for components that exhaust the budget (the explored tree changes); a guard, not a remedy; do not mix with 1 |
| 3 | Condition on the hub classes and solve the independent rows exactly (convex separable allocation under one equality, per row) | the only change that can end the search with a proof; not needed for speed after 1 | answers can change where today's unproven incumbent is not optimal (the root bound gap of 18% is not closed, so this is not measured); needs its own exactness tests; later, only if wanted |

**Follow-up task SOLVE-DEDUP (owner: `crates/sm-sizing` only, no contract change):**
1. In `iia.rs`, `Local` stores `(goal, multiplicity)` per class (sorted by value, equal bits merged) in the arrays
   `d_off/d_goals/d_wt` of the patch, and `exact`, `lower`, `argmin_sum`, `window_of` use them. `eps()` keeps counting the original
   terms (tie tolerance of the quantized sums unchanged). The leaf comparison and the polish may keep expanding terms
   (they run per leaf, not per node) or use the weights; either is exact.
2. Tests: (a) a unit test with a class of 1,000 identical goals in a 3-row problem: same counts as the expanded
   problem solved by the old arithmetic (keep the old `exact` as a test-only reference) and a wall bound of
   seconds; (b) the extracted component `reproducer-mini-component.json.gz` as a test fixture (26 KB, public deck) with the
   hash of the answer (correction at the W6-9 combine: the fixture's replay hash is `1ef156146a6d32d0`;
   `3a22805a88799804` is that of the whole mini dump; the test of SOLVE-FIX pins its own FNV-1a `1d8871bc2aa9c4c9`, section 7); (c) the existing optimality and preference tests unchanged. A test
   that asserts that hash goes in `tools/ci/onethread.txt` (1 thread against N).
3. Expected pins: none moves (the answers are equal). `tools/platform/expected.txt`, `census-base.txt` and the intake
   manifest: no row should move; the BEAVRS intake rows may change verdict only because they get past `plan.solve`.
4. Then re-run the full deck plan (`mk.py --size thick:0.25:0.00035:0.65 --hz 10 --strategy prism --post run`) once to see
   the next stage that stops it; this report does not know what comes after the solve (the replay stops at the solver).
5. Not in this task: ranks 2 and 3. If the follow-up wants a bound on effort as a guard against hanging, it is rank 2 and
   moves pins; do it separately with its own list of moved rows.

## 6. Open

- The full-deck stock solve was not run to the end (about 4.5 h estimated from the per-call cost and the call count).
- `perf` data: captured for 9x9 (12.8 MB) but not reported (the report step lost the time cap of the leg); the counters replace it.
- The harness's own component count (`iia_replay`, line "heavy components") counts rowless 2-class pairs
  differently from the solver (`heavy=1`); the table above uses the solver's `COMPS` line.
- `decomp_proto.py` is an unfinished prototype of rank 3: its root bound works (`ROOT_ONLY=1`); its hub search is too slow in
  Python without a good incumbent and was not used for any claim.
- The reproducer file was written by `--comp 0 --extract` of job 3 and used by `repro.sh`, but `repro.sh` itself was NOT run: its job (`20261216-180114-w69-solve-repro`) waited more than 20 minutes in the quota and was cancelled. The numbers quoted for it (18.6 s, 1.5 s, 0.26 s) are those of the same component inside the full mini dump (job 3 toggles, job 6 dedup).
- Jobs: 1 failed (script), 2 cancelled during the 9x9, 5 cancelled (queue); 3, 4, 6 are the data.

## 7. Update: SOLVE-FIX (W6-9)

Commit chain on `w69/SOLVE-FIX-1` (base `ef4579b5`). Owner `crates/sm-sizing` only; nothing outside it except this section and the
files in `docs/design/w6/profile-solve/` (`fixlegs.sh`, `fix-iia.patch`).

**Change.**
1. `Local` keeps, per class, its distinct goals with multiplicities (`d_off`, `d_goals`, `d_wt`; equal bit patterns merged). `exact`
   and `lower` sum `k * w` over them, `argmin_sum` tries the candidate counts of the distinct goals. This is the same integer
   arithmetic: `k` repeated `w` times add to `k * w`, the maximum is unchanged, and `argmin_sum` picks by the total order
   `(sum, count)`, so repeated or reordered candidates cannot change its result. `eps()` still counts the original terms, the leaf
   comparison and the polish still expand terms (they run per leaf). The node accounting is untouched (heap moves, one node per 64), so the
   search tree is the same: the counters of the reproducer (nodes, `row_extra` calls, moves) equal the stock ones.
2. Effort guard `IiaSolver::max_steps` (default `DEFAULT_MAX_STEPS = 2e10`, `with_max_steps`). Steps are goal-term evaluations
   (`argmin_sum`: candidates x distinct terms; row moves: two evaluations per heap push, plus one per move). It counts work, never
   time, and it is per search, so a component's refusal does not depend on the thread count. Past it the solve returns
   `Infeasible` whose reason starts with `mesh.iia_effort` ([`CODE_EFFORT`]), gives the size of the component (classes, rows),
   names its rows as constraints and the entities of its first class. It is the node budget's twin for work the node budget does not
   bound (rank 2 of section 5 changed the node accounting and moved pins; this does not). `peak_steps()` / `reset_peak_steps()` (calling
   thread) and `SM_IIA_STEPS=1` (stderr line per search) are diagnostics for setting the guard; they change no answer.

**Tests** (`tests/it/reproducer.rs`, `tests/it/dedup.rs`; the 366 KB dump of the reproducer is `tests/data/mini-giant-component.json`).
- The real mini component gives the stock answer: FNV-1a of the answer `1d8871bc2aa9c4c9`, pinned from a run of the stock `iia.rs`
  (7.67 s release) and equal for the new code (0.13 s release). (The hash of the SOLVE-PROFILE text, `3a22805a88799804`, is of the
  whole mini dump with another function; the replay hash `1ef156146a6d32d0` is that of the replay harness.)
- 1,000 identical goals on a hub class of a 13-class problem: the analytic optimum (hub 12, the others 1); the largest deviation is minimized before
  the sum (hub 36, others 3); goals one ulp apart on half the terms give the same answer as identical ones.
- An infeasible hub (Hard 5 against a row that needs 12) names the sum row and the fixed count.
- The guard: half the measured effort refuses with `mesh.iia_effort`, the measured effort passes (the count is exact), the refusal is equal at 1 and 4 threads,
  the default guard is at least 1,000 times the effort of the reproducer.
- Optimality against brute force, preference and lattice tests unchanged and green.

Pins moved inside sm-sizing: none. Pins outside: none expected (answers equal by construction); the BEAVRS intake rows may change verdict only
because they get past `plan.solve`.

**Measurements: not in this section yet.** The gce queue was full (8 of 8 slots, 19 to 21 jobs ahead, slots held by jobs capped at 240 to
480 min) for the whole session. Submitted and still queued when the worker returned: `20261216-183601-w69-solvefix-legs`
(c3-standard-8, `--time-cap 120`: `fixlegs.sh build full exit`, the full deck solve with the effort trace and the 17x17 exit test old
against new, 3 interleaved rounds) and `20261216-192247-w69-solvefix-crates4` (c3d-standard-4, `run.sh crates sm-sizing`; the first,
c3d-standard-8, was cancelled to fit the free CPUs and did not run). Until they run, the evidence is local: the reproducer (stock 7.67 s,
new 0.13 s, same answer hash), the new tests, and clippy with `-D warnings` on `sm-sizing` all targets.
