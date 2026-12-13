import sys


def solved(p):
    blocks = []
    for l in open(p):
        if l.startswith("SOLVE"):
            blocks.append({})
        else:
            _, e, n = l.split()
            blocks[-1][e] = int(n)
    return blocks


d = sys.argv[1]
ref = solved(f"{d}/s.txt.ref")
out = []
for e in ["0.0001", "0.001", "0.003", "0.01", "0.03", "0.1", "0.3"]:
    row = []
    for name in (f"pert_+{e}", f"pert_-{e}", f"pertalt_{e}"):
        s = solved(f"{d}/s.txt.{name}")
        row.append(sum(1 for x, y in zip(ref, s) for k in x if x[k] != y[k]))
    out.append(f"{e}: all+ {row[0]}, all- {row[1]}, alternating {row[2]}")
print(d, "edges whose count changes when the reference goals are shifted by eps (of", len(ref[0]), "edges):")
print("\n".join("  " + o for o in out))
