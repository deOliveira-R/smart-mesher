# W6-12 TWIST review 3: max distance from the bilinear patch to the vertex-mean fan surface, over dev (validator definition).
# Usage: SEED=n python3 -I sep.py AMP   (AMP: the base corners of the unit square move by uniform +-AMP; heights N(0,1e-3))
import os, random, math
import numpy as np
rng=np.random.default_rng(int(os.environ.get("SEED","1")))
def fan_tris(q):
    a=q.mean(0); return [(q[i],q[(i+1)%4],a) for i in range(4)], a
def pt_tri_dist(p,A,B,C):
    # closest point on triangle (Ericson)
    ab=B-A; ac=C-A; ap=p-A
    d1=ab@ap; d2=ac@ap
    if d1<=0 and d2<=0: return np.linalg.norm(p-A)
    bp=p-B; d3=ab@bp; d4=ac@bp
    if d3>=0 and d4<=d3: return np.linalg.norm(p-B)
    vc=d1*d4-d3*d2
    if vc<=0 and d1>=0 and d3<=0:
        v=d1/(d1-d3); return np.linalg.norm(p-(A+v*ab))
    cp=p-C; d5=ab@cp; d6=ac@cp
    if d6>=0 and d5<=d6: return np.linalg.norm(p-C)
    vb=d5*d2-d1*d6
    if vb<=0 and d2>=0 and d6<=0:
        w=d2/(d2-d6); return np.linalg.norm(p-(A+w*ac))
    va=d3*d6-d5*d4
    if va<=0 and (d4-d3)>=0 and (d5-d6)>=0:
        w=(d4-d3)/((d4-d3)+(d5-d6)); return np.linalg.norm(p-(B+w*(C-B)))
    denom=1/(va+vb+vc); v=vb*denom; w=vc*denom
    return np.linalg.norm(p-(A+ab*v+ac*w))
import sys
AMP=float(sys.argv[1]); worst=0; wl=[]
for trial in range(150):
    base=np.array([[0,0],[1,0],[1,1],[0,1]],float)+rng.uniform(-AMP,AMP,(4,2))
    z=rng.normal(0,1,4)*1e-3
    q=np.c_[base,z]
    tris,a=fan_tris(q)
    A=sum(0.5*np.cross(q[i]-a,q[(i+1)%4]-a) for i in range(4)); n=A/np.linalg.norm(A)
    dev=max(abs((v-a)@n) for v in q)
    m=0
    for s in np.linspace(0,1,41):
        for t in np.linspace(0,1,41):
            P=(1-s)*(1-t)*q[0]+s*(1-t)*q[1]+s*t*q[2]+(1-s)*t*q[3]
            d=min(pt_tri_dist(P,*T) for T in tris)
            m=max(m,d)
    worst=max(worst,m/dev); wl.append(m/dev)
print("worst max-separation / dev over 300 random non-parallelogram quads:", worst)
print("median", sorted(wl)[len(wl)//2])
