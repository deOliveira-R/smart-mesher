#!/bin/zsh
# usage: samp.sh <dir> <script> <label> [sample_seconds]   (env SM = release smesh binary, OUT = log dir)
# Runs `smesh run <script>` in <dir>, samples it with macOS sample (1 ms), reports user CPU.
d=$1; s=$2; l=$3; secs=${4:-60}
cd $d
( /usr/bin/time -l $SM --json run $s > $OUT/$l.out 2> $OUT/$l.time ) &
sleep 1
pid=$(pgrep -n -f "smesh --json run $s")
sample $pid $secs 1 -file $OUT/$l.sample.txt > /dev/null 2>&1
wait
grep -E "user|real|maximum resident" $OUT/$l.time
