import pickle, numpy as np
out, parts = pickle.load(open("mine/meshes.pkl","rb"))
v,f = parts["Disc"]
r=np.hypot(v[:,0],v[:,1]); a=np.arctan2(v[:,1],v[:,0]); o=r>30
bins=np.linspace(-np.pi,np.pi,721); m=np.array([r[o&(a>=bins[i])&(a<bins[i+1])].max() if (o&(a>=bins[i])&(a<bins[i+1])).any() else np.nan for i in range(720)])
idx=np.arange(720); m=np.interp(idx,idx[~np.isnan(m)],m[~np.isnan(m)])
s=np.fft.rfft(m-m.mean()); k=np.argmax(abs(s)); print("disc: outline between",m.min().round(2),"and",m.max().round(2),"mm, strongest harmonic",k)
rol=[mm for l,n,mm in out if n=="Roller" and l=="base"]; print("rollers in the housing of one drive:",len(rol)); print("output pins:",len([1 for l,n,mm in out if n=="OutputPin" and l=="turret"]), len([1 for l,n,mm in out if n=="OutputPin"]))
print({l for l,n,mm in out if n=="Roller"}, {l for l,n,mm in out if n=="OutputPin"})
print("cycloidal gear, ring fixed, crank drives, pins take off: output/crank = -(rollers-lobes)/lobes =", -(len(rol)-k)/k)
