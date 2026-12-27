Source: Toshiba Rev.6.0 (2024-04-12) from Farnell (4249056.pdf); toshiba.semicon-storage.com robots.txt returned 403 and Arrow timed out.
LXG and LXH are AEC-Q101 qualified (Unintended Use and Automotive Use vs General Use for LF); no electrical differences printed.
Continuous ID (300 mA) is rated at Tsp=25 C (Note 2), not Ta=25 C, so amps is - and case_amps is 300mA.
watts is 285 mW total rating (Q1+Q2) on 25.4x25.4x1.6 mm FR-4 (645 mm2 Cu, Ta=25 C); 500 mW is at Tsp=25 C.
Rth(ch-a) is named in text on p2 without a numerical value, so theta-ja is -.
Tch prints only 150 C max (junction low is -); Tstg is -55 C to 150 C.
diode_voltage prints negative (-0.79 V typ, -1.1 V max at ID=-115 mA); recorded as magnitudes 0.79 / 1.1 V so values rise.
p1 circuit shows back-to-back gate Zeners (gate_diode=yes) and unspecified series gate resistors (gate_ohms=-).
p7 US6 (SOT-363) gives lead thickness 0.15+-0.05 mm and standoff 0.05+-0.05 mm, not foot length; no land pattern.
