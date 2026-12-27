Rev. 25 (Feb 26, 2026) covers A1220-A1223 in LH (SOT-23W) and UA (3-SIP); pins.csv uses part column because LH (1=VCC, 2=VOUT, 3=GND) and UA (1=VCC, 2=GND, 3=VOUT) differ.
max for VOUT is 20mA from V_OUT(SAT) test current (p.4); amps is 25mA continuous abs max (p.3); short-circuit current limit I_OM is 30-60mA (p.4).
watts is - (p.5 shows only curves; p.12 gives a 66mW example at TA=150C). esd-hbm is - (no ESD rating voltage printed; p.3 footnote 1 mentions ESD generically).
theta-ja for LH uses 1-layer PCB 228 C/W (first printed on p.5; 2-layer 0.463 in2 PCB is 110 C/W); UA is 165 C/W. TJ(max) is 165C (175C for 500 hours).
VOUT abs max lists only off voltage 26V (no negative voltage limit; reverse output current -50mA). Abs max footnote 1 excludes transients such as Load Dump/ESD.
rate is 800 kHz (p.4 chopping frequency; p.11 notes 400 kHz clock with 800 kHz sample-and-hold). supply_current is 4mA max at 12V (both ON and OFF; no typ in table).
SIP-3-UA dimensions use Matrix HD style (p.14; body_across 1.52+/-0.05 mm excludes protrusions, 1.68 MAX with them). Chopper-style UA (p.15, 15.75+/-0.51 mm leads) is NOT FOR NEW DESIGN and omitted.
p.2 Selection Guide lists 22 full order numbers (A1222EUA-T and A1223EUA-T removed in Rev. 25); all three listed A1220 numbers carry footnote 2 (authorized distributors only).
axis is through (field perpendicular to Hall element, p.10); south pole at branded face drives VOUT low (active=low).
