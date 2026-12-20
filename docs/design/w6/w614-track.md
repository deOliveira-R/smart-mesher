# W6-14 TRACK: the tracker on warped faces (ruling F25 item 1)

Base `facc537b`. Fifth version (fourth Opus review: ABI version, rule 3 and section 6 restated on the kept line, the validity rule made exact, the open part stated as open). Fourth version of the first commit, after the third Opus review (state need restated with the validity rule and
the fate of the line at every entry point; the flight line kept on entering any cell that has a non-planar face; the straddling cluster
argued, and what stays open said). Third version, after the second Opus review (flight line inherited, rule 3 on the flight line, case C by the cluster net). Second version, after the first review: the rule is restated, tested against the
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

**Flight line.** The line `(o_f, o2_f = fl(o_f + d))` on which a crossing of the non-planar face `F` was decided, with `s_e`, the
parameter on it (from `o_f`) of the first member of the cluster taken. Both are in the state (section 4). Everything that is decided
about `F` in the cell entered is decided on this line, never on the rebuilt one. The flight line is INHERITED: when the exit through
a non-planar face was decided on the cell's flight line, the cell entered keeps `flight_o` unchanged and only `flight_s` moves, to the
first member of the cluster taken. A new flight line (`flight_o` = the step's origin) starts only when the crossing was decided on the
rebuilt line, that is, from a cell that holds no flight line. The line is kept (inherited) at EVERY crossing, whatever the sense of
the face crossed (planar, triangular or warped), into a cell that has any non-planar face; it is cleared only on entering a cell
whose faces are all planar (that cell runs today's code and never reads it). Reason (third review): a cell entered through a planar
face G, whose warped face F lies within `eps |o| / |n_t.d|` of G's crossing along the line, would otherwise decide F on the line
rebuilt from the rounded `P'`, the method section 2 measures as failing (F's crossing can move behind the start or onto another
triangle). A planar face's sense does not depend on the origin, a warped face's does. A mesh whose faces are all planar never sets
the line: bit-identity holds. (Measured: a
variant that re-anchors at every crossing, each crossing recording the rebuilt origin of its own step, ends 2, 1, 0 and 0 of about
3,700 lines in the wrong cell for `(h, seed)` = (0.02, 1), (0.2, 1), (0.02, 3), (0.2, 3); e.g. h = 0.02, seed 1, tilt 4.39e-9, three
real crossings at -1.7e-15 (tri 3), 2.6e-12 (tri 2), 9.5e-9 (tri 1): re-anchoring after the second drops the third.)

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
3. **Other faces.** A cell that holds a flight line decides EVERY one of its faces on that line, planar ones included (no conversion
   between the rebuilt and the flight parameters is made: it is not accurate, for a face `G` the line nearly runs along the two
   parameters differ by about `eps |o| / |n_G.d|`, the conditioning of section 2, up to 1e-5 at tilt 1e-9, and near an edge shared by
   `F` and `G` the cell could order the next crossing of `F` against `G` differently from either line). An exit through ANY face
   (non-planar, planar or triangular) keeps the line (the flight line section) when the cell entered has a non-planar face; the cell
   entered then decides on it, whatever the type of its entry face. Only an exit into a cell whose faces are all planar clears it, and
   that cell runs today's code, which drops the planar entry face.
4. **Near-tangent triangles.** The parameter of a crossing of a triangle with `|n_t.d|` small is `nt.(a - o)/nt.d` with a
   relative error of `eps |o| / (|nt| |n_t.d|)`: for a triangle the line runs almost along it can exceed `tie_width` and can put the
   crossing into the wrong cluster. These parameters have to be computed with the same exactness as the predicate (expansion
   arithmetic, or an interval for the triangle's extent when the quotient is not determined) before clusters are formed. This is an
   obligation of the implementation, to be tested against the exact reference of `w614-track/`; it is not shown here.
5. **Graze drop.** For a non-planar face the plane test of `exit_generic` (`graze`) is removed and nothing replaces it: the crossings
   of the face are decided by 1 to 4. `GRAZE_COS` is not changed and keeps its meaning for planar faces (below).

## 4. What the state must carry: the flight line, its validity, and what each entry point does with it

Need, restated (this is more than the `entered_tri` the user approved; the orchestrator decides). In `TrackState`:

* `flight_o: [f64; 3]`, `flight_dir: [f64; 3]` (the direction the line was decided with), `flight_s: f64` (the parameter from `flight_o`
  of the END of the cluster consumed: everything of the entry face at `s <= flight_s` is behind; the first member needed for the exit
  parameter is recomputed from the list), `flight_t: f64` (the parameter of `pos` on the line, see the validity rule), and
  `flight_valid: u32`. Eight doubles and one word. `entered_tri` is dropped from the
  need: the rule never reads it (it may stay for readers of the state; it is derived from the first member).
* `SmrtState` (C): the same, appended after the existing fields, no offset moves; `smrt.h`, `smrt.f90`, `types.rs`, `convert.rs`,
  layout test, `DESIGN.md`, examples/bench if they build the state. The ABI version changes as the rule in `DESIGN.md` (lines 114 to
  117) says for a layout change: major, `SMRT_ABI_VERSION` 10200 -> 20000 (header, `types.rs`, `smrt.f90`, `abi.rs`, `header.rs` and
  `chords.c` follow). Appending any field to `SmrtState` is a layout change, `entered_tri` alone as well as the flight line.

**How `pos` is advanced while a line is held, and the validity rule.** The line is the pair `(o_f, o2_f = fl(o_f + d))`; let
`u = o2_f - o_f` (the direction of the pair, what the predicates use). While a flight line is held, EVERY position the tracker
writes is computed from the line and never chained: `pos = fl(o_f + t u)` componentwise, with `t` the parameter of the event (the
exit parameter of the step, or `flight_t + length` for a Limit step), and `flight_t = t` is stored. The track length of a step is the
difference of two parameters, not a sum of rounded points. One rounding per position, so `|pos - (o_f + t u)| <= eps |pos|`
whatever `t` is: the bound is the rounding of one operation, it does not grow with the distance travelled or the number of cells
crossed, and it is no tolerance of the tracker. The validity rule is then an EQUALITY, not a distance: the line is used only if
`flight_valid == 1` (any other value, garbage included, is "no line"), all eight doubles are finite, `dir` is bit-identical to
`flight_dir`, `entered_via` is a face of the cell, and `pos` is bit-identical, componentwise, to `fl(o_f + flight_t u)`. There is no
constant `c` and no test that can fail by distance: a state the tracker left always passes, a state anyone else wrote (a hand-written
`pos`, an old state, a client that scattered and moved) fails and is decided as case C. The exit through a face inherits the line
and the cell entered starts at `pos = fl(o_f + t_exit u)`, which is `flight_t` again. The position on the face is thus within
`eps |pos|` of the exact crossing point of the line `L_eps`, the same for the two cells, and the next crossing of the same line is
decided from the same pair of floats, not from the rounded point. Blindness, said: bit equality does not prove that the client did
not restore an old state with a matching `pos`; a line that passes is still the legitimate line through `pos` with the ray's
direction, so the worst a stale line does is decide that start as case C would. For `s_e` about 0 (case C) the flight line IS the
line from `pos`.

**Each entry point.**

| entry point | flight line |
|---|---|
| `init` / `locate` (`tracker.rs:608`, `world.rs`, stub) | cleared (`flight_valid = 0`); the start is case C (section 7) |
| generic step, exit through a non-planar face, cell entered has a non-planar face | kept (inherited) or started (section 3); `flight_s` moves to the end of the cluster consumed |
| exit through any face into a cell that has a non-planar face | kept: the same `flight_o`, `flight_dir`; if none, a new line from the step's origin |
| exit into a cell whose faces are all planar | cleared |
| Limit step (`tracker.rs` limit, `delta/jump.rs:181`) | kept, `flight_o`, `flight_dir`, `flight_s` unchanged; `pos = fl(o_f + t' u)` with `t'` the new parameter, `flight_t = t'` (never chained from the old `pos`). Clearing it would put the next step back on the rebuilt line, the failure of section 2. If the Limit lands inside the consumed cluster (`s <= flight_s`) the cluster stays consumed |
| delta jump to a collision site inside the cell, `entered_via` set to `None` (`delta/jump.rs:191`, `flight.rs`) | cleared with `entered_via`: the point is not on a face any more; a start on a face is case C |
| `smrt_set_direction`, and a Rust client writing `TrackState.dir` (scatter) | `dir` no longer equals `flight_dir`: the validity rule rejects it by itself (no code path needed for Rust clients); `smrt_set_direction` additionally sets `flight_valid = 0`. The excluded entry face is kept (as the C doc says) but there is no flight line: the new direction is a new ray from `pos`, decided as case C, which agrees with the other cell by the same argument as a located start |
| `smrt_set_state` / `state_in` | copies the eight doubles and the word; the validity rule above decides at the next step. An old client's struct is read past its end (below), so its fields are garbage: `flight_valid != 1` is the common case, and a garbage that also reproduces `pos` bit for bit through `fl(o_f + flight_t u)` describes a line through `pos` with the ray's direction |
| replay (`segments.rs`, `stub.rs`) | a replay re-derives the state of a segment end by `locate` (`segments.rs:823`) and so clears the line; it then starts at case C. A replay that must be bit-identical to the live run on a warped mesh needs `pre` and the line of each segment end recorded: stated as an open item (planar meshes are not affected) |
| region boundary / reflect at the box (`tracker.rs:777` to `825`) | cleared |

**An old client and the version.** `SmrtState` is allocated by the caller; `smrt_get_state(ctx, out)` writes the whole new struct and
`smrt_set_state` reads it. The library offers `smrt_version()` (`types.rs`, `ffi/info.rs`) that a client may compare, but no entry
point takes the client's header version or the size of the struct. What counts is the layout change (the struct grows), the part of
the version the header's rule calls a layout change. Nothing refuses an old client today: a binary built against the old header and
run against the new library gets a write past its buffer in `smrt_get_state` and a read past its end in `smrt_set_state`. That is an
open item: a check needs a size or version argument in an entry point, outside this task's ownership. `state_in` already validates
`levels_total == levels_len` and the cell and region ids, which refuse some garbage, not all.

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
* **Line along a boundary edge of `F` shared with another face `G` of the cell.** Both `F` and `G` are decided on the same flight
  line and the same exact predicate set, so the order of the crossings of `F` and `G` is one order for both cells; the inherited line
  does not change when the ray moves to the next cell. To be tested on the constructed pair and the mini mesh.
* **A cell entered through a planar face with a warped face of its own just behind the crossing.** The line is inherited, so the
  cell decides the warped face on the flight line, the line on which the exit of the previous cell was decided: its crossing of
  `F` is where the exact list puts it, before or after the start by the list and not by the rounded `P'`. Nothing is rebuilt.
* **Line along a boundary edge of `F` shared with another face `G` of the cell, a cluster of `G` that straddles the start.** What is
  established. (i) Cluster merging must be across the faces of the cell: a gap rule per face leaves `F` and `G` members interleaved,
  and the net of one face's members is not a degree. The cell merges the crossings of all its own faces, one list sorted by
  `(s, face, tri)`, one gap rule; the net of a merged cluster is the degree of the closed boundary of the cell over consecutive
  crossings, in `{-1, 0, +1}` by alternation along `L_eps`. A cluster that straddles the start is then not split: the cell entered
  through `F` is entered at the merged cluster whose net is `-1` for it, and its exit is decided after the end of that merged
  cluster. (ii) Both cells that share `G` read the same crossing list of `G` from the same two floats, so for `G` they see the same
  members; their merged clusters differ only by the members of their other faces. (iii) What is NOT shown: when the merged clusters of
  the two cells have different extents (cell `A` has face `H` near the edge where `B` has `G`), `A` is left after its merged
  cluster and `B` entered after its own, and between the two ends the line is in neither cell by the net rule. A line through an
  edge goes between cells that need not share a face (diagonal across an edge of four cells): `A -> B -> C` with a zero-length step
  in `B` (net 0 for `B`) is the legitimate result, and one step of zero length is allowed there, not repeated. The rule that produces
  it without a ping-pong is a total order of the events in `L_eps` order (exact comparison of parameters across triangles and
  faces, ties by the perturbation, not by id), each cell considering only events after the entry event in that order. Item 4 of
  section 3 is the same obligation. The tilts down to 1e-9 are inside this obligation and the claim is not proved here: the
  proof needs the exact order, and a simulation of `A -> B -> C` on the constructed pair at tilts 1e-9 to 1e-1 against `sim.py`'s
  exact reference, which this document does not contain. This is open; the verdict is not "the property is established".
* **A touch without crossing** (a line tangent to the warped surface): net 0, dropped; neither cell sees it, no zero-length step.
* **A genuine second crossing** (a line parallel to the mean plane that re-crosses the warped face): beyond the consumed cluster by
  more than `tie_width`: an ordinary crossing of rule 1, decided on the same line. (The B' case: it is no longer dropped by a plane test.)
* **Two genuine crossings closer than `tie_width`** are one cluster; with net 0 they are a touch. Same resolution as ties
  between faces, stated, not new.
* No tolerance is added or changed: `tie_width`, `tol`, `GRAZE_COS`, `planarity_tol`.

## 6. Planar faces: identical by construction, not by argument

The bit-identity of a mesh whose faces are all planar rests on one fact: such a mesh never sets the flight line. The line starts only
in the exit through a non-planar face (section 3), and a mesh with none has no such exit, so `flight_valid` stays 0 at every step,
every cell runs the expressions it runs today (`f == entry && (!outward || graze)` drops every entering crossing of the entry face at
any `t`, `graze` is the mean-plane test, `decide_exit` is unchanged) and `pos` is written by today's code. This does not depend on
the type of the entry face. On a MIXED mesh the statement is different and weaker, said so: a cell with a non-planar face that is
entered with a flight line held decides on it even through a planar entry face (section 3, rule 3), so on such a mesh the results of
planar-entry cells next to a warped face may move; those are warped-mesh results, which are meant to change. Every rtbench hash and
every planar pin stays as it is; a pin that moves is a defect.

## 7. Case C: a located start

A start found by `locate` has no previous step and no flight line. The cell is the one `locate` chose. Rule: at a located start on a
non-planar face, take the crossing list of the line from `p` (`o_f = p`) and the cluster with a member in `[-tol, tie_width]`. If its
net seen from the located cell is `+1`, the first step is one zero-length crossing into the neighbour, recorded with the flight line
(`o_f = p`, `s_e` = that cluster's first member). If the net is `0` or `-1`, the cluster is behind the start. The rule is
deterministic and the same from both cells, because both read the same list, and there is at most one zero step (the cluster is then
consumed). It does not rely on agreement between `locate` and the line: the net decides, so the ray cannot stay in a cell the line has
already left. The tests of `graze_accept` (start at the apex along a tangent) and the seeded apex lines of the mini mesh test it.

## 8. What was not done

Status after the fourth review: the validity rule and the contradictions are repaired in this version; the property is NOT established and
this item stays open on two parts: the total order of events across faces along `L_eps` with ties broken by the perturbation (the
straddling cluster and `A -> B -> C`, section 5), and the exact parameters of near-tangent triangles (item 4 of section 3). Closing
them needs either a proof or an exact-arithmetic prototype of `A -> B -> C` on the constructed pair at tilts 1e-9 to 1e-1 against
`sim.py`; neither is in this commit. No implementation was started, so none of the end tests (graze_accept in the crate, the probe,
grazing lines on the mini mesh, cloud jobs, rtbench, timings) has been run.

No code. The state need (section 4) is larger than the change the user approved (`entered_tri` and nothing else), so the orchestrator
rules first. Not shown: items 3 and 4 of section 3 (the exact parameter of near-tangent triangles, and the exact cross-face order) and
the straddling cluster of section 5 (open, reason given there). The flight-line rule has no row in `sim.py` because on the first line it
is the reference by construction; the acceptance check, the constructed pair with the independent reference and the seeded lines on the
mini mesh are the tests once the need is ruled on.

Files: `w614-track/sim.py` (walk and measurements of section 2), `w614-track/cand.py` (the conditioning window), `w614-track/apex_lib.py`
(exact line-triangle crossing), `w614-track/sim_results.log`.
