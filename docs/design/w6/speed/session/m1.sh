#!/bin/zsh
# per-call cost of CLI commands on the project built from the mini hex script
cd /private/tmp/claude-501/s/606246766085/scratchpad/w6s-session
export SM=$(cat smpath) PROJ=$PWD/proj TMPD=$PWD RAYON_NUM_THREADS=${RAYON_NUM_THREADS:-1}
T=./timed.sh
uptime
$T status status
$T log log
$T hash hash
$T export-vtu export $PWD/out.vtu
$T export-smsh export $PWD/out.smsh
ls -la out.*
