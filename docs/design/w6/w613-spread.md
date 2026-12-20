# W6-13 SPREAD: the even spread of the gradual shift (ruling F24 item 6)

Base `021694ab`. Public decks only: the fixture `ref_beavrs_mini3x3` and the BEAVRS assembly of the corpus.

**Result in one paragraph.** The even spread is built into the sweep scheme (`SweepParams::spread`) and reproduces the
prototype of `shift-planarity.md` Option 1 on the mini: the geom.planar information count goes 37,801 to 77,223, the worst
twist 1.1375 to 0.2300 degrees, the smallest face flatness 0.999975 to 0.999999, the topology hash and every cell count stay.
**One NEVER-WORSE condition fails on both decks: the Transport `edge_ratio` rule grades more cells Fail** (mini: +5, full
deck: +100; the same number fewer Warn). Under the task's rule that is a failed criterion, and F24 item 6 says the spread is
then left out and reported. So **the setting is built and tested but its default is `false`**, nothing moves on main, and
`PLANAR_INFORMATION` is not restated. Whether five (one hundred) cells that cross the ratified limit 200 by at most 0.045 are
"worse" is a question for the user, not a thing the test decides (see "The question").

## What was built

* `crates/sm-scheme-sweep/src/place.rs`: `spread_column(&mut [Point3])`. For one created column (layer 0, the source node,
  to layer `L`, the target node) every node between the ends keeps its coordinate along the dominant axis of the column (the
  layer height) and its other two coordinates become the straight line between the two ends at that height. The result
  depends on the column only; a column whose ends agree along the dominant axis, a two-node column and a non-finite end are
  left alone.
* `crates/sm-scheme-sweep/src/emit.rs` (`generate_prism`): after `place_layers` has put the interior layers (and before the
  orientation and the Jacobian gate look at them), `spread_column` runs on every created column when
  `sp.spread && !st.near.is_empty() && layers > 1`. `st.near` is the list of near vertex pairs of the sweep, so a sweep with
  no gradual shift (every mesh but the near volumes) takes the same path as before to the bit; the nodes on the boundary
  columns (the linking faces) are not touched.
* `crates/sm-scheme-sweep/src/params.rs`: `SweepParams::spread: bool`, default `false`, omitted from the serialised params
  when `false` (no recorded parameter set changes; an unknown-field check is not affected). To make the spread the default
  change `Default::default` (`spread: true`) and the `serde(default)`/`is_false` pair in that file: three lines.
* The nodes moved are the created interior nodes only, that is the prototype variant `spread_free`, not `spread`. On the mini
  the harness counts **26,235 nodes moved, largest displacement 4.040e-4**, the `spread_free` figures of `shift-planarity.md`
  (26,235, none off its own curve); the 34,791 of the task text is the variant `spread`, which also moves nodes on model edges,
  and is not what is built. The geom.planar count 77,223, the worst twist 0.2300 and the worst measure 4.968e-5 are the
  prototype's.

The sweep is placed before `mesh.preserve_volume`; the prototype moved the nodes of a mesh already moved. The counts before and
after the move are equal (below), so the order does not matter here.

## Tests (analytic)

`place.rs` unit tests `spread_column_puts_the_inner_nodes_on_the_line_between_the_ends_at_their_height` (ends
`(0,0,0)` and `(0.002,-0.004,6)`, nodes at heights 1, 2.5, 4 land on `x = 0.002 h / 6`, `y = -0.004 h / 6`, heights
unchanged, a stray offset removed) and `spread_column_follows_the_dominant_axis_and_leaves_degenerate_columns_alone`.
`tests/it/near_caps.rs`: `the_shift_is_spread_evenly_over_the_layers_of_a_near_box` (the box of the morph tests: the interior
nodes of the top-left face are at `x = 1/2` on the bottom and `1/2 + eps/2` on top; every node in between lies on the line
between them at its own height, to `2e-16`) and `the_spread_is_off_by_default_and_an_explicit_setting_is_recorded`.
Neither compares a hash across thread counts (the existing `the_morph_is_the_same_on_one_thread_and_on_four` covers the
default path); nothing is added to `tools/ci/onethread.txt`.

## The table (never worse, before against after the move)

"off" is the setting `false`, "on" is `true`, same topology hash both ways (`f167e544e1d512bf` on the mini, `e05189169235fa60`
on the deck). Harness `docs/design/w6/w613-spread/` (`spread.rs`, `track.rs`, `run.sh`; the setting is re-applied to every sweep
assignment of `mesh.auto` for both variants so that they take the same path). Counts after `mesh.preserve_volume`; the counts
before it differ by a few and go the same way (see the job logs).

| | mini off | mini on | full deck off | full deck on |
|---|---|---|---|---|
| cells (wedges) | 1,008,957 | 1,008,957 | 30,639,096 | 30,639,096 |
| valid under `sound`, errors | yes, 0 | yes, 0 | yes, 0 | yes, 0 |
| `geom.jacobian` | 0 | 0 | 0 | 0 |
| findings at planarity 1e-3 (`flat`) | 0 | 0 | 0 | 0 |
| `geom.planar` information (1e-6) | 37,801 | **77,223** | 910,824 | **1,915,664** |
| worst twist (`phi_opp`, degrees) | 1.1375 | **0.2300** | 1.1375 | **0.2300** |
| margin to the Transport warn 2.29 degrees | 2.0 x | **10.0 x** | 2.0 x | **10.0 x** |
| smallest face flatness (limit warn 0.9999) | 0.9999754 | 0.9999990 | 0.9999754 | 0.9999990 |
| flatness Warn / Fail (Transport and OpenFOAM) | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| smallest scaled Jacobian, whole mesh | 2e-6 | 2e-6 | 2e-6 | 2e-6 |
| smallest scaled Jacobian, volumes with a warped quad | 0.273964 | 0.274035 | 0.273964 | 0.274035 |
| cells folded (J <= 0 somewhere), volume <= 0 | 0, 0 | 0, 0 | 0, 0 | 0, 0 |
| worst volume against its CAD volume | 3.8e-12 | 3.8e-12 | 3.6e-12 | 3.6e-12 |
| OpenFOAM `non_orthogonality` Fail | 308,215 | 308,119 | 10,431,217 | 10,430,417 |
| OpenFOAM `cell_determinant` Fail | 103,470 | 103,470 | 3,534,880 | 3,534,880 |
| OpenFOAM `skewness`, `interpolation_weight`, `face_flatness`, `face_concavity` Warn / Fail | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Transport `starness` Warn / Fail | 115,001 / 0 | 115,001 / 0 | 3,925,924 / 0 | 3,925,924 / 0 |
| Transport `volume_ratio` Warn / Fail | 8,290 / 0 | 8,290 / 0 | 141,874 / 0 | 141,874 / 0 |
| Transport `face_flatness`, `face_concavity` Warn / Fail | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| **Transport `edge_ratio` Warn / Fail** | 255,321 / **749,478** | 255,316 / **749,483** | 8,509,461 / **21,954,522** | 8,509,361 / **21,954,622** |

Not in the table because they cannot move with a node position: the Transport extra rule `boundary_face_count` (a count of
faces on the boundary, topology only; not in the `mesh.quality` report) and the Fluent profile (not asked).

Measurements, not conditions:

| | off | on |
|---|---|---|
| convexity at planarity 1e-9 (`convexity_report`), mini: convex cells | 929,598 | 926,963 |
| convexity, mini: largest metric | 8.255e-4 | 1.667e-4 |
| convexity, full deck: convex cells | 28,512,459 | 28,487,188 |
| tracker (`sm-rt`), mini: faces followed through their fan (`faceted_faces`), of 2,546,506 | 91,201 | 100,291 |
| tracker, mini: convex cells | 929,598 | 926,963 |
| tracker, mini: 200,000 seeded rays, median of 4 rounds | 2.278 s | 2.299 s (+0.9 %, rounds 2.249 to 2.278 and 2.256 to 2.322) |
| geom.planar findings by size, mini (1e-6..1e-5, 1e-5..1e-4, 1e-4..1e-3) | 24,969 / 10,830 / 2,002 | 62,016 / 15,207 / 0 |

The convexity and tracker counts are the expected side of the information count: more faces are slightly warped (twice
as many quads above 1e-6) while the worst of them is five times flatter. The ray set is a fixed LCG (seed `0x57A3`) over the
bounding box; the bundles differ by 54 segments of 17.8 million (the cells' boundaries moved).

**The worst twist comes out lower: 1.1375 to 0.2300 degrees, and the margin to 2.29 degrees goes from 2.0 times to 10.0 times.**

### What the five (hundred) cells are

The harness compares the two meshes cell by cell (same indices). On the mini, five cells change their Transport edge-ratio
grade, all from Warn to Fail, all in three near volumes, all at the limit:

| cell | volume | `edge_ratio` off | on |
|---|---|---|---|
| 42983 | 236 | 199.999583 | 200.044684 |
| 610821 | 1031 | 199.964795 | 200.010164 |
| 610836 | 1031 | 199.970664 | 200.015576 |
| 716670 | 1073 | 199.964795 | 200.010164 |
| 716685 | 1073 | 199.970664 | 200.015576 |

The limit is 200 (ratified, Q14); the cells were 0.0004 to 0.035 under it and are 0.010 to 0.045 over it: a relative change
of 0.02 %. No cell changes grade the other way. Total beyond-warn cells (Warn + Fail) is the same, 1,004,799 on the mini.
The spread moves a node of a thin cell (shortest edge 0.0207) by up to 4e-4 over six layers; an edge ratio that sits within
0.02 % of a limit goes either way. The full deck shows the same pattern on 100 cells (Warn 8,509,461 to 8,509,361, Fail +100; the cell list was not
printed for the deck). Nothing else grades worse; `non_orthogonality` Fail goes down (96 and 800
faces).

## The question for the user

The task's condition reads "for every rule ... the number of entities graded Fail and the number graded Warn are each not
higher". The Transport `edge_ratio` Fail count is higher by 5 (mini) and 100 (deck), and Warn is lower by the same. Taken
literally the condition fails and F24 item 6 says the spread is then left out. That is what this commit does: the default is
off. If the user accepts that a cell 0.02 % over a ratified limit is not a regression in substance (the measure of the
quality that the spread improves is the twist, 5 times, and the flatness, about 24 times in `1 - flatness`), the change is:

1. `SweepParams::default()` and the serde default: `spread` true (three lines in `params.rs`);
2. `crates/sm-mesher/tests/it/beavrs_sweep.rs`: `PLANAR_INFORMATION` 37,801 to 77,223, cause: the even spread (the only
   test that moves in `sm-mesher`, measured: job `20261220-145609-w613-spread-down-on`, default on: 212 passed, that one failed
   with `left: "true 77223 77223"`, `right: "true 37801 37801"`);
3. nothing else: `downstream` with the default on had `cli` green (rc 0, the intake included) and `mesher` red only on that
   test.

The alternative that keeps the condition is a criterion change that is the user's: for instance grade the edge ratio on
Warn plus Fail, or hold the limit with a margin. No test was edited for this.

## Speed

`mesh.run` on the mini, 5 rounds (first a warm-up) with the two variants interleaved in one job on `c3-standard-8`
(`20261220-162518-w613-spread-mini2`): median **4.857 s off, 4.814 s on** (ranges 4.797 to 4.881 and 4.790 to 4.873): no
measurable cost. (An earlier run, `20261220-141703-w613-spread-mini`, compared a re-applied "off" with an un-reapplied "on"
and is not a comparison of the spread: 4.8 s against 1.2 s. It is not used.) On the full deck, one round each, separate
jobs on `c3d-highmem-8`: `mesh.run` alone 192.7 s off (`20261220-152356-w613-spread-full-off-2`) and 207.7 s on
(`20261220-152349-w613-spread-full-on-2`); the base run `20261220-125210-w613-gate-full` had 203.2 s for `run+info`. These
are three unpaired single rounds on spot machines and do not show a cost of the spread (the work is one pass over the created
nodes); they do not meet the "three interleaved rounds" bar and are reported as that. Wall time of the whole harness job:
50 min off, 55 min on (it applies 12,043 `mesh.scheme` assignments and measures everything twice).

## Pins moved

Inside my crates, none (the default is off). With the default on, only `PLANAR_INFORMATION` (above) moves. Global rows:
`tools/platform/expected.txt` has no BEAVRS row, `docs/design/w6/census-base.txt` and `tools/intake/manifest.json` carry
BEAVRS only as CAD-level corpus entries and hashes of the deck, not of its mesh: none moves, with either default
(`downstream` with the default on: cli rc 0, intake included, the 17 x 17 hashes `5f5845765a12fe83 c756d7e30cfdff37` unchanged).

## Checks

* `tools/cloud/run.sh crates sm-scheme-sweep`: green, job `20261220-141711-w613-spread-crates` (default on, first version).
* `tools/cloud/run.sh crates sm-scheme-sweep sm-mesher` on the final commit (default off): job
  `20261220-162534-w613-spread-crates2` (fmt, build, tests at N 668 s and at 1 thread 599 s, both clippys: all rc 0).
* `tools/cloud/run.sh downstream` on the final commit (default off): job `20261220-165226-w613-spread-down-off`, mesher rc 0 (657 s), cli rc 0 (357 s, intake included).
* `RUSTDOCFLAGS=-D warnings cargo doc --no-deps -p sm-scheme-sweep` clean.

## Open

* The question above.
* The spread straightens every created column of a sweep that has a near pair. That is right for BEAVRS (columns are
  straight); a near sweep with deliberately curved columns would be straightened too. No such sweep exists in the repository.
* Hex sources: `spread_column` is shape-agnostic (it acts on columns); no near hex sweep exists in the decks, so the hex
  path is covered by the near box test only (its cells are hexes).
