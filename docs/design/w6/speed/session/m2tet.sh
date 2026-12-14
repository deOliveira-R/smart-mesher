#!/bin/zsh
# replay cost up to each node: move HEAD to the node, time `status`, move back
cd /private/tmp/claude-501/s/606246766085/scratchpad/w6s-session
export SM=$(cat smpath) PROJ=$PWD/projtet TMPD=$PWD RAYON_NUM_THREADS=${RAYON_NUM_THREADS:-1}
T=./timed.sh
uptime
for f in $(ls projtet/timeline/ops | cut -c1-4); do
  n=$(ls projtet/timeline/ops | grep "^$f" | sed 's/.toml//')
  $SM -p $PROJ checkout $n > /dev/null 2>&1
  cat projtet/.cache/HEAD
  $T "status@${n:0:8}" status
done
$SM -p $PROJ checkout main > /dev/null 2>&1
$T "status@main" status
