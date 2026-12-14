#!/usr/bin/env python3
"""A/B user CPU of one script under two binaries, alternating. usage: ab.py <dir> <script> <binA> <binB> [reps=2] [threads=1]"""
import os, subprocess, sys, time, hashlib
d, sc, a, b = sys.argv[1:5]
reps = int(sys.argv[5]) if len(sys.argv) > 5 else 2
env = dict(os.environ, RAYON_NUM_THREADS=sys.argv[6] if len(sys.argv) > 6 else "1")
def run(bn):
    t0 = time.time()
    p = subprocess.Popen([bn, "--json", "run", sc], cwd=d, env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    out = p.stdout.read(); _, st, ru = os.wait4(p.pid, 0)
    return ru.ru_utime + ru.ru_stime, time.time() - t0, hashlib.sha256(out).hexdigest()[:10]
for i in range(reps):
    for n, bn in (("A", a), ("B", b)):
        c, w, h = run(bn)
        print(f"{n} cpu {c:.2f}s wall {w:.1f}s out {h}", flush=True)
