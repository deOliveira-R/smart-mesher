import json, os
import drive

m = [x for x in drive.models() if x["id"] == "fx-pin"][0]
files = m["files"]
head = drive.omc_head()
V = {
    "uniform size 0.04": 'mesh.size(targets: all volumes, size: 0.04)\n',
    "uniform size 0.02": 'mesh.size(targets: all volumes, size: 0.02)\n',
}
for name, tail in V.items():
    r = drive.run("fx-pin", files, "sens", head + tail + drive.mesh_tail("tet", True))
    last = [p for p in r["prints"] if p.startswith(("poly", "mesh", "valid", "pvalid", "stage"))][-3:]
    print(name, "|", r["ok"], r["time"], last, "" if r["ok"] else (r["msg"] or "")[:20])
    import re
    if not r["ok"]:
        mm = re.search(r"(\w+) failed on (\w+)\(\w+#\d+\) \((\w+)\): ([^\"\\]*)", r["msg"] or "")
        print("   ", mm.groups() if mm else (r["msg"] or "")[:200])
