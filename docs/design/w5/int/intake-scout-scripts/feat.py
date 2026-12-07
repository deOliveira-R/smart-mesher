"""OpenMC feature probes: tiny hand-written decks, tracker import (smcsg info) and B-rep import."""
import json, os, re, shutil, subprocess
import drive

HERE = os.path.dirname(os.path.abspath(__file__))
SMCSG = drive.WT + "/target/release/smcsg"
BOX = ('<surface id="101" type="x-plane" coeffs="-5" boundary="{b}"/><surface id="102" type="x-plane" coeffs="5" boundary="{b}"/>'
       '<surface id="103" type="y-plane" coeffs="-5" boundary="{b}"/><surface id="104" type="y-plane" coeffs="5" boundary="{b}"/>'
       '<surface id="105" type="z-plane" coeffs="-5" boundary="{b}"/><surface id="106" type="z-plane" coeffs="5" boundary="{b}"/>')
BR = "101 -102 103 -104 105 -106"


def deck(surfs, cells, boxb="vacuum", extra=""):
    return '<?xml version="1.0"?>\n<geometry>\n' + surfs + BOX.format(b=boxb) + "\n" + cells + extra + "\n</geometry>\n"


F = {}
F["plain box + sphere inside"] = deck('<surface id="1" type="sphere" coeffs="0 0 0 2"/>', f'<cell id="1" material="1" region="-1" universe="1"/><cell id="2" material="2" region="{BR} 1" universe="1"/>')
F["z-cylinder inside box"] = deck('<surface id="1" type="z-cylinder" coeffs="0 0 2"/>', f'<cell id="1" material="1" region="-1 105 -106" universe="1"/><cell id="2" material="2" region="{BR} 1" universe="1"/>')
F["periodic planes"] = deck("", f'<cell id="1" material="1" region="{BR}" universe="1"/>', boxb="periodic")
F["ellipsoid (quadric)"] = deck('<surface id="1" type="quadric" coeffs="0.25 1 1 0 0 0 0 0 0 -1"/>', f'<cell id="1" material="1" region="-1" universe="1"/><cell id="2" material="2" region="{BR} 1" universe="1"/>')
F["paraboloid (quadric)"] = deck('<surface id="1" type="quadric" coeffs="1 1 0 0 0 0 0 0 -1 0"/>', f'<cell id="1" material="1" region="-1 -106" universe="1"/><cell id="2" material="2" region="{BR} 1" universe="1"/>')
F["hyperboloid (quadric)"] = deck('<surface id="1" type="quadric" coeffs="1 1 -1 0 0 0 0 0 0 -1"/>', f'<cell id="1" material="1" region="-1" universe="1"/><cell id="2" material="2" region="{BR} 1" universe="1"/>')
F["elliptic cylinder (quadric)"] = deck('<surface id="1" type="quadric" coeffs="0.25 1 0 0 0 0 0 0 0 -1"/>', f'<cell id="1" material="1" region="-1 105 -106" universe="1"/><cell id="2" material="2" region="{BR} 1" universe="1"/>')
F["z-cone"] = deck('<surface id="1" type="z-cone" coeffs="0 0 0 0.25"/>', f'<cell id="1" material="1" region="-1 -106 105" universe="1"/><cell id="2" material="2" region="{BR} 1" universe="1"/>')
F["z-torus (ring)"] = deck('<surface id="1" type="z-torus" coeffs="0 0 0 3 0.5 0.5"/>', f'<cell id="1" material="1" region="-1" universe="1"/><cell id="2" material="2" region="{BR} 1" universe="1"/>')
F["z-torus (elliptic)"] = deck('<surface id="1" type="z-torus" coeffs="0 0 0 3 0.5 0.8"/>', f'<cell id="1" material="1" region="-1" universe="1"/><cell id="2" material="2" region="{BR} 1" universe="1"/>')
F["general plane"] = deck('<surface id="1" type="plane" coeffs="1 1 0 0.5"/>', f'<cell id="1" material="1" region="-1 {BR}" universe="1"/><cell id="2" material="2" region="1 {BR}" universe="1"/>')
F["union and complement region"] = deck('<surface id="1" type="z-cylinder" coeffs="0 0 2"/><surface id="2" type="z-cylinder" coeffs="1 0 2"/>', f'<cell id="1" material="1" region="(-1 | -2) 105 -106" universe="1"/><cell id="2" material="2" region="{BR} ~(-1 | -2)" universe="1"/>')
F["void cell + temperature + volume attrs"] = deck('<surface id="1" type="z-cylinder" coeffs="0 0 2"/>', f'<cell id="1" material="1" region="-1 105 -106" temperature="600" volume="12.5" universe="1"/><cell id="2" material="void" region="{BR} 1" universe="1"/>')
F["distributed material (list)"] = deck('<surface id="1" type="z-cylinder" coeffs="0 0 2"/>', f'<cell id="1" material="1 2" region="-1 105 -106" universe="1"/><cell id="2" material="2" region="{BR} 1" universe="1"/>')
F["fill with rotation"] = deck('<surface id="1" type="z-cylinder" coeffs="0 0 2"/>', f'<cell id="1" material="1" region="-1 105 -106" universe="2"/><cell id="3" fill="2" region="-1 105 -106" universe="1" rotation="0 0 45"/><cell id="2" material="2" region="{BR} 1" universe="1"/>')
F["dagmc_universe"] = deck("", f'<cell id="1" fill="7" region="{BR}" universe="1"/>', extra='<dagmc_universe id="7" filename="dag.h5m"/>')
F["nested rect lattice"] = deck("", f'<cell id="1" material="1" universe="2"/><cell id="2" fill="5" universe="3"/><cell id="3" fill="6" region="{BR}" universe="1"/>',
                                extra='<lattice id="5"><pitch>2.5 2.5</pitch><dimension>2 2</dimension><lower_left>-2.5 -2.5</lower_left><universes>2 2 2 2</universes></lattice>'
                                      '<lattice id="6"><pitch>5 5</pitch><dimension>2 2</dimension><lower_left>-5 -5</lower_left><universes>3 3 3 3</universes></lattice>')
F["white boundary"] = deck('<surface id="1" type="z-cylinder" coeffs="0 0 2"/>', f'<cell id="1" material="1" region="-1 105 -106" universe="1"/><cell id="2" material="2" region="{BR} 1" universe="1"/>', boxb="white")
F["reflective boundary"] = deck('<surface id="1" type="z-cylinder" coeffs="0 0 2"/>', f'<cell id="1" material="1" region="-1 105 -106" universe="1"/><cell id="2" material="2" region="{BR} 1" universe="1"/>', boxb="reflective")
F["cylinder crossing the box"] = deck('<surface id="1" type="z-cylinder" coeffs="4 0 3"/>', f'<cell id="1" material="1" region="-1 {BR}" universe="1"/><cell id="2" material="2" region="1 {BR}" universe="1"/>')

MAT = '<?xml version="1.0"?><materials><material id="1"><density value="1" units="g/cm3"/><nuclide name="H1" ao="1"/></material><material id="2"><density value="1" units="g/cm3"/><nuclide name="H1" ao="1"/></material></materials>'
res = {}
for name, xml in F.items():
    key = re.sub(r"[^a-z0-9]+", "_", name.lower())
    d = os.path.join(HERE, "feat", key)
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    open(d + "/geometry.xml", "w").write(xml)
    open(d + "/materials.xml", "w").write(MAT)
    p = subprocess.run([SMCSG, "info", "geometry.xml", "--materials", "materials.xml"], cwd=d, capture_output=True, text=True)
    trk = "accepted" if p.returncode == 0 else (p.stderr or p.stdout).strip().split("\n")[0][:110]
    files = {"geometry.xml": d + "/geometry.xml", "materials.xml": d + "/materials.xml"}
    r = drive.run(key, files, "brep", drive.omc_head([-5, -5, -5, 5, 5, 5]))
    if r["ok"]:
        brep = "accepted"
    else:
        m = re.search(r"((?:csg)\.\w+: .{0,90})", re.sub(r"\s+", " ", r["msg"] or ""))
        brep = m.group(1) if m else (r["msg"] or "")[:110]
    res[name] = (trk, brep)
    print("|", name, "|", trk, "|", brep, "|")
json.dump(res, open(HERE + "/feat.json", "w"), indent=1)
