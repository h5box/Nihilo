TI SCLS020H (March 1984 – Revised December 2022, Package Option Addendum dated 22-Jul-2023), downloaded from LCSC mirror.
Absolute Maximum Ratings (p4) specify no input/output voltage limits directly, only clamp currents IIK/IOK ±20 mA (VI/VO < 0 or > VCC) and continuous currents IO ±35 mA, VCC/GND ±70 mA; limits.csv max uses VOL/VOH test current 6 mA per rule.
ESD CDM rating is ±2000 V (HBM ±1500 V). Recommended input transition rise/fall time Δt/Δv is 500 ns max.
ΔICC (p5) is additional ICC per input held at 0.5 V or 2.4 V with other inputs at 0 or VCC (VCC = 5.5 V: 1.4 mA typ, 2.4 mA max at 25 °C, 2.9 mA max for SN74HCT245).
Input capacitance Ci (3 pF typ, 10 pF max) applies only to DIR and nOE, not transceiver I/O ports (footnote 2, p6). Off-state output leakage IOZ on A/B is ±0.01 uA typ, ±0.5 uA max (25 °C), ±5 uA max (SN74HCT245).
Switching table 6.6 (CL = 50 pF, p6) gives tpd; table 6.7 (CL = 150 pF, p7) gives larger tpd (38 ns max at 4.5 V, 34 ns max at 5.5 V for SN74HCT245). Cpd = 40 pF typ per transceiver (p7).
Thermal metrics differ by package (p5): RθJA = 70.4 C/W (DW), 94.9 C/W (PW); RθJB = 38.1 C/W (DW), 45.7 C/W (PW); RθJC(top) = 36.5 C/W (DW), 30.2 C/W (PW); RθJC(bot) is not given (no exposed pad).
E4/G4 plating variants (DWRE4, DWRG4, PWRE4, PWRG4) are omitted from source.csv per rule. Land pattern dimensions come from the copper board layout pages (p24 DW0020A, p28 PW0020A), not the stencil pages (p25, p29).
