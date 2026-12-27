Source is Omron K100-E1-04 (0812(0207)(O)) from Farnell; LCSC's K100-E1-08 lacked the Coil ratings table, and omron.com/aratas.com refused access.
source.csv also lists G5LE-14_DC5/12/24 (fully sealed version, same 5-pin SPDT case; avg height (18.5)* vs (18.56)* for G5LE-1, both 19.0 max.); G5LE-1A/1A4 omitted (4-pin SPST-NO).
limits.csv volts is 125V DC max switching voltage, but p.1 notes 30 VDC when UL/CSA standard is applied.
limits.csv amps is 8A (DC resistive rated load at 30 VDC); AC resistive is 10 A at 120 VAC (p.1) and 10 A at 250 VAC under UL/CSA/VDE/TUV (p.3); carry current is 10 A.
coil_most (170% at 23C) is from the p.1 Coil table, but the p.2 graph note states it is the max in a varying operating voltage range, not a continuous voltage (derates with temp).
load_least (100 mA at 5 VDC) is printed as "Failure rate (P level) (reference value)", placed in typical per rule 1.4.
coil_ohms tolerance is +/-10% at 23C (p.1 Note 1), not computed into least/most; rated currents: 79.4 mA (5V), 33.3 mA (12V), 16.7 mA (24V).
case.csv lead_width is - because pins differ (COM: 1.2 x 0.2 mm; NO/NC: 1 x 0.4 mm; coil: 0.4 mm in side view, other width unlabeled); span 12.2 mm excludes COM's 2 mm offset.
lands.csv is mirrored horizontally from p.2 Bottom View (solder side) to top/component view, origin at pad 1 (COM); drill 1.3 (+0.2/-0), hole tolerance +/-0.1 mm, no copper pad sizes shown.
