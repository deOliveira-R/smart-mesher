#!/bin/bash
# W6-13 SPREAD: the even spread of the gradual shift, before and after, cloud (profiles smart-mesh and gate), from the checkout root.
#   run.sh mini   the 3x3 fixture, both variants and W613_ROUNDS (default 5) interleaved timing rounds (c3-standard-8 for timings)
#   run.sh track  the tracker figures on the mini (sm-rt, read only): faces followed through the fan and a seeded ray set, interleaved (c3-standard-8)
#   run.sh full   the full deck, ONE variant per job (W613_VARIANTS, default on): c3d-highmem-8, time cap 120, FULLCAP seconds
# Writes $JOB_OUT/summary.txt, <mode>.log, err-<mode>.txt. Harness files are copied into the test tree, not committed there.
set -u
MODE=${1:-mini}
OUT=${JOB_OUT:-/tmp/w613}; mkdir -p "$OUT"
ROOT=$(pwd); D=$ROOT/docs/design/w6/w613-spread; P=$ROOT/docs/design/w6/profile-beavrs
{ date; nproc; grep -m1 'model name' /proc/cpuinfo; git -C "$ROOT" log --oneline -1 2> /dev/null; echo "mode $MODE"; } >> "$OUT/summary.txt" 2>&1
if [ "$MODE" = track ]; then
  cp "$D/track.rs" crates/sm-cli/tests/it/w613track.rs
  echo 'mod w613track;' >> crates/sm-cli/tests/it/main.rs
  cargo test --release -p sm-cli --test it --no-run > "$OUT/build.log" 2>&1 || { echo "build failed" | tee -a "$OUT/summary.txt"; tail -40 "$OUT/build.log"; exit 1; }
  BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
  echo "binary $BIN" >> "$OUT/summary.txt"
  W613_ROUNDS=${W613_ROUNDS:-5} "$BIN" w613track::w613_track --ignored --nocapture --test-threads=1 > "$OUT/track.log" 2> "$OUT/err-track.txt"
  echo "track exit $?" >> "$OUT/summary.txt"
  grep -E '^W613T' "$OUT/track.log" >> "$OUT/summary.txt"
  exit 0
fi
cp "$ROOT/docs/design/w6/twist-criterion/twist.rs" crates/sm-mesher/tests/it/w612twist.rs
cp "$D/spread.rs" crates/sm-mesher/tests/it/w613spread.rs
printf 'mod w612twist;\nmod w613spread;\n' >> crates/sm-mesher/tests/it/main.rs
cargo test --release -p sm-mesher --test it --no-run > "$OUT/build.log" 2>&1 || { echo "build failed" | tee -a "$OUT/summary.txt"; tail -40 "$OUT/build.log"; exit 1; }
BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
echo "binary $BIN" >> "$OUT/summary.txt"
case "$MODE" in
  mini)
    W613_ROUNDS=${W613_ROUNDS:-5} "$BIN" w613spread::w613_spread --ignored --nocapture --test-threads=1 > "$OUT/mini.log" 2> "$OUT/err-mini.txt"
    echo "mini exit $?" >> "$OUT/summary.txt" ;;
  full)
    python3 "$P/mk.py" --size thick:0.25:0.00035:0.65 --hz 10 --strategy prism --budget 100000000 --post none | tail -n +4 > "$OUT/script.smesh"
    W613_VARIANTS=${W613_VARIANTS:-on} W613_ROUNDS=0 W613_DECK="$SM_REFCORPUS_DIR/beavrs-assembly" W613_SCRIPT="$OUT/script.smesh" SM_IIA_STEPS=1 \
      /usr/bin/time -v timeout -s TERM "${FULLCAP:-6000}" "$BIN" w613spread::w613_spread --ignored --nocapture --test-threads=1 > "$OUT/full.log" 2> "$OUT/err-full.txt"
    echo "full exit $?" >> "$OUT/summary.txt"
    grep -E 'Elapsed|Maximum resident' "$OUT/err-full.txt" >> "$OUT/summary.txt" ;;
esac
grep -E '^(W613|W612\|(on|off)_)' "$OUT/$MODE.log" >> "$OUT/summary.txt"
grep -vE '^iia:' "$OUT/err-$MODE.txt" | head -60 | cut -c1-300 > "$OUT/err-head-$MODE.txt"
true
