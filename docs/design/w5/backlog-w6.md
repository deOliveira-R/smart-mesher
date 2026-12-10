# W6 backlog (opened during W5)

Each item has an id that refusals, ignored tests and ERRORS.md rows link to (INT-MILESTONE rule: `csg.kernel` or `Internal` only with a linked open task id).

| Id | Item | Where | Trigger / evidence |
|---|---|---|---|
| W6-BL-1 | `ex-sphere_with_shielded_pocket` ends in `csg.kernel` | sm-boolean / sm-csgbrep | INT-CODES (W5b), ERRORS.md |
| W6-BL-2 | TRISO concentric spheres (0.004 apart) end in `csg.kernel` | sm-boolean | INT-CODES probe (W5b) |
| W6-BL-3 | L-prism at h=0.3: one reflex-edge end cell of the circumcentric dual needs a cell split | sm-poly | W5-DUAL-WALL (W5b) |
| W6-BL-4 | CONFORM at h=0.25 and h=0.18 on the L-prism refused by the strict gate (tet quality) | sm-scheme-tet / sm-mesher | W5-DUAL-WALL (W5b) |
| W6-BL-5 | trimesh on the periodic Face#7 of `step-dirty-small-hole` yields a non-manifold surface | sm-scheme-tri | W5-MESH-TET (W5b), fixture committed |
| W6-BL-6 | composite-face mesh export refused with `PartitionFace` | sm-server / sm-meshio | OR-ao, ignored test in sm-mesher `tests/default_path.rs` |
| W6-BL-7 | `RestoreReport` on `sm_scheme_api::Patch` (ACR) | sm-scheme-api | OR-ag / OR-ak |
| W6-BL-8 | cooperative cancellation of `tetrahedralize` | sm-scheme-tet | OR-ak |
| W6-BL-9 | one-pass multi-body imprint of pinned rings returns a silently wrong Ok (no interface faces, no pin circles). **Priority.** W5c tried a typed refusal; it also fired on the valid concentric pin deck and was backed out (tag `archive/w5c-BOOL-ONEPASS`). Re-land with a coverage check (face x must overlap y's hole), each face's vertex list computed once, message "imprint them pairwise or unite the holed body with its filler first". The importer does not use this route (two-body imprints only). Pinned only by the ignored test `one_pass_slab_over_hexagons_with_pins` | sm-boolean | W5b final review, W5c |
| W6-BL-10 | pairwise slab imprint with the slab equal to the lattice hull and pins (`Unsupported` in bridge_loops) | sm-boolean | W5-BOOL-SLAB-TESTS |
| W6-BL-11 | minor nits: H5-CAPI-ALLOC module doc states an unreproduced cause; `remove_near_flats` slot lookup is O(flats x tets) | sm-rt-capi, sm-scheme-tet | W5b final review |
| W6-BL-12 | `export.sweep_directions_unknown` path has no test (unreachable through `standard_with`; needs a hand-built state or a `.smsh` import) | sm-server | W5c |
| W6-BL-13 | non-manifold surface detected by message text; a typed field on Attempt/GenerateFailure is a frozen-contract change | sm-mesher, sm-scheme-api | W5c |
| W6-BL-14 | no negative test for the `to_poly` InvalidOutput branch after a failure-path repair (needs a test-only fault hook) | sm-poly | W5c |
