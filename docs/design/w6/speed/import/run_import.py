#!/usr/bin/env python3
"""usage: run_import.py <smesh-bin> <deck> [defeature] -> user/sys CPU seconds and wall of `smesh --json run`.
Makes the script (stage + import [+ defeature]) in $W/<deck>. Env SM_REFCORPUS_DIR, W (work dir)."""
import sys, os, subprocess, time, resource, json, shutil
binp, deck = sys.argv[1:3]
defeat = len(sys.argv) > 3
R = os.environ.get("SM_REFCORPUS_DIR", os.path.expanduser("~/.cache/smart-mesh/refcorpus"))
W = os.environ["W"]
d = os.path.join(W, deck); os.makedirs(d, exist_ok=True)
src = os.path.join(R, deck)
for f in os.listdir(src): shutil.copy(os.path.join(src, f), d)
if deck.startswith("step"):
    rep = ', repair: "tolerant"' if deck.endswith(("open-shell", "tol-edge")) else ''
    s = f'let s = session.stage("{deck}.step")\nlet imp = model.import_step(source: {{sha256: s.sha256}}{rep})\n'
else:
    s = 'let gs = session.stage("geometry.xml")\nlet ms = session.stage("materials.xml")\nlet imp = model.import_openmc(geometry: {sha256: gs.sha256}, materials: {sha256: ms.sha256})\n'
s += 'print "counts", count(all vertices), count(all edges), count(all faces), count(all volumes)\n'
if defeat: s += 'let dn = model.defeature()\n'
s += 'for v in all volumes {\n  let me = model.measure(entity: v)\n  print "vol", me.volume\n}\n'
open(os.path.join(d, "t.smesh"), "w").write(s)
r0 = resource.getrusage(resource.RUSAGE_CHILDREN); t0 = time.time()
p = subprocess.run([binp, "--json", "run", "t.smesh"], cwd=d, capture_output=True, text=True)
r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
pr = ""
try:
    j = json.loads(p.stdout); pr = [e["text"] for e in j.get("events", []) if e.get("event") == "print"]
    if "error" in j: pr.append("ERR " + str(j["error"])[:120])
except Exception: pr = p.stdout[:100]
import hashlib
last = [l for l in p.stderr.splitlines() if l.startswith('PROTO')][-1:]
h = hashlib.sha256(json.dumps(pr).encode()).hexdigest()[:12]
print(f"{deck}{' +defeature' if defeat else ''}\tuser {r1.ru_utime-r0.ru_utime:.2f}\tsys {r1.ru_stime-r0.ru_stime:.2f}\twall {time.time()-t0:.2f}\tprints-sha {h}\t{str(pr)[:60]}\t{last}", flush=True)
