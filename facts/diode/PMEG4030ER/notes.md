Official assets.nexperia.com/documents/data-sheet/PMEG4030ER.pdf returned HTTP 403; fetched identical Nexperia BV v.4 (23 January 2023) PDF from LCSC mirror (C389355).
Table 3 prints PMEG4030ER without the ,115 packing suffix; packing quantity/type is not stated in the PDF.
Package is CFP3 (SOD123W); Table 3 states nominal 2.6 x 1.7 x 1 mm body, while Fig. 14 gives min/max only (2.4/2.8, 1.5/1.9, 0.9/1.1 mm).
watts (0.57 W) and theta-ja (220 K/W) use the standard FR4 single-sided copper footprint condition; other printed values are 0.95 W / 130 K/W (FR4 1 cm2 cathode pad) and 1.8 W / 70 K/W (Al2O3 ceramic standard footprint).
amps_temperature uses the first Table 5 IF(AV) condition (Tamb<=40C on Al2O3 PCB); Table 1 and Table 5 line 2 also give Tsp<=130C (solder point, delta=0.5, f=20kHz).
theta_jl records Rth(j-sp) max 18 K/W to the soldering point of the cathode tab.
capacitance lists the first Table 7 line (250 pF at VR=1V, 1MHz); the second line gives 95 pF at VR=10V, 1MHz.
reverse_curve reads Fig. 5 at VR=8V (VR/5) for Tj=25C (3.5 uA) and Tj=85C (360 uA, closest printed curve to 100C); Fig. 4 at Tj=25C reads 0.26/0.328/0.455 V at 0.03/0.3/3 A.
Reflow footprint (Fig. 15 p9) specifies 1.2x1.2 mm copper solder lands at 2.8 mm centres (1.1x1.1 paste, 1.4x1.4 resist, 4.4 mm occupied-area courtyard); wave footprint is on p10.
esd-hbm and recovery are not given in this datasheet.
