# W6 rulings

## F1 (user, 2026-12-11): cleanup before extending (W6-0)

After W5 the user asked for a look back and approved a cleanup wave before W6 extends the code.
The findings and their evidence are on the Review tab of the concept-graph page and summarised here.

W6-0a, iteration cost (no output change; no pinned hash, golden or census row may move):

1. One integration-test binary per crate instead of one per file (583 test executables at `d473ed90`),
   measured on two crates first.
2. Every crate's determinism test compares 1 thread with N, so the full second test pass with
   `RAYON_NUM_THREADS=1` can become a filtered pass.
3. CI gate: the information-only hash print runs only on failure, one feature set, tests in parallel,
   a default-features test job.
4. One command re-blesses every pin; redundant census rows dropped; the census builds in release.

W6-0b, robustness (typed refusals and located fixes):

5. A code field on errors across the frozen contracts (one change window; closes W6-BL-7, 8, 13).
6. Outcome checks after imprint and import (the W6-BL-9 class).
7. Failures reported under the right kind; caps report when reached.
8. Located fixes: W6-BL-2 (sphere-centre projection), W6-BL-15 (tiny input coordinates), portable math
   in sm-tess sampling and `hashed_direction`, `mesh.info` volume on inactive cells.

Measurement that decides the W6 theme: a stage profile of the lattice mesh run (W6-BL-24), to tell
copy count (instancing) from size-field cost.

Not in W6-0 (decisions for W6 proper): wiring instancing, moving implementations out of the frozen
contract crates, the tolerance policy.

## F2 (orchestrator, 2026-12-12): W6-0a part 1 merged (PR #30, main `e17a03ed`)

- One `it` test binary per crate is the convention (`docs/design/w6/testbin.md`). CI: gate 1h33m to
  1h13m, test compile 29m37s to 15m22s, test executables 5110 MiB to 1016 MiB. No pin, golden or
  census row moved; no `crates/*/src` change.
- **Accepted:** `rayon` as a dev-dependency of `sm-layer-api` (a frozen contract crate) and of
  `sm-model`, added by the determinism audit for their `determinism_threads` tests. It is test-only,
  no public item changed, and the orchestrator owns `*-api`. Neither crate reaches rayon through a
  normal dependency today, so the tests guard against a future one; they are cheap and stay.
- **Constraint for the filtered one-thread pass (F1 item 2):** `sm-modify`'s determinism test
  compares a pool of 1 with the default pool, so it must also run in the default-threads pass; and
  the filtered pass keeps every test that asserts a pinned hash.
- **Not folded into W6-0:** the profile's fix (C), loosening the 1e-10 interval-goal tolerance. It
  changes output, so it goes to the user with `profile-lattice.md` for the W6 theme decision.
