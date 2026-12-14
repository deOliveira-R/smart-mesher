import sys, os, subprocess, resource, time, json
# usage: ladder.py <smesh binary built with instrumentation.patch> <deckdir> <outdir> <route hex|wedge> <stage> [threads]
# Runs mkcase.py's script for one stage with SM_W62=1 and prints user CPU, wall, and the W62 lines of stderr
# (plan, per-wave generation, commit, insert_mesh, and per-op prepare/commit times).
binary, deck, out, route, stage = sys.argv[1:6]
thr = sys.argv[6] if len(sys.argv) > 6 else None
here = os.path.dirname(os.path.abspath(__file__))
name = f"{route}_{stage}"
subprocess.run([sys.executable, "-I", os.path.join(here, "mkcase.py"), deck, out, route, stage, name], check=True, capture_output=True)
env = dict(os.environ, SM_W62="1")
if thr:
    env["RAYON_NUM_THREADS"] = thr
r0 = resource.getrusage(resource.RUSAGE_CHILDREN)
t0 = time.time()
p = subprocess.run([binary, "--json", "run", name + ".smesh"], cwd=out, env=env, capture_output=True, text=True)
wall = time.time() - t0
r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
open(os.path.join(out, name + ".err"), "w").write(p.stderr)
try:
    j = json.loads(p.stdout)
    pr = [e["text"] for e in j.get("events", []) if e.get("event") == "print"]
    err = j.get("error", {}).get("message", "") if "error" in j else ""
except Exception:
    pr, err = [], p.stdout[:200]
open(os.path.join(out, name + ".prints.txt"), "w").write("\n".join(pr))
print(f"== {deck.split('/')[-1]} {route} {stage} thr={thr} wall {wall:.1f}s user {r1.ru_utime - r0.ru_utime:.1f}s sys {r1.ru_stime - r0.ru_stime:.1f}s {err[:200]}")
for l in pr:
    if l.startswith(("cells", "hashes")):
        print("  ", l)
for l in p.stderr.splitlines():
    if l.startswith("W62"):
        print("  ", l)
