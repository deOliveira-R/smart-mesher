import sys, re
# usage: sampleparse.py <sample.txt> [N]   inclusive sample counts per demangled-ish function (no double counting along a path), top N,
# and the children of the op dispatcher (apply_canonical) split by op.
fn = sys.argv[1]; N = int(sys.argv[2]) if len(sys.argv) > 2 else 60
L = open(fn).read().split("\n")
i0 = [i for i, l in enumerate(L) if l.startswith("Call graph")][0]
def nice(s):
    # crude: pull the last identifiers out of a v0-mangled Rust symbol
    s = re.sub(r"^_R[A-Za-z]*", "", s)
    parts = re.findall(r"\d+([A-Za-z_][A-Za-z0-9_]*)", s)
    parts = [p for p in parts if not re.fullmatch(r"[A-Z][A-Za-z0-9]{10,12}", p)]
    return "::".join(parts[-4:]) if parts else s[:60]
stack = []  # (col, name)
tot = {}
total = 0
for l in L[i0 + 1:]:
    if l.startswith("Total number"): break
    m = re.match(r"^([ +!:|]*?)(\d+) (\S+)", l)
    if not m: continue
    col = len(m.group(1)); n = int(m.group(2)); name = nice(m.group(3))
    while stack and stack[-1][0] >= col: stack.pop()
    if not stack: total = max(total, n)
    if name not in [s[1] for s in stack]:
        tot[name] = tot.get(name, 0) + n
    stack.append((col, name))
print("total samples", total)
for name, n in sorted(tot.items(), key=lambda x: -x[1])[:N]:
    print(f"{n:6d} {100.0*n/total:5.1f}%  {name}")
