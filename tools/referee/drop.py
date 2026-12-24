import sys,json,subprocess,numpy as np,math
from PIL import Image
from scipy import ndimage,sparse
from scipy.sparse.linalg import spsolve
pads,vias=json.load(open('sp.json')); D=508; s=D/25.4   # 0.05 mm
def ras(e):
    f=sys.argv[1]+'/electronics/gerber/sentinel.'+e
    subprocess.run(['gerbv','-x','png',f'-D{D}','-B0','-b#000000','-f#ffffff',f'-O{-1/25.4:.5f}x{-1/25.4:.5f}',f'-W{52/25.4:.5f}x{40/25.4:.5f}','-o','x.png',f],check=True,capture_output=True)
    return np.array(Image.open('x.png').convert('L'))[::-1]>127
A=[ras('GTL'),ras('GBL')]; ij=lambda x,y:(int((y+1)*s),int((x+1)*s))
def run(net,src,dst,I):
    M=[]
    for k,a in enumerate(A):
        L,_=ndimage.label(a); keep=set()
        for r,n,nn,x,y,w in pads:
            if nn==net: keep.add(L[ij(x,y)])
        for x,y,d,nn in vias:
            if nn==net:
                i,j=ij(x,y); keep|=set(L[i-8:i+9,j-8:j+9].ravel())
        keep.discard(0); M.append(np.isin(L,list(keep)))
    off=M[0].sum(); id0=np.full(M[0].shape,-1); id0[M[0]]=np.arange(off); id1=np.full(M[1].shape,-1); id1[M[1]]=off+np.arange(M[1].sum()); N=off+M[1].sum()
    rows=[];g=[]
    G=0.035e-3*1/1.72e-8   # square conductance
    def add(a,b,c): rows.append(np.c_[a,b]); g.append(np.full(len(a),c))
    for idx in(id0,id1):
        for a,b in((idx[:,:-1],idx[:,1:]),(idx[:-1],idx[1:])):
            m=(a>=0)&(b>=0); add(a[m],b[m],G)
    for x,y,d,nn in vias:
        if nn!=net: continue
        i,j=ij(x,y); gv=math.pi*(d+.018)*.018e-3/(1.6)/1.72e-8
        q=[id_[i-3:i+4,j-3:j+4].ravel() for id_ in(id0,id1)]; m=(q[0]>=0)&(q[1]>=0); add(q[0][m],q[1][m],gv/max(m.sum(),1))
    b=np.zeros(N); fix=[]
    def cells(ref,num):
        o=[]
        for r,n,nn,x,y,w in pads:
            if r==ref and n in num and nn==net:
                i,j=ij(x,y); k=int(w*s/2); c=id0[i-k:i+k+1,j-k:j+k+1].ravel(); o.append(c[c>=0])
        return o
    S=np.concatenate(cells(*src)); T=np.concatenate(cells(*dst)); b[T]=-I/len(T)
    e=np.concatenate(rows); w=np.concatenate(g); 
    Y=sparse.coo_matrix((np.r_[w,w,-w,-w],(np.r_[e[:,0],e[:,1],e[:,0],e[:,1]],np.r_[e[:,0],e[:,1],e[:,1],e[:,0]])),shape=(N,N)).tocsr()
    Y=Y+sparse.coo_matrix((np.full(len(S),1e6),(S,S)),shape=(N,N))
    Y=Y+sparse.identity(N)*1e-9
    v=spsolve(Y.tocsc(),b); print(net,'cells',N,'drop uV',-v[T].mean()*1e6)
run('VBUS',('J2',['A4','B9','A9','B4','A4B9','B4A9']),('U4',['1']),.02844)
