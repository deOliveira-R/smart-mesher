# S1 census: what moves if the thin-face sawtooth is fixed (ruling F10 item 1)

Base `9709a78e`. Candidates: **(a)** the snap, branch `s1/snap-1`; **(b)** the exact curve distance in the band, branch `s1/exact-1`;
**(c)** breakpoints, design note only (section 5). Both branches touch `crates/sm-sizing/src/thickness.rs` only; their diffs are saved here as
`s1-census/candidate-a-snap.patch` and `candidate-b-exact.patch` (the branches are not pushed). Nothing is blessed; no pinned file is edited.

## 0. The answer in six lines

1. **Nothing that reaches the changed code moves, under either candidate (measured on Linux).** The function is reached only by an explicit `mesh.default_size(function: "thickness")`
   (section 4): no census row, no committed golden and none of the 6 sm-cli pin tests names it, so those cannot move on any platform. What does reach it is the sm-sizing tests, one sm-mesher
   test and 14 intake manifest rows (4 of them mesh): all equal at base and at both candidates (intake table digest `710088634cdf0acf` before and after, no verdict flips; 0 of 300 census rows
   differ; 4,775 tests pass and the same 6 fail at base and at both candidates, and those 6 fail on Linux for an environmental reason, a Python `ensurepip` error, and never reach the function).
2. **The meshes do not move in the five runs measured** (mini 3x3 and a generated 5x5, hex and wedge; the 9x9 hex): same cells, same topology and geometry hashes, same six openfoam metrics
   (worst values and fail counts), same volumes against CAD, same interval count on every edge. Only the interval *goals* of the rim circles move, by 0.024 intervals (3.1e-4 relative).
3. **Speed: both are 1.8x to 2.0x on the hex script** (N9: 42.8 s to 22.3 s with (a), 21.6 s with (b); N5: 13.7 s to 7.8 s and 7.6 s). The two candidates cost the same.
4. **The size field itself:** (a) changes it by at most 3.15e-5 cm (9.4e-4 relative at the deck's `cap` of 0.0336 cm) in a 6.4e-5 cm band; (b) by at most 1.6e-5 cm (4.7e-4 relative), over a
   band of 1.25e-4 cm. Both are zero beyond that.
5. **Faithfulness:** (b) equals the analytic field on and near the rim to 1e-14 (today's chords are off by up to 4.7e-4 relative); (a) makes the rim exactly flat but is *less* faithful than
   today inside its band (up to 9.5e-4 relative error against 4.7e-4 now).
6. **Recommendation: (b)**, after one mechanical fix (its arc code uses `f64::hypot` instead of the portable `fm_hypot`, so as committed it is not cross-platform bit-identical), with the reasons and
   the caveats in section 6. (a) is the cheaper fallback; (c) is not worth its contract change unless the field's kinks matter to something else.

## 1. What was run, and where

Three Colab jobs, one per variant, each on an 8-core AMD EPYC 7B12, 50 GB (the same CPU model in all three; `s1-census/results/env-*.txt`), submitted within 70 seconds of each other, each running
alone on its own machine (load average 2 to 5 during the single-thread speed runs; the `uptime` lines are in `results/uptime-speed-runs.txt`). The speed ratios are within one machine type but across three
different VMs, so a difference of 3 % (for example (a) against (b)) is noise. Each job: release build; the four mesh runs; two speed runs per deck; `tools/census/census.sh`; `tools/bless.sh --check all --no-linux`;
`milestone_w5_intake` with `--nocapture`; `cargo test --workspace --all-features --no-fail-fast`. Script: `s1-census/job.sh`; comparison scripts `compare.py`, `mesh_stats.py`, `probe_stats.py`;
raw outputs `s1-census/results/`.

- Census values on Linux are compared with Linux values, never with the macOS `census-base.txt` (at base, `bless --check` reports 74 census rows different from the macOS file, all Linux
  against macOS; the same 74 at both candidates).
- Not run: the macOS laptop census (load average 260 during this work; the instruction was to keep it off the laptop). The macOS and Linux paths run the same code, so a candidate that moved a
  macOS row and no Linux row is unlikely, but that is an inference, not a measurement.
- Jobs: four were submitted, three of them the census jobs; the fourth is a 1-minute `echo hi` job I submitted by mistake while checking the submit syntax (id `20261214-163452-x`, finished, exit 0).
  No job tool failure.
- What `bless.sh --check all --no-linux` did on Linux: `expected` Linux rows NOT CHECKED (`--no-linux`), `expected.txt` unchanged; `census` reports the 74 rows that differ between Linux and the macOS
  file; `golden` "every golden test passes"; `rtbench`, `flat`, `viewdist` unchanged. Its text is identical at base and at both candidates (modulo timestamps and compile order). It therefore says
  nothing about macOS pins; the reach argument of section 4 does.
- Linux and macOS agree at base on the mesh hashes: the base Linux hashes of mini hex (`5d85000f4ebca9ec 0faa4e3816471818`), mini wedge (`910a6bbe643a1b18 a8f367ca428398f3`), 5x5 hex
  (`21527858318e713d 1fbbe8977c4b8c78`) and 9x9 hex (`1e966efd1b2fff12 c078c10a93086ec7`) equal the macOS hashes in `speed/hex.md`. That is cross-platform evidence for the base only.
- Mesh decks: mini 3x3 from the corpus; generated 5x5 and 9x9 (`gen_deck.py N 10`, full height z = +-10, one guide tube in the middle); the 9x9 only as the speed script (no wedge, no plan dump). Scripts: `size_thick_z.txt` (hex) and
  `size_thick_z_wedge.txt` (wedge), strategy `default`, `post_s1.txt` (= `post.txt` with the loop variable `ms` renamed `vm`, which the language flags as shadowing, plus a dump of the goal and
  count of every goal edge with its bounding box). Speed runs use the plain `post.txt`. One thread (`RAYON_NUM_THREADS=1`), user CPU seconds from `stagerun.py`.

## 2. Candidate (a): the snap (`s1/snap-1`, `a6096fd2`)

In `PlanarThin::at`, an in-plane distance to the 256-chord polygon below twice the largest sagitta of the polyline counts as zero (6.3e-5 cm for the 0.418 circle). The sagitta is measured
per face from the curve's point at the middle of each chord's parameter span (zero for straight edges, so every rectangle is bit-identical). The boxes used by the early exits are widened by the snap.
About 25 lines.

| What | Result |
|---|---|
| census rows that move (`census.sh`, 300 rows, by group: conformance 6, csgio 31, dagmc 18, export 13, golden-reviewed 176, p0_rows 4, poly 22, rtbench 22, w3c_pin 8) | **0** in every group |
| `bless.sh --check all --no-linux` | same text as base (only compiler-output order and timestamps differ); no pinned file would change |
| intake table (80 rows: 80 ran, 0 skipped, 0 failed; M1 10 of 14) | **no row differs**; digest `710088634cdf0acf` = base; no verdict flips |
| tests that fail because a pinned value moved | **none new.** `cargo test --workspace`: 4,775 pass, 6 fail, the same 6 as base (`milestone_w3b`, `w3c_pin`, `w4_pin` x2, `w4_poly`, `w5_transport` in sm-cli `--test it`: they compare against macOS pins and fail on Linux at base too) |
| in-crate tests (`cargo test -p sm-sizing --all-features`: 7 + 26 + 73 pass, run on the laptop) | none changes or fails, including `the_indexed_field_is_deterministic_across_threads_and_runs` and the "index equals linear loop bit for bit" tests |

**Mesh** (`results/mesh-stats.txt`), base = (a) on all rows below:

| deck, route | cells | rim-circle intervals (circles) | openfoam metrics (six): worst, fails | volumes vs CAD (worst per volume) | topology and geometry hash |
|---|---:|---|---|---|---|
| mini hex | 55,030 | 752 on 16 circles (counts 46, 48) | non-orth 65.20, skew 1.758, 0 fails; others equal | 4.5e-3 | `5d85000f4ebca9ec 0faa4e3816471818` equal |
| mini wedge | 109,240 | 1,248 (78 each) | non-orth 61.87, skew 0.536, 0 fails | 1.9e-3 | `910a6bbe643a1b18 a8f367ca428398f3` equal |
| 5x5 hex | 142,050 | 2,232 on 48 (46, 48, 50) | non-orth 64.84, skew 1.607, 0 fails | 4.5e-3 | `21527858318e713d 1fbbe8977c4b8c78` equal |
| 5x5 wedge | 307,620 | 3,744 (78 each) | non-orth 61.87, skew 0.536, 0 fails | 1.9e-3 | `efd08d01997dde37 1ab173975f1f071f` equal |
| 9x9 hex | 447,490 | not dumped | non-orth 66.73, skew 1.607, 0 fails | 4.5e-3 | `1e966efd1b2fff12 c078c10a93086ec7` equal |

The mesh is **the same** on all five: not better, not worse. What moved is the goal of the rim circles (the 16, or 48, circles of radius 0.418 at z = +-10): 78.141419 to 78.141 + 0.0244 intervals
(3.12e-4 relative), identical on every such circle; no count changed on any goal edge. The margin of that goal to the nearest half integer is 0.359 intervals, so the shift is 15 times too small to flip
a count; 0 of 100 (mini) and 0 of 268 (5x5) goal edges lie within 0.025 intervals of a half integer.

**Field** (probe on the fuel-gap annulus 0.4096 / 0.418 with the deck's `k` 0.25 and grade 0.5, 122,880 points on and around both rims, `s1_probe.rs`, `results/probe-stats.txt`): maximum change
3.15e-5 cm, 9.35e-4 relative (the survey's 9.5e-4), in the band of 6.4e-5 cm around the polygon; mean change over the points that moved 7.0e-6 cm; zero beyond 6.4e-5 cm. Error against the analytic
field `cap + grade * distance to the true face`: on the rim 1.5e-4 max (base 4.7e-4); in the band **9.5e-4 max (base 4.7e-4)**, because a point 6.4e-5 outside the true circle is set to the cap.
So the snap removes the sawtooth on the rim and makes the band a plateau, which is less faithful than the chords in the band.

**Speed** (user s, 1 thread, two runs each, same CPU):

| script | base | (a) | ratio |
|---|---:|---:|---:|
| 5x5 hex | 13.8, 13.6 | 7.8, 7.8 | 1.76x |
| 9x9 hex | 42.7, 42.8 | 22.5, 22.1 | 1.92x |
| 5x5 wedge (one run, with the plan dump) | 22.0 | 13.4 | 1.64x |
| mini hex / wedge | 5.1 / 7.1 | 2.5 / 4.5 | 2.0x / 1.6x |

## 3. Candidate (b): the exact curve distance in the band (`s1/exact-1`, `f56eeb27`)

Each chord of an edge polyline gets the circle through its two ends and its middle point (exact for a circle; a second-order fit for any other curve; a straight chord when the three points are
collinear). Where the chord distance is below four sagittas, the in-plane distance is measured to the arcs of the nearest chord and its two neighbours (wrapping on closed edges), and the inside test
counts the sliver between chord and arc (a point between chord and arc is on the other side of the true boundary than the polygon says). Elsewhere the polygon is used as before. About 100 lines.

| What | Result |
|---|---|
| census rows that move (300) | **0** in every group |
| `bless.sh --check all --no-linux` | same text as base; no pinned file would change |
| intake table | **no row differs**, digest `710088634cdf0acf`, no verdict flips |
| tests that fail because a pinned value moved | **none new** (4,775 pass, the same 6 fail as at base) |
| in-crate tests (`cargo test -p sm-sizing --all-features`: 7 + 26 + 73 + the probe pass) | none changes or fails, including the index-equals-linear-loop tests |

**Mesh:** the same table as (a), row for row: cells, hashes, the six metrics, volumes, every interval count identical to base in all five runs. Goals: the 16 (or 48) outer rim circles move by the same
0.0244 intervals, and the inner circles (r 0.4096) move by less than 1e-9 intervals (rounding level; that is why 32 goals count as moved in the mini and 92 in the 5x5, against 16 and 48 for (a)); largest absolute change 0.0244 intervals everywhere; again no count changed.

**Field** (same probe): maximum change 1.57e-5 cm, 4.68e-4 relative; changes in the band and up to the edge of the exact zone (1.25e-4 cm), zero beyond 4e-4 cm. Error against the analytic field: **9e-15 on the
rim and in the band** (exact, base 4.7e-4); outside the exact zone (more than 1.25e-4 cm from the polygon) the chord sawtooth is still there, everywhere: 4.7e-4 max in the probe's `near` and `far`
rows, as at base (the field moves only up to 4e-4 cm from the rim, but is not corrected anywhere beyond 1.25e-4 cm).
The spread of the field along the outer rim is 2.5e-15 (base 4.7e-4, snap 0).

**Speed:** 5x5 hex 7.6, 7.6 s (1.80x); 9x9 hex 21.6, 21.6 s (1.98x); 5x5 wedge 12.8 s (1.72x); mini 2.4 / 4.3 s. The arc terms cost nothing measurable: the quadrature saving is the same as the snap's.

## 4. What reaches the changed code, what I measured, what I infer

**Reach (read from the code, not measured).** `thickness_field` is called from one place, `curvature.rs:103`, for `SizingSpec::Function { name: "thickness" }`; `auto.rs`, `picker.rs` and `grade.rs` never
choose it. So only a script that says `function: "thickness"` (or `grade` wrapping it) can see the change. What names it, by grep over `crates/*/src`, `crates/*/tests`, `tools`:
- `crates/sm-sizing/tests` (thickness, index): run, pass at both candidates;
- `crates/sm-mesher/tests/it/size_thin.rs` (one test: asserts ranges, 0 invalid cells and equal hashes at 1 and 4 threads, no pinned hash): passes at base and both candidates;
- `tools/intake/manifest.json`: 14 entries with `fn: thickness` (`openmc-pin`, `openmc-pin-layered`, `openmc-mini-3x3`, `openmc-assembly-17x17`, `beavrs-assembly`, `beavrs-pin`, the three `openmc-hex-*`,
  `openmc-cone-torus`, `fx-pin-thin`, `fx-ref_pin`, `fx-ref_pin_h2`, `fx-ref_mini3x3_h2`); in the intake table of this host four of them mesh (tet to poly: 37,104 / 184,937 / 28,648 / 244,147 tets) and the
  rest import only. All 80 rows are identical at base and at both candidates, including those four tet counts.
- Nothing else: no census script (`tools/census`), no script emitted by the W3a conformance milestone, no golden file, none of the 6 sm-cli pin tests (`milestone_w3b`, `w3c_pin`, `w4_pin`, `w4_poly`,
  `w5_transport`) names it. Those cannot move on any platform. The 6 fail on Linux at base for an environmental reason (`ensurepip` of the Python leg), identically at both candidates (their panic
  text differs only by thread ids and timings).
So the macOS-only pins are not a hole in this census: the macOS pinned tests that exist do not reach the function. What stays unmeasured on macOS is the intake rows and the sm-sizing/sm-mesher tests
(same code paths; the rows are cross-platform asserted values, not macOS hashes).

**Measured:** everything in sections 2 and 3 (job outputs in `results/`).

**Inferred:**
- that decks other than the three meshed here behave alike. The real 17x17 (2,332 vertices) was only imported by the intake, not meshed here. The reason to expect it: the rim goal depends on the pin's own
  thin-face term (78.141419272 on every pin rim in all four goal-dumped decks, whichever the neighbours), and sits 0.359 intervals from a half integer, 15 times the 0.0244 shift. A guide-tube or
  instrument-tube rim of another radius with a goal within 0.025 intervals of a half integer would flip by one interval; a chance of about 5 % per distinct rim goal; none of the 100 (mini) and 268 (5x5)
  goal edges is that close.
- the speed of the real 17x17 (the survey measured 301.8 s to 86.1 s with S1 and S4 together); not re-run.
- the wedge route's `trimesh` reads the field densely: the cell counts and hashes of the wedge decks are equal under both candidates, which is measured; whether a deck with another thin-face shape differs is not.

**The jump at the band edge (both candidates make one; unmeasured on any edge that crosses it).** Today the in-plane distance is continuous (a sawtooth). The snap sets it to zero below two sagittas
and leaves it above, so the field steps up by `grade * 2 * sagitta` = 3.15e-5 cm (9.4e-4 relative to the cap 0.0336 cm) at the band edge. (b) measures to the arcs below four sagittas and to the chords
above, so it steps by at most `grade * sagitta` = 1.6e-5 cm (4.7e-4 relative) at that edge. Ruling F8 item 2 sets the goal integrator's regime: a jump with `L * |1/h1 - 1/h2| / tol` of 4e10 or more
reaches the depth cap. Here `|1/h1 - 1/h2|` = 3.15e-5 / 0.0336^2 = 0.028 per cm, so for an edge of 2.6 cm (the rim circumference) the figure is 0.028 * 2.6 / 1e-4 = about 740, nine orders below the
regime, and the bound is met without the cap. The band is also far narrower than 1/100 of an edge (6.3e-5 cm against a rim of 2.6 cm), so an edge that crosses it transversally is exactly the accepted blind
spot W6-BL-27 (a feature narrower than about 1/100 of the edge can be missed): the goal it can miss is about the step in `1/h` times the band width, 0.028 * 6.3e-5 = 1.8e-6 intervals, against the
1e-4 tolerance (inferred, not measured). The rim circles themselves lie inside the band and are integrated exactly (that is the point). No measured deck has an edge that crosses a band, so this case
has no measurement.

Limits of the census itself: 300 rows and 80 intake rows may simply not exercise a planar thin face with a curved boundary (the intake does mesh four decks with the thickness field); the five mesh runs are what exercises it. The test suite's own thickness
tests allow a rim value up to `cap + grade * 3.2e-5` (the sagitta), which both candidates satisfy.

## 5. Candidate (c): breakpoints (design note, not prototyped)

Idea: give the goal quadrature (`edge_size_goal_within`, `sm-scheme-api/src/geom.rs`) the parameter values where the field has kinks, so that each panel is smooth. The field is unchanged, so
no size changes anywhere; the goals change only by the integration error (at most the 1e-4 interval tolerance), so counts and pins are expected to hold (not bit-equal goals, as the quadrature
differs).

What it takes:
- A contract change: `SizeField` (a frozen trait in `sm-scheme-api`, `sizing.rs`) gets a default method, for example `fn breakpoints(&self, edge: EntityId, lo: f64, hi: f64) -> Vec<f64>`
  (empty by default), and `edge_size_goal_within` splits its first panels at them. The orchestrator edits that crate; a `blocked_on_api` request in the usual form.
- In `sm-sizing`: the thickness field knows the thin faces' edges and their 256-point parameter grids, so it returns the 256 parameters for an edge that bounds a planar thin face; it must also
  recognise an edge that only lies along a polygon (the same rim seen from the neighbouring cell's face is the same edge, so keyed by edge id this is enough; an edge that crosses a thin face in the
  middle has no kink aligned to a grid).
- The `Graded`/`Both`/curvature wrappers must pass the call through.

Estimate from evaluation counts, **inferred, not measured**: the survey counts 11,245 evaluations per rim circle now, 95,416 / 48 = 1,988 with the snap, and about 3,000 for 256 smooth panels. At
5.6 microseconds per evaluation (6.0 s saved for 1.07 M evaluations by the snap on 5x5) that gives 5x5 hex about 8.9 s (1.55x) and 9x9 hex about 25.9 s (1.65x), against 7.7 s and 22 s for (a) and (b).
Cost: 1 to 2 days with the API change and tests, plus a ruling on the contract. It leaves the field's sawtooth in place for every other consumer of the field (the wedge `trimesh` reads it densely).

## 6. Recommendation

**Take (b), the exact distance in the band.** Reasons, in order:

1. Both (a) and (b) are measured to move nothing that reaches the function (0 census rows, 0 intake rows, same test failures as base, same meshes in five runs) and to give the same speed-up, 1.8x to 2.0x. The
   speed argument does not separate them, and the pins do not either.
2. (b) is the one that is right: on and near the rim it equals the analytic field to 1e-14, where today's polygon is off by up to 4.7e-4 relative and the snap, by its construction, is off by up to
   9.5e-4 in its band. A size field that follows the true geometry is what the mesher is supposed to read; the snap trades the sawtooth for a different error of twice the size.
3. (b) removes the sawtooth on the rim by being correct, so the field is right where anything reads it densely (the wedge `trimesh`), not only for the goal quadrature; away from the rim (beyond 1.25e-4 cm) it is unchanged.

Caveats for (b), so that the choice is informed:
- It is about 100 lines against 25, with a sliver-parity rule (a point between chord and arc counts as on the other side of the boundary); it is exact for circles and a second-order fit for ellipses and
  splines (this was verified only on circles by the probe; the existing tests pass, but there is no new unit test for an ellipse yet).
- The chord sawtooth remains everywhere outside the exact zone, 1.25e-4 cm from the polygon and beyond (4.7e-4 relative, as today). That does not matter to the goals (they are on the rim). Widening the exact zone, or making it
  unbounded, is a small change (the cost is three arc evaluations per query, which measured as nothing); it would move the field in more places, so it should be a ruling, not an accident.
- **Must fix before any merge: portability.** The new arc code calls `f64::hypot` (7 places: the arc fit, the arc distance, the sagitta); the surrounding code uses `fm_hypot`
  (`sm_fmath`, which is `libm::hypot`, the portable version), because the platform `hypot` may differ in the last bit between macOS and Linux. As committed (`f56eeb27`) (b) breaks the
  cross-platform bit-identity rule of `CLAUDE.md`; (a) uses no `hypot` (only `sqrt`, which is exact). The fix is mechanical (`x.hypot(y)` to `x.fm_hypot(y)`); the measured sha is left as
  measured, and the fix needs the mini and 5x5 hashes and the sm-sizing tests re-run on both platforms. The effect would be at the last bit of the field inside the band, so I expect no visible
  change; that is not measured. It weakens the "macOS behaves alike" inference for (b) more than for (a), until fixed.
- The change in goals is the same 0.0244 intervals under both, so the pins that could move are the same pins: those where a rim goal sits within 0.025 intervals of a half integer. None in the decks measured.

Choose (a) instead if the priority is the smallest change in code and risk and nobody reads the field in the band. Choose (c) only if the field's kinks matter for something besides the goals;
it is the largest change for the smallest gain.

If (b) is chosen, before merging: add a unit test (rim value equals `cap` to 1e-12 along the outer circle; an ellipse edge), the tests of `crates/sm-sizing/tests/it/thickness.rs` that allow `3.2e-5` can then be tightened, and
a census with the macOS laptop at normal load (`tools/census/census.sh --compare docs/design/w6/census-base.txt`, expected: no row).
