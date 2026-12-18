#!/bin/bash
# W6-11 LDESIGN (b): count the closure of layer marks on the mini fixture, then on the full deck
# (cloud, profiles smart-mesh and gate, c3d-highmem-8 for the full deck), from the checkout root.
# Usage: closure.sh [mini|full|both]; default both. Writes $JOB_OUT/summary.txt, mini.log, full.log, *.csv.
set -u
OUT=${JOB_OUT:-/tmp/w611-closure}; mkdir -p "$OUT"
WHICH=${1:-both}
ROOT=$(pwd); P=$ROOT/docs/design/w6/profile-beavrs
cp docs/design/w6/layers/closure.rs crates/sm-mesher/tests/it/w611closure.rs
echo 'mod w611closure;' >> crates/sm-mesher/tests/it/main.rs
python3 "$P/mk.py" --size thick:0.25:0.00035:0.65 --hz 10 --strategy prism --budget 100000000 --post none | tail -n +4 > "$OUT/script.smesh"
cargo test --release -p sm-mesher --test it --no-run > "$OUT/build.log" 2>&1 || { echo "build failed" | tee -a "$OUT/summary.txt"; tail -30 "$OUT/build.log"; exit 1; }
BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
echo "binary $BIN" >> "$OUT/summary.txt"
run() { # name deck
  W611_DECK="$2" W611_SCRIPT="$OUT/script.smesh" LD_CSV="$OUT/$1.csv" LD_EXPORT="$OUT/levels-$1.json" SM_IIA_STEPS=1 LD_FIX="${LD_FIX:-AB}" /usr/bin/time -v "$BIN" w611closure::w611_closure --ignored --nocapture --test-threads=1 > "$OUT/$1.log" 2> "$OUT/$1.err"
  echo "$1 exit $?" >> "$OUT/summary.txt"
  grep '^LDESIGN|' "$OUT/$1.log" | cut -c1-600 >> "$OUT/summary.txt"
  grep -E 'Elapsed|Maximum resident' "$OUT/$1.err" >> "$OUT/summary.txt"
  # steps of the interval searches per phase (the LDMARK lines are written by the test)
  awk '/^LDMARK/ {ph=$2" "$3; next} /^iia:/ {n[ph]++; for(i=1;i<=NF;i++) if($i=="steps") s[ph]+=$(i-1); if (NF>0) {m=0; for(i=1;i<=NF;i++) if($i=="steps") m=$(i-1); if (m>mx[ph]) mx[ph]=m}} END {for (p in n) print "STEPS|" p "|searches " n[p] "|total steps " s[p] "|largest search " mx[p]}' "$OUT/$1.err" >> "$OUT/summary.txt"
}
[ "$WHICH" != full ] && run mini "$ROOT/crates/sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3"
[ "$WHICH" != mini ] && run full "$SM_REFCORPUS_DIR/beavrs-assembly"
true
