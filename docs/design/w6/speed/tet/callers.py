# usage: callers.py <sample.txt> <leaf-substring> [k]
# For samples whose innermost frames contain <leaf-substring>, prints the first k non-matching callers (default 1, aggregated).
import collections
import re
import sys

lines = open(sys.argv[1]).read().split("\n")
leaf = sys.argv[2]
k = int(sys.argv[3]) if len(sys.argv) > 3 else 1
start = next(i for i, l in enumerate(lines) if l.startswith("Call graph:"))
end = next(i for i, l in enumerate(lines) if l.startswith("Total number in stack"))
nodes = []
for l in lines[start + 1 : end]:
    m = re.match(r"^([ +!:|]*)(\d+) (.*)$", l)
    if m:
        nodes.append((len(m.group(1)), int(m.group(2)), re.sub(r"\s+\(in .*$", "", m.group(3)).strip()))
out = collections.Counter()
st = []
total = 0
for i, (d, c, n) in enumerate(nodes):
    while st and st[-1][0] >= d:
        st.pop()
    st.append((d, n))
    ch = 0
    j = i + 1
    while j < len(nodes) and nodes[j][0] > d:
        if nodes[j][0] == nodes[i + 1][0]:
            ch += nodes[j][1]
        j += 1
    s = c - ch
    if s <= 0 or leaf not in n:
        continue
    names = [x[1] for x in st]
    callers = [x for x in reversed(names) if leaf not in x][:k]
    out[" <- ".join(x[:90] for x in callers)] += s
    total += s
print("total", total)
for n, c in out.most_common(15):
    print(f"{c:7d} {100 * c / total:5.1f}%  {n}")
