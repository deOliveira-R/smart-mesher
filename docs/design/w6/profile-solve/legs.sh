#!/bin/bash
# W6-9 SOLVE-PROFILE. usage (cloud, checkout root): docs/design/w6/profile-solve/legs.sh STAGE...
#   build    apply iia-prof.patch, build smesh and the replay example (release)
#   dump     per deck in $DECKS: run the plan script until plan.solve and write the solver input to /tmp/w69-dumps
#   replay   per deck in $DECKS: the solver alone on the dump (1 thread, cap $CAP s, PERF=1: under perf record);
#            progress in $OUT/replay-<deck>/iia-*.prof (heartbeat every 20 s of a search)
#   toggles  on the dump of $TDECK (default mini): drops of constraint kinds, one at a time, and node budgets
#   describe the rows of the largest component of every dump, and the extraction of it (reproducer)
# Output under $JOB_OUT. Decks of the corpus come from SM_REFCORPUS_DIR.
set -u
OUT=${JOB_OUT:-/tmp/w69-out}; mkdir -p "$OUT"
ROOT=$(pwd); P=$ROOT/docs/design/w6/profile-beavrs; S=$ROOT/docs/design/w6/profile-solve
CORPUS=${SM_REFCORPUS_DIR:?}
BIN=/tmp/w69-bin; mkdir -p $BIN; DUMPS=/tmp/w69-dumps; mkdir -p $DUMPS
TH=thick:0.25:0.00035:0.65
deck() { case $1 in
  beavrs) echo "$CORPUS/beavrs-assembly" ;;
  mini) echo "$ROOT/crates/sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3" ;;
  n*) d=$OUT/deck-$1; [ -d "$d" ] || python3 "$P/gen_deck.py" "$CORPUS/beavrs-assembly" "$d" "${1#n}" > /dev/null; echo "$d" ;;
esac; }
perfwrap() { # perfwrap OUTDIR NAME cmd...
  local d=$1 n=$2; shift 2
  if [ "${PERF:-0}" = 1 ] && command -v perf > /dev/null; then
    perf record -F 97 -g -o $d/perf-$n.data -- "$@"; local rc=$?
    ( cd $d && perf report -i perf-$n.data --no-children --sort symbol --stdio -g none 2> /dev/null | grep -v '^#' | grep -v '^$' | head -40 > perf-self-$n.txt
      perf report -i perf-$n.data --no-children --sort symbol --stdio -g caller,0.5,callee --max-stack 12 2> /dev/null | grep -v '^$' | head -150 > perf-callers-$n.txt
      rm -f perf-$n.data )
    return $rc
  fi
  "$@"
}
for stage in "$@"; do case $stage in
build)
  git apply "$S/iia-prof.patch" && git apply "$S/iia-dedup.patch" || { echo "patch failed" | tee -a "$OUT/summary.txt"; exit 1; }
  export RUSTFLAGS="-C force-frame-pointers=yes" CARGO_PROFILE_RELEASE_DEBUG=line-tables-only
  cargo build --release -p sm-cli > "$OUT/build.log" 2>&1 || { tail -30 "$OUT/build.log"; exit 1; }
  cargo build --release -p sm-sizing --example iia_replay >> "$OUT/build.log" 2>&1 || { tail -30 "$OUT/build.log"; exit 1; }
  cp target/release/smesh $BIN/smesh && cp target/release/examples/iia_replay $BIN/iia_replay || { echo "binaries missing" | tee -a "$OUT/summary.txt"; exit 1; }
  git rev-parse HEAD > "$OUT/commit.txt"; echo "build ok" | tee -a "$OUT/summary.txt" ;;
dump)
  { date; nproc; lscpu | grep -E 'Model name|Thread|Core|Socket'; free -g; } > "$OUT/machine.txt" 2>&1
  for dk in ${DECKS:-mini n9 n13 beavrs}; do
    W=$OUT/dump-$dk; mkdir -p $W; D=$(deck $dk)
    cp "$D/geometry.xml" "$D/materials.xml" "$W/"
    python3 "$P/mk.py" --size $TH --hz 10 --strategy prism --budget 100000000 --post plan > "$W/w.smesh"
    ( cd $W && SM_IIA_PROF=$W/iia.prof SM_IIA_DUMP=$DUMPS/$dk SM_IIA_STOP=1 RAYON_NUM_THREADS=8 \
        /usr/bin/time -v timeout -s TERM 1500 $BIN/smesh --json run w.smesh > out.json 2> err.txt; echo "exit $?" >> err.txt )
    printf '%-8s %s %s\n' $dk "$(grep -E 'Elapsed' $W/err.txt | tr -s ' ')" "$(tail -n1 $W/err.txt)" | tee -a "$OUT/summary.txt"
    grep -E 'SOLVE' $W/iia.prof | cut -c1-250 | tee -a "$OUT/summary.txt"
    rm -f $W/geometry.xml $W/materials.xml $W/out.json
  done ;;
replay)
  for dk in ${DECKS:-mini n9 n13 beavrs}; do
    W=$OUT/replay-$dk; mkdir -p $W
    for f in $DUMPS/$dk.*.json; do
      b=$(basename $f .json)
      ( SM_IIA_PROF=$W/iia-$b.prof RAYON_NUM_THREADS=${TH1:-1} /usr/bin/time -v timeout -s TERM ${CAP:-1500} bash -c "$(declare -f perfwrap); perfwrap $W $b $BIN/iia_replay $f" > $W/res-$b.txt 2> $W/err-$b.txt; echo "exit $?" >> $W/err-$b.txt )
      printf '%-8s %s: %s | %s %s\n' $dk $b "$(cat $W/res-$b.txt | tr '\n' ' ')" "$(grep -E 'Elapsed' $W/err-$b.txt | tr -s ' ')" "$(tail -n1 $W/err-$b.txt)" | tee -a "$OUT/summary.txt"
      grep -E 'COMPS|CSTART' $W/iia-$b.prof | cut -c1-420 | tee -a "$OUT/summary.txt"
    done
  done ;;
toggles)
  dk=${TDECK:-mini}; f=$DUMPS/$dk.0.json; W=$OUT/toggles-$dk; mkdir -p $W
  run() { # run NAME ARGS...
    local n=$1; shift
    ( SM_IIA_PROF=$W/iia-$n.prof RAYON_NUM_THREADS=1 timeout -s TERM ${CAP:-300} $BIN/iia_replay $f "$@" > $W/res-$n.txt 2> $W/err-$n.txt; echo "exit $?" >> $W/err-$n.txt )
    printf '%-10s %-22s %s | %s\n' $dk "$n" "$(cat $W/res-$n.txt | tr '\n' ' ')" "$(grep -E 'dropped|heavy comp' $W/err-$n.txt | tr '\n' ' ' | cut -c1-200)" | tee -a "$OUT/summary.txt"
  }
  run base
  run drop-goals --drop goals
  run drop-sums --drop sums
  run drop-sweep-sums --drop sweep-sums
  run drop-pref --drop pref
  for n in 1000 5000 25000 100000 400000; do run nodes-$n --max-nodes $n; done ;;
describe)
  for dk in ${DECKS:-mini n9 n13 beavrs}; do
    f=$DUMPS/$dk.0.json
    $BIN/iia_replay $f --comp 0 --describe > $OUT/describe-$dk.txt 2>&1
    $BIN/iia_replay $f --comp 0 --extract $OUT/comp-$dk.json >> $OUT/describe-$dk.txt 2>&1
    gzip -f $OUT/comp-$dk.json; echo "$dk: $(grep -E 'histogram' $OUT/describe-$dk.txt | cut -c1-300)" | tee -a "$OUT/summary.txt"
  done ;;
solutions)
  # the answer of the production solver (default budget) and of a budget of 1000 nodes, per deck, in parallel
  W=$OUT/solutions; mkdir -p $W
  for dk in ${DECKS:-mini n4 n5 n7 n9}; do
    ( SM_IIA_PROF=$W/iia-$dk.prof RAYON_NUM_THREADS=1 timeout -s TERM ${CAP:-2400} $BIN/iia_replay $DUMPS/$dk.0.json --solution $W/sol-$dk.json > $W/res-$dk.txt 2>&1 ) &
  done
  for dk in ${DECKS1K:-mini n4 n5 n7 n9 n13 beavrs}; do
    ( SM_IIA_PROF=$W/iia-$dk-1k.prof RAYON_NUM_THREADS=1 timeout -s TERM ${CAP:-2400} $BIN/iia_replay $DUMPS/$dk.0.json --max-nodes 1000 --solution $W/sol-$dk-1k.json > $W/res-$dk-1k.txt 2>&1 ) &
  done
  wait
  for f in $W/res-*.txt; do echo "$(basename $f): $(tr '\n' ' ' < $f)" | tee -a "$OUT/summary.txt"; done
  gzip -f $W/sol-*.json ;;
dedup)
  # identical goal terms merged (SM_IIA_DEDUP=1) against the stock arithmetic, interleaved, ROUNDS rounds, 1 thread
  W=$OUT/dedup; mkdir -p $W
  for r in $(seq 1 ${ROUNDS:-3}); do for dk in ${DECKS:-mini n4 n5 n7 n9}; do for mode in stock dedup; do
    if [ $mode = dedup ]; then export SM_IIA_DEDUP=1; else unset SM_IIA_DEDUP; fi
    ( SM_IIA_PROF=$W/iia-$dk-$mode-$r.prof RAYON_NUM_THREADS=1 timeout -s TERM ${CAP:-2400} $BIN/iia_replay $DUMPS/$dk.0.json --solution $W/sol-$dk-$mode-$r.json > $W/res-$dk-$mode-$r.txt 2>&1 )
    printf 'round %s %-8s %-6s %s\n' $r $dk $mode "$(tr '\n' ' ' < $W/res-$dk-$mode-$r.txt)" | tee -a "$OUT/summary.txt"
  done; done; done; unset SM_IIA_DEDUP
  for dk in ${BIG:-n13 beavrs}; do
    export SM_IIA_DEDUP=1
    ( SM_IIA_PROF=$W/iia-$dk-dedup-big.prof RAYON_NUM_THREADS=1 timeout -s TERM ${BIGCAP:-1500} $BIN/iia_replay $DUMPS/$dk.0.json --solution $W/sol-$dk-dedup-big.json > $W/res-$dk-dedup-big.txt 2>&1; echo "exit $?" >> $W/res-$dk-dedup-big.txt )
    printf 'big %-8s dedup %s\n' $dk "$(tr '\n' ' ' < $W/res-$dk-dedup-big.txt)" | tee -a "$OUT/summary.txt"
    unset SM_IIA_DEDUP
  done
  gzip -f $W/sol-*.json ;;
*) echo "unknown stage $stage" ;;
esac; done
