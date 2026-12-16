#!/usr/bin/env python3
"""Write a smesh script for the BEAVRS profile legs to stdout.

usage: mk.py [--size thick:K:TOL:HMAX | curv:TOL:HMAX | const:H | none] [--hz H] [--strategy S]
             [--budget N] [--table] [--post none|plan|run|full]

--hz H sets a size goal H on every vertical edge (an exactly vertical edge), the way a reactor
physicist asks for an axial mesh; --table prints one row per volume (bbox extents, volume);
--post plan = mesh.plan with the per-volume rows; run = mesh.run, info, validate;
full = run plus the openfoam quality.
"""
import argparse

a = argparse.ArgumentParser()
a.add_argument("--size", default="none")
a.add_argument("--hz", type=float, default=0.0)
a.add_argument("--strategy", default="")
a.add_argument("--budget", type=int, default=0)
a.add_argument("--table", action="store_true")
a.add_argument("--post", default="none")
a.add_argument("--import-only", action="store_true")
a.add_argument("--exit-script", action="store_true", help="print SCRIPT_HEAD of crates/sm-cli/tests/it/milestone_w6_exit.rs (run from the checkout root)")
a.add_argument("--zone", default="", help="lt:Z or ge:Z: only the volumes whose bbox lowest z is below / at least Z are the targets")
a.add_argument("--inspect", default="", help="comma list of volume ids: print their faces, edges and vertices")
a.add_argument("--probe", default="", help="per volume: assign this scheme, mesh.plan it alone, print status and failure (constant size 5)")
o = a.parse_args()

if o.exit_script:
    import re
    t = open("crates/sm-cli/tests/it/milestone_w6_exit.rs").read()
    print(re.search(r'const SCRIPT_HEAD: &str = r#"(.*?)"#;', t, re.S).group(1), end="")
    raise SystemExit
s = '''let gs = session.stage("geometry.xml")
let ms = session.stage("materials.xml")
let imp = model.import_openmc(geometry: {sha256: gs.sha256}, materials: {sha256: ms.sha256})
'''
if o.import_only:
    s += 'let nv = 0\nfor v in all volumes {\n  set nv = nv + 1\n}\nlet nf = 0\nfor f in all faces {\n  set nf = nf + 1\n}\nlet ne = 0\nfor e in all edges {\n  set ne = ne + 1\n}\nprint "counts", nv, nf, ne\n'
    print(s, end="")
    raise SystemExit
if o.inspect:
    for vid in o.inspect.split(","):
        s += f'''print "volume", Volume#{vid}
for f in faces in Volume#{vid} {{
  let fm = model.measure(entity: f)
  print "face", f, fm.area, fm.bbox.lo[2], fm.bbox.hi[2]
  for vt in vertices in f {{
    print "  fv", f, vt
  }}
  for e in edges in f {{
    let em = model.measure(entity: e)
    print "  fe", f, e, em.bbox.lo[0], em.bbox.lo[1], em.bbox.lo[2], em.bbox.hi[0], em.bbox.hi[1], em.bbox.hi[2]
  }}
}}
'''
    print(s, end="")
    raise SystemExit
if o.table:
    s += '''for v in all volumes {
  let vm = model.measure(entity: v)
  print "vol", v, vm.volume, vm.bbox.hi[0] - vm.bbox.lo[0], vm.bbox.hi[1] - vm.bbox.lo[1], vm.bbox.hi[2] - vm.bbox.lo[2], vm.bbox.lo[2]
}
'''
k = o.size.split(":")
if k[0] == "thick":
    s += f'mesh.default_size(function: "thickness", params: {{k: {k[1]}, tol: {k[2]}, h_max: {k[3]}}})\n'
elif k[0] == "curv":
    s += f'mesh.default_size(function: "curvature", params: {{tol: {k[1]}, h_max: {k[2]}}})\n'
elif k[0] == "const":
    s += f'mesh.size(targets: all volumes, size: {k[1]})\n'
if o.hz > 0:
    vp = '    print "ve", e, me.bbox.hi[2] - me.bbox.lo[2]\n' if o.table else ''
    s += f'''let vert = all edges - all edges
for e in all edges {{
  let me = model.measure(entity: e)
  if (me.bbox.hi[2] - me.bbox.lo[2]) > 0.000001 and (me.bbox.hi[0] - me.bbox.lo[0]) < 0.000001 and (me.bbox.hi[1] - me.bbox.lo[1]) < 0.000001 {{
    set vert = vert | e
{vp}  }}
}}
mesh.size(targets: vert, size: {o.hz})
'''
if o.budget:
    s += f'mesh.budget(max_cells: {o.budget})\n'

PROBE_T = '''for v in all volumes {
  let one = (all volumes - all volumes) | v
%s  let p = mesh.plan(targets: one)
  print "probe", v, p.status
  for en in p.entities {
    if en.kind == "volume" {
      print "ent", v, en.scheme, en.how
      for al in en.alternatives {
        print "alt", v, al.scheme, al.phase, al.kind, al.message
      }
    }
  }
  if p.status == "will_run" {
    print "est", v, p.estimated_cells
  }
  if p.status == "infeasible" {
    print "why", v, p.failure.message
  }
  for b in p.blockers {
    print "blocker", v, b
  }
}
'''
if o.probe:
    if o.size == "none":
        s += 'mesh.size(targets: all volumes, size: 5.0)\n'
    s += PROBE_T % ('' if o.probe == 'auto' else '  mesh.scheme(targets: one, scheme: "%s")\n' % o.probe)
    print(s, end="")
    raise SystemExit
TG = "all volumes"
if o.zone:
    op, zv = o.zone.split(":")
    cmp = "<" if op == "lt" else ">="
    s += f'''let sel = all volumes - all volumes
for v in all volumes {{
  let zm = model.measure(entity: v)
  if zm.bbox.lo[2] {cmp} {zv} {{
    set sel = sel | v
  }}
}}
'''
    TG = "sel"
if o.strategy:
    s += f'let au = mesh.auto(strategy: "{o.strategy}"' + (f', targets: {TG}' if o.zone else '') + ')\n'
if o.post in ("plan", "run", "full"):
    s += '''let pl = mesh.plan(targets: {TG})
print "status", pl.status
if pl.status == "will_run" {
  print "estimated", pl.estimated_cells
}
for b in pl.blockers {
  print "blocker", b
}
'''.replace('{TG}', TG)
if o.post == "plan":
    s += '''for en in pl.entities {
  if en.kind == "volume" {
    print "ent", en.target, en.scheme, en.how, en.score
    for al in en.alternatives {
      print "alt", en.target, al.scheme, al.phase, al.kind, al.message
    }
  }
}
print "failure", pl.failure
for iv in pl.intervals {
  print "iv", iv.edge, iv.count, iv.why
}
'''
if o.post in ("run", "full"):
    s += '''let m = mesh.run(targets: {TG})
let mi = mesh.info(mesh: m.mesh[0])
print "cells", mi.cells
print "shapes", mi.cell_shapes
let val = mesh.validate(mesh: m.mesh[0])
print "valid", val.valid, val.total
'''
if o.post == "full":
    s += '''let q = mesh.quality(mesh: m.mesh[0], profile: "openfoam")
for mt in q.metrics {
  print "metric", mt.metric, mt.n_fail, mt.summary.max
}
'''.replace('{TG}', TG)
print(s.replace("{TG}", TG), end="")
