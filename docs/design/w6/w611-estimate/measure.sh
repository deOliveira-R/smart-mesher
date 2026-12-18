#!/bin/bash
# W6-11 ESTIMATE: estimate against generated per volume and per face, on a deck (cloud, profiles
# smart-mesh and gate), from the checkout root. Usage: measure.sh <mini|17|full>...
# The estimator must carry the trace patch (SM_EST_TRACE rows on stderr): trace.patch.
set -u
OUT=${JOB_OUT:-/tmp/w611-measure}; mkdir -p "$OUT"
ROOT=$(pwd); P=$ROOT/docs/design/w6/profile-beavrs
git apply docs/design/w6/w611-estimate/trace.patch || exit 1
git apply docs/design/w6/w611-estimate/plan_query.patch || exit 1
cp docs/design/w6/w611-estimate/measure.rs crates/sm-mesher/tests/it/w611measure.rs
echo 'mod w611measure;' >> crates/sm-mesher/tests/it/main.rs
cargo test --release -p sm-mesher --test it --no-run > "$OUT/build.log" 2>&1 || { echo "build failed" | tee -a "$OUT/summary.txt"; tail -30 "$OUT/build.log"; exit 1; }
BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
for which in "$@"; do
  case $which in
    mini) DECK=$ROOT/crates/sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3
      python3 "$P/mk.py" --size thick:0.25:0.00035:0.65 --hz 10 --strategy prism --budget 100000000 --post none | tail -n +4 > "$OUT/$which.smesh" ;;
    full) DECK=$SM_REFCORPUS_DIR/beavrs-assembly
      python3 "$P/mk.py" --size thick:0.25:0.00035:0.65 --hz 10 --strategy prism --budget 100000000 --post none | tail -n +4 > "$OUT/$which.smesh" ;;
    17) DECK=$SM_REFCORPUS_DIR/openmc-assembly-17x17
      python3 "$P/mk.py" --exit-script | tail -n +4 | sed '/^let au = /q' > "$OUT/$which.smesh" ;;
  esac
  echo "== $which" >> "$OUT/summary.txt"
  W611_DECK="$DECK" W611_SCRIPT="$OUT/$which.smesh" SM_EST_TRACE=1 \
    /usr/bin/time -v "$BIN" w611measure::w611_measure --ignored --nocapture --test-threads=1 > "$OUT/$which.log" 2> "$OUT/$which.err"
  echo "exit $?" >> "$OUT/summary.txt"
  grep -E '^W611\|(plan|stage|out)' "$OUT/$which.log" | cut -c1-300 >> "$OUT/summary.txt"
  grep -E 'Maximum resident|Elapsed' "$OUT/$which.err" >> "$OUT/summary.txt"
  grep -E '^EST[VFTOCA]\|' "$OUT/$which.err" | gzip > "$OUT/$which.est.gz"
  grep -E '^W611\|(vol|face)\|' "$OUT/$which.log" | gzip > "$OUT/$which.act.gz"
done
true
