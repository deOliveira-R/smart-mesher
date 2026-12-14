#!/usr/bin/env python3
"""Run one script under the release binary, sample that exact pid, report rusage.
usage: sampl.py <smesh> <dir> <script> <out-prefix> [interval-ms=5] [threads=1]
Writes <out>.sample (macOS sample call tree), <out>.json (smesh output); prints wall/user/sys."""
import os, subprocess, sys, time
sm, d, sc, out = sys.argv[1:5]
ms = sys.argv[5] if len(sys.argv) > 5 else "5"
env = dict(os.environ, RAYON_NUM_THREADS=sys.argv[6] if len(sys.argv) > 6 else "1")
t0 = time.time()
p = subprocess.Popen([sm, "--json", "run", sc], cwd=d, env=env, stdout=open(out + ".json", "w"), stderr=subprocess.DEVNULL)
s = subprocess.Popen(["sample", str(p.pid), "3000", ms, "-file", out + ".sample"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
_, st, ru = os.wait4(p.pid, 0)
wall = time.time() - t0
p.returncode = 0
s.wait(timeout=120)
print(f"{out}: wall {wall:.1f}s user {ru.ru_utime:.2f}s sys {ru.ru_stime:.2f}s status {st}")
