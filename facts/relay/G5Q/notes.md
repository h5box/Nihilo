Ordering table (p.2) splits Model and Rated Coil Voltage, so only G5Q-1A_DC5 is printed in full (Note 1 example); other combinations (DC9, DC24, -PW, -4, -EU, -HA) are omitted per §2. Optional packing: 40 pcs/tube (Note 2).
coil_most (190% at 23°C, p.2) is qualified on p.4 as the max of a varying operating voltage range, not a continuous voltage; curve derates linearly above 23°C to ~130% at 105°C.
coil_ohms (125/720 ohm, p.2) has ±10% tolerance at 23°C (Note 1), not computed into least/most; Coil table headers say (V) though values are % of rated voltage.
drop_out records 5% min.; p.2 also prints "5 to 34%*" for holding-voltage drop-out (p.6: 40% min holding voltage, ~32 mW, after 100 ms min at rated voltage; -PW PWM models).
switch_ac and cycles_loaded take the first Standard NO line (10 A at 125 VAC, 50000 ops); other Standard NO ratings (p.2-3): 3 A/125 VAC (200000), 5 A/250 VAC (50000), 3 A/250 VAC (100000), 5 A/30 VDC (100000).
UL/CSA table (p.5) lists 10 A 30 VDC N.O. only (Resistive) 40°C for 6000 ops, contradicting the p.2 Contacts table (5 A at 30 VDC, max DC switching current 5 A NO).
load_least (10 mA at 5 VDC, p.3) is printed as "Failure rate (P level) (reference)" at 120 ops/min, with no "min".
height (15.5 avg / 15.8 max, p.4) excludes the 0.4 mm standoff feet, whereas leads_down (3.4) is measured from the bottom of those standoffs.
lead_width records coil pins (0.4 x 0.4 mm); contact pins 2 and 3 are flat blades (1 mm wide x 0.27 mm max thick, p.4).
lands.csv mirrors the p.4 bottom-view PCB Mounting Holes drawing vertically so coordinates are top view (pins 1, 2, 3 along y=0, pin 5 at y=7.62); only hole diameters (1.3 mm ±0.1) are printed, no copper pads.
