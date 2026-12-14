#!/bin/zsh
# replay cost up to each node: move HEAD to the node, time `status`, move back
cd /private/tmp/claude-501/s/606246766085/scratchpad/w6s-session
export SM=$(cat smpath) PROJ=$PWD/proj TMPD=$PWD RAYON_NUM_THREADS=${RAYON_NUM_THREADS:-1}
T=./timed.sh
uptime
for f in 4016 12eb c11c 5f2e 75d7; do
  n=$(ls proj/timeline/ops | grep "^$f" | sed 's/.toml//')
  $SM -p $PROJ checkout $n > /dev/null 2>&1
  cat proj/.cache/HEAD
  $T "status@${n:0:8}" status
done
$SM -p $PROJ checkout main > /dev/null 2>&1
$T "status@main" status
