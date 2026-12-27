Orderable addendum (p23-24) leaves Op temp `-` for OPA552UA and OPA552UA/2K5; used -40C..125C from Sec 6.3 (p4) and `.A` rows. Excluded `.A` suffixes per forms.md.
OPA552 differs from OPA551 in GBW (12 vs 3 MHz), SR (24 vs 15 V/us), and minimum stable gain (5 vs 1, p1/p5).
Pinout note (p17): SOIC-8 pins 1 and 5 are internally V-, but pin 4 must carry primary V- current; tie 1 and 5 to a thermal mass, not as V- feedthroughs.
Flag (pin 8) is a current-sourcing thermal shutdown output (0.05 uA typ off, 80-160 uA on; compliance V- to V+-1.5 V, p6), marked `analog`.
limits.csv `amps` uses IO ±200 mA from Sec 6.5 (p6, package dependent) as Sec 6.1 (p4) says "See SOA Curve"; `operating` V+ is total VS (8..60 V, ±4..±30 V); input abs max low end is (V-)-0.5 V (p4).
`junction` uses TJ operating range -55..125 C (p6); specified range is -40..125 C (p6). `watts` is `-` (p19 only recommends DDPAK above 0.5 W).
`gain` uses RL=3kohm (MIN 100 dB over -40..125 C, 110 dB at 25 C; RL=300ohm TYP 120 dB). `swing_low`/`swing_high` give IO (not RL): used first row IO=200mA over -40..125 C (3.5 V; 25 C is 3 V; IO=10mA is 2 V at 25 C, 2.5/2.7 V over temp). IQ max is 8.5 mA at 25 C, 10 mA over temp.
`load_capacitance` is `-` (p6 cites Fig 19 curve; p14 10 nF uses external compensation at G=-1). `output_ohms` and `shutdown_hysteresis` not printed.
Contradictions: p16 cites CMRR 96 dB at "±30-mV" supply (Sec 6.5 p5: 92 dB at ±30 V); p18 cites PDIP RθJA 100 C/W and DDPAK 65 C/W vs Table 6.4 (p4) 44.1 and 22.7 C/W; p11 normal Flag <50 nA vs p12 typ 50 nA vs p6 0.05 uA typ / 1 uA max.
case.csv D0008A (p31) lists inches [mm], controlling unit is inches; copied bracketed mm values. Used `pin=+IN/-IN` in values.csv (`facts.py` strips `-` from `pin=-IN`).
