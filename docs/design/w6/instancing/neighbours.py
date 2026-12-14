import sys, re, collections
# usage: neighbours.py <geometry.xml> [lattice id]
# Per rectangular lattice of a deck: the distinct universes and the distinct
# (universe, neighbour signature) classes. A neighbour outside the array is "W" (the lattice wall).
# Classes are not merged under rotation or mirror (a translation copy has none).
def grids(path):
    t = open(path).read()
    for m in re.finditer(r'<lattice id="(\d+)"[^>]*>(.*?)</lattice>', t, re.S):
        body = m.group(2)
        dim = list(map(int, re.search(r"<dimension>([^<]*)</dimension>", body).group(1).split()))
        u = list(map(int, re.search(r"<universes>([^<]*)</universes>", body, re.S).group(1).split()))
        nx, ny = dim[0], dim[1]
        yield int(m.group(1)), nx, ny, u[: nx * ny]


def classes(nx, ny, g):
    at = lambda i, j: g[(ny - 1 - j) * nx + i] if 0 <= i < nx and 0 <= j < ny else "W"
    c4, c8, cs = set(), set(), set()
    for j in range(ny):
        for i in range(nx):
            n4 = (at(i + 1, j), at(i - 1, j), at(i, j + 1), at(i, j - 1))
            n8 = n4 + (at(i + 1, j + 1), at(i - 1, j + 1), at(i + 1, j - 1), at(i - 1, j - 1))
            u = at(i, j)
            c4.add((u, n4))
            c8.add((u, n8))
            cs.add((u, tuple(x != u for x in n4)))
    return c4, c8, cs


for lid, nx, ny, g in grids(sys.argv[1]):
    if len(sys.argv) > 2 and int(sys.argv[2]) != lid:
        continue
    c4, c8, cs = classes(nx, ny, g)
    print(
        f"lattice {lid}: {nx}x{ny} = {nx*ny} slots, universes {len(set(g))}, (universe, 4 face neighbours) {len(c4)}, "
        f"(universe, 8 neighbours) {len(c8)}, (universe, which faces differ) {len(cs)}"
    )
    print("  slots per universe:", dict(collections.Counter(g)))
