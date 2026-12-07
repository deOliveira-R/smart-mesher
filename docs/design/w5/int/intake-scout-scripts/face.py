import re
import drive

m = [x for x in drive.models() if x["id"] == "openmc-pin"][0]
for fid in (18,):
    s = drive.omc_head() + f"let me = model.measure(entity: Face#{fid})\nprint \"face\", me\n"
    r = drive.run("openmc-pin", m["files"], "face", s)
    print(fid, r["ok"], r["prints"][-1:] if r["ok"] else r["msg"][:300])
# 0.06 / 0.08 uniform sizes on fx-pin
m = [x for x in drive.models() if x["id"] == "fx-pin"][0]
for sz in (0.06, 0.08):
    r = drive.run("fx-pin", m["files"], "sens3", drive.omc_head() + f"mesh.size(targets: all volumes, size: {sz})\n" + drive.mesh_tail("tet", True))
    mm = re.search(r"(\w+) failed on (\w+)\(\w+#\d+\) \((\w+)\): ([^\"\\]*)", r["msg"] or "")
    print(sz, r["ok"], r["time"], [p for p in r["prints"] if p.startswith(("poly", "pvalid"))], mm.groups() if mm else "")
