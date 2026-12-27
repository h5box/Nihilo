Genuine Nexperia single-type datasheet (BAS40-04 v.11, 7 March 2022, 8 pp., split from BAS40_1PSXXSB4X_SER_10 per Table 8 p6), fetched from LCSC (nexperia.com skipped per README).
source.csv: only BAS40-04 appears in Table 3 (no ,215 packing suffix or reel quantity printed; packing is -, and sibling BAS40 variants are not in this datasheet).
pins.csv: dual series Schottky pair (1=A1, 2=K2, 3=K1A2, Table 2 p2).
limits.csv: watts, esd-hbm, and Tj min are absent. Tj max is 150 C; Tamb and Tstg are -65 C to 150 C (Table 5 p2). IFRM is 120 mA (tp<=1s, duty<=0.5); IFSM is 200 mA (tp<=10ms). Rth(j-a) is 500 K/W max (Table 6 p3).
values.csv: amps_temperature, recovery, and theta_jl are absent. Table 7 reverse currents give Tamb=25 C, placed in tj=25C. surge_time is placed in most (10 ms) per §1 rule 4 because Table 5 (p2) prints tp<=10ms.
values.csv: forward_curve (Fig. 1 p3, curve 3 Tamb=25 C) read at 1.2 mA and 12 mA (1/100 and 1/10 of 120 mA); 120 mA is above the 100 mA top scale and omitted.
values.csv: reverse_curve (Fig. 2 p3, VR=8V = 40V/5) plots Tamb of 25 C (curve 3), 85 C (curve 2, closest to 100 C), and 125 C (curve 1).
case.csv: SOT-23 outline Fig. 5 (p4) prints 1.9 mm between pins 1-2; pitch is 0.95 mm per forms.md §6. land_pitch uses printed 1.9 mm from Fig. 6 reflow footprint (p5); copper lands are 0.7x0.6 mm (paste is 0.6x0.5 mm, occupied area is 3x3.3 mm). land_outer and land_inner are not printed.
