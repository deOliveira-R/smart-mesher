# sm-boolean: refusals, codes and the classification of `Unsupported` sites

Written in W6-0b part 2 (task BOOL). The table is generated from the code at the commit that
introduces it: line numbers are those of that commit.

## Typed variants of `BooleanError` (W6-BL-9, F1 items 6 and 7, task items 1, 3, 4)

| Variant | Display | `OpError` it maps to | Code |
|---|---|---|---|
| `ImprintIncomplete { entity, detail }` (new) | `the imprint is incomplete at {entity}: {detail}; imprint them pairwise or unite the holed body with its filler first` | `Refused(Unsupported)` | `bool.imprint_incomplete` |
| `Internal(&'static str)` (new) | `internal error: {0}; this is a defect in the kernel, please report it with the model` | `Refused(Failed)` | `bool.internal` |
| `PinchedResult` (new, was `Unsupported(PINCHED_RESULT)`) | `unsupported: ` + `PINCHED_RESULT` (text unchanged) | `Unsupported` (text `PINCHED_RESULT`, unchanged) | none |
| `BranchingCuts` (new, was `Unsupported("the cut curves branch: ...")`) | `unsupported: ` + `BRANCHING_CUTS` (text unchanged) | `Unsupported` (text `BRANCHING_CUTS`, unchanged) | none |
| `NoTouch(String)` (new, was `Invalid("bodies do not touch: ...")`) | the string (unchanged) | `Invalid` (unchanged) | none |

`PinchedResult` and `BranchingCuts` are the two user-remediable `Unsupported` cases that
`sm-csgbrep` (`partition.rs`, `kernel()`) used to recognise by text. It switches to
`BooleanError::PinchedResult | BooleanError::BranchingCuts` (the old text match no longer sees
them, so until it switches they would fall to `csg.kernel`). `NoTouch` is what the unite fold
defers on (`boolean.rs`), no longer a prefix match on `Invalid`.

## The imprint outcome check

`imprint_bodies` checks its result and returns `ImprintIncomplete` (the caller rolls the operation
back) when: the fragments of a face it split do not add up to the face's area (relative 1e-6);
two fragments of different bodies that overlap (an interior point of one lies on the other) have
different areas, i.e. a coincidence the imprint did not complete; or a body that held a split
face changed volume (relative 1e-6). It tests the outcome, never the input configuration: the
valid concentric pin deck, the nested pin deck and the pairwise imprint pass
(`tests/it/slab_pins.rs`), the three failure paths are unit tests in `imprint.rs`, and with the
fix of the dropped closed edge (`pieces.rs`, `coplanar_pieces`) reverted the check fires on the old
one-pass pin deck (`ImprintIncomplete`, checked by hand).

## Classification of every `Unsupported(` site in `src/`

Classes: *unsupported input* (a valid input the kernel does not handle: stays `Unsupported`),
*user-fixable geometry* (the geometry can be changed to get a result: stays `Unsupported`),
*internal invariant (moved)* (a state the code should never reach: now `Internal`), *unsure
(stays)* (could be an internal gap or a limitation such as a virtual composite face that has no
plain surface; left as it is). Counts: internal invariant (moved) 22, unsupported input 16, unsure (stays) 35, user-fixable geometry 7.

| Site | Type | Message | Class |
|---|---|---|---|
| `arrange.rs:121` | `BooleanError` | a piece's curve is not in the store | internal invariant (moved) |
| `arrange.rs:433` | `BooleanError` | a cut lies on neither side of the cut just inserted (crossing cuts inside a face) | user-fixable geometry |
| `arrange.rs:461` | `BooleanError` | an empty cut chain | internal invariant (moved) |
| `arrange.rs:468` | `BooleanError` | a cut meets an inner loop at a vertex that occurs more than once in it | unsupported input |
| `arrange.rs:484` | `BooleanError` | a cut from an inner loop back to itself does not separate a crescent from the hole | unsupported input |
| `arrange.rs:598` | `BooleanError` | a multi-edge cut joins two different loops of a face (bridge_loops takes a single edge) | unsupported input |
| `arrange.rs:637` | `BooleanError` | interior cut does not close | unsure (stays) |
| `arrange.rs:668` (now `arrange.rs:677` and `arrange.rs:682`, `resolve_corner`) | `BooleanError` | a chain has one end at a repeated vertex of the face loop and the other end at a vertex that occurs once, so the second end has no corner to resolve | split by face. **Planar face: `TangentContact` (unsupported input, valid deck).** A repeated vertex on a planar face is a boundary that touches itself, which is a curve tangent to an edge of the face: a one-pass imprint of a slab whose edge is tangent to a pin circle (slab edge x = 0.5, pin r = 0.5, over a hex annulus and pin) reaches it, as the base did as `Unsupported("internal: ...")`. `code()` is `unsupported` (`OpError::Unsupported`, no typed code); `sm-csgbrep` takes it as a kernel limit (`partition::is_limit`), so the import gives `csg.unsupported`. Pinned by `slab_pins::a_slab_edge_tangent_to_a_pin_circle_is_a_typed_tangent_contact`, with the valid neighbours (edge at x = 0.45 and 0.55) in `a_slab_edge_off_the_pin_circle_imprints`. **Non-planar face (a pole or seam vertex): stays `Internal`**: no input is known that reaches it, so it cannot be told apart from an invariant failure (combine review, W6-0b part 2; follow-up FOLLOW-1) |
| `arrange.rs:671` | `BooleanError` | a face has no surface | unsure (stays) |
| `arrange.rs:692` | `BooleanError` | a pole edge has no Line2 pcurve | unsure (stays) |
| `arrange.rs:705` | `BooleanError` | a pole pcurve does not run along u | unsure (stays) |
| `arrange.rs:720` | `BooleanError` | the chain meets a pole at a longitude outside the pole edge | unsupported input |
| `arrange.rs:723` | `BooleanError` | vertex without point | internal invariant (moved) |
| `arrange.rs:755` | `BooleanError` | cannot tell which corner of a repeated vertex the cut attaches to | unsupported input |
| `arrange.rs:763` | `BooleanError` | a face has no surface | unsure (stays) |
| `arrange.rs:770` | `BooleanError` | an edge has no curve | unsure (stays) |
| `arrange.rs:773` | `BooleanError` | curve not in store | unsure (stays) |
| `arrange.rs:795` | `BooleanError` | a face has no surface | unsure (stays) |
| `arrange.rs:849` | `BooleanError` | a face has no surface | unsure (stays) |
| `arrange.rs:856` | `BooleanError` | an edge has no curve | unsure (stays) |
| `arrange.rs:859` | `BooleanError` | curve not in store | unsure (stays) |
| `assemble.rs:109` | `BooleanError` | cannot evaluate a face normal | unsure (stays) |
| `boolean.rs:97` | `BooleanError` | cannot evaluate a face normal | unsure (stays) |
| `boolean.rs:113` | `BooleanError` | cannot find a point inside a fragment | unsure (stays) |
| `boolean.rs:258` | `BooleanError` | the result has several volumes | user-fixable geometry |
| `boolean.rs:382` | `BooleanError` | a boolean operand shares its body with other cells: separate them first | unsupported input |
| `boolean.rs:577` | `BooleanError` | cannot evaluate a face normal | unsure (stays) |
| `copy.rs:23` | `BooleanError` | a vertex has no point | internal invariant (moved) |
| `copy.rs:36` | `BooleanError` | an edge has no ends | internal invariant (moved) |
| `faceclass.rs:76` | `BooleanError` | a face has no surface | unsure (stays) |
| `faceclass.rs:100` | `BooleanError` | an edge has no curve | unsure (stays) |
| `faceclass.rs:103` | `BooleanError` | curve not in store | unsure (stays) |
| `faceclass.rs:227` | `BooleanError` | a face has no surface | unsure (stays) |
| `faceclass.rs:242` | `BooleanError` | a face has no surface | unsure (stays) |
| `locate.rs:216` | `BooleanError` | a face of the volume has no surface | unsure (stays) |
| `locate.rs:220` | `BooleanError` | ray intersection is not available for a surface of the volume | unsupported input |
| `locate.rs:370` | `BooleanError` | no point confirmed inside the volume | unsure (stays) |
| `ops.rs:81` | `OpError` | the model has a kind of virtual topology this op cannot check: model.remove_virtual first | unsupported input |
| `ops.rs:102` | `OpError` | {v} is a prototype volume of an instance: instanced volumes cannot be edited | unsupported input |
| `ops.rs:883` | `OpError` | {} carries a surface webcut_surface cannot use (it takes a plane, cylinder, sphere, cone, torus or elliptic face) | unsupported input |
| `pieces.rs:270` | `BooleanError` | a face has no surface carrier | unsure (stays) |
| `pieces.rs:275` | `BooleanError` | a face has no surface carrier | unsure (stays) |
| `pieces.rs:307` | `BooleanError` | unknown intersection curve kind | internal invariant (moved) |
| `pieces.rs:310` | `BooleanError` | an intersection curve is unbounded: the window did not clip it | internal invariant (moved) |
| `pieces.rs:316` | `BooleanError` | unknown intersection result | internal invariant (moved) |
| `subdivide.rs:341` | `OpError` | {v} already carries a ring or sector tag: it is a piece of a subdivided pin | unsupported input |
| `toolbody.rs:98` | `BooleanError` | webcut supports plane, cylinder, sphere, cone, torus and elliptic tools | unsupported input |
| `webcut.rs:131` | `BooleanError` | webcut with imprint is not available yet | unsupported input |
| `webcut.rs:155` | `BooleanError` | webcut supports plane, cylinder, sphere, cone, torus and elliptic tools | unsupported input |
| `webcut.rs:175` | `BooleanError` | webcut of some volumes of a body that holds other cells: delete or separate them first | unsupported input |
| `webcut.rs:224` | `BooleanError` | cannot tell which side of the tool the volume lies on | unsure (stays) |
| `webcut.rs:257` | `BooleanError` | cannot find a point inside a fragment | unsure (stays) |
| `webcut.rs:258` | `BooleanError` | cannot evaluate a face normal | unsure (stays) |
| `webcut.rs:261` | `BooleanError` | the tool has no implicit form | unsure (stays) |
| `webcut.rs:268` | `BooleanError` | degenerate tool gradient | user-fixable geometry |
| `webcut.rs:274` | `BooleanError` | the tool does not separate the volume | user-fixable geometry |
| `webcut.rs:285` | `BooleanError` | cannot evaluate a face normal | unsure (stays) |
| `webcut.rs:626` | `BooleanError` | a face has no surface | unsure (stays) |
| `webcut.rs:662` | `BooleanError` | the tool surface coincides with the boundary of the volume | user-fixable geometry |
| `webcut.rs:786` | `BooleanError` | cannot evaluate a face normal | unsure (stays) |
| `webcut.rs:838` | `BooleanError` | the tool has no implicit form | unsure (stays) |
| `webcut.rs:859` | `BooleanError` | a cut edge has no ends | internal invariant (moved) |
| `webcut.rs:876` | `BooleanError` | a cut edge has no ends | internal invariant (moved) |
| `webcut.rs:883` | `BooleanError` | the cut curves do not close (the tool does not separate the volume) | user-fixable geometry |
| `webcut.rs:886` | `BooleanError` | a cut edge has no ends | internal invariant (moved) |
| `webcut.rs:940` | `BooleanError` | the tool produced no cut curves | unsure (stays) |
| `webcut.rs:1036` | `BooleanError` | a cut edge has no geometry | internal invariant (moved) |
| `webcut.rs:1041` | `BooleanError` | a cut edge has no ends | internal invariant (moved) |
| `webcut.rs:1060` | `BooleanError` | a cut edge has no geometry | internal invariant (moved) |
| `webcut.rs:1071` | `BooleanError` | a cut edge has no geometry | internal invariant (moved) |
| `webcut.rs:1078` | `BooleanError` | a cut loop around the cylinder has no seam crossing | unsure (stays) |
| `webcut.rs:1089` | `BooleanError` | a cut edge has no curve | internal invariant (moved) |
| `webcut.rs:1091` | `BooleanError` | cannot place a vertex on a cut edge | internal invariant (moved) |
| `webcut.rs:1102` | `BooleanError` | the seam vertex is not on the loop | internal invariant (moved) |
| `webcut.rs:1117` | `BooleanError` | the tool produced no cut curves | unsure (stays) |
| `webcut.rs:1144` | `BooleanError` | lost the seam vertex of a loop | internal invariant (moved) |
| `webcut.rs:1153` | `BooleanError` | the tool cuts the volume in an odd number of loops around the cylinder: it does not separate it | user-fixable geometry |
| `webcut.rs:1172` | `BooleanError` | vertex without point | internal invariant (moved) |
| `webcut.rs:1173` | `BooleanError` | vertex without point | internal invariant (moved) |
| `webcut.rs:1321` | `BooleanError` | a non-wrapping cut loop inside a wrapping cap crosses the seam of the cylinder | unsupported input |

## Kind changes (moved to `Internal`)

Every row of class *internal invariant (moved)* changed `OpError` kind from `Unsupported` to
`Failed` with code `bool.internal`, and its text from `X` to `internal error: X; this is a defect in
the kernel, please report it with the model`. `BooleanError::Display` changes the same way
(`unsupported: X` to `internal error: X; ...`). `sm-csgbrep` maps every `BooleanError` that is
not `PinchedResult`, `BranchingCuts` or `TangentContact` to `csg.kernel`, so no `csg.*` code moves
for these sites; the `model.*` ops report `bool.internal` where they reported `unsupported`.

## Warnings (not errors)

| Code | Raised when |
|---|---|
| `defeature.pass_cap` | `model.defeature`'s edge phase stopped at its limit of 16 passes while still collapsing edges (`DefeatureReport::pass_cap_reached`); short edges may remain, run it again. It is also set when the last allowed pass finishes the work exactly (a harmless false warning) |
