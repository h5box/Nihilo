# registry land patterns against KiCad's library
import pcbnew,re,sys,math,os
L='/usr/share/kicad/footprints/'
W={'passive#0603':['Resistor_SMD.pretty/R_0603_1608Metric','Capacitor_SMD.pretty/C_0603_1608Metric'],'passive#0805':['Capacitor_SMD.pretty/C_0805_2012Metric'],
'mcu/ch32v003#TSSOP-20':['Package_SO.pretty/TSSOP-20_4.4x6.5mm_P0.65mm'],'power/ap2112k#SOT-23-5':['Package_TO_SOT_SMD.pretty/SOT-23-5'],'logic/level-shift#SOT-23-5-TI':['Package_TO_SOT_SMD.pretty/SOT-23-5'],
'transistor/ao3400a#SOT-23':['Package_TO_SOT_SMD.pretty/SOT-23'],'diode/1n4148w#SOD-123':['Diode_SMD.pretty/D_SOD-123'],'diode/esd5z5v0#SOD-523':['Diode_SMD.pretty/D_SOD-523'],'diode/smf5v0a#SMF':['Diode_SMD.pretty/D_SMF'],
'led/indicator#LED-0603':['LED_SMD.pretty/LED_0603_1608Metric'],'led/ws2812b#WS2812B':['LED_SMD.pretty/LED_WS2812B_PLCC4_5.0x5.0mm_P3.2mm'],
'connector/usb-c#USB-C-31-M-12':['Connector_USB.pretty/USB_C_Receptacle_HRO_TYPE-C-31-M-12'],'sensor/sht40#DFN-4-1.5':['Sensor_Humidity.pretty/Sensirion_DFN-4_1.5x1.5mm_P0.8mm_SHT4x_NoCentralPad','Sensor_Humidity.pretty/Sensirion_DFN-4-1EP_1.5x1.5mm_P0.8mm_SHT4x'],
'switch/ts1187a#SW-TS-1187A':['Button_Switch_SMD.pretty/SW_Push_1P1T_XKB_TS-1187A'],'connector/header#PinHeader-1x4':['Connector_PinHeader_2.54mm.pretty/PinHeader_1x04_P2.54mm_Vertical']}
import os,glob
R=os.environ['NIHILO_REPO']+'/registry/'
num=lambda s:float(s)
for k,v in W.items():
    pk,fp=k.split('#'); t=open(R+pk+'/package.nhl').read(); b=t.split('footprint "%s" {'%fp)[1]
    ours=re.findall(r'(pad (\S+)|hole) (?:(smd|tht) )?(?:\w+ )?([\d.]+)mm(?: x ([\d.]+)mm)? at (-?[\d.]+)mm (-?[\d.]+)mm(?: drill ([\d.]+)mm(?: x ([\d.]+)mm)?)?',b.split('courtyard')[0].split('\n    }')[0])
    for f in v:
        p=L+f+'.kicad_mod'
        if not os.path.exists(p): print(k,'no',f, [os.path.basename(x) for x in glob.glob(os.path.dirname(p)+'/*') if re.search('SHT4|TS-1187|SMF',x)]);continue
        F=pcbnew.FootprintLoad(os.path.dirname(p),os.path.basename(f))
        print('==',k,f)
        th=[(q.GetNumber(),q.GetPos0().x/1e6,-q.GetPos0().y/1e6,q.GetSize().x/1e6,q.GetSize().y/1e6,q.GetOrientationDegrees(),q.GetDrillSize().x/1e6,q.GetDrillSize().y/1e6) for q in F.Pads()]
        print(' ours',[(o[1] or 'hole',num(o[5]),num(o[6]),num(o[3]),o[4],o[7],o[8]) for o in ours][:24]); print(' kicad',[tuple(round(x,3) if isinstance(x,float) else x for x in z) for z in th])
