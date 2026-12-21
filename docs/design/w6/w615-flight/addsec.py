#!/usr/bin/env python3
"""Append a results subsection to ../w615-flight.md from results/<g>-all.md. usage: addsec.py g "title" "command note" "reading" """
import sys
g, title, note, reading = sys.argv[1:5]
t = open(f"results/{g}-all.md").read().split("## First failing line", 1)[0].split("\n", 2)[2]
doc = open("../w615-flight.md").read()
doc += f"\n### 7{ {'a':'a','b':'b','c':'c','d':'d'}[g] }. {title}\n\n{note}\n\n" + t.replace("Columns per rule:", "Columns:") + f"\nReading. {reading}\n"
open("../w615-flight.md", "w").write(doc)
