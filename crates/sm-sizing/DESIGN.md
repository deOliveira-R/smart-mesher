# sm-sizing

Production interval matching, corner picking, size fields and auto size for the smart-mesh
meshing driver (W2 task T3). The crate implements `sm-scheme-api` traits only (`IntervalSolver`,
`CornerPicker`, `SizeField`); it registers no ops or layers and depends on no scheme crate. The
mesher receives it through `MesherConfig` injection.

## Positioning

Similar to Cubit's interval assignment (IIA: an integer program over curve intervals with
firmness, equal-sum rows and a lexicographic min-max objective), but different in how the answer
is certified. Cubit's solver is a heuristic ("global optimality is not guaranteed"). `IiaSolver`
is an exact integer branch and bound on the same constraint family with a *fully specified*,
tie-free objective, so the result is the unique minimizer: independent of thread count,
constraint order and component order, and checkable against exhaustive enumeration. That gives
reproducible meshes (a hard requirement for the timeline/replay design) and lets the test suite
prove optimality instead of sampling it. `AnglePicker` is Cubit's End/Side/Corner/Reversal typing
with an exact "fewest changes" repair instead of a greedy one.

## Interval solver (`IiaSolver`)

Objective (plan T3), lexicographic, over all goal terms `|n - g| / g`:

1. the maximum relative deviation,
2. the sum of relative deviations,
3. the smallest count vector in ascending edge order.

Reduction:

* `x - y = 0` rows merge edges into classes (named by their lowest edge). A class with a `Hard`
  count is fixed and has no term. Otherwise its terms are its `Soft` counts if any, else its
  `Goal`s and default-firmness counts, else the implicit goal 1. Soft therefore beats default
  with no arbitrary weight (the reference solver's 10x is not used).
* Remaining `Linear` rows become integer rows over classes; `EvenSum` rows become parity rows
  over the classes of odd multiplicity. Rows that reduce to nothing hold for every assignment.
* Components are the connected sets of classes sharing a row (hypergraph, not just pairs).

Exactness:

* Deviations are quantized to integers, `round(|n-g|/g * 2^40)`, so maxima and sums can be
  bounded in exact integers. Each key carries rounding noise, so key sums closer than the number
  of terms are compared exactly (double-double, `compare_deviation_sums`) and a real tie goes to
  the smallest vector (goals 10, 20, 20 are flat on [10, 20]: the answer is 10). No
  floating-point LP is used anywhere, so there is nothing to verify
  after the fact; the final assignment is nevertheless re-checked against every constraint in
  integer arithmetic (`first_violation`).
* Search: depth-first over classes in lowest-edge order, values tried outward from the minimizer
  of the max deviation, pruned by (a) interval bound propagation on every row, (b) parity
  propagation, (c) the objective lower bound against the incumbent (the max term, the sum term
  and the already-fixed prefix of the vector), and (d) for components of more than 12 classes, a
  row-aware sum bound on the four densest rows (cheapest unit moves that repair a violated
  `<=`/`>=` row from the goal-nearest point; a relaxation, so valid under rounding noise).
* Domains are windowed by a deviation cap `D`, whose windowed optimum is the global optimum as
  soon as one feasible point exists inside it. Small components step `D = 0.5, 1, 2, ... 2^40`.
  Larger ones bisect for the smallest `D` whose windows survive propagation, then grow it by
  factors `1 + 2^(l-6)`; a window is searched only after a feasibility-only search (smallest
  domain first, three value orders) finds a point in it, which also seeds the incumbent.
* A search that exhausts its budget with no incumbent runs the feasibility pass before giving
  up; only a completed search, a single violated row or a contradicting row pair proves
  infeasibility. The row-pair proof runs at the root: rows that share a class are combined with
  multipliers up to 3 and compared with the domain bounds in exact integers (so `sum_all <= 50`
  against `sum_odd >= 40` is refused at once, naming both rows).
* Every exhausted incumbent (phase 1 and phase 2, search or reference) goes through a local
  polish: `+-1` single moves and `+-1` pair moves between classes sharing a row, accepted only
  when all rows hold exactly and `(max, sum, vector)` strictly improves, to a fixed point.
* The max term couples components, so there are two phases: each component finds its optimum
  and thereby `D*`, the global maximum; components strictly below `D*` are then re-solved for
  (sum, vector) under the cap `D*`. The brute-force proptest found this: independent per-component
  optimization is wrong for this objective.

Parallelism and determinism: components are solved with rayon and collected in component order.
Tests compare 1 against N threads, repeated runs and permuted constraint order.

Limits and fallback: a component that exhausts `max_nodes` (400 000) search nodes goes to
`ReferenceIntervalSolver` restricted to that component, and the better of its answer and the
search incumbent is polished and returned (not proven optimal). A component over
`max_component_classes` (512) classes is also given to the reference solver first, and its
verified answer is kept when it has one: that keeps every plan that existed before large
components were searched bit-identical (`reference_first`). When the reference solver finds
nothing for it, the search runs on it under the same node budget, up to `max_search_classes`
(16 384); a component above that is refused. W6-2 IIA: before, the 512 gate was the end of the
line, and the lattice decks (one component of `3 n^2 + 2 n` classes: 533 at n = 13, 901 at
n = 17) were refused with "feasibility unproven" although the search plans them in seconds.
Cost is linear in classes at a fixed node budget: about 10 CPU ms per class (table in the W6-2
IIA report; `benches/lattice.rs` reproduces it). When a budget stops the solve with no
assignment the refusal is coded (`mesh.iia_node_budget`, `mesh.iia_component_size`; see
`ERRORS.md`) and names the cap and its value. No solution gives `Infeasible` with the
constraint ids and edges involved. A node-budget overrun in phase 2 keeps the phase-1 values
(feasible, optimal in the maximum only).

Measured on the pin-lattice problem (`benches/lattice.rs`, one component, release build, user
CPU seconds of one solve, loaded laptop so read them as upper bounds; `max_nodes` 400 000):

| n | classes | CPU s | ms per class | max rel. deviation | mean | circle counts (ordinary pins) |
|---|---|---|---|---|---|---|
| 9 | 261 | 3.0 | 11.4 | 0.4429 | 0.386 | 46 on 76 of 81 |
| 13 | 533 | 5.7 | 10.6 | 0.4429 | 0.392 | 46 on 164 of 169 |
| 17 | 901 | 9.2 | 10.2 | 0.4429 | 0.395 | 46 on 284 of 289 |
| 21 | 1365 | 13.3 | 9.7 | | | |
| 25 | 1925 | 18.4 | 9.6 | 0.4429 | 0.398 | 46 on 620 of 625 |
| 33 | 3333 | 31.8 | 9.5 | | | |
| 41 | 5125 | 50.4 | 9.8 | | | |
| 57 | 9861 | 95.4 | 9.7 | | | |

Cost is linear in classes (about 10 CPU ms per class), quality is flat in n: the maximum
deviation is the same at every size and ordinary pins agree with each other. Every one of these
solves ends as a budget-exhausted, polished incumbent (the status the 261-class component
already had), not a proven optimum. No decomposition is done: the maximum deviation couples all
pins of a lattice, and the answer of a coupled component cannot be assembled from parts.

Infeasibility reports name the constraints (hard counts, ranges and merge rows of the involved
classes, plus the violated row) and the edges involved, never relaxing a hard count.

## Corner picker (`AnglePicker`)

Classes by interior angle: `End <= 135 deg`, `Side < 225`, `Corner < 315`, else `Reversal`.
`Map`/`Ends(n)` allow only End and Side (corner sum `n`); `Submap` allows all four (sum 4);
`Free` just classifies. Requests: `Hard` pins a corner; `Soft` and default requests start the
corner at the requested type with change cost 2 and 1.

An exact DP over the corner sum minimizes (weighted number of changed corners, total angular
distance to the nominal angles). Ties go to the lowest vertex id (the corner that is adjusted),
then to the type order. A hard type forbidden by the rule, or an unreachable sum, is an
`Infeasible` carrying the face, the constraint ids and the hard requests. Logical sides are cut
and oriented exactly as the reference picker does; a test pins equality with it.

Weighting deviation from plan T3 ("changes the fewest types"): the primary key is the *weighted*
change cost (soft request 2, others 1), not the plain number of changed types. A repair may
therefore change two unrequested corners (cost 2) instead of one soft corner (cost 2) when the
angular tie-break prefers it. Distances are quantized to 2^-24 rad so float noise cannot flip
ties on symmetric faces.

## Size fields and auto size

`size_field`: `Constant` through the contract builder; `"linear"` and `"geometric"` interpolate
between two points (clamped projection), `"bias"` is the continuous geometric series
`h0 + (ratio - 1) s` along an axis. Parameters are validated; failures are `BadParams`.

`auto_size`: `clamp(0.01 d 2^((f-1)/2), l_min/4, d/2)` with `d` the bounding-box diagonal and
`l_min` the shortest edge of the selection (cubit-meshing-semantics section 2). Non-decreasing in
`f`; on a unit cube factors 1 to 8 give exactly 0.25.

## Performance

`cargo bench -p sm-sizing --bench solver` (criterion, release, development container, median):

| problem | `IiaSolver` | `ReferenceIntervalSolver` |
|---|---|---|
| 5000 independent quad faces (20 000 edges, parallel components) | 16.3 ms | 29.8 ms |
| 200 faces, 8 of them coupled by one `>=` row | 0.91 ms | 0.15 ms |
| 12 faces all coupled by one `>=` row (one 12-class branch and bound) | 7.0 ms | 0.010 ms |

The exact solver is faster than the reference on the structured case that real meshing produces
(many small components) and pays for optimality on coupled components, where the reference
returns a feasible but not optimal point. Coupled rows are rare outside user constraints.

## Tests

* `tests/it/optimality.rs`: seeded proptests (5 seeds; 400 cases each in debug, 3000 in release)
  against exhaustive enumeration, with a generator that makes multi-goal classes (pair merges,
  Goal plus Fixed on one edge) and single-variable rows that let propagation fix variables:
  bounded (up to 5 variables, counts up to 8) and unbounded (up to 4 variables, enumeration
  limit 20, kept only where that box provably holds the optimum); regression tests for three
  optimality bugs; and a larger-system property against the reference solver.
* `tests/it/lattice.rs`: the pin-lattice problem (`tests/common/pin_lattice.rs`, the structure
  and goals of the generated decks): plans at n = 11 and 13 equal for 1 and N threads and on a
  second run, the search path against the reference solver, and both coded refusals each with
  a neighbour that plans.
* `tests/iia.rs`: acceptance rows, stub-scenario agreement with the reference, determinism.
* `tests/it/picker.rs`, `tests/it/fields.rs`: analytic checks.

## Known gaps

* A component beyond 512 classes or 400 000 nodes is solved heuristically. Its maximum deviation
  can be larger than the true optimum, and that inflated global `D*` relaxes the sum
  minimization of every other component in phase 2. The result is still feasible and verified,
  but the exact components are then optimal only for the `D*` the heuristic one induced.
* A component that runs out of nodes returns the best of a feasibility-only point (seeding
  the search), the search incumbent and the reference answer, then polished (1- and 2-move
  locally optimal); a dense `>=` and `<=` pair over ~30 classes (the `dense30` regression)
  still leaves the exact regime, but is feasible and verified. Measured optimality gap on the
  exhausted path (release, default 400 000 nodes, about 1.2 s): `dense30` max 13/19 (unchanged),
  sum of deviations 18.05 before the polish and 14.2758 after; the 40-class variant (sum <= 140,
  odd >= 90) max 0.8214 before and 0.8148 after (the best known), sum 15.9019. Searching with
  10x and 100x the node budget returns the same vectors (14.2758 and 15.9019), so the polished
  answer is the best known, but it is still not proven optimal.
  The polish keeps running row sums, so the row check of one move evaluation costs the moved
  variables' row occurrences, not the row lengths. A move that lands in the tie zone (same
  maximum, sums within `eps`) still rebuilds the term lists for the exact comparison, which is
  O(total terms); it is kept that way because the double-double sum must be taken in the same
  order as before for the answers to stay bit-identical. So `POLISH_EVALS` bounds the work
  tightly outside the tie zone only. The leaf tie comparison reuses pooled buffers, and the
  search leaf no longer allocates. Answers are bit-identical to before (dense30, pinned in
  `tests/iia.rs`; the 40-class variant and a 512-class dense pair were pinned before and
  after). Release CPU time (user) of those three solves together: 15.7 s before, 15.4 s after,
  measured under host load and not isolating the polish: the default-budget search dominates
  all three, so this is not evidence of a polish speed-up. A single dense `<=` or `>=` row over
  30 classes with varied goals is solved exactly in
  microseconds (bisected window plus row-aware bound); with many equal goals the exact-key
  ties make the lexicographic tie-break exhaust the budget (a feasible answer is returned).
* The B&B variable ordering was not changed to reach the polish's 1- and 2-moves itself: only
  the post-search polish does. An equality row whose coefficient gcd does not divide its
  right-hand side (e.g. `sum(2 x_odd) = 81`) is proven infeasible at the root, naming that row.
* When the search gives up and the reference solver also finds nothing, the error is coded
  (`mesh.iia_node_budget`, `mesh.iia_component_size`) and says "feasibility unproven"; it does
  not claim infeasibility.
* Hard-fixed classes contribute no goal term, and a class with any Soft count ignores its Goal
  terms (see the module docs); both can change the argmin compared with an "all goals" reading.
* The picker weights a soft change 2 and other changes 1 (see above).
* With the `l_min / 4` floor, `auto_size` factors 1..8 give the same size on a unit cube (the
  floor binds), as cubit-meshing-semantics section 2 implies.
