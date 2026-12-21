#!/bin/bash
# W6-15 GATE item 2, cloud (profiles smart-mesh and gate), from the checkout root. W615_MODE=graze or ordinary:
#   job submit --profile smart-mesh --profile gate --backend gce --machine c3d-standard-8 --retry --time-cap 120 \
#     --worktree . --name w615-gate-graze -- 'W615_MODE=graze bash docs/design/w6/w615-beavrs-graze/run.sh'
# Copies beavrs_graze.rs into the sm-mesher test tree and adds sm-rt, sm-rt-api as dev-dependencies of sm-mesher IN THE CLOUD
# CHECKOUT ONLY (nothing is committed). Writes $JOB_OUT/summary.txt (the W615| rows) and run.log.
set -u
OUT=${JOB_OUT:-/tmp/w615}; mkdir -p "$OUT"
D=$(pwd)/docs/design/w6/w615-beavrs-graze
{ date; nproc; grep -m1 'model name' /proc/cpuinfo; echo "mode ${W615_MODE:-graze} faces ${W615_FACES:-} rays ${W615_RAYS:-}"; } >> "$OUT/summary.txt" 2>&1
cp "$D/beavrs_graze.rs" crates/sm-mesher/tests/it/w615graze.rs
echo 'mod w615graze;' >> crates/sm-mesher/tests/it/main.rs
python3 - <<'PY'
p = "crates/sm-mesher/Cargo.toml"
s = open(p).read()
s = s.replace("[dev-dependencies]\n", "[dev-dependencies]\nsm-rt = { path = \"../sm-rt\" }\nsm-rt-api = { path = \"../sm-rt-api\" }\n", 1)
open(p, "w").write(s)
PY
cargo test --release -p sm-mesher --test it --no-run > "$OUT/build.log" 2>&1 || { echo "build failed" | tee -a "$OUT/summary.txt"; grep -E '^(error|warning: unused)' -A8 "$OUT/build.log" | head -120 >> "$OUT/summary.txt"; exit 1; }
BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
SM_IIA_STEPS=1 "$BIN" w615graze::w615_beavrs_graze --ignored --nocapture --test-threads=1 > "$OUT/run.log" 2> "$OUT/err.txt"
echo "run exit $?" >> "$OUT/summary.txt"
grep -E '^W615\|' "$OUT/run.log" >> "$OUT/summary.txt"
grep -E 'test result|panicked' -A3 "$OUT/run.log" "$OUT/err.txt" | head -40 >> "$OUT/summary.txt"
true
