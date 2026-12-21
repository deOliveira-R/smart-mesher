import sys,random,math
import os
HERE=os.path.dirname(os.path.abspath(__file__))
exec(open(os.path.join(HERE,'apex_lib.py')).read())

seed=int(sys.argv[1]); h=float(sys.argv[2]); N=int(sys.argv[3]); rules=sys.argv[4].split(',')
random.seed(seed)
off=[100.1,99.7,0.3]
ring=[[-1,-1,h],[1,-1,-h],[1,1,h],[-1,1,-h]]
ring=[[off[i]+v[i] for i in range(3)] for v in ring]
apex=[sum(v[i] for v in ring)/4 for i in range(3)]
Fa=[F(x) for x in apex]; Fr=[[F(x) for x in v] for v in ring]
ntri=[]
for j in range(4):
    nv=cross(sub(ring[j],apex),sub(ring[(j+1)%4],apex)); nn=math.sqrt(dot(nv,nv)); ntri.append([x/nn for x in nv])
def hits_of(o1,d):
    o2=[o1[i]+d[i] for i in range(3)]
    Fo=[F(x) for x in o1]; Fd=[F(o2[i])-F(o1[i]) for i in range(3)]
    dn=math.sqrt(float(dot(Fd,Fd)))
    hs=[]
    for j in range(4):
        r=tri_hit(Fo,Fd,Fr[j],Fr[(j+1)%4],Fa)
        if r: hs.append((float(r[0])*dn,r[1],j))
    return sorted(hs)
def clusters(hs,tw):
    cl=[]
    for x in sorted(hs):
        if cl and x[0]-cl[-1][-1][0]<=tw: cl[-1].append(x)
        else: cl.append([x])
    return cl
REG=5e-4
def walk(o,d,X,rule,ev0=None):
    """returns list of (param along orig, exits) ; X=+1: sense True is outward"""
    flips=0; kt=None; entered=False; tot=0.0; log=[]
    for step in range(12):
        tw=64*eps*(1+max(abs(x) for x in o))
        hs=hits_of(o,d)
        hs=[x for x in hs if x[0]>=-tw]
        if entered:
            if rule=='cur': hs=[x for x in hs if x[0]>tw]
            elif rule=='tri': hs=[x for x in hs if x[2]!=kt]
        cl=clusters(hs,tw)
        ex=None
        for c in cl:
            net=sum(1 if (s==(X==1)) else -1 for _,s,_ in c)
            if net>0: ex=(c,); break
        if ex is None: break
        c=ex[0]
        s0=c[0][0]
        if tot+s0>2*REG: break
        out=[x for x in c if x[1]==(X==1)]
        kt=min(out,key=lambda x:x[2])[2] if True else None
        # representative: first outward member by param
        kt=sorted(out)[0][2]
        o=[o[i]+max(s0,0)*d[i] for i in range(3)]
        tot+=max(s0,0); X=-X; flips+=1; entered=True; log.append((s0,kt))
    return flips,log,o
par={r:0 for r in rules}; exc={r:0 for r in rules}; big={r:0 for r in rules}
bad={r:0 for r in rules}; used=0; hist={r:{} for r in rules}
for trial in range(N):
    k=random.randrange(4); A,B=ring[k],ring[(k+1)%4]
    a=random.random()
    u=[a*x+(1-a)*y for x,y in zip(sub(A,apex),sub(B,apex))]
    if random.random()<0.5: u=[-x for x in u]
    tilt=random.choice([-1,1])*10**random.uniform(-9,-1)
    un=math.sqrt(dot(u,u)); u=[x/un for x in u]
    d=[u[i]+tilt*ntri[k][i] for i in range(3)]; dn=math.sqrt(dot(d,d)); d=[x/dn for x in d]
    L=random.uniform(0.5,5)
    o=[apex[i]-L*d[i] for i in range(3)]
    # truth on the original line from o
    o_start=[o[i]+(L-5e-4)*d[i] for i in range(3)]
    orig=hits_of(o_start,d)
    near=[x for x in orig if abs(x[0]-5e-4)<REG]
    if not near: continue
    tw=64*eps*(1+max(abs(x) for x in o_start))
    X0=1 if near[0][1] else -1
    # truth: tracker on the original line (never rebuilt): clusters, alternate
    cl=clusters(near,tw); X=X0; nt=0
    for c in cl:
        net=sum(1 if (s==(X==1)) else -1 for _,s,_ in c)
        if net>0: nt+=1; X=-X
    used+=1
    for r in rules:
        # start: first step from o (far before), exact same as tracker
        fl,log,_=walk(o_start,d,X0,r)
        hist[r][(fl,nt)]=hist[r].get((fl,nt),0)+1
        if (fl-nt)%2: par[r]+=1
        if fl>nt: exc[r]+=1
        if fl>=4: big[r]+=1
        if fl!=nt:
            bad[r]+=1
            if False: print(r,'tilt',tilt,'truth',nt,'got',fl,[(round(t-5e-4,15),s,j) for t,s,j in orig if abs(t-5e-4)<1e-6],log)
print(f"h={h} seed={seed} used={used}", {r:dict(flips_ne_truth=bad[r],wrong_end_cell=par[r],extra_flips=exc[r],four_or_more_flips=big[r]) for r in rules})
