#!/bin/zsh
# usage: runall.sh <deck dir> <hex|wedge> <threads>   -> <dir>/<kind>.smesh and ../instr-<dir>-<kind>-t<threads>.log
source /private/tmp/claude-501/s/606246766085/scratchpad/w6s-hex/env.sh
cd $W/$1
if [ $2 = wedge ]; then sz=$EA/size_thick_z_wedge.txt; else sz=$EA/size_thick_z.txt; fi
python3 $EA/mk.py $2 "$(cat $sz)" default $EA/post.txt
echo "uptime: $(uptime)" > $W/instr-$1-$2-t$3.log
RAYON_NUM_THREADS=$3 python3 $EA/stagerun.py . $2.smesh $SM 1500 2>&1 | grep -v "prints:" >> $W/instr-$1-$2-t$3.log
echo "uptime after: $(uptime)" >> $W/instr-$1-$2-t$3.log
