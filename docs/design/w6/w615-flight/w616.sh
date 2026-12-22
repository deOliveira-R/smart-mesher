#!/bin/sh
# W6-16 BOUND: every table of docs/design/w6/w616-bound.md in one command.  sh w616.sh <outdir> [jobs] [quick]
# Files: audit.txt, gate.txt, bound.md, bound-quick.md, run-quick.md, run-full.md (without "quick").
cd "$(dirname "$0")" || exit 1
out=$1
jobs=${2:-8}
mkdir -p "$out"
python3 audit1728.py today flight2 flight2x_w615 flight2x > "$out/audit.txt"
for r in today flight2x_w615 flight2x; do
  for inset in 0 1e-12; do
    python3 ../w615-proto/gate_model.py $r $inset
  done
done > "$out/gate.txt"
python3 bound.py --quick --jobs "$jobs" > "$out/bound-quick.md" 2>/dev/null
python3 run.py --quick --jobs "$jobs" > "$out/run-quick.md" 2>/dev/null
if [ "$3" != quick ]; then
  python3 bound.py --jobs "$jobs" --n 100 > "$out/bound.md" 2>/dev/null
  python3 run.py --jobs "$jobs" --out "$out/run-full.json" > "$out/run-full.md" 2>/dev/null
fi
grep -H "sha256" "$out"/bound*.md
