import sys, subprocess, time, resource, os, json
# usage: gen.py <deckdir> <variant> <upto> [timeout]
# variant: default | const:<h> | curv:<tol>:<hmax> | thick:<k>
# upto: import | size | auto | run | poly
SM = os.environ.get("SMESH", "target/release/smesh")  # release build of sm-cli
d, var, upto = sys.argv[1:4]
to = float(sys.argv[4]) if len(sys.argv) > 4 else 1200
s = 'let gs = session.stage("geometry.xml")\nlet ms = session.stage("materials.xml")\n'
s += 'let imp = model.import_openmc(geometry: {sha256: gs.sha256}, materials: {sha256: ms.sha256})\n'
s += 'print "counts", count(all vertices), count(all edges), count(all faces), count(all volumes)\n'
order = ["import", "size", "auto", "run", "poly"]
k = order.index(upto)
if k >= 1:
    if var.startswith("const:"):
        s += f'mesh.size(targets: all volumes, size: {var.split(":")[1]})\n'
    elif var.startswith("curv:"):
        _, tol, hm = var.split(":")
        s += f'mesh.default_size(function: "curvature", params: {{tol: {tol}, h_max: {hm}}})\n'
    elif var.startswith("thick:"):
        _, k_, tol_, hm_ = var.split(":")
        s += f'mesh.default_size(function: "thickness", params: {{k: {k_}, tol: {tol_}, h_max: {hm_}}})\n'
if k >= 2:
    s += 'let au = mesh.auto(strategy: "tet")\n'
if k >= 3:
    s += 'let m = mesh.run(targets: all volumes)\nlet mi = mesh.info(mesh: m.mesh[0])\nprint "cells", mi.cells\n'
if k >= 4:
    s += 'let p = mesh.to_poly(mesh: m.mesh[0])\nlet pi = mesh.info(mesh: p.mesh[0])\nprint "poly", pi.cells\n'
name = f"{upto}_{var.replace(':', '_')}"
open(os.path.join(d, name + ".smesh"), "w").write(s)
if os.environ.get("GENONLY"):
    print(name + ".smesh")
    sys.exit(0)
t0 = time.time()
r0 = resource.getrusage(resource.RUSAGE_CHILDREN)
p = subprocess.Popen([SM, "run", name + ".smesh"], cwd=d, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
try:
    out, _ = p.communicate(timeout=to)
    st = "exit%d" % p.returncode
except subprocess.TimeoutExpired:
    subprocess.run(["sample", str(p.pid), "20", "-file", os.path.join(d, name + ".sample.txt")], capture_output=True)
    p.kill()
    out, _ = p.communicate()
    st = "TIMEOUT"
r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
print(f"{d} {name} {st} wall {time.time()-t0:.1f}s user {r1.ru_utime-r0.ru_utime:.1f}s sys {r1.ru_stime-r0.ru_stime:.1f}s maxrss {r1.ru_maxrss/1e6:.0f}MB")
print("\n".join(l[:300] for l in out.strip().splitlines()[-6:]))
