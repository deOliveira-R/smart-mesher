#!/bin/zsh
# usage: samp.sh <outfile> <smesh args...>  samples the process for its whole life
cd /private/tmp/claude-501/s/606246766085/scratchpad/w6s-session
SM=$(cat smpath); out=$1; shift
export RAYON_NUM_THREADS=${RAYON_NUM_THREADS:-1}
$SM -p $PWD/${PROJN:-proj} "$@" > /dev/null 2>&1 &
pid=$!
sample $pid 30 -mayDie -file $out > /dev/null 2>&1
wait $pid
