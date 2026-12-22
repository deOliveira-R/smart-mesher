import sys; sys.path.insert(0,'.')
from core import *; from geoms import *; import today, run, flight
import lines as LN
from reference import *
def dbg(case,seed,kind,i,rule,verbose=True):
    g,w,o=case.split('/'); M=build(g,float(w),o)
    sp=LN.gen(M,case,seed,kind,i)
    P0,d=sp['P0'],sp['d']; line=Line(P0,d)
    ref=reference(M,P0,line.o2)
    print('P0',P0,'d',d,'starts',sp['starts'],'limits',sp['limits'])
    print('ref',ref.seq,'full',ref.full,'crit',[float(c) for c in ref.crit])
    for sc in sp['starts']:
        st=today.St(sc,P0,d)
        steps,status,nc=run.run_ray(M,run.RULES[rule],st,sp['limits'])
        print('start',sc,status,steps)
    return M,sp,line,ref
if __name__=='__main__':
    a=sys.argv; dbg(a[1],int(a[2]),a[3],int(a[4]),a[5])
