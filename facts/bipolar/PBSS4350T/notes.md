Source is Nexperia PBSS4350T v.4 (1 January 2023) via LCSC (C131672), since nexperia.com is blocked; Table 3 omits the ,215 packing suffix, so packing is -.
Headline says "3 A", which is repetitive peak ICRM (delta<=0.25, tp<=100 ms); continuous IC in Table 5 (p.3) is 2 A, and single-pulse ICM (tp<=1 ms) is 5 A (peak-amps).
limits.csv watts (300 mW) and theta-ja (417 C/W, printed K/W) use footnote [1] (FR4 single-sided copper, tin-plated, standard footprint); larger collector pads give 480 mW / 260 K/W (1 cm2) and 540 mW / 230 K/W (6 cm2); pulsed [1][4] gives 1.2 W / 104 K/W.
Table 5 gives VCBO max 50 V (p.3); Table 7 also gives V(BR)CBO min 50 V at IC=100 uA (p.5). Tamb -65 to 150 C is only in Table 5 Limiting values (IEC 60134 AMR), so source.csv ambient is -; Tj prints max 150 C only.
Table 7 RCEsat is 100 mOhm typ / 130 mOhm max at IC=2 A, IB=200 mA (not a bipolar form item). ICBO is 100 nA max at 25 C / 50 uA max at Tj=150 C.
case.csv pitch is 1.9 mm because Nexperia prints 1.9 mm only (Table 3 p.2, Fig. 11 p.9, Fig. 12 p.9) and never prints 0.95 mm.
case.csv land_* uses Fig. 12 reflow footprint (p.9) solder lands (0.7 x 0.6 mm); Fig. 12 also shows smaller solder paste (0.6 x 0.5 mm) and outer occupied area (3 x 3.3 mm, so land_outer/land_inner are -). Fig. 13 (p.10) gives a larger wave-soldering footprint.
