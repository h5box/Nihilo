import pcbnew,json,math,sys,os
for n,pkg in json.loads(os.environ['PACKAGES']).items():
    bd=pcbnew.LoadBoard(f'{pkg}/electronics/{n}.kicad_pcb'); bb=bd.GetBoardEdgesBoundingBox()
    w=bd.GetDesignSettings; ox=bb.GetCenter().x/1e6; oy=bb.GetCenter().y/1e6
    plan=json.load(open(pkg+'/test/plan.json')); W,H=plan['board']['width_mm'],plan['board']['height_mm']
    for p in plan['probes']:
        x=ox-W/2+p['at_mm'][0]; y=oy+H/2-p['at_mm'][1]; L=pcbnew.B_Cu if p['from_below'] else pcbnew.F_Cu
        c=[]
        for q in bd.GetPads():
            if q.IsOnLayer(L):
                P=q.GetPosition(); d=math.hypot(P.x/1e6-x,P.y/1e6-y); c.append((d,q.GetParent().Cast_to_FOOTPRINT().GetReference() if hasattr(q.GetParent(),"Cast_to_FOOTPRINT") else "?",q.GetNumber(),q.GetNetname(),q.GetSizeX()/1e6))
        c.sort(); d,r,num,net,s=c[0]; o=[(round(k[0]-k[4]/2,2),k[2],k[3]) for k in c if k[3]!=net][0]
        want=plan['nets'][p['net']]; print(n,p['name'],want,'ok' if net==want else 'WRONG '+net,r,'off',round(d,3),'size',s,'next foreign pad edge',o)
