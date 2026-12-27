Source is Panasonic Industry catalog ASCTB14E, date 2025.7 (`202507` in footer); no separate revision field is printed, so revision is `-`.
Ratings and dimensions use the Surface-mount terminal sections (PDF p7-8, p14); PDF p5-6 and p13 cover PC board terminal types and do not apply.
source.csv lists only the 2 assigned models because p4 uses `TQ2S*` placeholders (for SA/SL/SS, 1.5-48V, L/L2 latching, Japanese `ATQ20*S*`, and `-Z/-X/-W/-Y` tape/reel packing); packing for bare `TQ2SA-5V`/`-3V` is tube 50 pcs (p4).
Coil is polarized (p14 Top View schematic): pin 1 is `+` (COIL1), pin 10 is `-` (COIL2); pins 5 and 6 are unconnected (`NC`, `no-connect`). Note p3 recommends the 4.5 V relay for 5 V transistor drive circuits.
Ambient temperature is -40 to +85 C, derated above 70 C to max 1 A (p8); standard packing temperature limits are -40 to +70 C for tape/reel (p8, p15) and -40 to +60 C for tube (p15). UL/C-UL E43149 (p17) rates SMD at 40 C (2A/30VDC, 0.5A/125VAC, 0.3A/110VDC).
coil_ohms is nominal at 20 C with +-10% tolerance (p7); pull_in, drop_out, contact_ohms, operate_time, and release_time are initial values at 20 C (square pulse drive for pull_in/drop_out).
cycles_loaded is Min. 100,000 at both rated loads (2A/30VDC and 0.5A/125VAC resistive, 20 ops/min, p8); 1A/30VDC is rated Min. 200,000 ops.
SA dimensions (p14) carry general tolerance +-0.3 mm (not applied to untoleranced dims); only span prints `11.5±0.5`. Height is 5.6 mm overall (4.9 mm body); PCB pattern (p14) is Top View with 9.56 mm center-to-center row spacing and 1 x 2.94 mm pads (+-0.1 mm tolerance).
case_x (5.08 mm = 2*2.54) and case_y (4.78 mm = 9.56/2) come from the symmetric TOP VIEW drawing and PCB pattern centerline on p14; no explicit end-margin dimension from pin 1 to the body edge is printed.
