#!/bin/bash
# The reproducer: the real giant component of the mini BEAVRS fixture (87 classes, 23 rows, 701 goal terms),
# extracted from the dump of the plan (`iia_replay DUMP --comp 0 --extract`). Cloud, checkout root.
#   stock: about 19 s (two phases of 9 s in Search::row_extra); with --max-nodes 25000 about 1.5 s, the same profile
#   dedup: 0.26 s, the same answer (replay hash of this component 1ef156146a6d32d0, reviewer's laptop run: stock
#   8.42 s, dedup 0.131 s; 3a22805a88799804 is the hash of the whole mini dump, not of this component)
set -eu
D=docs/design/w6/profile-solve
git apply $D/iia-prof.patch && git apply $D/iia-dedup.patch
cargo build --release -p sm-sizing --example iia_replay 2>&1 | tail -1
B=target/release/examples/iia_replay
gunzip -c $D/reproducer-mini-component.json.gz > ${JOB_OUT:-/tmp}/comp-mini.json
for mode in stock dedup stock-25k; do
  case $mode in dedup) export SM_IIA_DEDUP=1 ;; *) unset SM_IIA_DEDUP ;; esac
  a=""; [ $mode = stock-25k ] && a="--max-nodes 25000"
  SM_IIA_PROF=${JOB_OUT:-/tmp}/repro-$mode.prof RAYON_NUM_THREADS=1 $B ${JOB_OUT:-/tmp}/comp-mini.json $a | sed "s/^/$mode: /"
  grep -E 'SL end' ${JOB_OUT:-/tmp}/repro-$mode.prof | cut -c1-330
done
