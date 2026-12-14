# usage: mkscripts.py <deckdir>
# Writes cumulative scripts into deckdir: s1_auto (import+size+mesh.auto), s2_run (+mesh.run+info),
# s3_val (+validate), s3b_qual (+quality), s4_poly (+to_poly+info), s5_polyval (+validate and quality of the poly mesh).
import os
import sys

d = sys.argv[1]
head = (
    'let gs = session.stage("geometry.xml")\nlet ms = session.stage("materials.xml")\n'
    'let imp = model.import_openmc(geometry: {sha256: gs.sha256}, materials: {sha256: ms.sha256})\n'
    'mesh.default_size(function: "thickness", params: {k: 0.25, tol: 0.00035, h_max: 0.65})\n'
)
steps = [
    ("s1_auto", 'let au = mesh.auto(strategy: "tet")\n'),
    ("s2_run", 'let m = mesh.run(targets: all volumes)\nlet mi = mesh.info(mesh: m.mesh[0])\nprint "cells", mi.cells\nprint "hashes", mi.topology_hash, mi.geometry_hash\n'),
    ("s3_val", 'let val = mesh.validate(mesh: m.mesh[0])\nprint "valid", val.valid, val.total\n'),
    ("s3b_qual", 'let q = mesh.quality(mesh: m.mesh[0], profile: "openfoam")\nprint "q", q.metrics\n'),
    ("s4_poly", 'let p = mesh.to_poly(mesh: m.mesh[0])\nlet pi = mesh.info(mesh: p.mesh[0])\nprint "poly", pi.cells\n'),
    ("s5_polyval", 'let pv = mesh.validate(mesh: p.mesh[0])\nprint "pvalid", pv.valid, pv.total\nlet pq = mesh.quality(mesh: p.mesh[0], profile: "openfoam")\nprint "pq", pq.metrics\n'),
    ("s6_export", "".join(f'session.export("out_{n}.{e}", mesh: {m}.mesh[0])\n' for n, m in (("tet", "m"), ("poly", "p")) for e in ("vtu", "exo", "smsh"))),
]
s = head
for n, t in steps:
    s += t
    open(os.path.join(d, n + ".smesh"), "w").write(s)
