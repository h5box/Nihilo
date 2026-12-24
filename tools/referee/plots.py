import subprocess,sys,os,numpy as np
exec(open('nets.py').read().split("cu={s:draw")[0])
o=f'kic-{name}'; os.makedirs(o,exist_ok=True); b=f'{pkg}/electronics/{name}.kicad_pcb'
subprocess.run(['kicad-cli','pcb','export','gerbers','--use-drill-file-origin','-l','F.Cu,B.Cu,F.Mask,B.Mask,F.Paste,B.Paste,F.Silkscreen,B.Silkscreen,Edge.Cuts','-o',o+'/',b],check=True,capture_output=True)
subprocess.run(['kicad-cli','pcb','export','drill','--drill-origin','plot','--excellon-separate-th','-o',o+'/',b],check=True,capture_output=True)
subprocess.run(['kicad-cli','pcb','export','pos','--format','csv','--units','mm','--use-drill-file-origin','--side','front','-o',o+'/pos.csv',b],capture_output=True)
K={'GTL':'F_Cu.gtl','GBL':'B_Cu.gbl','GTS':'F_Mask.gts','GBS':'B_Mask.gbs','GTP':'F_Paste.gtp','GBP':'B_Paste.gbp','GTO':'F_Silkscreen.gto','GBO':'B_Silkscreen.gbo','GKO':'Edge_Cuts.gm1'}
from scipy import ndimage
for k,v in K.items():
    try: a=draw(f'{G}.{k}')
    except Exception as e: print(k,'ours empty?'); continue
    try: c=draw(f'{o}/{name}-{v}')
    except Exception as e: print(k,'theirs empty; ours px',a.sum()); continue
    x=a^c; core=ndimage.binary_opening(x,np.ones((3,3))); print(k,'differ px',int(x.sum()),'more than 2 px deep',int(core.sum()))
