import sys
# usage: walls.py <pp> <pg> <pitch> <out.txt> [route]
# Writes an smesh fragment that fixes the in-plane wall edges (length = pitch, z-constant) of a lattice whose
# guide tube is the centre cell: edges on the guide-tube cell boundary get <pg> intervals, all other wall
# edges <pp>. <pp> = <pg> gives one count for every wall (the periodic-wall rule). The mesh.intervals
# calls are the only difference from the baseline set-up; nothing in the library changes.
pp, pg, pitch, out = int(sys.argv[1]), int(sys.argv[2]), float(sys.argv[3]), sys.argv[4]
h = pitch / 2
t = f"""
let wpp = all edges - all edges
let wpg = all edges - all edges
for e in all edges {{
  let me = model.measure(entity: e)
  let dx = me.bbox.hi[0] - me.bbox.lo[0]
  let dy = me.bbox.hi[1] - me.bbox.lo[1]
  let dz = me.bbox.hi[2] - me.bbox.lo[2]
  if dz < 0.000000001 and (((dx - {pitch}) ** 2) ** 0.5 < 0.0001 and dy < 0.000000001 or ((dy - {pitch}) ** 2) ** 0.5 < 0.0001 and dx < 0.000000001) {{
    let cx = (me.bbox.lo[0] + me.bbox.hi[0]) / 2
    let cy = (me.bbox.lo[1] + me.bbox.hi[1]) / 2
    // on the boundary of the centre cell: |x| = h with |y| < h, or |y| = h with |x| < h
    let ax = (cx ** 2) ** 0.5
    let ay = (cy ** 2) ** 0.5
    if ((ax - {h}) ** 2) ** 0.5 < 0.0001 and ay < {h} or ((ay - {h}) ** 2) ** 0.5 < 0.0001 and ax < {h} {{
      set wpg = wpg | e
    }} else {{
      set wpp = wpp | e
    }}
  }}
}}
print "wall edges pp", count(wpp), "pg", count(wpg)
mesh.intervals(targets: wpp, count: {pp})
mesh.intervals(targets: wpg, count: {pg})
"""
open(out, "w").write(t)
