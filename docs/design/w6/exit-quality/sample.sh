#!/bin/zsh
# usage: sample.sh <script in $W> <seconds>: runs `smesh run` on it and samples the process (macOS `sample`, 10 ms) into $W/<script>.sample.txt
here=${0:A:h}
SM_BIN=${SM_BIN:-${here:h:h:h:h}/target/release/smesh}
W=${W:-/private/tmp/claude-501/s/606246766085/scratchpad/exitq/mini}
cd $W
$SM_BIN run $1 > $1.sample.out 2>&1 &
pid=$!
sleep 0.5
sample $pid $2 10 -file $1.sample.txt > /dev/null 2>&1
wait $pid
echo "load: $(uptime | sed 's/.*load/load/')"
