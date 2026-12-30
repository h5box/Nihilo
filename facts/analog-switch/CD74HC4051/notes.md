Third reading from TI SCHS122O (rev O, January 2026; 50 PDF pages). Omitted .A and G4 plating suffixes per forms.md s2; kept obsolete M, M96G3, MT in SOIC-16 (p32).
Pad 3 named COM from Table 4-1 COM OUT/IN (p3) and Fig 8-1 (p26); Fig 4-1/7-1 print A inside the box. Channels CH Ax IN/OUT shortened to A0..A7 matching Fig 4-1 and Table 7-1.
Table 5.1 (p6) prints VSEL/VEN Logic control input pin voltage (ENbar, Ax, SELx) = -0.5 to 30 V; copied for nE S0 S1 S2 per rule 11 (likely misprint vs IIK VCC+0.5V and VCC 7V max). Stray Ax label not applied to analog switch I/O pins (COM, A0..A7), which have no abs max voltage row (only IOK clamp condition VEE-0.5V / VCC+0.5V, +-20mA).
Table 5.1 and 5.4 print VEE MIN 0.5 / MAX -7 V (abs) and 0 / -6 V (rec); ordered numerically -7..0.5 V and -6..0 V. Also VCC-VEE max is 10.5V abs / 10V rec.
Table 5.3 (p7) omits D (SOIC) package (lists N, NS, PW only), so theta-ja, theta_jb, and theta_jc_bottom are -.
off_leakage takes first printed 4051 row at -55..125C: 2 uA (VEE=0V, VCC=6V, p10); second row at VEE=-5V, VCC=5V (10V span) is 4 uA.
Highest total supply (VCC-VEE) used for supply_current (320 uA at VEE=-5V, VCC=5V, p10; 160 uA at 0/6V), on_time (48 ns at VEE=-4.5V, VCC=4.5V, p16; 57 ns at 0/6V), and off_time (55 ns at VEE=-4.5V, VCC=4.5V, p14; 57 ns at 0/6V).
Table 5.9 (p17) lists CI=5pF (switch input) and CCOM=25pF (common output) without stating ON/OFF state, so off/on_capacitance are -. bandwidth takes first 4051 row 145 MHz (+/-2.25V); +/-4.5V row is 180 MHz.
Table 5.7 (p13) lists typical tPZH/tPZL=19ns and tPHZ/tPLZ=27ns at VCC=5V, CL=15pF (not mixed with Table 5.8 CL=50pF max values).
No land pattern for D (R-PDSO-G16) is included in this PDF (p42 is NS, p47 is PW); p44 prints D dims in inches (mm).
