#!/usr/bin/env python3
"""Rows W1 to W6 on the legs of colab.sh. usage: judge.py OUTDIR (the fetched $JOB_OUT)."""
import json, math, re, sys

out = sys.argv[1]
legs = ['run-mini', 'run-8a', 'run-4', 'run-1', 'run-8b', 'run-8c', 'run-i8', 'run-i1']
fuel = math.pi * 0.4096**2 * 20
for l in legs:
    j = json.load(open(f'{out}/{l}/out.json'))
    d = {}
    for e in j['events']:
        if e['event'] == 'print':
            k, _, v = e['text'].partition(' ')
            d.setdefault(k, []).append(v)
    mesh = {int(a): float(b) for a, b in re.findall(r'TopoVolume#(\d+): ([0-9.e+-]+)', d['final_by_owner'][0])}
    cad = {}
    for v in d['cad']:
        m = re.match(r'Volume#(\d+) (\S+)', v)
        cad[int(m[1])] = float(m[2])
    worst = max(abs(mesh[i] - cad[i]) / cad[i] for i in cad)
    fu = [i for i in cad if abs(cad[i] - fuel) / fuel < 1e-9]
    fw = max(abs(mesh[i] - fuel) / fuel for i in fu)
    tm, tc = sum(mesh.values()), sum(cad.values())
    fails = [x for k in ('metric', 'final_metric') for x in d[k] if x.split()[1] != '0']
    codes = [dd['code'] for e in j['events'] if e.get('op') == 'mesh.auto' for dd in e['delta']['diagnostics']]
    print(l, 'error' in j, d['cells'], d['shapes'], d['valid'], d['final_valid'], 'hash', d['final_hashes'], 'state', j['state'][:12],
          'vols', len(cad), len(mesh), 'worst %.2e' % worst, 'fuel', len(fu), '%.2e' % fw, 'total %.2e' % abs((tm - tc) / tc),
          'metric fails', len(fails), 'auto codes', codes, 'estimated', d['estimated'])
