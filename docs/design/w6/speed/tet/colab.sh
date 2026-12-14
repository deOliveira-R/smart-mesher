#!/bin/bash
# NOTE: this is the driver of the one job that was run; it hung because the instrumentation of that time used eprintln! in a worker
# (see tet.md section 5). Kept for the retry; the current instrumentation.patch writes to a file instead.
# Colab driver for the tet-route survey (run in the checkout; needs rust, SM_REFCORPUS_DIR, JOB_OUT).
# Every step has its own timeout and writes straight into $JOB_OUT, so a stuck op still leaves the earlier evidence.
# 1. applies the throwaway instrumentation patch (per-op CPU, per-volume tet stage times) unless it is already in the tree
# 2. builds release with line tables, generates the 2x2 lattice deck (z +-0.5) and the cumulative scripts
# 3. 8 threads: every cumulative script in turn (find what each op costs and what hangs)
# 4. 1 thread: s4_poly with a poor man's sampler (eu-stack); 8 threads: s4_poly with the sampler (serial part)
. $HOME/.cargo/env
R=$PWD; E=$R/docs/design/w6/speed/tet; W=/content/job/work; D=$W/n2z0.5; O=$JOB_OUT
{ lscpu | grep -E 'Model name|^CPU\(s\)|Thread|Core'; uptime; } > $O/machine.txt
grep -q 'PROF op' crates/sm-lang/src/interp.rs || git apply $E/instrumentation.patch || patch -p1 < $E/instrumentation.patch
t0=$(date +%s)
CARGO_PROFILE_RELEASE_DEBUG=line-tables-only cargo build --release -p sm-cli > $O/build.log 2>&1; echo "build rc=$? $(( $(date +%s)-t0 ))s" | tee -a $O/machine.txt
BIN=$R/target/release/smesh
python3 $R/docs/design/w6/exit-assembly/gen_deck.py 2 0.5 $D > /dev/null
python3 $E/mkscripts.py $D
( apt-get install -y -q elfutils time >/dev/null 2>&1; which eu-stack; ls /usr/bin/time ) >> $O/machine.txt 2>&1
cd $D
step() { # name threads script timeout
  export RAYON_NUM_THREADS=$2
  s=$(date +%s)
  /usr/bin/time -f "%e s wall %U user %S sys %M KB" -o $O/$1.time timeout $4 $BIN --json run $3.smesh > $O/$1.json 2> $O/$1.err
  echo "$1 threads=$2 rc=$? $(( $(date +%s)-s ))s $(cat $O/$1.time | tail -1)" >> $O/runs.txt
  uptime >> $O/runs.txt
}
for s in s2_run s3_val s3b_qual s4_poly s5_polyval s6_export; do step t8_$s 8 $s 420; done
ls -l $D/out_* >> $O/runs.txt 2>&1; rm -f $D/out_*
step t1_s2_run 1 s2_run 420
# sampled runs
for th in 1 8; do
  export RAYON_NUM_THREADS=$th
  $BIN --json run s4_poly.smesh > $O/ts$th.json 2> $O/ts$th.err &
  pid=$!
  : > $O/stacks_t$th.txt
  while kill -0 $pid 2>/dev/null; do
    echo "=== $(date +%s.%N)" >> $O/stacks_t$th.txt
    timeout 20 eu-stack -p $pid >> $O/stacks_t$th.txt 2>&1
    sleep 0.3
  done
  echo "sampled t$th done $(date +%s)" >> $O/runs.txt
done
echo done >> $O/runs.txt
