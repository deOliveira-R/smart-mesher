#!/bin/bash
# usage: runfull.sh deck "<methods for plan runs>" "<methods for the goal dump>" [sens]
# stage 1: reference + methods + plan runs; stage 2: dense uniform Gauss on the most refined and the
# half-integer-nearest edges (independent of the adaptive code); then analysis and sensitivity.
cd /private/tmp/claude-501/s/606246766085/scratchpad/w61-goal
d=$1; PLANS=$2; ALL=$3
rm -f $d/*.txt.*
python3 run1.py $d ref $ALL
for s in $PLANS; do python3 run1.py $d $s; done
EDGES=$(python3 analyze.py $d | grep ^DENSE_EDGES | cut -d' ' -f2)
cp $d/d.txt.ref $d/d.txt.keep
SM_DENSE_EDGES=$EDGES python3 run1.py $d ref dense:4096 | cut -c1-120
cat $d/d.txt.keep $d/d.txt.ref > $d/d.txt.both
mv $d/d.txt.both $d/d.txt.ref
python3 analyze.py $d
if [ "$4" = sens ]; then bash sens.sh $d; fi
