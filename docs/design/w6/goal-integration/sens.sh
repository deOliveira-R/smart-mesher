#!/bin/bash
# usage: sens.sh deck  -> plans with the reference goals shifted by +-eps (all one sign, and sign alternating)
cd /private/tmp/claude-501/s/606246766085/scratchpad/w61-goal
d=$1
for e in 0.0001 0.001 0.003 0.01 0.03 0.1 0.3; do
  for sg in + -; do
    python3 run1.py $d "pert:${sg}${e}" > /dev/null
  done
  python3 run1.py $d "pertalt:${e}" > /dev/null
done
python3 sensout.py $d
