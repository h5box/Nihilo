SAME={'100nF':{'2':'1'},'10uF':{'2':'1'},'4.7uF':{'2':'1'},**{k:{'2':'1'} for k in('1k','220R','100k','47k','5.1k','10k','330R','680R','22uF','1uF','10nF')},**{'TS':{}}}
t=lambda k,*n:(k,{str(i+1):x for i,x in enumerate(n)})
W='WS2812B-V6'
parts=dict(
 j=('TYPE-C-31-M-12',{'A4B9':'VBUS','B4A9':'VBUS','A1B12':'G','B1A12':'G','A5':'CC1','B5':'CC2','A6':None,'A7':None,'B6':None,'B7':None,'A8':None,'B8':None,'SH':'G'}),
 rcc1=t('5.1k','CC1','G'),rcc2=t('5.1k','CC2','G'),tvs=t('SMF5.0A','VBUS','G'),
 ldo=t('AP2112K-3.3TRG1','VBUS','G','VBUS',None,'3V'),cin=t('4.7uF','VBUS','G'),cout=t('10uF','3V','G'),
 qp=t('AO3401A','GATE','PS','VL'),dl=t('SMF5.0A','PS','VBUS'),rgp=t('10k','PS','GATE'),rs=t('1k','GATE','QD'),
 qn=t('AO3400A','QG','G','QD'),rgn=t('1k','PWR','QG'),rpd=t('100k','QG','G'),cl=t('1uF','VL','G'),bleed=t('1k','VL','G'),
 shift=t('SN74LV1T34DBVR',None,'STRIP','G','SY','VL'),rdin=t('330R','SY','AD'),
 a=t(W,'VL','AB','G','AD'),b=t(W,'VL','BC','G','AB'),c=t(W,'VL',None,'G','BC'),
 eye=t('ALS-PT19-315C/L177/TR8','3V','LI'),rl=t('10k','LI','G'),cf=t('10nF','LI','G'),
 sw1=t('TS-1187A-B-A-B','MORE','MORE','G','G'),sw2=t('TS-1187A-B-A-B','LESS','LESS','G','G'),
 rled=t('680R','ST','LA'),led=t('KT-0603R','G','LA'),
 mcu=t('CH32V003F4P6',None,None,None,'RST',None,'LI','G',None,'3V','ST','LESS','MORE','PWR',None,None,None,None,'SWIO','STRIP',None),
 c1=t('100nF','3V','G'),c2=t('100nF','RST','G'),c3=t('100nF','VL','G'),c4=t('100nF','VL','G'),c5=t('100nF','VL','G'),c6=t('100nF','VL','G'),
 **{f'tp{i}':t('TP',n) for i,n in enumerate(['GATE','VBUS','VL','3V','G','SWIO'])})
