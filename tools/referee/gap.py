src=open('nets.py').read().split("got=nx.Graph()")[0]; exec(src)
rt=np.array([root(i) for i in range(off+1)]); 
for s in 'TB':
    r=rt[lab[s]]; hits=[]
    for net in np.unique(r)[1:]:
        me=r==net; o=ndimage.find_objects(me.astype(int))[0]; g=tuple(slice(max(0,q.start-15),q.stop+15) for q in o)
        if me[g].size>4e6: continue
        dist,ix=ndimage.distance_transform_edt(~me[g],return_indices=True); dist=dist*S; oth=(r[g]>0)&(r[g]!=net)&(dist<.195)
        for y,x in np.argwhere(oth)[:3]: hits.append((round(dist[y,x],3),round((x+g[1].start)*S-M,2),round((y+g[0].start)*S-M,2)))
    print(name,s,len(hits),sorted(hits)[:12])
