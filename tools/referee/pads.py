import pcbnew,json,sys
b=pcbnew.LoadBoard(sys.argv[1]); bb=b.GetBoardEdgesBoundingBox(); W,H=float(sys.argv[2]),float(sys.argv[3]); ox=bb.GetCenter().x/1e6-W/2; oy=bb.GetCenter().y/1e6+H/2
out=[]
for f in b.GetFootprints():
    for q in f.Pads(): 
        p=q.GetPosition(); out.append([f.GetReference(),q.GetNumber(),q.GetNetname(),p.x/1e6-ox,oy-p.y/1e6,min(q.GetSizeX(),q.GetSizeY())/1e6])
via=[[v.GetPosition().x/1e6-ox,oy-v.GetPosition().y/1e6,v.GetDrillValue()/1e6,v.GetNetname()] for v in b.GetTracks() if v.GetClass()=='PCB_VIA']
json.dump([out,via],open(sys.argv[4],'w'))
