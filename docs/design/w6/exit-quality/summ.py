import sys, re
# usage: summ.py <prints.txt>...  one block per file: cells, shapes, validator, six metric lines (max/min, mean, fails), scheme counts
for fn in sys.argv[1:]:
    L = open(fn).read().split("\n")
    print("##", fn.split("/")[-1])
    sch = {}
    for l in L:
        if l.startswith(("cells ", "shapes ", "valid ", "hashes ", "mesh_volume ")):
            print("  ", l)
        m = re.match(r"metric (\w+) count (\d+) mean (\S+) min (\S+) max (\S+) warn (\d+) fail (\d+)", l)
        if m:
            n, c, mean, mn, mx, w, f = m.groups()
            print(f"   {n:20s} n={c:>8s} mean={float(mean):.4g} min={float(mn):.4g} max={float(mx):.4g} warn={w} fail={f}")
        m = re.match(r"plan surface \S+ (\S+) (\S+)", l)
        if m:
            sch[m.group(1) + "/" + m.group(2)] = sch.get(m.group(1) + "/" + m.group(2), 0) + 1
    print("   surface schemes (scheme/how):", sch)
