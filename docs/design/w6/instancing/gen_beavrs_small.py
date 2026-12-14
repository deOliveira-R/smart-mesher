import sys, re, os, shutil
# usage: gen_beavrs_small.py N outdir [z0 z1]
# A BEAVRS-assembly-like deck with an N x N lattice (universes 15 fuel, 27 empty guide tube, 33 instrument tube
# in the centre slot, one guide tube at slot (0, N-1) for N >= 3), cut from the corpus deck beavrs-assembly:
# same cells, surfaces and pitch; only the lattice array and the four radial planes of the root cell change.
# z limits: the root cell keeps its z planes 0..460 unless z0 z1 are given (a short model for fast imports).
N = int(sys.argv[1])
out = sys.argv[2]
src = os.path.join(os.environ["SM_REFCORPUS_DIR"], "beavrs-assembly")
t = open(os.path.join(src, "geometry.xml")).read()
p = 1.25984
h = N * p / 2
rows = []
if os.environ.get("BV_U"):
    rows = [" ".join(r.split(",")) + " " for r in os.environ["BV_U"].split(";")]
for j in range(N if not rows else 0):
    r = []
    for i in range(N):
        u = 15
        if i == N // 2 and j == N // 2:
            u = 33
        elif N >= 3 and i == 0 and j == 0:
            u = 27
        r.append(str(u))
    rows.append(" ".join(r) + " ")
t = re.sub(r"<dimension>[^<]*</dimension>", f"<dimension>{N} {N}</dimension>", t)
t = re.sub(r"<lower_left>[^<]*</lower_left>", f"<lower_left>{-h!r} {-h!r}</lower_left>", t)
t = re.sub(r"<universes>.*?</universes>", "<universes>\n" + "\n".join(rows) + "</universes>", t, flags=re.S)
for sid, v in ((150, -h), (151, h), (152, -h), (153, h)):
    t = re.sub(rf'(<surface id="{sid}"[^>]*coeffs=")[^"]*(")', rf"\g<1>{v!r}\g<2>", t)
if len(sys.argv) > 4:
    for sid, v in ((154, float(sys.argv[3])), (155, float(sys.argv[4]))):
        t = re.sub(rf'(<surface id="{sid}"[^>]*coeffs=")[^"]*(")', rf"\g<1>{v!r}\g<2>", t)
os.makedirs(out, exist_ok=True)
open(os.path.join(out, "geometry.xml"), "w").write(t)
shutil.copy(os.path.join(src, "materials.xml"), out)
