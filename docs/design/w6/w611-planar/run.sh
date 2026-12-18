#!/bin/bash
# W6-11 PLANAR: the classification harness and the new tests, cloud (profiles smart-mesh and gate),
# from the checkout root. Usage: run.sh mini | full.
#   mini: planar_move tests, then classify on the 3x3 fixture (c3-standard-8 or c3d-standard-8)
#   full: classify on the full BEAVRS deck (c3d-highmem-8, time cap 120, FULLCAP seconds for the run)
# Writes $JOB_OUT/summary.txt, classify.log, tests.log, err.txt.
set -u
MODE=${1:-mini}
OUT=${JOB_OUT:-/tmp/w611}; mkdir -p "$OUT"
ROOT=$(pwd); D=$ROOT/docs/design/w6/w611-planar; P=$ROOT/docs/design/w6/profile-beavrs
{ date; nproc; free -g | head -2; git -C "$ROOT" log --oneline -1 2> /dev/null; } >> "$OUT/summary.txt" 2>&1
cp "$D/classify.rs" crates/sm-mesher/tests/it/w611classify.rs
echo 'mod w611classify;' >> crates/sm-mesher/tests/it/main.rs
cargo test --release -p sm-mesher --test it --no-run > "$OUT/build.log" 2>&1 || { echo "build failed" | tee -a "$OUT/summary.txt"; tail -30 "$OUT/build.log"; exit 1; }
BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
echo "binary $BIN" >> "$OUT/summary.txt"
if [ "$MODE" = mini ]; then
  "$BIN" planar_move:: --nocapture --test-threads=1 > "$OUT/tests.log" 2>&1
  echo "tests exit $?" >> "$OUT/summary.txt"
  grep -E '^(test |mini BEAVRS|nested stack|worst volume)' "$OUT/tests.log" >> "$OUT/summary.txt"
  SM_MESHER_TIMERS=1 "$BIN" w611classify::w611_classify --ignored --nocapture --test-threads=1 > "$OUT/classify.log" 2> "$OUT/err.txt"
  echo "classify exit $?" >> "$OUT/summary.txt"
else
  python3 "$P/mk.py" --size thick:0.25:0.00035:0.65 --hz 10 --strategy prism --budget 100000000 --post none | tail -n +4 > "$OUT/script.smesh"
  W611_DECK="$SM_REFCORPUS_DIR/beavrs-assembly" W611_SCRIPT="$OUT/script.smesh" SM_IIA_STEPS=1 \
    /usr/bin/time -v timeout -s TERM "${FULLCAP:-6000}" "$BIN" w611classify::w611_classify --ignored --nocapture --test-threads=1 > "$OUT/classify.log" 2> "$OUT/err.txt"
  echo "classify exit $?" >> "$OUT/summary.txt"
  grep -E 'Elapsed|Maximum resident' "$OUT/err.txt" >> "$OUT/summary.txt"
fi
grep -E '^W611\|(stage|count|owners|volume|hist|kind|cad|flipped|geometry_hash)' "$OUT/classify.log" >> "$OUT/summary.txt"
grep -E '^W611\|owner' "$OUT/classify.log" | head -90 >> "$OUT/summary.txt"
grep -vE '^iia:' "$OUT/err.txt" | head -100 | cut -c1-300 > "$OUT/err-head.txt"
true
