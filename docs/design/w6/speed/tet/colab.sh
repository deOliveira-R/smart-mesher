#!/bin/bash
# Colab driver for the tet-route survey (run in the checkout; needs rust, SM_REFCORPUS_DIR, JOB_OUT).
# 1. applies the throwaway instrumentation patch (per-op CPU, per-volume tet stage times) unless it is already in the tree
# 2. builds release with line tables, generates the 2x2 lattice deck (z +-0.5) and the cumulative scripts
# 3. s6_export (import, size, mesh.auto, mesh.run, validate, quality, to_poly, validate, quality, six exports):
#    1 thread, 8 threads, and 1 thread with a poor man's sampler (eu-stack twice a second)
. $HOME/.cargo/env
R=$PWD; E=$R/docs/design/w6/speed/tet; W=/content/job/work; D=$W/n2z0.5
{ lscpu | grep -E 'Model name|^CPU\(s\)|Thread|Core'; uptime; } > $JOB_OUT/machine.txt
grep -q 'PROF op' crates/sm-lang/src/interp.rs || git apply $E/instrumentation.patch || patch -p1 < $E/instrumentation.patch
t0=$(date +%s)
CARGO_PROFILE_RELEASE_DEBUG=line-tables-only cargo build --release -p sm-cli > $JOB_OUT/build.log 2>&1; echo "build rc=$? $(( $(date +%s)-t0 ))s" | tee -a $JOB_OUT/machine.txt
export BIN=$R/target/release/smesh D
python3 $R/docs/design/w6/exit-assembly/gen_deck.py 2 0.5 $D > /dev/null
python3 $E/mkscripts.py $D
( apt-get install -y -q elfutils >/dev/null 2>&1; which eu-stack ) >> $JOB_OUT/machine.txt 2>&1
cd $D
for th in 1 8; do
  export RAYON_NUM_THREADS=$th
  s=$(date +%s)
  $BIN --json run s6_export.smesh > t$th.json 2> t$th.err; echo "t$th rc=$? wall $(( $(date +%s)-s ))s" >> $JOB_OUT/runs.txt
  { uptime; grep PROF t$th.err; } > $JOB_OUT/prof_t$th.txt
  python3 - <<EOF >> $JOB_OUT/runs.txt
import json
j=json.load(open('t$th.json'))
print([e['text'][:200] for e in j.get('events',[]) if e.get('event')=='print'])
EOF
  ls -l out_* >> $JOB_OUT/runs.txt
  rm -f out_*
done
# sampled run, 1 thread
export RAYON_NUM_THREADS=1
$BIN --json run s6_export.smesh > ts.json 2> ts.err &
pid=$!
: > $JOB_OUT/stacks_t1.txt
while kill -0 $pid 2>/dev/null; do
  echo "=== $(date +%s.%N)" >> $JOB_OUT/stacks_t1.txt
  timeout 20 eu-stack -p $pid >> $JOB_OUT/stacks_t1.txt 2>&1
  sleep 0.3
done
grep PROF ts.err > $JOB_OUT/prof_sampled.txt
# 8-thread sampled run (all-thread stacks, shows which part is serial)
export RAYON_NUM_THREADS=8
$BIN --json run s6_export.smesh > ts8.json 2> ts8.err &
pid=$!
: > $JOB_OUT/stacks_t8.txt
while kill -0 $pid 2>/dev/null; do
  echo "=== $(date +%s.%N)" >> $JOB_OUT/stacks_t8.txt
  timeout 20 eu-stack -p $pid >> $JOB_OUT/stacks_t8.txt 2>&1
  sleep 0.5
done
grep PROF ts8.err > $JOB_OUT/prof_sampled8.txt
echo done >> $JOB_OUT/runs.txt
