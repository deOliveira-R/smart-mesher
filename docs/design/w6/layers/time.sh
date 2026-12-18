#!/bin/bash
# W6-11 LAYERS: plan and generate seconds of the mini fixture, option off against on, interleaved, 3 rounds, one
# machine (c3-standard-8, 8 threads on 4 cores). Writes $JOB_OUT/summary.txt: one row per run.
set -u
OUT=${JOB_OUT:-/tmp/w611-time}; mkdir -p "$OUT"
cp docs/design/w6/layers/time.rs crates/sm-mesher/tests/it/w611time.rs
echo 'mod w611time;' >> crates/sm-mesher/tests/it/main.rs
cargo test --release -p sm-mesher --test it --no-run > "$OUT/build.log" 2>&1 || { echo "build failed" | tee -a "$OUT/summary.txt"; tail -30 "$OUT/build.log"; exit 1; }
BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
{ date; nproc; grep -m1 'model name' /proc/cpuinfo; } >> "$OUT/summary.txt"
for round in 1 2 3; do
  for mode in off on; do
    W611_LEVEL=$mode SM_MESHER_TIMERS=1 SM_IIA_STEPS=1 /usr/bin/time -v "$BIN" w611time::w611_time --ignored --nocapture --test-threads=1 > "$OUT/$mode-$round.log" 2> "$OUT/$mode-$round.err"
    P=$(grep 'mesh.run plan' "$OUT/$mode-$round.err" | awk '{print $NF}' | head -1)
    G=$(grep 'mesh.run generate' "$OUT/$mode-$round.err" | awk '{print $NF}' | head -1)
    A=$(grep 'mesh.auto total' "$OUT/$mode-$round.err" | awk '{print $NF}' | head -1)
    M=$(grep 'Maximum resident' "$OUT/$mode-$round.err" | awk '{print $NF}')
    S=$(grep -E '^iia:' "$OUT/$mode-$round.err" | awk '{for(i=1;i<=NF;i++) if($i=="steps") s+=$(i-1)} END {print s+0}')
    N=$(grep -cE '^iia:' "$OUT/$mode-$round.err")
    echo "round $round $mode run_plan_s $P run_generate_s $G auto_total_s $A peak_kb $M iia_steps $S searches $N $(grep '^TIME' "$OUT/$mode-$round.log" | cut -c1-100)" >> "$OUT/summary.txt"
  done
done
