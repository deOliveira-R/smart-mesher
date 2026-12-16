#!/usr/bin/env python3
"""W6-9 SOLVE-PROFILE: a prototype of the proposed remedy (condition on the hub classes, solve every
residual row alone) on an extracted component, compared with the production solver's answer.

usage: decomp_proto.py COMP.json.gz [SOLUTION.json.gz]

COMP is `iia_replay DUMP --comp 0 --extract COMP` (edges, constraints). SOLUTION is the optional
`--solution` file of the production solver (all edges of the dump; the component's are used).
Pure python, exact integers for the counts, floats for the deviations (sums compared to 1e-9 relative).
Structure it relies on (checked, and the script says so when it does not hold): every class has ONE
distinct goal value (with a multiplicity m = its number of goal terms), every row is an equality with
right-hand side 0 and coefficients +-1, counts are >= 1 with no upper bound.
"""
import os, gzip, json, sys, collections, heapq, math, time

def load(fn):
    return json.load(gzip.open(fn)) if fn.endswith('.gz') else json.load(open(fn))

def build(edges, cons):
    par = {x: x for x in edges}
    def f(x):
        while par[x] != x:
            par[x] = par[par[x]]; x = par[x]
        return x
    goals = collections.defaultdict(list); lin = []
    for r in cons:
        it = r['item']
        if 'Goal' in it:
            goals[it['Goal']['edge']].append(it['Goal']['goal'])
        elif 'Linear' in it:
            acc = collections.Counter()
            for e, k in it['Linear']['terms']: acc[e] += k
            acc = {e: k for e, k in acc.items() if k}
            L = it['Linear']
            if L['rel'] == 'Eq' and L['rhs'] == 0 and sorted(acc.values()) == [-1, 1]:
                a, b = list(acc); par[f(a)] = f(b)
            else:
                lin.append((r['id'], acc, L['rel'], L['rhs']))
        else:
            raise SystemExit('unsupported constraint kind ' + next(iter(it)))
    g = collections.defaultdict(list)
    for e in edges: g[f(e)] += goals.get(e, [])
    cls = {}
    for c, gs in g.items():
        vals = sorted(set(round(x, 9) for x in gs))
        if len(vals) != 1:
            raise SystemExit(f'class with {len(vals)} distinct goals: structure does not hold')
        cls[c] = (gs[0], len(gs))
    rows = []
    for rid, acc, rel, rhs in lin:
        if rel != 'Eq' or rhs != 0: raise SystemExit('row is not an equality with rhs 0')
        d = collections.Counter()
        for e, k in acc.items(): d[f(e)] += k
        d = {c: k for c, k in d.items() if k}
        if any(abs(k) != 1 for k in d.values()): raise SystemExit('coefficient is not +-1')
        rows.append((rid, d))
    return f, cls, rows

def dev(n, g): return abs(n - g) / g

def window(g, D):
    lo = max(1, math.ceil(g * (1 - D) - 1e-9)); hi = math.floor(g * (1 + D) + 1e-9)
    return lo, hi

def best_n(g, m, lo, hi):
    c = min(max(round(g), lo), hi)   # python round: banker's, fix ties below
    cands = {max(lo, min(hi, math.floor(g))), max(lo, min(hi, math.ceil(g))), c}
    return min(cands, key=lambda n: (dev(n, g), n))

def solve_row(priv, signs, cls, wins, T):
    """min sum m*dev over private classes with sum(s*n) = T, n in windows. returns (cost, {class: n}) or None."""
    n = {}; R = T
    for c in priv:
        g, m = cls[c]; lo, hi = wins[c]
        n[c] = best_n(g, m, lo, hi); R -= signs[c] * n[c]
    if R == 0: return sum(cls[c][1] * dev(n[c], cls[c][0]) for c in priv), n
    step = 1 if R > 0 else -1   # change of sum(s*n)
    heap = []
    def push(c):
        g, m = cls[c]; lo, hi = wins[c]; d = step * signs[c]   # change of n_c
        nn = n[c] + d
        if lo <= nn <= hi:
            heapq.heappush(heap, (m * (dev(nn, g) - dev(n[c], g)), c, nn))
    for c in priv: push(c)
    while R != 0:
        if not heap: return None
        dc, c, nn = heapq.heappop(heap)
        n[c] = nn; R -= step; push(c)
    return sum(cls[c][1] * dev(n[c], cls[c][0]) for c in priv), n

def main():
    edges, cons = load(sys.argv[1])
    t0 = time.time()
    f, cls, rows = build(edges, cons)
    deg = collections.Counter(c for _, d in rows for c in d)
    hubs = sorted(c for c, k in deg.items() if k >= 2)
    free = [c for c in cls if c not in deg]
    print(f'classes {len(cls)} rows {len(rows)} hubs {len(hubs)} private {len(deg)-len(hubs)} classes in no row {len(free)}')
    forced = {c: min(dev(n, g) for n in {max(1, math.floor(g)), max(1, math.ceil(g))}) for c, (g, m) in cls.items()}
    D0 = max(forced.values())
    wins = {c: window(cls[c][0], D0) for c in cls}
    print(f'forced maximum deviation D0 = {D0:.9f}')
    hubset = set(hubs)
    rows_of = collections.defaultdict(list)
    for ri, (_, d) in enumerate(rows):
        for c in d:
            if c in hubset: rows_of[c].append(ri)
    fixed = {}
    def row_eval(ri):
        """cost of row ri with the fixed hubs given and the unfixed ones free at zero cost (a relaxation)."""
        rid, d = rows[ri]
        priv = [c for c in d if c not in hubset]
        free = [c for c in d if c in hubset and c not in fixed]
        T = -sum(d[c] * fixed[c] for c in d if c in fixed)
        n = {}; R = T; cost_of = {}
        for c in priv + free:
            g, m = cls[c]; lo, hi = wins[c]
            m = m if c in priv else 0
            cost_of[c] = m
            n[c] = best_n(g, max(m, 1), lo, hi); R -= d[c] * n[c]
        if R == 0:
            return sum(cost_of[c] * dev(n[c], cls[c][0]) for c in n), n
        step = 1 if R > 0 else -1
        heap = []
        def push(c):
            g = cls[c][0]; lo, hi = wins[c]; nn = n[c] + step * d[c]
            if lo <= nn <= hi:
                heapq.heappush(heap, (cost_of[c] * (dev(nn, g) - dev(n[c], g)), c, nn))
        for c in n: push(c)
        while R != 0:
            if not heap: return None
            dc, c, nn = heapq.heappop(heap)
            n[c] = nn; R -= step; push(c)
        return sum(cost_of[c] * dev(n[c], cls[c][0]) for c in n), n
    prod = None
    if len(sys.argv) > 2:
        sol = {a_: n_ for a_, n_ in load(sys.argv[2])}
        cv = {}
        for e in edges: cv.setdefault(f(e), sol[e])
        prod = (max(dev(cv[c], cls[c][0]) for c in cls), sum(cls[c][1] * dev(cv[c], cls[c][0]) for c in cls))
    best = [float('inf') if prod is None else prod[1] * (1 + 1e-9) + 1e-9, None]
    order = sorted(hubs, key=lambda c: (deg[c], c))
    hubcost = lambda c, n: cls[c][1] * dev(n, cls[c][0])
    mincost = {c: min(hubcost(c, n) for n in range(wins[c][0], wins[c][1] + 1)) for c in hubs}
    suffix = [0.0] * (len(order) + 1)
    for i in range(len(order) - 1, -1, -1): suffix[i] = suffix[i + 1] + mincost[order[i]]
    rowcost = [0.0] * len(rows)
    for ri in range(len(rows)):
        r = row_eval(ri)
        if r is None: print('root relaxation infeasible'); return
        rowcost[ri] = r[0]
    root_lb = suffix[0] + sum(rowcost)
    print(f'root lower bound (hubs at their own optimum, every row relaxed with the hubs free): {root_lb:.6f}' + (f'; production sum {prod[1]:.6f}; gap {(prod[1]-root_lb)/prod[1]:.3e}' if prod else ''))
    if os.environ.get('ROOT_ONLY'): return
    nodes = [0]
    def dfs(i, hc):
        nodes[0] += 1
        if i == len(order):
            tot = hc + sum(rowcost)
            if tot < best[0]: best[0] = tot; best[1] = dict(fixed)
            return
        c = order[i]; lo, hi = wins[c]
        cands = sorted(range(lo, hi + 1), key=lambda n: (hubcost(c, n), n))
        for n in cands:
            nh = hc + hubcost(c, n)
            if nh + suffix[i + 1] + sum(rowcost) - sum(rowcost[ri] for ri in rows_of[c]) >= best[0]: 
                if nh + suffix[i + 1] >= best[0]: break
            fixed[c] = n
            old = [(ri, rowcost[ri]) for ri in rows_of[c]]
            ok = True
            for ri in rows_of[c]:
                r = row_eval(ri)
                if r is None: ok = False; break
                rowcost[ri] = r[0]
            if ok and nh + suffix[i + 1] + sum(rowcost) < best[0]:
                dfs(i + 1, nh)
            for ri, v in old: rowcost[ri] = v
            del fixed[c]
    dfs(0, 0.0)
    print(f'hub search: {nodes[0]} nodes over {len(hubs)} hubs;', 'incumbent from the production answer' if prod else 'no incumbent given')
    if best[1] is None:
        print('NO assignment with a sum below the production answer: the production answer is optimal in the sum (to 1e-9 relative)')
        return
    h = best[1]; cur = best[0]
    print(f'best hub assignment found, total sum {cur:.6f}')
    # assemble
    val = dict(h); fixed.clear(); fixed.update(h)
    for ri in range(len(rows)):
        r = row_eval(ri)
        val.update({c: v for c, v in r[1].items() if c not in hubset})
    for c in free:
        g, m = cls[c]; lo, hi = wins[c]; val[c] = best_n(g, m, lo, hi)
    mx = max(dev(val[c], cls[c][0]) for c in cls); sm = sum(cls[c][1] * dev(val[c], cls[c][0]) for c in cls)
    print(f'PROTOTYPE   max {mx:.9f} sum {sm:.6f}  ({time.time()-t0:.2f}s)')
    if len(sys.argv) > 2:
        sol = {a: n for a, n in load(sys.argv[2])}
        cv = {}
        for e in edges:
            cv.setdefault(f(e), sol[e])
        for e in edges:
            assert sol[e] == cv[f(e)]
        pmx = max(dev(cv[c], cls[c][0]) for c in cls); psm = sum(cls[c][1] * dev(cv[c], cls[c][0]) for c in cls)
        print(f'PRODUCTION  max {pmx:.9f} sum {psm:.6f}')
        same = sum(1 for c in cls if cv[c] == val[c])
        rel = (psm - sm) / sm
        print(f'classes with the same count: {same}/{len(cls)}; production sum minus prototype sum = {psm-sm:.6g} ({rel:.3e} relative)')
        diff = [(c, cls[c], cv[c], val[c]) for c in cls if cv[c] != val[c]][:8]
        for d in diff: print('  differs: class', d[0], 'goal/m', d[1], 'production', d[2], 'prototype', d[3])

main()
