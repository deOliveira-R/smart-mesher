import sys,random,math
import os
HERE=os.path.dirname(os.path.abspath(__file__))
exec(open(os.path.join(HERE,'apex_lib.py')).read())

seed=int(sys.argv[1]); h=float(sys.argv[2]); N=int(sys.argv[3]); Ks=[float(x) for x in sys.argv[4].split(',')]
random.seed(seed)
off=[100.1,99.7,0.3]
ring=[[-1,-1,h],[1,-1,-h],[1,1,h],[-1,1,-h]]
ring=[[off[i]+v[i] for i in range(3)] for v in ring]
apex=[sum(v[i] for v in ring)/4 for i in range(3)]
Fa=[F(x) for x in apex]; Fr=[[F(x) for x in v] for v in ring]
ntri=[]
for j in range(4):
    nv=cross(sub(ring[j],apex),sub(ring[(j+1)%4],apex)); nn=math.sqrt(dot(nv,nv)); ntri.append([x/nn for x in nv])
def hits_of(o1,o2):
    Fo=[F(x) for x in o1]; Fd=[F(o2[i])-F(o1[i]) for i in range(3)]
    dn=math.sqrt(float(dot(Fd,Fd)))
    hs=[]
    for j in range(4):
        r=tri_hit(Fo,Fd,Fr[j],Fr[(j+1)%4],Fa)
        if r: hs.append((float(r[0])*dn,r[1],j))
    return sorted(hs)
bad={K:0 for K in Ks}; badk=0; used=0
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
    orig=hits_of(o,[o[i]+d[i] for i in range(3)])
    near=[x for x in orig if abs(x[0]-L)<1e-6]
    if not near: continue
    net=sum(1 if s else -1 for _,s,_ in near)
    if net==0: continue
    used+=1
    first=min(near); tE=first[0]; kt=first[2]
    o1=[o[i]+tE*d[i] for i in range(3)]
    reb=hits_of(o1,[o1[i]+d[i] for i in range(3)])
    tw=64*eps*(1+max(abs(x) for x in o1))
    entering_sense = first[1]   # sense of the entry crossing
    for K in Ks:
        keep=[]
        for t,s,j in reb:
            nd=abs(dot(ntri[j],d))
            if j==kt: continue
            if K>0 and abs(t)<=K*tw/max(nd,1e-300): continue
            keep.append((t,s,j))
        # clusters
        cl=[]
        for x in sorted(keep):
            if cl and x[0]-cl[-1][-1][0]<=tw: cl[-1].append(x)
            else: cl.append([x])
        sp=[c for c in cl if sum((1 if s!=entering_sense else -1) for _,s,_ in c)>0]
        if sp:
            bad[K]+=1
            if K==Ks[-1] and bad[K]<=4: print('tilt',tilt,'L',L,'orig',[(round(t-L,15),s,j) for t,s,j in orig],'tE-L',tE-L,'kt',kt,'reb',[(f'{t:.3e}',s,j) for t,s,j in reb],'tw',tw)
print("h",h,"seed",seed,"used",used,{K:bad[K] for K in Ks})
