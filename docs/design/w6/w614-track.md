# W6-14 TRACK: the tracker on warped faces (ruling F25 item 1)

Base `facc537b`. Second version of the first commit, after the Opus review of the first: the rule is restated, tested against the
reviewer's failure in exact arithmetic (`w614-track/`), and section 4 is argued again. No library code was changed. The result is
the designed stop of the task: one triangle index in the state does not give the property; the exact need is in section 4 and in
the report's `blocked`.

## 1. What the tracker does today, and why lines are lost

`Core::face_crossings` crosses the line `(o, o2 = fl(o + d))` with the fan of a face (triangles `(a_i, a_j, apex)`). Each edge test is an
exact `orient3d`, zeros resolved by simulation of simplicity (SoS; ids: vertex index, apex `n_vertices + face`, the two line
points the largest ids). For the pair of floats `(o, o2)` the set of crossed triangles is therefore exact and consistent: it is the
crossing set of a symbolically perturbed line `L_eps` that is the same for every caller who passes the same pair.

Two things break on a warped face (`w613-audit.md` 2a):

* (B) `exit_generic` tests the entry face against its mean plane and then drops all its crossings.
* (A) The line is rebuilt in every step: the new origin `P'` is the rounded crossing point and `o2` is rounded again. `P'` is within
  about `eps |o|` of the surface, on an unknown side of it, and the rebuilt line is a different line from the one that made the
  crossing. The recorded `entered_via` excludes only the entering sense of the face.

## 2. What a decision on the rebuilt line cannot do (measured)

A cell that has just been entered starts inside the cluster of crossings of the face it entered through. A net (outward minus
entering crossings of a cluster) is a degree only when the ray is wholly before or wholly after the cluster; from a start inside the
cluster it is not. Two facts follow, both measured in exact rational arithmetic (`w614-track/sim.py`, `sim_results.log`: one warped quad at
offset `(100.1, 99.7, 0.3)`, warp `h = 0.02` and `0.2`, 4,000 lines per seed through the apex or along a spoke, tilt `1e-9` to `1e-1` from
a fan triangle's plane; the line is walked from 5e-4 before the apex, each step rebuilt from the rounded exit point, as the tracker does;
the reference is the cluster sequence of the first line, the one the walk starts on):

* The rebuilt line is a different line, and `P'` can be on the other side of the surface: the crossings of the rebuilt line can
  have a different net over the same stretch (example: the first line crosses `[in, out]` 5e-11 apart, the rebuilt line crosses
  `[in, out]` on two other triangles that are net 0 and the chord is lost). The ray then ends in the wrong cell.
* Rule "ignore the cluster at the entry point (window `tie_width`) and decide the rest by net" (the first version of this
  document, `cur`): 229, 234, 240 and 206 of about 3,700 lines per case end in the wrong cell.
* Rule "exclude the entered fan triangle only" (what `entered_tri` alone gives, `tri`): 227, 225, 248 and 205 of about 3,700; and in
  7 to 24 per case the ray makes four or more crossings (12 in the worst: the ping-pong of w613-audit 2a, steps of 1e-10 to 1e-7).
* The reviewer's probe (`apex3.py`) finds the same: outward crossings of the rebuilt line at 1e-10 to 8.6e-7, beyond any
  `tie_width`, where the first line has none.
* A window that follows the conditioning (a crossing of triangle `t` within `K tie_width / |n_t.d|` is ignored, `w614-track/cand.py`,
  `K` from 1 to 1,000) does not help either: removing members of a cluster breaks its net (the reviewer's second point), and the
  residual failures stay (3 to 8 of about 2,000).

So no rule on the rebuilt line with the entered triangle's index in the state has the property. This is not a defect of one
tolerance: the information that decides the crossing (which side of the surface the line really was on, and the exact line) is
destroyed by the rounding of `P'`.

## 3. The rule: decide on the line as it was before the step

**Flight line.** The line `(o_f, o2_f = fl(o_f + d))` of the step that crossed the non-planar face `F`, with `s_e`, the parameter on it
(from `o_f`) of the crossing that was taken. Both are in the state (section 4). Everything that is decided about `F` in the cell
entered is decided on this line, never on the rebuilt one.

**Crossing list.** For a line `(o_f, d)` and a face `F`: all crossings `(s, tri, sense)` of the fan, `s` the parameter of the plane
intersection, ordered by `(s, tri)`. Two numbers decide: a `cluster` is a maximal chain with gaps `<= tie_width(o_f, s)`; the
`net` of a cluster seen from a cell is outward minus entering crossings.

1. **Exit through `F`.** A cell on `F`'s side leaves through the first cluster after the start with net `> 0`; clusters with net `<= 0`
   are not crossings (net 0 is a touch; net `< 0` is not an exit of this cell). The parameter of the exit is the first member of the
   cluster.
2. **Entry.** The cell entered has `s_e` recorded. Every crossing of `F` with `s <= s_e + (the extent of that cluster)`, i.e. the
   whole consumed cluster, is behind it, whatever triangle or sense. The next crossing of `F` decided is the first cluster beyond.
   Both cells compute the crossing list from the same two floats with the same function, so they see the same list, the same
   clusters, the same nets, with the sign of the sense reversed: there is nothing to disagree about, and the consumed cluster is the
   one the other cell used, not one estimated again.
3. **Other faces.** Faces other than `F` are searched on the rebuilt line as today. Their parameters are converted to the flight
   parameter by adding `s_e` before comparing with a later crossing of `F`. (Conversion error `eps s_e` is below `tie_width`, so
   it only matters between faces tied within `tie_width`, which the exit search already resolves by face id.)
4. **Near-tangent triangles.** The parameter of a crossing of a triangle with `|n_t.d|` small is `nt.(a - o)/nt.d` with a
   relative error of `eps |o| / (|nt| |n_t.d|)`: for a triangle the line runs almost along it can exceed `tie_width` and can put the
   crossing into the wrong cluster. These parameters have to be computed with the same exactness as the predicate (expansion
   arithmetic, or an interval for the triangle's extent when the quotient is not determined) before clusters are formed. This is an
   obligation of the implementation, to be tested against the exact reference of `w614-track/`; it is not shown here.
5. **Graze drop.** For a non-planar face the plane test of `exit_generic` (`graze`) is removed and nothing replaces it: the crossings
   of the face are decided by 1 to 4. `GRAZE_COS` is not changed and keeps its meaning for planar faces (below).

## 4. What the state must carry: more than one triangle index

The line `(o_f, d)` and the parameter `s_e` are not in `TrackState` and cannot be derived from it: `pos` is `fl(o_f + s_e d)`, a rounded
point. Recording the entered triangle `k` stops a hit on `k`, but section 2 shows it is neither necessary nor sufficient. The exact
need, for the orchestrator to decide whether it is still the change the user approved:

* `TrackState`: the flight line's origin `flight_o: [f64; 3]` and the parameter `flight_s: f64` of the consumed cluster, and a
  validity flag (or `NaN` in `flight_s`); optionally `entered_tri` (the triangle of the first member, for a reader of the state;
  not read by the rule). Set where the tracker crosses a non-planar face (`world.rs`, `tracker.rs`, `analytic/tracker.rs`,
  `delta/jump.rs`, `delta/flight.rs`, `segments.rs` and `stub.rs` for a replay); reset where `entered_via` is reset and by every
  crossing of a planar or triangular face (the next step then starts a new flight).
* `SmrtState` (C): the four doubles and the flag appended after the existing fields (offsets of existing fields unchanged);
  `smrt.h`, `smrt.f90`, `types.rs`, `convert.rs`, the layout test, `DESIGN.md`, and the ABI version (`SMRT_ABI_VERSION 10200`,
  changes as the rule in `smrt.h` says for a layout change).
* The doc sentence of `state.rs` becomes true: the crossings of the face's cluster at the entry are excluded, the later ones are
  not.

An old client: `SmrtState` is allocated by the caller and `smrt_get_state(ctx, out)` writes the whole struct; the library offers
`smrt_version()` (`types.rs`, `ffi/info.rs`) that a client may compare, but no entry point takes the client's header version or the
size of the struct. Nothing refuses an old client today: a binary built against the old header and run against the new library meets
a write past its buffer in `smrt_get_state`. That is an open item, to be reported; a check needs a size or version argument in an
entry point, outside this task's ownership.

## 5. Argument for each geometric case (on the flight line)

The crossing list of a pair of floats is the exact crossing set of one fixed line `L_eps` (the same for every caller, SoS consistent
across the edges shared by triangles). Along `L_eps` the crossings of `F` alternate between the two cells, so the net over any
set of consecutive crossings is the change of cell over it, independent of how zeros are resolved. Clusters made by the gap rule are
consecutive in the true order as long as the parameters are accurate to `tie_width` (item 4 of section 3); then:

* **Generic crossing.** One member: net `+-1`, one crossing, consumed by the cell entered.
* **Through the apex or a spoke.** 1 to 3 members at one geometric point: net `0` or `+-1` for every rounding; a touch (0) is no
  crossing for either cell, a net of `+-1` is one crossing for both, found by the first cell on the line, consumed whole by the second.
* **Along a spoke, in the plane of one fan triangle.** The line meets the triangle `k` along a segment (not at a point); the crossings
  of the neighbours `k-1` and `k+1` are then at the two ends of the segment (spokes) and the list holds `k` with a parameter
  determined to the accuracy of item 4 (the interval of the segment). All members are kept (no removal: the net is a degree only over
  the full set); `k` is in the cluster by its interval, not by the centroid fallback of `tri_t`. The decision is the net of the
  whole group, the same from both cells because it is the same list. The configuration "left cell before, right cell after" has
  net `+-1` over the group whatever triangle the perturbation puts it on.
* **A touch without crossing** (a line tangent to the warped surface): net 0, dropped; neither cell sees it, no zero-length step.
* **A genuine second crossing** (a line parallel to the mean plane that re-crosses the warped face): beyond the consumed cluster by
  more than `tie_width`: an ordinary crossing of rule 1, decided on the same line. (The B' case: it is no longer dropped by a plane test.)
* **Two genuine crossings closer than `tie_width`** are one cluster; with net 0 they are a touch. Same resolution as ties
  between faces, stated, not new.
* No tolerance is added or changed: `tie_width`, `tol`, `GRAZE_COS`, `planarity_tol`.

## 6. Planar faces: identical by construction, not by argument

The new logic is reachable only when the entry face lacks `F_PLANAR`. For every planar or triangular entry face `exit_generic` and
`exit_convex` run the expressions they run today: `f == entry && (!outward || graze)` drops every entering crossing of the entry face
at any `t`, `graze` is the mean-plane test, and `decide_exit` is unchanged. A cell with only planar faces never reads the flight
line. The state carries the flag "no flight line" for these and every rtbench hash and planar pin stays as it is; a pin that moves is a
defect.

## 7. Case C: a located start

A start found by `locate` has no previous step and no flight line: it is not a crossing of `F` into `C`, `flight` is none. The cell
is the one `locate` chose, and that decision is final (it is not recomputed from a net): `generic_probe` takes the cell in which a
raycast says the point `p + 1e-3 tol w` or `p + 2 tol w` is inside (rank 0), else the lowest tangent cell (rank 2), `w` the direction.
The flight line of the first step is the line from `p` itself (`o_f = p`, `s_e = 0`); the cluster of `F` that has a member in
`[-tol, tie_width]` is behind the start, every member, the same rule as an entry; later clusters are decided by net on this line.
Two cells that could both have been located (a tangent start) differ only in which of them the start is placed in; either way
the line is then consistent with its own list. Agreement of locate with the net at `t = 0` is not claimed in the rounding regime: where
the raycast of `locate` and the net of the line disagree the ray meets a later cluster with a sense that does not fit its cell;
this is today's `Sense` path, followed by the graze nudge. The tests of `graze_accept` (start at the apex along a tangent) and the
seeded apex lines of the mini mesh measure how often; they are the test of this rule, not an argument for it.

## 8. What was not done

No code. Not shown: items 3 and 4 of section 3 (the conversion between parameters and the exact parameter of near-tangent
triangles) are obligations of the implementation. The flight-line rule has no row in `sim.py` because on the first line it is the
reference by construction; its tests are the acceptance check, the constructed pair with the independent reference, and the
seeded lines on the mini mesh of the task.

Files: `w614-track/sim.py` (walk and measurements of section 2), `w614-track/cand.py` (the conditioning window), `w614-track/apex_lib.py`
(exact line-triangle crossing), `w614-track/sim_results.log`.
