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
