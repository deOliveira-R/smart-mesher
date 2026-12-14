import sys, os, shutil
# usage: gen_deck.py N zhalf outdir [uniform]  -> an OpenMC deck like openmc-mini-3x3 / assembly-17x17 with NxN lattice
N = int(sys.argv[1]); zh = float(sys.argv[2]); out = sys.argv[3]
uniform = len(sys.argv) > 4 and sys.argv[4] == "uniform"
os.makedirs(out, exist_ok=True)
shutil.copy(os.path.join(os.environ["SM_REFCORPUS_DIR"], "openmc-mini-3x3", "materials.xml"), out)
p = 1.26
h = N * p / 2
rows = []
for j in range(N):
    r = []
    for i in range(N):
        gt = (not uniform) and (i == N // 2 and j == N // 2)
        r.append("2" if gt else "1")
    rows.append(" ".join(r) + " ")
x = f"""<?xml version='1.0' encoding='UTF-8'?>
<geometry>
  <cell id="1" name="fuel pin inner" material="1" region="-1" universe="1"/>
  <cell id="2" name="fuel pin gap" material="4" region="1 -2" universe="1"/>
  <cell id="3" name="fuel pin clad" material="2" region="2 -3" universe="1"/>
  <cell id="4" name="fuel pin water" material="3" region="3" universe="1"/>
  <cell id="5" name="guide tube inner" material="3" region="-4" universe="2"/>
  <cell id="6" name="guide tube gap" material="2" region="4 -5" universe="2"/>
  <cell id="7" name="guide tube clad" material="2" region="5 -6" universe="2"/>
  <cell id="8" name="guide tube water" material="3" region="6" universe="2"/>
  <cell id="9" name="root cell" fill="3" region="7 -8 9 -10 11 -12" universe="4"/>
  <lattice id="3" name="{N}x{N} lattice">
    <pitch>{p} {p}</pitch>
    <dimension>{N} {N}</dimension>
    <lower_left>{-h!r} {-h!r}</lower_left>
    <universes>
{chr(10).join(rows)}</universes>
  </lattice>
  <surface id="1" type="z-cylinder" coeffs="0.0 0.0 0.4096"/>
  <surface id="2" type="z-cylinder" coeffs="0.0 0.0 0.418"/>
  <surface id="3" type="z-cylinder" coeffs="0.0 0.0 0.475"/>
  <surface id="4" type="z-cylinder" coeffs="0.0 0.0 0.56"/>
  <surface id="5" type="z-cylinder" coeffs="0.0 0.0 0.6000000000000001"/>
  <surface id="6" type="z-cylinder" coeffs="0.0 0.0 0.6"/>
  <surface id="7" type="x-plane" boundary="reflective" coeffs="{-h!r}"/>
  <surface id="8" type="x-plane" boundary="reflective" coeffs="{h!r}"/>
  <surface id="9" type="y-plane" boundary="reflective" coeffs="{-h!r}"/>
  <surface id="10" type="y-plane" boundary="reflective" coeffs="{h!r}"/>
  <surface id="11" type="z-plane" boundary="vacuum" coeffs="{-zh!r}"/>
  <surface id="12" type="z-plane" boundary="vacuum" coeffs="{zh!r}"/>
</geometry>
"""
open(os.path.join(out, "geometry.xml"), "w").write(x)
