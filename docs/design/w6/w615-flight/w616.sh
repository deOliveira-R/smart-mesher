#!/bin/sh
# W6-16 BOUND: every table of docs/design/w6/w616-bound.md in one command.   sh w616.sh <outdir> [jobs] [part]
# part: quick (a few minutes on a laptop, every kind), main, control, or nothing (= main + control; hours on a laptop).
cd "$(dirname "$0")" || exit 1
out=$1
jobs=${2:-8}
part=${3:-all}
mkdir -p "$out"
W="--rules today,flight2x,flight2x_forced" # the warp-0 control: flight2x IS today there; _forced runs the rule anyway
if [ "$part" = quick ] || [ "$part" = main ] || [ "$part" = all ]; then
  python3 audit1728.py today flight2 flight2x_w615 flight2x > "$out/audit.txt"
  for r in today flight2x_w615 flight2x; do
    for inset in 0 1e-12; do python3 ../w615-proto/gate_model.py $r $inset; done
  done > "$out/gate.txt"
  python3 bound.py --quick --jobs "$jobs" > "$out/bound-quick.md" 2>/dev/null
  python3 run.py --quick --jobs "$jobs" > "$out/run-quick.md" 2>/dev/null
  python3 run.py --quick --libm --jobs "$jobs" > "$out/run-quick-libm.md" 2>/dev/null
  python3 run.py --quick --warps 0 $W --jobs "$jobs" > "$out/run-quick-warp0.md" 2>/dev/null
  python3 bound.py --quick --warps 0 $W --jobs "$jobs" > "$out/bound-quick-warp0.md" 2>/dev/null
fi
if [ "$part" = main ] || [ "$part" = all ]; then
  python3 bound.py --jobs "$jobs" --n 100 > "$out/bound.md" 2>/dev/null
  python3 mirrordiag.py --jobs "$jobs" > "$out/mirrordiag.md" 2>/dev/null
  python3 mirror0.py --jobs "$jobs" > "$out/mirror0.md" 2>/dev/null
  python3 extra.py --jobs "$jobs" > "$out/extra.md" 2>/dev/null
  python3 run.py --jobs "$jobs" --out "$out/run-full.json" > "$out/run-full.md" 2>/dev/null
fi
if [ "$part" = control ] || [ "$part" = all ]; then
  python3 run.py --libm --jobs "$jobs" --out "$out/run-full-libm.json" > "$out/run-full-libm.md" 2>/dev/null
  python3 run.py --warps 0 --seeds 1 $W --jobs "$jobs" > "$out/run-warp0.md" 2>/dev/null
  python3 bound.py --warps 0 --seeds 1 --n 40 $W --jobs "$jobs" > "$out/bound-warp0.md" 2>/dev/null
fi
grep -H "sha256" "$out"/*.md
