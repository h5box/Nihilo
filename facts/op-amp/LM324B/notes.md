Shared datasheet SLOS066AE covers LM124/LM224/LM324/LM2902 families; source.csv lists LM324BIDR and LM324BAIDR (differs=offset=2mV, same Table 6.5 and SOIC-14), omitting .A plating variants, PW/RTE packages, LM2902B/LM2902BA (Section 6.6, -40C..125C), and legacy LM124/LM224/LM324/LM2902 parts (Sections 6.7-6.10).
ESD contradiction: p1 Features/Description state 2kV HBM and 1.5kV CDM, while Table 6.2 (p5) lists ±1000 V HBM and ±1000 V CDM; Section 11 (p27) notes Rev AE changed HBM from ±2000V to ±1000V. Table 6.2 (1000V) is used.
Table 6.4 (p6) footnote (4) has a typo writing RθJA instead of RθJC in PD = (TJ(max) - TC) / RθJC; footnote (2) on RθJA warns about output shorts to VCC.
Table 6.1 (p5) gives differential input voltage VID = ±40V and unlimited short-circuit duration to ground (one amp, TA <= 25C, VCC <= 15V); no continuous output current rating or output pin absolute max voltage is given.
swing_low (p8) also lists IOUT=1mA (0.75V typ, 1V max); swing_high (p8) also lists IOUT=-1mA (1.4V typ, 1.6V max) and IOUT=-5mA (1.5V typ, 1.75V max).
supply_current (p8) gives VS=5V (240uA typ, 300uA max, entered) and VS=36V (350uA typ, 750uA max) per amplifier over -40C..85C.
output_ohms (300 ohm, p8) is measured at f=1MHz, IO=0A; common_high (p7) is (V+)-1.5V at 25C (VS=3V..36V) and (V+)-2V over -40C..85C (VS=5V..36V, entered).
Drawing D0014A (p49) prints 6.2 / 5.8 TYP for overall span (recorded as least 5.8, most 6.2 mm).
