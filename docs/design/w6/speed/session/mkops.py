import sys
# usage: mkops.py <deck dir (abs)> <kind: size|move> <N> > script.smesh
# imports an OpenMC deck, then N small ops of one kind (the per-op overhead probe).
d, kind, n = sys.argv[1], sys.argv[2], int(sys.argv[3])
s = f'let gs = session.stage("{d}/geometry.xml")\nlet ms = session.stage("{d}/materials.xml")\n'
s += 'let imp = model.import_openmc(geometry: {sha256: gs.sha256}, materials: {sha256: ms.sha256})\n'
for i in range(n):
    if kind == "size":  # intent layer only: changes one number
        s += f'mesh.size(targets: all volumes, size: {0.5 + 0.001 * i})\n'
    elif kind == "move":  # model layer: one volume moves a hair
        s += f'model.move(entities: all volumes, delta: [0.0, 0.0, {1e-6 if i % 2 == 0 else -1e-6}])\n'
print(s)
