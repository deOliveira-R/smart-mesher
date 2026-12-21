#!/bin/bash
# W6-13 AUDIT: run the grazing acceptance check (crates/sm-rt/tests/it/graze_accept.rs, ignored red gate F27, run with --ignored) and the probe (graze.rs), cloud,
# from the checkout root (profiles smart-mesh and gate). Copies graze.rs into the sm-rt test tree IN THE CLOUD CHECKOUT ONLY.
set -u
OUT=${JOB_OUT:-/tmp/w613g}; mkdir -p "$OUT"
D=$(pwd)/docs/design/w6/w613-audit
cp "$D/graze.rs" crates/sm-rt/tests/it/w613graze.rs
printf 'mod w613graze;\n' >> crates/sm-rt/tests/it/main.rs
cargo test --release -p sm-rt --test it -- --ignored graze_accept:: > "$OUT/accept.log" 2>&1
echo "accept exit $?" >> "$OUT/summary.txt"
grep -E 'test result|panicked|grazing cases' "$OUT/accept.log" | head -10 >> "$OUT/summary.txt"
cargo test --release -p sm-rt --test it w613graze:: -- --nocapture > "$OUT/probe.log" 2>&1
grep -E '^SUMMARY|test result' "$OUT/probe.log" >> "$OUT/summary.txt"
true
