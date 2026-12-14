import sys, json, subprocess, resource, os, time
# usage: run1.py deck sel [dump_all] ; prints status, user cpu, GOALTIME
d, sel = sys.argv[1], sys.argv[2]
env = dict(os.environ, SM_GOAL_SEL=sel)
for f in ("d.txt", "s.txt"):
    p = os.path.join(os.path.abspath(d), f + "." + sel.replace(":", "_"))
    if os.path.exists(p): os.remove(p)
if len(sys.argv) > 3:
    env["SM_GOAL_DUMP"] = os.path.join(os.path.abspath(d), "d.txt." + sel.replace(":", "_")); env["SM_GOAL_ALL"] = sys.argv[3]
env["SM_SOLVE_DUMP"] = os.path.join(os.path.abspath(d), "s.txt." + sel.replace(":", "_"))
r0 = resource.getrusage(resource.RUSAGE_CHILDREN); t0 = time.time()
p = subprocess.run(["../smesh-meas", "--json", "run", "plan.smesh"], cwd=d, env=env, capture_output=True, text=True)
r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
st = "?"
try:
    j = json.loads(p.stdout)
    for e in j["events"]:
        if e.get("event") == "query": r = e["result"]; st = r["status"] + " " + (r["failure"]["message"][:120] if r.get("failure") else "")
    if "error" in j: st = "ERR " + str(j["error"])[:200]
except Exception as ex: st = "nojson " + p.stdout[:100]
gt = [l for l in p.stderr.splitlines() if l.startswith("GOALTIME")]
print(d, sel, "user %.2f wall %.2f" % (r1.ru_utime - r0.ru_utime, time.time() - t0), st, gt[-3:])
