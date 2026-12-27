Cover date is March 2003, revised February 2025 (SCLS175I); Package Option Addendum is 18-Sep-2026 (p14-15), Pack Materials is 10-Aug-2026 (p18-20), PW0020A drawing is 4220206/A 02/2017 (p22-23), and DW0020A drawing is 4220724/A 05/2016 (p34-35).
Contradiction on ICC: p1 Features and p9 §7.3 state 80 uA max, whereas Table 5.6 (p6) gives 8 uA max at 25 C and 160 uA max over -55 C to 125 C.
Contradiction on TA: Table 5.3 (p4) lists both -55..125 C and -40..125 C for SN74HCT244 (footnote 2 defers to addendum); Table 5.6/5.8 (p6-7) headers state -55..125 C, while p15 gives -40..125 C for PWR/DWR and -40..85 C for obsolete DW/PW/PWT and omitted .A/E4/G4 DW suffixes.
SN74HCT244PWRG4 appears twice identically in Pack Materials p18; DW, PW, and PWT are marked Obsolete on p15 with no carrier quantity.
Table 5.1 (p4) omits absolute max VI/VO voltage limits (only clamp currents IIK/IOK ±20 mA, IO ±35 mA, VCC/GND ±70 mA, footnote 2); Tstg is -65..150 C and CDM ESD is ±1000 V (p4).
Table 5.3 (p4) omits IOH/IOL; limits.csv max=6mA uses Table 5.6 (p6) VOL test current at VCC=4.5V (p1 Features says ±6 mA at 5 V).
values.csv delay uses CL=50pF (first line per VCC in Table 5.8, p7); CL=150pF is 21 typ / 68 max ns (4.5 V) and 18 typ / 61 max ns (5.5 V). IOZ (±10 uA at 5.5 V, p6) is 3-state leakage, not power-off Ioff.
above_supply=no because Table 5.3 (p4) caps VI at VCC, and p10 §8.2.2 warns outputs must not be pulled above VCC; unused inputs must not float (p4, p11).
PW0020A excludes mold flash (0.15 mm/side) and interlead flash (0.25 mm/side); DW0020A excludes mold flash (0.15 mm/side) and interlead flash (0.43 mm/side). No watts dissipation rating is printed.
