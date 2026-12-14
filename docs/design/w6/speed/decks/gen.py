#!/usr/bin/env python3
"""Rebuild the two scripts of an intake row (import, mesh) as milestone_w5_intake.rs writes them.
usage: gen.py <row-id> <out-dir> <smesh-binary>   (needs SM_REFCORPUS_DIR; runs the import once for the box)"""
import json, os, shutil, subprocess, sys, math
rid, out, smesh = sys.argv[1:4]
repo = os.path.abspath(os.path.join(os.path.dirname(__file__), "../../../../.."))
corpus = os.environ.get("SM_REFCORPUS_DIR", os.path.expanduser("~/.cache/smart-mesh/refcorpus"))
r = next(x for x in json.load(open(f"{repo}/tools/intake/manifest.json"))["rows"] if x["id"] == rid)
VOL = 'for v in all volumes {\n  let me = model.measure(entity: v)\n  print "vol", me.volume\n  print "bb", me.bbox.lo[0], me.bbox.lo[1], me.bbox.lo[2], me.bbox.hi[0], me.bbox.hi[1], me.bbox.hi[2]\n}\n'
root = f"{repo}/{r['src'][5:]}" if r["src"].startswith("repo:") else f"{corpus}/{r['src'][7:]}"
def find(d, n):
    if os.path.isfile(f"{d}/{n}"): return f"{d}/{n}"
    for s in sorted(os.listdir(d)):
        if os.path.isdir(f"{d}/{s}"):
            f = find(f"{d}/{s}", n)
            if f: return f
g = "model.xml" if r["kind"] == "model_xml" else "geometry.xml"
os.makedirs(out, exist_ok=True)
gp = f"{root}/model.xml" if r["kind"] == "model_xml" else find(root, "geometry.xml")
shutil.copy(gp, f"{out}/{g}")
has_m = r["kind"] != "model_xml" and os.path.isfile(os.path.dirname(gp) + "/materials.xml")
if has_m: shutil.copy(os.path.dirname(gp) + "/materials.xml", f"{out}/materials.xml")
def lit(v):
    if isinstance(v, bool): return str(v).lower()
    if isinstance(v, dict): return "{" + ", ".join(f"{k}: {lit(x)}" for k, x in v.items()) + "}"
    if isinstance(v, list): return "[" + ", ".join(map(lit, v)) + "]"
    return json.dumps(v)
head = f'let gs = session.stage("{g}")\n' + ('let ms = session.stage("materials.xml")\n' if has_m else "")
o = f", options: {lit(r['options'])}" if r.get("options") else ""
head += f'let imp = model.import_openmc(geometry: {{sha256: gs.sha256}}{", materials: {sha256: ms.sha256}" if has_m else ""}{o})\n'
head += 'print "counts", count(all vertices), count(all edges), count(all faces), count(all volumes)\n'
open(f"{out}/import.smesh", "w").write(head + VOL)
if r.get("mesh"):
    m = r["mesh"]; z = m["sizing"]
    p = subprocess.run([smesh, "--json", "run", "import.smesh"], cwd=out, capture_output=True, text=True)
    ev = json.loads(p.stdout).get("events", [])
    bbs = [list(map(float, e["text"][3:].replace(",", " ").split())) for e in ev if e.get("event") == "print" and e["text"].startswith("bb ")]
    lo = [min(b[i] for b in bbs) for i in range(3)]; hi = [max(b[i + 3] for b in bbs) for i in range(3)]
    d = math.sqrt(sum((hi[i] - lo[i]) ** 2 for i in range(3))); small = min(min(b[i + 3] - b[i] for i in range(3)) for b in bbs)
    s = head + m.get("pre", "") + ("\n" if m.get("pre") else "")
    if z.get("fn"):
        k = f", k: {z['k']!r}" if "k" in z else ""
        s += f'mesh.default_size(function: "{z["fn"]}", params: {{tol: {z.get("tol", small / 200)!r}, h_max: {z.get("h_max", d / 8)!r}{k}}})\n'
    elif "size" in z:
        s += f"mesh.size(targets: all volumes, size: {z['size']!r})\n"
    s += 'let au = mesh.auto(strategy: "tet")\nlet m = mesh.run(targets: all volumes)\nlet mi = mesh.info(mesh: m.mesh[0])\nprint "cells", mi.cells\n'
    s += 'let vc = mesh.volume_check()\nprint "vc", vc.total_mesh_volume, vc.total_model_volume\nlet tv = mesh.validate(mesh: m.mesh[0])\nprint "valid", tv.valid, tv.total\n'
    s += 'let p = mesh.to_poly(mesh: m.mesh[0])\nlet pi = mesh.info(mesh: p.mesh[0])\nprint "poly", pi.cells\nlet pv = mesh.validate(mesh: p.mesh[0])\nprint "pvalid", pv.valid, pv.total\n'
    open(f"{out}/mesh.smesh", "w").write(s)
