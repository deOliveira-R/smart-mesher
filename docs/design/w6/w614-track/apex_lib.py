# Exact-rational helpers (line-triangle crossing), from the W6-14 review probe.
from fractions import Fraction as F
import random, math
eps=2.0**-52
def sub(a,b): return [x-y for x,y in zip(a,b)]
def cross(a,b): return [a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]
def dot(a,b): return sum(x*y for x,y in zip(a,b))
def tri_hit(o,d,A,B,C):
    # exact line-triangle (Moller), returns (t, sense) or None; non-degenerate assumed
    e1=sub(B,A); e2=sub(C,A); n=cross(e1,e2); nd=dot(n,d)
    if nd==0: return None
    t=dot(n,sub(A,o))/nd
    p=[o[i]+t*d[i] for i in range(3)]
    def inside(P,Q,R):
        return dot(cross(sub(Q,P),sub(p,P)),n)
    s=[inside(A,B,C),inside(B,C,A),inside(C,A,B)]
    if all(x>0 for x in s) or all(x<0 for x in s): return (t, nd>0)
    return None
