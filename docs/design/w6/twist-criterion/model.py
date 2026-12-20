#!/usr/bin/env python3
"""W6-12 TWIST, part A: checks on model quads and prisms. Pure Python, no mesh of ours: every number is a
property of the geometry of a bilinear quad or a Prism6, for any mesh and any scale. Run: python3 -I model.py
Sections 1 to 9 are quoted in docs/design/w6/twist-criterion.md (part A); the numbers there are these.
"""
import math, random

def sub(a, b): return [a[i] - b[i] for i in range(3)]
def add(a, b): return [a[i] + b[i] for i in range(3)]
def mul(a, k): return [x * k for x in a]
def dot(a, b): return sum(a[i] * b[i] for i in range(3))
def cross(a, b): return [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]]
def norm(a): return math.sqrt(dot(a, a))
def ang(a, b): return math.atan2(norm(cross(a, b)), dot(a, b))

def corner_normals(q):
    # libMesh Quad::quality(WARP): n_k = (p[k+1]-p[k]) x (p[k-1]-p[k]); the orientation of Ps x Pt at every corner
    return [cross(sub(q[(k+1) % 4], q[k]), sub(q[(k-1) % 4], q[k])) for k in range(4)]

def phi_opp(q):
    n = corner_normals(q); return max(ang(n[0], n[2]), ang(n[1], n[3]))

def phi_all(q):
    n = corner_normals(q); return max(ang(n[i], n[j]) for i in range(4) for j in range(i + 1, 4))

def fan(q):
    ap = mul(add(add(q[0], q[1]), add(q[2], q[3])), 0.25)
    A = [0, 0, 0]; S = 0
    for k in range(4):
        a = mul(cross(sub(q[k], ap), sub(q[(k+1) % 4], ap)), 0.5)
        A = add(A, a); S += norm(a)
    return A, S, ap

def flatness(q):
    # OpenFOAM meshCheck::faceFlatness with the vertex-mean fan; for the symmetric quads used here fc = apex
    A, S, _ = fan(q); return norm(A) / S

def m_validator(q):
    # validate_geometry: max distance of a vertex from the plane through the apex with normal A/|A|, over sqrt(|A|)
    A, S, ap = fan(q); n = [x / norm(A) for x in A]
    return max(abs(dot(sub(p, ap), n)) for p in q) / math.sqrt(norm(A))

def twist_quad(a, b, k):
    # z = k x y on [-a,a] x [-b,b], corners in cyclic order; vertex deviation from the mean plane = k a b
    z = k * a * b
    return [[a, -b, -z], [-a, -b, z], [-a, b, -z], [a, b, z]]

def sweep_quad(w, h, D):
    # side face of a layer: bottom edge A->B of length w along x, top edge D'->C of length w rotated by theta = D/w
    th = D / w
    return [[0, 0, 0], [w, 0, 0], [w*math.cos(th), w*math.sin(th), h], [0, 0, h]]

print("# 1. flatness (OpenFOAM) and the validator measure against the opposite-corner twist, z = k x y, aspect b/a")
print("aspect   phi_opp_deg  flatness     m=dev/sqrt(area)")
for asp in (1, 10, 100, 1000):
    for deg in (0.01, 1, 5, 25.84, 90):
        k = math.tan(math.radians(deg) / 2) / math.sqrt(1 + asp * asp)
        q = twist_quad(1.0, float(asp), k)
        print(f"{asp:6d} {math.degrees(phi_opp(q)):12.4f} {flatness(q):12.8f} {m_validator(q):14.4e}")

print("\n# 2. N(s,t) = P_s x P_t is bilinear in (s,t) and equals sum_k w_k N_k (the corner normals), random quads")
random.seed(12345); worst = 0.0
for _ in range(2000):
    q = [[random.uniform(-1, 1) for _ in range(3)] for _ in range(4)]
    q[0][0] += 2; q[1][1] += 2; q[2][0] -= 2; q[3][1] -= 2
    cn = corner_normals(q)
    for (s, t) in ((0.3, 0.6), (0.5, 0.5), (0.9, 0.1)):
        Ps = add(mul(sub(q[1], q[0]), 1 - t), mul(sub(q[2], q[3]), t))
        Pt = add(mul(sub(q[3], q[0]), 1 - s), mul(sub(q[2], q[1]), s))
        N = cross(Ps, Pt)
        w = [(1-s)*(1-t), s*(1-t), s*t, (1-s)*t]
        Nc = [0, 0, 0]
        for k in range(4): Nc = add(Nc, mul(cn[k], w[k]))
        worst = max(worst, norm(sub(N, Nc)) / norm(N))
print("max relative difference:", worst)

print("\n# 3. volume: Prism6 mapped volume (libMesh quadrature) against the FAN_VERTEX_MEAN_V1 volume, random prisms with")
print("#    arbitrary node positions (no horizontal layers, no vertical columns), fan volume = sum_f A_f . (apex_f - o) / 3")
W2 = [1.5902069087198858469718450103758e-01, 9.0979309128011415302815498962418e-02, 1.5902069087198858469718450103758e-01, 9.0979309128011415302815498962418e-02]
XI = [1.5505102572168219018027159252941e-01, 6.4494897427831780981972840747059e-01, 1.5505102572168219018027159252941e-01, 6.4494897427831780981972840747059e-01]
ET = [1.7855872826361642311703513337422e-01, 7.5031110222608118177475598324603e-02, 6.6639024601470138670269327409637e-01, 2.8001991549907407200279599420481e-01]
ZE = [-math.sqrt(3) / 3, math.sqrt(3) / 3]

def prism_J(x, xi, eta, ze):
    L = [1 - xi - eta, xi, eta]; lz = [(1 - ze) / 2, (1 + ze) / 2]; dL = [(-1, -1), (1, 0), (0, 1)]
    xs = [0, 0, 0]; xe = [0, 0, 0]; xz = [0, 0, 0]
    for j in range(2):
        for i in range(3):
            xs = add(xs, mul(x[3*j+i], dL[i][0] * lz[j])); xe = add(xe, mul(x[3*j+i], dL[i][1] * lz[j]))
            xz = add(xz, mul(x[3*j+i], L[i] * (-0.5 if j == 0 else 0.5)))
    return dot(cross(xs, xe), xz)

def prism_volume(x):
    return sum(W2[i] * prism_J(x, XI[i], ET[i], z) for i in range(4) for z in ZE)

def fan_volume(x):
    o = x[0]; v = 0
    for f in [(0, 2, 1), (3, 4, 5), (0, 1, 4, 3), (1, 2, 5, 4), (2, 0, 3, 5)]:
        p = [x[i] for i in f]; ap = mul([sum(c[i] for c in p) for i in range(3)], 1 / len(p)); A = [0, 0, 0]
        for k in range(len(p)): A = add(A, mul(cross(sub(p[k], ap), sub(p[(k+1) % len(p)], ap)), 0.5))
        v += dot(A, sub(ap, o)) / 3
    return abs(v)

for spread in (0.01, 0.1, 0.3):
    mx = 0.0
    for _ in range(500):
        x = [[0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1], [1, 0, 1], [0, 1, 1]]
        x = [[c + random.uniform(-spread, spread) for c in p] for p in x]
        mx = max(mx, abs(prism_volume(x) - fan_volume(x)) / prism_volume(x))
    print(f"node perturbation {spread}: max relative volume difference {mx:.3e}")

print("\n# 4. exact positivity of the Prism6 Jacobian: J is affine in (xi,eta) and quadratic in zeta along each of the three columns")
def Jcol(x, i, z): return prism_J(x, *{0: (0, 0), 1: (1, 0), 2: (0, 1)}[i], z)
def positive_exact(x):
    for i in range(3):
        f = [Jcol(x, i, z) for z in (-1, 0, 1)]
        a = (f[0] + f[2]) / 2 - f[1]; b = (f[2] - f[0]) / 2
        m = min(f[0], f[2])
        if a > 0 and abs(b) < 2 * a: zs = -b / (2 * a); m = min(m, a*zs*zs + b*zs + f[1])
        if m <= 0: return False
    return True
def positive_sampled(x, n=24):
    return all(prism_J(x, ia/n, ib/n, -1 + 2*iz/n) > 0 for ia in range(n+1) for ib in range(n+1-ia) for iz in range(n+1))
agree = tot = neg = ex_only = sa_only = 0
for _ in range(3000):
    x = [[c + random.uniform(-0.8, 0.8) for c in p] for p in [[0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1], [1, 0, 1], [0, 1, 1]]]
    ex, sa = positive_exact(x), positive_sampled(x)
    tot += 1; agree += (ex == sa); neg += (not ex); ex_only += (sa and not ex); sa_only += (ex and not sa)
print(f"exact column test against a 25x25-triangle x 25-level sampling on {tot} random prisms: agree {agree}, of which not positive {neg}; exact says not positive and sampling misses it {ex_only}; sampling finds a non-positive point the exact test misses {sa_only}")

print("\n# 5. the validator measure m = dev/sqrt(area) against two angles, for a layer face of width w (rotating edge) and height h,")
print("#    top edge shifted by D across the face (edge rotation theta = D/w); D/w = 1e-3 throughout")
print("#    m*4/theta = sqrt(w/h)  and  phi_opp / (4 m) = sqrt(h/w + w/h)  (h/w from 100 down to 0.01)")
print("h/w      theta_rad  phi_opp_rad  m          4m/theta/sqrt(w/h)  phi_opp/(4m sqrt(h/w+w/h))  phi_opp/theta")
for hw in (100.0, 10.0, 1.0, 0.1, 0.01):
    w = 1.0; h = hw; D = 1e-3
    q = sweep_quad(w, h, D); m = m_validator(q); th = D / w; po = phi_opp(q)
    print(f"{hw:<8g} {th:9.2e} {po:11.4e} {m:10.4e} {4*m/th/math.sqrt(w/h):14.4f} {po/(4*m*math.sqrt(h/w+w/h)):22.4f} {po/th:14.4f}")

print("\n# 6. bilinear patch against the FAN_VERTEX_MEAN_V1 fan, z = k x y on [-1,1]^2 (vertex deviation dev = k)")
for k in (0.01, 0.1):
    n = 400; maxsep = 0.0; lens = 0.0; h = 2.0 / n
    for i in range(n):
        for j in range(n):
            x = -1 + (i + .5) * h; y = -1 + (j + .5) * h
            if y >= abs(x): zf = k * x
            elif -y >= abs(x): zf = -k * x
            elif x >= abs(y): zf = k * y
            else: zf = -k * y
            d = abs(k * x * y - zf); maxsep = max(maxsep, d); lens += d * h * h
    print(f"k={k}: max separation {maxsep/k:.4f} dev; unsigned lens volume {lens/(k*4):.4f} dev*area (area 4)")

print("\n# 7. opposite-corner twist at which the flatness of z = k x y reaches a limit")
for fl in (0.9999, 0.999, 0.9, 0.8):
    row = []
    for asp in (1, 1000):
        lo, hi = 0.0, math.radians(179.0)
        for _ in range(100):
            mid = (lo + hi) / 2; k = math.tan(mid / 2) / math.sqrt(1 + asp * asp)
            if flatness(twist_quad(1.0, float(asp), k)) > fl: lo = mid
            else: hi = mid
        row.append(math.degrees(lo))
    print(f"flatness {fl}: phi_opp = {row[0]:.3f} deg (aspect 1), {row[1]:.3f} deg (aspect 1000)")

print("\n# 8. z = k x y: the unit normal never vanishes for any k (N_z = 1) although the corner normals can be far apart")
for deg in (60, 120, 170):
    k = math.tan(math.radians(deg) / 2) / math.sqrt(2); q = twist_quad(1.0, 1.0, k); mn = 1e9
    for i in range(101):
        for j in range(101):
            s_, t_ = i / 100, j / 100
            Ps = add(mul(sub(q[1], q[0]), 1 - t_), mul(sub(q[2], q[3]), t_)); Pt = add(mul(sub(q[3], q[0]), 1 - s_), mul(sub(q[2], q[1]), s_))
            mn = min(mn, norm(cross(Ps, Pt)) / (norm(Ps) * norm(Pt)))
    print(f"phi_opp {math.degrees(phi_opp(q)):6.2f} deg: min |N|/(|Ps||Pt|) over the patch = {mn:.4f}")

print("\n# 9. the validator limit m = 1e-6 as an angle, by aspect a = max(w,h)/min(w,h): phi_opp = 4 m sqrt(h/w + w/h) = 4 m sqrt(a + 1/a)")
for a in (1, 10, 100, 1000):
    phi = 4e-6 * math.sqrt(a + 1 / a)
    print(f"aspect {a:5d}: phi_opp(m=1e-6) = {phi:.3e} rad = {math.degrees(phi):.3e} deg; 90 deg / that = {90/math.degrees(phi):.2e}")

print("\n# 10. OpenFOAM face centre fc against the vertex-mean apex of a quad: Sf . (fc - apex) = 0 for ANY quad")
rng10 = random.Random(10); worst10 = 0.0
for _ in range(2000):
    q = [[rng10.uniform(-1, 1) for _ in range(3)] for _ in range(4)]
    a = mul([sum(p[i] for p in q) for i in range(3)], 0.25)
    Sf = [0.0, 0.0, 0.0]; cs = []; ws = []
    for i in range(4):
        pi, pj = q[i], q[(i + 1) % 4]
        Sf = add(Sf, mul(cross(sub(pi, a), sub(pj, a)), 0.5))
    n = mul(Sf, 1 / norm(Sf))
    for i in range(4):
        pi, pj = q[i], q[(i + 1) % 4]
        ai = mul(cross(sub(pj, pi), sub(a, pi)), 0.5)
        ws.append(dot(n, ai)); cs.append(mul(add(add(pi, pj), a), 1 / 3))
    fc = [sum(ws[i] * cs[i][k] for i in range(4)) / sum(ws) for k in range(3)]
    worst10 = max(worst10, abs(dot(Sf, sub(fc, a))) / norm(Sf) ** 1.5)
print(f"max |Sf.(fc-apex)|/|Sf|^1.5 over 2000 random quads: {worst10:.2e}  (so OpenFOAM's pyramid volume equals the fan volume for every quad cell)")

print("\n# 11. the Jacobian sign and the fan checks of the validator do not imply each other (random perturbed prisms)")
print("#     fan checks = GeomVolume (fan volume > 0), GeomSideTet (apex, loop edge, fan volume centroid: positive for every edge of every face), GeomNormal (outward area vector . (face centroid - cell centroid) > 0), as validate_geometry does for a one-cell face")
FACES11 = [(0, 2, 1), (3, 4, 5), (0, 1, 4, 3), (1, 2, 5, 4), (2, 0, 3, 5)]
def fan_checks(x):
    o = x[FACES11[0][0]]; vol = 0.0; mom = [0.0, 0.0, 0.0]; data = []
    for f in FACES11:
        p = [x[i] for i in f]; n = len(p); ap = mul([sum(c[i] for c in p) for i in range(3)], 1 / n)
        data.append((p, ap))
        for k in range(n):
            a, b = p[k], p[(k + 1) % n]
            v = dot(sub(ap, o), cross(sub(a, o), sub(b, o))) / 6
            vol += v; mom = add(mom, mul([o[i] + ap[i] + a[i] + b[i] for i in range(3)], v / 4))
    if vol <= 0: return False, False, False
    g = mul(mom, 1 / vol); side_ok = True; normal_ok = True
    for p, ap in data:
        n = len(p); A = [0.0, 0.0, 0.0]; w = 0.0; c = [0.0, 0.0, 0.0]
        for k in range(n):
            a, b = p[k], p[(k + 1) % n]
            if dot(sub(ap, g), cross(sub(a, g), sub(b, g))) <= 0: side_ok = False
            A = add(A, mul(cross(sub(a, ap), sub(b, ap)), 0.5))
        L = norm(A)
        if L > 0:
            nh = mul(A, 1 / L)
            for k in range(n):
                a, b = p[k], p[(k + 1) % n]; wk = dot(mul(cross(sub(a, ap), sub(b, ap)), 0.5), nh)
                w += wk; c = add(c, mul([ap[i] + a[i] + b[i] for i in range(3)], wk / 3))
            fc = mul(c, 1 / w) if w != 0 else ap
        else: fc = ap
        if dot(A, sub(fc, g)) <= 0: normal_ok = False
    return True, side_ok, normal_ok
rng11 = random.Random(11); tab = {}; ex1 = {}
for _ in range(20000):
    s_ = rng11.choice([0.2, 0.4, 0.6])
    x = [[c + rng11.uniform(-s_, s_) for c in p] for p in [[0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1], [1, 0, 1], [0, 1, 1]]]
    jp = positive_exact(x); vo, so, no = fan_checks(x); key = (jp, vo and so and no)
    tab[key] = tab.get(key, 0) + 1
    ex1.setdefault(key, x)
print("(Jacobian > 0 exact, all three fan checks pass) -> count of 20000:")
for k in sorted(tab): print(f"  {k}: {tab[k]}")
print("so: Jacobian positive and a fan check fails: %d; fan checks pass and the Jacobian is not positive: %d" % (tab.get((True, False), 0), tab.get((False, True), 0)))
