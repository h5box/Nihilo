Clean 12-page XySemi REV0.4 PDF from datasheet.lcsc.com (no distributor banner; PDF metadata CreationDate 2015-10-30, no printed date, document number, or packing quantity).
source.csv ambient (-40C..85C) comes from Absolute Maximum Ratings (p2); there is no Recommended Operating Conditions table or printed VDD supply range (operating VDD is -).
Pin 1 (VT) description (p2) says "Test pin ; only for vendor not used by application", but both schematics (Fig 1 p1, Fig 6 p10) tie VT directly to GND; recorded as ground.
limits.csv amps is - (no continuous current rating printed, only IOV1 trip current 2.1/3/3.9 A and RSS(ON) test current IVM=1.0A); esd-hbm is - because p3 prints "ESD 2000 V" without naming a test model.
charge_trip uses VCHA (-0.07/-0.12/-0.2 V, p3 "Charger Detection Voltage") without sign, and charge_delay uses tCU (130 ms), per p6 abnormal charge current detection (VM < VCHA for tCU).
p4 prints delay units as mS and uS (recorded as ms and us); p3 prints symbol IIOV1 (typo for IOV1); p3 TSHD+ omits the °C unit shown on TSHD- (p4).
Internal VM resistances RVMD (320 kohm typ, VDD=3.5V) and RVMS (100 kohm typ, VDD=2.0V) are not gate-output resistances (output_high_ohms/output_low_ohms are -); p5 says RVMD acts in overdischarge/power-down though p3 tests it at VDD=3.5V.
p5 contradicts itself on load short-circuit detection voltage ("1.5 V (typ.)" and "1.3 V (typ.)"); EC table (p3) lists ISHORT in A instead. p10 RSS(ON) vs Tj curve shows ~41 mohm at 25 C vs 54 mohm typ in p3 table.
theta_jc_bottom is - because SOT-23-5 has no exposed bottom pad (p3 prints θJC = 130 C/W).
SOT-23-5 drawing (p11) uses L1 (0.300-0.600 mm) for the foot length (lead_length) and L (0.700 mm REF) for full lead projection; no land pattern is provided.
