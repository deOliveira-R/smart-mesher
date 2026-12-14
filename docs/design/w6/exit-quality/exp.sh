#!/bin/zsh
# usage: exp.sh <experiment>...   runs e_<experiment>.smesh on the mini (size_thick_z, face classes, the experiment,
# mesh.auto default, run_info, dump), one q.sh process per experiment, all at once. Output in $W/o_<experiment>.txt.
here=${0:A:h}
W=${W:-/private/tmp/claude-501/s/606246766085/scratchpad/exitq/mini}
for e in "$@"; do
  $here/q.sh e_$e size_thick_z.txt sel.smesh e_$e.smesh auto_default.smesh run_info.smesh dump.smesh > $W/o_$e.txt 2>&1 &
done
wait
