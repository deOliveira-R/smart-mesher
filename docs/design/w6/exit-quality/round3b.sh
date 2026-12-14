#!/bin/zsh
# round 3b: base_loc and m8_loc again with the fixed interval dump, then the Q3 timing prefixes one after the other
here=${0:A:h}
W=${W:-/private/tmp/claude-501/s/606246766085/scratchpad/exitq/mini}
$here/q.sh base_loc size_thick_z.txt auto_default.smesh t_run.smesh q_loc.smesh dump_int.smesh > $W/o_base_loc.txt 2>&1 &
$here/q.sh m8_loc size_thick.txt auto_default.smesh t_run.smesh q_loc.smesh dump_int.smesh > $W/o_m8_loc.txt 2>&1 &
wait
$here/timing.sh
