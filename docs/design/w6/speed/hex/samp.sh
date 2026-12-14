#!/bin/zsh
# usage: samp.sh <dir> <script.smesh> <outprefix> [threads]
source /private/tmp/claude-501/s/606246766085/scratchpad/w6s-hex/env.sh
cd $1
export RAYON_NUM_THREADS=${4:-4}
$SM --json run $2 > $3.out 2> $3.err &
pid=$!
sleep 0.3
sample $pid 600 1 -file $3.sample.txt > /dev/null 2>&1
wait $pid
echo done $3
