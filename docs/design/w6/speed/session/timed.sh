#!/bin/zsh
# usage: timed.sh <label> <smesh args...>
# env: SM (smesh binary), PROJ (project dir), TMPD (scratch dir), RAYON_NUM_THREADS
# Prints user/sys CPU seconds, real seconds and max RSS of one CLI call under -p $PROJ.
label=$1; shift
/usr/bin/time -l -o $TMPD/tm.txt $SM -p $PROJ "$@" > $TMPD/out.txt 2> $TMPD/err.txt
rc=$?
u=$(awk '/ user /{print $3}' $TMPD/tm.txt)
s=$(awk '/ sys /{print $5}' $TMPD/tm.txt)
r=$(awk '/ real /{print $1}' $TMPD/tm.txt)
m=$(awk '/maximum resident/{print $1}' $TMPD/tm.txt)
echo "$label rc=$rc user=$u sys=$s real=$r rss_mb=$((m/1048576))"
