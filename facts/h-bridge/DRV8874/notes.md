Current regulation uses an internal current mirror (AIPROPI = 450 uA/A typ, p6), so limit_constant and sense_gain are left -; IPROPI max abs is lower of 5.75 V and VM+0.3 V (p4), output current max 3 mA (p4).
No continuous/RMS output current is printed (6 A peak only, p4); p1 gives combined HS+LS RDS(on) = 200 mohm typ (100/120 mohm each at 25 C, p6).
Sleep current IVMQ is 0.75/1 uA at 25 C and 5 uA max over -40..150 C (p5); VIL is 0.8 V max for VVM>=5 V (0.7 V max for VVM<5 V, p5).
PMODE is tri-level (44 kohm pulldown, 156 kohm pullup to internal 5 V; ITIL -50/-32 uA, ITIZ ±10 uA, ITIH 113/150 uA) and IMODE is quad-level (136 kohm pulldown, 68 kohm pullup to 5 V; resistor thresholds 20/62 kohm, p5, p18).
p6 also prints charge pump UVLO VCPUV = 2.25 V typ falling (VVCP = 5 V typ wrt VM, fVCP = 400 kHz), tBLK = 1.1 us, tDELAY = 1.6 us, tDEG = 0.6 us, and nFAULT IOZ = ±2 uA.
p40 PWP0016J copper thermal land is 3.4 x 5 mm (solder mask opening 2.46 x 3.55 mm); p4 lists GND-PGND difference -0.3 to 0.3 V.
