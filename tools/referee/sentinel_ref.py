SAME={'100nF':{'2':'1'},'10uF':{'2':'1'},'4.7uF':{'2':'1'},**{k:{'2':'1'} for k in('1k','220R','100k','47k','5.1k','10k','330R','680R','22uF','1uF','10nF')}}
t=lambda k,*n:(k,{str(i+1):x for i,x in enumerate(n)})
parts=dict(
 rled=t('1k','ST','LA'),dled=t('KT-0603G','G','LA'),
 rtop=t('100k','VBUS','VS'),rbot=t('47k','VS','G'),cs=t('100nF','VS','G'),
 j=('PZ254V-11-04P',{'1':'G','2':'L2','3':'L3','4':'G'}),
 rtx=t('1k','TX','L2'),rrx=t('1k','RX','L3'),dtx=t('ESD5Z5.0T1G','L2','G'),drx=t('ESD5Z5.0T1G','L3','G'),
 env=t('SHT40-AD1B-R2','SDA','SCL','3V','G'),oled=t('HS96L03W2C03','G','3V','SCL','SDA'),
 sw=t('TS-1187A-B-A-B','BTN','BTN','G','G'),
 bz=t('MLT-8530','3V','BN',None,None),q=t('AO3400A','QG','G','BN'),rg=t('220R','TONE','QG'),rpd=t('100k','QG','G'),
 dfly=t('1N4148W','3V','BN'),cb=t('10uF','3V','G'),
 usb=('TYPE-C-31-M-12',{'A4B9':'VBUS','B4A9':'VBUS','A1B12':'G','B1A12':'G','A5':'CC1','B5':'CC2','A6':None,'A7':None,'B6':None,'B7':None,'A8':None,'B8':None,'SH':'G'}),
 rcc1=t('5.1k','CC1','G'),rcc2=t('5.1k','CC2','G'),tvs=t('SMF5.0A','VBUS','G'),
 ldo=t('AP2112K-3.3TRG1','VBUS','G','VBUS',None,'3V'),cin=t('4.7uF','VBUS','G'),cout=t('10uF','3V','G'),
 c1=t('100nF','3V','G'),c2=t('100nF','3V','G'),c3=t('100nF','RST','G'),
 mcu=t('CH32V003F4P6',None,'TX','RX','RST',None,'VS','G',None,'3V','BTN','SDA','SCL','ST',None,None,None,None,'SWIO','TONE',None),
 **{f'tp{i}':t('TP',n) for i,n in enumerate(['CC1','CC2','TX','RX','VBUS','3V','SWIO'])})
