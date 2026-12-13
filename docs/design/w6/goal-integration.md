# W6-1 GOAL: the interval goal integrated to a stated error (fix C of the lattice profile)

Base `c6d3c9c5`. Ruling F6 items 2 to 5 apply: replacing `1e-10` by a looser constant is the escape; the task is the sharpened
contract. This document is for the user's decision on the bound and on the pin moves, so it states the result first.

## 1. The contract, in one paragraph

`geom::edge_size_goal(topo, edge, field)` returns `integral ds / h` along the edge, the number of elements of size `h` that fit,
**to an absolute error of at most `GOAL_TOLERANCE = 1e-4` intervals** (estimated per panel, see 3; a rounding floor of `1e-12` of the
goal applies). It reaches that by local refinement, so a field with kinks costs the kinks and not the whole edge. If a depth cap
(2^-32 of a smooth piece) or an evaluation cap (2^20) stops refinement with the bound unmet, the result is a **typed
`SchemeError::Input` naming the edge, the estimated error and the evaluations used**, never a silent estimate. The signature of
`edge_size_goal` and the planner call site are unchanged. New public items, all in the frozen `sm-scheme-api`:
`geom::GOAL_TOLERANCE`, `geom::SizeGoal { goal, error, tolerance, evaluations, capped }` (+ `is_converged()`), and
`geom::edge_size_goal_within(topo, edge, field, tol) -> Result<SizeGoal>` (explicit tolerance and a report; `edge_size_goal` is
this at the default, turned into a `Result<f64>`).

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

## 3. The integration

Composite 5-point Gauss-Legendre over the curve parameter. Each smooth piece of the curve (the curve's `breakpoints()` are piece
boundaries) starts as 4 panels. A panel `[a, b]` with estimate `S` is compared with the sum of its two halves `S_L + S_R`
(5 evaluations each): if `|S_L + S_R - S| <= tol (b - a) / (hi - lo)` the halves are summed into the result and the difference into
the error estimate; otherwise both halves are queued with their own `S_L`, `S_R` (no evaluation is repeated). The tolerance is shared
by width, so the accepted errors sum to at most `tol`. Traversal is depth first, left child first, from a fixed stack of 34 entries
(no per-panel allocation; one small `Vec` of the seed panels per edge); sums are taken in that order, so the result does not depend
on threads (test: bit-identical on repeat and with each of 12 edges on its own thread). Depth cap 32 (a panel of 2^-32 of its piece), evaluation cap 2^20.

A smooth field costs 60 evaluations (4 panels x 5 plus 8 halves x 5). A kink costs about `log2` of its sharpness in extra panels.
A jump of the field is the worst case for any local scheme: the error of its panel falls only as its width, so refinement goes to
the depth cap (about 320 evaluations) and stops there with an error of about `jump * 2^-32` of the piece, far below the bound: such
an edge reports `capped = true` and `is_converged() = true`; the verdict is the error, not the flag.

`error` is an estimate, not a proof. The halves are the value taken and are usually far more accurate than their difference from
the panel, but a feature of the field narrower than the initial sampling (60 points per smooth piece) can be missed, as it always
could.

## 4. Measurements

Method. A temporary measurement hook (never committed: `measure.patch`, `meas.rs` here) replaces the planner's goal call by one
chosen by `SM_GOAL_SEL` (`ref`, `old:<relative tol>` = the previous integrator verbatim, `new:<absolute tol>`), dumps every method's
goal and evaluation count per edge (`SM_GOAL_ALL`), and dumps the solved counts of the interval solver (`SM_SOLVE_DUMP`, in
`IiaSolver::solve`). Plans are `mesh.plan(targets: all volumes)` after explicit `tetmesh`/`trimesh` schemes (not `mesh.auto`, so
one pass of 4,074 goals on the 17x17 and not the profile's three; no mesh is generated). Scripts: `setup.sh` (decks), `run1.py`
(one plan), `runfull.sh`, `sens.sh`, `sensout.py`, `analyze.py`, `clean.py`; the sm-sizing field table is `goalmeas.rs.txt` (a
temporary test). Decks: `openmc-mini-3x3` and `openmc-assembly-17x17` at the profile's scout setting (`curvature`, tol 0.004096,
h_max 2.5878 / 4.5374); generated N=3 and N=5 (z = +-0.5) at the success setting (`thickness`, k 0.25, tol 0.00035, h_max 0.65).

Reference. For the closed-form fields, the closed form. For the decks: `new` at `tol = 1e-9` (the integrator under test, tighter),
checked two ways that do not use the adaptive code. (i) The previous integrator at `1e-10` (non-adaptive, up to 2^14 uniform
panels) agrees with it to 2.3e-10 (mini), 1.07e-9 (N=3 and N=5); on N=3 it hit its own silent cap on 16 edges and still agrees there
to 9.3e-11. (ii) Uniform 4096-panel Gauss on the 24 edges with the most evaluations or nearest a half integer: agrees to 2.9e-10
(mini), 5.9e-10 (17x17); on N=3 and N=5 the 4096-panel result differs by 1.2e-4 on the roughest (circular) edges, which says that
the 4096 uniform panels are not converged there (the field is rough at the scale of its sampling), not that the reference is off:
the 16384-panel result of (i) agrees with the reference to 1e-9. The 17x17 has no `old 1e-10` value (an estimated 85 minutes).

Plan CPU is `user` seconds of the whole plan-only process, including import and size-field build (about 0.5 s on the mini and
generated decks, about 10 s on the 17x17), on a machine at load average 800; it is good to about 20 to 30 %. Evaluations are exact.

### 4.1 Per deck: evaluations per edge, error against the reference, plan CPU, plan differences

"Plan differs" = edges whose solved count differs from the plan solved with the reference goals (a) and from the plan solved with
`old 1e-10` (b). `-` = not run.

`openmc-mini-3x3`, scout setting, 142 edges, 15 distinct goals; reference mean 123, max 540 evaluations per edge

| goal method | evals mean | evals max | max error (intervals) | edges with error > 1e-3 | plan CPU s | differs (a) | differs (b) |
|---|---|---|---|---|---|---|---|
| old 1e-10 (present) | 9,299 | 81,900 | 2.3e-10 | 0 | 12.9 | 0 | 0 |
| old 1e-8 | 1,205 | 10,220 | 1.6e-8 | 0 | 2.1 | 0 | 0 |
| old 1e-6 | 339 | 2,540 | 6.1e-7 | 0 | 1.0 | 0 | 0 |
| old 1e-4 | 69 | 140 | 3.7e-5 | 0 | 0.63 | 0 | 0 |
| new 1e-2 | 60 | 60 | 2.0e-4 | 0 | 0.61 | 0 | 0 |
| new 1e-3 | 65 | 100 | 2.3e-5 | 0 | 0.61 | 0 | 0 |
| **new 1e-4 (default)** | 76 | 200 | 1.6e-8 | 0 | 0.62 | 0 | 0 |
| new 1e-5 | 83 | 260 | 2.3e-10 | 0 | 0.65 | 0 | 0 |

generated N=3, success setting, 142 edges, 15 distinct goals; reference mean 768, max 5,100

| goal method | evals mean | evals max | max error | edges > 1e-3 | plan CPU s | (a) | (b) |
|---|---|---|---|---|---|---|---|
| old 1e-10 (present) | 23,774 (16 edges at the 2^14 cap, silent) | 163,820 | 1.1e-9 | 0 | 35.8 | 0 | 0 |
| old 1e-8 | 4,146 | 40,940 | 4.7e-8 | 0 | 6.8 | 0 | 0 |
| old 1e-6 | 1,117 | 5,100 | 3.0e-6 | 0 | 2.2 | 0 | 0 |
| old 1e-4 | 94 | 300 | **3.0e-3** | **16** | 0.69 | 0 | 0 |
| new 1e-2 | 75 | 140 | **3.0e-3** | **16** | 0.70 | 0 | 0 |
| new 1e-3 | 647 | 5,100 | 1.6e-4 | 0 | 1.49 | 0 | 0 |
| **new 1e-4 (default)** | 665 | 5,100 | 1.5e-7 | 0 | 1.56 | 0 | 0 |
| new 1e-5 | 681 | 5,100 | 4.1e-10 | 0 | 1.58 | 0 | 0 |

generated N=5, success setting, 378 edges, 15 distinct goals; reference mean 768, max 5,100

| goal method | evals mean | evals max | max error | edges > 1e-3 | plan CPU s | (a) | (b) |
|---|---|---|---|---|---|---|---|
| old 1e-10 (present) | 9,410 | 163,820 | 1.1e-9 | 0 | 38.9 | 0 | 0 |
| old 1e-6 | 884 | 5,100 | 3.0e-6 | 0 | 4.4 | 0 | 0 |
| old 1e-4 | 79 | 300 | **3.0e-3** | **48** | 1.4 | 0 | 0 |
| new 1e-2 | 72 | 140 | **3.0e-3** | **48** | 1.3 | 0 | 0 |
| new 1e-3 | 707 | 5,100 | 1.6e-4 | 0 | 3.7 | 0 | 0 |
| **new 1e-4 (default)** | 714 | 5,100 | 1.5e-7 | 0 | 3.3 | 0 | 0 |
| new 1e-5 | 720 | 5,100 | 4.1e-10 | 0 | 3.2 | 0 | 0 |

`openmc-assembly-17x17`, scout setting, plan only, 4,074 edges, 16 distinct goals; reference mean 115, max 980

| goal method | evals mean | evals max | max error | edges > 1e-3 | plan CPU s | (a) | (b) |
|---|---|---|---|---|---|---|---|
| old 1e-10 (present) | about 8,500 (profile) | cap 163,820 | not run | - | **about 5,000 (85 min, estimate)** | - | - |
| old 1e-6 | 294 | 2,540 | 1.2e-6 | 0 | 161 | 0 | - |
| old 1e-4 | 68 | 140 | 7.4e-5 | 0 | 49 | 0 | - |
| new 1e-2 | 60 | 60 | 4.1e-4 | 0 | 44 | 0 | - |
| new 1e-3 | 64 | 140 | 4.6e-5 | 0 | 47 | 0 | - |
| **new 1e-4 (default)** | 74 | 340 | 3.1e-8 | 0 | 55 | 0 | - |
| new 1e-5 | 80 | 460 | 4.6e-10 | 0 | 57 | 0 | - |
| committed code (`edge_size_goal`, no hook; = new 1e-4) | | | | | **52** | | |

The 17x17 plan is 44 to 57 s whatever the bound, because 260 k to 320 k size-field queries at about 150 us each are most of it
(that is fix B, size-field query cost, the next step). Load noise is larger than the differences between the `new` rows.

The committed code with no hook was also run on the four decks (`clean.py`, `clean.log`): all four plan `will_run`, none returns
"not resolved", plan CPU 0.62 (mini), 1.36 (N=3), 4.45 (N=5), 52.3 s (17x17).

**Reading.**

* (a) is zero for every method on every deck, including the loose ones. That is a statement about these decks (the nearest goal to a
  half integer is 0.0038 away), not about the loose constants: `old 1e-4` and `new 1e-2` have an actual error of 3.0e-3 intervals on
  16 of 142 edges (48 of 378) of the thickness decks. They would flip any edge within 3e-3 of a tie; the relative stop test of the
  old loop compares two estimates and is not an error bound. This is the escape the ruling names.
* (b) is zero wherever it could be measured (mini, N=3, N=5): the plan of the present code at its cap and the plan with reference
  goals are the same plan. The present code is not wrong on these decks; it is silent about reaching its cap (16 edges of N=3 are
  at it, error still below 1e-9) and it costs 36x (N=3) to 120x (mini) more evaluations per edge. For the 17x17, (b) is not measured:
  the plan of the present code does not finish in the time available (about 85 minutes estimated from 14.7 M queries over
  1,735 of 4,074 edges in the profile). What is measured is (a) for `old 1e-6` and `old 1e-4`, both zero.
* Cost is flat in the bound from `1e-3` to `1e-5` (mini 65 / 76 / 83, N=3 647 / 665 / 681, 17x17 64 / 74 / 80 evaluations per
  edge), because once the panels resolve the field's own structure, a smaller tolerance needs few more. So the bound is chosen by
  margin, not by cost.

### 4.2 How much goal error flips a plan (sensitivity, the margin that picks the bound)

The reference goals are shifted by `eps` (all `+`, all `-`, or sign alternating with the edge number, which probes pairwise ties)
and re-solved; entry = edges whose count changes. (The 17x17 was not run; its goals are those of the mini, 16 distinct, nearest
half integer 0.0038.)

| eps | mini 142 edges (+ / - / alt) | N=3 142 edges | N=5 378 edges |
|---|---|---|---|
| 1e-4 | 0 / 0 / 0 | 0 / 0 / 0 | 0 / 0 / 0 |
| 1e-3 | 0 / 0 / 0 | 0 / 0 / 0 | 0 / 0 / 0 |
| 3e-3 | 0 / 0 / 0 | 0 / 0 / 0 | 0 / 0 / 0 |
| 1e-2 | 16 / 0 / 8 | 0 / 0 / 0 | 0 / 0 / 0 |
| 3e-2 | 24 / 0 / 12 | 0 / 0 / 0 | 0 / 0 / 0 |
| 1e-1 | 24 / 0 / 12 | 9 / 24 / 17 | 25 / 72 / 49 |
| 3e-1 | 64 / 8 / 36 | 42 / 44 / 43 | 146 / 92 / 125 |

The first flips are at a shift of 0.01 (mini; the nearest goal is 0.0038 from a tie, 16 edges are copies of it) and 0.1 (N=3, N=5).
Alternating signs flip fewer edges than a common shift, so pairwise ties are not the first thing to break.

### 4.3 The sm-sizing test fields (`goalmeas.rs.txt`, closed form where one exists)

One edge each (the cylinder has 3 edges); evaluations, max error against the closed form (or the reference).

| field | old 1e-10 | old 1e-6 | old 1e-4 | new 1e-3 | new 1e-4 (default) | new 1e-5 |
|---|---|---|---|---|---|---|
| `linear`, ln 101 | 5,100 / 1.4e-14 | 1,260 / 3.2e-9 | 620 / 6.0e-7 | 140 / 3.3e-9 | 140 / 3.3e-9 | 160 / 1.1e-10 |
| `geometric` | 60 / 8.9e-16 | 60 | 60 | 60 / 8.9e-16 | 60 / 8.9e-16 | 60 / 8.9e-16 |
| `curvature` cylinder, grade off or 0.3 | 60 / 2.8e-14 | 60 | 60 | 60 / 0 | 60 / 0 | 60 / 0 |

## 5. Recommendation

**`GOAL_TOLERANCE = 1e-4` intervals, absolute.** Reasons: (1) it is 40x below the nearest margin seen on any deck (0.0038) and a
tenth of the first shift that flips anything in the sensitivity table (1e-2); (2) its actual error is far below the nominal one
(max 1.6e-8 on mini, 1.5e-7 on N=3, 3.1e-8 on the 17x17) because the panel comparison is conservative; (3) its cost is within 15 %
of `1e-3` and flat to `1e-5`; (4) it is derived from the consumer and not from the old constant. `1e-3` would also give (a) = 0 with
margin on every deck here, but with only a factor 3.8 against the nearest tie; `1e-5` buys nothing the decks can show. This is the
user's call (F6 item 5); the constant is one line.

Why this is a sharpening and not removing the obligation (F6 items 2, 3): the old contract was "1e-10 relative between two
estimates, at most 2^14 panels, last estimate returned" - an unmet obligation at its cap (16 edges of N=3), a stop test that is not
an error bound (`old 1e-4` has an actual error of 3e-3 where it claims 1e-4), and a cost of 9,300 evaluations per edge on a field
with kinks. The new contract states the error in the unit that matters (intervals), derives its size from the consumer, meets it by
refining only where a panel disagrees with its halves, and reports when it cannot. Nominally `1e-4` absolute is looser than
`1e-10` relative of a 100-interval goal (`1e-8` absolute), and I say so; the measured error of the new default is nevertheless
smaller than the measured error of the old code at any constant that makes it affordable, and on the decks it equals the old code's
plan at its cap.

## 6. Pins and tests

Tests added (`crates/sm-scheme-api/tests/it/goal.rs`, 9): constant field exact at 60 evaluations; ln 101 at four tolerances with
the report's error above the true error; a kink inside a panel against the hand integral of `1/(a + b|x - c|)`; kinks exactly on a
panel boundary (c = 0.5, 0.25, 0.125, 0.75); a minimum of two terms (kink at 0.36, closed form); a jump (6.5 exactly, cap reached
and bound met); the cap (a field oscillating at 1e9: `capped`, not converged, bounded evaluations, typed error from
`edge_size_goal`); bad inputs; bit-identical across runs and threads. **For `tools/ci/onethread.txt`** (it compares 1 thread with N):
`sm-scheme-api goal::goals_are_bit_identical_across_runs_and_threads`.

Pins moved inside my crates (F4 item 2), none else:

| test | old | new | cause |
|---|---|---|---|
| `sm-scheme-api` `w0f::size_field_goal_integrates_ds_over_h`, ln 101 on the unit x-edge, directly and through the planner | `abs error < 1e-9` (the old stop), actual error of the new integrator 3.3e-9 | `<= geom::GOAL_TOLERANCE` | the contract is now 1e-4 intervals; the test asserted the old precision, rewritten to assert the new contract (the constant-field assertion `gy = 100 +- 1e-9` is unchanged) |
| `sm-sizing` `fields::linear_size_integral_on_a_unit_edge_is_ln_101` | `abs error < 1e-9 * ln 101` (passed at 3.3e-9 of 4.6e-9 allowed, by integrator accuracy and not by contract) | `<= GOAL_TOLERANCE` | same; flagged because it would have broken on any change of integrator |
| `sm-sizing` `curvature::edge_goal_cost_on_a_curved_model_stays_below_the_panel_cap` (renamed `..._is_resolved_cheaply_and_not_capped`) | evaluations `< 5 * 2 * 2^14` (the old doubling ladder), via `edge_size_goal` | `edge_size_goal_within(.., GOAL_TOLERANCE)`: converged, not capped, `<= 600` evaluations (60 measured) | the test's expectation was the old ladder |

No test deleted or newly ignored. Every other assertion on a goal (`geometric` 1e-9 relative; the constant-field `2 pi r / h` 1e-9;
the `bit_identical` test) passes unchanged.

Run after the change (all with `--all-features`, the committed code): `sm-scheme-api` 120 passed (also `RAYON_NUM_THREADS=1`),
`sm-sizing` 98 passed (also with 1 thread), `sm-mesher` 135 (4 ignored), `sm-scheme-tri/pave/sweep/map/tet/curve/mapvol/ogrid/submap`
all pass, `sm-cli --test it` with `SM_REFCORPUS_DIR` 121 passed, `--test milestone_w5_intake` 3 passed, `cargo clippy` (all targets, `-D warnings`,
and `-D clippy::disallowed_methods` on the lib) for both crates, `cargo fmt --check`, `cargo doc` with `-D warnings`,
`cargo build --workspace --exclude sm-py --all-features`. **No pinned value moved anywhere downstream**: no hash, row or count in
`sm-mesher`, the scheme crates or `sm-cli` changed. Global rows expected to move: none from these tests; the platform and census
rows were not run (not asked), but the plans of the four decks above are identical edge for edge to the reference plans.

## 7. What stays uncertain

* **The decks do not discriminate between bounds.** All of (a) and (b) are zero because every deck is far from a tie; 4.2 is what
  discriminates. A deck with a goal within 1e-4 of a half integer would, with probability about the error actually made (around
  1e-7), flip; no bound removes that.
* **`error` is an estimate.** A narrow feature of a size field (narrower than about 1/60 of a smooth piece of the edge) can be
  missed, as before. The reference checks above (old integrator at 16384 panels, uniform 4096 panels on 24 edges per deck) found
  none on these decks.
* **The 17x17 is not checked against `old 1e-10`** (not finishable), only against the reference, the 4096-panel check on 24 edges and
  `old 1e-6`; its sensitivity (4.2) is inferred from the mini, whose goals it shares.
* **The thickness field is rough at the scale of its own sampling** (N=3, N=5: the circular edges cost 5,100 evaluations whatever
  the bound, and uniform 4096 panels are not converged on them to 1e-4). That is a property of the field (a size field with
  fine-scale jitter of about 2e-4 relative), and a candidate for fix B.
* **Harness difference:** one pass over the goals (explicit schemes and `mesh.plan`), not three as in the profile's `mesh.auto` runs;
  the profile's 3.96 M queries for the mini are 3 x 1.32 M here.
* **CPU numbers** are `user` seconds on a machine at load 800; the ranking of rows within 20 % is noise.
* **A cap on a pathological field becomes a typed planning error.** Before, the plan went on with an unconverged goal. That is the
  intended change (F1 item 7), but a deck with a field that jitters at the scale of 1e-4 intervals over many panels would now be
  refused at the plan. None of the five decks was.
