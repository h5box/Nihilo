Source is Omron Cat. No. J143-E1-17, date code 0521(0207); no separate revision field is printed, so revision is `-`.
Ordering Information (p1) separates Model and Rated coil voltage columns, so only the 3 listed numbers appear in source.csv; G5NB-1A-E_DC18, other variants, and -SP tube packing are omitted (Note 1 gives `G5NB-1A DC5` as a syntax example; Note 2 misprints "tape packing" for `-SP` tube packing).
High-capacity (-E) Ratings (p2) specify 3A at 30VDC and 5A at 250VAC (resistive), while Rated carry current / Max. switching current is 5A; Approved Standards (p5) rate 5A/30VDC at 70C (UL/CSA, 6,000 ops) and 85C (VDE, 10,000 ops).
cycles_loaded uses the first printed High-capacity line (100,000 ops at 250VAC 5A resistive, 1,800 ops/h, no "min." printed); the second line is 200,000 ops at 30VDC 3A.
coil_most is 170% at 23C (p2); p3 notes this is the maximum of a varying operating voltage, not a continuous voltage, and the curve falls to ~135% at 85C.
coil_ohms is nominal at 23C with +-10% tolerance (Note 1, p2); pull_in, drop_out, contact_ohms, operate_time, and release_time are initial values at 23C; `-PW` values for drop_out/power are skipped.
Coil has no polarity (p4). Pin sections differ: coil pins 1/4 are 0.4 mm square; pin 2 (COM) is 0.27 mm thick and pin 3 (NO) is 0.33 mm thick, blade width 0.8 mm on the end view (p4); lead_width gives 0.4 to 0.8 mm.
PCB Mounting Holes (p4) are Bottom View (mirrored to top/component view in lands.csv) and show only four 1.1 mm dia. holes (+-0.1 mm tolerance), with no copper pad sizes.
Mirrored vertically from p4 Bottom View to match lands.csv (pad 4 at +4.7 y): case_x = (20.4)/2 - (1.05) = 9.15 mm (20.5 max gives 9.20; 18.5/2 = 9.25) and case_y = (7.0)/2 - (1.15) = 2.35 mm (= 4.7/2).
