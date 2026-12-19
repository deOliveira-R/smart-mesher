#!/bin/bash
# W6-11 TIDY item 9: why the full deck's interval search takes 10.4e6 steps, against 3.9e6 at W6-9 (cloud, profiles
# smart-mesh and gate, c3-standard-8), from the checkout root. Legs, each the plan stage of the full BEAVRS deck
# (w69full, W69_PLAN_ONLY) with SM_IIA_STEPS=1:
#   new      this tree with effort-probe.patch (a row census before the solve, the seconds of each search)
#   old      W6-9 (5f6f2ee0) with the seconds of each search (hunk of the same patch)
#   nofloors / noslit / noasm  new with the floor rows, the slit sum rows, the assembled-edge sum rows left out
#   (one at a time, then all three)
#   w69sweep new with effort-refuse.patch and W611_W69_SWEEP=1: the sweep takes only the passes it had at W6-9, so it refuses
#            the volumes it refused then (classify.sh on that tree counts them); the search then has the W6-9 component
# OUTCOME=1 labels each search with its outcome; ABLATE=0 skips the legs that leave rows out.
# ROUNDS interleaved rounds of new and old (default 3) for the seconds; the steps do not depend on the machine.
set -u
OUT=${JOB_OUT:-/tmp/w611-effort}; mkdir -p "$OUT"
ROOT=$(pwd); D=$ROOT/docs/design/w6; OLD=/tmp/w611-old; NEW=/tmp/w611-new; TGT=/tmp/w611-target
CORPUS=${SM_REFCORPUS_DIR:?}
{ date; nproc; grep -m1 'model name' /proc/cpuinfo; free -g | head -2; git -C "$ROOT" log --oneline -1; } >> "$OUT/summary.txt" 2>&1
python3 $D/profile-beavrs/mk.py --size thick:0.25:0.00035:0.65 --hz 10 --strategy prism --budget 100000000 --post none | tail -n +4 > "$OUT/script.smesh"
rm -rf $NEW $OLD; mkdir -p $NEW $OLD
tar --exclude=./target --exclude=./.git -cf - . | tar -xf - -C $NEW
( cd $NEW && patch -p1 < $D/face-sets/effort-probe.patch && patch -p1 < $D/face-sets/effort-refuse.patch ) > "$OUT/patch-new.txt" 2>&1 || { echo "probe patch failed" | tee -a "$OUT/summary.txt"; cat "$OUT/patch-new.txt"; exit 1; }
git -C $ROOT worktree add -f $OLD 5f6f2ee0 > "$OUT/worktree-old.txt" 2>&1 || { echo "no 5f6f2ee0" | tee -a "$OUT/summary.txt"; exit 1; }
python3 - $OLD/crates/sm-sizing/src/iia.rs > "$OUT/patch-old.txt" 2>&1 <<'PY'
import sys
p = sys.argv[1]
s = open(p).read()
a = "    let (mut effort, mut steps) = (false, 0u64);\n    let out = solve_local_in"
assert a in s
s = s.replace(a, "    let (mut effort, mut steps) = (false, 0u64);\n    let t0 = std::time::Instant::now();\n    let out = solve_local_in", 1)
b = "capped: {}\",\n            p.nvar,\n            p.rows.len(),\n            cap.is_some()"
assert b in s, "diag line"
s = s.replace(b, "capped: {} secs {:.3}\",\n            p.nvar,\n            p.rows.len(),\n            cap.is_some(),\n            t0.elapsed().as_secs_f64()", 1)
open(p, "w").write(s)
PY
if [ "${OUTCOME:-0}" = 1 ]; then # label the outcome of each search (solved, or the node budget ran out)
for t in $NEW $OLD; do
python3 - $t/crates/sm-sizing/src/iia.rs <<'PY'
import sys
p = sys.argv[1]
s = open(p).read()
a = "    let t0 = std::time::Instant::now();"
b = "    PEAK_STEPS.with(|c| c.set(c.get().max(steps)));\n"
assert b in s and "secs {:.3}" in s
s = s.replace(b, b + "    let label = match &out {\n        Outcome::Solved(_) => \"solved\",\n        Outcome::Exhausted(Some(_)) => \"exhausted-with-incumbent\",\n        Outcome::Exhausted(None) => \"exhausted-none\",\n        Outcome::Effort => \"effort\",\n        _ => \"infeasible\",\n    };\n", 1)
s = s.replace("secs {:.3}\"", "secs {:.3} outcome {}\"", 1)
s = s.replace("t0.elapsed().as_secs_f64()\n        );", "t0.elapsed().as_secs_f64(),\n            label\n        );", 1)
open(p, "w").write(s)
PY
done
fi
for t in $NEW $OLD; do
  sed 's|^    let mesh_text = |    if std::env::var_os("W69_PLAN_ONLY").is_some() { return; }\n    let mesh_text = |' $D/w69-beavrs/full.rs > $t/crates/sm-mesher/tests/it/w69full.rs
  grep -q 'mod w69full;' $t/crates/sm-mesher/tests/it/main.rs || echo 'mod w69full;' >> $t/crates/sm-mesher/tests/it/main.rs
done
build() { ( cd $1 && CARGO_TARGET_DIR=$TGT-$3 cargo test --release -p sm-mesher --test it --no-run > "$OUT/build-$3.log" 2>&1 ) || { tail -20 "$OUT/build-$3.log"; exit 1; }
  grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build-$3.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1; }
BN=$(build $NEW x new); BO=$(build $OLD x old)
echo "built $BN $BO" >> "$OUT/summary.txt"
leg() { # name bin dir extra-env...
  local name=$1 bin=$2 dir=$3 s e; shift 3
  s=$(date +%s.%N)
  ( cd $dir && env "$@" SM_IIA_STEPS=1 W611_ROWS=1 W69_PLAN_ONLY=1 SM_MESHER_TIMERS=1 W69_DECK="$CORPUS/beavrs-assembly" W69_SCRIPT="$OUT/script.smesh" \
      timeout -s TERM ${FULLCAP:-3000} $bin w69full::w69_full_beavrs --include-ignored --nocapture --test-threads=1 > "$OUT/$name.log" 2> "$OUT/$name.err" ); rc=$?
  e=$(date +%s.%N)
  printf '%s rc=%s %.1f s, searches:\n' "$name" $rc "$(echo "$e - $s" | bc)" | tee -a "$OUT/summary.txt"
  grep -E '^iia:' "$OUT/$name.err" | tee -a "$OUT/summary.txt"
  grep -E '^w611 rows' "$OUT/$name.err" | tee -a "$OUT/summary.txt"
  grep -E 'W69\|(stage|status|estimated|failure|blocker)' "$OUT/$name.log" | cut -c1-200 >> "$OUT/summary.txt"
}
for r in $(seq 1 ${ROUNDS:-3}); do
  leg new-$r $BN $NEW X=1
  leg old-$r $BO $OLD X=1
done
if [ "${REFUSE:-1}" = 1 ]; then
  leg w69sweep $BN $NEW W611_W69_SWEEP=1
  # How many volumes does the sweep refuse with the W6-9 passes only (and how many with all)?
  ( cd $NEW && W611_W69_SWEEP=1 JOB_OUT=$OUT/classify-w69 CARGO_TARGET_DIR=$TGT-new bash docs/design/w6/face-sets/classify.sh "$CORPUS/beavrs-assembly" )
  echo "classify with the W6-9 passes:" >> "$OUT/summary.txt"; cat "$OUT/classify-w69/summary.txt" >> "$OUT/summary.txt" 2>/dev/null
fi
[ "${ABLATE:-1}" = 1 ] || { git -C $ROOT worktree remove --force $OLD 2> /dev/null; exit 0; }
leg nofloors $BN $NEW W611_NO_FLOORS=1
leg noslit $BN $NEW W611_NO_SLIT_ROWS=1
leg noasm $BN $NEW W611_NO_ASM_ROWS=1
leg none $BN $NEW W611_NO_FLOORS=1 W611_NO_SLIT_ROWS=1 W611_NO_ASM_ROWS=1
git -C $ROOT worktree remove --force $OLD 2> /dev/null
true
