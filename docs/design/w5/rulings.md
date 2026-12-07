# W5 rulings (user, 2026-12-07)

These rulings override `plan.md` and the drafts where they differ. The W3b, W3c and W4 rulings listed in `plan.md` section 2 still bind.

## Answers
- **E1** themes: "Better transport meshes" and "Geometry intake" (plus backlog hardening, always). NOT chosen for W5: full-core scale (instancing, lattice-scale size-field speed, parallel refine_local, BEAVRS end-to-end meshing) and solver coupling (OpenMC plugin, high order, boundary layers, region split for other exporters) -> W6+ unless an item is a prerequisite of a chosen theme (say so explicitly).
- **E2** the W4 decisions are accepted as recommended: circumcentric dual stays opt-in; CONFORM before VORO-CLIP; CONVEX_CHECK_MAX unchanged; Abaqus pyramids default 'error'; OR-j kept.
- **E3** subdivide_pin seam: fix so the default angle0 = 0 gives exact sector volumes, and re-bless the subdivided-pin rows it moves (only those).

## Process
- C3 carries over: any move of an existing hash that this file or `plan.md` does not name stops the task and goes to the user.
- A sub-wave merges only with GitHub CI green on its PR as well as the local run.

## Orchestrator rulings
Design calls with one-sided answers, made by the orchestrator (not user decisions; the user can veto any of them). They bind W5 workers. Numbered OR-a, OR-b, ... as they are made.

(none yet)
