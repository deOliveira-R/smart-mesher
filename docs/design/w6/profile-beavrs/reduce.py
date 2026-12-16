#!/usr/bin/env python3
"""Reduce a (possibly 300 MB) `smesh --json run` output to prints, op diagnostics, error and state.
usage: reduce.py out.json PRINTS.txt > reduced.json   (the print lines go to PRINTS.txt)"""
import json, sys
try:
    j = json.load(open(sys.argv[1]))
except Exception as e:
    print(json.dumps({"no_json": str(e)})); raise SystemExit
err = j.get("error")
if isinstance(err, dict):
    err = {k: str(v)[:1500] for k, v in err.items()}
elif err is not None:
    err = str(err)[:3000]
r = {"state": j.get("state"), "error": err, "prints": [], "ops": []}
events = j.get("events")
if events is None and isinstance(j.get("error"), dict):
    events = (j["error"].get("data") or {}).get("events", [])
for e in events or []:
    if e.get("event") == "print":
        r["prints"].append(e["text"])
    elif e.get("event") == "op":
        d = e.get("delta") or {}
        r["ops"].append({"op": e.get("op"), "diagnostics": [{k: (str(v)[:600]) for k, v in x.items()} for x in d.get("diagnostics", [])],
                         "created": len(d.get("created", []) or [])})
open(sys.argv[2], "w").write("\n".join(r.pop("prints")) + "\n")
print(json.dumps(r))
