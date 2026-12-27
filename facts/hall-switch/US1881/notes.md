Ordering information (p2) splits part numbers into code columns with 12 explicit rows (no pack quantities printed; RE = reel, BU = bulk/bag per p13 Note 4). E and K grades differ in ambient range and hysteresis (7 to 12 mT vs 6 to 12.5 mT for L grade, p6 Table 4).
SE (TSOT-23-3) and UA (TO-92-3) have different pinouts (p5 Table 2: SE 1=VDD 2=OUT 3=GND; UA 1=VDD 2=GND 3=OUT), so pins.csv uses a part column.
SE and UA have opposite magnetic pole polarity (p6 Table 5, p7): SE turns OUT low with a North pole facing the marked side; UA turns OUT low with a South pole facing the marked side.
operate (0.5 to 9.5 mT), release (-9.5 to -0.5 mT), and hysteresis (6 to 12.5 mT) are from p6 Table 4 TA = 150 C, L spec. Typical values are blank in Table 4 (p6 note points to performance graphs, misnumbered "section 11" instead of 12; p7 sketch labels BOP 5 mT typ / BRP -5 mT typ).
amps is 50 mA from Table 1 abs max IOUT (p5; Table 1 also lists IDD 50 mA abs max). max on OUT is 20 mA from the VDSon test condition (p6 Table 3).
theta-ja is 301 C/W typical on a 1S JEDEC board (p6 Table 3); the table does not state whether this applies to SE or UA. No watts, ESD-HBM voltage, startup time, or Rtheta-JB/JC values are printed.
TO-92-3 in case.csv uses Non-China COO dimensions (p13) to match US1881LUA-AAA-000-BU (COO code A); lead_width uses b1 (0.35 to 0.44 mm; shoulder b2 is 0.43 to 0.52 mm). China COO TO-92 (-AAC- / -AAZ-, p15) has slightly different dimensions (A 3.05-3.25, D 3.90-4.10, E 1.42-1.62, L 15.10-15.50, e1 1.27 BSC, b1 0.33-0.48).
No recommended land pattern is given for TSOT-23-3 (SE).
p10 Section 15 refers to "figure 13.3" (misnumbered for 14.3).
