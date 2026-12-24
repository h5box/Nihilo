import pcbnew,subprocess,shutil,sys
src=sys.argv[1][:-3]
import os; os.makedirs('fault',exist_ok=True)
shutil.copy(src+'pro','fault/f.kicad_pro')
b=pcbnew.LoadBoard(src+'pcb'); t=[x for x in b.GetTracks() if x.GetClass()=='PCB_TRACK']
b.Remove(t[10]); t[40].Move(pcbnew.VECTOR2I(150000,0)); b.Save('fault/f.kicad_pcb')
b=pcbnew.LoadBoard('fault/f.kicad_pcb'); print(pcbnew.WriteDRCReport(b,'fault/r.rpt',pcbnew.EDA_UNITS_MILLIMETRES,True)); print(open('fault/r.rpt').read()[:900])
