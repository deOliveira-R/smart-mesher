#!/bin/bash
# W6-9 SOLVE-FIX measurements, cloud, checkout root (profile smart-mesh, c3-standard-8). usage: fixlegs.sh [STAGE...]
#   (default: build full exit)
#   build  release builds of sm-cli in two trees: new (this checkout) and old (the same with the change of
#          crates/sm-sizing/src/iia.rs reversed: docs/design/w6/profile-solve/fix-iia.patch)
#   full   the full BEAVRS deck plan (mk.py --post plan), new code, SM_MESHER_TIMERS and SM_IIA_STEPS, under perf if present
#   exit   the 17x17 exit test (wedge route), old and new interleaved, ROUNDS rounds (default 3)
set -u
OUT=${JOB_OUT:-/tmp/w69-fixout}; mkdir -p "$OUT"
ROOT=$(pwd); P=$ROOT/docs/design/w6/profile-beavrs; S=$ROOT/docs/design/w6/profile-solve
CORPUS=${SM_REFCORPUS_DIR:?}
NEW=$ROOT; OLD=/tmp/w69-old; TN=/tmp/w69-tnew; TO=/tmp/w69-told
{ date; nproc; grep -m1 'model name' /proc/cpuinfo; free -g | head -2; } >> "$OUT/summary.txt" 2>&1
for stage in ${@:-build full exit}; do case $stage in
build)
  rm -rf $OLD; mkdir -p $OLD
  tar --exclude=./target --exclude=./.git -cf - . | tar -xf - -C $OLD
  ( cd $OLD && patch -R -p1 < $S/fix-iia.patch ) || { echo "reverse patch failed" | tee -a "$OUT/summary.txt"; exit 1; }
  ( cd $NEW && CARGO_TARGET_DIR=$TN cargo test --release -p sm-cli --all-features --test it --no-run > "$OUT/build-new.log" 2>&1 ) || { tail -20 "$OUT/build-new.log"; exit 1; }
  ( cd $OLD && CARGO_TARGET_DIR=$TO cargo test --release -p sm-cli --all-features --test it --no-run > "$OUT/build-old.log" 2>&1 ) || { tail -20 "$OUT/build-old.log"; exit 1; }
  ( cd $NEW && CARGO_TARGET_DIR=$TN cargo build --release -p sm-cli > "$OUT/build-smesh.log" 2>&1 ); echo "build ok" | tee -a "$OUT/summary.txt" ;;
full)
  W=$OUT/full; mkdir -p $W
  cp "$CORPUS/beavrs-assembly/geometry.xml" "$CORPUS/beavrs-assembly/materials.xml" $W/
  python3 $P/mk.py --size thick:0.25:0.00035:0.65 --hz 10 --strategy prism --budget 100000000 --post plan > $W/w.smesh
  pre=""; command -v perf > /dev/null && pre="perf record -F 97 -g -o $W/perf.data --"
  ( cd $W && SM_MESHER_TIMERS=1 SM_IIA_STEPS=1 /usr/bin/time -v timeout -s TERM ${FULLCAP:-3000} $pre $TN/release/smesh --json run w.smesh > out.json 2> err.txt; echo "exit $?" >> err.txt )
  printf 'full deck: %s | %s\n' "$(grep Elapsed $W/err.txt | tr -s ' ')" "$(tail -n1 $W/err.txt)" | tee -a "$OUT/summary.txt"
  grep -E '^iia:' $W/err.txt | tee -a "$OUT/summary.txt"
  grep -vE '^iia:' $W/err.txt | head -60 | cut -c1-250 > $W/err-head.txt
  if [ -f $W/perf.data ]; then ( cd $W && perf report -i perf.data --no-children --sort symbol --stdio -g none 2> /dev/null | grep -v '^#' | grep -v '^$' | head -40 > perf-self.txt; rm -f perf.data ); fi
  rm -f $W/geometry.xml $W/materials.xml $W/out.json ;;
exit)
  for r in $(seq 1 ${ROUNDS:-3}); do for v in old new; do
    if [ $v = new ]; then T=$TN; D=$NEW; else T=$TO; D=$OLD; fi
    ( cd $D && CARGO_TARGET_DIR=$T SM_QUIET_MACHINE=0 cargo test --release -p sm-cli --all-features --test it milestone_w6_exit::assembly_17x17 -- --ignored --nocapture --test-threads=1 > "$OUT/exit-$v-$r.log" 2>&1 ); rc=$?
    echo "round $r $v rc=$rc" | tee -a "$OUT/summary.txt"
    grep -oE 'milestone_w6_exit [^ ]+ \((default threads|1 thread)\).*' "$OUT/exit-$v-$r.log" | sed "s/^/round $r $v /" | tee -a "$OUT/summary.txt"
  done; done ;;
*) echo "unknown stage $stage" ;;
esac; done
