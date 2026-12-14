import sys, re, math
# usage: volcheck.py <prints.txt> [after_volfit_by_owner]  : compares mesh volume_by_owner with the CAD volumes (sorted pairing is valid:
# the classes are far apart) and with the analytic pi r^2 h for the fuel
t = open(sys.argv[1]).read()
mesh = [float(x) for x in re.findall(r"TopoVolume#\d+: ([0-9.e+-]+)", t.split(sys.argv[2] if len(sys.argv) > 2 else "by_owner")[1].split("\n")[0])]
cad = [float(x) for x in re.findall(r"^cad Volume#\d+ ([0-9.e+-]+)", t, re.M)]
print("owners", len(mesh), "cad volumes", len(cad), "sum mesh", sum(mesh), "sum cad", sum(cad))
ms, cs = sorted(mesh), sorted(cad)
worst = max(abs(a - b) / b for a, b in zip(ms, cs))
print("max |mesh-cad|/cad over all volumes (sorted pairing):", worst)
h = 20.0
fuel_an = math.pi * 0.4096**2 * h
fm = [v for v in mesh if abs(v - fuel_an) / fuel_an < 0.05]
fc = [v for v in cad if abs(v - fuel_an) / fuel_an < 1e-9]
print("fuel analytic", fuel_an, "n cad fuel", len(fc), "n mesh fuel-like", len(fm))
if fm:
    print("fuel mesh min/max/mean", min(fm), max(fm), sum(fm) / len(fm), "rel dev of mean", sum(fm) / len(fm) / fuel_an - 1, "max rel dev", max(abs(v / fuel_an - 1) for v in fm))
    print("total fuel mesh", sum(fm), "analytic total", fuel_an * len(fc), "rel", sum(fm) / (fuel_an * len(fc)) - 1)
