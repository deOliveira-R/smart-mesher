import sys
# usage: mk.py <name> <size-stmt> <strategy> [post]   writes <name>.smesh in cwd.
# size is one smesh statement (or ""); strategy is a mesh.auto strategy name or "none";
# post is appended verbatim ("\n" in it becomes a newline).
name, size, strat = sys.argv[1:4]
post = sys.argv[4] if len(sys.argv) > 4 else ""
if post.endswith(".txt"):
    post = open(post).read()
s = 'let gs = session.stage("geometry.xml")\nlet ms = session.stage("materials.xml")\n'
s += 'let imp = model.import_openmc(geometry: {sha256: gs.sha256}, materials: {sha256: ms.sha256})\n'
s += 'print "counts", count(all vertices), count(all edges), count(all faces), count(all volumes)\n'
if size.endswith(".txt"):
    size = open(size).read()
if size:
    s += size.replace("\\n", "\n") + "\n"
if strat != "none":
    s += f'let au = mesh.auto(strategy: "{strat}")\nprint "auto ok"\n'
s += post.replace("\\n", "\n") + "\n"
open(name + ".smesh", "w").write(s)
