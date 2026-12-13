#!/bin/zsh
# usage: run.sh <deck: mini|a17> <name> <size-stmt> <strategy> [post] [timeout_s]
# Writes <name>.smesh into the deck work dir, runs it with the release binary (goal tol 1e-4), logs to <name>.log.
# Needs SM_BIN (the smesh release binary) and W (a work dir holding mini/ and a17/ with the deck xml).
set -e
deck=$1; name=$2; size=$3; strat=$4; post=${5:-}; to=${6:-1200}
here=${0:A:h}
cd $W/$deck
python3 $here/mk.py $name "$size" $strat "$post"
SM_PROF_GOAL_TOL=${SM_PROF_GOAL_TOL:-1e-4} python3 $here/stagerun.py . $name.smesh $SM_BIN $to 2>&1 | tee $name.log
