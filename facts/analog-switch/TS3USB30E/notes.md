Rev H (Nov 2026) revision history says "Removed DGS package" on p1 (Package Information lists only RSW), yet DGS stays in Pin Config (p3), Thermal Information (p5), Package Option Addendum (p18: TS3USB30EDGSR Active/Production, 7-Oct-2025), Tape & Reel (p20), and drawings DGS0010A (p22-p24).
source.csv: omitted .B, G4, G4.B lead-finish variants and all RSW order numbers (different case); packing is LARGE T&R 2500.
limits.csv: Table 5.1 VI/O rows name "D+, D-" (-0.5V..5.25V at VCC=0V; -0.5V..VCC+0.3V at VCC>0V), applied to all six signal-path I/O pins D+, D-, D1+, D1-, D2+, D2- with over-supply 0.3V from VCC. No TJ, PD, or VIN operating row for S/nOE (Table 5.3 has only VIH/VIL).
limits.csv: esd-hbm is 8000V (all pins); Table 5.2 also lists I/O port to GND at 15000V HBM and CDM at 1000V.
values.csv: on_ohms uses the first printed Table 5.5 line (VCC=3V, VI=3.3V, IO=-8mA: 18 ohm typ / 22.5 ohm max); the second line (VI=0.4V: 6 ohm typ / 10 ohm max) matches the p1 headline.
values.csv: supply_current is 1 uA max from Table 5.5 (VCC=4.3V), contradicting the p1 Features headline "70nA maximum".
values.csv: off_leakage is IOZ (1 uA max, switch off, VCC=4.3V); Table 5.5 also lists powered-off IOFF = 2 uA max (VCC=0V).
values.csv: on_capacitance (7.5 pF typ) and bandwidth (1400 MHz typ, -3 dB) appear only on p1 (and bandwidth text on p12), not in the electrical tables; break_time and charge are absent.
case.csv: DGS0010A (p22) prints TYP beside 4.75..5.05 span and 0.13..0.23 lead thickness; read as min/max. Land pattern (p23) gives all dimensions in parentheses (REF): (4.4) centres, (1.45)x(0.3) pads, (0.5) pitch; outer/inner gaps are not printed.
