ASCTB190E 202607 (p1-p13; p14-p17 are ASCTB412E 202408 guidelines) omits all numeric dimension labels on the relay drawings (p7-p8) and states "For details please contact our sales representative."
No lands.csv: p7 shows a 1 Form C recommended PC board pattern (bottom view) with blank arrows and no hole diameters or coordinates, and no separate maker drawing PDF exists (p12 is for the JW1-PS socket, not the relay).
case.csv takes body_across=12.8, body_along=28.6, height=20 from p2 Features/isometric view (12.8 mm W x 28.6 mm L x 20 mm H) and pads=5 from p7; pitch, span, lead_width, leads_down, and values.csv case_x/case_y are -.
pins.csv numbers pads 1-5 CCW seen from above starting at the upper-left of the 3-pin edge (coil end at top), mirrored from p7's bottom-view 1 Form C schematic: 1 COIL1, 2 NC, 3 NO, 4 COM, 5 COIL2 (no pin numbers or polarity printed).
source.csv lists all 48 5-pin 1 Form C orderable numbers (Type No. and Japanese Part No., p3); 1 Form A (4-pin), 2 Form A/C (6/8-pin), and example Class B number AJW221181F are excluded; packing box 100 is inner carton (outer 500).
Standard-type 1 Form C numbers differ in amps=5A (10 A for JW1FSN-DC5V/DC12V); sealed vs flux-resistant has no relay form item.
JW1FSN-DC5V/DC12V use Class E coil insulation (p2 key: Nil): ambient -40C..60C and coil_most 130% at 60 C (Class B is -40C..85C and 120% at 85 C, p4).
coil_ohms copies p4 nominal values (47 ohm, 270 ohm); the header gives ±10% at 20 C (not computed into least/most per rule 1). pull_in/drop_out are initial at 20 C, square pulse drive.
cycles_loaded is 100000 (Min. 100 x 10^3 ope., p5 Expected electrical life, 1 Form C High capacity NO, both 10 A 250 V AC and 10 A 30 V DC resistive); NC life is 20k (10 A 250 V AC sealed) and 10k (10 A 30 V DC).
p4 advises using within ±5% of rated coil voltage (ripple max 5%, p11); VDE (p10) certifies 1 Form C high-capacity at 10 A 250 V AC / 10 A 30 V DC for 10 x 10^3 ope.
