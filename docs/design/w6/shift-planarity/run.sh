#!/bin/bash
# W6-11 SHIFT: the prototype harnesses on the mini BEAVRS fixture, cloud (profiles smart-mesh and gate), from
# the checkout root. Usage: run.sh shift [variants]   (comma list, see shift.rs; default: a short list)
#                              run.sh heal            (option 4 on one stack, see heal.rs; env HEAL_*)
# Writes $JOB_OUT/summary.txt and <mode>.log. The harnesses are copied into the test tree and not committed.
set -u
MODE=${1:-shift}
OUT=${JOB_OUT:-/tmp/w611shift}; mkdir -p "$OUT"
ROOT=$(pwd); D=$ROOT/docs/design/w6/shift-planarity
{ date; nproc; git -C "$ROOT" log --oneline -1 2> /dev/null; echo "mode $MODE"; } >> "$OUT/summary.txt" 2>&1
cp "$D/shift.rs" crates/sm-mesher/tests/it/w611shift.rs
cp "$D/heal.rs" crates/sm-mesher/tests/it/w611heal.rs
printf 'mod w611shift;\nmod w611heal;\n' >> crates/sm-mesher/tests/it/main.rs
[ -n "${2:-}" ] && export SHIFT_VARIANTS="$2"
cargo test --release -p sm-mesher --test it --no-run > "$OUT/build.log" 2>&1 || { echo "build failed" | tee -a "$OUT/summary.txt"; tail -30 "$OUT/build.log"; exit 1; }
BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
if [ "$MODE" = heal ]; then T=w611heal::w611_heal; else T=w611shift::w611_shift; fi
"$BIN" "$T" --ignored --nocapture --test-threads=1 > "$OUT/$MODE.log" 2> "$OUT/err-$MODE.txt"
echo "$MODE exit $?" >> "$OUT/summary.txt"
grep -E '^(SHIFT|HEAL)\|' "$OUT/$MODE.log" >> "$OUT/summary.txt"
tail -20 "$OUT/err-$MODE.txt" | cut -c1-300 > "$OUT/err-tail-$MODE.txt"
true
