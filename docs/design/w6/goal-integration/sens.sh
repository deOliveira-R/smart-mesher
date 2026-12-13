#!/bin/bash
# usage: sens.sh deck  -> plans with the reference goals shifted by +-eps
cd /private/tmp/claude-501/s/606246766085/scratchpad/w61-goal
d=$1
for e in 0.001 0.003 0.01 0.03 0.1 0.3; do
  for sg in + -; do
    python3 run1.py $d "pert:${sg}${e}" > /dev/null
  done
done
python3 - $d <<'EOF'
import sys, os
d = sys.argv[1]
def solved(p):
    blocks = []
    for l in open(p):
        if l.startswith("SOLVE"): blocks.append({})
        else:
            _, e, n = l.split(); blocks[-1][e] = int(n)
    return blocks
ref = solved(f"{d}/s.txt.ref")
out = []
for e in ["0.001", "0.003", "0.01", "0.03", "0.1", "0.3"]:
    row = []
    for sg in "+-":
        s = solved(f"{d}/s.txt.pert_{sg}{e}")
        row.append(sum(1 for x, y in zip(ref, s) for k in x if x[k] != y[k]))
    out.append(f"{e}: +{row[0]} -{row[1]}")
print(d, "edges changed by a shift of the reference goals:", "; ".join(out))
EOF
