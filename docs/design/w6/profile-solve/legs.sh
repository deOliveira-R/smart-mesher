#!/bin/bash
# W6-9 SOLVE-PROFILE. usage (cloud, checkout root): docs/design/w6/profile-solve/legs.sh STAGE...
#   build    apply iia-prof.patch, build smesh and the replay example (release)
#   dump     per deck (mini n9 n13 beavrs): run the plan script until plan.solve and write the solver input
#   replay   per deck: the solver alone on the dump, 1 thread, with a cap; progress in $OUT/<leg>/iia.prof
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
for stage in "$@"; do case $stage in
build)
  git apply "$S/iia-prof.patch" || { echo "patch failed" | tee -a "$OUT/summary.txt"; exit 1; }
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
    grep -E 'SOLVE|DUMP' $W/iia.prof | tee -a "$OUT/summary.txt"; ls -la $DUMPS/$dk.*.json | tee -a "$OUT/summary.txt"
    rm -f $W/geometry.xml $W/materials.xml $W/out.json
  done ;;
replay)
  for dk in ${DECKS:-mini n9 n13 beavrs}; do
    W=$OUT/replay-$dk; mkdir -p $W
    for f in $DUMPS/$dk.*.json; do
      b=$(basename $f .json)
      ( SM_IIA_PROF=$W/iia-$b.prof RAYON_NUM_THREADS=${TH1:-1} /usr/bin/time -v timeout -s TERM ${CAP:-1500} $BIN/iia_replay $f > $W/res-$b.txt 2> $W/err-$b.txt; echo "exit $?" >> $W/err-$b.txt )
      printf '%-8s %s: %s | %s %s\n' $dk $b "$(cat $W/res-$b.txt | tr '\n' ' ')" "$(grep -E 'Elapsed' $W/err-$b.txt | tr -s ' ')" "$(tail -n1 $W/err-$b.txt)" | tee -a "$OUT/summary.txt"
    done
  done ;;
*) echo "unknown stage $stage" ;;
esac; done
