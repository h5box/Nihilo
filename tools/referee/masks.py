import sys,subprocess,os,numpy as np,json
sys.argv=[sys.argv[0]]+sys.argv[1:]
src=open('nets.py').read().split("got=nx.Graph()")[0]; exec(src)
mask={s:draw(G+'.G'+s+'S') for s in 'TB'}; paste={s:draw(G+'.G'+s+'P') for s in 'TB'}; silk={s:draw(G+'.G'+s+'O') for s in 'TB'}
rt=np.array([root(i) for i in range(off+1)])
print('files negative? mask share',mask['T'].mean())
for s in 'TB':
    m=mask[s]; l,n=ndimage.label(m); bad=0; expo=0
    objs=ndimage.find_objects(l)
    for i,o in enumerate(objs,1):
        reg=(l[o]==i); ids=set(rt[np.unique(lab[s][o][reg])])-{0}
        if len(ids)>1: 
            bad+=1; print(s,'opening shows',len(ids),'nets at',o[1].start*S-M,o[0].start*S-M)
    # copper exposed that is not inside a pad flash: distance from pad mask is by margin 0
    print(s,'openings',n,'paste outside mask px',int((paste[s]&~ndimage.binary_dilation(m)).sum()),'silk on openings px',int((silk[s]&m).sum()))
    for a,b,d in pth:
        if d==.3:
            w,q=disc(a,b,d+0.0); 
            if (m[w]&q).any(): print(s,'via hole in opening',a)
    # smallest web between openings
    d=ndimage.distance_transform_edt(~m)*S
    # clearance: other-net copper to opening
    mn=9
    for i,o in enumerate(objs,1):
        g=tuple(slice(max(0,q.start-20),q.stop+20) for q in o); reg=l[g]==i; ids=set(rt[np.unique(lab[s][g][reg])])-{0}
        dist=ndimage.distance_transform_edt(~reg)*S; oth=(lab[s][g]>0)&~np.isin(rt[lab[s][g]],list(ids))
        if oth.any(): mn=min(mn,dist[oth].min())
    print(s,'closest copper of another net to an opening',round(mn,3))
    # gap between nets and narrowest copper
    r=rt[lab[s]]
    mg=9
    for net in np.unique(r)[1:]:
        me=r==net; o=ndimage.find_objects(me.astype(int))[0]; g=tuple(slice(max(0,q.start-15),q.stop+15) for q in o)
        if me[g].size>4e6: continue
        dist=ndimage.distance_transform_edt(~me[g])*S; oth=(r[g]>0)&(r[g]!=net)
        if oth.any(): mg=min(mg,dist[oth].min())
    print(s,'smallest gap of nets',round(mg-S,3),'(+-0.02)')
