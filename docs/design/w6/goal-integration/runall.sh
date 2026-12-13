#!/bin/bash
# usage: runall.sh deck "<methods for plan runs>" "<methods for the goal dump>"
cd /private/tmp/claude-501/s/606246766085/scratchpad/w61-goal
d=$1; PLANS=$2; ALL=$3
rm -f $d/*.txt.*
python3 run1.py $d ref $ALL
for s in $PLANS; do python3 run1.py $d $s; done
python3 analyze.py $d
