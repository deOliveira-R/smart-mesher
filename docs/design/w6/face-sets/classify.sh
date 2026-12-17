#!/bin/bash
# W6-10 SET-SWEEP: count the volumes the sweep still refuses on a deck (cloud, profiles smart-mesh and
# gate), from the checkout root. Usage: classify.sh [deck dir]; default is the BEAVRS assembly of the corpus.
set -u
OUT=${JOB_OUT:-/tmp/w610-classify}; mkdir -p "$OUT"
DECK=${1:-$SM_REFCORPUS_DIR/beavrs-assembly}
cp docs/design/w6/face-sets/classify.rs crates/sm-mesher/tests/it/w610classify.rs
echo 'mod w610classify;' >> crates/sm-mesher/tests/it/main.rs
cargo test --release -p sm-mesher --test it w610classify --no-run > "$OUT/build.log" 2>&1 || { echo "build failed" | tee -a "$OUT/summary.txt"; tail -30 "$OUT/build.log"; exit 1; }
BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
W610_DECK="$DECK" "$BIN" w610classify::w610_classify --ignored --nocapture --test-threads=1 > "$OUT/classify.log" 2> "$OUT/err.txt"
echo "exit $?" >> "$OUT/summary.txt"
grep '^W610|total' "$OUT/classify.log" >> "$OUT/summary.txt"
grep '^W610|refused' "$OUT/classify.log" | cut -d'|' -f4 | cut -c1-60 | sort | uniq -c | sort -rn | head >> "$OUT/summary.txt"
true
