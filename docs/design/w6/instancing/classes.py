import sys, re, collections
# usage: classes.py <prints.txt> [--detail]
# Reads the lines of dump_plan.smesh (vol, face, edge, vf, fe) and groups the volumes
#   (a) by shape: volume, bbox size, and the multiset of its faces' and edges' (size, position relative to the
#       volume's bbox lower corner), translation invariant, rounded to 1e-5;
#   (b) by shape plus interval assignment: the same with the planned count of every edge.
# Also the same two counts for the faces (a face's shape against its edges' counts), and the class sizes.
def rnd(x):
    return round(float(x), 5) + 0.0


def ids(s):
    # "Face#[1..4, 12, 14]" or "Face#7"
    m = re.match(r"\w+#\[?([^\]]*)\]?", s)
    out = []
    for part in m.group(1).split(","):
        part = part.strip()
        if ".." in part:
            a, b = part.split("..")
            out += list(range(int(a), int(b) + 1))
        elif part:
            out.append(int(part))
    return out


vol, face, edge, vf, fe = {}, {}, {}, {}, {}
for l in open(sys.argv[1]).read().split("\n"):
    p = l.split()
    if not p:
        continue
    k = p[0]
    if k == "vol":
        vol[int(p[1].split("#")[1])] = dict(v=float(p[2]), bb=list(map(float, p[3:9])), sch=p[12])
    elif k == "face":
        face[int(p[1].split("#")[1])] = dict(a=float(p[2]), bb=list(map(float, p[3:9])), sch=p[12], how=p[13] if len(p) > 13 else "")
    elif k == "edge":
        edge[int(p[1].split("#")[1])] = dict(n=int(p[2]), L=float(p[3]), bb=list(map(float, p[4:10])))
    elif k == "vf":
        vf[int(p[1].split("#")[1])] = ids(" ".join(p[2:]))
    elif k == "fe":
        fe[int(p[1].split("#")[1])] = ids(" ".join(p[2:]))


def rel(bb, o):
    return tuple(rnd(bb[i] - o[i % 2 * 0 + (i // 2)]) for i in range(6)) if False else tuple(
        rnd(bb[2 * a + b] - o[a]) for a in range(3) for b in range(2)
    )


def sig(v, with_counts):
    o = [vol[v]["bb"][0], vol[v]["bb"][2], vol[v]["bb"][4]]
    fs = vf[v]
    es = sorted({e for f in fs for e in fe[f]})
    fsig = sorted((rnd(face[f]["a"]),) + rel(face[f]["bb"], o) for f in fs)
    esig = sorted((rnd(edge[e]["L"]),) + rel(edge[e]["bb"], o) + ((edge[e]["n"],) if with_counts else ()) for e in es)
    return (rnd(vol[v]["v"]), tuple(fsig), tuple(esig))


shape = collections.defaultdict(list)
assign = collections.defaultdict(list)
for v in sorted(vol):
    shape[sig(v, False)].append(v)
    assign[sig(v, True)].append(v)
print(f"volumes {len(vol)}  faces {len(face)}  edges {len(edge)}")
print(f"distinct shapes {len(shape)}  distinct (shape, interval assignment) {len(assign)}")
by_shape = collections.defaultdict(set)
for k, vs in assign.items():
    by_shape[tuple(sorted(shape_k for shape_k, w in shape.items() if set(vs) <= set(w)))].add(len(vs))
print("class sizes by shape (volumes per shape -> sizes of its assignment classes):")
for sk, ws in sorted(shape.items(), key=lambda kv: -len(kv[1])):
    sub = [vs for k, vs in assign.items() if set(vs) <= set(ws)]
    print(f"  shape of {len(ws):2d} volumes (e.g. Volume#{ws[0]}, vol {vol[ws[0]]['v']:.4f}, {vol[ws[0]]['sch']}): {len(sub)} assignment class(es) of sizes {sorted((len(s) for s in sub), reverse=True)}")
    if len(sys.argv) > 2 and len(sub) > 1:
        for s in sub:
            es = sorted({e for f in vf[s[0]] for e in fe[f]})
            print("     ", [f"V#{x}" for x in s], "counts", sorted(collections.Counter(edge[e]["n"] for e in es).items()))

# generation jobs: one per face, edge and volume today; with translation copies one per distinct class
def fsig(f):
    o = [face[f]["bb"][0], face[f]["bb"][2], face[f]["bb"][4]]
    es = fe[f]
    return (rnd(face[f]["a"]),) + rel(face[f]["bb"], o) + (tuple(sorted(edge[e]["n"] for e in es)),)


def esig(e):
    o = [edge[e]["bb"][0], edge[e]["bb"][2], edge[e]["bb"][4]]
    return (rnd(edge[e]["L"]),) + rel(edge[e]["bb"], o) + (edge[e]["n"],)


nf = len({fsig(f) for f in face})
ne = len({esig(e) for e in edge})
print(f"jobs today {len(vol)} volumes + {len(face)} faces + {len(edge)} edges = {len(vol) + len(face) + len(edge)}; "
      f"distinct classes {len(assign)} + {nf} + {ne} = {len(assign) + nf + ne}")
