#!/bin/zsh
# usage: envrun.sh <smesh-bin> <deck> <threads> <ENVVAR or -> ...   one run_import.py per ENVVAR (set to 1; "-" = none).
# For the throwaway prototype patches that read SM_PROTO_LIN (lineage) and SM_PROTO_SCAN (replace_curve scans).
export W=${W:-/private/tmp/claude-501/s/606246766085/scratchpad/w6s-import}
export SM_REFCORPUS_DIR=${SM_REFCORPUS_DIR:-$HOME/.cache/smart-mesh/refcorpus}
bin=$1; deck=$2; thr=$3; shift 3
for v in "$@"; do
  echo "env $v"
  if [ "$v" = "-" ]; then RAYON_NUM_THREADS=$thr python3 ${0:A:h}/run_import.py $bin $deck
  else env $v=1 RAYON_NUM_THREADS=$thr python3 ${0:A:h}/run_import.py $bin $deck; fi
done
