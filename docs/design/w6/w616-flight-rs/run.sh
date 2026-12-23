#!/bin/bash
# W6-16 RUST: one stage of w616-flight-rs.md in the cloud (or locally), from the checkout root:
#   bash docs/design/w6/w616-flight-rs/run.sh <1|1k|1t|1z|2|3|3g|3o|4|5|6>
# Copies the prototype and its tests into the crates' test trees IN THAT CHECKOUT ONLY (nothing is committed).
set -u
STAGE=$1
OUT=${JOB_OUT:-/tmp/w616rs}; mkdir -p "$OUT"
ROOT=$(pwd); D=$ROOT/docs/design/w6/w616-flight-rs
export CARGO_INCREMENTAL=0
{ date; nproc; grep -m1 'model name' /proc/cpuinfo 2> /dev/null; git log --oneline -1; } >> "$OUT/summary.txt" 2>&1

put() { cp "$D/$1" "crates/$2/tests/it/$3.rs"; grep -qx "mod $3;" "crates/$2/tests/it/main.rs" || echo "mod $3;" >> "crates/$2/tests/it/main.rs"; }
mods() { for m in "$@"; do grep -qx "mod $m;" "crates/$CRATE/tests/it/main.rs" || echo "mod $m;" >> "crates/$CRATE/tests/it/main.rs"; done; }
mesher_deps() {
  python3 - <<'PY'
p = "crates/sm-mesher/Cargo.toml"
s = open(p).read()
head, tail = s.split("[dev-dependencies]\n", 1)
add = ""
for dep in ("sm-rt", "sm-rt-api", "sm-math", "sm-testkit", "sm-core", "sm-mesh-api"):
    if f"\n{dep} =" not in s:
        add += f'{dep} = {{ path = "../{dep}" }}\n'
open(p, "w").write(head + "[dev-dependencies]\n" + add + tail)
PY
}
build() { # crate
  cargo test --release -p "$1" --test it --no-run > "$OUT/build.log" 2>&1 || { echo "build failed" | tee -a "$OUT/summary.txt"; grep -E '^error' -A12 "$OUT/build.log" | head -120 >> "$OUT/summary.txt"; exit 1; }
  BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
}
run() { # name, args...
  local name=$1; shift
  SM_IIA_STEPS=1 "$BIN" "$@" --include-ignored --nocapture > "$OUT/$name.log" 2> "$OUT/err-$name.txt"
  echo "$name exit $?" >> "$OUT/summary.txt"
  grep -E '^W61[56]\|' "$OUT/$name.log" >> "$OUT/summary.txt"
  grep -E 'test result|panicked' -A4 "$OUT/$name.log" "$OUT/err-$name.txt" | head -40 >> "$OUT/summary.txt"
}

case $STAGE in
  1)
    put flight.rs sm-rt w616flight; put s1.rs sm-rt w616s1
    build sm-rt
    python3 "$D/dump.py" /tmp/w616-dump.txt --n-run "${W616_NRUN:-40}" --n-bound "${W616_NBOUND:-8}" >> "$OUT/summary.txt" 2> "$OUT/dump.err" || { echo "dump failed" >> "$OUT/summary.txt"; tail -20 "$OUT/dump.err" >> "$OUT/summary.txt"; exit 1; }
    sha256sum /tmp/w616-dump.txt >> "$OUT/summary.txt"; wc -c /tmp/w616-dump.txt >> "$OUT/summary.txt"
    W616_DUMP=/tmp/w616-dump.txt run s1 w616s1:: ;;
  1k) # Python only: how many of stage 1's lines fail against the reference, per kind
    python3 "$D/kinds.py" --n-run "${W616_NRUN:-40}" --n-bound "${W616_NBOUND:-8}" >> "$OUT/summary.txt" 2> "$OUT/kinds.err" || { echo "kinds failed" >> "$OUT/summary.txt"; tail -20 "$OUT/kinds.err" >> "$OUT/summary.txt"; exit 1; } ;;
  1t) # Python only: the same lines against the harness's line AND the exact ray (o, d), the rule and today's model
    python3 "$D/truth.py" "$OUT/truth-first.txt" --n-run "${W616_NRUN:-40}" --n-bound "${W616_NBOUND:-8}" >> "$OUT/summary.txt" 2> "$OUT/truth.err" || { echo "truth failed" >> "$OUT/summary.txt"; tail -20 "$OUT/truth.err" >> "$OUT/summary.txt"; exit 1; } ;;
  1z) # Python only: the kinds with no failure in stage 1's sample, with more lines per case
    python3 "$D/zeros.py" "$OUT/zeros-first.txt" >> "$OUT/summary.txt" 2> "$OUT/zeros.err" || { echo "zeros failed" >> "$OUT/summary.txt"; tail -20 "$OUT/zeros.err" >> "$OUT/summary.txt"; exit 1; } ;;
  6) # rays that start far outside: Python judges them, then the compiled rule replays the Python's walks (s1.rs)
    put flight.rs sm-rt w616flight; put s1.rs sm-rt w616s1
    build sm-rt
    python3 "$D/far.py" /tmp/w616-far.txt >> "$OUT/summary.txt" 2> "$OUT/far.err" || { echo "far failed" >> "$OUT/summary.txt"; tail -20 "$OUT/far.err" >> "$OUT/summary.txt"; exit 1; }
    W616_DUMP=/tmp/w616-far.txt run s1far w616s1:: ;;
  2)
    put flight.rs sm-rt w616flight; put glue.rs sm-rt w616glue; put s2.rs sm-rt w616s2
    cp "$D/alloc.rs" crates/sm-rt/tests/w616alloc.rs
    build sm-rt
    run s2 w616s2:: --test-threads=1
    cargo test --release -p sm-rt --test w616alloc -- --nocapture > "$OUT/alloc.log" 2>&1; echo "alloc exit $?" >> "$OUT/summary.txt"
    grep -E '^W616\||panicked|^error' "$OUT/alloc.log" >> "$OUT/summary.txt" ;;
  4)
    put flight.rs sm-rt w616flight; put glue.rs sm-rt w616glue
    python3 "$D/patch.py" "$ROOT" 4 || exit 1
    CRATE=sm-rt mods w615cut w616s4
    build sm-rt
    run s4 w616s4:: --test-threads=1 ;;
  3|3g|3o)
    mesher_deps
    put flight.rs sm-mesher w616flight; put glue.rs sm-mesher w616glue
    python3 "$D/patch.py" "$ROOT" 3 || exit 1
    CRATE=sm-mesher mods w615cut w615mini w615graze
    build sm-mesher
    case $STAGE in
      3) W615_ROUNDS=0 run s3-mini w615mini::w615_mini_cut --test-threads=1 ;;
      3g) W615_MODE=graze run s3-graze w615graze::w615_beavrs_graze --test-threads=1 ;;
      3o) W615_MODE=ordinary run s3-ordinary w615graze::w615_beavrs_graze --test-threads=1 ;;
    esac ;;
  5)
    mesher_deps
    put flight.rs sm-mesher w616flight; put glue.rs sm-mesher w616glue; put s5.rs sm-mesher w616s5
    python3 "$D/patch.py" "$ROOT" 3 || exit 1
    CRATE=sm-mesher mods w615cut
    rm crates/sm-mesher/tests/it/w615mini.rs crates/sm-mesher/tests/it/w615graze.rs
    build sm-mesher
    run s5 w616s5:: --test-threads=1 ;;
esac
true
