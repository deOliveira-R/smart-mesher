import sys, os, subprocess, shutil, json, math, resource, re
# usage: h2.py <outdir> <binary> ... ; replicates intake row fx-ref_mini3x3_h2 and adds quality
src = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../../../crates/sm-csgio/tests/fixtures/openmc/ref_mini3x3_h2")
out, binary = sys.argv[1:3]
os.makedirs(out, exist_ok=True)
for f in ("geometry.xml", "materials.xml"):
    shutil.copy(os.path.join(src, f), out)
head = ('let gs = session.stage("geometry.xml")\nlet ms = session.stage("materials.xml")\n'
        'let imp = model.import_openmc(geometry: {sha256: gs.sha256}, materials: {sha256: ms.sha256})\n'
        'print "counts", count(all vertices), count(all edges), count(all faces), count(all volumes)\n')
vol = ('for v in all volumes {\n  let me = model.measure(entity: v)\n  print "bb", me.bbox.lo[0], me.bbox.lo[1], me.bbox.lo[2], me.bbox.hi[0], me.bbox.hi[1], me.bbox.hi[2]\n}\n')
open(os.path.join(out, "a.smesh"), "w").write(head + vol)
def run(script):
    r = subprocess.run([binary, "--json", "run", script], cwd=out, capture_output=True, text=True)
    j = json.loads(r.stdout)
    return [e["text"] for e in j.get("events", []) if e.get("event") == "print"], j
pr, _ = run("a.smesh")
bbs = [list(map(float, l.split()[1:])) for l in pr if l.startswith("bb ")]
lo = [min(b[i] for b in bbs) for i in range(3)]
hi = [max(b[i + 3] for b in bbs) for i in range(3)]
small = min(min(b[i + 3] - b[i] for i in range(3)) for b in bbs)
d = math.sqrt(sum((hi[i] - lo[i]) ** 2 for i in range(3)))
tol, hm = small / 200.0, d / 8.0
body = (f'mesh.default_size(function: "thickness", params: {{tol: {tol!r}, h_max: {hm!r}, k: 0.25}})\n'
        'let au = mesh.auto(strategy: "tet")\nlet m = mesh.run(targets: all volumes)\nlet mi = mesh.info(mesh: m.mesh[0])\nprint "cells", mi.cells\n'
        'print "hashes", mi.topology_hash, mi.geometry_hash\n'
        'let tv = mesh.validate(mesh: m.mesh[0])\nprint "valid", tv.valid, tv.total\n'
        'let q = mesh.quality(mesh: m.mesh[0], profile: "openfoam")\n'
        'for mt in q.metrics {\n  print "metric", mt.metric, "count", mt.count, "mean", mt.summary.mean, "min", mt.summary.min, "max", mt.summary.max, "warn", mt.n_warn, "fail", mt.n_fail\n}\n'
        'let p = mesh.to_poly(mesh: m.mesh[0])\nlet pi = mesh.info(mesh: p.mesh[0])\nprint "poly", pi.cells\n'
        'let pq = mesh.quality(mesh: p.mesh[0], profile: "openfoam")\n'
        'for mt in pq.metrics {\n  print "polymetric", mt.metric, "count", mt.count, "mean", mt.summary.mean, "min", mt.summary.min, "max", mt.summary.max, "warn", mt.n_warn, "fail", mt.n_fail\n}\n')
open(os.path.join(out, "b.smesh"), "w").write(head + body)
r0 = resource.getrusage(resource.RUSAGE_CHILDREN)
pr, j = run("b.smesh")
r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
print(f"tol {tol!r} h_max {hm!r} user {r1.ru_utime - r0.ru_utime:.1f}s")
for l in pr:
    if not l.startswith("bb"):
        print(l)
if "error" in j:
    print("ERROR", str(j["error"])[:300])
