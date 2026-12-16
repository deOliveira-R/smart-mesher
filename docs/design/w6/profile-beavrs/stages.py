#!/usr/bin/env python3
"""Print the stage rows of a leg's prof.txt: stages.py prof.txt [more rows regex]
Rows: name, wall s, cpu s, n; then the peak RSS and the last PROFP line."""
import re, sys
keep = re.compile(r"^(op\.apply:|query:|t:|plan\.(run_total|refresh_copies0|edge_goals_wall|plan_volumes|plan_faces|sizing_constraints|solve)|loop\.|gen\.(wave_wall|merge)|goal\.(evals|capped|cost)|classes\.)" + (("|" + sys.argv[2]) if len(sys.argv) > 2 else ""))
hwm = {}
for l in open(sys.argv[1]):
    p = l.split()
    if p and p[0] == "PROFS" and keep.match(p[1]):
        print(f"{p[1]:46} wall {float(p[3]):9.2f} cpu {float(p[5]):9.2f} n {p[7]}")
    elif p and p[0] == "PROFM":
        hwm[p[1]] = int(p[3])
    elif p and p[0] in ("PROFP", "PROFO"):
        print(l.rstrip())
print("peak RSS GB at the end of each op:", {k.replace('op.apply:', ''): round(v / 1e6, 2) for k, v in hwm.items() if k.startswith('op.apply:')})
