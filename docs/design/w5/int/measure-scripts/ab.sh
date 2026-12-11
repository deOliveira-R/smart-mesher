#!/bin/zsh
# Alternating A/B timing of `smesh --memory run tools/w4_poly.smesh` for two prebuilt binaries
# (673fd1b and the W5 base, same test-profile flags), to cancel machine load drift.
# Usage: ab.sh <bin673> <binw5> <w4_poly.smesh> <deck dir> <scratch> [reps]
B673="$1"; BW5="$2"; SCRIPT="$3"; DECK="$4"; S="$5"; N="${6:-5}"
for i in $(seq 1 $N); do
  for pair in "673:$B673" "w5:$BW5"; do
    L="${pair%%:*}"; BIN="${pair#*:}"
    D="$S/w5int-measure-ab-$L"
    rm -rf "$D"; mkdir -p "$D"
    cp "$DECK/geometry.xml" "$DECK/materials.xml" "$D/"
    ( cd "$D" && /usr/bin/time -p "$BIN" --memory run "$SCRIPT" --author it --fixed-time 2026-10-30T00:00:00Z > out.txt 2> err.txt )
    echo "rep$i $L $(grep -E '^(real|user|sys)' "$D/err.txt" | tr '\n' ' ') $(grep -E '^h_mesh ' "$D/out.txt" | cut -c1-24)"
    rm -rf "$D"
  done
done
