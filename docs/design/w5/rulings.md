# W5 rulings (user E1-E4 and orchestrator OR-a..OR-u, 2026-12-07)

These rulings override `plan.md` and the drafts where they differ. The W3b, W3c and W4 rulings listed in `plan.md` section 2 still bind.

## Answers
- **E1** themes: "Better transport meshes" and "Geometry intake" (plus backlog hardening, always). NOT chosen for W5: full-core scale (instancing, lattice-scale size-field speed, parallel refine_local, BEAVRS end-to-end meshing) and solver coupling (OpenMC plugin, high order, boundary layers, region split for other exporters) -> W6+ unless an item is a prerequisite of a chosen theme (say so explicitly).
- **E2** the W4 decisions are accepted as recommended: circumcentric dual stays opt-in; CONFORM before VORO-CLIP; CONVEX_CHECK_MAX unchanged; Abaqus pyramids default 'error'; OR-j kept.
- **E3** subdivide_pin seam: fix so the default angle0 = 0 gives exact sector volumes, and re-bless the subdivided-pin rows it moves (only those).
- **E4** (user, 2026-12-07, answers to plan Q-4, what the transport code needs from cells): (a) convexity REQUIRED; (b) bounded non-orthogonality is fine (up to about 30 degrees; the hex/polar pins' 28 degree maximum is acceptable); (c) the code reads the f64 `gc_*` cache of `.smsh` and has no face-count limit (64+ faces fine), closure to about 1e-12 relative; (d) Sn sweeps: YES, smart-mesh provides per-direction upwind order as `.smsh` cell tags, cycles reported, the code breaks them. Consequence: hex/polar is the convex transport mesh for round multi-material pins; CONFORM (Delaunay restoration + boundary protection) for single volumes; VORO-CLIP, RVD, POWER are not needed (W6+ only if new evidence).

## Orchestrator rulings
OR-a.. below are W5 rulings; W4 rulings are cited as W4 OR-x.

Design calls with one-sided answers, made by the orchestrator (not user decisions; the user can veto any of them). They bind W5 workers. Numbered OR-a, OR-b, ... as they are made.

Letters OR-e to OR-k are also W4 ruling names: W5 documents always write W4 ones as "W4 OR-x".

- **OR-a** (Q-1, b): rustfmt `max_width = 140`, `use_small_heuristics = "Max"`; `cargo fmt --all -- --check` in CI; the fmt commit in `.git-blame-ignore-revs`.
- **OR-b** (Q-2, a): route std transcendentals through `sm-fmath` and re-bless the `w4_regions` raw digests; collapse `PINS` to one entry if CI x86_64 agrees; any `expected.txt` row that moves on x86_64, or any moved raw pin of a W2-W3c object, goes to the user.
- **OR-c** (Q-3, a): CI prints the platform hashes only; it does not gate on them.
- **OR-d** (Q-5, a): hex/polar is the convex transport mesh for round multi-material pins and CONFORM is for single volumes; the gap-scale tet case is measured in W5 and decided in W6 (agrees with E4).
- **OR-e** (Q-6, a): cells at reflex region edges are accepted non-convex and counted (sm-rt slow path). Under E4 (a) such a mesh is not a transport mesh: where convexity is needed (every transport deliverable), the polar route is used. Mirrored generators are W6+.
- **OR-f** (Q-7, a): the mesh-grade volume match lives in `sm-mesher` (`mesh.preserve_volume method: "radial"`, TR-VOLTET); the display-grade `match_volume` lives in `sm-tess` (TR-TESS).
- **OR-g** (Q-8, a): cell tags `sweep.level.<k>` and `sweep.scc.<k>` in `.smsh`; cycles are reported only and the transport code breaks them (E4 d).
- **OR-h** (Q-9, a): face lists are enough; TR-SHAPES does not run in W5 (W6, on request).
- **OR-i** (Q-10, b): one worker runs the `polar_square` spike (TR-ORTHO) with its kill criterion.
- **OR-j** (Q-11, a): everything new in W5 is opt-in; W5-INT measures the default candidates and proposes the default changes as one listed hash-moving commit for the user.
- **OR-k** (Q-12, a): IGES, STL and `<dagmc_universe>` are deferred with their triggers (a concrete input file).
- **OR-l** (Q-13, a): ellipsoid, paraboloid and hyperboloid are deferred and get a typed refusal.
- **OR-m** (Q-14, a): `bounds_z` is required, and the error names the unbounded axis.
- **OR-n** (Q-15, a): sewing is on in `repair: tolerant`.
- **OR-o** (Q-16, a): typed refusals in W5; INT-HTGR is deferred.
- **OR-p** (Q-17, a): INT-ARRANGE-LOOPS is built in a3.
- **OR-q** (Q-18, a): a new op `model.defeature` in `sm-boolean` (virtual collapse).
- **OR-r** (Q-19, a): the flat-cell cap code is renamed `csg.too_large` (sm-csgbrep only).
- **OR-s** (Q-20, a): V2b waits on INT-DEFEATURE's `v2b_refusals` count.
- **OR-t** (Q-21, a): `grade: "off"` with a tet or tri scheme emits a diagnostic.
- **OR-u** (Q-22, a): "undo the split first" is `Invalid`.
- **OR-v** (W5-0 final review, 2026-12-08): `TopologyView::composite_shared_surface` (sm-topo-api `view.rs`, default `Surface -> Some`, overridden by the overlay) is approved as part of ACR-W5-TEXT. It is additive, and `face_normal` has no other way to tell one periodic handle from mixed handles.
- **OR-w** (W5-0 final review): the `ci_print` step time (8-11 min on `ubuntu-latest`, over the 10-minute target in 2 of 3 runs) is waived: the step is information only and cannot block. The CI-speed PR after W5-0 re-measures it.
- **OR-x** (W5-0 final review): the two H5-FMT acceptance items not done (test count before and after fmt; a deliberately mis-formatted file on a throwaway branch) are accepted as covered: `cargo fmt --all -- --check` is the first command of `tools/ci.sh`, and the toolchain installs rustfmt.
- **OR-y** (W5-0 final review): `census.py` keeps writing "main" in the ci-run header; a census base built from a branch run adds a `# note:` header line saying so.

### a1 review rulings (2026-12-09, orchestrator)
- **OR-z** (ACR-FACENORMAL, from INT-DEFEATURE): approved. `sm_scheme_api::geom::face_normal` checks composite planarity with `t.tolerance_of(f).max(t.tolerance().linear)` instead of `t.tolerance().linear`. Built in a2 (task W5-ACR-FACENORMAL) with the `step_meshes_after_defeature` test un-ignored and a census run (it changes behaviour for tolerant composites; any moved row stops the task, C3). "Model hash" in INT-DEFEATURE acceptance 2 means the model view hash (what meshing sees); the host hash does not change (the op is virtual).
- **OR-aa** (INT-MODELXML): the small core touch in `ImportedCsg::instantiate` is approved after the fact. The duplicated `import.ignored` line in `smcsg info` (`cli.rs:231/248`) is fixed in a2.
- **OR-ab** (TR-VOLTET): surface (dim-2) meshes are out of W5 scope for `preserve_volume method: "radial"`; it refuses them with a typed error. The missing exact-orient3d, inversion-refusal and Nurbs-refusal tests are added in a2.
- **OR-ac** (INT-CYL-PATCH): `vtb-startr-openmc` now stops at a genuine deck overlap (`csg.overlap`, exact wedge 783.759). That is a correct typed refusal: INT-CODES' startr row asserts it (with location) instead of a `pi r^2 h` volume.
- **OR-ad** (TR-PINHEX route): the deck fails because the csgbrep cut tool's `SEAM_TURN` (1 rad) does not match the body's own seam at 0. `SEAM_TURN` stays as the default (it would move every cylinder import hash, intake D2). TR-PINHEX adds an opt-in import option that cuts cylinders with the seam unturned (aligned with the body), so every circle level has one vertex with a seam edge. Default change only via W5 OR-j at INT.
- **OR-ae** (TR-PINHEX acceptance): the 30-degree non-orthogonality bound (E4 b) is not met even by the scripted control of the pin deck (44.6 degrees, from the ogrid/polar schemes, not the import). TR-PINHEX in a2 must meet convexity (1e-12) and VOLFIT region volumes (1e-12) on the imported deck and report non-orthogonality; the 30-degree bound moves to TR-ORTHO (a3), whose acceptance now includes the OpenMC pin deck. The E4 bound itself is unchanged.
- **OR-af** (H5-MESHIO): the Fluent zone-name change for names starting with a digit, '+', '-' or '.' was an undeclared default-path output change. It is reverted to the old written names in a2 unless the old name is invalid Fluent input (then it is listed as a named change with evidence).
- **OR-ag** (CONFORM-B reads `RestoreReport`): CONFORM-B's first step decides whether it can read the report without a frozen-contract change (for example through the sm-scheme-tet public API). If it cannot, it returns `blocked_on_api` with an `api_change_request`; the orchestrator rules.
- **OR-ah**: H5-RT and W5-MESH-PAVE are re-scheduled in a2 from their archived tips (`archive/w5a1-H5-RT`, `archive/w5a1-MESH-PAVE`). H5-RT must decide, with evidence, whether sm-rt emits sub-tolerance steps on mesh-leaf vertex lines (fix in src) or the `min_step > tol` assertion is wrong; `flat_golden` and `rtbench` rows must not move.
- **OR-ai**: worker gates add the workspace line `cargo clippy --workspace --lib --bins --all-features -- -D clippy::disallowed_methods` (W5-SIZE-THIN shipped `f64::hypot`).

### a2 rulings (2026-12-10)
- **E5** (user, 2026-12-10): `.smsh` carries the sweep directions. An optional header field `sweep_directions` (direction index k -> unit vector, plus the quadrature name when one was used) is added; minor format bump of `SMSH_FORMAT.md` (1.1 -> 1.2), old readers ignore it. Written only when `mesh.sweep_order` tags are present, so every existing `.smsh` stays byte-identical (C3).
- **E6** (user, 2026-12-10): the transport code needs max non-orthogonality <= 30 degrees on the pin deck (E4 b confirmed for this case). TR-ORTHO (a3) must reach <= 30 degrees on the imported OpenMC `pin` deck with `align_seams` and on its scripted control, keeping every cell convex (1e-12) and VOLFIT region volumes exact (1e-12). The drafted kill criterion (vs 28 degrees on the PROBE lattice) is replaced by this bound. If it cannot be reached, the task stops and reports where the worst cells are and why.
- **OR-aj**: INT-CUT-ORDER is not triggered. The INT-CYL-PATCH probe showed plane-then-cylinder cut order produces the patch, but the kernel now handles it; `vtb-startr-openmc` stops at a genuine overlap (OR-ac). a3 runs INT-HEX-PERF directly.
- **OR-ak**: the OR-ag `RestoreReport` api request (an optional report on `sm_scheme_api::Patch`) is deferred to W6; CONFORM-C reads the restore outcome through `sm-scheme-tet`'s own API or reports it from its tests. Cooperative cancellation of `tetrahedralize` is a W6 backlog item.
- **OR-al**: CONFORM-B shipped opt-in with acceptance 1 unmet (interior encroachers remain); its contingency W5-TR-CONFORM-C runs in a3 and also takes CONFORM-B acceptances 5 (L-prism, reflex cells) and 6 (pin deck at facet 0.02 under 2e6 tets / 600 s release, "not reached" if capped).

### a3 rulings (2026-12-10, orchestrator)
- **OR-am** (CONFORM-B acceptances 5 and 6, OR-al): CONFORM-C's crate work is accepted. Acceptance 5 (L-prism: circumcentric `to_poly` refuses 39 non-star wall dual cells) is a defect of the circumcentric dual at wall and reflex vertices: it goes to an `sm-poly` follow-up in sub-wave b (W5-DUAL-WALL). Acceptance 6 (pin deck at facet 0.02, protect, 2e6 tets / 600 s cap) is a script-only measurement in INT leg B; "not reached" is a valid result (W5 OR-d: it informs W6).
- **OR-an** (MESH-STAR): the plan's fallback applies (the tet mesh holds a sliver, tet 19 of `crates/sm-poly/tests/data/quadric_cyl_tet.smsh`; `PolyError::SliverTet` names it). The sliver goes to W5-MESH-TET (sub-wave b) as a plan delta: the curvature-sized `fx-quadric_cyl` tet mesh has no sliver below the scheme's quality floor, or the scheme refuses it by name; the positive `to_poly` acceptance on that fixture is then re-run. The plan row's "the valid tet mesh" is corrected to "the tet mesh".
- **OR-ao** (H5-MESHER): the 0.35 min scaled Jacobian bound is a stale backlog figure (W4 `673fd1b` measures the same 0.3417). The bound becomes >= 0.34 and the test is un-ignored (sub-wave b). The composite-face export refusal (`PartitionFace`) goes to the backlog with its test, for the export owner (W6 unless an INT milestone needs it).
- **OR-ap** (E5 wiring): `.smsh` 1.2 and `SmshWriter::sweep_directions` exist, but the session/MCP/CLI export does not call `direction_table()` yet. Sub-wave b wires it (W5-SWEEPDIRS-EXPORT) and makes `SweepOrder::apply` reuse `direction_table()`.
- **OR-aq** (INT-HEX-PERF): under the default `reuse_lattices`, decks with both rectangular and hex lattices now take the reuse path, so their topology and hash differ from W4 (no pinned or census row moves; volumes are analytic to 1e-9). This is a named default-path change under W5 OR-j; W5-INT lists it in its default-change commit for the user. The W4 Dev-6 brick-cut note (plan section 8) is owed in INT-HEX-SLAB's report.
- **OR-ar**: the `sm-rt-capi` counting-allocator test (`tests/alloc.rs`, 4 stray allocations once on Linux CI) is made per-thread or explained in sub-wave b (H5-CAPI-ALLOC).

### b rulings (2026-12-10, orchestrator)
- **OR-as**: a short pre-INT fix batch W5c runs before W5-INT for the W5b final review's correctness items: the silently wrong one-pass imprint of pinned rings becomes a typed refusal (W6-BL-9 keeps the real fix; not delivered, see OR-at); the export's `sweep_table` runs its replay check on a single candidate too and notes `export.sweep_directions_unknown`; `to_poly`'s failure-path repairs end with a topology validate; `fuse_parts` falls back to uniting when no pair shares a face; the M2 positive `to_poly` on `fx-quadric_cyl` is committed as a test; the op-level refusal of a non-manifold surface gets a geometry code. Open items without a W5 task go to `docs/design/w5/backlog-w6.md` (W6-BL-1..11), and every remaining `csg.kernel` row in ERRORS.md links its id.

### W5c ruling (2026-12-11, orchestrator)
- **OR-at**: W5c delivered four of the five OR-as items. The typed refusal for the one-pass imprint of pinned rings was backed out (it also refused the valid concentric pin deck), so that case is still **silently wrong** and is pinned only by an ignored test; it is deferred to W6 as priority item W6-BL-9 (the importer does not use that route). The op-level code `mesh.non_manifold_surface:` (sm-mesher, W5c) counts as a documented refusal code for INT-MILESTONE (listed in the W5 report); W6-BL-12..14 record the W5c test gaps.

### W5-INT rulings (2026-12-11)
- **E7** (user): `align_seams` becomes the `import_openmc` default, after an investigation. First explain the two `w4_poly` oracle points (r = 0.3972 and 0.3977, inside the ideal 30-gon apothem 0.39781) that read "void" instead of "fuel" with the aligned seam; fix the cause if it is a defect. Then rebase the flip (`w5/defaults-proposal`, 3db39f3) on main, re-run the intake milestone with the corpus, and merge it as one listed hash-moving commit (every moved row listed). `--no-align-seams` / `align_seams: false` keeps the W4 behaviour.
- **E8** (user): every `.smsh` export carries the f64 `gc_*` geometry cache, for hex, mixed and sweep-tagged meshes as well as polyhedra (E4 c), so the transport code can rely on it. This moves the hash of every non-polyhedral `.smsh` export once; the moved rows and pins are re-blessed in one listed commit. The transport milestone then checks the file's own `gc_*` columns (closure and fan rule to 1e-12), replacing the W5-INT substitution (W6-BL-17 closed).
- **OR-au**: W5d (close-out) runs E8, then E7, plus the W5-INT final review's report fixes, as one PR. Any moved row not explained by E7 or E8 stops it (C3).
- **E9** (user, 2026-12-11): the seam-band defect found under E7 is fixed in W5d, not deferred. The periodic cylinder face's surface triangulation leaves a node-free band around the seam edge (lateral facets up to 33.8 degrees, about 7x the curvature tolerance; evidence docs/design/w5/int/defaults.md section 1 risk 3). Fix it in the surface mesher (sm-scheme-tri seam handling) with a test against the sizing field. Then restore the strict W4 polyhedral milestone (oracle band from the 6-degree interval, not `MAX_FACET_HALF_SPAN = 17`; mismatch pin back to 3 or lower), and keep 36 intervals per circle in `tools/w4_poly.smesh` (and the W4 resolution of `oracle_mesh.rs`) so the default flip does not coarsen the test meshes. Every moved hash is listed old -> new; W6-BL-21 is closed.
