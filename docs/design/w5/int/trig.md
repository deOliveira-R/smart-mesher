# W5-0-TRIG: std trig and transcendentals outside `sm-geom-api` (measurement, scratch commit)

Start `0ae1533`; code on scratch commit `0f6bec5`, this file on top. Nothing here is meant to be merged as is; it is a
measurement. Background: `docs/design/w4/int/c12.md`, `crates/sm-geom-api/src/fmath.rs` (C12 rung 2).

## Result

1. 168 source lines with std transcendentals in non-test code outside `sm-geom-api` can reach a hash (model, mesh
   coordinates, sizing, decisions), in 23 crates; 26 more rows are ray tracer runtime, bench or view-only (not routed).
   Table at the end.
2. Routing every hash-reachable call through one portable helper (new crate `sm-fmath`) moves **no row** in the census on
   macOS: `census.sh --no-linux --compare docs/design/w4/census-base.txt` prints `0 differing of 533 keys` (no W2-W3c
   row, no W4 row, no golden-reviewed row, no script, no kind moves). So there is no user decision on a moved W2-W3c row.
3. `tools/platform/hashes.sh` in a native Linux arm64 container (ubuntu 24.04, glibc 2.39, rustc 1.99.1) and on macOS
   arm64: all 1040 lines (the 108 pinned in `expected.txt`, plus the per-node `node.NNN.*` and `curved_probe` lines) are
   equal. **macOS == Linux on every row.**
4. The raw `w4_regions` digests become equal on macOS arm64 and Linux arm64 (`milestone_w4_regions` prints them):
   `lattice.smsh` `d12fee2472064df8296c1a19eef397648689363ad09bc0c4639b54c3d41eefef`,
   `lattice.smrt` `3e32978c0235d46d436e4a58abc581acad06483e0b05d941ee59864df6d4868b`.
   They are not the values pinned today (`PINS` in `crates/sm-cli/tests/milestone_w4_regions.rs`: macOS `e46968ca...` /
   `ef6ae53d...`, Linux x86_64 `acaa5d69...` / `b9fc35eb...`), so that test fails on macOS on this commit (line 573,
   `the_exports_are_identical_across_front_ends_runs_and_thread_counts`) until the pins are re-blessed: the raw bytes move
   although every identity hash is unchanged. Linux x86_64 was not measured (no x86 host here; CI would show it).
5. A `clippy.toml` `disallowed-methods` ban on `f64` trig flags nothing in the 23 routed crates; the remaining hits are
   the ray tracer crates, `sm-tess`, `sm-testkit` and test code (counts below).

## Where the helper lives

Proposal: **a small new crate `sm-fmath`** (`crates/sm-fmath`, one dependency `libm = "=0.2.16"`, the same pin as
`sm-geom-api`) with an `f64` extension trait `FMath`: `fm_sin`, `fm_cos`, `fm_sin_cos`, `fm_tan`, `fm_atan`, `fm_atan2`,
`fm_asin`, `fm_acos`, `fm_hypot`, `fm_exp`, `fm_exp_m1`, `fm_ln`, `fm_ln_1p`, `fm_log2`, `fm_log10`, `fm_powf`, `fm_cbrt`,
`fm_sinh`, `fm_cosh` (scratch: `crates/sm-fmath/src/lib.rs`).

Why a new crate and not `sm-geom-api::fmath` made `pub`:

* `sm-geom-api` is a frozen contract: a `pub` fmath is an API change, and each later function (`exp_m1`, `ln_1p`,
  `log10`, `powf`, `cbrt`) would be another contract edit.
* `sm-core` (`geom::rotation` calls `sin_cos`), `sm-topo`, `sm-topo-api`, `sm-model-api` and `sm-sizing` need it, and
  `sm-core` cannot depend on `sm-geom-api`. A leaf crate has no cycle.
* One `libm` pin in one place; `sm-geom-api::fmath` can become `pub(crate) use sm_fmath::*` (same bits, both are
  `libm =0.2.16`; the pinned-bits test moves to `sm-fmath`).

Method names are `fm_*`, not `sin`/`cos`: an inherent `f64::sin` wins method resolution over a trait method of the same
name, so a trait with `sin()` would silently never be called. The rewrite on the scratch commit is mechanical (rename at
each site, one `use sm_fmath::FMath;` per file, one dependency line per crate).

Not covered, not needed: `sqrt`, `abs`, `floor`, `round`, `mul_add` (exact), `powi` (repeated multiplication, same bits),
`%`, `to_degrees`/`to_radians` (arithmetic). Dependencies (nalgebra and others) were not audited; clippy sees only our code.

## Measurement

Tree `0f6bec5`, debug builds, `CARGO_PROFILE_*_DEBUG=line-tables-only`.

* macOS arm64: `tools/census/census.sh --no-linux --compare docs/design/w4/census-base.txt`: `platform rows: 108 + 1`,
  `census compare: 0 differing of 533 keys`. **Moved rows: none.** Log
  `/private/tmp/claude-501/s/606246766085/scratchpad/w5-trig-census2.log` (the first run, before the two late fixes below,
  gave the same: `w5-trig-census.log`).
* Linux arm64 native container (`smart-mesh-platform:ubuntu-arm64`, own container and volumes, removed afterwards):
  `tools/platform/hashes.sh`: 1040 lines, rc 0; all 108 lines of `expected.txt` found; the sorted 1040 lines equal the
  macOS `hashes.sh` output (empty `diff`, includes every `node.NNN.state`). Log
  `/private/tmp/claude-501/s/606246766085/scratchpad/w5-trig-linux2.log`.
* Raw digests: see Result 4. The first run printed the same values, so the two late fixes did not change them.
* Extras (`--extras`): the four `flat_golden` structure hashes are equal on both platforms; their bundle hashes differ
  (`hex_block6` macOS `0xcd433b5f...`, Linux `0x21a47589...`), as they did before routing. An experiment not in the
  commit routed `sm-rt`, `sm-rt-api`, `sm-rt-bench` and `sm-tess` as well: the bundle hashes did not change on either
  platform, and `smrt-bench gen --scale tiny` `facets.bin`, `rays.bin`, `tets.bin` are equal on macOS and Linux either way
  (only `smcase.json`, which carries the platform name, differs). Not investigated further.

Interpretation: the identity hashes are quantized, so a 1 ulp libm difference in pave, tri, tet, sizing or the model does not
reach them on these scripts. Routing does not move a hash; it removes the C12 failure mode (an exact predicate on cocircular
points fed by a 1 ulp libm difference) from every stage and makes the raw lattice digests agree. Making raw-bit hashes
comparable across platforms touches C12 / OR-k ("raw-bit hashes may stay per platform"): the `PINS` table of
`milestone_w4_regions` would shrink to one entry. That is a decision for the user; this report does not judge it. Cost
(from c12.md): libm is about 1.1x to 1.7x slower per evaluation than Apple/glibc; not measured here on the meshers.

## Missed by the first grep, found by clippy

The first scan (regex on method calls, cut at the first `#[cfg(test)]` of each file) missed two groups: path-form
`math1(f64::tan|asin|acos|atan|log10)` in `sm-lang/src/eval.rs:413-419`, and `sm-scheme-tet/src/steiner.rs:289` (`atan2`,
after an early `#[cfg(test)]` item). Clippy with the ban list below found them; they are routed in `0f6bec5` and the census and
Linux runs were repeated on that commit. No census script calls `tan`/`asin`/`acos`/`atan`/`log10`.
Lesson: the clippy ban, not a grep, is the reliable inventory.

## clippy.toml proposal

`clippy.toml` at the repo root (in the commit): `disallowed-methods` for `f64::{sin, cos, sin_cos, tan, atan, atan2, asin,
acos, sinh, cosh, tanh, hypot, exp, exp_m1, exp2, ln, ln_1p, log, log2, log10, powf, cbrt}`, each reason naming the `fm_*`
method (`tanh`, `exp2`, `log` say "no portable helper yet"). `powi` and `sqrt` are not listed.

What it flags (`cargo clippy --workspace --all-targets -- -W clippy::disallowed_methods`: 741 hits, deduplicated):

| group | hits | what to do |
|---|---|---|
| `tests/`, `examples/`, `benches/` of all crates | 556 | exempt by linting library and binary targets only |
| inline `#[cfg(test)]` modules and `tests.rs` | 76 | not seen by a `--lib --bins` build |
| `sm-testkit` (test-support library) | 82 (73 outside tests) | crate-level `#![allow(clippy::disallowed_methods)]` |
| `sm-rt` | 16 | ray tracer runtime: crate-level allow with a comment |
| `sm-rt-bench` | 5 | allow (bench) |
| `sm-rt-api` | 4 (`tracker.rs`: hashed direction, boundary sampling) | allow, or route |
| `sm-tess` | 2 (`sample.rs:69,141`, `acos`: segment counts) | allow (view/export) or route |
| the 23 routed crates | 0 | |

Suggested CI line: `cargo clippy --workspace --lib --bins --all-features -- -D clippy::disallowed_methods`; measured 100
hits (sm-rt 16, sm-rt-api 4, sm-rt-bench 5, sm-tess 2, sm-testkit 73) with all features including `test-hooks`, none
elsewhere. After the five allows it passes. A new crate that needs trig then fails at compile time instead of diverging by
1 ulp on another platform. Caveat: clippy sees our call paths only; a generic `num_traits::Float::sin` is not caught (none
seen).

## Table: every non-test call outside `sm-geom-api`

"reaches": `model` = enters the model and its hash; `mesh coordinates`; `sizing`; `decisions` = picks a branch (ties,
thresholds, queue order); `metric values` = `sm-quality`, which reaches decisions through the `sm-smooth` objective and
`sm-modify`/`sm-poly`, and is a report elsewhere (listed as reaching, conservative); `limit guard` = only a cell-count
guard. Rows are (file, line, fn); test code is not listed.

Per crate:

| crate | reaches |
|---|---|
| sm-boolean | model (cut frames, seam angles, sphere/cone sampling in webcut and subdivide) |
| sm-cadio, sm-csgio, sm-csgbrep, sm-core, sm-model, sm-model-api, sm-topo, sm-topo-api, sm-geom, sm-lang | model (import transforms, CSG build, primitives, intersections, script math) |
| sm-mesher (`volfit`), sm-scheme-* | mesh coordinates and decisions (spacing, polar points, front/corner/strip lengths, refinement queue) |
| sm-scheme-api `estimate_cells`, sm-mesher `estimate_face_cells` | limit guard (decision only at the threshold) |
| sm-sizing | sizing (`auto_size` `2^x`, size field `powf`) |
| sm-smooth, sm-quality, sm-poly | decisions and mesh coordinates (smoothing objective, agglomeration scale) |
| `sm-scheme-tet/src/quality.rs:60` | report only (routed anyway) |
| sm-rt, sm-rt-bench, sm-rt-api `tracker.rs`, sm-rt examples | ray tracer runtime / bench: not routed |
| sm-tess | view and export tessellation (sm-server, sm-rt-bench): not routed |

Per call site:

| crate | file:line | fn | calls | reaches | routed |
|---|---|---|---|---|---|
| sm-boolean | src/arrange.rs:829 | resolve_corner | atan2 | model | yes |
| sm-boolean | src/heal_check.rs:471 | blend | cos | model | yes |
| sm-boolean | src/subdivide.rs:283 | cut_pin | cos, sin | model | yes |
| sm-boolean | src/subdivide.rs:308 | cut_pin | cos, sin | model | yes |
| sm-boolean | src/subdivide.rs:333 | cut_pin | atan2 | model | yes |
| sm-boolean | src/toolbody.rs:317 | cone | sin_cos | model | yes |
| sm-boolean | src/webcut.rs:531 | sphere_frame | tan | model | yes |
| sm-boolean | src/webcut.rs:548 | sphere_frame | tan | model | yes |
| sm-boolean | src/webcut.rs:555 | sphere_frame | acos | model | yes |
| sm-boolean | src/webcut.rs:565 | sphere_frame | acos | model | yes |
| sm-boolean | src/webcut.rs:571 | sphere_frame | acos | model | yes |
| sm-boolean | src/webcut.rs:593 | sphere_frame | cos, sin | model | yes |
| sm-boolean | src/webcut.rs:620 | sample_axial | cos, sin | model | yes |
| sm-boolean | src/webcut.rs:1174 | cyl_uv | atan2 | model | yes |
| sm-cadio | src/decode.rs:701 | pole_loop | hypot | model | yes |
| sm-core | src/geom.rs:194 | rotation | sin_cos | model | yes |
| sm-csgbrep | src/deck.rs:581 | place_hex_lattice | cos, sin | model | yes |
| sm-csgbrep | src/op.rs:553 | build_hex | hypot | model | yes |
| sm-csgbrep | src/op.rs:608 | build_hex | hypot | model | yes |
| sm-csgbrep | src/partition.rs:256 | tool_def | cos, sin | model | yes |
| sm-csgbrep | src/quadric.rs:157 | classify_with_tol | log2 | model | yes |
| sm-csgbrep | src/quadric.rs:218 | classify_with_tol | atan | model | yes |
| sm-csgbrep | src/quadric.rs:228 | classify_with_tol | atan | model | yes |
| sm-csgio | src/openmc/xform.rs:15 | from_angles | sin, cos | model | yes |
| sm-geom | src/intersect/conic.rs:61 | plane_quadric | hypot | model | yes |
| sm-geom | src/intersect/conic.rs:71 | plane_quadric | atan2 | model | yes |
| sm-geom | src/intersect/conic.rs:73 | plane_quadric | sin_cos | model | yes |
| sm-geom | src/intersect/conic.rs:81 | plane_quadric | sin_cos | model | yes |
| sm-geom | src/intersect/conic.rs:207 | hyper_breaks | ln | model | yes |
| sm-geom | src/intersect/conic.rs:320 | section_to_result | ln | model | yes |
| sm-geom | src/intersect/conic.rs:323 | section_to_result | cosh, sinh | model | yes |
| sm-geom | src/intersect/conic.rs:334 | section_to_result | cosh | model | yes |
| sm-geom | src/intersect/conic.rs:335 | section_to_result | cosh, sinh | model | yes |
| sm-geom | src/intersect/curve_surface.rs:135 | ellipse_plane | hypot | model | yes |
| sm-geom | src/intersect/curve_surface.rs:140 | ellipse_plane | atan2 | model | yes |
| sm-geom | src/intersect/curve_surface.rs:153 | ellipse_plane | acos | model | yes |
| sm-geom | src/intersect/curve_surface.rs:284 | trig_vs_implicit | sin_cos | model | yes |
| sm-geom | src/intersect/curve_surface.rs:305 | trig_vs_implicit | sin_cos | model | yes |
| sm-geom | src/intersect/curve_surface.rs:399 | trig_poly_roots | cos | model | yes |
| sm-geom | src/intersect/curve_surface.rs:400 | trig_poly_roots | sin | model | yes |
| sm-geom | src/intersect/curve_surface.rs:462 | trig_poly_roots | atan | model | yes |
| sm-geom | src/intersect/march.rs:61 | iso_curve | cos, sin | model | yes |
| sm-geom | src/intersect/march.rs:81 | iso_curve | sin_cos | model | yes |
| sm-geom | src/intersect/march.rs:95 | iso_curve | sin, cos | model | yes |
| sm-geom | src/intersect/march.rs:104 | iso_curve | sin, cos | model | yes |
| sm-geom | src/intersect/march.rs:109 | iso_curve | cos, sin | model | yes |
| sm-geom | src/intersect/march.rs:115 | iso_curve | sin_cos | model | yes |
| sm-geom | src/intersect/march.rs:117 | iso_curve | cos, sin | model | yes |
| sm-geom | src/intersect/march.rs:501 | tangent_points | hypot | model | yes |
| sm-geom | src/intersect/march.rs:625 | trace | acos | model | yes |
| sm-geom | src/nurbs/exact.rs:23 | unit_arc | cos | model | yes |
| sm-geom | src/nurbs/exact.rs:25 | unit_arc | sin_cos | model | yes |
| sm-geom | src/nurbs/exact.rs:32 | unit_arc | sin_cos | model | yes |
| sm-geom | src/nurbs/exact.rs:34 | unit_arc | sin_cos | model | yes |
| sm-geom | src/nurbs/exact.rs:127 | cone_to_nurbs | sin_cos | model | yes |
| sm-lang | src/eval.rs:166 | binop_lim | powf | model | yes |
| sm-lang | src/eval.rs:410 | call_builtin_lim | f64::sin | model | yes |
| sm-lang | src/eval.rs:411 | call_builtin_lim | f64::cos | model | yes |
| sm-lang | src/eval.rs:416 | call_builtin_lim | f64::exp | model | yes |
| sm-lang | src/eval.rs:417 | call_builtin_lim | f64::ln | model | yes |
| sm-lang | src/eval.rs:421 | call_builtin_lim | atan2 | model | yes |
| sm-mesher | src/mesh_ops.rs:215 | estimate_face_cells | ln | mesh coordinates | yes |
| sm-mesher | src/mesh_ops.rs:218 | estimate_face_cells | exp | mesh coordinates | yes |
| sm-mesher | src/volfit.rs:187 | scales | sin | mesh coordinates | yes |
| sm-mesher | src/volfit.rs:202 | scales | sin | mesh coordinates | yes |
| sm-mesher | src/volfit.rs:203 | scales | sin | mesh coordinates | yes |
| sm-mesher | src/volfit.rs:248 | angle | atan2 | mesh coordinates | yes |
| sm-mesher | src/volfit.rs:325 | plan | atan2 | mesh coordinates | yes |
| sm-model-api | src/symmetry.rs:113 | plan_cut | sin_cos | model | yes |
| sm-model-api | src/xf.rs:349 | length_scale | cbrt | model | yes |
| sm-model | src/prim2.rs:105 | apply | hypot | model | yes |
| sm-model | src/prim2.rs:106 | apply | atan2 | model | yes |
| sm-model | src/prim2.rs:153 | build_frustum | hypot | model | yes |
| sm-model | src/prim2.rs:154 | build_frustum | atan2 | model | yes |
| sm-model | src/prim2.rs:269 | cos_sin | sin_cos | model | yes |
| sm-model | src/prim2.rs:369 | shortest_edge | hypot | model | yes |
| sm-model | src/prim2.rs:379 | shortest_edge | hypot | model | yes |
| sm-model | src/queries.rs:231 | ellipse_extremes | cos, sin | model | yes |
| sm-model | src/queries.rs:233 | ellipse_extremes | atan2 | model | yes |
| sm-poly | src/agglom.rs:171 | merge_ok | cbrt | decision | yes |
| sm-quality | src/convexity.rs:124 | cell_convexity | cbrt | metric values | yes |
| sm-quality | src/driver.rs:421 | validity | powf | metric values | yes |
| sm-quality | src/extra.rs:30 | ideal_angle | acos | metric values | yes |
| sm-quality | src/extra.rs:81 | tet_mean_ratio | powf | metric values | yes |
| sm-quality | src/faces.rs:66 | sphericity | cbrt, powf | metric values | yes |
| sm-quality | src/faces.rs:123 | dihedral_extrema | atan2 | metric values | yes |
| sm-quality | src/fv.rs:325 | concavity | asin | metric values | yes |
| sm-quality | src/fv.rs:341 | equiangle | atan2 | metric values | yes |
| sm-quality | src/fv.rs:470 | angle_deg | atan2 | metric values | yes |
| sm-quality | src/metric.rs:304 | ideal | acos | metric values | yes |
| sm-quality | src/planar.rs:51 | angle | atan2 | metric values | yes |
| sm-quality | src/planar.rs:163 | eval | tan | metric values | yes |
| sm-quality | src/solid.rs:43 | wedge_af_ideal | cbrt | metric values | yes |
| sm-quality | src/solid.rs:100 | shape | powf | metric values | yes |
| sm-quality | src/solid.rs:103 | aspect_frobenius | powf | metric values | yes |
| sm-quality | src/solid.rs:232 | wedge_shape | powf | metric values | yes |
| sm-quality | src/solid.rs:345 | tet_eval | powf | metric values | yes |
| sm-quality | src/solid.rs:543 | eval | powf | metric values | yes |
| sm-rt-api | src/tracker.rs:67 | hashed_direction | cos, sin | ray tracer runtime only (`tracker.rs` direction sampling) | no |
| sm-rt-api | src/tracker.rs:444 | resolve_boundary | cos, sin | ray tracer runtime only (`tracker.rs` direction sampling) | no |
| sm-rt-bench | src/adapter.rs:615 | history | ln | bench harness only | no |
| sm-rt-bench | src/adapter.rs:648 | history | ln | bench harness only | no |
| sm-rt-bench | src/adapter.rs:681 | history_cursor | ln | bench harness only | no |
| sm-rt-bench | src/bound.rs:41 | ray_bound | hypot | bench harness only | no |
| sm-rt-bench | src/twin.rs:116 | pin_twin | atan2 | bench harness only | no |
| sm-rt | examples/bench_delta.rs:33 | dir | cos, sin | bench example only | no |
| sm-rt | examples/bench_delta.rs:109 | main | ln | bench example only | no |
| sm-rt | examples/bench_delta.rs:118 | main | ln | bench example only | no |
| sm-rt | examples/bench_rt.rs:23 | frame | cos, sin | bench example only | no |
| sm-rt | examples/bench_rt.rs:75 | write_inputs | cbrt | bench example only | no |
| sm-rt | examples/bench_rt.rs:179 | main | cbrt | bench example only | no |
| sm-rt | src/analytic/check.rs:103 | check_located | cbrt | ray tracer runtime only | no |
| sm-rt | src/analytic/kernel.rs:73 | classify | tan | ray tracer runtime only | no |
| sm-rt | src/analytic/kernel.rs:74 | classify | cos, sin | ray tracer runtime only | no |
| sm-rt | src/analytic/kernel.rs:159 | sd | hypot | ray tracer runtime only | no |
| sm-rt | src/analytic/kernel.rs:184 | normal | hypot | ray tracer runtime only | no |
| sm-rt | src/analytic/kernel.rs:273 | closest | hypot | ray tracer runtime only | no |
| sm-rt | src/analytic/kernel.rs:283 | closest | hypot | ray tracer runtime only | no |
| sm-rt | src/analytic/kernel.rs:286 | closest | hypot | ray tracer runtime only | no |
| sm-rt | src/vec3.rs:46 | sin_cos | sin, cos | ray tracer runtime only | no |
| sm-rt | src/world.rs:1155 | stop_inside_hex_lattice | cos, sin | ray tracer runtime only | no |
| sm-rt | src/world.rs:1515 | hex_fit | cos, sin | ray tracer runtime only | no |
| sm-scheme-api | src/driver.rs:702 | estimate_cells | ln | decision | yes |
| sm-scheme-api | src/driver.rs:705 | estimate_cells | exp | decision | yes |
| sm-scheme-api | src/geom.rs:220 | corners | atan2 | decision | yes |
| sm-scheme-curve | src/spacing.rs:24 | ln_abs_expm1 | exp, ln_1p | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:26 | ln_abs_expm1 | exp_m1, ln | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:28 | ln_abs_expm1 | exp_m1, ln | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:104 | bias_fractions | ln | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:115 | bias_node | exp, exp_m1 | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:117 | bias_node | exp_m1 | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:126 | bias_first_fraction | ln | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:146 | bias_ratio_from_first | ln | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:147 | bias_ratio_from_first | ln | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:148 | bias_ratio_from_first | exp | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:156 | bias_count_from_ratio | ln | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:160 | bias_count_from_ratio | exp_m1 | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:164 | bias_count_from_ratio | ln_1p | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:188 | bias_count_from_sizes | ln | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:194 | bias_count_from_sizes | exp_m1 | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:219 | dualbias_fractions | ln | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:223 | dualbias_fractions | exp | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:238 | ln_dual_total | exp_m1 | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:239 | ln_dual_total | exp, ln | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:264 | dualbias_ratio_from_first | ln | mesh coordinates | yes |
| sm-scheme-curve | src/spacing.rs:265 | dualbias_ratio_from_first | exp | mesh coordinates | yes |
| sm-scheme-ogrid | src/fit.rs:159 | analyze | atan2 | mesh coordinates | yes |
| sm-scheme-ogrid | src/fit.rs:238 | ccw_circle_nodes | hypot | mesh coordinates | yes |
| sm-scheme-ogrid | src/fit.rs:242 | ccw_circle_nodes | atan2 | mesh coordinates | yes |
| sm-scheme-ogrid | src/mesh.rs:113 | corner_sj | hypot | mesh coordinates | yes |
| sm-scheme-ogrid | src/mesh.rs:170 | inscribed_area | sin | mesh coordinates | yes |
| sm-scheme-ogrid | src/mesh.rs:176 | grading | powf | mesh coordinates | yes |
| sm-scheme-ogrid | src/mesh.rs:213 | polar_pt | cos, sin | mesh coordinates | yes |
| sm-scheme-ogrid | src/scheme.rs:447 | generate | cos, sin | mesh coordinates | yes |
| sm-scheme-ogrid | src/select.rs:69 | quality | hypot | mesh coordinates | yes |
| sm-scheme-ogrid | src/select.rs:139 | candidates | powf | mesh coordinates | yes |
| sm-scheme-pave | src/kernel/clean.rs:21 | sine | hypot | mesh coordinates and decisions | yes |
| sm-scheme-pave | src/kernel/corner.rs:40 | min_sine | hypot | mesh coordinates and decisions | yes |
| sm-scheme-pave | src/kernel/corner.rs:174 | fill_three | hypot | mesh coordinates and decisions | yes |
| sm-scheme-pave | src/kernel/corner.rs:218 | corners | atan2 | mesh coordinates and decisions | yes |
| sm-scheme-pave | src/kernel/corner.rs:244 | corner_fill | hypot | mesh coordinates and decisions | yes |
| sm-scheme-pave | src/kernel/front.rs:183 | propose | hypot | mesh coordinates and decisions | yes |
| sm-scheme-pave | src/kernel/front.rs:192 | propose | hypot | mesh coordinates and decisions | yes |
| sm-scheme-pave | src/kernel/front.rs:340 | circum | hypot | mesh coordinates and decisions | yes |
| sm-scheme-pave | src/kernel/matching.rs:216 | candidate | hypot | mesh coordinates and decisions | yes |
| sm-scheme-pave | src/kernel/metric.rs:62 | len | hypot | mesh coordinates and decisions | yes |
| sm-scheme-pave | src/kernel/metric.rs:150 | new | hypot | mesh coordinates and decisions | yes |
| sm-scheme-pave | src/kernel/metric.rs:173 | at | hypot | mesh coordinates and decisions | yes |
| sm-scheme-pave | src/kernel/mod.rs:321 | measured_scale | ln | mesh coordinates and decisions | yes |
| sm-scheme-pave | src/kernel/mod.rs:323 | measured_scale | exp | mesh coordinates and decisions | yes |
| sm-scheme-pave | src/kernel/mod.rs:412 | pave_with | ln | mesh coordinates and decisions | yes |
| sm-scheme-pave | src/kernel/mod.rs:414 | pave_with | exp | mesh coordinates and decisions | yes |
| sm-scheme-pave | src/kernel/smooth.rs:16 | quad_quality | hypot | mesh coordinates and decisions | yes |
| sm-scheme-pave | src/kernel/strip.rs:39 | turns | atan2 | mesh coordinates and decisions | yes |
| sm-scheme-sweep | src/emit.rs:219 | apply_bend | sin_cos | mesh coordinates | yes |
| sm-scheme-sweep | src/place.rs:124 | new | powf | mesh coordinates | yes |
| sm-scheme-sweep | src/place.rs:250 | weights | powf | mesh coordinates | yes |
| sm-scheme-tet | src/geom.rs:136 | mean_ratio | powf | decisions | yes |
| sm-scheme-tet | src/quality.rs:60 | tet_quality | acos | decisions | yes |
| sm-scheme-tet | src/recover.rs:526 | wedge_points | f64::atan2 | decisions | yes |
| sm-scheme-tet | src/recover.rs:531 | wedge_points | sin_cos | decisions | yes |
| sm-scheme-tri | src/cdt/optimize.rs:147 | angle_sum_exceeds_pi | hypot | decisions | yes |
| sm-scheme-tri | src/cdt/refine.rs:57 | min_angle | atan2 | decisions | yes |
| sm-scheme-tri | src/cdt/refine.rs:195 | refine | sin | decisions | yes |
| sm-scheme-tri | src/scheme.rs:611 | tri_min_angle_deg | atan2 | decisions | yes |
| sm-sizing | src/auto.rs:113 | auto_size | powf | sizing | yes |
| sm-sizing | src/field.rs:99 | size | powf | sizing | yes |
| sm-smooth | src/kernel.rs:214 | objective | powf | mesh coordinates | yes |
| sm-tess | src/sample.rs:69 | circle_segments | acos | view/export tessellation only (sm-server, sm-rt-bench); not in a hash | no |
| sm-tess | src/sample.rs:141 | needs_split | acos | view/export tessellation only (sm-server, sm-rt-bench); not in a hash | no |
| sm-topo-api | src/complex/radial.rs:39 | radial_angles | atan2 | model | yes |
| sm-topo-api | src/fixtures.rs:511 | cone | hypot | model | yes |
| sm-topo-api | src/fixtures.rs:512 | cone | atan2 | model | yes |
| sm-topo | src/radial.rs:37 | radial_angles | atan2 | model | yes |
| sm-scheme-tet | src/steiner.rs:289 | min_angle_2d | atan2 | decisions (Steiner candidate scoring; missed by the first grep, found by clippy) | yes |
| sm-lang | src/eval.rs:413-419 | call_builtin_lim | f64::tan, asin, acos, atan, log10 (path form, missed by the first grep, found by clippy) | model | yes |
