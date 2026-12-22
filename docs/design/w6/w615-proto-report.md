# W6-15: the two tracker-fix prototypes side by side (ruling F27 item 3)

Final review by Opus 5.5. Base `50c20311`. Merged here: PROTOA `bb62e24e` (flight line, `w615-flight.md`) and PROTOB
`cf459576` (cut into tetrahedra, `w615-cut.md`). Neither tip touches `crates/`. Nothing in this report changes a crate, a
contract or a gate. `graze_accept.rs` stays a red gate.

## 1. Short answer

**Neither candidate passes F27 item 3 yet, so neither goes to the user as a contract request.**

- **Flight line.**
  - The rule as `w614-track.md` wrote it (`flight1`) fails on every geometry.
  - The repaired rule `flight2x` loses no line on the 419,987 lines of its own harness. My own 19,971 lines at new warps
    and seeds give the same result.
  - It **loses lines that start on the mesh boundary**: 1,340 of the 1,728 audit lines at delta 0.02, and 12 of the 16
    boundary-start runs of the red gate's own cases (the 16 apex starts of case C pass). Today's rule handles a start on
    the boundary; `flight2x` has no rule for it (section 3.1).
  - Started 1e-12 inside the boundary instead, `flight2x` passes all 32 gate runs by the gate's own criterion (ended, and
    chord total within 1e-9 of the hull chord). So the loss is the boundary start and nothing else on these lines.
  - `flight2x` is also a different rule from the one F26 item 2 sent to the user. It needs exact crossing parameters, an
    exact tie-break for equal parameters, and the line held in every cell of a mesh that has one warped face.
- **Cut.**
  - The cut removes the warp defect. In the real tracker it passes every rebuilt gate case on the slanted block, and on
    the mini BEAVRS grazing set it loses 118 lines where today's tracker loses 24,502.
  - Its own verdict is "zero failures: NO". It adds near-vertex losses at the new centre point `g`, where today's tracker
    has none.
  - On the mini mesh, one chord-sum error of 7.3e-4 is not explained.

**My recommendation:** carry the flight line forward and do not build the cut now. The flight rule's failure has a known,
local cause (the boundary start; with the start moved 1e-12 inside, the gate's cases pass). The cut's failures come with
the idea itself: every cut cell gets a new interior vertex and the near-vertex losses that come with it. That choice
reopens if the near-edge loss of today's tracker on ordinary tet meshes is fixed anyway (section 4 item 4, question 3 in
section 7). Before anything is built, the flight rule must still show what section 5 lists.

## 2. Side by side

Numbers are taken from the task documents and from my own runs (section 3). The two harnesses use different line sets,
references and meshes, so compare the rows by class, not count by count.

| | Flight line (`flight2x`, PROTOA) | Cut into tets and pyramids (PROTOB) |
|---|---|---|
| What was built | Python model of the rule (exact rationals for the decisions, IEEE doubles for positions). Nothing compiled. | Rust: the real tracker on a cut copy of the mesh, in the test tree of a cloud checkout. |
| Meshes | 4 constructed geometries (a) to (d), one-quad fans, 4 warps (0.00775 to 0.2), origin and offset. No BEAVRS. | Slanted block (delta 0 to 0.2), the mini BEAVRS mesh (1,008,957 cells), and a Kuhn tet control mesh. |
| Reference | Exact rational intersection with every fan triangle, plus an exact ray cast to find the cell. It shares only the mesh geometry. Independent of the rule: the task reviewer checked it, and I checked by grep that `reference.py` uses only the triangle list `M.all_tris`, vector helpers and `Fraction` from `core.py` (no `es()`, no `pert`, no `tie_width`). | Float Moller-Trumbore on the uncut fan surface, with a winding number for the parent cell. Independent of the tracker, as the document and the task reviewer state (I did not read `cut.rs`). It has tolerances (1e-9 sum, `PIECE` 1e-6), and its sequence comparison on the mini mesh is noisy. |
| Failures per line kind, own harness | 0 in all 11 kinds (apex, spoke, triplane, parallel, touch, edge, start_apex, start_spoke, start_edge, limit, scatter) on 419,987 lines; worst chord error 8.9e-16. Today's rule on the same lines: 3,491 wrong cells and 177,357 lost. | Slanted block, whole set of 2,496 lines: lost 13 / 14 / 9 against 704 / 703 / 797 uncut (delta 0.02 / 0.05 / 0.2). g family of 3,136 lines: lost 13 / 8 / 10 against 161 / 134 / 169 uncut. Mini, grazing set of 459,600 lines: lost 118 against 24,502. Mini, g family of 411,968 lines: lost 18 against 5,670, with 187 chord sums off against 15 uncut. |
| Failures the candidate adds | **Starts on the mesh boundary** (section 3.1): audit lines 1,340 of 1,728 (delta 0.02) and 1,295 of 1,728 (delta 0.2) lost, against 529 and 630 lost for today's rule; on the gate's cases A, B, B' and in-plane, 12 of 16 boundary-start runs lost. On the warp-0 control, `flight2x` equals today's rule (the reviewer checked this on (a) only). | Lines near `g` with an offset of 1e-9 to 1e-6: lost 4 to 15 per kind where today's tracker loses 0. Zero-length step runs go up (794 against 88 lines). Mini: zero-offset lines are lost too, and the 7.3e-4 chord-sum error is not explained. |
| The red gate's own cases (slanted block, delta 0.02 and 0.2) | Model of `graze_accept.rs`: case C passes; cases A, B, B' and in-plane fail from the boundary start (12 of 16 runs). Started 1e-12 inside: 0 of 32 fail. Today's rule fails 17 of 32 (18 of 32 at the 1e-12 inset). | Rebuilt cases A, B, B', in-plane and C: 0 lost and 0 sums off at every delta, in the real tracker (my job, section 3.2). |
| State and contract | 64 bytes added to `TrackState` and `SmrtState`: `flight_valid` u32, `flight_o` 3 f64, `flight_dir` 3 f64, `flight_t` f64, `entered_tri` u32. `entered_via` may be NONE while a line is held. | One piece index added to the state. The other option, finding the piece again from the position, is unsound at exactly the vertices and edges where the cut fails. A new build pass and a parent/piece CSR inside the tracker. |
| Does the C interface break? | Yes. `SmrtState` grows, so the major ABI version must change. | Yes. `SmrtState` grows. |
| Refusal of an old C client | **Not designed.** The document says an old struct "is garbage and fails the equality". But `SmrtState` is allocated by the caller, so writing a larger state into an old client's struct goes out of bounds; it does not fail a comparison. | Not designed. |
| Speed | Not measured (Python). Counted operations: 17 to 28 edge-sign calls, 0.7 to 1.0 exact fallbacks and 1.1 to 1.3 exact parameters per step. In a mesh with one warped face, every planar convex cell would lose its fast exit (6 dot products, the Cyrus-Beck test). That is about 92% of the mini mesh's cells (929,598 of 1,008,957), and the cost is unmeasured. | Measured on c3-standard-8 (job `20261221-222204-w615-protob-time`): time per ray 1.016 times today (5 interleaved rounds, spread about 4%). A second job (`20261221-220306-w615-protob-review-time`) gives 0.984. The steps double (1.99 times). |
| Memory | +64 bytes per particle state. No change to the mesh. | Tracker memory 1.68 times; cells 1.86 times; faces 1.67 times; 170,560 new vertices on the mini mesh. |
| New exact arithmetic | A lot. Exact crossing parameters (a rational per triangle, compared by cross-multiplication behind a float filter). A tie-break for equal parameters on the perturbed surface, which is a new function the size of one SoS predicate. Events behind the start. The prototype used a numeric perturbation (2^-400), not `sm-math`'s SoS. | None. The cut uses the tracker's existing planar convex path. |
| Not covered | BEAVRS mini; `locate` (the harness starts every candidate cell instead); boundary starts and entry from outside; reflection (a fresh line starting on a boundary face, so the same gap as 3.1); delta jumps; segment replay; region boundaries; `C_BVH` cells; faces with more than 4 vertices; no compiled code; no timing. | Starts inside cells with levels; multi-region meshes; BVH locate on the cut mesh; the outward direction of `piece vertex toward g`; the scaling of the axial error with offset and tilt; 2,000 of 91,201 warped faces on the mini mesh. |
| Task review | Passed. 5 should-fix items, none blocking. | Passed. 3 should-fix items, none blocking. |

## 3. What I ran

### 3.1 Flight harness (local; the harness is pure Python and quick)

- **Quick mode.** `python3 run.py --quick`, 6 s: 1,990 lines, `flight2x` 0 failures, `flight2` 11 (2 lost, 3 repeated,
  6 chords). This reproduces the document.
- **New warps and seeds.** `python3 run.py --geoms a,b,c,d --warps 1e-6,1e-8,0.5 --seeds 11,12 --n 400 --rules
  today,flight2,flight2x`:
  - 19,971 judged lines. `flight2x` has 0 wrong, 0 lost, 0 repeated and 0 chords over the bound.
  - `flight2` has 13 lost, 10 repeated and 43 chords, all on (d). Today's rule has 180 wrong and 5,314 lost.
  - The `touch` kind is only about one third generated at the tiny warps (164 to 196 lines against about 490 for the
    other kinds).
- **Cloud full run.** The task's two queued jobs had finished (`20261221-175719-w615-protoa-ab` and
  `20261221-175732-w615-protoa-cd`, exit 0). I fetched them.
  - **They are not line-for-line equal to `results/*-all.json`, contrary to section 7e of `w615-flight.md`.**
  - The line counts are equal in all 128 cells (case, rule). In 55 cells the counts of `today`, `flight1` or `flight2`
    move by a few. For example, `flight2` on c and d is 305 lost / 218 repeated / 1,143 chords in the cloud, against
    307 / 223 / 1,142 locally.
  - `flight2x` is 0 in both runs.
  - Cause: the generators in `lines.py` use `sin`, `cos`, `log10` and `10 **`, and these differ in the last bit between
    macOS and Linux libm. 8 of the 54 first-failure lines present in both runs have a different `P0` or `d` in the last
    bit.
  - The jobs also ran the harness as it was at submit time, about `8e034c95`. The changes after that do not touch the
    rules on warped meshes.
  - So the cloud run is a second, slightly different sample of 419,987 lines, and the verdict on `flight2x` holds on
    both samples. The task reviewer's "bit-identical" re-run was on the same machine.
- **The audit's 1,728 lines under every rule.** `python3 audit1728.py today flight2 flight2x`:
  - `flight2x` loses **1,340 of 1,728 at delta 0.02 and 1,295 at delta 0.2**. Today's rule loses 529 and 630. At delta
    0, every rule loses 0 of 1,632, because the flight rule does not run when no face is warped.
  - `w615-proto/boundary_starts.py` breaks this down: all 1,340 are `lost:NoCell`. Every one is a ray that starts
    exactly on the box boundary, going inward.
  - Started 1e-12 or 1e-8 inside the boundary, `flight2x` ends all 1,728 rays. Only "ended" was checked, not chords.
  - Where the starts are (`w615-proto/boundary_where.py 0.02`): 1,326 of the 1,340 start exactly on a box plane, and 14 are one
    ulp outside it (entry from outside). Of the starts exactly on a box plane, 361 end and 1,326 are lost.
  - Mechanism: rule step 1, the case "net == 0 and B empty". The located cell has no event behind the start, the
    relocation finds no other cell (there is none beyond the boundary), and the rule raises `NoCell`. That the boundary
    face's event at s = 0 falls ahead of the start by the perturbation in the lost ones, and behind it in the 361 that
    end, is my inference from this split; I did not print the event list of each line. The 14 one-ulp-outside starts
    are an entry from outside, which the rule does not cover either.
  - The rule in section 6 of `w615-flight.md` has no case for a start on a boundary face. The document lists boundary
    starts as not covered (section 11), but section 12's "zero on everything that was run" was not run on this set.
- **The red gate's cases** (`w615-proto/gate_model.py`: `graze_accept.rs` cases A, B, B', in-plane and C on geometry (b),
  deltas 0.02 and 0.2, started from every candidate cell):
  - Each delta has 32 runs: 16 boundary starts (A, B, B', in-plane on 4 faces) and 16 apex starts (C, both directions,
    from both cells).
  - `flight2x` fails 12 of the 16 boundary starts: A, B, B' and in-plane on 3 of the 4 faces, all `NoCell`.
  - It passes all 16 of the C runs.
  - With the start 1e-12 or 1e-8 inside the hull (`python3 gate_model.py flight2x 1e-12`), `flight2x` fails 0 of 32 by
    the gate's criterion (ended, chord total within 1e-9 of the hull chord). Today's rule fails 18 and 17 of 32 there.
  - Today's rule fails 17 of 32 at the boundary start.
  - As modelled, `flight2x` would therefore not turn the gate green until it has a boundary-start rule.

### 3.2 Cut harness (cloud)

- Job `20261222-004602-w615-final-cutslanted`: c3d-standard-8, profiles `smart-mesh` and `gate`, at my merge commit,
  `bash docs/design/w6/w615-cut/run-slanted.sh`. Exit 0, 8 tests passed, 2,268 W615 rows.
- The whole-set rows equal section 1.2 of `w615-cut.md` exactly, for example delta 0.02: uncut 704 lost, cut 13 lost and
  31 sums off.
- The g-family rows equal section 1.6 exactly: cut 13 / 21 / 794 against uncut 161 / 0 / 88; flat control 11 / 21 /
  1,161; Kuhn control 484 / 838 / 23,958.
- The rebuilt gate cases (A, B, B', in-plane, C) are 0 lost and 0 sums off at every delta.
- I did not re-run the mini mesh or the timing. For those I rely on the task reviewer, who fetched the timing job and
  re-ran the slanted rows byte for byte.

## 4. Why the flight line and not the cut

1. **The cut's losses come with the idea.** Each cut cell gets a new interior vertex `g` and new edges. The tracker
   already loses lines near vertices and edges of an ordinary tet mesh (Kuhn control: 484 of 46,320 lost). The cut brings
   that class into 79,359 cells of the mini mesh where it did not exist. No change to the cut removes it; a separate fix
   of the near-edge class would be needed.
2. **The flight line's loss has a known, local cause.** It is a missing case at a start on (or one ulp outside) a
   boundary face; moved 1e-12 inside, the same gate cases pass with the gate's own criterion. A fix is likely small, but
   it is not shown: it must be measured, not assumed.
3. **What the cut does better, said plainly.**
   - It is real compiled code on the real mesh.
   - It is measured for time and memory.
   - It needs no new exact arithmetic.
   - It passes the gate's own cases today.

   If the user values a green gate soon over no added failure class, the cut is the faster path. But it would make the
   tracker worse near `g`, and F27 asks for a candidate that "must lose no line on the hard cases".
4. **Today's tracker has a near-edge loss on all-planar tet meshes** (the Kuhn control). The flight rule by design never
   runs on such a mesh (bit identity), so it keeps that loss. This is a separate defect, not part of either candidate.

## 5. What must still be shown before either is built

For the flight line, in this order:
1. **A boundary-start rule** (a start on a boundary face, entry from outside, and the restart after a reflection), and
   then zero failures on: `audit1728.py flight2x`, `w615-proto/gate_model.py`, a new `start_boundary` kind in
   `lines.py`, and the existing full run.
2. **A compiled prototype in the test tree only** (as PROTOB did, copied into the cloud checkout, no crate change):
   - the rule in Rust, with the exact parameter comparison and the parameter tie-break;
   - run on the mini BEAVRS mesh with the cut task's line sets (grazing set, g family, generic rays);
   - checked against the Python reference on the four geometries.
3. **Time and memory on c3-standard-8.** Both sides in one job, interleaved, at least 3 rounds, on the mini mesh, where
   92% of the cells are planar convex cells that would lose their fast exit.
4. **The old-client refusal.** For example, a version or size argument that every state-taking C entry point checks
   before writing. The design is the orchestrator's (F26 item 5). It is not done.
5. **The entry points not yet modelled:** delta jumps, segment replay, region boundaries, `C_BVH` cells, and `locate`'s
   real choice of cell.

For the cut, if the user wants to keep it as a fallback: a rule for the near-`g` class, the 7.3e-4 chord-sum line
explained, and the old-client refusal.

## 6. Notes on the task documents (not blocking)

- `w615-flight.md` section 7e: replace "must equal line for line" with the cloud totals and the libm cause (section 3.1).
- `w615-flight.md` section 12: say that boundary starts (audit lines, gate cases) were not run under `flight2x`, and that
  they fail.
- `w615-flight.md` section 9: an old client is not refused by the validity equality, because its struct is too small.
- `w615-cut.md` VERDICT item 6 says the cut "would not make the grazing gate green by itself". Its own rows show 0 lost
  and 0 sums off on every rebuilt gate case. Either name the gate case that would stay red, or correct the sentence.
- The task reviewers' should-fix items stand: the warp-0 control command, the `reference.py` crash on in-plane lines, the
  scatter skip rule, the stale `dbg.py`, and the c3 inference about the cost per step.

## 7. Questions for the user

1. **Approve the next step for the flight line?** `flight2x` is not the rule F26 item 2 described; it needs more (exact
   parameters, a parameter tie-break, the line held in every cell of a mixed mesh, 64 bytes of state).
   Recommendation: yes to a next task, with no crate or contract change. First the boundary-start rule, then a compiled
   prototype in the test tree on the mini BEAVRS mesh with c3 timing (section 5, items 1 to 3). The contract request
   comes only after that, with the old-client refusal designed.
2. **Accept that, in a mesh with one warped face, every cell runs the flight rule?** This includes the planar convex
   cells, which lose bit identity with today's tracker and their fast exit. Geometry (d) shows that the exception
   (planar cells keep today's code) fails.
   Recommendation: yes in principle, conditional on the c3 timing of item 1.
3. **Should the near-edge loss of today's tracker on ordinary tet meshes be a separate task?** The Kuhn control loses
   484 of 46,320 lines with no warped face anywhere, and the flight rule never runs on such meshes.
   Recommendation: yes, as its own red measurement after the flight task. If that class is fixed, the cut's main
   objection goes away and the cut can be compared again as a cheaper option.
4. **Keep the cut's harness?** Recommendation: yes. Its mini-mesh line sets (grazing, g family, generic rays) and the
   Kuhn control are the test bed the compiled flight prototype should run on.
