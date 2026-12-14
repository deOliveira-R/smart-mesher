# W6-1 GOAL: the interval goal integrated to a stated error (fix C of the lattice profile)

Base `c6d3c9c5`. Ruling F6 items 2 to 5 apply: replacing `1e-10` by a looser constant is the escape; the task is the sharpened
contract. This document is for the user's decision on the bound and on the pin moves, so it states the result first. Revision 2:
the first estimator (a panel against its two halves) was fooled by kinks, which the review showed; section 3 says how, section 4
re-measures everything with the final estimator.

## 1. The contract, in one paragraph

`geom::edge_size_goal(topo, edge, field)` returns `integral ds / h` along the edge, the number of elements of size `h` that fit,
with an **estimated absolute error of at most `GOAL_TOLERANCE = 1e-4` intervals** (a rounding floor of `1e-12` of the goal applies).
What is guaranteed: the integration refines until the sum of its panel error estimates is within the tolerance, or says it could not
(depth cap 2^-32 of a smooth piece, evaluation cap 2^20): then `edge_size_goal` is a **typed `SchemeError::Input` naming the edge,
the estimated error and the evaluations used**, never a silent estimate. What is tested: on seeded random kinks of the shape size
fields have (`h = a + b|x - c|`, and the same capped by a plateau, closed forms), the true error never exceeded 0.45 of the tolerance
asked, over 1e5 kinks and 3e4 capped cones at each of 1e-2, 1e-4 and 1e-6. **Jumps** (a step of `h` at a region boundary,
added at the combine after the review): the margin is thinner. On 3,000 seeded random steps per tolerance (1e-2, 1e-3, 1e-4, 1e-6;
edge length 1 to 100, size ratio up to 1e4, half of them 10^-j from a seed panel end; test
`goal::random_jumps_meet_the_bound_or_report_the_cap`) the true error of a converged report reached 0.84 of the tolerance (the
review's probe, 5e4 per tolerance: 0.92), never above it. A jump `D = |1/h1 - 1/h2|` on an edge of length `L` keeps an error of
about the panel width times `D`, so it reaches the depth cap when `L D / tol` is of order `2^32`: 17 of 3,000 at 1e-4 and 382 at
1e-6 were capped (all with `L D / tol` above 4e10; none at 1e-2 or 1e-3), each reported as capped and so a typed error from
`edge_size_goal`, never a silent value. At the default 1e-4 that needs `L D` above about 4e6, i.e. an edge with millions of
intervals (goals of 6e6 and more in these cases). **But the refusal there is of a correct value:** all 17 capped cases at 1e-4
(and 292 of the 382 at 1e-6) had a true error within the tolerance; the estimate, not the value, failed to converge. By F4 rule 2
a refusal should not replace a correct `Ok`, so this goes to the user with the bound (extreme regime, no deck near it). The
threshold `L D / tol > 1e10` the test asserts for a cap is empirical (observed minimum 4.3e10 with these seeds), not derived.
What is **not** guaranteed: the error is estimated by
sampling, so a feature of the size field narrower than the sampling can be missed with no sign in the report (the sampling is 4
panels of 5 nodes per smooth piece of the curve, refined where the samples show variation). Measured in 7: a cone-shaped feature
of half-width 1/100 of a piece or more was never missed; at 1/200 about 19% of placements were; a plateau of 3% of the edge was
never missed, one of 1% about 19% of the time. The old code has the same blind spot, and more (section 3). Signature of
`edge_size_goal` and the planner call site are unchanged. New public items in the frozen `sm-scheme-api`: `geom::GOAL_TOLERANCE`,
`geom::SizeGoal { goal, error, tolerance, evaluations, capped }` (+ `is_converged()`), and
`geom::edge_size_goal_within(topo, edge, field, tol) -> Result<SizeGoal>` (explicit tolerance and a report).

## 2. What error in a goal can change a plan (derivation)

Consumers: `IntervalConstraint::Goal { edge, goal }` (problem.rs) is read by two solvers, both through the relative deviation
`|n - g| / g` of an integer count `n`.

* `IiaSolver` (sm-sizing `iia.rs`, what `sm-cli` runs): minimizes lexicographically (1) the largest `|n - g| / g` over all goal terms,
  (2) their sum, (3) the smallest count vector. Goals of edges merged in a class are separate terms.
* `ReferenceIntervalSolver` (`solve.rs`): `round(mean goal)`, then repairs rows by steps of one ranked by the same deviation.

Moving one count by one interval changes a deviation by exactly `1 / g`. An error `d` in the goal moves it by at most
`d (1 + dev) / g`, with `dev` the deviation itself (`dev <= 1` for any count that matters). So an error `d` can change the solved
plan only where two candidate plans are within about `d` intervals of a tie: a single free edge flips from `n` to `n + 1` when `g`
crosses `n + 1/2`, so its margin is `|g - (n + 1/2)|` intervals; coupled edges flip when two deviations that differ by integer
steps are within `d / g`, which is again `d` in intervals once multiplied by `g`. Two consequences:

1. **The bound is absolute, in intervals, and independent of the size of the goal.** A relative part is not needed (a goal of 10^4
   intervals and a goal of 10 have the same flipping margin in intervals); only a floor at rounding (`1e-12` of the goal) is.
2. **No fixed bound makes the plan identical for every input.** A plan flips when some exact goal lies within the error of a tie.
   The bound sets the width of that band: with goals spread over the fractional part, a fraction of about `2 d` of the *distinct*
   goals is in it. At `d = 1e-4` that is `2e-4`; the decks measured have 15 to 16 distinct goals (lattice copies share goals), the
   nearest to a half integer is 0.0038 away (mini, 17x17) or 0.035 away (generated N=3, 5).

Ties between goals that are *equal* (the 289 cells of the 17x17 are copies) are decided by the lexicographic rule and are not
affected by an error that is the same for the copies; goals of copies computed separately may differ by rounding (about 1e-13),
which was already so.

## 3. The integration, and why the first version was not enough

Composite 5-point Gauss-Legendre over the curve parameter. Each smooth piece of the curve (the curve's `breakpoints()` are piece
boundaries) starts as 4 panels. Work goes in **sweeps** over the panels from left to right. A panel is *assessed* once: its two
halves (the value that would be taken) and its four quarters are integrated, and its error estimate is `2 (d1 + d2) + hidden`:

* `d1`, the panel against the sum of its halves (the classic test);
* `d2`, each half against the sum of its own halves (the quarters);
* `hidden`, a bound on a kink or jump within the first node gap of a panel end (see below).

The panel's value is the sum of its quarters. After each sweep the estimates are summed in order; if the sum is within the tolerance
the integration is done, otherwise every panel whose estimate exceeds `tol / (number of panels)` is bisected (one must be, by
pigeonhole). Its two halves become panels of their own and are assessed; the quarters already computed are their halves, so
nothing is evaluated twice. The tolerance is not shared out in advance by width: a kink costs the depth its own error needs, not
the depth `tol * width` would need (that variant went to the depth cap on kinks of a size field with `a/b = 3e-5`).
Reaching the depth cap or the evaluation cap with panels still above the bar sets `capped`, and `error` stays above `tol`.
Sweeps, traversal and summation are in a fixed left-to-right order, so the result does not depend on threads (test: bit-identical on
repeat and with each of 12 edges on its own thread).

**Allocation.** Two `Vec`s of panels per edge (plus the seed list), reused across sweeps; no allocation per panel. They are not a
fixed stack because the bar depends on the number of panels of the whole edge, which a depth-first traversal does not know. Their
size is bounded by the evaluation cap (each assessment costs at least 22 evaluations): at most about 48,000 assessments
(2^20 / 22), and about half that many live `Leaf` entries at once, of about 376 bytes each (a `Leaf` holds two `Node`s, each
with an `Option<Halves>` of 13 values), so about 9 MB per `Vec` in the worst case (corrected at the combine; the review measured the layout).

**Why the first version failed.** It accepted a panel when `|S(halves) - S(panel)|` was small. At a kink the quadrature error of a
panel falls only as its width squared, so for one position of the kink the panel and its halves have the same error and agree while
both are wrong. Measured with the reviewer's probe (2000 seeded random kinks, `zprobe.rs.txt`, unchanged): 72 of 2000 (3.6%) at
`1e-4` reported convergence with a true error above the bound, the worst 91 times it (reported 6.1e-6, true 1.0e-3). A second,
independent failure: a kink within the first node gap of a panel end (0.047 of its width) is invisible to any comparison between a
panel and its halves, because the error, about `jump * distance^2 / 2`, is the same at every width until the panel is shorter than
`distance / 0.047`. The checks above answer the two: `d2` looks one level deeper, where the kink sits at another relative position
(the coincidence is not repeated); `hidden` uses the mismatch at the panel ends between the interpolant through the five nodes and
the integrand there (which is `jump * distance`; a smooth integrand gives a mismatch of order `w^5`, so only the part that does not
shrink when the width is halved is counted) and takes `0.025 w` times it, which is the hidden error (`mismatch * 0.047 w / 2`)
with a factor 2.

**Ablation** (`ablation.log`; 1e5 random kinks and 3e4 capped cones per tolerance, closed forms): without `d2` the true error
reaches 11,000 times the bound at 1e-2 (152 cases above the bound); without `hidden` 850 times at 1e-6 (7,954 cases); an uneven
split of the panel (a third independent test tried in between) changed nothing once `d2` and `hidden` were in, and was removed.
With the final set: no case above the bound, the worst true error is 0.45 of it. The factor 2 is a safety factor chosen from
this (the true error of the final estimator is under half the bound in every case tried, so the estimate is conservative by about
a factor 2 to 4 in the worst case, much more typically).

A smooth field costs 157 evaluations per edge (the 4 seed panels with ends: 25, and one assessment of each: 33). The old code cost 60
for a field it accepted at the first test, and 5,100 to 163,820 where it did not.

## 4. Measurements (all re-run with the final estimator)

Method. A temporary measurement hook (never committed: `measure.patch`, `meas.rs` here; built `--release`, calibrated: `old 1e-10`
on the mini is 10.3 s user here against 12.9 s in the first round) replaces the planner's goal call by one chosen by `SM_GOAL_SEL`
(`ref`, `old:<relative tol>` = the previous integrator verbatim, `new:<absolute tol>`), dumps every method's goal and evaluation
count per edge, and dumps the solved counts of the interval solver. Plans are `mesh.plan(targets: all volumes)` after explicit
`tetmesh`/`trimesh` schemes (one pass of 4,074 goals on the 17x17; no mesh is generated). Scripts: `setup.sh`, `run1.py`, `runfull.sh`,
`remeasure.sh` (what produced the `*.full` logs), `analyze.py`, `clean.py`; the sm-sizing field table is `goalmeas.rs.txt` /
`goalmeas.log`. Decks: `openmc-mini-3x3` and `openmc-assembly-17x17` at the profile's scout setting (`curvature`, tol 0.004096,
h_max 2.5878 / 4.5374); generated N=3 and N=5 (z = +-0.5) at the success setting (`thickness`, k 0.25, tol 0.00035, h_max 0.65).

Reference. For closed-form fields, the closed form. For the decks: `new` at `tol = 1e-9` with the final estimator, checked by methods
that do not use it. (i) Uniform 4096-panel Gauss on the 24 edges with the most evaluations or nearest a half integer: agrees to
3.2e-10 (mini), 5.8e-10 (17x17), 7.6e-8 (N=3). (ii) **The previous integrator is wrong on some edges, and the reference shows it.**
On N=3 and N=5 the previous code at `1e-10` returned after 60 evaluations (its 4-panel and 8-panel estimates agree) with an
error of 6.3e-4 intervals on 16 of 142 edges (48 of 378); the same edges are wrong by the same amount at `1e-8` and `1e-6`. The
final estimator refines them (1,389 evaluations). Which is right: uniform Gauss with 200,000 panels (1e6 evaluations) on two of
those edges gives 29.2370228034 against the reference 29.2370228032 (1.7e-10) and the old code's 29.2363918 (the old code is
6.3e-4 low). (The first round's reference was the first estimator and agreed with the old code on these edges: both were fooled
the same way. That is why the first round's tables said the old code was right.) The 17x17 has no `old 1e-10` value (an estimated
85 minutes).

Plan CPU is `user` seconds of the whole plan-only process, including import and size-field build (about 0.5 s on the mini and
generated decks, about 10 s on the 17x17); this round the machine was quiet (load below 60 against 800 in the first). Evaluations
are exact.

### 4.1 Per deck: evaluations per edge, error against the reference, plan CPU, plan differences

"Plan differs" = edges whose solved count differs from the plan solved with the reference goals (a) and from the plan solved with
`old 1e-10` (b). `-` = not run. "edges > 1e-3" = edges whose goal is off by more than 1e-3 intervals.

`openmc-mini-3x3`, scout setting, 142 edges, 15 distinct goals; reference mean 241, max 729 evaluations per edge

| goal method | evals mean | evals max | max error (intervals) | edges > 1e-3 | plan CPU s | (a) | (b) |
|---|---|---|---|---|---|---|---|
| old 1e-10 (present) | 9,299 | 81,900 | 2.6e-10 | 0 | 10.3 | 0 | 0 |
| old 1e-8 | 1,205 | 10,220 | 1.6e-8 | 0 | 1.71 | 0 | 0 |
| old 1e-6 | 339 | 2,540 | 6.1e-7 | 0 | 0.79 | 0 | 0 |
| old 1e-4 | 69 | 140 | 3.7e-5 | 0 | 0.50 | 0 | 0 |
| new 1e-2 | 157 | 157 | 3.7e-5 | 0 | 0.59 | 0 | 0 |
| new 1e-3 | 162 | 201 | 2.3e-5 | 0 | 0.59 | 0 | 0 |
| **new 1e-4 (default)** | 167 | 245 | 8.4e-6 | 0 | 0.61 | 0 | 0 |
| new 1e-5 | 182 | 377 | 2.7e-8 | 0 | 0.63 | 0 | 0 |
| committed code (no hook) | | | | | 0.56 | | |

generated N=3, success setting, 142 edges, 15 distinct goals; reference mean 1,746, max 11,245

| goal method | evals mean | evals max | max error | edges > 1e-3 | plan CPU s | (a) | (b) |
|---|---|---|---|---|---|---|---|
| old 1e-10 (present) | 23,774 | 163,820 | **6.3e-4 (16 edges, silent, 60 evals)** | 0 | 28.9 | 0 | 0 |
| old 1e-8 | 4,146 | 40,940 | 6.3e-4 (same 16) | 0 | 5.40 | 0 | 0 |
| old 1e-6 | 1,117 | 5,100 | 6.3e-4 (same 16) | 0 | 1.78 | 0 | 0 |
| old 1e-4 | 94 | 300 | **3.0e-3** | **16** | 0.60 | 0 | 0 |
| new 1e-2 | 784 | 5,613 | 6.3e-4 | 0 | 1.37 | 0 | 0 |
| new 1e-3 | 1,458 | 11,245 | 1.2e-4 | 0 | 2.13 | 0 | 0 |
| **new 1e-4 (default)** | 1,506 | 11,245 | 9.6e-6 | 0 | 2.17 | 0 | 0 |
| new 1e-5 | 1,553 | 11,245 | 1.5e-7 | 0 | 2.25 | 0 | 0 |
| committed code (no hook) | | | | | 1.95 | | |

generated N=5, success setting, 378 edges, 15 distinct goals; reference mean 1,827, max 11,245

| goal method | evals mean | evals max | max error | edges > 1e-3 | plan CPU s | (a) | (b) |
|---|---|---|---|---|---|---|---|
| old 1e-10 (present) | 9,410 | 163,820 | **6.3e-4 (48 edges, silent, 60 evals)** | 0 | 35.5 | 0 | 0 |
| old 1e-6 | 884 | 5,100 | 6.3e-4 (same 48) | 0 | 3.36 | 0 | 0 |
| old 1e-4 | 79 | 300 | **3.0e-3** | **48** | 1.13 | 0 | 0 |
| new 1e-2 | 854 | 5,613 | 6.3e-4 | 0 | 3.31 | 0 | 0 |
| new 1e-3 | 1,603 | 11,245 | 1.2e-4 | 0 | 8.23 | 0 | 0 |
| **new 1e-4 (default)** | 1,639 | 11,245 | 9.6e-6 | 0 | 8.05 | 0 | 0 |
| new 1e-5 | 1,676 | 11,245 | 1.5e-7 | 0 | 9.24 | 0 | 0 |
| committed code (no hook) | | | | | 6.43 | | |

`openmc-assembly-17x17`, scout setting, plan only, 4,074 edges, 16 distinct goals; reference mean 231, max 1,301

| goal method | evals mean | evals max | max error | edges > 1e-3 | plan CPU s | (a) | (b) |
|---|---|---|---|---|---|---|---|
| old 1e-10 (present) | about 8,500 (profile) | cap 163,820 | not run | - | **about 5,000 (85 min, estimate)** | - | - |
| old 1e-6 | 294 | 2,540 | 1.2e-6 | 0 | 138 | 0 | - |
| old 1e-4 | 68 | 140 | 7.4e-5 | 0 | 42.5 | 0 | - |
| new 1e-2 | 157 | 157 | 7.4e-5 | 0 | 72.8 | 0 | - |
| new 1e-3 | 161 | 245 | 4.6e-5 | 0 | 76.7 | 0 | - |
| **new 1e-4 (default)** | 166 | 509 | 8.4e-6 | 0 | 70.9 | 0 | - |
| new 1e-5 | 179 | 685 | 3.1e-8 | 0 | 65.6 | 0 | - |
| committed code (no hook) | | | | | **75.9** | | |

The 17x17 plan is 66 to 77 s whatever the bound, of which 10 s is import and the rest is size-field queries at about 90 us each
(260 k to 730 k queries; that is fix B, the size-field query cost, the next step). The final estimator costs about 100 more
evaluations per smooth edge than the first one (157 against 60): about 30 s of the 17x17 plan against the old `1e-4` row, and
about 25 s more than the first version of this fix (52 s). That is the price of an estimator that was not fooled in testing; the
old `1e-6` costs more (138 s), the old `1e-10` does not finish.

The committed code with no hook was also run on the four decks (`clean.py`, `clean.log`): all four plan `will_run`, none returns
"not resolved".

**Reading.**

* (a) is zero for every method on every deck, including the loose ones. That is a statement about these decks (the nearest goal to a
  half integer is 0.0038 away), not about the loose constants: `old 1e-4` has an actual error of 3.0e-3 intervals on 16 of 142
  edges (48 of 378) of the thickness decks, and every old setting down to `1e-10` has 6.3e-4 on the same 16 (48). The relative stop
  test of the old loop compares two estimates and is not an error bound; this is the escape the ruling names.
* (b) is zero on every deck where it could be measured (mini, N=3, N=5): the plan of the present code and the plan with reference
  goals are the same plan, **although the present code's goals are off by 6.3e-4 on 16 (48) edges**: that error is far from a tie
  (nearest 0.035). So the present code is not wrong in its plans on these decks; it is wrong in its goals and silent about it, and it
  costs 5 to 60 times more evaluations per edge. For the 17x17, (b) is not measured (the present code does not finish).
* Cost is flat in the bound from `1e-3` to `1e-5` (mini 162 / 167 / 182, N=3 1,458 / 1,506 / 1,553, 17x17 161 / 166 / 179
  evaluations per edge), so the bound is chosen by margin, not by cost. At `1e-2` the estimator still refines (the bar is the
  tolerance over the number of panels) and meets the bound on the random kinks, but 1e-2 is not a setting anyone should plan with.

### 4.2 How much goal error flips a plan (sensitivity, the margin that picks the bound)

Not re-run: it shifts the reference goals, which are the same as in the first round to 1e-9 on the mini and the 17x17 and to
6.3e-4 on 16 (48) edges of N=3 (N=5), where the first round's reference was the wrong value; the first flips are at 1e-2 and 1e-1,
far above that. First-round table: the reference goals shifted by `eps` (all `+`, all `-`, or sign alternating) and re-solved; entry
= edges whose count changes.

| eps | mini 142 edges (+ / - / alt) | N=3 142 edges | N=5 378 edges |
|---|---|---|---|
| 1e-4 | 0 / 0 / 0 | 0 / 0 / 0 | 0 / 0 / 0 |
| 1e-3 | 0 / 0 / 0 | 0 / 0 / 0 | 0 / 0 / 0 |
| 3e-3 | 0 / 0 / 0 | 0 / 0 / 0 | 0 / 0 / 0 |
| 1e-2 | 16 / 0 / 8 | 0 / 0 / 0 | 0 / 0 / 0 |
| 3e-2 | 24 / 0 / 12 | 0 / 0 / 0 | 0 / 0 / 0 |
| 1e-1 | 24 / 0 / 12 | 9 / 24 / 17 | 25 / 72 / 49 |
| 3e-1 | 64 / 8 / 36 | 42 / 44 / 43 | 146 / 92 / 125 |

### 4.3 The sm-sizing test fields (`goalmeas.rs.txt`, `goalmeas.log`, closed form where one exists)

One edge each (the cylinder has 3 edges); evaluations / max error against the closed form (or the reference).

| field | old 1e-10 | old 1e-6 | old 1e-4 | new 1e-3 | new 1e-4 (default) | new 1e-5 |
|---|---|---|---|---|---|---|
| `linear`, ln 101 | 5,100 / 1.4e-14 | 1,260 / 3.2e-9 | 620 / 6.0e-7 | 289 / 3.2e-9 | 289 / 3.2e-9 | 333 / 7.5e-12 |
| `geometric` | 60 / 8.9e-16 | 60 / 8.9e-16 | 60 / 8.9e-16 | 157 / 8.9e-16 | 157 / 8.9e-16 | 157 / 8.9e-16 |
| `curvature` cylinder, grade off or 0.3 | 60 / 1.4e-14 | 60 / 1.4e-14 | 60 / 1.4e-14 | 157 / 0 | 157 / 0 | 157 / 0 |

## 5. Recommendation

**`GOAL_TOLERANCE = 1e-4` intervals, absolute.** Reasons: (1) it is 38x below the nearest margin seen on any deck (0.0038) and a
hundredth of the first shift that flips anything in the sensitivity table (1e-2); (2) on the decks its actual error is 8e-6 at most
(mini, 17x17), 1e-5 (N=3, N=5), and on 1e5 random kinks the true error is under 0.45 of the tolerance, because the estimate
carries a safety factor of 2 and the checks are pessimistic where it matters (this is a measurement on the kink shapes tested,
not a proof, and not a statement about features narrower than the sampling); (3) its cost is within 3% of `1e-3` and flat to
`1e-5`; (4) it is derived from the consumer and not from the old constant. `1e-3` would also give (a) = 0 with margin on every deck
here, but with a factor 3.8 against the nearest tie; `1e-5` buys nothing the decks can show. This is the user's call (F6 item 5);
the constant is one line.

Why this is a sharpening and not removing the obligation (F6 items 2, 3): the old contract was "1e-10 relative between two
estimates, at most 2^14 panels, last estimate returned" - an unmet obligation at its cap, a stop test that is not an error bound
(measured: 6.3e-4 wrong after 60 evaluations on 16 of 142 edges at `1e-10`, and 3e-3 where `1e-4` is claimed), and a cost of
9,300 to 23,800 evaluations per edge. The new contract states the error in the unit that matters (intervals), derives its size
from the consumer, meets it by refining where the panels disagree (three checks, none of which a kink fooled in 1.3e5 random cases
per tolerance), and reports when it cannot. Nominally `1e-4` absolute is looser than `1e-10` relative of a 100-interval goal
(`1e-8` absolute), and I say so; the measured error of the new default is nevertheless smaller than the measured error of the old
code at every constant (6.3e-4 at `1e-10` on the thickness decks, where the new default has 9.6e-6).

## 6. Pins and tests

Tests (`crates/sm-scheme-api/tests/it/goal.rs`, 13 with the jump test added at the combine): constant field exact at 157 evaluations; ln 101 at four tolerances; a kink
inside a panel against the hand integral of `1/(a + b|x - c|)`; kinks exactly on a panel boundary (c = 0.5, 0.25, 0.125, 0.75); a
minimum of two terms (kink at 0.36, closed form); a jump (6.5 exactly, bound met without the cap); the cap (a field oscillating at
1e9: `capped`, not converged, bounded evaluations, typed error from `edge_size_goal`); bad inputs; bit-identical across runs and
threads; **seeded random kinks `a + b|x-c|` (10,000 per tolerance at 1e-2, 1e-4, 1e-6) and capped cones (3,000 per tolerance, edge
length 1 to 100, half-width at least 1/100 of the edge) against closed forms: the true error must be at most the tolerance and the
report converged**; a short feature on a long edge (the review's example, 5 centres, 2 widths, 3 tolerances). **For
`tools/ci/onethread.txt`**: `sm-scheme-api goal::goals_are_bit_identical_across_runs_and_threads`.

Pins moved inside my crates (F4 item 2), none else; the first three existed before this branch, the rest are tests this branch
added and then changed:

| test | old | new | cause |
|---|---|---|---|
| `sm-scheme-api` `w0f::size_field_goal_integrates_ds_over_h`, ln 101 on the unit x-edge, directly and through the planner | `abs error < 1e-9` (the old stop) | `<= geom::GOAL_TOLERANCE` | the contract is now 1e-4 intervals; the test asserted the old precision, rewritten to assert the new contract (the constant-field assertion `gy = 100 +- 1e-9` is unchanged) |
| `sm-sizing` `fields::linear_size_integral_on_a_unit_edge_is_ln_101` | `abs error < 1e-9 * ln 101` (passed at 3.2e-9 of 4.6e-9 allowed, by integrator accuracy, not by contract) | `<= GOAL_TOLERANCE` | same |
| `sm-sizing` `curvature::edge_goal_cost_on_a_curved_model_stays_below_the_panel_cap` (renamed `..._is_resolved_cheaply_and_not_capped`) | evaluations `< 5 * 2 * 2^14` (the old doubling ladder), via `edge_size_goal` | `edge_size_goal_within(.., GOAL_TOLERANCE)`: converged, not capped, `<= 600` evaluations (157 measured) | the test's expectation was the old ladder |
| `goal::constant_field_is_exact_and_cheap` | 60 evaluations (first estimator) | 157 | the final estimator assesses each seed panel with halves and quarters (section 3) |
| `goal::kink_inside_a_panel_matches_the_hand_integral` | `n < 2000` evaluations at tolerances 1e-3, 1e-6, 1e-9 | `n < 5000` | cost bound **loosened** because the final estimator costs more per kink; still 16 times below the 81,920 of the doubling ladder (`kink_on_a_panel_boundary` keeps `n < 1000`) |
| `goal::a_jump_costs_depth_not_the_bound` | `capped && converged`, `n < 1000` | `converged && !capped`, `n < 2000` | with the global bar a jump is split to the bar and the cap is not reached; the report changed meaning: `capped` now implies not converged |
| `goal::ln_101_within_the_contract` comment | "the report's error is an upper estimate of the true one" asserted in general | asserted for this field only; the guarantee is the random-kink tests | the general claim was false (section 3) |

No test deleted or newly ignored.

Run on the committed code (`down.log`, all with `--all-features`): `sm-scheme-api` 123 (also `RAYON_NUM_THREADS=1`), `sm-sizing` 98
(also with 1 thread), `sm-mesher` 135 (4 ignored), `sm-scheme-tri/pave/sweep/map/tet/curve/mapvol/ogrid/submap` all pass, `sm-cli
--test it` with `SM_REFCORPUS_DIR` 121 passed, `--test milestone_w5_intake` 3 passed, `cargo clippy` (all targets, `-D warnings`, and
`-D clippy::disallowed_methods` on the lib) for `sm-scheme-api` and `sm-sizing`, `cargo fmt --check`, `cargo doc`, `cargo build
--workspace --exclude sm-py --all-features`. **No pinned value moved anywhere downstream**: no hash, row or count in `sm-mesher`,
the scheme crates or `sm-cli` changed. Global rows expected to move: none from these tests; the platform and census rows were not
run (not asked), but the plans of the four decks above are identical edge for edge to the reference plans.

## 7. What stays uncertain

* **Features narrower than the sampling are missed, silently.** Measured (`narrow.log`; 2000 seeded random capped cones per
  width on edges of length 1 to 100, tolerance 1e-4; and 500 placements per plateau width `h = 0.01` inside, `0.1` outside): a cone
  of half-width 1/100 of the edge or more: 0 misses; 1/200: 382 of 2000 (19%), worst error 67 intervals; 1/500: 56%; 1/1000: 76%.
  A plateau of 3% of the edge: 0 misses; 1%: 93 of 500 (worst 0.9 intervals); 0.5%: 46%; 0.1%: 92%. The old code is no better
  (the review's probe at `bump c 0.3 w 0.001` returns the same wrong value in both). The cause is the sampling (20 nodes per
  smooth piece to start) and cannot be removed by an error estimate; more seed panels move the threshold in proportion and double
  the smooth cost. Whether a size field of the thickness or curvature kind has features that narrow on an edge is unknown; none of
  the five decks shows it (the dense references agree). Nothing in the report flags this class.
* **The decks do not discriminate between bounds.** All of (a) and (b) are zero because every deck is far from a tie; 4.2 is what
  discriminates. A deck with a goal within the error of a half integer would flip with probability about that error; no bound
  removes that.
* **The estimate is not a proof inside the tested class either.** 1.3e5 random kinks per tolerance found none above the bound and
  the worst at 0.45; that is evidence, and the ablation shows how fast the guarantee fails when a check is removed.
* **The 17x17 is not checked against `old 1e-10`** (not finishable), only against the reference, the 4096-panel check on 24 edges and
  `old 1e-6`; its sensitivity (4.2) is inferred from the mini, whose goals it shares.
* **The thickness field is rough at the scale of its own sampling** (N=3, N=5: the circular edges cost 11,245 evaluations whatever
  the bound). That is a property of the field (jitter of about 2e-4 relative), and a candidate for fix B.
* **Harness difference:** one pass over the goals (explicit schemes and `mesh.plan`), not three as in the profile's `mesh.auto` runs.
* **A cap on a pathological field becomes a typed planning error.** Before, the plan went on with an unconverged goal. That is the
  intended change (F1 item 7). None of the five decks hit it.

## Pins moved

Combine of W6-1 part C (on part B `65f91c33` + GOAL `f59ecc02`), macOS arm64, rustc 1.99.1. Global pins checked with
`tools/bless.sh --check all --no-linux` and `SM_REFCORPUS_DIR=... cargo test -p sm-cli --all-features --test milestone_w5_intake`:

| pin | old | new | cause |
|---|---|---|---|
| `tools/platform/expected.txt` (120 identity rows) | - | unchanged | none: checked, unchanged (`bless.sh --check all --no-linux`, rc 0) |
| `docs/design/w6/census-base.txt` | - | unchanged (`census-merge: 0 changed row(s)`) | none: checked, unchanged (same command) |
| golden files, `crates/sm-rt-bench/expected_sha256.txt`, `flat_golden.rs`, `web/dist.sha256` | - | unchanged | none: checked, unchanged (same command) |
| `tools/intake/manifest.json` | - | unchanged; 80 rows ran, 0 failed, **no verdict flips** | none: checked, unchanged (`milestone_w5_intake`, 3 passed, table digest `710088634cdf0acf`) |
| `tools/ci/onethread.txt` | - | `sm-scheme-api` line gains `goal::goals_are_bit_identical_across_runs_and_threads` | new 1-vs-N test (section 6) |

No global pin moved, so nothing was blessed and the Linux rows were not re-blessed. The pins that moved are the in-crate test
assertions of section 6 (three pre-existing: `w0f::size_field_goal_integrates_ds_over_h`, `sm-sizing`
`fields::linear_size_integral_on_a_unit_edge_is_ln_101` and `curvature::edge_goal_cost_...`; the cause of each is listed there).
Added at the combine: `goal::random_jumps_meet_the_bound_or_report_the_cap` (the review's should-fix on jumps, section 1).
