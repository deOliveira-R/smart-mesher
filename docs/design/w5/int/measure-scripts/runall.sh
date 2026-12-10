#!/bin/zsh
# Runs the pin-deck measurements (harness measure_pin.rs built as measure_tmp) one after another,
# each under a 600 s timeout. Usage: runall.sh <worktree> <scratch dir>
cd "$1" || exit 1
S="$2"
B=$(ls -t target/debug/deps/measure_tmp-* | grep -v '\.d$' | head -1)
run() { # variant conform timeout
  MEASURE_VARIANT=$1 MEASURE_CONFORM=$2 MEASURE_DUAL=1 /usr/bin/time -p timeout $3 "$B" --ignored --nocapture > "$S/w5int-measure-pin-$1-$2.log" 2>&1
  echo "exit $?" >> "$S/w5int-measure-pin-$1-$2.log"
}
run m4 none 600
run m4 protect 600
run c08 none 600
run c08 protect 600
run c04 none 600
run c04 protect 600
run c02 protect 600
run c02 none 600
run u02 protect 600
echo ALLDONE > "$S/w5int-measure-runall.done"
