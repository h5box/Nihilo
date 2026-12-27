Datasheet: Nexperia PBSS4350T, Data sheet ID PBSS4350T v.4 (1 January 2023, non-automotive; supersedes v.3), fetched from LCSC (C131672); assets.nexperia.com returned HTTP 403 on robots.txt.
No separate document number is printed; document is - and revision is v.4 (Table 8, p11).
Table 3 (p2) prints PBSS4350T without the ,215 suffix and gives no reel quantity or operating ambient range, so packing and ambient in source.csv are - (Table 5 lists Tamb and Tstg -65..150 C).
Headline says 50 V; 3 A (p1), referring to repetitive peak ICRM = 3 A (delta <= 0.25, tp <= 100 ms); continuous IC is 2 A and single-pulse ICM (tp <= 1 ms) is 5 A (Table 5, p3).
watts (300 mW) and theta-ja (417 K/W) use smallest board [1] (FR4 single-sided copper, standard footprint, continuous); [2] 1 cm2, [3] 6 cm2, and pulsed [1][4] rows omitted (Tables 5-6, p3-4).
collector_base uses VCBO = 50 V max from Table 5 (p3); Table 7 (p5) also gives V(BR)CBO = 50 V min, RCEsat = 100 mOhm typ / 130 mOhm max (IC=2 A, IB=200 mA), ICBO/IEBO = 100 nA max (25 C).
output_capacitance uses Cc (collector capacitance, IE=0, ie=0, f=1 MHz) = 25 pF max (Table 7, p5); Cib, Rth(j-c), and Rth(j-l) are not printed.
pitch and land_pitch are 1.9 mm as printed in Fig. 11/12 (p9) and Table 3 (p2); 0.95 mm is not printed in this document.
case.csv land values use Fig. 12 reflow footprint sot023_fr (p9), copper solder lands 0.6 x 0.7 mm (not 0.5 x 0.6 mm solder paste); wave footprint sot023_fw is on p10.
