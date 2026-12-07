import os, re, shutil, subprocess
import drive

H = os.path.dirname(os.path.abspath(__file__))


def brep(key, files, bounds):
    r = drive.run(key, files, "p2_" + key, drive.omc_head(bounds))
    m = re.search(r"((?:csg)\.\w+: .{0,160})", re.sub(r"\s+", " ", r["msg"] or ""))
    return "accepted (%.1f s, %s)" % (r["time"], [p for p in r["prints"] if p.startswith("counts")][:1]) if r["ok"] else (m.group(1) if m else (r["msg"] or "")[:160])


root = os.path.expanduser("~/.cache/smart-mesh/refcorpus/vtb-startr-openmc/microreactors/STARTR/OpenMC/")
files = {"geometry.xml": root + "geometry.xml", "materials.xml": root + "materials.xml"}
print("startr default bounds        :", brep("startr", files, None))
for pad in (35.0, 40.0):
    print("startr bounds xy +-%.0f, z [-2.54, 92.787]:" % pad, brep("startr_p%d" % pad, files, [-pad, -pad, -2.54, pad, pad, 92.787]))

MAT = '<?xml version="1.0"?><materials><material id="1"><density value="1" units="g/cm3"/><nuclide name="H1" ao="1"/></material></materials>'
cases = {
    "vacuum z-cylinder r=2 + two z-planes, default bounds (tangent box)": '<geometry><surface id="1" type="z-cylinder" coeffs="0 0 2" boundary="vacuum"/><surface id="2" type="z-plane" coeffs="-5" boundary="vacuum"/><surface id="3" type="z-plane" coeffs="5" boundary="vacuum"/><cell id="1" material="1" region="-1 2 -3" universe="1"/></geometry>',
    "same, options.bounds +-3 (box not tangent)": None,
}
for name, xml in cases.items():
    d = os.path.join(H, "feat", "p2case")
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    open(d + "/materials.xml", "w").write(MAT)
    xml = xml or cases[list(cases)[0]]
    open(d + "/geometry.xml", "w").write(xml)
    f = {"geometry.xml": d + "/geometry.xml", "materials.xml": d + "/materials.xml"}
    print(name, ":", brep("p2case", f, None if "default" in name else [-3, -3, -5, 3, 3, 5]))
