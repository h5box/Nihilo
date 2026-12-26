Datasheet typos: p3 Table 6-1 says VM is "4.5-V to 48-V" (copy-paste from DRV8251; DRV8231 is 4.5 to 33 V), Figure 6-2 labels DSG as HSOP instead of WSON, and p4 Table 7.1 mislabels TA (-40 to 125 C) as "Junction temperature, TA".
Ambient mismatch: p4 Table 7.1 lists -40 to 125 C while p34 orderable addendum prints Op temp -40 to 150 C (used p34 per form rules); no continuous/RMS output current is printed (3.7 A peak only).
Current regulation: ITRIP = VREF / (10 * RSENSE) with tOFF = 25 us slow decay and tBLANK = 2 us (p5, p11); VOCP_ISEN = 0.7 V typ adds shunt-pin overcurrent protection (p5, p13).
Sleep mode enters after tSLEEP = 0.8-1.5 ms with IN1=IN2=0 (p5, p14); p5 lists input IIL = -1..1 uA at VIN=0 V and IIH = 33/100 uA at VIN=3.3 V; p1 prints 600 mohm combined HS+LS RDS(on).
p34 also lists WSON (DSG) variant DRV8231DSGR not included in source.csv; p12 requires VREF 0.3-5 V even if ISEN is shorted to GND (Table 7.3 p4 shows 0-5 V).
