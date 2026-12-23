#!/bin/bash
# third review of W6-16 LATT: the document's command as it is, then the review's own test in the same build.
set -u
D=docs/design/w6/w615-beavrs-graze
python3 - <<'PY'
p = "docs/design/w6/w615-beavrs-graze/lattice.rs"
s = open(p).read().rstrip()
assert s.endswith("}")
open(p, "w").write(s[:-1] + open("review6.rs").read())
PY
W616_MODE=run bash $D/run-lattice.sh; rc=$?
BIN=$(grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$JOB_OUT/build.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1)
case $BIN in /*) ;; *) BIN=$PWD/$BIN;; esac
"$BIN" w615graze::lattice::w616_review6 --exact --ignored --nocapture --test-threads=1 > "$JOB_OUT/rev.log" 2> "$JOB_OUT/rev.err"; echo "review exit $?" >> "$JOB_OUT/summary.txt"
exit $rc
