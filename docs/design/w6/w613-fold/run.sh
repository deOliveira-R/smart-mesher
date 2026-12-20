#!/bin/bash
# W6-13 FOLD: geom.jacobian on the BEAVRS meshes and the timing of V2, cloud (profiles smart-mesh and gate), from the checkout root.
#   run.sh mini   the 3x3 fixture (c3-standard-8 for the timing: always this CPU)
#   run.sh full   the full deck (c3-highmem-8, the CPU of c3-standard-8, time cap 120, FULLCAP seconds; W613_ROUNDS=2 by default, counted rounds after a warm-up: pass W613_ROUNDS=4 for four)
# Writes $JOB_OUT/summary.txt, <mode>.log, err-<mode>.txt. Harness files are copied into the test tree, not committed there.
set -u
MODE=${1:-mini}
OUT=${JOB_OUT:-/tmp/w613}; mkdir -p "$OUT"
ROOT=$(pwd); D=$ROOT/docs/design/w6/w613-fold; P=$ROOT/docs/design/w6/profile-beavrs
{ date; nproc; grep -m1 'model name' /proc/cpuinfo; git -C "$ROOT" log --oneline -1 2> /dev/null; echo "mode $MODE"; } >> "$OUT/summary.txt" 2>&1
cp "$ROOT/docs/design/w6/twist-criterion/twist.rs" crates/sm-mesher/tests/it/w612twist.rs
cp "$D/fold.rs" crates/sm-mesher/tests/it/w613fold.rs
printf 'mod w612twist;\nmod w613fold;\n' >> crates/sm-mesher/tests/it/main.rs
cargo test --release -p sm-mesher --test it --no-run > "$OUT/build.log" 2>&1 || { echo "build failed" | tee -a "$OUT/summary.txt"; tail -40 "$OUT/build.log"; exit 1; }
BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
echo "binary $BIN" >> "$OUT/summary.txt"
case "$MODE" in
  mini)
    W613_SCRIPT_VALIDATE=1 W613_ROUNDS=${W613_ROUNDS:-5} "$BIN" w613fold::w613_fold --ignored --nocapture --test-threads=1 > "$OUT/mini.log" 2> "$OUT/err-mini.txt"
    echo "mini exit $?" >> "$OUT/summary.txt" ;;
  full)
    python3 "$P/mk.py" --size thick:0.25:0.00035:0.65 --hz 10 --strategy prism --budget 100000000 --post none | tail -n +4 > "$OUT/script.smesh"
    W613_ROUNDS=${W613_ROUNDS:-2} W613_DECK="$SM_REFCORPUS_DIR/beavrs-assembly" W613_SCRIPT="$OUT/script.smesh" SM_IIA_STEPS=1 \
      /usr/bin/time -v timeout -s TERM "${FULLCAP:-6000}" "$BIN" w613fold::w613_fold --ignored --nocapture --test-threads=1 > "$OUT/full.log" 2> "$OUT/err-full.txt"
    echo "full exit $?" >> "$OUT/summary.txt"
    grep -E 'Elapsed|Maximum resident' "$OUT/err-full.txt" >> "$OUT/summary.txt" ;;
esac
grep -E '^W613' "$OUT/$MODE.log" >> "$OUT/summary.txt"
grep -vE '^iia:' "$OUT/err-$MODE.txt" | head -60 | cut -c1-300 > "$OUT/err-head-$MODE.txt"
true
