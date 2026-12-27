TPS259240 latches off on thermal fault (after_fault=latch, retry_time=-); TPS259241 auto-retries (after_fault=retry, retry_time=100 us, pp. 3, 6).
Addendum (p. 28, 10-Nov-2025) G4 and .A plating variants are omitted; DRCT (reel 250) variants are included.
BFET (pin 9) is marked passive (gate drive output to an external NFET gate: 2 uA charge, 26 ohm discharge). EP is the GND thermal pad.
Section 7.1 (p. 4) transient limits omitted from limits.csv: VIN 22 V (10 ms) and OUT -1.2 V (< 1 us). TJ is absent from section 7.1, so junction_most=-.
on_ohms (p. 6): least=21 and typical=28 from the 25 C row (max 37 mohm at 25 C); most=48 from the 125 C row.
limit_constant=- because Eq. 3 (p. 15) is linear (IOL = 0.7 + 3e-5 * RILIM), not K/R. limit_set lists IOL (p. 5); ISCL (12 V drop) and IOL-R-Short (0.84 A) are separate.
reverse=diode (p. 1): internal pass FET body diode conducts OUT to IN; reverse blocking requires an external B2B NFET driven by BFET.
lockout_hysteresis=- because section 7.5 (p. 5) prints 5% rather than V; lockout_fall=4.08 V is from the block diagram (p. 13; Eq. 6 p. 18 gives 4.1 V power-fail).
case.csv land_below_along=2.4 (p. 34) is the main exposed pad height; two pairs of narrow copper anchor tabs extend to 3.4 mm overall.
