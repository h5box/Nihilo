Contradictions in datasheet: p1 title/features say 1.65-11 V while p1 Description prints "1.65 V to 5.5 V"; p6 EC header prints "1.65 V <= VVCC <= 11 V" though p5 limits VCC to 5.5 V operating / 5.75 V abs max.
OUTx abs max is -VSD to VVM+VSD (p5; VSD=1 V typ at 1.5 A, p6), so fixed absolute bounds left blank; no continuous/RMS output current is printed (4 A peak only, 8 A peak in parallel half-bridge mode).
Used DSG-specific rows: VM can dip to 0 V while VCC stays above 1.65 V UVLO (p5, p15); IVCC active is 0.21-11 mA, IVCCQ sleep is 2.5 nA max (27 C); autosleep delay is 0.9-2.6 ms (p6).
MODE is a tri-level input with Hi-Z band 0.60-0.675 x VCC, 130 kohm pulldown (1 Mohm in sleep) and 75 kohm pullup to VCC (p6, p16).
p40 also lists DRL (SOT563-6) variant DRV8212DRLR not included in source.csv; p45 numbers the thermal pad 9 (connected to system ground per p4).
p6 lists input IIL = -1..1 uA at VI=0 V and IIH = 20..50 uA at VI=3.3 V; p1 reports combined HS+LS RDS(on) = 280 mohm typ (140 mohm each on p6).
Backfill: text calls autosleep delay tSLEEP while p6 EC prints tAUTOSLEEP (0.9-2.6 ms); Fig 8-1 (p12) swaps IN1/EN and IN2/PH vs Table 6-1 (p4), Fig 6-2 (p4), Table 8-4 (p14), and Fig 9-4 (p18).
