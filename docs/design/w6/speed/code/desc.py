import sys, re, collections
# usage: desc.py <sample.txt> <ancestor-substr> [top]  -- inclusive samples of every frame below the topmost <ancestor> frame
f, anc = sys.argv[1:3]; top = int(sys.argv[3]) if len(sys.argv) > 3 else 25
rx = re.compile(r'^([ +!:|]*?)(\d+) (\S+)')
seqs = []; cur = None; graph = False
for line in open(f, errors="replace"):
    if line.startswith("Call graph"): graph = True; continue
    if line.startswith("Total number in stack") or line.startswith("Sort by top"): break
    if not graph: continue
    m = rx.match(line)
    if not m: continue
    col, n, name = len(m.group(1)), int(m.group(2)), m.group(3)
    if name.startswith("Thread_"): cur = []; seqs.append(cur); continue
    cur.append((col, n, name))
inc = collections.Counter(); base = 0
for seq in seqs:
    st = []
    for col, n, name in seq:
        while st and st[-1][0] >= col: st.pop()
        names = [s[1] for s in st]
        a_idx = [k for k, s in enumerate(names) if anc in s]
        if a_idx:
            if name not in names[a_idx[0]+1:]: inc[name] += n
        elif anc in name: base += n
        st.append((col, name))
print("ancestor total", base)
for k, v in inc.most_common(top): print(f"{v:7d}  {k[:170]}")
