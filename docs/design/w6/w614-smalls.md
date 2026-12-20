# W6-14 SMALLS: leftovers of W6-13 (ruling F25 item 3)

1. The rule of the criterion `sound` is `sm_mesh_api::is_sound_planar` (moved unchanged from `sm-diag`, which calls it; its
   outputs are byte-identical). `mesh.agglomerate` takes `criterion` (`flat` default, `sound`) and drops the findings the
   rule calls information before refusing; the message under flat is unchanged. The project setting `validity` does not
   reach an op: `ApplyCtx` carries no project settings (only `QueryCtx` does, `with_settings`). Missing: settings in
   `ApplyCtx` (`sm-op-api`, not in this task). Note: a coarse cell of a merged group is a polyhedron, which the Jacobian
   test does not cover, so under `sound` a warped quad next to a merged cell is still refused; only warped quads between
   unmerged wedges pass (the test merges the four cap tetrahedra and keeps the wedges). Follow-up (combine, from the
   review): `AggCriterion` (`sm-poly`) and the criterion of `mesh.validate` (`sm-diag`) are two enums with the same
   spelling; a later contract sharpening could put one `Criterion` enum next to `is_sound_planar` in `sm-mesh-api`.
2. The script language has no statement for a project setting, and the `history` setting is likewise only a comment
   (`// history switched to ...`) in the journal view: history is not replayed either (gap, `sm-lang` is not in this task).
   The header line `// project setting: validity "sound"` is the carrier: `sm_engine::script::script_validity` reads it
   (leading comments only) and `smesh run` sets the project's validity from it before running (stderr note). A project
   that `run` creates itself starts with flat and is only told so.
   Not covered (combine, from the review): `smesh -p <new dir> run export.smesh`, where `run` creates the project, still
   judges by flat (the header check runs before the project exists); the test's `replay` helper runs `smesh new` first.
   The header's setting is written to `project.toml` before the script is parsed, so a script that then fails leaves
   the project switched. The replay test's mesh has no warped quad (0 information findings), so it checks that the
   criterion travels, not that a verdict differs.
3. `smesh validate --criterion flat|sound`; the text line ends `; criterion <name>, <n> information`. JSON unchanged.
4. `w610-beavrs/full.rs` prints `missing` for an absent `geom.jacobian`; `w613-audit.md` section 7 marked history, row for
   the tracker's `planarity_tol` added (open, proposal only).
5. Fold test, full deck, c3-highmem-8, job `20261220-220218-w614-smalls-fold`: 4 counted rounds, before 20.837 s, after
   26.104 s, adds 5.267 s (172 ns per wedge), 20.2 % of `validate_geometry`.
