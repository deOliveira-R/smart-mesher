#!/bin/zsh
# usage: run.sh <threads> <script> [sample-seconds]
# Runs <script> (in $D, the generated deck dir) on the release binary at the given thread count with
# per-op PROF lines (needs the throwaway instrumentation patch). Optional macOS sampler on our own pid.
setopt nobgnice
D=${D:-/private/tmp/claude-501/s/606246766085/scratchpad/w6s-tet/n2z0.5}
BIN=${BIN:-${0:A:h:h:h:h:h:h}/target/release/smesh}
cd $D
export RAYON_NUM_THREADS=$1
tag=${2%.smesh}_t$1
export SM_PROF_FILE=$D/$tag.tet.txt
rm -f $SM_PROF_FILE
uptime > $tag.log
$BIN --json run $2 > $tag.json 2> $tag.err &
pid=$!
if [ -n "$3" ]; then
  sample $pid $3 5 -file $D/$tag.sample.txt > /dev/null 2>&1 &
fi
wait $pid
echo "exit $?" >> $tag.log
uptime >> $tag.log
grep PROF $tag.err >> $tag.log
wait
