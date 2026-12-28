PDF is 12 pages (cover sheet p.1 + footer pages 1..11 of 11); downloaded from cdn.promelec.ru because optoelectronics.liteon.com returned a Request Rejected HTML page.
Official Lite-On doc DS22-2000-224 Rev H, effective date 09/05/2019 (MM/DD/YYYY); datasheet lists no EIA size code, case named 0603 (1.60x0.80x0.55 mm).
Derating contradiction: p.3 table states linear derating 0.4 mA/C from 50 C, whereas Fig. 3 (p.7) derates at 0.4 mA/C starting from 25 C (20 mA at 50 C, 10 mA at 75 C, drop to 0 at 85 C).
Peak forward current 80 mA holds for 1/10 duty cycle and 0.1 ms pulse width (p.3). Reverse current IR <= 10 uA at VR = 5 V; peak wavelength 588 nm typ, capacitance 40 pF typ (p.5).
Bin ranges (p.6) match table min/max: VF F2-F3 (1.80-2.40 V, +-0.1 V), IV N-R (28.0-180.0 mcd, +-15%), lambda_d H-M (584.5-597.0 nm, +-1 nm).
No pad numbers are printed; cathode is marked by a T-shaped underside soldering terminal with an unlabeled center tab extending beyond 0.40 mm (p.2).
Package drawing (p.2) note 2 gives general tolerance +-0.10 mm (applied to outline/lead dims); land pattern (p.8) has no tolerance note. Top wrap electrode spans full 0.80 mm vs 0.70 mm underside terminal; end castellation 0.30x0.18 mm, lens length 1.10 mm.
Minor quirks: Fig. 5 is skipped between Fig. 4 and Fig. 6 (p.7); IR reflow peak temp differs between p.4 (225 C normal, 255 C Pb-free), p.3 (260 C 5 s), and p.10 (235/260 C); reliability high-temp storage test is 105+-5 C vs -55..85 C rating.
ESD HBM and max junction temp are not specified; p.10-11 only give ESD handling guidance (Vf > 1.4 V at 0.1 mA for AlInGaP good parts).
