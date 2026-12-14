import sys, os, shutil
# usage: mkcase.py <deckdir> <outdir> <route hex|wedge> <stage> [name]
# Writes <outdir>/<name>.smesh and copies the deck's xml files there. stage is how far the script goes:
#   size       import and size set-up only;  plan  + mesh.auto (hex) and mesh.plan, no mesh.run
#   run        import, size set-up, (mesh.auto for hex), mesh.run, mesh.info (cell counts and hashes)
#   validate   + mesh.validate
#   quality    + mesh.quality profile openfoam
#   vtu|exo|smrt|foam   + mesh.validate, then session.export of that format
# The size set-up is exit-assembly/size_thick_z.txt (hex) or size_thick_z_wedge.txt (wedge), as in exit-assembly.md.
deck, out, route, stage = sys.argv[1:5]
name = sys.argv[5] if len(sys.argv) > 5 else f"{route}_{stage}"
here = os.path.dirname(os.path.abspath(__file__))
W = os.path.dirname(here)
os.makedirs(out, exist_ok=True)
for f in ("geometry.xml", "materials.xml"):
    shutil.copy(os.path.join(deck, f), out)
s = 'let gs = session.stage("geometry.xml")\nlet ms = session.stage("materials.xml")\n'
s += 'let imp = model.import_openmc(geometry: {sha256: gs.sha256}, materials: {sha256: ms.sha256})\n'
s += 'print "counts", count(all vertices), count(all edges), count(all faces), count(all volumes)\n'
s += open(os.path.join(W, "exit-assembly", "size_thick_z.txt" if route == "hex" else "size_thick_z_wedge.txt")).read() + "\n"
if stage == "size":
    s += 'print "hash", session.hash()\n'
    open(os.path.join(out, name + ".smesh"), "w").write(s)
    print(os.path.join(out, name + ".smesh"))
    sys.exit(0)
if route == "hex":
    s += 'let au = mesh.auto(strategy: "default")\n'
if stage == "plan":
    s += 'let pl = mesh.plan(targets: all volumes)\nprint "est", pl.estimated_cells\nprint "hash", session.hash()\n'
    open(os.path.join(out, name + ".smesh"), "w").write(s)
    print(os.path.join(out, name + ".smesh"))
    sys.exit(0)
s += "let m = mesh.run(targets: all volumes)\nlet mi = mesh.info(mesh: m.mesh[0])\n"
s += 'print "cells", mi.cells\nprint "shapes", mi.cell_shapes\nprint "hashes", mi.topology_hash, mi.geometry_hash\n'
if stage != "run":
    s += 'let val = mesh.validate(mesh: m.mesh[0])\nprint "valid", val.valid, val.total\n'
if stage == "quality":
    s += 'let q = mesh.quality(mesh: m.mesh[0], profile: "openfoam")\nfor mt in q.metrics {\n  print "metric", mt.metric, mt.n_fail\n}\n'
if stage in ("vtu", "exo", "smrt"):
    s += f'session.export("out.{stage}")\n'
if stage == "foam":
    s += 'session.export("out_foam", format: "openfoam")\n'
s += 'print "hash", session.hash()\n'
open(os.path.join(out, name + ".smesh"), "w").write(s)
print(os.path.join(out, name + ".smesh"))
