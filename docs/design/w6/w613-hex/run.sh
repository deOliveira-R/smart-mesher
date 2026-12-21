#!/bin/bash
# W6-13 HEX timing, cloud (profile smart-mesh, c3-standard-8), from the checkout root: builds the hextime harness at
# HEAD and with validate.rs and lib.rs of the base commit a6ed6e07 (copies in this directory; the base is not a ref in the cloud), runs them alternately (3 rounds of 6 inner rounds) and writes $JOB_OUT/summary.txt.
set -u
OUT=${JOB_OUT:-/tmp/w613hex}; mkdir -p "$OUT"
ROOT=$(pwd); BASE=a6ed6e07f0a5490dc395da93c9968e4449400db6
build() { # $1 label
  cp "$ROOT/docs/design/w6/w613-hex/hextime.rs" crates/sm-mesh-api/tests/it/hextime.rs
  grep -q 'mod hextime;' crates/sm-mesh-api/tests/it/main.rs || echo 'mod hextime;' >> crates/sm-mesh-api/tests/it/main.rs
  cargo test --release -p sm-mesh-api --test it --no-run > "$OUT/build-$1.log" 2>&1 || { echo "build $1 failed"; tail -30 "$OUT/build-$1.log"; exit 1; }
  grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build-$1.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1
}
AFTER_BIN=$(build after); cp "$AFTER_BIN" "$OUT/it-after"
cp "$ROOT/docs/design/w6/w613-hex/validate-base.rs" crates/sm-mesh-api/src/validate.rs   # the FOLD commit's copies
cp "$ROOT/docs/design/w6/w613-hex/lib-base.rs" crates/sm-mesh-api/src/lib.rs
grep -v "mod jacobian_hex;" crates/sm-mesh-api/tests/it/main.rs > "$OUT/main.rs" && cp "$OUT/main.rs" crates/sm-mesh-api/tests/it/main.rs   # the new tests need the new API
BEFORE_BIN=$(build before); cp "$BEFORE_BIN" "$OUT/it-before"
for r in 1 2 3; do
  for w in before after; do
    echo "== $w outer $r" >> "$OUT/summary.txt"
    "$OUT/it-$w" hextime --ignored --nocapture --test-threads=1 2>&1 | grep RESULT >> "$OUT/summary.txt"
  done
done
