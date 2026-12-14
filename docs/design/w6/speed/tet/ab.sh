#!/bin/zsh
# usage: ab.sh <script> <threads> <rounds> <binA> <binB> [binC ...]
# Paired runs of the binaries on the same script (A B C A B C ...). Load on this laptop varies 3x, so the
# figure to read is `instructions retired` (from /usr/bin/time -l, Apple silicon), not seconds.
setopt nobgnice
D=${D:-/private/tmp/claude-501/s/606246766085/scratchpad/w6s-tet/n2z0.5}
cd $D
export RAYON_NUM_THREADS=$2
rounds=$3; shift 3
log=ab_${${0:t}%.sh}_$$.log
for r in $(seq 1 $rounds); do
  i=0
  for bin in "$@"; do
    i=$((i+1))
    tag=ab_${i}_r$r
    export SM_PROF_FILE=$D/$tag.tet.txt; rm -f $SM_PROF_FILE
    /usr/bin/time -l $bin --json run $S > $tag.json 2> $tag.err
    echo "$tag $(basename $bin) $(grep -E 'instructions retired|cycles elapsed|user' $tag.err | tr -s ' ' | tr '\n' ' ')" >> $D/ab.log
    grep -E 'PROF op mesh\.(auto|run|to_poly|validate|quality)' $tag.err | tr '\n' ' ' >> $D/ab.log
    python3 -c "
import json
j=json.load(open('$tag.json'))
print([e['text'][:40] for e in j.get('events',[]) if e.get('event')=='print' and e['text'].startswith(('hashes','poly'))])" >> $D/ab.log
    grep -c 'PROF smooth' $tag.tet.txt 2>/dev/null >> $D/ab.log
  done
done
echo finished >> $D/ab.log
