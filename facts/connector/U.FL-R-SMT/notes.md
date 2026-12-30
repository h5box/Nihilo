source.csv revision: p1 bottom-right prints `2009.2②` (a circled 2 glyph; text extraction maps it to `w`). Recorded date=2009.2, revision=2, document=`-` (no catalog doc number; CL numbers are per-SKU).
pins.csv: p3 prints names SIG, GND, GND with no numbers. Counted CCW seen from above: pad 1=SIG (passive), pad 2=GND (ground, right), pad 3=GND (ground, left). forms.md §10 specifies a contact called ground is `ground`.
lands.csv: p3 Recommended PCB Mounting Pattern (top view, origin at GND centerline intersection): outer GND span 4 mm, inner gap 1.9 mm -> each GND pad width (4-1.9)/2=1.05 mm, center x=±1.475 mm, y=0, height=2.2 mm. SIG pad top edge is 1 mm below y=0 (0.1 mm above GND bottom edges), height 1.05 mm -> center y=-1.525 mm, width=1 mm.
limits.csv: no rated current or rated voltage is printed; 10 mA max (p2 item 1) is the contact-resistance test current, and 200 V AC / 1 min (p2 item 3) is withstanding voltage (recorded in values.csv `withstand`).
contact_ohms: p2 item 1 lists center 20 mΩ max (recorded) and outer 10 mΩ max; after 30 cycles durability (item 5), center 25 mΩ max / outer 15 mΩ max.
mated_height: p1 title and comparison box list 1.9 mm (2.0 max) first (with U.FL-LP(V)-040); 2.4 mm (2.5 max) with U.FL-LP-040/066 and 2.3 mm (2.4 max) with U.FL-LP-062/088.
contacts: 1 center signal contact (with 2 GND outer-conductor pads). mates: first plug listed in p1 Space Factor table is U.FL-LP-040.
case.csv: lead_width uses GND pad width 1.8 mm (SIG tab is 0.6 mm); (3.1) is reference across SIG tab and rear stub; all land_* are `-` per lands.csv.
source.csv: p3 table also lists U.FL-R-SMT-1(01) (bag 100) and U.FL-R-SMT-1(40) (reel 4000) in the same case and temp range; storage -30 to +70 °C (p2 Ratings) vs -10 to +40 °C (p7 §3(2) receptacle packaging).
