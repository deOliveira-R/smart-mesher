#!/bin/zsh
# round 4: the moderator split by webcut (E8), map and submap on the fuel discs (E9, E10)
here=${0:A:h}
W=${W:-/private/tmp/claude-501/s/606246766085/scratchpad/exitq/mini}
printf '// E9: map forced on the fuel and guide tube discs\nmesh.scheme(targets: fuel | gtin, scheme: "map")\n' > $here/e_mapdisc.smesh
printf '// E10: submap forced on the fuel and guide tube discs\nmesh.scheme(targets: fuel | gtin, scheme: "submap")\n' > $here/e_submapdisc.smesh
$here/q.sh e_split e_split.smesh size_thick_z.txt auto_default.smesh run_info.smesh dump.smesh > $W/o_split.txt 2>&1 &
$here/q.sh e_mapdisc size_thick_z.txt sel.smesh e_mapdisc.smesh auto_default.smesh run_info.smesh > $W/o_mapdisc.txt 2>&1 &
$here/q.sh e_submapdisc size_thick_z.txt sel.smesh e_submapdisc.smesh auto_default.smesh run_info.smesh > $W/o_submapdisc.txt 2>&1 &
wait
