#!/bin/zsh
# usage: samp2.sh <outfile> <seconds> <smesh args...>   (in memory, no -p)
cd /private/tmp/claude-501/s/606246766085/scratchpad/w6s-session
SM=$(cat smpath); out=$1; secs=$2; shift; shift
export RAYON_NUM_THREADS=${RAYON_NUM_THREADS:-1}
$SM "$@" > /dev/null 2>&1 &
pid=$!
sample $pid $secs -mayDie -file $out > /dev/null 2>&1
wait $pid
