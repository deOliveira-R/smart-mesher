#!/bin/zsh
# round 3: localisation with the lowered-limit quality calls and the planned intervals, on m6a (size_thick_z) and m8 (size_thick),
# and the orth variant of m8
here=${0:A:h}
W=${W:-/private/tmp/claude-501/s/606246766085/scratchpad/exitq/mini}
$here/q.sh base_loc size_thick_z.txt auto_default.smesh t_run.smesh q_loc.smesh dump_int.smesh > $W/o_base_loc.txt 2>&1 &
$here/q.sh m8_loc size_thick.txt auto_default.smesh t_run.smesh q_loc.smesh dump_int.smesh > $W/o_m8_loc.txt 2>&1 &
$here/q.sh m8_orth size_thick.txt sel.smesh e_orth.smesh auto_default.smesh t_run.smesh q_loc.smesh > $W/o_m8_orth.txt 2>&1 &
wait
