import json, re, collections
d = json.load(open("results.json"))
b = json.load(open("results_b.json"))
for _k in ("import", "mesh", "poly"):
    d["ex-sphere_with_shielded_pocket"][_k] = b["ex-sphere_with_shielded_pocket"][_k]


def counts(r):
    for p in (r or {}).get("prints", []):
        if p.startswith("counts "):
            return "/".join(p.split()[1:]).replace(",", "")
    return None


def meshcause(msg):
    msg = msg or ""
    if "mesh.to_poly" in msg:
        return "to_poly: dual cell not star-shaped (OpError::Failed)"
    s = re.findall(r"(\w+) failed on \w+\(\w+#\d+\) \((\w+)\): ([^\"\\]*)", msg)
    if "tetmesh failed" in msg and "non-manifold" in msg:
        return "[Internal] tetmesh: surface non-manifold"
    if s:
        t = s[0]
        txt = re.sub(r"\s+", " ", t[2])
        mm = re.search(r"minimum angle ([\d.]+) deg", txt)
        if mm:
            return "[%s] tri min angle %s deg < 12" % (t[1], mm.group(1))
        if "pole or apex" in txt:
            return "[%s] tri: pole/apex surface unsupported" % t[1]
        if "coincide" in txt:
            return "[%s] tri: coincident points" % t[1]
        if "fewer than" in txt:
            return "[%s] tri: loop < 3 nodes" % t[1]
        if "zero length" in txt:
            return "[%s] tri: boundary zero length" % t[1]
        return "[%s] %s: %s" % (t[1], t[0], txt[:50])
    mm = re.search(r"`map` is not applicable[^\"]*", msg)
    if mm:
        return "[map] not applicable: a face has 0 logical sides"
    return msg[:60]


def imp(r):
    if r is None:
        return "-"
    if r["ok"]:
        return "ok"
    if r.get("timeout"):
        return "timeout >%ds" % r["time"]
    msg = r.get("msg") or ""
    m = re.search(r"((?:step|csg)\.\w+)", msg)
    code = m.group(1) if m else "?"
    rest = re.sub(r"\s+", " ", msg.split(code, 1)[1] if m else msg)[2:]
    if code == "csg.unbounded":
        return "csg.unbounded"
    if code == "csg.unsupported":
        mm = re.search(r"needs the (\w+) cut tool", rest)
        if mm:
            return "csg.unsupported: %s (cut tool missing)" % mm.group(1)
        if "material list" in rest:
            return "csg.unsupported: material list"
        if "outer universe" in rest:
            return "csg.unsupported: structured lattice outer"
        return "csg.unsupported: " + rest[:50]
    if code == "csg.kernel":
        if "does not wrap" in rest:
            return "csg.kernel: cylinder patch does not wrap"
        if "unite result" in rest:
            return "csg.kernel: unite result invalid"
        return "csg.kernel: " + rest[:50]
    if code == "csg.invalid":
        if "20000" in rest:
            return "csg.invalid: >20000 flat cells"
        if "root element" in rest:
            return "csg.invalid: parse (root <model>)"
        return "csg.invalid: " + rest[:50]
    if code == "step.no_solids":
        return "step.no_solids (no solid in file)"
    return code + ": " + rest[:110]


def stage(r):
    if r is None:
        return "-"
    if r["ok"]:
        return "ok"
    if r.get("timeout"):
        return "timeout >%ds" % r["time"]
    msg = r.get("msg") or ""
    if "model.import" in msg:
        return "(import)"
    return meshcause(msg)


def hcs(r, i):
    q = (r or {}).get("queries", [])
    if len(q) <= i:
        return "-"
    c = collections.Counter(x["code"] for x in q[i][1]["findings"])
    return ",".join("%s %d" % (k, v) for k, v in sorted(c.items())) or "none"


def after_heal(r):
    for p in (r or {}).get("prints", []):
        if p.startswith("counts_after_heal"):
            return "/".join(p.split()[1:]).replace(",", "")
    return None


# ---- first-refusal classes
def klass(k, v):
    """(class of the first refusal on the default path, stage)"""
    if v["kind"] == "step":
        s = v["strict"]
        if not s["ok"]:
            m = s["msg"] or ""
            if k.startswith("cadiobad"):
                return ("malformed/unsupported input (typed)", "import")
            return ("tolerance gaps / open shell (step.no_solids)", "import")
        r = v.get("poly_raw")
        if r is None or r["ok"]:
            return ("none", "-")
        c = stage(r)
        if k in ("step-dirty-notch",):
            return ("short edges", "tet chain")
        if k == "step-dirty-step":
            return ("sliver faces", "tet chain")
        if k == "step-dirty-small-hole":
            return ("holes", "tet chain")
        if k in ("step-dirty-fillet", "testkit-box_fillet1"):
            return ("blends", "tet chain")
        if "pole/apex" in c or "zero length" in c:
            return ("unsupported surface types (apex/pole, torus)", "tet chain")
        return ("default size vs curved/thin feature (tri gate)", "tet chain")
    r = v["import"]
    if not r["ok"]:
        c = imp(r)
        if c == "csg.unbounded":
            return ("unbounded CSG", "import")
        if "cut tool missing" in c:
            return ("unsupported surface types (sphere/cone)", "import")
        if "cylinder patch" in c:
            return ("cylinder patch does not wrap (kernel)", "import")
        return ("other import: " + c, "import")
    r = v.get("poly")
    if r is None or r["ok"]:
        return ("none", "-")
    return ("default size vs curved/thin feature (tri gate)", "tet chain")


def rows():
    out = []
    for k, v in d.items():
        kc, st = klass(k, v)
        out.append((k, v, kc, st))
    return out


if __name__ == "__main__":
    import sys
    R = rows()
    for scope in ("corpus", "all"):
        c = collections.Counter()
        tot = 0
        for k, v, kc, st in R:
            if scope == "corpus" and v["src"] != "corpus":
                continue
            if v["src"].endswith("(model.xml)"):
                continue
            tot += 1
            c[kc] += 1
        print(scope, tot)
        for kc, n in c.most_common():
            print("  ", n, kc)
