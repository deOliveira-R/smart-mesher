#!/bin/zsh
# Times the milestone scripts that did not change between 673fd1b and the W5 base, through the
# built `smesh` binary (target/debug/smesh, test profile). Usage: timecli.sh <worktree> <label> <scratch>
# Two runs each; prints wall, user and sys seconds (macOS /usr/bin/time -p).
cd "$1" || exit 1
L="$2"; S="$3"
BIN="$PWD/target/debug/smesh"
for s in w4_poly w4_pin_ogrid w4_pin_enclosed_hex; do
  for i in 1 2; do
    D="$S/w5int-measure-cli-$L-$s-$i"
    rm -rf "$D"; mkdir -p "$D"
    cp crates/sm-csgio/tests/fixtures/openmc/pin/geometry.xml crates/sm-csgio/tests/fixtures/openmc/pin/materials.xml "$D/"
    ( cd "$D" && /usr/bin/time -p "$BIN" --memory run "$OLDPWD/tools/$s.smesh" --author it --fixed-time 2026-10-30T00:00:00Z > out.txt 2> err.txt )
    echo "$L $s run$i: $(grep -E '^(real|user|sys)' "$D/err.txt" | tr '\n' ' ')"
    grep -E "^(h_mesh|h_tet|dual) " "$D/out.txt" | tr '\n' ' '; echo
    rm -rf "$D"
  done
done
