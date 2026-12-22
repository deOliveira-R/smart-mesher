"""W6-16 EDGE: two probes run locally (macOS) on the dumps of edge.rs, after job 20261222-080048-w616-edge-rev3b.
  python3 probe.py flight DUMP.jsonl...  flight2x forced on EVERY line, split by whether the line is right today
  python3 probe.py b7 DUMP_KUHN0.1.jsonl  the control lines that "skip a grazing face only if entry" loses
"""
import sys, collections
sys.path.insert(0, __file__.rsplit('/', 1)[0])
import classify as C, traces, core, today
from model import Exact, walk
from multiprocessing import get_context

def one(i):
    ln=C.LINES[i]; p0,d=tuple(ln['p0']),tuple(ln['d'])
    _e,st=walk(C.M,ln['cell'],p0,d)
    right = ln['fate']=='Ok' and C.far(p0,d,[(c,t) for c,t,f,o in st])<=C.FAR
    end,s=C.walk_flight(ln['cell'],p0,d)
    r='lost' if end.startswith('Lost') else 'sum off' if abs(sum(t for c,t in s)-ln['len'])>1e-9 else 'ok'
    return (ln['fate'], right, r)

def flight(path):
    traces.setup(path); C.HOLD=C.FAR=1e-12*C.M.scale
    with get_context('fork').Pool() as p: res=p.map(one, range(len(C.LINES)), chunksize=64)
    for right in (True,False):
        sub=[r for r in res if r[1]==right]
        print(path.split('/')[-1], 'right today' if right else 'not right today', len(sub), dict(collections.Counter(r[2] for r in sub)))

def b7(path):
    M=traces.setup(path)
    bad=[]
    for i,ln in enumerate(C.LINES):
        if ln['fate']!='Ok': continue
        p0,d=tuple(ln['p0']),tuple(ln['d'])
        end,st=C.walk_variant("walk: skip a grazing face only if it is the entry face",ln['cell'],p0,d)
        if end.startswith('Lost'): bad.append((i,end))
    print('right total today, lost under B', len(bad), bad)
    for i,_ in bad:
        ln=C.LINES[i]; p0,d=tuple(ln['p0']),tuple(ln['d']); E=Exact(M,p0,d)
        _a,a=walk(M,ln['cell'],p0,d)
        _b,b=C.walk_variant("walk: skip a grazing face only if it is the entry face",ln['cell'],p0,d)
        k=next(j for j in range(min(len(a),len(b))) if (a[j][0],a[j][2])!=(b[j][0],b[j][2]))
        c,t,f,o=b[k]; entry=b[k-1][2] if k else core.NONE
        md,sl,nd,sl0=traces.face_at(M,E,c,f,o)
        ex=C.exact_exit(E,c)
        print(f"line {i} ({ln['kind']}) first difference step {k} cell {c}: today takes face {a[k][2]} t {a[k][1]!r}; B takes face {f} t {t!r}: float n.d {md!r} float slack {sl!r} exact n.d {float(nd)!r} exact slack at p0 {float(sl0)!r} exact exit {ex} line holds cell {E.interval(c) is not None}; B then ends {_b} after {len(b)} steps")

if __name__=='__main__':
    for path in sys.argv[2:]: {'flight':flight,'b7':b7}[sys.argv[1]](path)
