#!/bin/bash
# W6-11 LAYERS: the geom.planar findings of the mini BEAVRS mesh per owner volume, option off against on
# (cloud, profiles smart-mesh and gate), from the checkout root. Writes $JOB_OUT/summary.txt and planar.log.
set -u
OUT=${JOB_OUT:-/tmp/w611-planar}; mkdir -p "$OUT"
cp docs/design/w6/layers/planar.rs crates/sm-mesher/tests/it/w611planar.rs
echo 'mod w611planar;' >> crates/sm-mesher/tests/it/main.rs
cargo test -p sm-mesher --test it w611planar -- --ignored --nocapture > "$OUT/planar.log" 2>&1
echo "exit $?" >> "$OUT/summary.txt"
grep '^PLANAR|' "$OUT/planar.log" | cut -c1-600 >> "$OUT/summary.txt"
tail -5 "$OUT/planar.log" >> "$OUT/summary.txt"
grep '^PERFACE|' "$OUT/planar.log" > "$OUT/perface.txt"
grep -E "^PERFACE\|[a-z]+\|(found on both|ratio of the found|columns:|(off|on) found by)" "$OUT/planar.log" >> "$OUT/summary.txt"
