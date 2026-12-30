SM12T1G appears in Electrical Characteristics (p2) and Fig. 5 (p3) but is omitted from the Marking Diagram (p1) and Ordering Information table (p5); packing uses p1's T1=3000 reel rule.
Rev. 12 (9/8/2026, p6) added -NC order numbers with no electrical differences stated; SZ prefix marks AEC-Q101 automotive parts (p1, p5).
clamp (VC @ IPP = 1 A, p2) has no min/typ/max label in the header or symbol legend, so it is in typical per rule 4; pulse=8/20us uses the datasheet's only waveform (Fig. 3), though Note 4 is placed on Max IPP.
pulse_power (Ppk = 300 W, p2 Maximum Ratings) says "@ 20 us (Note 1)" citing Fig. 3 (8/20 us, tp = 20 us), matching p1 "300 Watt (8/20 us)" and Max IPP (8/20 us); placed in most as a maximum rating.
reverse (IR @ VRWM) is in most because p2's legend defines IR as Maximum Reverse Leakage Current; p1 headline says "Low Leakage - 1.0 uA", while SM05T1G is 10 uA on p2.
direction is one per p2 ("UNIDIRECTIONAL", pins 1-3 or 2-3); p1 notes pins 1 and 2 can be wired as a single bidirectional clamp.
p4 text says "quad junction ... protects four separate lines", contradicting p1 and the p4 schematics, which show a dual common-anode (two-line) SOT-23 device.
p2 Maximum Ratings also list IEC 61000-4-2 Air ±15 kV, EFT 40 A, Lightning 12 A, and Alumina Substrate PD=300 mW / RthetaJA=417 C/W (FR-5 225 mW / 556 C/W used).
capacitance_curve is - because both parts have a table capacitance line (0 V); Figs. 4-5 show ~103 pF (SM05, 5 V) and ~30 pF (SM12, 12 V).
Case 318 Issue AV (01 Dec 2026, 98ASB42226B) is embedded on p7-p8; e (pin 1 to pin 2) is 1.78/1.90/2.04 mm while pitch uses the footprint's 0.95 mm; lead_length uses L (gauge plane), not L1 (body edge, 0.35/0.54/0.69 mm).
