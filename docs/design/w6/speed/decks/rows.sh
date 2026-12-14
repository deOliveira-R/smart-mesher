#!/bin/sh
# Per-row cost of the intake table: one row per run, one job, CPU from /usr/bin/time -l.
# usage: rows.sh <test-binary> <out.tsv> <scratch-dir> [threads]
BIN=$1; OUT=$2; T=$3; export RAYON_NUM_THREADS=${4:-1}
export SM_REFCORPUS_DIR=${SM_REFCORPUS_DIR:-$HOME/.cache/smart-mesh/refcorpus} SM_INTAKE_JOBS=1
cd "$(dirname "$0")/../../../../.."
mkdir -p "$T"
: > "$OUT"
for id in $(python3 -c 'import json;print("\n".join(r["id"] for r in json.load(open("tools/intake/manifest.json"))["rows"]))'); do
  SM_INTAKE_ONLY=$id /usr/bin/time -l "$BIN" intake_table --exact --nocapture >"$T/o" 2>"$T/e"
  tm=$(grep -E ' real ' "$T/e" | awk '{print $1, $3, $5}')
  row=$(grep -F "$id " "$T/o" | grep -E '\[[0-9.]+\]$' | head -1 | sed 's/  */ /g')
  printf '%s\t%s\t%s\n' "$id" "$tm" "$row" >> "$OUT"
done
