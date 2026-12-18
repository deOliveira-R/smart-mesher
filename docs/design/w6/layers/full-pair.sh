#!/bin/bash
# W6-11 LAYERS: the full deck with the option off, then on, in one job (same machine, one after the other),
# from the checkout root. Writes $JOB_OUT/off/ and $JOB_OUT/on/ (summary.txt, full.log, err.txt) and a joined summary.
set -u
BASE=${JOB_OUT:-/tmp/w611-pair}; mkdir -p "$BASE"
for mode in off on; do
  JOB_OUT="$BASE/$mode" W611_LEVEL=$mode FULLCAP=${FULLCAP:-6000} bash docs/design/w6/layers/full-level.sh
  { echo "== $mode =="; cat "$BASE/$mode/summary.txt"; grep MESHER-TIMER "$BASE/$mode/err.txt" | grep -E "plan|generate|total"; } >> "$BASE/summary.txt"
done
