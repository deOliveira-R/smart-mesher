#!/bin/zsh
# round 2 of the mini experiments, run at once: m8 (no z hint), wedge (m11), pave without the guide tube water, rings 2,
# and the baseline again with the interval dump. Output: $W/<name>.log and <name>.smesh.prints.txt
here=${0:A:h}
W=${W:-/private/tmp/claude-501/s/606246766085/scratchpad/exitq/mini}
$here/q.sh m8 size_thick.txt auto_default.smesh run_info.smesh dump.smesh > $W/o_m8.txt 2>&1 &
$here/q.sh m11 size_thick_z_wedge.txt auto_default.smesh run_info.smesh dump.smesh > $W/o_m11.txt 2>&1 &
$here/q.sh e_pave2 size_thick_z.txt sel.smesh e_pave2.smesh auto_default.smesh run_info.smesh dump.smesh > $W/o_pave2.txt 2>&1 &
$here/q.sh e_rings2 size_thick_z.txt sel.smesh e_rings2.smesh auto_default.smesh run_info.smesh dump.smesh > $W/o_rings2.txt 2>&1 &
$here/q.sh base_int size_thick_z.txt auto_default.smesh run_info.smesh dump_int.smesh > $W/o_base_int.txt 2>&1 &
wait
