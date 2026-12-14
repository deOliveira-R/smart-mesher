#!/bin/zsh
# usage: proto.sh <smesh-bin> <deck> <threads> <modes...>   runs run_import.py with SM_PROTO=<mode> for each mode.
# SM_PROTO is read by the throwaway prototype patches (uncommitted); see import.md.
export W=${W:-/private/tmp/claude-501/s/606246766085/scratchpad/w6s-import}
export SM_REFCORPUS_DIR=${SM_REFCORPUS_DIR:-$HOME/.cache/smart-mesh/refcorpus}
bin=$1; deck=$2; thr=$3; shift 3
for m in "$@"; do
  echo "proto $m"
  rm -f $W/proto-$deck-$m.log
  SM_PROTO_LOG=$W/proto-$deck-$m.log SM_PROTO=$m RAYON_NUM_THREADS=$thr python3 ${0:A:h}/run_import.py $bin $deck
  tail -1 $W/proto-$deck-$m.log 2>/dev/null
done
