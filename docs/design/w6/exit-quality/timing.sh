#!/bin/zsh
# Q3: prefix scripts, run one after the other (user CPU seconds and load are in each log).
# T0 import; T1 + size and axial intervals; T2 + mesh.auto (plan and dry run); T3 + mesh.run; T4 + validate; T5 + quality;
# X1 explicit schemes, no mesh.auto, then mesh.run (what the dry run costs = T3 - X1 minus nothing else)
here=${0:A:h}
W=${W:-/private/tmp/claude-501/s/606246766085/scratchpad/exitq/mini}
$here/q.sh T0 > $W/o_T0.txt 2>&1
$here/q.sh T1 size_thick_z.txt > $W/o_T1.txt 2>&1
$here/q.sh T2 size_thick_z.txt auto_default.smesh > $W/o_T2.txt 2>&1
$here/q.sh T3 size_thick_z.txt auto_default.smesh t_run.smesh > $W/o_T3.txt 2>&1
$here/q.sh T4 size_thick_z.txt auto_default.smesh t_run.smesh t_val.smesh > $W/o_T4.txt 2>&1
$here/q.sh T5 size_thick_z.txt auto_default.smesh t_run.smesh t_val.smesh t_q.smesh > $W/o_T5.txt 2>&1
$here/q.sh X1 size_thick_z.txt sel.smesh e_explicit.smesh t_run.smesh > $W/o_X1.txt 2>&1
