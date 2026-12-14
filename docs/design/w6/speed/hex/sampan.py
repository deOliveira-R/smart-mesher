#!/usr/bin/env python3
"""Inclusive sample counts per function from a macOS `sample` file.

usage: sampan.py <sample.txt> [pattern ...]
Without patterns: the 40 functions with the most inclusive samples. With patterns (regex on the
symbol name): the inclusive count of each. Recursion is counted once per stack (a frame is
skipped when the same symbol is already an ancestor). Threads are reported separately
(main = the thread whose stack holds `main`), the percentages are of all samples (busy and idle
frames excluded: `__psynch_cvwait`, `_pthread_cond_wait`, `semaphore_wait`, `__ulock_wait`).
"""
import re, sys, collections

IDLE = re.compile(r"__psynch_cvwait|_pthread_cond_wait|semaphore_wait|__ulock_wait|mach_msg|__semwait|kevent|__workq_kernreturn|_pthread_wqthread")
line_re = re.compile(r"^([ +!:|]*?)(\d+) (.*)$")


def parse(path):
    inc = collections.Counter()
    per_thread = {}
    cur = None
    stack = []
    in_graph = False
    for raw in open(path, errors="replace"):
        raw = raw.rstrip("\n")
        if raw.startswith("Call graph:"):
            in_graph = True
            continue
        if raw.startswith("Total number in stack") or raw.startswith("Sort by top of stack"):
            break
        if not in_graph:
            continue
        m = line_re.match(raw)
        if not m:
            continue
        depth, n, rest = len(m.group(1)), int(m.group(2)), m.group(3)
        if re.match(r"Thread_\d+", rest):
            cur = rest.split()[0]
            per_thread[cur] = {"total": n, "idle": 0, "inc": collections.Counter()}
            stack = []
            continue
        name = re.sub(r"\s+\(in .*", "", rest)
        name = re.sub(r"\s+\+\s+\d+.*", "", name)
        while stack and stack[-1][0] >= depth:
            stack.pop()
        stack.append((depth, name))
        names = [s[1] for s in stack]
        if names.count(name) == 1 and cur:
            per_thread[cur]["inc"][name] += n
        if name in ("__psynch_cvwait", "__ulock_wait", "__ulock_wait2", "semaphore_wait_trap", "mach_msg2_trap", "__workq_kernreturn", "kevent"):
            per_thread[cur]["idle"] += n
    return per_thread


def main():
    path = sys.argv[1]
    pats = sys.argv[2:]
    th = parse(path)
    total = sum(t["total"] for t in th.values())
    idle = sum(t["idle"] for t in th.values())
    busy = total - idle
    print(f"threads {len(th)}  samples {total}  idle {idle}  busy {busy}")
    for k, t in sorted(th.items(), key=lambda kv: -kv[1]["total"])[:6]:
        print(f"  {k}: total {t['total']} idle {t['idle']} busy {t['total'] - t['idle']}")
    agg = collections.Counter()
    for t in th.values():
        agg.update(t["inc"])
    if pats:
        for p in pats:
            r = re.compile(p)
            s = sum(v for k, v in agg.items() if r.search(k))
            print(f"{s:8d} {100 * s / max(busy, 1):6.1f}%  {p}")
    else:
        for k, v in agg.most_common(60):
            print(f"{v:8d} {100 * v / max(busy, 1):6.1f}%  {k[:140]}")


main()
