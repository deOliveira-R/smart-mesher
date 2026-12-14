#!/bin/zsh
# usage: q.sh <name> <part>...  concatenates head.smesh + parts into $W/<name>.smesh, runs it, logs to $W/<name>.log
# env: SM_BIN (smesh release binary), W (work dir holding geometry.xml and materials.xml), TO (timeout s)
here=${0:A:h}
SM_BIN=${SM_BIN:-${here:h:h:h:h}/target/release/smesh}
W=${W:-/private/tmp/claude-501/s/606246766085/scratchpad/exitq/mini}
name=$1; shift
cd $W
cat $here/head.smesh > $name.smesh
for p in "$@"; do cat $here/$p >> $name.smesh; echo >> $name.smesh; done
echo "load: $(uptime | sed 's/.*load/load/')" | tee $name.log
python3 $here/stagerun.py . $name.smesh $SM_BIN ${TO:-1200} 2>&1 | tee -a $name.log
