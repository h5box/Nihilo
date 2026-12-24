import pcbnew,sys,ctypes,re,collections
for l in open('/proc/self/maps'):
    if '/libwx_baseu-' in l: ctypes.c_void_p.in_dll(ctypes.CDLL(l.split()[-1]),'wxTheAssertHandler').value=None
for f in sys.argv[1:]:
    b=pcbnew.LoadBoard(f); s=b.GetDesignSettings()
    mm=lambda v:int(v*1e6)
    # limits of the factory's capability page as docs/FAB.md quotes them
    s.m_MinClearance=mm(.1);s.m_TrackMinWidth=mm(.1);s.m_ViasMinSize=mm(.25);s.m_MinThroughDrill=mm(.15);s.m_CopperEdgeClearance=mm(.2);s.m_HoleClearance=mm(.2);s.m_HoleToHoleMin=mm(.2);s.m_ViasMinAnnularWidth=mm(.05);s.m_SolderMaskMinWidth=mm(.1)
    for tag in('own','factory'):
        if tag=='own': b2=pcbnew.LoadBoard(f)
        else: b2=b
        pcbnew.WriteDRCReport(b2,'drc.rpt',pcbnew.EDA_UNITS_MILLIMETRES,True)
        t=open('drc.rpt').read()
        print(f.split('/')[-1],tag,collections.Counter(re.findall(r'^\[(\w+)\]',t,re.M)))
        for x in re.findall(r'^\[(?!silk)\w+\].*?(?=^\[|\Z)',t,re.M|re.S)[:6]: print(x)
