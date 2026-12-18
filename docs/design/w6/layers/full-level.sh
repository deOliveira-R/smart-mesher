#!/bin/bash
# W6-11 LAYERS: the full BEAVRS deck on the wedge route with level layers off or on (W611_LEVEL=on|off), cloud (profiles smart-mesh and gate,
# c3-standard-8), from the checkout root. Writes $JOB_OUT/summary.txt, full.log, err.txt.
set -u
OUT=${JOB_OUT:-/tmp/w611-full}; mkdir -p "$OUT"
ROOT=$(pwd); D=$ROOT/docs/design/w6/layers; P=$ROOT/docs/design/w6/profile-beavrs
{ date; nproc; grep -m1 'model name' /proc/cpuinfo; free -g | head -2; git -C "$ROOT" log --oneline -1 2> /dev/null; } >> "$OUT/summary.txt" 2>&1
cp "$D/full-level.rs" crates/sm-mesher/tests/it/w611full.rs
grep -q 'mod w611full;' crates/sm-mesher/tests/it/main.rs || echo 'mod w611full;' >> crates/sm-mesher/tests/it/main.rs
python3 "$P/mk.py" --size thick:0.25:0.00035:0.65 --hz 10 --strategy prism --budget 100000000 --post none | tail -n +4 > "$OUT/script.smesh"
cargo test --release -p sm-mesher --test it --no-run > "$OUT/build.log" 2>&1 || { echo "build failed" | tee -a "$OUT/summary.txt"; tail -30 "$OUT/build.log"; exit 1; }
BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
echo "binary $BIN" >> "$OUT/summary.txt"
W611_DECK="$SM_REFCORPUS_DIR/beavrs-assembly" W611_SCRIPT="$OUT/script.smesh" SM_MESHER_TIMERS=1 SM_IIA_STEPS=1 \
  /usr/bin/time -v timeout -s TERM "${FULLCAP:-5400}" "$BIN" w611full::w611_full_beavrs --ignored --nocapture --test-threads=1 > "$OUT/full.log" 2> "$OUT/err.txt"
echo "exit $?" >> "$OUT/summary.txt"
grep '^W611|' "$OUT/full.log" | cut -c1-400 >> "$OUT/summary.txt"
grep -E 'Elapsed|User time|System time|Maximum resident|Percent of CPU' "$OUT/err.txt" >> "$OUT/summary.txt"
grep -E '^iia:' "$OUT/err.txt" | head -20 >> "$OUT/summary.txt"
grep -vE '^iia:' "$OUT/err.txt" | head -200 | cut -c1-300 > "$OUT/err-head.txt"
true
