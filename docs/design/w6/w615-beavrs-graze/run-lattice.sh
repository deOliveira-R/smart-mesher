#!/bin/bash
# W6-16 LATT, cloud (profiles smart-mesh and gate), from the checkout root. W616_MODE=survey or run, W616_SETS=a,b,c,d:
#   job submit --profile smart-mesh --profile gate --backend gce --machine c3d-standard-8 --retry --time-cap 150 \
#     --worktree . --name w616-latt-survey -- 'W616_MODE=survey bash docs/design/w6/w615-beavrs-graze/run-lattice.sh'
# Appends lattice.rs to a copy of beavrs_graze.rs in the sm-mesher test tree and adds sm-rt, sm-rt-api as dev-dependencies of
# sm-mesher IN THE CLOUD CHECKOUT ONLY (nothing is committed). Writes $JOB_OUT/summary.txt (the W616| rows) and run.log.
set -u
OUT=${JOB_OUT:?}; mkdir -p "$OUT"
D=$(pwd)/docs/design/w6/w615-beavrs-graze
{ date; nproc; grep -m1 'model name' /proc/cpuinfo; git log --oneline -1; echo "mode ${W616_MODE:-survey} sets ${W616_SETS:-all}"; } >> "$OUT/summary.txt" 2>&1
cat "$D/beavrs_graze.rs" "$D/lattice.rs" > crates/sm-mesher/tests/it/w615graze.rs
echo 'mod w615graze;' >> crates/sm-mesher/tests/it/main.rs
python3 - <<'PY'
p = "crates/sm-mesher/Cargo.toml"
s = open(p).read()
s = s.replace("[dev-dependencies]\n", "[dev-dependencies]\nsm-rt = { path = \"../sm-rt\" }\nsm-rt-api = { path = \"../sm-rt-api\" }\n", 1)
open(p, "w").write(s)
PY
cargo test --release -p sm-mesher --test it --no-run > "$OUT/build.log" 2>&1 || { echo "build failed" | tee -a "$OUT/summary.txt"; grep -E '^error' -A12 "$OUT/build.log" | head -150 >> "$OUT/summary.txt"; exit 1; }
BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
SM_IIA_STEPS=1 "$BIN" w615graze::lattice::w616_lattice --exact --ignored --nocapture --test-threads=1 > "$OUT/run.log" 2> "$OUT/err.txt"
rc=$?
echo "run exit $rc" >> "$OUT/summary.txt"
grep -E '^W61[56]\|' "$OUT/run.log" >> "$OUT/summary.txt"
grep -E 'test result|panicked' -A3 "$OUT/run.log" "$OUT/err.txt" | head -40 >> "$OUT/summary.txt"
exit "$rc"
