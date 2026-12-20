# W6-14 TRACK: the tracker on warped faces (ruling F25 item 1)

Base `facc537b`. This first commit states the rule and its argument only. No code was changed.

## 1. What the tracker does today, and why lines are lost

`Core::face_crossings` crosses the line `(o, o + d)` with the fan of a face (triangles `(a_i, a_j, apex)`). Each edge test is an exact `orient3d` with zeros resolved by simulation of simplicity (ids: vertex index, apex `n_vertices + face`, the two line points the largest ids). So for the line as given in floating point the set of crossed triangles is exact and consistent: a line through a spoke or the apex is assigned to one side of it, and the crossings, taken with their sense, are those of a symbolically perturbed line.

Two things break on a warped face (`w613-audit.md` 2a):

* (B) `exit_generic` tests the entry face for a graze against its mean plane and then drops all its crossings. For a warped face the mean plane says nothing about the fan triangle entered.
* (A) The line is rebuilt in every step: the new origin is the rounded crossing point, and `o2 = o + d` rounds again. At the apex or on a spoke the rounded line is a different line from the one that made the crossing, so the exact predicate may assign it to another fan triangle, with the opposite sense. The recorded `entered_via` excludes only the entering sense of the face, so the outward crossing found at `t = 0` is accepted, the ray goes back, and the same happens in the other cell: steps of 0 or 1e-14 across `FaceId(1)`, 1e6 times (`graze-repro.log`). Case C (a start exactly at the apex along a tangent) is the same effect without a previous step.

## 2. The rule

Let `F` be a face of the cell `C` that the ray is in, `P` the point where the line meets `F`, and let a **cluster** be the set of crossings of `F` (any fan triangle, any sense) whose parameters differ from the first of them by at most `tie_width(o, t)` (the width the tracker already uses for ties). It is a function of `(F, o, d)` only. For the cluster, let `net = (number of outward crossings) - (number of entering crossings)` seen from `C`.

1. **A cluster is one geometric crossing if and only if its net is not zero.** `net = +1`: the ray leaves `C` through `F` (one exit; the face reported is `F`, the triangle reported, if recorded, the lowest triangle index of the outward members, a fixed order the other cell computes identically). `net = -1`: the ray enters `C` through `F`. `net = 0`: the line touches `F` and stays on one side; the cluster is no crossing at all and every member is dropped.
2. **Entry.** After a crossing of `F` into `C`, every crossing of `F` in the cluster at the entry point (parameter `<= tie_width` from the start, `>= -tol`) belongs to that crossing and is ignored, whatever triangle it is on and whatever its sense. Crossings of `F` farther along, on the same or on another triangle, are ordinary crossings and are decided by rule 1. They are not dropped by a plane test.
3. **Graze.** The dropping of a face the ray runs along is decided per fan triangle, by the plane of that triangle (the planar and triangular faces keep their plane): a triangle whose plane the direction cosine `|n_t . d| <= GRAZE_COS` is not crossed transversally and is not counted; the other triangles of the face stay crossable. `GRAZE_COS` is not changed.

## 3. Argument: one crossing for each geometric crossing, the same from both cells

Take a line. Perturb it symbolically (this is what the predicate does). A perturbed line crosses the fan surface at finitely many points, in the order along the line; the sense alternates between "into the left cell" and "into the right cell" because the fan surface closes the cells (the cell membership of a point alternates at every crossing). Consequently the net of any set of consecutive crossings is the change of cell across it, and it is the same for every small perturbation (a degree: it does not depend on how the zeros are resolved).

* A line through the apex or a spoke gives a cluster of 1, 2 or 3 crossings at one geometric point, depending on where rounding puts the line. Its net is 0 or +-1 for every rounding; a net of +-1 is a transversal crossing, a net of 0 a touch. Rule 1 counts the crossing once for net +-1 and not at all for 0, which is the geometric statement, whatever the rounding does to the multiplicity.
* Both cells decide with the same function of `(F, P, d)`: the cluster is the same set of triangles seen with the opposite sense, `net` changes sign, a non-zero net is a crossing for both and a zero net for neither. The cell that is entered ignores the cluster of its entry point (rule 2), so the crossing is not counted twice and the ping-pong, which needs a crossing found at `t = 0` after an entry, cannot start. A touching line (net 0) never leaves the cell it is in, so it does not visit the other cell at all; a zero-length chord is never produced by a touch.
* A line that crosses `F`, goes on in `C` and meets `F` again (graze, case B', a line parallel to the mean plane that re-crosses a warped face at a macroscopic distance) meets it in another cluster, farther than the tie width: ordinary crossing by rule 1. Rule 3 only decides about triangles the line runs along.
* No tolerance is added: the cluster width is `tie_width`, the entry window is the existing `tol`, `GRAZE_COS` and `planarity_tol` are unchanged. Two genuine crossings of `F` closer than `tie_width` are one cluster; if their net is 0 they are dropped. This is the resolution the tracker already has for ties between faces; it is stated, not new.
* On a planar face the fan is one plane, a cluster is one crossing with net +-1, the entry window ignores the crossing of the entry face as today, and nothing changes: the results on a mesh whose faces are all planar stay bit-identical (checked by the pins listed in the task).

## 4. Does one triangle index in the state give this? No.

The rule above is a function of the face, the entry point (already in the state: `pos`) and the direction. The decision it needs at the apex and on a spoke is on the set of triangles that meet at `P` and on their net sense, not on one of them. Recording the entered triangle `k` does not stop a hit on its neighbour `j` at distance zero, as the task says, and the rounding argument of section 1 shows why: the line is rebuilt, so the rebuilt line may cross `j` and not `k`. To stop it the entered cell has to ignore every crossing of the entry cluster, which makes `k` redundant. At a generic point the cluster is the single crossing and `k` is again implied by `F` and `P`. A state that carries `entered_tri` and a rule that ignores the whole cluster behaves exactly like a state without it; a rule that ignores only `k` is the failing behaviour of section 1.

**Exact need, for the orchestrator (blocked).** The property needs no new field in `TrackState` or `SmrtState`: it needs rules 1 to 3 in `crates/sm-rt` (`walk.rs`: `exit_generic`, `exit_convex` stays as it is for planar cells; the same cluster logic where the other trackers of the family search the exit of a cell: `world.rs`, `tracker.rs`, `analytic/tracker.rs`, `delta/jump.rs`, `delta/flight.rs` through the shared `Core` search). The contract's sentence ("`entered_via` excludes the face just crossed, so a ray never re-hits its entry face") is then replaced by one that is true: the crossings at the entry point are excluded, the others are not. That is a documentation change in `sm-rt-api` (`state.rs`) and no ABI change: `SmrtState`, the header, the Fortran module, the layout test and the ABI version stay as they are, so no client built against the old header breaks.

What the user approved (ruling F25 item 1) names `entered_tri`. The orchestrator decides which of these is still the approved change:

* (i) The tracker fix without the field (rules 1 to 3; `sm-rt` and the doc sentence of `state.rs`). Smaller, no ABI break, and the acceptance check `graze_accept.rs` and the other tests of the task apply unchanged.
* (ii) The field anyway, as a record of the representative triangle (the lowest outward member of the cluster) for diagnostics and for a reader of the state. It would not be read by the rule. Cost: `SmrtState` grows, the ABI version changes.

## 5. ABI facts, for the decision (read, not changed)

`SmrtState` is allocated by the caller; `smrt_get_state(ctx, out)` writes the struct. The library offers `smrt_version()` (`SMRT_ABI_VERSION 10200`, `types.rs`, `ffi/info.rs`) and a client may compare it; no entry point takes the client's header version or the size of the struct, so nothing refuses an old client today: a binary built against the old header and run against a library with a larger `SmrtState` meets a write past its buffer in `smrt_get_state`. If (ii) is chosen this is an open item (a check needs a size or version argument in an entry point, outside this task's ownership) and the version has to change as the rule in `smrt.h` says.
