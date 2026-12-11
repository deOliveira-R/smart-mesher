# tools/intake: the W5 intake milestone

`manifest.json` has one row per public model: the 25 reference-corpus models (`SM_REFCORPUS_DIR`,
`docs/design/w4/refcorpus.md`), the repo STEP and OpenMC fixtures, and the nine `model.xml`
exports. Per row: `kind` (`openmc`, `step`, `model_xml`), `src` (`repo:<path>` or `corpus:<id>`),
import `options` / `repair`, `expect` (`import`, `mesh` or `refused:<code>`), the analytic
`volumes` (sorted), `partition_box`, a `budget_s`, and for M2 rows a `mesh` spec (`assert: true`
rows must pass `mesh.auto` + `mesh.run` + `mesh.to_poly` + `mesh.validate`; the others are
printed with `SM_INTAKE_PRINTED=1`). `slow` rows and every corpus row run only when the corpus is
present. A refusal code must be listed in `crates/sm-csgbrep/ERRORS.md` or
`crates/sm-cadio/ERRORS.md` (or be `mesh.non_manifold_surface`, W5 OR-at); `csg.kernel` needs a
`task` id from `docs/design/w5/backlog-w6.md`.

The runner is `crates/sm-cli/tests/milestone_w5_intake.rs` (one `smesh --json run` process per
row, so a crash or hang is one failed row). `run.sh` wraps it. The 600-point membership checks
live in sm-csgbrep (sm-cli has no sm-boolean dev-dependency); a row's `membership` names the test.
Results and hosts: `docs/design/w5/intake-report.md`.
