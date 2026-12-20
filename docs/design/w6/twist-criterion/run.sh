#!/bin/bash
# W6-12 TWIST, part B: measure the twist angle and the Jacobian, cloud (profiles smart-mesh and gate), from the
# checkout root. Usage:
#   run.sh mini     twist.rs on the 3x3 fixture, before and after mesh.preserve_volume (c3d-standard-8)
#   run.sh full     the same on the full BEAVRS deck (c3d-highmem-8, time cap 120, FULLCAP seconds for the run)
#   run.sh layers   the same as mini with level layers on (W612_LEVEL=1): only on the scratch tree that merges archive/w611-layers
#   run.sh fulllayers  the same as full with level layers on (W612_LEVEL=1, the layers line is put before the deck script): same scratch tree
#   run.sh option1  the W6-11 shift prototype (variants base, spread, spread_free: Option 1, the even spread) with
#                   the measure added through shift-twist.patch (c3d-standard-8)
# The same script runs on the scratch branch that merges archive/w611-layers (level layers on): mode `mini`.
# Writes $JOB_OUT/summary.txt, <mode>.log, err-<mode>.txt. The harness files are copied into the test tree, not committed there.
set -u
MODE=${1:-mini}
OUT=${JOB_OUT:-/tmp/w612}; mkdir -p "$OUT"
ROOT=$(pwd); D=$ROOT/docs/design/w6/twist-criterion; P=$ROOT/docs/design/w6/profile-beavrs
{ date; nproc; free -g | head -2; git -C "$ROOT" log --oneline -1 2> /dev/null; echo "mode $MODE"; } >> "$OUT/summary.txt" 2>&1
cp "$D/twist.rs" crates/sm-mesher/tests/it/w612twist.rs
echo 'mod w612twist;' >> crates/sm-mesher/tests/it/main.rs
if [ "$MODE" = option1 ]; then
  cp "$ROOT/docs/design/w6/shift-planarity/shift.rs" crates/sm-mesher/tests/it/w611shift.rs
  patch crates/sm-mesher/tests/it/w611shift.rs "$D/shift-twist.patch" >> "$OUT/summary.txt" 2>&1 || { echo "patch failed" | tee -a "$OUT/summary.txt"; exit 1; }
  echo 'mod w611shift;' >> crates/sm-mesher/tests/it/main.rs
fi
cargo test --release -p sm-mesher --test it --no-run > "$OUT/build.log" 2>&1 || { echo "build failed" | tee -a "$OUT/summary.txt"; tail -40 "$OUT/build.log"; exit 1; }
BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
echo "binary $BIN" >> "$OUT/summary.txt"
"$BIN" w612twist::model_tests --nocapture --test-threads=1 > "$OUT/model-tests.log" 2>&1
echo "model tests exit $?" >> "$OUT/summary.txt"
grep -E '^test |test result' "$OUT/model-tests.log" >> "$OUT/summary.txt"
case "$MODE" in
  mini)
    "$BIN" w612twist::w612_twist --ignored --nocapture --test-threads=1 > "$OUT/mini.log" 2> "$OUT/err-mini.txt"
    echo "mini exit $?" >> "$OUT/summary.txt" ;;
  layers)
    W612_LEVEL=1 "$BIN" w612twist::w612_twist --ignored --nocapture --test-threads=1 > "$OUT/layers.log" 2> "$OUT/err-layers.txt"
    echo "layers exit $?" >> "$OUT/summary.txt" ;;
  full|fulllayers)
    [ "$MODE" = fulllayers ] && export W612_LEVEL=1
    python3 "$P/mk.py" --size thick:0.25:0.00035:0.65 --hz 10 --strategy prism --budget 100000000 --post none | tail -n +4 > "$OUT/script.smesh"
    W612_DECK="$SM_REFCORPUS_DIR/beavrs-assembly" W612_SCRIPT="$OUT/script.smesh" SM_IIA_STEPS=1 \
      /usr/bin/time -v timeout -s TERM "${FULLCAP:-6000}" "$BIN" w612twist::w612_twist --ignored --nocapture --test-threads=1 > "$OUT/$MODE.log" 2> "$OUT/err-$MODE.txt"
    echo "$MODE exit $?" >> "$OUT/summary.txt"
    grep -E 'Elapsed|Maximum resident' "$OUT/err-$MODE.txt" >> "$OUT/summary.txt" ;;
  option1)
    SHIFT_VARIANTS=base,spread,spread_free "$BIN" w611shift::w611_shift --ignored --nocapture --test-threads=1 > "$OUT/option1.log" 2> "$OUT/err-option1.txt"
    echo "option1 exit $?" >> "$OUT/summary.txt" ;;
esac
grep -E '^(W612|SHIFT\|(base|spread|spread_free)|SHIFT\|eval)' "$OUT/$MODE.log" >> "$OUT/summary.txt"
grep -vE '^iia:' "$OUT/err-$MODE.txt" | head -60 | cut -c1-300 > "$OUT/err-head-$MODE.txt"
true
