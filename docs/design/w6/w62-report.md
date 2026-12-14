# W6-2 combine: the assembly exit test (wedge route) and planner speed

Base `fab97be8` (rulings F9). Merged tips: IIA `158728af` (sm-sizing), API `0fc54ed1` (sm-scheme-api),
MESHER `9cda038d` (sm-mesher), INST `24858a2f` (docs only). No task was left out. The merges had no
conflict (not even `Cargo.lock`). Combine commits:

- `driver.exec = Some(&RayonExec)` in `sm-mesher` `make_driver`. This is API item 2's wiring, which the API task could not make outside its crate. Every `mesh.auto`, `mesh.run` and `mesh.plan` now computes its edge goals on the pool.
- `prism.rs`: the probe-plan loop is an `if let`, with no `expect` in library code (MESHER review).
- The exit test `crates/sm-cli/tests/it/milestone_w6_exit.rs` and the `tools/ci/onethread.txt` filters.
- The bless (one golden file and its census guard row).
- This report, and one sentence in `sm-scheme-api/DESIGN.md` (the wiring is done).

Machine: macOS arm64, 10 cores, shared with other agents. The load average was 30 to 170 during
these runs. Times are from a loaded laptop, so read them as upper bounds, not caps (F9 item 1).

## 1. The exit test (F9 item 1, definition W)

`milestone_w6_exit` uses the stock binary with no instrumentation, no `mesh.scheme` line and no `mesh.budget` line. The script is:

1. import the deck;
2. the `thickness` function (`k 0.25, tol 0.00035, h_max 0.65`);
3. 10 intervals on every vertical edge;
4. `mesh.auto(strategy: "prism")`;
5. `mesh.plan` (prints the estimate);
6. `mesh.run`;
7. `mesh.preserve_volume` on the cylinder faces.

Each leg runs in its own `smesh --json run` process, once with the default pool and once with `RAYON_NUM_THREADS=1`. The N-thread leg removes the variable explicitly, so it stays N threads under `onethread.sh`.

Rows:
- W1: no `mesh.auto_prism_fallback` and no `mesh.auto_tet`.
- W2: all cells are `Wedge`, at the measured count.
- W3: validator clean before and after VOLFIT.
- W4 (after VOLFIT):
  - each volume equals its CAD volume to 1e-9, paired by entity id (`TopoVolume#n` = `Volume#n`, checked);
  - each fuel pin equals `pi r^2 h` to 1e-12;
  - the total equals the CAD total to 1e-12.
- W5: zero fails in all six `openfoam` metrics, before and after VOLFIT.
- W6: the mesh hashes and the session state hash are equal for 1 thread and N.

| leg | where | cells | estimate (stock budget 2e7) | volumes vs CAD | fuel vs `pi r^2 h` | quality (after VOLFIT) | 1 thread = N |
|---|---|---|---|---|---|---|---|
| (a) `openmc-mini-3x3` | gate (skips without the corpus) | 109,240 wedges (= the scout's hand route) | 170,552 | 1.0e-13 | 1.2e-15 (8 pins) | 0 fails; non-orth max 61.89, skew max 0.536, determinant min 0.212 | yes: `910a6bbe643a1b18 5c4063396b6ef92d` |
| (b) `openmc-assembly-17x17` | `#[ignore]` | **3,524,680 wedges** | **5,442,764**, inside the stock budget, no `mesh.budget` needed | 2.8e-13 (1,131 volumes) | 2.4e-15 (264 pins) | **0 fails** in all six; non-orth max 61.89, skew max 0.536, determinant min 0.218 | yes: `ef05c4498fc51634 0e74ba9b81aef51c` |

Leg (b) ran as `cargo test --release ... milestone_w6_exit -- --ignored --nocapture` and passed:
- default pool 148.5 s wall, 1 thread 175.1 s wall;
- 341.8 user CPU s for both legs together, peak RSS 5.71 GB;
- load 166 at the start and 66 at the end.

One standalone release `smesh` run of the same script (default pool, load 110 to 140): 68.6 s wall, **171.3 user CPU s**, 5.76 GB peak. In that run `mesh.auto` was 16 s and `mesh.run` reused the scratch mesh. The rest is the import, VOLFIT, the two validations and the two quality passes.

For comparison, the W6-1 scout (`exit-assembly.md` a12) needed three runtime overrides and the hand route, and took 472 CPU s and 5.5 GB at load 275 to 400.

The time cap is still open (F9: set from a quiet machine). The mini (a) took 5.6 s wall (N) and 8.1 s (1 thread) in the test profile.

## 2. Per item: what changed and what was measured

**IIA (sm-sizing): the interval solver at lattice scale.**
- What blocked the hex route: on the real 17x17 the whole lattice is one component of 901 classes (289 circles and 612 shared sides). It was refused at the 512-class gate.
- The change: a component above `max_component_classes` still goes to the reference solver first, and its answer is kept when it exists, so every plan that exists today is bit-identical by construction. Only when the reference refuses does the branch-and-bound run on it, under the same `max_nodes`, up to `max_search_classes` (16,384).
- Cost, linear at about 10 CPU ms per class: 261 classes 3.0 s, 901 classes 9.2 s, 9,861 classes 95 s. Quality is flat in N: max relative deviation 0.443.
- The task found that the wedge route never needed this. With `trimesh` plus `sweep` there is no o-grid row, so no component reaches 20 classes. The cap matters for the hex route.

**API (sm-scheme-api), item 1: the cell estimate (F9 item 2).**
- A swept volume is now estimated as the source-face cells times the planned axial count. A mapped source face is exact (`i*j`), another quad face is `area/h^2 + nodes/2`, and a triangle face is `4/sqrt(3) area/h^2`. Other volumes keep the old cube of the geometric mean.
- Mini estimate / actual cells:
  - `size_thick` hex: 10.3 before, 0.82 now.
  - `size_thick_z` hex: 11.4 before, 0.85 now.
  - 0.3 `hex_only`: 3.5 before, 0.60 now.
  - wedge: 15.1 before, 1.56 now.
  - box: 1.00 before and now.
  - tet box: 0.17, unchanged.
- 17x17 wedge: 5.44e6 against 3.52e6 actual (1.54). Before the change the hand route needed a raised budget.

**API item 2: concurrent edge goals (F7 item 1).**
- `Driver::exec` and `with_executor`. The goals are computed one slot per edge on the executor and read in edge order. The first error is the lowest failing edge, as before.
- Wired at the combine.
- Measured at the combine on the 17x17 prism script (`mesh.auto` then `mesh.run`, release `smesh`, `SM_MESHER_TIMERS=1`). The `mesh.auto` plan stage includes the interval solver as well as the goals. All are loaded-laptop figures.
- **The wiring, isolated.** The same binary with and without the `driver.exec` line, default pool, runs alternated (on, off, on, off) at load 190 to 310:

  | run | wiring | plan stage | `mesh.auto` generate | wall | user CPU |
  |---|---|---|---|---|---|
  | a | on | **17.0 s** | 28.7 s | 88.7 s | 94.2 s |
  | a | off (serial goals) | 125.5 s | 43.9 s | 229.3 s | 93.5 s |
  | b | on | **15.0 s** | 23.9 s | 71.4 s | 90.9 s |
  | b | off (serial goals) | 83.2 s | 22.3 s | 144.4 s | 96.1 s |

  The serial goals were most of the plan stage. With the pool, the plan stage is 5 to 7 times shorter at equal CPU.
- **Thread series** (`RAYON_NUM_THREADS`, wiring on), run back to back at load 230 to 400. The wall times are dominated by the load. Read the trend only:

  | threads | 1 | 2 | 4 | 8 | 10 |
  |---|---|---|---|---|---|
  | plan stage, s | 213.4 | 124.5 | 42.1 | 6.6 | 8.0 |
  | user CPU, s | 105.8 | 104.6 | 93.9 | 85.1 | 86.6 |

  Earlier runs at load 30 to 90: 1 thread 30.6 s and 10 threads 5.2 s. That 4-thread run (21.5 s) was disturbed: its size-field build took 11.3 s against 4.3 s, so it is not used.
- The state hash was equal in every run, wiring on or off and at every thread count (`72bbd6fe…`). The quiet-machine series is open (section 5).

**API item 3: reuse across a re-plan.**
- The patches of jobs merged before a generation failure are kept under a 128-bit job key, and are merged again when the key is unchanged.
- Tests compare plan and hashes, and count the curve jobs.
- The soundness precondition (a scheme's `generate` reads only what the key covers) holds for every scheme in the workspace, but it is stated only in DESIGN.md (open item 3).

**MESHER (sm-mesher).**
- **Plan once.** `mesh.auto` keeps its scratch mesh. `mesh.run` uses it on an exactly equal key: the model and intent hashes, targets, allocator counters and budget.
  - On the 17x17 prism script, with reuse on, `mesh.run` costs nothing: 27.1 s wall and 82 user s against 63.0 s and 170 user s with `SM_MESHER_REUSE=0`.
  - Peak RSS falls from 5.10 GB to 4.04 GB.
  - The state hash is equal with reuse on and off.
- **Size field once.** The derived cache is shared by `mesh.default_size`, `mesh.auto`, `mesh.run` and `mesh.plan`. The 17x17 builds it once (4.3 s); every later use is a cache hit.
- **`prism` strategy** (the wedge route, F9 item 2):
  - The strategy probes sweep applicability, reads each volume's source and target from a sizing-off probe plan, and records hard `sweep {source, target}` plus `trimesh` on the sources.
  - A volume that cannot be swept gets the default choice and a `mesh.auto_prism_fallback` diagnostic.
  - On both decks it gives the same mesh the scouts forced by hand (mini 109,240; 17x17 3,524,680; equal quality figures).
- **`mesh.budget {max_cells}`.** Stored in the intent and hashed only when set. The ceiling is 100M. It adds the refusals `mesh.over_budget` and `mesh.budget_above_ceiling`. The exit test does not use it.

**INST (docs only), instancing design (`docs/design/w6/instancing.md`).**
- Choice A (instancing on an equal size field) is withdrawn. Under a constant field the wedge-route classes still split by cell count (7 weak classes become at least 26), because `trimesh` is not translation-invariant (inferred: the chart-coordinate grid in `sm-scheme-tri` `front.rs`).
- Two choices remain for the user: A' makes `trimesh` translation-invariant, which is a `sm-scheme-tri` change and moves every wedge-route lattice pin once. B makes the copy the member.

## 3. Global pins

`tools/bless.sh --check all --no-linux` at the merged tree, then `tools/bless.sh all --no-linux`
(and `census` once more, because the census guard of the golden file is computed before the
golden kind rewrites it). The intake test (`milestone_w5_intake`, corpus present) passes: M1 is 10 of 14 against target 10, and **no verdict flipped**.

| pin | old | new | task | cause |
|---|---|---|---|---|
| `crates/sm-mcp/tests/golden/tools.standard.txt` | no `mesh__budget` line | `mesh__budget` between `mesh__auto_strategies` and `mesh__decompose_plan` | MESHER | new op `mesh.budget` (F9 item 2: a cell budget a script can set) |
| census `golden-reviewed\|crates/sm-mcp/tests/golden/tools.standard.txt\|any` | `a5ec8eae…14b5` | `c1ee3e41…4ebc` | MESHER | sha256 guard of the golden file above |
| `crates/sm-py/python/smartmesh/ops.pyi` (generated stubs; `py.sh` drift check) | no `budget` | `MeshOps.budget(max_cells)` | MESHER | new op `mesh.budget` (regenerated with `tools/gen_stubs.py`) |
| `crates/sm-sizing/tests/iia.rs` `exhausted_search_without_proof_says_so_and_does_not_echo_the_reference` (in-crate) | reason starts with `search budget exhausted, feasibility unproven` | starts with `mesh.iia_node_budget: `, and names `max_nodes = 2`, `30 classes` and `feasibility unproven` | IIA | the node-budget refusal is coded and names its cap (`crates/sm-sizing/ERRORS.md`). This changes the user-visible refusal text; no global row prints it |
| `crates/sm-mesher/tests/it/ops.rs` `geo_size_hook_gets_the_view_and_the_run_targets_and_wins_over_the_plain_one` (in-crate) | the hook is called by the validation (no targets) and by the run (its volume) | with the derived cache: 2 calls, both whole-model (the run shares the validation's cached build); with `DerivedCache::disabled()`: the old two assertions, unchanged | MESHER | size field built once (cache key: model hash, spec, region) |
| `crates/sm-mesher/tests/it/auto.rs` (in-crate) | private helpers | `pub(crate)` helpers (`Flaky`, `lists`, `session_with`, `brick_n`, `flaky_session`) | MESHER | visibility only, for `reuse.rs`; no expectation changed |
| `crates/sm-mesher/tests/it/strategies.rs:148` (in-crate, moved by the task) | `[default, hex_only, tet]` | `[default, hex_only, prism, tet]` | MESHER | `prism` is registered when `sweep` and `trimesh` exist |

Nothing else moved:
- `tools/platform/expected.txt` (120 rows), the census data rows, `rtbench`, `flat` and `viewdist` are unchanged.
- Plan reuse, the parallel goals (with the combine's wiring), and the solver change moved no row, as required.
- No global row prints a cell estimate, so the estimate change moved none either.
- macOS `expected.txt` rows did not move, so no Linux row needs a bless.

## 4. Local gate

- `cargo fmt --all -- --check`: 0.
- `tools/ci.sh` (PyYAML via a `--system-site-packages` venv): rc 0, no `FAILED` line.
- `SM_CI_DEFAULT_FEATURES=1` step (`cargo test --workspace --exclude sm-py`): rc 0.
- `crates/sm-py/ci/py.sh`: rc 1 at first (the stub drift: `ops.pyi` lacked `mesh.budget`); rc 0 after the stubs were regenerated.
- `tools/census/census.sh --no-linux --compare docs/design/w6/census-base.txt`: 0 differing of 300 keys.
- `tools/ci/onethread.sh --check`: rc 0, 51 packages, 223 filters, 780 of 4800 runnable tests.

## 5. Open items

1. **Time caps for the exit test** (F9 item 1): set them from a quiet-machine run. Loaded figures: 171 user CPU s and 69 s wall for one 17x17 run, 5.8 GB.
2. **Budget semantics**, for a ruling. The new estimate is low on the hex routes (0.60 to 0.85 of actual), so `max_cells` can admit about 1.7x the cap. It is high on wedges (1.54 to 1.56) and about 6x low on tets (pre-existing). Options: a safety factor, or the x6 on tets (that would move the `m4_tet_thick` refusal text).
3. **Re-plan reuse precondition** (API item 3): add the target layouts, roles and claims of `rows` to the job key, or state the precondition in the rustdoc of `Scheme::generate`/`GenCtx`. Also correct the DESIGN.md sentence "would have to say so in its footprint": schemes do not write footprints.
4. **IIA speed** (should-fix): an oversize component that the reference refuses pays for the reference's 100,000 repair steps, a search, and a second search in phase 2. The driver calls the solver up to 6 times on the 17x17 hex route. Two fixes:
   - seed each call with the previous answer;
   - skip the reference-first step.

   The oversize search also runs serially.
5. **Reuse slot memory** (MESHER): one slot per `MesherConfig`, which is one per workspace in sm-server. A `mesh.auto` with no `mesh.run` after it keeps a scratch mesh of up to 8M cells. This is not yet in DESIGN.md. Also: the tetmesh exclusion is an allow-list; a per-row scheme check at claim time would be more general.
6. **Instancing** (INST): the choice between A' and B is for the user. Doc nits from the review:
   - the g5 deck label (`gen_deck.py 5 10`, not `gen_beavrs_small.py`);
   - the function is `Grid::at`, not `Grid::key`;
   - the question numbering;
   - "at least 16 move" is the number of classes after the split, not the number that move.
7. `crates/sm-sizing/benches/lattice.rs` is a plain `main` (`harness = false`). It is not in the bench list documentation.
8. `column_count` (API): a depth-first walk that a horizontal imprint edge on a linking face could inflate. Not seen on any measured deck.
9. **Quiet-machine speed series**: the plan time against threads (1, 2, 4, 8) and the wiring on/off comparison need a quiet machine. The figures above were taken at load 30 to 400.
10. **IIA refusal code** (IIA limit): `Infeasible` has no code field, so `mesh.iia_node_budget` is a prefix of the reason text. A typed code needs a change in sm-scheme-api (`Infeasible`) and sm-mesher.
11. **Exit row W1 was never seen firing through the CLI.** The probes saw only an empty `delta.diagnostics` on `mesh.auto`. It is backed up by W2: a fallback volume would give non-wedge cells.
