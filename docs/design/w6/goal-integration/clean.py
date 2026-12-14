import json, os, resource, subprocess, sys, time

# the committed code (no measurement hook): plan-only run of each deck, status and CPU
for d in sys.argv[1:]:
    r0 = resource.getrusage(resource.RUSAGE_CHILDREN)
    t0 = time.time()
    p = subprocess.run(["../smesh-clean", "--json", "run", "plan.smesh"], cwd=d, capture_output=True, text=True)
    r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
    st = "?"
    try:
        j = json.loads(p.stdout)
        for e in j["events"]:
            if e.get("event") == "query":
                r = e["result"]
                st = r["status"] + " " + (r["failure"]["message"][:200] if r.get("failure") else "")
        if "error" in j:
            st = "ERR " + str(j["error"])[:300]
    except Exception:
        st = "nojson " + p.stdout[:100] + p.stderr[:200]
    print(d, "user %.2f s wall %.2f s" % (r1.ru_utime - r0.ru_utime, time.time() - t0), st)
