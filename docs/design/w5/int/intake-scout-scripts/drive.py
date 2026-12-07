"""W5 intake scout driver: runs every model through the intake path with `smesh --json run`."""
import json, os, re, shutil, subprocess, sys, time, glob
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
SMESH = os.path.join(HERE, "smesh")
CORPUS = os.path.expanduser("~/.cache/smart-mesh/refcorpus")
WT = "/Users/rodrigo/git/smart-mesh/.claude/worktrees/wf_a155402a-76e-3"
WORK = os.path.join(HERE, "work")
TIMEOUT = int(os.environ.get("W5_TIMEOUT", "900"))


def models():
    out = []
    for d in sorted(os.listdir(CORPUS)):
        if d.startswith("."):
            continue
        p = os.path.join(CORPUS, d)
        if d.startswith("step-"):
            out.append(dict(id=d, kind="step", src="corpus", files={"m.step": glob.glob(p + "/*.step")[0]}))
        elif d.startswith("vtb-sefor"):
            continue
        else:
            g = glob.glob(p + "/**/geometry.xml", recursive=True)[0]
            out.append(dict(id=d, kind="openmc", src="corpus", files={"geometry.xml": g, "materials.xml": os.path.join(os.path.dirname(g), "materials.xml")}))
    for f in sorted(glob.glob(WT + "/crates/sm-testkit/data/step/*.step")):
        out.append(dict(id="testkit-" + os.path.basename(f)[:-5], kind="step", src="repo:sm-testkit", files={"m.step": f}))
    for f in sorted(glob.glob(WT + "/crates/sm-cadio/tests/data/*.stp")):
        out.append(dict(id="cadio-" + os.path.basename(f)[:-4], kind="step", src="repo:sm-cadio", files={"m.step": f}))
    for f in sorted(glob.glob(WT + "/crates/sm-cadio/tests/data/bad/*.stp")):
        out.append(dict(id="cadiobad-" + os.path.basename(f)[:-4], kind="step", src="repo:sm-cadio/bad", files={"m.step": f}, importonly=True))
    for f in sorted(glob.glob(WT + "/crates/sm-csgio/tests/fixtures/*/*/geometry.xml")):
        d = os.path.dirname(f)
        out.append(dict(id="fx-" + os.path.basename(d), kind="openmc", src="repo:sm-csgio", files={"geometry.xml": f, "materials.xml": os.path.join(d, "materials.xml")}))
    for d in sorted(glob.glob(HERE + "/exdecks/ex-*")):
        b = os.path.basename(d)
        out.append(dict(id=b, kind="openmc", src="env:openmc.examples", files={"geometry.xml": d + "/geometry.xml", "materials.xml": d + "/materials.xml"}))
        out.append(dict(id=b + "-modelxml", kind="openmc", src="env:openmc.examples(model.xml)", files={"geometry.xml": d + "/model.xml", "materials.xml": d + "/materials.xml"}, importonly=True))
    return out


def steps_head(repair, heal):
    rp = ', repair: "tolerant"' if repair else ""
    s = 'let s = session.stage("m.step")\n'
    s += f'let imp = model.import_step(source: {{sha256: s.sha256}}{rp})\n'
    s += 'print "counts", count(all vertices), count(all edges), count(all faces), count(all volumes)\n'
    if heal:
        s += 'let hc = model.heal_check()\nlet h = model.heal()\n'
        s += 'print "counts_after_heal", count(all vertices), count(all edges), count(all faces), count(all volumes)\n'
        s += 'let hc2 = model.heal_check()\n'
    return s


def omc_head(bounds=None):
    s = 'let gs = session.stage("geometry.xml")\nlet ms = session.stage("materials.xml")\n'
    opt = f', options: {{bounds: {bounds}}}' if bounds else ""
    s += f'let imp = model.import_openmc(geometry: {{sha256: gs.sha256}}, materials: {{sha256: ms.sha256}}{opt})\n'
    s += 'print "counts", count(all vertices), count(all edges), count(all faces), count(all volumes)\n'
    return s


def mesh_tail(strategy, poly):
    s = f'print "stage auto"\nlet au = mesh.auto(strategy: "{strategy}")\nprint "stage run"\n'
    s += 'let m = mesh.run(targets: all volumes)\nlet mi = mesh.info(mesh: m.mesh[0])\nprint "mesh", mi.cells, mi.cell_shapes\n'
    s += 'let v = mesh.validate(mesh: m.mesh[0])\nprint "valid", v.valid, v.total\n'
    if poly:
        s += 'print "stage poly"\nlet p = mesh.to_poly(mesh: m.mesh[0])\nlet pi = mesh.info(mesh: p.mesh[0])\nprint "poly", pi.cells\n'
        s += 'let pv = mesh.validate(mesh: p.mesh[0])\nprint "pvalid", pv.valid, pv.total\n'
    return s


def bbox_tail():
    return 'for v in all volumes {\n  let me = model.measure(entity: v)\n  print "bb", me.bbox.lo[0], me.bbox.lo[1], me.bbox.lo[2], me.bbox.hi[0], me.bbox.hi[1], me.bbox.hi[2]\n}\n'


def curv_tail(diag):
    diag, small = diag
    tol, hm = small / 200.0, diag / 8.0
    return f'mesh.default_size(function: "curvature", params: {{tol: {tol:.6g}, h_max: {hm:.6g}}})\n'


def diag_of(res):
    lo = [1e300] * 3
    hi = [-1e300] * 3
    small = 1e300
    for t in res.get("prints", []):
        if t.startswith("bb "):
            v = [float(x.strip(",")) for x in t.split()[1:]]
            lo = [min(a, b) for a, b in zip(lo, v[:3])]
            hi = [max(a, b) for a, b in zip(hi, v[3:])]
            small = min(small, min(b - a for a, b in zip(v[:3], v[3:])))
    return (sum((h - l) ** 2 for l, h in zip(lo, hi)) ** 0.5, small)


def run(mid, files, name, script):
    d = os.path.join(WORK, mid, name)
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    for k, v in files.items():
        shutil.copy(v, os.path.join(d, k))
    open(os.path.join(d, "a.smesh"), "w").write(script)
    t0 = time.time()
    try:
        p = subprocess.run([SMESH, "--json", "run", "a.smesh"], cwd=d, capture_output=True, text=True, timeout=TIMEOUT)
        rc, so, se = p.returncode, p.stdout, p.stderr
    except subprocess.TimeoutExpired:
        return dict(ok=False, time=TIMEOUT, timeout=True, code="timeout", msg=f"timeout {TIMEOUT}s", prints=[], diags=[], queries=[])
    dt = time.time() - t0
    res = dict(ok=rc == 0, time=round(dt, 2), rc=rc, prints=[], diags=[], queries=[], code=None, msg=None)
    try:
        j = json.loads(so)
    except Exception:
        res.update(ok=False, code="no-json", msg=(se or so)[:300])
        return res
    data = j
    if "error" in j:
        e = j["error"]
        data = e.get("data", {})
        res["ok"] = False
        res["code"] = data.get("error_code") or e.get("code")
        dg = data.get("diagnostics") or []
        res["msg"] = (dg[0]["message"] if dg else e.get("message", ""))
    for ev in data.get("events", []):
        if ev.get("event") == "print":
            res["prints"].append(ev["text"])
        elif ev.get("event") == "query":
            res["queries"].append((ev.get("name"), ev.get("result")))
        elif ev.get("event") == "op":
            dl = ev.get("delta") or {}
            for x in dl.get("diagnostics", []):
                res["diags"].append((ev.get("op"), x.get("severity"), x.get("code"), x.get("message", "")[:160]))
    return res


def do_model(m):
    mid, files = m["id"], m["files"]
    R = dict(id=mid, kind=m["kind"], src=m["src"])
    if m["kind"] == "step":
        R["strict"] = run(mid, files, "strict", steps_head(False, False))
        R["repair"] = run(mid, files, "repair", steps_head(True, False))
        base_repair = not R["strict"]["ok"]
        R["base_repair"] = base_repair
        if m.get("importonly"):
            return R
        R["heal"] = run(mid, files, "heal", steps_head(base_repair, True))
        R["mesh_raw"] = run(mid, files, "mesh_raw", steps_head(base_repair, False) + mesh_tail("default", False))
        R["poly_raw"] = run(mid, files, "poly_raw", steps_head(base_repair, False) + mesh_tail("tet", True))
        R["mesh_heal"] = run(mid, files, "mesh_heal", steps_head(base_repair, True) + mesh_tail("default", False))
        R["poly_heal"] = run(mid, files, "poly_heal", steps_head(base_repair, True) + mesh_tail("tet", True))
        R["bbox"] = run(mid, files, "bbox", steps_head(base_repair, True) + bbox_tail())
        if R["bbox"]["ok"]:
            R["diag"] = diag_of(R["bbox"])
            R["poly_curv"] = run(mid, files, "poly_curv", steps_head(base_repair, True) + curv_tail(R["diag"]) + mesh_tail("tet", True))
    else:
        R["import"] = run(mid, files, "import", omc_head())
        if m.get("importonly"):
            return R
        R["mesh"] = run(mid, files, "mesh", omc_head() + mesh_tail("default", False))
        R["poly"] = run(mid, files, "poly", omc_head() + mesh_tail("tet", True))
        if R["import"]["ok"]:
            R["bbox"] = run(mid, files, "bbox", omc_head() + bbox_tail())
            if R["bbox"]["ok"]:
                R["diag"] = diag_of(R["bbox"])
                R["poly_curv"] = run(mid, files, "poly_curv", omc_head() + curv_tail(R["diag"]) + mesh_tail("tet", True))
    return R


def recurv(m, R):
    mid, files = m["id"], m["files"]
    if not R.get("bbox", {}).get("ok"):
        return R
    R["diag"] = diag_of(R["bbox"])
    head = steps_head(R["base_repair"], True) if m["kind"] == "step" else omc_head()
    R["poly_curv"] = run(mid, files, "poly_curv", head + curv_tail(R["diag"]) + mesh_tail("tet", True))
    return R


if __name__ == "__main__" and os.environ.get("W5_CURV_ONLY"):
    outp = sys.argv[1]
    results = json.load(open(outp))
    ms = {m["id"]: m for m in models()}
    todo = [k for k, v in results.items() if v.get("bbox", {}).get("ok")]
    with ThreadPoolExecutor(3) as ex:
        for r in ex.map(lambda k: recurv(ms[k], results[k]), todo):
            results[r["id"]] = r
            json.dump(results, open(outp + ".tmp", "w"), indent=1)
            os.replace(outp + ".tmp", outp)
            print("done", r["id"], flush=True)
    sys.exit(0)

if __name__ == "__main__":
    only = set(sys.argv[2:])
    outp = sys.argv[1]
    ms = [m for m in models() if not only or m["id"] in only]
    os.makedirs(WORK, exist_ok=True)
    results = {}
    if os.path.exists(outp):
        results = json.load(open(outp))
    with ThreadPoolExecutor(3) as ex:
        for r in ex.map(do_model, ms):
            results[r["id"]] = r
            json.dump(results, open(outp, "w"), indent=1)
            print("done", r["id"], flush=True)
