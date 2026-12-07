import json, collections
import mk

d, b = mk.d, mk.b
out = []


def P(s=""):
    out.append(s)


def ok_all_step(v):
    return all(v.get(s, {}).get("ok") for s in ("strict", "repair", "heal", "mesh_raw", "poly_raw", "mesh_heal", "poly_heal", "poly_curv"))


# ---------------- STEP table
P("| model | V/E/F/Vol | strict import (s) | `repair: tolerant` (s) | heal_check before -> after `model.heal` (s) | default mesh (hex-first) | tet -> poly, default size | tet -> poly, curvature size (s) | first refusal (class) |")
P("|---|---|---|---|---|---|---|---|---|")
grouped = []
for k, v in d.items():
    if v["kind"] != "step" or k.startswith("cadiobad"):
        continue
    if v["src"] == "repo:sm-cadio" and ok_all_step(v) and not v["strict"]["diags"]:
        grouped.append(k)
        continue
    kc, st = mk.klass(k, v)
    h = v.get("heal")
    cnt = mk.counts(v["strict"]) or mk.counts(v["repair"])
    pc = v.get("poly_curv")
    P("| `%s` | %s | %s (%.2f) | %s (%.2f) | %s -> %s (%.2f) | %s | %s | %s | %s |" % (
        k, cnt, mk.imp(v["strict"]), v["strict"]["time"], mk.imp(v["repair"]), v["repair"]["time"], mk.hcs(h, 0), mk.hcs(h, 1), h["time"],
        mk.stage(v.get("mesh_raw")), mk.stage(v.get("poly_raw")),
        (mk.stage(pc) + (" (%.0f)" % pc["time"] if pc and pc["ok"] else "")) if pc else "-", kc))
P("| `cadio-*` (%d repo STEP fixtures: %s) | 8..32 / 12..48 / 6..24 / 1..4 | ok (0.0 to 0.2) | ok (0.0 to 0.2) | none -> none (0.04 to 0.5) | ok | ok | ok (0.2 to 39) | none |" % (len(grouped), ", ".join(g[6:] for g in grouped)))
step_tab = "\n".join(out)
out.clear()

# ---------------- hostile STEP
P("| model | strict import: first refusal | `repair: tolerant` |")
P("|---|---|---|")
for k, v in d.items():
    if k.startswith("cadiobad"):
        P("| `%s` | %s | %s |" % (k, mk.imp(v["strict"]), mk.imp(v["repair"])))
bad_tab = "\n".join(out)
out.clear()

# ---------------- OpenMC table
P("| deck | source | V/E/F/Vol | B-rep import (s) | default mesh | tet -> poly, default | after `options.bounds` | tet -> poly, curvature (s) | first refusal (class) |")
P("|---|---|---|---|---|---|---|---|---|")
for k, v in d.items():
    if v["kind"] != "openmc" or v["src"].endswith("(model.xml)"):
        continue
    kc, st = mk.klass(k, v)
    bb = b.get(k)
    r = v["import"]
    aft = "-"
    cnt = mk.counts(r)
    pc = v.get("poly_curv")
    if bb and k != "ex-sphere_with_shielded_pocket":
        cnt = mk.counts(bb["import"])
        aft = "import %s (%.1f s); default tet: %s" % (mk.imp(bb["import"]), bb["import"]["time"], mk.stage(bb.get("poly")))
        pc = bb.get("poly_curv")
    P("| `%s` | %s | %s | %s (%.1f) | %s | %s | %s | %s | %s |" % (
        k, v["src"].replace("repo:", "repo ").replace("env:", "env "), cnt or "-", mk.imp(r), r["time"],
        mk.stage(v.get("mesh")) if r["ok"] else "-", mk.stage(v.get("poly")) if r["ok"] else "-", aft,
        (mk.stage(pc) + (" (%.0f)" % pc["time"] if pc and pc["ok"] else "")) if pc else "-", kc))
omc_tab = "\n".join(out)
out.clear()

json.dump(dict(step=step_tab, bad=bad_tab, omc=omc_tab), open("tables.json", "w"))
print(step_tab[:300])
print(len(omc_tab))
