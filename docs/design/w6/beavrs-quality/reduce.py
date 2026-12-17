"""Turn the `Q|...` rows of probe.rs logs (one file per setting) into the settings table of
`docs/design/w6/beavrs-quality.md`. Usage: python3 reduce.py log1 log2 ..."""
import re, sys


def rows(path):
    return [l.rstrip("\n").split("|") for l in open(path) if l.startswith("Q|")]


def table(paths):
    out = ["| setting | cells | failing faces | of which with a slanted cell | cells with a failing face | determinant fails | slanted cells | slanted cells that fail non-orth | failing faces if layers were horizontal |", "|---|---|---|---|---|---|---|---|---|"]
    for p in paths:
        r = rows(p)
        st = next((x for x in r if x[1] == "setting"), None)
        sm = next((x for x in r if x[1] == "summary"), None)
        if not st or not sm:
            out.append(f"| {p} | refused: see the log | | | | | | | |")
            continue
        cells = int(re.search(r"cells (\d+)", sm[3]).group(1))
        nc = int(re.search(r"nonorth_cells (\d+)", sm[3]).group(1))
        dc = int(re.search(r"det_cells (\d+)", sm[3]).group(1))
        ff = [x for x in r if x[1] == "face kind"]
        fail = sum(int(x[4]) for x in ff)
        fail_sl = sum(int(x[4]) for x in ff if "slanted" in x[2])
        sl = [x for x in r if x[1] == "cell layers" and x[2].startswith("slanted")]
        n_sl = sum(int(x[3]) for x in sl)
        f_sl = sum(int(x[4]) for x in sl)
        proj = sum(int(x[4].split()[-1]) for x in r if x[1] == "projected on the plane")
        out.append(f"| {st[3].split(' move')[0]} | {cells} | {fail} | {fail_sl} | {nc} | {dc} | {n_sl} | {f_sl} | {proj} |")
    return "\n".join(out)


if __name__ == "__main__":
    print(table(sys.argv[1:]))
