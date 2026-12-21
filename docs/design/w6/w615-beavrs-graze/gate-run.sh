#!/bin/bash
# W6-15 GATE item 1, cloud (profiles smart-mesh and gate), from the checkout root: the red gate graze_accept in the debug and
# the release profile, and the ordinary run (must skip it). Writes $JOB_OUT/summary.txt.
set -u
OUT=${JOB_OUT:-/tmp/w615g}; mkdir -p "$OUT"
T=graze_accept::rays_grazing_the_centre_of_a_warped_face_are_not_lost
export CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only CARGO_INCREMENTAL=0
run() { # name, cargo args...
    local n=$1; shift
    local s=$SECONDS
    "$@" > "$OUT/$n.log" 2>&1
    echo "$n exit $? in $((SECONDS - s)) s" >> "$OUT/summary.txt"
    grep -E 'test result|panicked|grazing cases failed|ignored|Compiling sm-rt |error(\[|:)' "$OUT/$n.log" | cut -c1-600 | head -12 >> "$OUT/summary.txt"
}
run ordinary cargo test -p sm-rt --test it -- graze_accept
run debug-build cargo test -p sm-rt --test it --no-run
run debug-gate cargo test -p sm-rt --test it -- --ignored --exact $T --nocapture
run release-gate cargo test --release -p sm-rt --test it -- --ignored --exact $T --nocapture
true
