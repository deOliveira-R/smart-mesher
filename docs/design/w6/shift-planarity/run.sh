#!/bin/bash
# W6-11 SHIFT: the prototype harness on the mini BEAVRS fixture, cloud (profiles smart-mesh and gate), from
# the checkout root. Usage: run.sh [variants]   (default: all; comma list, see shift.rs)
# Writes $JOB_OUT/summary.txt and shift.log.
set -u
OUT=${JOB_OUT:-/tmp/w611shift}; mkdir -p "$OUT"
ROOT=$(pwd); D=$ROOT/docs/design/w6/shift-planarity
{ date; nproc; git -C "$ROOT" log --oneline -1 2> /dev/null; } >> "$OUT/summary.txt" 2>&1
cp "$D/shift.rs" crates/sm-mesher/tests/it/w611shift.rs
echo 'mod w611shift;' >> crates/sm-mesher/tests/it/main.rs
[ -n "${1:-}" ] && export SHIFT_VARIANTS="$1"
cargo test --release -p sm-mesher --test it --no-run > "$OUT/build.log" 2>&1 || { echo "build failed" | tee -a "$OUT/summary.txt"; tail -30 "$OUT/build.log"; exit 1; }
BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
"$BIN" w611shift::w611_shift --ignored --nocapture --test-threads=1 > "$OUT/shift.log" 2> "$OUT/err.txt"
echo "shift exit $?" >> "$OUT/summary.txt"
grep -E '^SHIFT\|' "$OUT/shift.log" >> "$OUT/summary.txt"
tail -20 "$OUT/err.txt" | cut -c1-300 > "$OUT/err-tail.txt"
true
