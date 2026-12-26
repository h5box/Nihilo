Two DDA drawings are appended (p38-39 DDA0008J 03/2016 and p41-42 DDA0008B 09/2025) while p36 lists only SO PowerPAD (DDA); used the newer DDA0008B (DDA0008J has a smaller exposed pad, 2.0-2.6 x 2.5-3.1 mm, same 2.95 x 4.9 mm copper land).
Table 6-1 names the thermal pad AGND and limits PGND as AGND-to-PGND -0.3 to 0.3 V; SW allows -3.5 to 38 V transients under 100 ns (p5).
EN and PG both carry footnote (2) limiting them to VIN + 0.3 V in abs max and operating tables (p5); p6 gives VCC standby EN thresholds 1 V max rising and 0.3 V min falling, plus 100 mV EN hysteresis (no direct falling threshold).
PG max DC current is under 5 mA on p11 (internally limited to ~35 mA enabled, ~65 mA disabled); p7 tests VPG at 50 uA.
Lockout thresholds (3.7 V rising, 3 V falling, p15) monitor VCC, which roughly tracks VIN during dropout; Table 9-2 specifies 10 uF + 220 nF ceramic at VIN (p19, p21), and output cap max is 10x design value or 1000 uF.
Page 11 Figure 8-1 labels VPG-LOW-UP/DN as 95%/93% while the Electrical Characteristics table on p7 prints 94%/92% typ (used p7).
