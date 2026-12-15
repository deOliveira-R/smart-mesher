import sys, os, struct
# usage: cmp_probe.py <probe-base.txt> <probe-cbrt.txt> <dump-base> <dump-cbrt>
def rows(p):
    d = {}
    for l in open(p):
        if not l.startswith("CASE|"):
            continue
        f = l.rstrip().split("|")
        d[f[1]] = f[2:]
    return d
def f64(h):
    return struct.unpack("<d", struct.pack("<Q", int(h, 16)))[0]
a, b = rows(sys.argv[1]), rows(sys.argv[2])
da, db = sys.argv[3], sys.argv[4]
n_same = n_topo = n_geo = 0
worst_rel = 0.0
print("| case | tets base | tets cbrt | same tets | points moved | max rel dcoord | min ratio base | min ratio cbrt | mean ratio base | mean ratio cbrt |")
print("|---|---|---|---|---|---|---|---|---|---|")
for k in a:
    ra, rb = a[k], b[k]
    name = k.replace(" ", "_").replace("(", "_").replace(")", "_").replace(",", "_").replace("/", "_")
    la = open(os.path.join(da, name + ".txt")).read().split("\n")
    lb = open(os.path.join(db, name + ".txt")).read().split("\n")
    pa = [l.split()[1:] for l in la if l.startswith("P ")]
    pb = [l.split()[1:] for l in lb if l.startswith("P ")]
    ta = [l for l in la if l.startswith("T ")]
    tb = [l for l in lb if l.startswith("T ")]
    same_t = ta == tb
    moved = 0
    mx = 0.0
    if len(pa) == len(pb):
        for x, y in zip(pa, pb):
            if x != y:
                moved += 1
                for u, v in zip(x, y):
                    fu, fv = f64(u), f64(v)
                    if fu != fv:
                        mx = max(mx, abs(fu - fv) / max(abs(fu), abs(fv), 1e-300))
    g = lambda r, key: [x for x in r if x.startswith(key)][0].split()
    mina, minb = g(ra, "min_ratio"), g(rb, "min_ratio")
    mea, meb = g(ra, "mean_ratio"), g(rb, "mean_ratio")
    if same_t and moved == 0 and ra == rb:
        n_same += 1
    elif same_t and len(pa) == len(pb):
        n_geo += 1
    else:
        n_topo += 1
    worst_rel = max(worst_rel, mx)
    print(f"| {k} | {len(ta)} | {len(tb)} | {same_t} | {moved if len(pa)==len(pb) else 'n/a'} | {mx:.2e} | {mina[1]} | {minb[1]} | {mea[1]} | {meb[1]} |")
print()
print(f"identical: {n_same}, same connectivity but coordinates/stats differ: {n_geo}, different mesh: {n_topo}, of {len(a)}; worst relative coordinate difference {worst_rel:.3e}")
