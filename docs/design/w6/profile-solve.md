# W6-9 SOLVE-PROFILE: why the full BEAVRS deck sits in `plan.solve`

Task: ruling F16 item 7. Base `f258746a` (fix 1 merged). Public decks only (the corpus BEAVRS, the repo
fixture `ref_beavrs_mini3x3`, and `gen_deck.py` windows of the corpus deck). No library code is committed:
the instrumentation and the replay harness are uncommitted patches in `docs/design/w6/profile-solve/`.

## 0. Short answer

1. **99.7% of the time is one function, `Search::row_extra` (crates/sm-sizing/src/iia.rs), and its cost is
   quadratic in the number of identical goal terms of a hub class.** `row_extra` (the row-aware sum bound)
   calls `argmin_sum` for every variable of the four longest rows; `argmin_sum` tries `4 x terms` candidate
   counts and evaluates each with `exact`, which loops over all `terms` goal terms of the class. A class
   shared by all pins of the lattice has one goal term per copy of the pin: 61 in the 3x3 fixture, 505 in
   the 9x9, 1,769 in the full deck. The terms are bit-identical floats (checked: 20,275 terms, 2,563 distinct
   values on the full deck). `row_extra` time per call: 62 ms (9x9), 260 ms (13x13), 760 ms (full).
2. **The node budget does not bound this.** `row_extra` is charged one node per 64 heap moves
   (`heap.len()/64 + 1`), about 45 moves per call, so a call costs about one budget unit while it takes
   0.06 to 0.76 s. The budget of 400,000 nodes is spent in 19,000 branch nodes (9x9) and every component
   exhausts it: nothing is ever proven optimal, and the answer is the incumbent polished.
3. **There is one giant component, not many.** The deck has 13,430 classes; 10,867 are rowless, 919 are
   components of 2 to 3 classes, and ONE component has 2,563 classes and 649 rows (the sweep sum rows of the
   columns with different edge counts all share the axial layer classes of every pin). The solve runs two
   phases (the free solve, then the capped re-solve of the unproven component), each spends the whole budget:
   `time = 2 x calls x cost-per-call`.
4. Estimated full-deck solve with the current code: about 9,000 `row_extra` calls per phase at 0.76 s, two
   phases: **about 3.8 hours** (not run to the end; the 3,000 s of w68 and the 1,500 s legs here are all
   inside the first phase). Measured exponents below.
5. Remedy 1 (merge identical goal terms into `(goal, multiplicity)`, same integer arithmetic) is
   bit-identical by construction; see section 4 for its measurement. Remedy 2 (condition on the 61 hub
   classes, then every row is independent) is the algorithmic fix of the search itself.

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

| deck (dump) | edges | classes | components | heavy | giant: classes / rows / hubs | goal terms in giant | max terms of a class |
|---|---|---|---|---|---|---|---|
| mini 3x3 assemblies | 2,562 | 456 | 370 | 1 | 87 / 23 / 17 | 701 | 61 |
| 4x4 pins | 4,731 | 843 | 698 | 1 | 146 / 31 / 17 | 1,200 | 105 |
| 5x5 | 7,262 | 1,300 | 1,074 | 1 | 227 / 49 / 17 | 1,847 | 161 |
| 7x7 | 13,010 | 2,001 | ... | 1 | 435 / 121 / 29 | | 309 |
| 9x9 (3,371 volumes) | 21,294 | 3,822 | 3,100 | 1 | 723 / 161 / 21 | 5,795 | 505 |
| 13x13 (7,003) | 46,718 | 8,404 | 6,922 | 1 | 1,483 / 409 / 61 | | 1,041 |
| full deck (12,043) | 74,542 | 13,430 | 10,868 | 1 | 2,563 / 649 / 61 | 20,275 | 1,769 |

(A "hub" is a class that occurs in more than one row. The 7x7 total classes is from the 4x4 to 9x9 trend;
I did not keep the line.) Row shapes (plus-terms, minus-terms): (15 to 17, 2) are a 15-layer pin column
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

Counters of the heartbeat lines (job 3, `replay-*/iia-*.prof`), seconds spent inside `row_extra` against wall:

| deck | wall of the dfs | in `row_extra` | calls | s per call | dfs nodes | candidates |
|---|---|---|---|---|---|---|
| mini | 9.15 | 9.1 | | | 19,008 | |
| 7x7 | 223.7 | 223.2 (99.8%) | 9,620 | 0.023 | 18,010 | 362,702 |
| 9x9 | 633.1 | 99.9% (120 s: 119.88 of 120.1) | 643 per 40 s | 0.062 | 19,225 | |
| 13x13 | (running at 181 s) | 181.16 of 181.4 | 694 | 0.26 | 1,051 | 15,475 |
| full | (running at 381 s) | 381.41 of 381.7 | 506 | 0.76 | 641 | 6,950 |

| rank | cause | share of the solve | evidence |
|---|---|---|---|
| 1 | `row_extra` -> `argmin_sum` and `exact` over duplicated goal terms | 99.7 to 99.9% | counters above; cost per call scales with `terms^2`: 505^2 / 61^2 = 68.5 against 633 s / 9.15 s = 69.2 (mini against 9x9) |
| 2 | The budget does not charge that work (1 node per 64 moves, 45 moves per call) | multiplies 1 by the number of calls | 400,000 budget units are 19,000 branch nodes and 9,600 `row_extra` calls |
| 3 | Search never proves optimality, so both phases always spend the whole budget | x2 (phase 1 and phase 2) | `exhausted = true` in every deck; the same answer is found at 1,000 nodes on mini, 4x4 and 5x5 (hashes `3a22805a88799804`, `b1ef6dbe99c1b5f6`, `bc4fb1875dd00419` at 1,000 and at 400,000 nodes) |
| 4 | The search is a product, not a decomposition: after the hubs are fixed the 161 (full: 649) rows are independent, but the dfs enumerates their alternatives jointly | why 3 never ends | structure above: 702 of 723 classes in one row each |
| not a cause | number of components (one giant, 919 tiny ones solve at once), slow pivot rule or cycling (there is no simplex), dense rows (max length 19), numbers growing (all coefficients +-1, counts to 1,000) | | |

Toggles on mini (job 3; `replay` on the dump, 1 thread, default budget):

| toggle | solve | hash | reading |
|---|---|---|---|
| base | 18.90 s | `3a22805a88799804` | |
| drop the goals (every class goal becomes 1) | 1.19 s | `bd591b577fa61c07` | the goals are the hardness (a different problem, answers differ) |
| drop all sum rows (`sums`) | 0.003 s | `693048b1d93af247` | they are the only rows: no component left |
| drop the sweep sum rows (`sweep-sums`) | 0.003 s | the same | all sum rows are the sweep rows of w68 item 4 |
| drop the preference goals (`pref`) | 18.90 s | the base | none are present |
| node budget 1,000 / 5,000 / 25,000 / 100,000 / 400,000 | 0.20 / 0.42 / 1.47 / 4.99 / 18.9 s | all `3a22805a88799804` | time is linear in the budget; the answer does not change |

So the sum rows of columns with different edge counts are the only rows of this problem, and without goals the
component is easy: the cost is in the evaluation of the objective over duplicated goal terms, not in the rows.

Exponents: the time of the first phase is `calls x cost per call`; the calls are fixed by the budget
(about 9,600 per phase), the cost per call is quadratic in the terms of the hub classes, which are the pins of the lattice.
So **time ~ N^4 in the pins per side** (5x5 to 9x9: 65 s to 633 s, exponent 3.9) and **~ terms^2** of a hub
(exponent 2.0 against the classes of the giant component, 87 to 723). Estimated full deck: 2 phases x 9,000 calls x
0.76 s = about 13,700 s.

Not done: a `perf` profile (job 3's `perf` leg wrote nothing; the counters are inside the function and agree
with wall to 0.1%); a full-deck run to the end (3.8 h estimate).

## 4. Remedies (ranked), bit-identity and the follow-up task

SEE THE END OF THIS FILE (to be completed with the measurements of the dedup job).
