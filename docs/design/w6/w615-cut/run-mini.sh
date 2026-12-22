#!/bin/bash
# W6-15 PROTOB (2): the mini BEAVRS mesh cut for tracking, correctness and cost, cloud, c3-standard-8 (the timings need it):
#   job submit --profile smart-mesh --profile gate --backend gce --machine c3-standard-8 --retry --time-cap 90 \
#     --worktree . --name w615-protob-mini -- 'bash docs/design/w6/w615-cut/run-mini.sh'
# Copies cut.rs and mini.rs into the sm-mesher test tree and adds sm-rt and sm-rt-api as dev-dependencies of sm-mesher IN THE
# CLOUD CHECKOUT ONLY (nothing is committed), like w613-audit/run.sh.
set -u
OUT=${JOB_OUT:-/tmp/w615m}; mkdir -p "$OUT"
ROOT=$(pwd); D=$ROOT/docs/design/w6/w615-cut
{ date; nproc; grep -m1 'model name' /proc/cpuinfo; free -g | head -2; git -C "$ROOT" log --oneline -1 2> /dev/null; } >> "$OUT/summary.txt" 2>&1
cp "$D/cut.rs" crates/sm-mesher/tests/it/w615cut.rs
cp "$D/mini.rs" crates/sm-mesher/tests/it/w615mini.rs
printf 'mod w615cut;\nmod w615mini;\n' >> crates/sm-mesher/tests/it/main.rs
python3 - <<'PY'
p = "crates/sm-mesher/Cargo.toml"
s = open(p).read()
s = s.replace("[dev-dependencies]\n", "[dev-dependencies]\nsm-rt = { path = \"../sm-rt\" }\nsm-rt-api = { path = \"../sm-rt-api\" }\n", 1)
open(p, "w").write(s)
PY
cargo test --release -p sm-mesher --test it --no-run > "$OUT/build.log" 2>&1 || { echo "build failed" | tee -a "$OUT/summary.txt"; grep -E '^(error|warning: unused)' -A6 "$OUT/build.log" | head -80; exit 1; }
BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
echo "binary $BIN" >> "$OUT/summary.txt"
SM_IIA_STEPS=1 "$BIN" w615mini::w615_mini_cut --ignored --nocapture --test-threads=1 > "$OUT/mini.log" 2> "$OUT/err-mini.txt"
echo "mini exit $?" >> "$OUT/summary.txt"
grep -E '^W615\|' "$OUT/mini.log" > "$OUT/rows.txt"
cat "$OUT/rows.txt" >> "$OUT/summary.txt"
grep -E 'test result|panicked|assert' -A3 "$OUT/mini.log" "$OUT/err-mini.txt" | head -40 >> "$OUT/summary.txt"
true
