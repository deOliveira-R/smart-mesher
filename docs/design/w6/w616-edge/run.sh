#!/bin/bash
# W6-16 EDGE: every number of w616-edge.md in one command, in the cloud, from the checkout root:
#   job submit --profile smart-mesh --profile gate --backend gce --machine c3d-standard-8 --retry --time-cap 240 \
#     --worktree . --name w616-edge-all -- 'bash docs/design/w6/w616-edge/run.sh'
# Copies the harness of ../w615-cut and this folder's Rust files into the sm-rt test tree IN THE CLOUD CHECKOUT ONLY.
# The acceptance tests (accept.rs) are expected to FAIL today (red gate); their exit is reported, not hidden.
set -u
OUT=${JOB_OUT:-/tmp/w616-out}; mkdir -p "$OUT/dump"
D=$(pwd)/docs/design/w6
{ date; nproc; git log --oneline -1; } >> "$OUT/summary.txt" 2>&1
cp "$D/w615-cut/cut.rs" crates/sm-rt/tests/it/w615cut.rs
cp "$D/w615-cut/slanted.rs" crates/sm-rt/tests/it/w615slanted.rs
cp "$D/w616-edge/edge.rs" crates/sm-rt/tests/it/w616edge.rs
cp "$D/w616-edge/accept.rs" crates/sm-rt/tests/it/w616accept.rs
printf 'mod w615cut;\nmod w615slanted;\nmod w616edge;\nmod w616accept;\n' >> crates/sm-rt/tests/it/main.rs
export W616_OUT="$OUT/dump"
cargo test --release -p sm-rt --test it w616edge:: -- --nocapture --test-threads=1 > "$OUT/edge.log" 2>&1
echo "edge exit $?" >> "$OUT/summary.txt"
grep -E 'test result|panicked|^test ' "$OUT/edge.log" >> "$OUT/summary.txt"
# some rows share a line with the harness's "test ... " prefix
grep -oE 'W616\|.*' "$OUT/edge.log" > "$OUT/rows.txt"
for s in kuhn near graze graze100 graze20 review aim aimx iso gen nearx own4; do
  case $s in
    graze*) F="$OUT/dump/$s.jsonl";;
    review) F="$OUT/dump/review1.jsonl $OUT/dump/review4.jsonl";;
    aim|aimx|iso|gen|nearx|own4) F=$(ls "$OUT"/dump/$s-*.jsonl);;
    *) F="$OUT/dump/$s-0.jsonl $OUT/dump/$s-0.1.jsonl";;
  esac
  "${PYTHON:-python3}" -B "$D/w616-edge/validate.py" $F >> "$OUT/validate.txt" 2>&1
  echo "validate $s exit $?" >> "$OUT/summary.txt"
  "${PYTHON:-python3}" -B "$D/w616-edge/classify.py" $F > "$OUT/classify-$s.txt" 2>&1
  echo "classify $s exit $?" >> "$OUT/summary.txt"
done
"${PYTHON:-python3}" -B "$D/w616-edge/traces.py" line4409 "$OUT/dump/review1.jsonl" > "$OUT/trace-4409.txt" 2>&1
echo "trace 4409 exit $?" >> "$OUT/summary.txt"
"${PYTHON:-python3}" -B "$D/w616-edge/traces.py" skips "$OUT/dump/kuhn-0.jsonl" > "$OUT/trace-skips.txt" 2>&1
echo "trace skips exit $?" >> "$OUT/summary.txt"
"${PYTHON:-python3}" -B "$D/w616-edge/probe.py" b7 "$OUT/dump/kuhn-0.1.jsonl" > "$OUT/probe-b7.txt" 2>&1
echo "probe b7 exit $?" >> "$OUT/summary.txt"
"${PYTHON:-python3}" -B "$D/w616-edge/traces.py" repro "$OUT/dump/graze.jsonl" > "$OUT/trace-repro.txt" 2>&1
echo "trace repro exit $?" >> "$OUT/summary.txt"
"${PYTHON:-python3}" -B "$D/w616-edge/traces.py" starts "$OUT/rows.txt" "$OUT/dump" > "$OUT/trace-starts.txt" 2>&1
echo "trace starts exit $?" >> "$OUT/summary.txt"
cat "$OUT/trace-repro.txt" "$OUT/trace-starts.txt" >> "$OUT/summary.txt"
cargo test --release -p sm-rt --test it w616accept:: -- --include-ignored --test-threads=1 > "$OUT/accept.log" 2>&1
echo "accept exit $? (red today is expected)" >> "$OUT/summary.txt"
grep -E 'test result|panicked|of .* failed|^test ' "$OUT/accept.log" | cut -c1-600 >> "$OUT/summary.txt"
cat "$OUT/validate.txt" >> "$OUT/summary.txt"
# the dumps are large and rebuilt by this script
rm -rf "$OUT/dump"
cat "$OUT/rows.txt" >> "$OUT/summary.txt"
true
