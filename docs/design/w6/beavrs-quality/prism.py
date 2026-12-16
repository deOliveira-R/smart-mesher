"""Analytic prism layers for the checkMesh criteria (W6-9 QUALITY item 1).

A prism of height h over the triangle t (counter-clockwise or not) has five planar faces, so its
area vectors are exact. `det` is the engine's `cell_determinant` (`det(M) / (tr(M)/3)^3`,
`M = sum_f Sf (x) Sf / |Sf|`); `nonorth` the angle between `d = C_N - C_O` and `Sf` of the face shared
by two prisms (cell centres by the pyramid rule of `fv.rs`). No library code is used: this is the
formula, checked against the engine on the sampled cells printed by `probe.rs`.
"""
import math, sys


def sub(a, b): return [x - y for x, y in zip(a, b)]
def add(a, b): return [x + y for x, y in zip(a, b)]
def mul(a, k): return [x * k for x in a]
def dot(a, b): return sum(x * y for x, y in zip(a, b))
def norm(a): return math.sqrt(dot(a, a))
def cross2(a, b): return a[0] * b[1] - a[1] * b[0]


def prism_faces(t, z0, z1):
    """Outward area vectors and centres of the five faces of the prism over triangle t."""
    t = [list(p) for p in t]
    if cross2(sub(t[1], t[0]), sub(t[2], t[0])) < 0:
        t = t[::-1]
    c2 = [sum(p[0] for p in t) / 3, sum(p[1] for p in t) / 3]
    area = 0.5 * abs(cross2(sub(t[1], t[0]), sub(t[2], t[0])))
    faces = [([0, 0, -area], [c2[0], c2[1], z0]), ([0, 0, area], [c2[0], c2[1], z1])]
    for i in range(3):
        a, b = t[i], t[(i + 1) % 3]
        e = sub(b, a)
        n = [e[1] * (z1 - z0), -e[0] * (z1 - z0), 0.0]  # outward for a counter-clockwise triangle
        faces.append((n, [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (z0 + z1) / 2]))
    return faces


def det3(m):
    return (m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]))


def det(t, h):
    m = [[0.0] * 3 for _ in range(3)]
    for sf, _ in prism_faces(t, 0.0, h):
        k = norm(sf)
        for i in range(3):
            for j in range(3):
                m[i][j] += sf[i] * sf[j] / k
    return det3(m) / ((m[0][0] + m[1][1] + m[2][2]) / 3) ** 3


def centre(faces):
    est = mul([sum(c[i] for _, c in faces) for i in range(3)], 1 / len(faces))
    v3, ctr = 0.0, [0.0] * 3
    for sf, cf in faces:
        p = dot(sf, sub(cf, est))
        ctr = add(ctr, mul(add(mul(cf, 0.75), mul(est, 0.25)), p))
        v3 += p
    return mul(ctr, 1 / v3)


def nonorth(t_o, t_n, z0o, z1o, z0n, z1n, shared):
    """Angle in degrees between d and Sf of the lateral face `shared` (0, 1, 2) of the owner."""
    fo, fn = prism_faces(t_o, z0o, z1o), prism_faces(t_n, z0n, z1n)
    d = sub(centre(fn), centre(fo))
    sf = fo[2 + shared][0]
    return math.degrees(math.acos(min(1.0, abs(dot(d, sf)) / (norm(d) * norm(sf)))))


if __name__ == "__main__":
    # The engine's own cells (probe.rs `Q|sample` rows), the check of this file against the engine.
    for name, t, h, want in [
        ("pass", [[-1.5703335075269742, -0.7905488044917128], [-1.508491162264768, -0.8158414801542524], [-1.4760329872264082, -0.7532414161816783]], 10.0, 1.018273e-2),
        ("fail", [[-1.2756400396592535, -1.6519139402905203], [-1.2912437032355697, -1.6588618827852222], [-1.25984, -1.6600957376457846]], 9.44575, 9.103477e-4),
        ("pass", [[1.88976, -0.62992], [1.88976, -0.5459306666666668], [1.8057706666666669, -0.62992]], 10.0, 1.365496e-2),
    ]:
        print(f"engine {name}: det {want:.6e}  formula {det(t, h):.6e}")
    print()
    import itertools
    # 1. Perfect horizontal layers. Equilateral triangle of side s, height h: det against h / sqrt(A).
    def equilateral(s):
        return [[0, 0], [s, 0], [s / 2, s * math.sqrt(3) / 2]]
    def area(t):
        return 0.5 * abs(cross2(sub(t[1], t[0]), sub(t[2], t[0])))
    print("equilateral prism: h / sqrt(A), det")
    for r in [10, 50, 100, 300, 450, 1000, 1500, 2000, 3000, 5000]:
        a = math.sqrt(3) / 4  # area for s = 1
        h = r * math.sqrt(a)
        print(f"  {r:6}  {det(equilateral(1.0), h):.3e}")
    # The failing sample: its triangle, and the engine's det at its height; then the same triangle with h = 2.5.
    t = [[-1.2756400396592535, -1.6519139402905203], [-1.2912437032355697, -1.6588618827852222], [-1.25984, -1.6600957376457846]]
    print(f"sample triangle: sqrt(A) = {math.sqrt(area(t)):.5f} cm, h / sqrt(A) = {9.44575 / math.sqrt(area(t)):.0f}; det at h = 9.44575 {det(t, 9.44575):.3e}, 5.0 {det(t, 5.0):.3e}, 2.5 {det(t, 2.5):.3e}")
    # Non-orthogonality of horizontal layers: the neighbour across a lateral face is the point reflection of the
    # triangle through the midpoint of the shared edge (a parallelogram split along its diagonal), same layer.
    def reflect(t, i):
        a, b = t[i], t[(i + 1) % 3]
        m = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]
        return [[2 * m[0] - p[0], 2 * m[1] - p[1]] for p in t]
    print("horizontal layers, same triangle shape, any height: non-orthogonality of the three lateral faces (deg)")
    for name, tri in [("equilateral", equilateral(1.0)), ("sample (thin gap triangle)", t), ("30:1 isosceles", [[0, 0], [1, 0], [0.5, 30]])]:
        for h in (2.5, 10.0):
            vals = [nonorth(tri, reflect(tri, i), 0, h, 0, h, i) for i in range(3)]
            print(f"  {name:28} h={h:5}  " + "  ".join(f"{v:7.3f}" for v in vals) + f"   det {det(tri, h):.3e}")
    # z faces: owner above neighbour in one column.
    print("z face of a column: ", nonorth(t, t, 0, 10, 10, 20, 0) if False else "d is along z, Sf along z: 0 deg by construction")
    # 2. Slanted layers: the neighbour across a lateral face has its apex vertex lifted by delta (its bottom
    # corners at z = 0, 0, delta, top at h, h, h + delta); the shared face stays a vertical rectangle.
    def slanted_nonorth(tri, i, h, delta):
        fo = prism_faces(tri, 0, h)
        nb = reflect(tri, i)
        # build the neighbour with per-vertex lift: its three vertices are the two shared (z=0) and the apex.
        # centre of a prism with lifted apex: use the pyramid rule on the exact faces.
        a, b = tri[i], tri[(i + 1) % 3]
        apex = [p for p in nb if all(abs(p[k] - q[k]) > 1e-12 for q in (a, b) for k in (0,))] or nb
        # Simplest exact route: polyhedron centroid by splitting into three tets per layer is overkill;
        # use the vertex mean of the six corners (the pyramid-rule centre differs by a few percent of delta).
        co = centre(fo)
        corners = []
        for p in nb:
            lift = delta if (abs(p[0] - a[0]) > 1e-12 or abs(p[1] - a[1]) > 1e-12) and (abs(p[0] - b[0]) > 1e-12 or abs(p[1] - b[1]) > 1e-12) else 0.0
            corners += [[p[0], p[1], 0 + lift], [p[0], p[1], h + lift]]
        cn = [sum(c[k] for c in corners) / 6 for k in range(3)]
        d = sub(cn, co)
        sf = fo[2 + i][0]
        return math.degrees(math.acos(min(1.0, abs(dot(d, sf)) / (norm(d) * norm(sf)))))
    print("slanted layers (neighbour apex lifted by delta, h = 10), non-orthogonality of the shared lateral face")
    for name, tri in [("sample (thin gap triangle)", t)]:
        for delta in (0.0, 0.01, 0.05, 0.2, 1.0, 3.0):
            print(f"  {name:28} delta {delta:5}  " + "  ".join(f"{slanted_nonorth(tri, i, 10.0, delta):7.3f}" for i in range(3)))
