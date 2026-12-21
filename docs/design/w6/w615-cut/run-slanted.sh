#!/bin/bash
# W6-15 PROTOB (1): the slanted block cut for tracking, uncut vs cut vs control, cloud (profiles smart-mesh and gate), from the
# checkout root:
#   job submit --profile smart-mesh --profile gate --backend gce --machine c3d-standard-8 --retry --time-cap 60 \
#     --worktree . --name w615-protob-slanted -- 'bash docs/design/w6/w615-cut/run-slanted.sh'
# Copies cut.rs and slanted.rs into the sm-rt test tree IN THE CLOUD CHECKOUT ONLY (nothing is committed).
set -u
OUT=${JOB_OUT:-/tmp/w615s}; mkdir -p "$OUT"
D=$(pwd)/docs/design/w6/w615-cut
{ date; nproc; git log --oneline -1; } >> "$OUT/summary.txt" 2>&1
cp "$D/cut.rs" crates/sm-rt/tests/it/w615cut.rs
cp "$D/slanted.rs" crates/sm-rt/tests/it/w615slanted.rs
cp "$D/gfam.rs" crates/sm-rt/tests/it/w615gfam.rs
printf 'mod w615cut;\nmod w615slanted;\nmod w615gfam;\n' >> crates/sm-rt/tests/it/main.rs
cargo test --release -p sm-rt --test it w615 -- --nocapture --test-threads=1 > "$OUT/slanted.log" 2>&1
echo "slanted exit $?" >> "$OUT/summary.txt"
grep -E 'test result|panicked|^test ' "$OUT/slanted.log" >> "$OUT/summary.txt"
grep -E '^W615\|' "$OUT/slanted.log" > "$OUT/rows.txt"
grep -E '^W615\|(cut|lines\|[^|]*\|[^|]*\|ALL|first|hard far)' "$OUT/rows.txt" >> "$OUT/summary.txt"
true
