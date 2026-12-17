#!/bin/bash
# W6-10 SET-CHAINS: what the chain rows do to the interval solve (cloud, profile smart-mesh, c3-standard-8),
# from the checkout root. Old = this tree with the change of chains.patch reversed (src of sm-scheme-api and
# sm-scheme-sweep), new = this tree. Legs: mini (the sweepable mini fixture, mesh.auto) and full (the full
# BEAVRS deck plan, w69full), SM_IIA_STEPS=1 for the `iia:` lines, ROUNDS interleaved rounds (default 3).
set -u
OUT=${JOB_OUT:-/tmp/w610-chainlegs}; mkdir -p "$OUT"
ROOT=$(pwd); D=$ROOT/docs/design/w6; OLD=/tmp/w610-old; TN=/tmp/w610-tnew; TO=/tmp/w610-told
{ date; nproc; grep -m1 'model name' /proc/cpuinfo; free -g | head -2; } >> "$OUT/summary.txt" 2>&1
python3 $D/profile-beavrs/mk.py --size thick:0.25:0.00035:0.65 --hz 10 --strategy prism --budget 100000000 --post none | tail -n +4 > "$OUT/script.smesh"
rm -rf $OLD; mkdir -p $OLD
tar --exclude=./target --exclude=./.git -cf - . | tar -xf - -C $OLD
( cd $OLD && patch -R -p1 < $D/face-sets/chains.patch ) || { echo "reverse patch failed" | tee -a "$OUT/summary.txt"; exit 1; }
for t in $ROOT $OLD; do
  # the plan stage only: stop before mesh.run
  sed 's|^    let mesh_text = |    if std::env::var_os("W69_PLAN_ONLY").is_some() { return; }\n    let mesh_text = |' $D/w69-beavrs/full.rs > $t/crates/sm-mesher/tests/it/w69full.rs
  grep -q 'mod w69full;' $t/crates/sm-mesher/tests/it/main.rs || echo 'mod w69full;' >> $t/crates/sm-mesher/tests/it/main.rs
done
build() { ( cd $1 && CARGO_TARGET_DIR=$2 cargo test --release -p sm-mesher --test it --no-run > "$OUT/build-$3.log" 2>&1 ) || { tail -20 "$OUT/build-$3.log"; exit 1; }
  grep -oE 'Executable tests/it/main.rs \(([^)]+)\)' "$OUT/build-$3.log" | sed -E 's/.*\((.*)\)/\1/' | tail -1; }
BN=$(build $ROOT $TN new); BO=$(build $OLD $TO old)
echo "built $BN $BO" >> "$OUT/summary.txt"
leg() { # name bin dir test extra-env
  local v=$1 bin=$2 dir=$3 s e
  s=$(date +%s.%N)
  ( cd $dir && SM_IIA_STEPS=1 W69_PLAN_ONLY=1 SM_MESHER_TIMERS=1 SM_QUIET_MACHINE=0 W69_DECK="$CORPUS/beavrs-assembly" W69_SCRIPT="$OUT/script.smesh" timeout -s TERM ${FULLCAP:-5400} $bin $4 --include-ignored --nocapture --test-threads=1 > "$OUT/$5.log" 2> "$OUT/$5.err" ); rc=$?
  e=$(date +%s.%N)
  printf '%s rc=%s %.1f s, iia lines %s, largest %s\n' "$5" $rc "$(echo "$e - $s" | bc)" "$(grep -c '^iia:' $OUT/$5.err)" "$(grep -oE '[0-9]+ steps' $OUT/$5.err | sort -n | tail -1)" | tee -a "$OUT/summary.txt"
}
CORPUS=${SM_REFCORPUS_DIR:?}
for r in $(seq 1 ${ROUNDS:-3}); do
  leg new $BN $ROOT the_sweepable_mini_beavrs_volumes_mesh mini-new-$r
  leg old $BO $OLD the_sweepable_mini_beavrs_volumes_mesh mini-old-$r
done
leg new $BN $ROOT w69full::w69_full_beavrs full-new
leg old $BO $OLD w69full::w69_full_beavrs full-old
for f in mini-new-1 mini-old-1 full-new full-old; do echo "== $f" >> "$OUT/summary.txt"; grep -E '^iia:' $OUT/$f.err | head -12 >> "$OUT/summary.txt"; done
true
