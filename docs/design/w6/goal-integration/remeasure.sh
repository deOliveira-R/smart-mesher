#!/bin/bash
# re-measure all four decks with the final estimator (hook binary smesh-meas)
cd /private/tmp/claude-501/s/606246766085/scratchpad/w61-goal
export SM_REFCORPUS_DIR=/Users/rodrigo/.cache/smart-mesh/refcorpus
NEWS="new:1e-2 new:1e-3 new:1e-4 new:1e-5"
run() {
  d=$1; OLD=$2
  PLANS="$OLD $NEWS"
  ALL="ref,$(echo $PLANS | tr ' ' ',')"
  bash runfull.sh $d "$PLANS" "$ALL" > $d.full2 2>&1
}
run mini "old:1e-10 old:1e-8 old:1e-6 old:1e-4"
run n3 "old:1e-10 old:1e-8 old:1e-6 old:1e-4"
run n5 "old:1e-10 old:1e-6 old:1e-4"
run a17 "old:1e-4 old:1e-6"
echo ALLDONE > remeasure.done
