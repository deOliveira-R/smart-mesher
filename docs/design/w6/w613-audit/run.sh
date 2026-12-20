#!/bin/bash
# W6-13 AUDIT: the tracker on the mini BEAVRS mesh, cloud (profiles smart-mesh and gate), from the checkout root.
#   job submit --profile smart-mesh --profile gate --backend gce --machine c3-standard-8 --retry --time-cap 60 \
#     --worktree . --name w613-audit-mini -- 'bash docs/design/w6/w613-audit/run.sh'
# Copies mini.rs into the sm-mesher test tree and adds sm-rt and sm-rt-api as dev-dependencies of sm-mesher IN THE CLOUD
# CHECKOUT ONLY (nothing is committed). Writes $JOB_OUT/summary.txt (the W613| rows), mini.log, err-mini.txt.
set -u
OUT=${JOB_OUT:-/tmp/w613}; mkdir -p "$OUT"
ROOT=$(pwd); D=$ROOT/docs/design/w6/w613-audit
{ date; nproc; grep -m1 'model name' /proc/cpuinfo; free -g | head -2; git -C "$ROOT" log --oneline -1 2> /dev/null; } >> "$OUT/summary.txt" 2>&1
cp "$D/mini.rs" crates/sm-mesher/tests/it/w613mini.rs
echo 'mod w613mini;' >> crates/sm-mesher/tests/it/main.rs
python3 - <<'PY'
p = "crates/sm-mesher/Cargo.toml"
s = open(p).read()
s = s.replace("[dev-dependencies]\n", "[dev-dependencies]\nsm-rt = { path = \"../sm-rt\" }\nsm-rt-api = { path = \"../sm-rt-api\" }\n", 1)
open(p, "w").write(s)
PY
cargo test --release -p sm-mesher --test it --no-run > "$OUT/build.log" 2>&1 || { echo "build failed" | tee -a "$OUT/summary.txt"; grep -E '^(error|warning: unused)' -A6 "$OUT/build.log" | head -80; exit 1; }
BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
echo "binary $BIN" >> "$OUT/summary.txt"
SM_IIA_STEPS=1 "$BIN" w613mini::w613_audit_mini --ignored --nocapture --test-threads=1 > "$OUT/mini.log" 2> "$OUT/err-mini.txt"
echo "mini exit $?" >> "$OUT/summary.txt"
grep -E '^W613\|' "$OUT/mini.log" >> "$OUT/summary.txt"
grep -E 'test result|panicked|assert' -A3 "$OUT/mini.log" "$OUT/err-mini.txt" | head -40 >> "$OUT/summary.txt"
grep -vE '^iia:' "$OUT/err-mini.txt" | head -60 | cut -c1-300 > "$OUT/err-head-mini.txt"
true
