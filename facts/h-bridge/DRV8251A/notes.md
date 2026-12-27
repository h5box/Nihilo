Unlike shunt-based DRV8231 (pin 1 GND, pin 7 ISEN), DRV8251A swaps them to pin 1 IPROPI and pin 7 GND (p3).
Current regulation uses an internal current mirror (AIPROPI = 1575 uA/A typ, ±5% error, p5; ITRIP * AIPROPI = VVREF / RIPROPI, p15), so limit_constant and sense_gain are left -; IPROPI peak output current is 3 mA (p4).
Peak output current and OCP trip depend on VM: 3.7 A for 4.5 <= VVM < 5.5 V, and 4.1 A for VVM >= 5.5 V (used 4.1 A; p4, p6); no continuous/RMS current is printed.
Ambient mismatch: p4 Tables 7.1/7.3 print TA -40 to 125 C (used in limits.csv) while p34 orderable addendum prints Op temp -40 to 150 C (used in source.csv); p3 Table 6-1 says VREF "0 to 5 V" while p4 Table 7.3 limits VVREF to 0-3.6 V (used in limits.csv).
p5 lists IIL = -1..1 uA at VIN=0 V, IIH = 33/100 uA at VIN=3.3 V, tSLEEP = 0.8-1.5 ms, tBLK = 1.4 us, tDELAY = 1.1 us, and tDEG = 0.7 us; p1 gives combined HS+LS RDS(on) = 450 mohm typ.
