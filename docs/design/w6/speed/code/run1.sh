#!/bin/zsh
# usage: run1.sh <dir> <script> <label> [threads]   env SM
export RAYON_NUM_THREADS=${4:-1} SM_REFCORPUS_DIR=/Users/rodrigo/.cache/smart-mesh/refcorpus
O=/private/tmp/claude-501/s/606246766085/scratchpad/w6s-code
cd $1
/usr/bin/time -l $SM --json run $2 > $O/$3.out 2> $O/$3.err
grep -E "^(M?CNT)" $O/$3.err | tail -2
grep -E " real " $O/$3.err
python3 - <<PY
import json
j=json.load(open("$O/$3.out"))
print([e['text'][:80] for e in j['events'] if e.get('event')=='print' and (e['text'].startswith('hashes') or e['text'].startswith('cells'))])
PY
