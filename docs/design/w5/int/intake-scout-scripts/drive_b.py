"""Second pass: unbounded decks re-imported with options.bounds, and the example decks with materials fixed."""
import json, os, re, sys
from concurrent.futures import ThreadPoolExecutor
import drive

res = json.load(open(sys.argv[1]))
out = sys.argv[2]
ms = {m["id"]: m for m in drive.models()}
todo = []
for k, v in res.items():
    r = v.get("import")
    if r and not r["ok"] and "csg.unbounded" in (r["msg"] or ""):
        todo.append(k)
    elif k == "ex-sphere_with_shielded_pocket":
        todo.append(k)


def bounds_of(msg):
    m = re.search(r"derived from the cells are \[(.*?)\] to \[(.*?)\]", msg or "")
    if not m:
        return None
    lo = [float(x) for x in m.group(1).split(",")]
    hi = [float(x) for x in m.group(2).split(",")]
    for i in range(3):
        fin = [abs(x) for x in lo + hi if abs(x) != float("inf")]
        big = 10.0 if i == 2 else max(12.0, 1.5 * (max(fin) if fin else 1.0))
        if lo[i] == float("-inf"):
            lo[i] = -big
        if hi[i] == float("inf"):
            hi[i] = big
    return lo + hi


def one(k):
    m = ms[k]
    r = res[k]
    R = dict(id=k, kind="openmc", src=m["src"])
    b = bounds_of(r["import"]["msg"]) if "csg.unbounded" in (r["import"]["msg"] or "") else None
    R["bounds"] = b
    head = drive.omc_head(b)
    files = m["files"]
    R["import"] = drive.run(k, files, "b_import", head)
    R["mesh"] = drive.run(k, files, "b_mesh", head + drive.mesh_tail("default", False))
    R["poly"] = drive.run(k, files, "b_poly", head + drive.mesh_tail("tet", True))
    if R["import"]["ok"]:
        R["bbox"] = drive.run(k, files, "b_bbox", head + drive.bbox_tail())
        if R["bbox"]["ok"]:
            R["diag"] = drive.diag_of(R["bbox"])
            R["poly_curv"] = drive.run(k, files, "b_poly_curv", head + drive.curv_tail(R["diag"]) + drive.mesh_tail("tet", True))
    return R


r2 = {}
with ThreadPoolExecutor(3) as ex:
    for R in ex.map(one, todo):
        r2[R["id"]] = R
        json.dump(r2, open(out, "w"), indent=1)
        print("done", R["id"], flush=True)
