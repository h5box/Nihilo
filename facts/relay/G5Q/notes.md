Ordering Information (p. 2) gives base models + coil voltages to combine per Note 1 (e.g., G5Q-1A DC5), so only list numbers are included; tube packing (40 pcs/tube) is on request instead of 100 pcs/tray.
coil_ohms is measured at 23 C with +-10% tolerance (Note 1, p. 3), not computed into min/max.
coil_most is 190% at 23 C in the coil table (p. 2), but the p. 6 graph note says maximum coil voltage is a varying-range peak, not a continuous voltage.
switch_ac takes the first printed NO resistive load (10 A at 125 VAC, p. 3) and cycles_loaded matches it (50000 ops, p. 4); p. 3 also lists 5 A at 250 VAC (50000 ops), 3 A at 125/250 VAC (200000/100000 ops), and 5 A at 30 VDC is 100000 ops.
load_least is the reference failure rate P level (10 mA at 5 VDC, p. 5); footnote *4 there appears misnumbered (refers to 120 ops/min).
Standard G5Q-1(A) operating ambient is -40 C to 105 C (p. 5), whereas -EU/-EL/-EL2/-EL3/-HR variants are -40 C to 85 C.
lands.csv mirrors the p. 9 PCB Mounting Holes (Bottom View) horizontally (x_top = 17.78 - x_bottom) to top view; pad 4 is absent on SPST-NO G5Q-1A.
case.csv lead_width uses coil pin width 0.4 mm (0.4 x 0.4 mm square, first printed); contact pins 2 and 3 are 0.27 x 1 mm; standoffs are 0.4 mm high (p. 9).
Body dimensions 20.0, 10.0, 15.5 mm are average values alongside MAX values 20.3, 10.3, 15.8 mm; p. 1 subtitle misspells "Miniture".
case_x (-8.82 mm) and case_y (-3.81 mm) are from p. 9 bottom view mirrored to top view: 1.18 - 20.0/2 and 1.19 - 10.0/2 from pad 1 (average body; PDF outline confirms left offset 1.18 mm > right ~1.08 mm).
