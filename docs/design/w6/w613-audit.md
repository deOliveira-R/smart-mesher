# W6-13 AUDIT: what every consumer does with a sound mesh (ruling F24 item 1)

Base `09e6cae1`. Public decks only (mini BEAVRS fixture `crates/sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3`). No tolerance, quality limit, validator rule or tracker policy was changed; no pin moved.

Scope: the consumers listed in `twist-criterion.md` A.d, on a mesh that the criterion `sound` accepts: a wedge mesh whose side quads are warped. At this base `sound` and the Jacobian test V2 do not exist in `validate_geometry` (it reports only `geom.planar` for the blocks below). V2 is therefore checked here by independent code (trilinear prism Jacobian, 3-point triangle rule x 2-point Gauss, in the sm-meshio test) and by `sm-quality` `validity()`.

## 1. The two meshes

**Slanted-core block** (tests, analytic). Four wedges around a core line from (0,0,0) to (delta,0,1), in the column [-1,1]^2 x [0,1]; the outer boundary is planar. The four interior faces through the core are warped quads. Analytic volumes `[1, 1+delta/2, 1, 1-delta/2]` (total 4); the warp tetrahedron has volume `delta`; corner deviation from the mean plane `dev = delta/(2N)`, `N = sqrt(4+(delta-2 sx)^2+delta^2)`, planarity measure `dev/sqrt(N/2)`. Two sizes: delta 0.02 (twist about 0.99 and 0.9957 degrees, like BEAVRS) and 0.2 (about 9.6 to 10.2 degrees). The builder (`slanted_points`, `slanted_cells`, `slanted_volumes`, `slanted_block`) is copied in each crate's test file because `sm-testkit` is frozen. **Testkit candidate for the orchestrator**: `sm_testkit::meshes::slanted_wedge_block(delta)`; source in each `warped_wedges.rs`.

**Mini BEAVRS mesh** (harness `docs/design/w6/w613-audit/`, `mini.rs` and `run.sh`, run in the cloud only). 1,008,957 cells, 2,546,506 faces, built as `twist.rs` does it.

## 2. Verdict per A.d consumer

| consumer | verdict | evidence (test) |
|---|---|---|
| `sm-rt` tracker, crossing of a warped face, rays that cross it transversally | fine | `crates/sm-rt/tests/it/warped_wedges.rs`: a ray crossing a shared warped face leaves one cell and enters the other at the fan point (equals an independent Moller-Trumbore fan oracle to 1e-12, `FaceId.0` equals the mesh face index); about 2230 seeded lines per delta: max chord-sum error 1.4e-15 and 8.9e-16, max crossing position error 5.1e-15 and 4.0e-15, 0 lost; IUR cell means within |z| 1.02 and 0.73 of the analytic volumes; rays through the fan apex (corrected: the earlier 'apex, oblique' case had a direction that missed the apex), a spoke, the core node and the core edge are not lost |
| `sm-rt` tracker, lines that graze the centre of a warped face | **open** | found by the Opus review (probe `docs/design/w6/w613-audit/graze.rs`, summary `graze-summary.log`, minimal repro `graze-repro.log`). Lines through the apex (vertex mean) of each interior face of the slanted block, 24 in-plane angles, tilts {0, 1e-9, 1e-3} off the mean plane, offsets {0, 1e-13, 1e-9, 1e-7, 1e-5, 1e-3}: planar control (delta 0) **0 of 1728 lost**; delta 0.02 **598 of 1728 lost**; delta 0.2 **655 of 1728 lost**. A ray started exactly at the apex along a tangent gets `NoExitFace`: 1 of 24 starts at delta 0.02, 5 of 24 at 0.2. Test `rays_grazing_the_centre_of_a_warped_face_are_not_lost` (same file, `#[ignore]`d with the reason, fails today with 9 failing cases at delta 0.02; it asserts the correct expectation and is not to be weakened). Two mechanisms, section 2a |
| `sm-rt` `mesh.nonplanar_face` report and `C_CONVEX` | fine, as designed | at 1e-9 all 4 warped faces are listed, `faceted_faces` 4, `convex_cells` 0 of 4; at tolerance 1.0: 0 listed, 4 convex; planar block: 4 convex. The report is capped at 16 (`MAX_ISSUES`); the true count is `TrackerInfo::faceted_faces` (91,201 on the mini mesh) |
| exporters VTU, Gmsh (ascii and binary), Abaqus, CGNS | fine | `crates/sm-meshio/tests/it/warped_wedges.rs`: node lists equal the mesh exactly; a mapped-element reader gets the analytic volume to 1e-14 with a positive Jacobian at both deltas |
| exporter Exodus (`sm-exodus`, not owned) | fine | harness file `docs/design/w6/w613-audit/exodus.rs`, run locally (1 passed) by copying into `crates/sm-exodus/tests/it/` and reverting; the crate is not edited. WEDGE6 node lists exact, mapped volumes analytic, Jacobian positive. The orchestrator may adopt the file as a test of `sm-exodus` |
| exporter Fluent | fine | each warped quad is written whole, as one face between its two cells |
| exporter OpenFOAM, defaults | fine, unrelated to the warp | the default export splits every wedge (INT-8 `split_small_determinant`, ON by default): 4 cells become 20, the same at delta 0, 0.02 and 0.2; volume conserved. Test `openfoam_default_cell_split_does_not_depend_on_the_warp` |
| exporter OpenFOAM, `split_warped_faces` (OFF by default) | open, report only | with it on and the `warp_tolerance` default (1e-9, `foam/warp.rs`): 4 faces split into 16 pieces, 4 points added, 4 cells affected, `concave_before` 0, `concave_after` 4: the split makes the cells concave, as `FOAM_FORMAT.md` records for checkMesh ("concave cells"). Warpage measured 0.0030 (delta 0.02) and 0.028 to 0.032 (delta 0.2). Without the split (the default) the warped quads are kept and the pyramid-rule volumes sum to the block volume. The split is a choice a user makes; whether it should refuse or warn on a sound mesh is a question for the user, no change here |
| round trip Gmsh | fine | every point and cell kept |
| `sm-poly` `dualize` | fine, by design | a wedge-only mesh is refused ("no tetrahedron to dualize"), identically when planar and warped; with a 4-tet cap the wedges are kept (4 kept cells), volume conserved, only 4 `geom.planar` findings. Test `dualize_with_a_tetrahedral_cap_over_the_warped_wedges` |
| `sm-poly` `stats.rs` (`face_nonplanarity`, `max_nonplanarity`) | fine | equals the analytic value |
| `sm-poly` `sweep_op.rs` (`sweep_order`) | fine, with a note | equals an independent definition-based graph for 5 directions, no cycles. The warp changes the order: along (1,1,0) the planar block has max_level 1, the warped block max_level 3 (a grazing face becomes a tiny dependency). That is the correct reading of the fan surface, and ordering is deterministic |
| `sm-poly` `polydata.rs`, `prep.rs` (hub and kite) | fine | reached only through `dualize`; the wedges pass through as kept cells next to the tet cap: test `dualize_with_a_tetrahedral_cap_over_the_warped_wedges` (volume conserved to 1e-12, wedge volumes analytic to 1e-14, only the 4 warped wedge faces non-planar). A wedge-only mesh is refused before they run (`dualize_refuses_a_wedge_only_mesh_whether_warped_or_not`) |
| `sm-poly` `wall.rs` | fine | test `the_wall_measures_on_the_warped_wedge_block_are_harmless` (`sm-poly` `warped_wedges.rs`): at delta 0, 0.02, 0.2 `encroached_wall_triangles` and `reflex_wall_edges` (30 degrees) are empty and `convexity_by_wall_class` returns `None` (no generator columns) |
| `sm-poly` `coarsen.rs`, reached through `mesh.agglomerate` (`agg.rs` calls `coarsen::build_coarse`; `union_convex` needs every outer face of a group planar at `RT_PLANARITY_TOL`) | fine, as designed, and it limits agglomeration | test `agglomerating_the_warped_wedge_block_merges_only_groups_that_swallow_the_warped_faces` (`agg_op.rs`, deltas 0.02 and 0.2): one block over all four wedges swallows the warped faces and merges into one box cell (volume 4, valid, link exact, no `agglomerate.dissolved`); bins that split the wedges ({+y,-x,-y} and {+x}) leave warped quads on a group boundary, the group dissolves and the op fails 'nothing to agglomerate' (state unchanged). So on a sound wedge mesh the only groups that merge are those whose outer faces are planar; this is the convex rule, not a defect |
| `sm-poly` `agg.rs` (`MeshAgglomerate`, `validate_geometry(&coarse, GeomTol::default())`) | open | same test, third part: with `convex: false` the group of three wedges is kept and the op fails 'the coarse mesh fails validate_geometry' on `geom.planar` of the warped quads. Need: the criterion-aware validator (tasks FOLD and CRIT); then this call reads the criterion. File `crates/sm-poly/src/agg.rs`, `MeshAgglomerate::apply`; small (one call and its option). Not touched. The third part of the test pins today's behaviour and flips when the criterion lands |
| `sm-smooth` `prep.rs` (`PLANAR_TOL` 5e-7) | fine | `crates/sm-smooth/tests/it/warped_columns.rs` on a hex lattice with interior columns shifted so that 96 of 240 quads are warped (worst 1.85e-2): every method and schedule, with and without `fix_boundary`, leaves the mesh sound (only `geom.planar` findings), every face that started planar stays planar within 1e-6; faces that started warped are free (the smoother does not protect them). Laplacian moves nodes and reduces the worst warp to 1.6e-4 .. 1.0e-3; CentroidArea changes nothing on this fixture (the worst stays 1.853e-2). A wedge lattice fixture does not exist in the test kit, so the test uses hex quads; `prep.rs` reads face loops the same way for both |
| `sm-quality` `convexity.rs` | fine, as designed | at `RT_PLANARITY_TOL` 1e-9: 0 of 4 cells convex or eligible; excess equals the analytic deviation (maximum over the cell's two warped faces); at tolerance 1.0 all convex. On the mini mesh: convex 929,598 = eligible 929,598 = the tracker's `convex_cells` (max convexity 8.3e-4) |
| `sm-quality` `fv.rs` (pyramid rule) | fine | the pyramid-rule volume equals the fan volume equals the analytic volume (1e-14 on the block; max abs difference 1.0e-15, max relative 8.9e-14 against `cell_volume` on the mini mesh) |
| `sm-quality` `profile.rs` (Transport flatness 0.9999 / 0.999) | fine, a grade | smallest flatness 0.999981 at delta 0.02 (Ok), 0.997877 at delta 0.2 (Fail); mini mesh: smallest 0.999975, 0 warn, 0 fail. So a BEAVRS-like twist grades Ok; a 10 degree twist fails Transport |
| `sm-quality` `validity()` | fine | all 4 cells Valid at both deltas (Jacobian at corners and volume sign) |
| `sm-mesh-api` `validate_geometry`, `GeomTol` | not mine | frozen contract (orchestrator); criterion work is FOLD and CRIT |
| `sm-diag` `validate.rs`, op `mesh.validate` | not mine | follows the validator |
| `docs/design/w6/*`, CI job `beavrs-validity`, `beavrs_sweep` gate test | not mine | GATE and SPREAD tasks; not touched |

### 2a. The grazing defect of the tracker (open; exact need)

Both mechanisms are reproduced on face 1 of the block at delta 0.02 (planar control fine; `graze-repro.log`):

- (A) Line through the apex with a tilt of 1e-3 off the mean plane: after 0.7356 in cell 3 it ping-pongs 3 -> 0 -> 3 across `FaceId(1)` with steps of 0 or 1e-14 and is lost after 1e6 steps. `entered_via` remembers only the face, and a warped face can be crossed twice at the same point, by two fan triangles. Lines through the apex are lost at every tilt up to 1e-3.
- (B') Line parallel to the mean plane (n.d 1.9e-17), 1e-3 off the apex: it enters cell 0 across face 1 at 0.2597 and then gets `Lost(NoExitFace)`. In `crates/sm-rt/src/walk.rs` `exit_generic`, `graze` tests the entry face against its MEAN plane `f_plane` (|n.d| <= `GRAZE_COS` 1e-9) and drops all crossings of that face. A warped face can be re-crossed at a macroscopic distance, so this is a planarity assumption. It loses at every offset up to 1e-3 when the tilt is <= 1e-9.
- (C) A start exactly at the apex along a tangent: `NoExitFace` (counts above).

Need: `crates/sm-rt/src/walk.rs` `exit_generic` (the `graze` test must use the fan triangle that was entered, not the mean plane of a non-planar face) and `crates/sm-rt/src/tracker.rs` `step_once` / `entered_via` (remember the fan triangle, or the face and the triangle, so a second crossing of the same face at the same point is not taken as the entry again). Size: moderate, tracker policy (what a graze is) is touched, so it is not fixed here; the two functions and the state of one step, about 50 to 100 lines plus the tests. Not touched. The harness `graze.rs` (copied into `crates/sm-rt/tests/it/` in the cloud) and the ignored test are the acceptance check.

Relation to BEAVRS: the mini-mesh harness (section 3) does NOT cover grazing: its rays are random lines through random points of warped faces, never through the apex or parallel to the mean plane within 1e-3. The statement 'none lost on the mini mesh' holds for generic rays only. How often a transport run sends a grazing line through a warped face is not measured here; the tracker has no protection against it today.

## 3. The mini BEAVRS mesh: tracker measurements

Cloud jobs (commands in section 6). Validator at 1e-6: `geom.planar` 37,801 faces, no other code, 37,013 cells with a warped face, 18 near volumes.

- The tracker lists, at its own tolerance (1e-9 of the bbox diagonal), **91,201 faceted faces** (`faceted_faces`) of 2,546,506, and `convex_cells` 929,598 of 1,008,957; the build report prints 16 (the cap). The two counts differ because the tolerance differs (1e-9 relative to the diameter, against 1e-6 relative to `sqrt(area)`): 91,201 against 37,801 is a different measure, as A.d says ("a second planarity measure").
- Seeded rays (generic: NOT grazing, see section 2a): 21,043 intervals (60,000 rays through random points of warped faces, `W613_RAYS=60000`), 2,613,133 steps. **Lost 0**, ambiguous 0, over the bound 0, rays crossing no warped face 0. Max abs chord-sum error 5.2e-13, max relative 1.3e-13, bound `256 (steps+1) eps R` with R the largest coordinate (460). The reference chord is independent: sorted crossings of the boundary fan, odd parity counted as ambiguous.
- Counterfactual, not a proposal: tracker at planarity tolerance 1.0 (every face treated as planar, every cell convex). It **lost 4 of 21,043 intervals** (2 of 7,020 in the smaller run): treating warped quads as planes does lose rays on this mesh, the fan path loses none.
- Cost of warped faces (job `20261220-082508-w613-audit-mini-timing`, c3-standard-8, `--backend gce --machine c3-standard-8 --retry`, one thread, both sides interleaved in one job, 5 rounds after a warm-up): median **2.104 s default against 1.012 s counterfactual, ratio 2.08** (rounds 1.90, 1.94, 2.04, 2.15, 2.08) on the same rays, 2,613,133 steps. The rays are chosen through warped faces, so this is the worst case for the loss of the convex fast path, not a transport-run average. The counterfactual is not a valid alternative (it loses rays), so the ratio bounds what a cheaper exact treatment of warped faces could gain, not what is available.
- Correctness run on c3d: job `20261220-081859-w613-audit-mini-nt` (Colab high-mem, 7,020 intervals, 0 lost).

No lost ray among these generic rays (grazing lines are not in the harness; section 2a), so the full deck run (`w610-beavrs/full.sh`) was not started.

## 4. Open items (none fixed here)

0. `sm-rt` grazing of warped faces (section 2a): `walk.rs` `exit_generic`, `tracker.rs` `step_once` / `entered_via`; 598 of 1728 grazing lines lost at delta 0.02, 655 at 0.2, planar control 0.

1. `crates/sm-poly/src/agg.rs`, `MeshAgglomerate`: validator call at default tolerance refuses `geom.planar` on a sound wedge mesh (above). Needs FOLD/CRIT validator surface first.
2. OpenFOAM `split_warped_faces` makes the cells concave (concave_after 4 of 4 on the block). Off by default; a proposal for the user: leave as is, or document that the option is for flat-criterion consumers.
3. `sm-rt` `planarity_tol` is relative to the bbox diagonal, `GeomTol::planarity` to `sqrt(area)`: two measures (91,201 against 37,801 faces on the mini mesh). A proposal, not made: none of the tolerances change.
4. The tracker costs about 2x on rays through warped faces (section 3). No action.
5. A wedge-lattice fixture in `sm-testkit` would let `sm-smooth` and others test wedge meshes directly (frozen crate, orchestrator).

## 5. Pins, determinism, onethread

- No pinned value was moved or asserted by the new tests. Global rows expected to move: none.
- No new test asserts a pinned hash or compares 1 thread with N, so nothing needs adding to `tools/ci/onethread.txt` (the sm-rt seeded and IUR tests are chunk-deterministic and fixed-seeded; they pass in `test-1thread` as well).
- Commit trailer: the task text named "Co-Authored-By: Claude Opus 5.5", the harness attribution reminder says Sonnet 5.5; the commits use the reminder's lines.

## 6. Commands and jobs

- Crates: `tools/cloud/run.sh crates sm-rt sm-meshio sm-poly sm-smooth sm-quality`, job `20261220-082624-w613-audit-crates2` (Colab high-mem): fmt, build, test, test-1thread, clippy, clippy-libm all rc=0. The first run (`20261220-081914-w613-audit-crates`) failed fmt and clippy in the new test files only (chunks_exact, a complex type); fixed in commit `de2dc308`.
- Review follow-up (this commit): `tools/cloud/run.sh crates sm-rt sm-poly` after the review, see section 7.
- Mini mesh correctness: `W613_ROUNDS=0 bash docs/design/w6/w613-audit/run.sh`, jobs `20261220-081859-w613-audit-mini-nt` and `20261220-083318-w613-audit-mini-q` (the second adds the `sm-quality` cross-checks).
- Timing: `W613_RAYS=60000 W613_ROUNDS=5 bash docs/design/w6/w613-audit/run.sh`, job `20261220-082508-w613-audit-mini-timing`.
- `downstream` was not run: `sm-mesher` and `sm-cli` source is unchanged (the harness copies a file into `sm-mesher` only inside the cloud checkout).

## 7. Review follow-up run

Job `20261220-091642-w613-audit-crates3` (`tools/cloud/run.sh crates sm-rt sm-poly`, c3d-standard-8): fmt, build, test, test-1thread, clippy, clippy-libm all rc=0. The ignored grazing test was run locally with `--ignored` and fails as described (9 failing cases at delta 0.02). No pin moved; no row of `expected.txt`, `census-base.txt` or the manifest is expected to move. `downstream` not run: no `sm-cli` or `sm-mesher` source changed.
