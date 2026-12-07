import json, os
import drive

m = [x for x in drive.models() if x["id"] == "fx-pin"][0]
files = m["files"]
head = drive.omc_head()
V = {
    "curv tol.0025 hmax2 (w4_poly settings, no intervals)": 'mesh.size(targets: all volumes, size: 2.0)\nmesh.default_size(function: "curvature", params: {tol: 0.0025, h_max: 2.0})\n',
    "curv tol.004 hmax2.5": 'mesh.default_size(function: "curvature", params: {tol: 0.004, h_max: 2.5})\n',
    "curv tol.004 hmax0.5": 'mesh.default_size(function: "curvature", params: {tol: 0.004, h_max: 0.5})\n',
    "curv tol.004 hmax0.2": 'mesh.default_size(function: "curvature", params: {tol: 0.004, h_max: 0.2})\n',
    "uniform size 0.1": 'mesh.size(targets: all volumes, size: 0.1)\n',
    "uniform size 0.3": 'mesh.size(targets: all volumes, size: 0.3)\n',
    "uniform size 1.0": 'mesh.size(targets: all volumes, size: 1.0)\n',
}
for name, tail in V.items():
    r = drive.run("fx-pin", files, "sens", head + tail + drive.mesh_tail("tet", True))
    last = [p for p in r["prints"] if p.startswith(("poly", "mesh", "valid", "pvalid", "stage"))][-3:]
    print(name, "|", r["ok"], r["time"], last, "" if r["ok"] else (r["msg"] or "")[:20])
    import re
    if not r["ok"]:
        mm = re.search(r"(\w+) failed on (\w+)\(\w+#\d+\) \((\w+)\): ([^\"\\]*)", r["msg"] or "")
        print("   ", mm.groups() if mm else (r["msg"] or "")[:200])
