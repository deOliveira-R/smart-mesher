import sys, os, subprocess, time, resource, json
# usage: stagerun.py <dir> <script> <binary> ; runs `smesh --json run script` in dir, prints wall/user/prints/errors, stderr PROF lines
d, script, binary = sys.argv[1:4]
to = float(sys.argv[4]) if len(sys.argv) > 4 else 1200
r0 = resource.getrusage(resource.RUSAGE_CHILDREN)
t0 = time.time()
p = subprocess.Popen([binary, "--json", "run", script], cwd=d, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
try:
    out, err = p.communicate(timeout=to)
    st = f"exit{p.returncode}"
except subprocess.TimeoutExpired:
    subprocess.run(["sample", str(p.pid), "20", "-file", os.path.join(d, script + ".sample.txt")], capture_output=True)
    p.kill()
    out, err = p.communicate()
    st = "TIMEOUT"
r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
wall = time.time() - t0
print(f"== {d}/{script} {st} wall {wall:.1f}s user {r1.ru_utime-r0.ru_utime:.1f}s sys {r1.ru_stime-r0.ru_stime:.1f}s maxrss {r1.ru_maxrss/1e6:.0f}MB")
try:
    j = json.loads(out)
    pr = [e["text"] for e in j.get("events", []) if e.get("event") == "print"]
    open(os.path.join(d, script + ".prints.txt"), "w").write("\n".join(pr))
    print("  prints:", [x[:600] for x in pr[:60]])
    if "error" in j:
        dg = j["error"].get("data", {}).get("diagnostics", [])
        print("  error:", (dg[0]["message"] if dg else str(j["error"]))[:260])
    elif "output" in j:
        pass
except Exception as e:
    print("  (no json)", out[:200])
for l in err.splitlines():
    if l.startswith("PROF"):
        print(" ", l)
