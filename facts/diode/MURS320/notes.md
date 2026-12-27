Datasheet MURS320T3/D Rev. 22 (Nov 2025) covers MURS320/340/360 and AEC-Q101 SURS8320/8340/8360 in SMC (CASE 403AC, 9 orderables); p. 1 headline says 200 V (MURS320 only).
`amps` is 3.0 A (TL = 140 C for MURS320T3G, 130 C for MURS360T3G); table also lists 4.0 A at TL = 130 C (MURS320) and 115 C (MURS360).
`surge_time` is 8.3 ms (halfwave, single phase, 60 Hz printed on p. 2). No 25 C ambient `watts` or `theta-ja` rating is printed (only RthetaJL = 11 C/W).
Page 1 prints ESD Ratings HBM 3B (> 8 kV) and CDM > 1000 V (Class C5); `esd-hbm` records `8kV` under `high` per forms.md.
`forward` takes the two 25 C rows (3.0 A and 4.0 A); the 150 C row (0.71 V / 1.05 V max at 3.0 A) is omitted per forms.md.
`forward_curve` is read at 25 C from Fig. 1 (p. 3, MURS320) and Fig. 6 (p. 4, MURS360) for `if` = 30 mA, 300 mA, 3 A; Fig. 1 starts at 0.1 A so 30 mA is `-`.
`reverse_curve` is `-` (epitaxial ultra-fast recovery rectifier, not Schottky).
`capacitance` uses the printed text labels in Fig. 5 (135 pF at 0 V, p. 3) and Fig. 10 (75 pF at 0 V, p. 4); p. 2 EC table has no capacitance row.
`recovery` uses the first trr row (iF = 1.0 A, di/dt = 50 A/us: 35 ns / 75 ns max); second row (iF = 0.5 A, iR = 1.0 A, IREC to 0.25 A) is 25 ns / 50 ns max.
CASE 403AC Issue B (p. 7) uses inches as controlling dimension; printed millimeter values are copied. `ambient` is `-` (only TJ -65..175 C printed).
